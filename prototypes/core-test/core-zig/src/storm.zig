//! A Storm: a folder of Markdown notes, loaded into memory.
//! See "Storm" and "Backlinks" in ../../SPEC.md for the rules.

const std = @import("std");
const Allocator = std.mem.Allocator;
const links = @import("links.zig");
const SearchIndex = @import("search.zig").SearchIndex;
const storage = @import("storage.zig");

pub const File = storage.File;

/// One search result. `path` and `title` belong to the Storm: they stay
/// valid until the Storm is freed.
pub const SearchHit = struct {
    /// Path inside the Storm, with '/' between folders, e.g. "work/plan.md".
    path: []const u8,
    title: []const u8,
    score: u32,
};

const Note = struct {
    path: []const u8,
    title: []const u8,
};

pub const Storm = struct {
    gpa: Allocator,
    /// Everything the Storm keeps lives in this arena and is freed at once.
    arena_state: std.heap.ArenaAllocator,
    /// Sorted by path. A note's number is its position in this list.
    notes: []Note,
    index: SearchIndex,
    /// For each note, the numbers of the notes that link to it (sorted, no repeats).
    backlinks: []const []const u32,
    link_count: usize,
    broken_link_count: usize,

    /// Read every .md file under `root` and build the index.
    pub fn open(gpa: Allocator, io: std.Io, root: []const u8) !*Storm {
        const files = try storage.collectNotes(gpa, io, root);
        defer storage.freeFiles(gpa, files);
        return fromFiles(gpa, files);
    }

    /// Build a Storm from (path, text) pairs. This part never touches the
    /// disk, so it can also run in a browser later. `files` is sorted in place;
    /// the Storm copies what it keeps, so the caller still owns `files`.
    pub fn fromFiles(gpa: Allocator, files: []File) Allocator.Error!*Storm {
        const self = try gpa.create(Storm);
        errdefer gpa.destroy(self);
        self.gpa = gpa;
        self.arena_state = std.heap.ArenaAllocator.init(gpa);
        errdefer self.arena_state.deinit();
        const arena = self.arena_state.allocator();

        // Scratch memory for this function only, freed when it returns.
        var scratch_state = std.heap.ArenaAllocator.init(gpa);
        defer scratch_state.deinit();
        const scratch = scratch_state.allocator();

        std.mem.sort(File, files, {}, fileLessThan);

        self.notes = try arena.alloc(Note, files.len);
        const texts = try scratch.alloc([]const u8, files.len);
        for (files, 0..) |file, n| {
            self.notes[n] = .{
                .path = try arena.dupe(u8, file.path),
                .title = try arena.dupe(u8, noteTitle(file.path, file.text)),
            };
            texts[n] = file.text;
        }

        self.index = try SearchIndex.build(arena, gpa, texts);
        errdefer self.index.deinit(gpa);

        // Lookup tables used to resolve links to note numbers.
        var by_path: std.StringHashMapUnmanaged(u32) = .empty;
        var by_name: std.StringHashMapUnmanaged(u32) = .empty; // lowercase file name, no .md
        var by_path_no_ext: std.StringHashMapUnmanaged(u32) = .empty; // lowercase path, no .md
        for (self.notes, 0..) |note, idx| {
            const n: u32 = @intCast(idx);
            const no_ext = stripMd(note.path);
            try by_path.put(scratch, note.path, n);
            // Notes are sorted, so when two notes share a name, the first one wins.
            const path_key = try std.ascii.allocLowerString(scratch, no_ext);
            const p = try by_path_no_ext.getOrPut(scratch, path_key);
            if (!p.found_existing) p.value_ptr.* = n;
            const name_key = try std.ascii.allocLowerString(scratch, fileName(no_ext));
            const e = try by_name.getOrPut(scratch, name_key);
            if (!e.found_existing) e.value_ptr.* = n;
        }

        const lists = try scratch.alloc(std.ArrayList(u32), files.len);
        @memset(lists, .empty);
        self.link_count = 0;
        self.broken_link_count = 0;

        for (files, 0..) |file, source| {
            const found_links = try links.parseLinks(gpa, file.text);
            defer found_links.deinit(gpa);
            for (found_links.items) |link| {
                const resolved: Resolved = switch (link.kind) {
                    .wiki => blk: {
                        const key = try std.ascii.allocLowerString(scratch, stripMd(link.target));
                        const table = if (std.mem.indexOfScalar(u8, key, '/') != null) &by_path_no_ext else &by_name;
                        break :blk .{ .note = table.get(key) };
                    },
                    .markdown => try resolveRelative(scratch, file.path, link.target, &by_path),
                };
                switch (resolved) {
                    .attachment => {}, // a picture or other file: not counted
                    .note => |target| {
                        self.link_count += 1;
                        if (target) |t| {
                            try lists[t].append(scratch, @intCast(source));
                        } else {
                            self.broken_link_count += 1;
                        }
                    },
                }
            }
        }

        // Sort each backlink list, drop repeats, and keep it in the arena.
        const backlinks = try arena.alloc([]const u32, files.len);
        for (lists, 0..) |*list, n| {
            std.mem.sort(u32, list.items, {}, std.sort.asc(u32));
            var kept: usize = 0;
            for (list.items) |s| {
                if (kept == 0 or list.items[kept - 1] != s) {
                    list.items[kept] = s;
                    kept += 1;
                }
            }
            backlinks[n] = try arena.dupe(u32, list.items[0..kept]);
        }
        self.backlinks = backlinks;
        return self;
    }

    pub fn deinit(self: *Storm) void {
        const gpa = self.gpa;
        self.index.deinit(gpa);
        self.arena_state.deinit();
        gpa.destroy(self);
    }

    pub fn noteCount(self: *const Storm) usize {
        return self.notes.len;
    }

    pub fn termCount(self: *const Storm) usize {
        return self.index.terms.len;
    }

    /// The caller frees the returned slice with `gpa` (but not the strings in it).
    pub fn search(self: *const Storm, gpa: Allocator, query: []const u8, limit: usize) Allocator.Error![]SearchHit {
        const matches = try self.index.search(gpa, query, limit);
        defer gpa.free(matches);
        const hits = try gpa.alloc(SearchHit, matches.len);
        for (matches, hits) |m, *hit| {
            const note = self.notes[m.note];
            hit.* = .{ .path = note.path, .title = note.title, .score = m.score };
        }
        return hits;
    }

    /// Paths of the notes that link to `path`, sorted. The caller frees the
    /// returned slice with `gpa` (but not the strings in it).
    pub fn backlinksOf(self: *const Storm, gpa: Allocator, path: []const u8) Allocator.Error![][]const u8 {
        const n = self.findNote(path) orelse return gpa.alloc([]const u8, 0);
        const sources = self.backlinks[n];
        const paths = try gpa.alloc([]const u8, sources.len);
        for (sources, paths) |s, *p| p.* = self.notes[s].path;
        return paths;
    }

    fn findNote(self: *const Storm, path: []const u8) ?usize {
        var lo: usize = 0;
        var hi: usize = self.notes.len;
        while (lo < hi) {
            const mid = lo + (hi - lo) / 2;
            switch (std.mem.order(u8, self.notes[mid].path, path)) {
                .lt => lo = mid + 1,
                .gt => hi = mid,
                .eq => return mid,
            }
        }
        return null;
    }
};

