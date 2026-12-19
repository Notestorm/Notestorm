//! The in-memory search index. See "Search" in ../../SPEC.md for the rules.
//!
//! It is an "inverted index": for every word, a list of the notes that contain
//! it and how many times. Answering a search means looking words up in that
//! list instead of reading every note again.

const std = @import("std");
const Allocator = std.mem.Allocator;

/// One entry in a word's list: this note has the word `count` times.
const Posting = struct {
    note: u32,
    count: u32,
};

/// A word and the notes that contain it.
const Term = struct {
    word: []const u8, // lives in the Storm's arena
    postings: std.ArrayList(Posting), // allocated with gpa, freed by deinit
};

/// A note that matched, with its score. The caller adds the path and title.
pub const Match = struct {
    note: u32,
    score: u32,
};

pub const SearchIndex = struct {
    /// Every word, sorted, with its list of notes. Sorting lets us find all
    /// words that start with a prefix with two binary searches.
    terms: []Term,
    note_count: usize,

    /// Build the index. `texts[n]` is the text of note n.
    /// Words and the term array go in `arena`, which the Storm frees all at
    /// once. The posting lists use `gpa` and are freed by `deinit`. (Copying
    /// them into the arena would be simpler but needs twice the memory.)
    pub fn build(arena: Allocator, gpa: Allocator, texts: []const []const u8) Allocator.Error!SearchIndex {
        // word -> list of postings, while we are still adding notes
        var map: std.StringHashMapUnmanaged(std.ArrayList(Posting)) = .empty;
        defer map.deinit(gpa);
        errdefer {
            var it = map.valueIterator();
            while (it.next()) |list| list.deinit(gpa);
        }

        var counts: std.StringHashMapUnmanaged(u32) = .empty;
        defer counts.deinit(gpa);
        var lower: std.ArrayList(u8) = .empty;
        defer lower.deinit(gpa);

        for (texts, 0..) |text, note| {
            // Count each word in this note. The keys point into `lower`,
            // so no word is copied yet.
            try lower.resize(gpa, text.len);
            _ = std.ascii.lowerString(lower.items, text);
            counts.clearRetainingCapacity();
            var words = WordIterator{ .text = lower.items };
            while (words.next()) |word| {
                const entry = try counts.getOrPut(gpa, word);
                if (!entry.found_existing) entry.value_ptr.* = 0;
                entry.value_ptr.* += 1;
            }

            // Add this note to each word's list. A word is copied only the
            // first time any note uses it.
            var it = counts.iterator();
            while (it.next()) |c| {
                const entry = try map.getOrPut(gpa, c.key_ptr.*);
                if (!entry.found_existing) {
                    entry.key_ptr.* = try arena.dupe(u8, c.key_ptr.*);
                    entry.value_ptr.* = .empty;
                }
                try entry.value_ptr.append(gpa, .{ .note = @intCast(note), .count = c.value_ptr.* });
            }
        }

        // Move everything into one sorted array. The posting lists are moved,
        // not copied: from here on the index owns them.
        const terms = try arena.alloc(Term, map.count());
        var it = map.iterator();
        var i: usize = 0;
        while (it.next()) |entry| : (i += 1) {
            terms[i] = .{
                .word = entry.key_ptr.*,
                .postings = entry.value_ptr.*,
            };
        }
        std.mem.sort(Term, terms, {}, termLessThan);
        return .{ .terms = terms, .note_count = texts.len };
    }

    pub fn deinit(self: SearchIndex, gpa: Allocator) void {
        for (self.terms) |*term| {
            var list = term.postings;
            list.deinit(gpa);
        }
    }

    /// Notes that contain every word of the query. The last word may be
    /// unfinished, so it matches any word that starts with it.
    /// Results are sorted best first, then by note number (path order).
    /// The caller frees the returned slice with `gpa`.
    pub fn search(self: SearchIndex, gpa: Allocator, query: []const u8, limit: usize) Allocator.Error![]Match {
        const lower = try std.ascii.allocLowerString(gpa, query);
        defer gpa.free(lower);

        var words: std.ArrayList([]const u8) = .empty;
        defer words.deinit(gpa);
        var it = WordIterator{ .text = lower };
        while (it.next()) |word| try words.append(gpa, word);
        if (words.items.len == 0) return gpa.alloc(Match, 0);

        // matched[n] counts how many query words note n has matched so far.
        const matched = try gpa.alloc(u32, self.note_count);
        defer gpa.free(matched);
        @memset(matched, 0);
        const score = try gpa.alloc(u32, self.note_count);
        defer gpa.free(score);
        @memset(score, 0);

        for (words.items, 0..) |word, idx| {
            const i: u32 = @intCast(idx);
            const is_last = idx == words.items.len - 1;
            const range = if (is_last) self.prefixRange(word) else self.exactRange(word);
            for (self.terms[range.start..range.end]) |term| {
                for (term.postings.items) |p| {
                    // A note counts for word i only if it matched every word before it.
                    if (matched[p.note] == i) {
                        matched[p.note] = i + 1;
                        score[p.note] += p.count;
                    } else if (matched[p.note] == i + 1) {
                        // Same query word, another matching index word (prefix case).
                        score[p.note] += p.count;
                    }
                }
            }
        }

        const all: u32 = @intCast(words.items.len);
        var results: std.ArrayList(Match) = .empty;
        errdefer results.deinit(gpa);
        for (matched, 0..) |m, n| {
            if (m == all) try results.append(gpa, .{ .note = @intCast(n), .score = score[n] });
        }
        std.mem.sort(Match, results.items, {}, matchLessThan);
        results.shrinkRetainingCapacity(@min(limit, results.items.len));
        return results.toOwnedSlice(gpa);
    }

    const Range = struct { start: usize, end: usize };

    /// Positions in `terms` of the word exactly equal to `word` (0 or 1 items).
    fn exactRange(self: SearchIndex, word: []const u8) Range {
        const start = lowerBound(self.terms, word);
        if (start < self.terms.len and std.mem.eql(u8, self.terms[start].word, word)) {
            return .{ .start = start, .end = start + 1 };
        }
        return .{ .start = 0, .end = 0 };
    }

    /// Positions in `terms` of every word that starts with `prefix`.
    fn prefixRange(self: SearchIndex, prefix: []const u8) Range {
        const start = lowerBound(self.terms, prefix);
        var end = start;
        while (end < self.terms.len and std.mem.startsWith(u8, self.terms[end].word, prefix)) end += 1;
        return .{ .start = start, .end = end };
    }
};

