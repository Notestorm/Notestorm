//! The link parser. See "Links" in ../../SPEC.md for the rules.
//!
//! The parser walks the text one byte at a time. Every character that matters
//! here ('[', ']', '(', ')', '|', '#', '`', '\') is plain ASCII, so working
//! with bytes is safe even when notes contain accents or emoji.

const std = @import("std");
const Allocator = std.mem.Allocator;

/// Which syntax a link was written in.
pub const LinkKind = enum(u8) {
    /// [[Target]], [[Target|alias]], [[Target#heading]], ![[Target]]
    wiki = 0,
    /// [text](target.md) or ![alt](image.png)
    markdown = 1,
};

/// One link found in a note. `target` is owned by whoever called parseLinks.
pub const Link = struct {
    kind: LinkKind,
    /// What the link points at, cleaned up: no alias, no #heading,
    /// no surrounding spaces, and %20-style escapes decoded.
    target: []u8,
};

/// A list of links plus the memory behind them. Call `deinit` when done.
pub const LinkList = struct {
    items: []Link,

    pub fn deinit(self: LinkList, gpa: Allocator) void {
        for (self.items) |link| gpa.free(link.target);
        gpa.free(self.items);
    }
};

/// Find every link in a Markdown note, in the order they appear.
pub fn parseLinks(gpa: Allocator, text: []const u8) Allocator.Error!LinkList {
    var links: std.ArrayList(Link) = .empty;
    errdefer {
        for (links.items) |link| gpa.free(link.target);
        links.deinit(gpa);
    }

    var fence: ?Fence = null; // set while inside a ``` code block
    var lines = std.mem.splitScalar(u8, text, '\n');
    while (lines.next()) |line| {
        // Fenced code blocks: skip everything between ``` (or ~~~) lines.
        if (fenceMarker(line)) |found| {
            if (fence) |open| {
                if (found.ch == open.ch and found.len >= open.len) {
                    fence = null;
                    continue;
                }
            } else {
                fence = found;
                continue;
            }
        }
        if (fence != null) continue;

        try parseLine(gpa, line, &links);
    }
    return .{ .items = try links.toOwnedSlice(gpa) };
}

/// A code fence: which character it uses and how many of them.
const Fence = struct { ch: u8, len: usize };

/// If this line opens or closes a code fence, describe the fence.
fn fenceMarker(line: []const u8) ?Fence {
    // Up to three leading spaces are allowed before the fence.
    var indent: usize = 0;
    while (indent < 3 and indent < line.len and line[indent] == ' ') indent += 1;
    const rest = line[indent..];
    if (rest.len == 0) return null;
    const ch = rest[0];
    if (ch != '`' and ch != '~') return null;
    const len = countRun(rest, 0, ch);
    if (len < 3) return null;
    return .{ .ch = ch, .len = len };
}

/// Find links in one line (that is not inside a code block).
fn parseLine(gpa: Allocator, line: []const u8, links: *std.ArrayList(Link)) Allocator.Error!void {
    var i: usize = 0;
    while (i < line.len) {
        switch (line[i]) {
            // A backslash means "the next character is just a character".
            '\\' => i += 2,

            // Inline code: skip to the matching run of backticks.
            '`' => i = skipInlineCode(line, i),

            '[' => {
                const is_wiki = i + 1 < line.len and line[i + 1] == '[';
                const found = if (is_wiki) parseWikilink(line, i) else parseMarkdownLink(line, i);
                if (found) |f| {
                    if (f.target) |target| {
                        try addLink(gpa, links, f.kind, target);
                    }
                    i = f.next;
                } else {
                    i += 1;
                }
            },
            else => i += 1,
        }
    }
}

/// What parseWikilink and parseMarkdownLink return when they recognise a link.
const Found = struct {
    kind: LinkKind,
    /// Still raw: Markdown targets are percent-decoded by addLink.
    /// null for links that are well-formed but point nowhere (e.g. [[#heading]]).
    target: ?[]const u8,
    /// Where to continue scanning.
    next: usize,
};

fn addLink(gpa: Allocator, links: *std.ArrayList(Link), kind: LinkKind, raw: []const u8) Allocator.Error!void {
    const target = switch (kind) {
        .wiki => try gpa.dupe(u8, raw),
        .markdown => try percentDecode(gpa, raw),
    };
    errdefer gpa.free(target);
    try links.append(gpa, .{ .kind = kind, .target = target });
}

/// `start` points at a backtick. Returns where to continue after the code span.
/// If there is no closing run of the same length, the backticks are plain text.
fn skipInlineCode(line: []const u8, start: usize) usize {
    const run = countRun(line, start, '`');
    var j = start + run;
    while (j < line.len) {
        if (line[j] == '`') {
            const other = countRun(line, j, '`');
            if (other == run) return j + other;
            j += other;
        } else {
            j += 1;
        }
    }
    return start + run;
}