const Resolved = union(enum) {
    /// A link to a note: the note's number, or null if it does not exist.
    note: ?u32,
    attachment,
};

/// Resolve a Markdown link relative to the folder of the note it is in.
fn resolveRelative(
    scratch: Allocator,
    source: []const u8,
    target: []const u8,
    by_path: *const std.StringHashMapUnmanaged(u32),
) Allocator.Error!Resolved {
    // Start from the source note's folder.
    var parts: std.ArrayList([]const u8) = .empty;
    var src = std.mem.splitScalar(u8, source, '/');
    while (src.next()) |part| try parts.append(scratch, part);
    _ = parts.pop(); // drop the file name

    var tgt = std.mem.splitScalar(u8, target, '/');
    while (tgt.next()) |part| {
        if (part.len == 0 or std.mem.eql(u8, part, ".")) continue;
        if (std.mem.eql(u8, part, "..")) {
            if (parts.pop() == null) return .{ .note = null }; // climbs out of the Storm
            continue;
        }
        try parts.append(scratch, part);
    }

    var joined: std.ArrayList(u8) = .empty;
    for (parts.items, 0..) |part, i| {
        if (i > 0) try joined.append(scratch, '/');
        try joined.appendSlice(scratch, part);
    }
    const last = if (parts.items.len > 0) parts.items[parts.items.len - 1] else "";
    if (!std.mem.endsWith(u8, joined.items, ".md")) {
        if (std.mem.indexOfScalar(u8, last, '.') != null) return .attachment; // e.g. chart.png
        try joined.appendSlice(scratch, ".md");
    }
    return .{ .note = by_path.get(joined.items) };
}

/// The note's title: its first "# Heading" line, or else its file name.
fn noteTitle(path: []const u8, text: []const u8) []const u8 {
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |line| {
        if (std.mem.startsWith(u8, line, "# ")) {
            const title = std.mem.trim(u8, line[2..], " \t\r");
            if (title.len > 0) return title;
        }
    }
    return fileName(stripMd(path));
}

fn stripMd(path: []const u8) []const u8 {
    return if (std.mem.endsWith(u8, path, ".md")) path[0 .. path.len - 3] else path;
}

fn fileName(path: []const u8) []const u8 {
    const slash = std.mem.lastIndexOfScalar(u8, path, '/') orelse return path;
    return path[slash + 1 ..];
}

fn fileLessThan(_: void, a: File, b: File) bool {
    return std.mem.lessThan(u8, a.path, b.path);
}