/// The first position whose word is not less than `word` (binary search).
fn lowerBound(terms: []Term, word: []const u8) usize {
    var lo: usize = 0;
    var hi: usize = terms.len;
    while (lo < hi) {
        const mid = lo + (hi - lo) / 2;
        if (std.mem.lessThan(u8, terms[mid].word, word)) lo = mid + 1 else hi = mid;
    }
    return lo;
}

fn termLessThan(_: void, a: Term, b: Term) bool {
    return std.mem.lessThan(u8, a.word, b.word);
}

fn matchLessThan(_: void, a: Match, b: Match) bool {
    if (a.score != b.score) return a.score > b.score;
    return a.note < b.note;
}

/// Splits already-lowercased text into words. A word is a run of ASCII
/// letters and digits, plus any non-ASCII bytes (so "café" and "日本" stay whole).
const WordIterator = struct {
    text: []const u8,
    pos: usize = 0,

    fn isWordByte(b: u8) bool {
        return std.ascii.isAlphanumeric(b) or b >= 0x80;
    }

    fn next(self: *WordIterator) ?[]const u8 {
        while (self.pos < self.text.len and !isWordByte(self.text[self.pos])) self.pos += 1;
        if (self.pos >= self.text.len) return null;
        const start = self.pos;
        while (self.pos < self.text.len and isWordByte(self.text[self.pos])) self.pos += 1;
        return self.text[start..self.pos];
    }
};

test "search matches a prefix of the last word" {
    const gpa = std.testing.allocator;
    var arena_state = std.heap.ArenaAllocator.init(gpa);
    defer arena_state.deinit();
    const texts = [_][]const u8{ "Tomato soup", "tomatoes and TOMATO", "bread" };
    const index = try SearchIndex.build(arena_state.allocator(), gpa, &texts);
    defer index.deinit(gpa);
    const hits = try index.search(gpa, "tom", 10);
    defer gpa.free(hits);
    try std.testing.expectEqual(@as(usize, 2), hits.len);
    try std.testing.expectEqual(@as(u32, 1), hits[0].note); // 2 matches beats 1
}
