//! The shared tests, run against the Zig core directly (no C, no Rust).
//! They read the same files as the Rust tests: ../../testdata/link_cases.json
//! and ../../testdata/mini_storm_cases.json. build.zig makes them available.
//!
//! The same JSON files are also checked through the C header by
//! core-zig-sys's Rust tests, so the glue code is tested too.

const std = @import("std");
const testing = std.testing;
const links = @import("links.zig");
const Storm = @import("storm.zig").Storm;
const options = @import("test_options");

const LinkCases = struct {
    cases: []const struct {
        name: []const u8,
        text: []const u8,
        links: []const struct { kind: []const u8, target: []const u8 },
    },
};

test "shared link cases" {
    const gpa = testing.allocator; // fails the test if anything leaks
    const parsed = try std.json.parseFromSlice(LinkCases, gpa, @embedFile("link_cases"), .{ .ignore_unknown_fields = true });
    defer parsed.deinit();

    var failures: usize = 0;
    for (parsed.value.cases) |case| {
        const list = try links.parseLinks(gpa, case.text);
        defer list.deinit(gpa);

        var ok = list.items.len == case.links.len;
        if (ok) {
            for (list.items, case.links) |got, want| {
                if (!std.mem.eql(u8, @tagName(got.kind), want.kind) or !std.mem.eql(u8, got.target, want.target)) ok = false;
            }
        }
        if (!ok) {
            failures += 1;
            std.debug.print("link case failed: {s}\n", .{case.name});
            for (list.items) |got| std.debug.print("  got {s} \"{s}\"\n", .{ @tagName(got.kind), got.target });
        }
    }
    try testing.expectEqual(@as(usize, 0), failures);
}

const StormCases = struct {
    storm: []const u8,
    note_count: usize,
    link_count: usize,
    broken_link_count: usize,
    backlinks: []const struct { path: []const u8, from: []const []const u8 },
    searches: []const struct {
        query: []const u8,
        limit: usize,
        hits: []const struct { path: []const u8, title: []const u8, score: u32 },
    },
};

test "shared mini storm cases" {
    const gpa = testing.allocator;
    const parsed = try std.json.parseFromSlice(StormCases, gpa, @embedFile("mini_storm_cases"), .{ .ignore_unknown_fields = true });
    defer parsed.deinit();
    const cases = parsed.value;

    const root = try std.fs.path.join(gpa, &.{ options.testdata_dir, cases.storm });
    defer gpa.free(root);
    const storm = try Storm.open(gpa, testing.io, root);
    defer storm.deinit();

    try testing.expectEqual(cases.note_count, storm.noteCount());
    try testing.expectEqual(cases.link_count, storm.link_count);
    try testing.expectEqual(cases.broken_link_count, storm.broken_link_count);

    for (cases.backlinks) |case| {
        const got = try storm.backlinksOf(gpa, case.path);
        defer gpa.free(got);
        testing.expectEqual(case.from.len, got.len) catch |err| {
            std.debug.print("backlinks of {s}\n", .{case.path});
            return err;
        };
        for (got, case.from) |g, w| try testing.expectEqualStrings(w, g);
    }

    for (cases.searches) |case| {
        const got = try storm.search(gpa, case.query, case.limit);
        defer gpa.free(got);
        testing.expectEqual(case.hits.len, got.len) catch |err| {
            std.debug.print("search \"{s}\"\n", .{case.query});
            return err;
        };
        for (got, case.hits) |g, w| {
            try testing.expectEqualStrings(w.path, g.path);
            try testing.expectEqualStrings(w.title, g.title);
            try testing.expectEqual(w.score, g.score);
        }
    }
}
