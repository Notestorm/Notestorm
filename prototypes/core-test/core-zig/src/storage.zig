//! Reading notes from disk. This is the only file in the Zig core that
//! touches the file system, so a Zig upgrade that changes file APIs (as
//! 0.16 did) only has to touch this one place.

const std = @import("std");
const Allocator = std.mem.Allocator;
const Io = std.Io;

/// A note as read from disk. Both strings are owned by the caller of
/// collectNotes; free them all with freeFiles.
pub const File = struct {
    /// Path inside the Storm, with '/' between folders.
    path: []const u8,
    text: []const u8,
};

/// Walk `root` and read every .md file. Files and folders whose names start
/// with '.' are skipped (.git, .notestorm).
pub fn collectNotes(gpa: Allocator, io: Io, root: []const u8) ![]File {
    var files: std.ArrayList(File) = .empty;
    errdefer {
        freeEntries(gpa, files.items);
        files.deinit(gpa);
    }
    var dir = try Io.Dir.cwd().openDir(io, root, .{ .iterate = true });
    defer dir.close(io);
    try walk(gpa, io, dir, "", &files);
    return files.toOwnedSlice(gpa);
}

fn walk(gpa: Allocator, io: Io, dir: Io.Dir, prefix: []const u8, files: *std.ArrayList(File)) !void {
    var it = dir.iterate();
    while (try it.next(io)) |entry| {
        if (entry.name.len == 0 or entry.name[0] == '.') continue;

        const rel = if (prefix.len == 0)
            try gpa.dupe(u8, entry.name)
        else
            try std.fmt.allocPrint(gpa, "{s}/{s}", .{ prefix, entry.name });

        switch (entry.kind) {
            .directory => {
                defer gpa.free(rel);
                var sub = try dir.openDir(io, entry.name, .{ .iterate = true });
                defer sub.close(io);
                try walk(gpa, io, sub, rel, files);
            },
            .file => {
                if (!std.mem.endsWith(u8, entry.name, ".md")) {
                    gpa.free(rel);
                    continue;
                }
                errdefer gpa.free(rel);
                const text = try dir.readFileAlloc(io, entry.name, gpa, .unlimited);
                errdefer gpa.free(text);
                try files.append(gpa, .{ .path = rel, .text = text });
            },
            else => gpa.free(rel),
        }
    }
}

/// Free what collectNotes returned.
pub fn freeFiles(gpa: Allocator, files: []const File) void {
    freeEntries(gpa, files);
    gpa.free(files);
}

fn freeEntries(gpa: Allocator, files: []const File) void {
    for (files) |f| {
        gpa.free(f.path);
        gpa.free(f.text);
    }
}