fn countRun(line: []const u8, start: usize, ch: u8) usize {
    var n: usize = 0;
    while (start + n < line.len and line[start + n] == ch) n += 1;
    return n;
}

/// `start` points at "[[". Returns null if this is not a well-formed wikilink.
fn parseWikilink(line: []const u8, start: usize) ?Found {
    const inner_start = start + 2;
    var j = inner_start;
    while (j < line.len) : (j += 1) {
        switch (line[j]) {
            ']' => {
                if (j + 1 >= line.len or line[j + 1] != ']') return null;
                return .{ .kind = .wiki, .target = wikilinkTarget(line[inner_start..j]), .next = j + 2 };
            },
            '[', '\r' => return null,
            else => {},
        }
    }
    return null;
}

/// Turn the inside of [[ ... ]] into a target: drop |alias and #heading.
fn wikilinkTarget(inner: []const u8) ?[]const u8 {
    const before_alias = beforeByte(inner, '|');
    const before_heading = beforeByte(before_alias, '#');
    const target = trimSpaces(before_heading);
    return if (target.len == 0) null else target;
}

/// `start` points at a single '['. Recognises [text](destination).
fn parseMarkdownLink(line: []const u8, start: usize) ?Found {
    // The link text runs to the first ']', and may not contain another '['.
    var j = start + 1;
    while (true) : (j += 1) {
        if (j >= line.len) return null;
        switch (line[j]) {
            ']' => break,
            '[', '\r' => return null,
            else => {},
        }
    }
    if (j + 1 >= line.len or line[j + 1] != '(') return null;

    // The destination runs to the first ')'.
    const dest_start = j + 2;
    var k = dest_start;
    while (true) : (k += 1) {
        if (k >= line.len) return null;
        switch (line[k]) {
            ')' => break,
            '\r' => return null,
            else => {},
        }
    }
    return .{ .kind = .markdown, .target = markdownTarget(line[dest_start..k]), .next = k + 1 };
}

/// Clean up a Markdown link destination. Returns null for links that do not
/// point at a file in the Storm (web links, #same-note links, empty ones).
fn markdownTarget(dest_raw: []const u8) ?[]const u8 {
    const dest = trimSpaces(dest_raw);
    var path: []const u8 = undefined;
    if (dest.len > 0 and dest[0] == '<') {
        // <My Note.md> allows spaces inside the angle brackets.
        const close = std.mem.indexOfScalar(u8, dest, '>') orelse return null;
        path = dest[1..close];
    } else {
        // Otherwise the path stops at the first space (a "title" may follow).
        const end = std.mem.indexOfAny(u8, dest, " \t") orelse dest.len;
        path = dest[0..end];
    }
    if (hasScheme(path)) return null; // https:, mailto:, and so on
    path = beforeByte(path, '#');
    return if (path.len == 0) null else path;
}

/// True for https://..., mailto:... and other "scheme:" links.
fn hasScheme(path: []const u8) bool {
    for (path, 0..) |b, i| {
        switch (b) {
            ':' => return i > 0,
            'a'...'z', 'A'...'Z', '0'...'9', '+', '-', '.' => {},
            else => return false,
        }
    }
    return false;
}

/// Decode %20-style escapes into a new string. If the result would not be
/// valid UTF-8 text, return a copy of the original instead.
fn percentDecode(gpa: Allocator, input: []const u8) Allocator.Error![]u8 {
    var out = try gpa.alloc(u8, input.len); // decoding never makes it longer
    errdefer gpa.free(out);
    var len: usize = 0;
    var i: usize = 0;
    while (i < input.len) {
        if (input[i] == '%' and i + 2 < input.len) {
            const hi = std.fmt.charToDigit(input[i + 1], 16) catch null;
            const lo = std.fmt.charToDigit(input[i + 2], 16) catch null;
            if (hi != null and lo != null) {
                out[len] = hi.? * 16 + lo.?;
                len += 1;
                i += 3;
                continue;
            }
        }
        out[len] = input[i];
        len += 1;
        i += 1;
    }
    if (!std.unicode.utf8ValidateSlice(out[0..len])) {
        @memcpy(out, input);
        len = input.len;
    }
    return gpa.realloc(out, len);
}

/// Everything before the first `sep`, or all of it if there is none.
fn beforeByte(bytes: []const u8, sep: u8) []const u8 {
    const i = std.mem.indexOfScalar(u8, bytes, sep) orelse return bytes;
    return bytes[0..i];
}

fn trimSpaces(bytes: []const u8) []const u8 {
    return std.mem.trim(u8, bytes, " \t");
}

test "parseLinks finds both kinds" {
    const gpa = std.testing.allocator; // fails the test if anything leaks
    const list = try parseLinks(gpa, "[[One]] and [two](two%20b.md)");
    defer list.deinit(gpa);
    try std.testing.expectEqual(@as(usize, 2), list.items.len);
    try std.testing.expectEqualStrings("One", list.items[0].target);
    try std.testing.expectEqualStrings("two b.md", list.items[1].target);
}
