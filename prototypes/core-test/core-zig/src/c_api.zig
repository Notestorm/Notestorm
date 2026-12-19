//! The C interface. Each `export fn` here matches one function in
//! ../include/notestorm_core.h. This file is glue: it only converts between
//! C types and the Zig core's types. The real work is in the other files.
//!
//! Memory rule: the core frees what the core allocates (see the header).

const std = @import("std");
const links = @import("links.zig");
const storm_mod = @import("storm.zig");
const Storm = storm_mod.Storm;

/// One allocator for everything that crosses the C boundary.
const gpa = std.heap.smp_allocator;

// ---- C-shaped types (must match the header field for field) -------------

const ns_str = extern struct {
    ptr: [*]const u8,
    len: usize,

    fn from(s: []const u8) ns_str {
        return .{ .ptr = s.ptr, .len = s.len };
    }
};

const ns_link = extern struct { kind: u8, target: ns_str };
const ns_link_list = extern struct { items: [*]ns_link, len: usize };
const ns_search_hit = extern struct { path: ns_str, title: ns_str, score: u32 };
const ns_search_results = extern struct { items: [*]ns_search_hit, len: usize };
const ns_str_list = extern struct { items: [*]ns_str, len: usize };

/// Turn a (pointer, length) pair from C into a Zig slice.
fn slice(ptr: [*]const u8, len: usize) []const u8 {
    return ptr[0..len];
}

// ---- Links --------------------------------------------------------------

/// The C list and the Zig list it was made from, kept together so that
/// ns_link_list_free can free both.
const LinkListBox = struct {
    c: ns_link_list,
    zig: links.LinkList,
    c_items: []ns_link,
};

export fn ns_parse_links(text: [*]const u8, text_len: usize) ?*ns_link_list {
    const list = links.parseLinks(gpa, slice(text, text_len)) catch return null;
    const c_items = gpa.alloc(ns_link, list.items.len) catch {
        list.deinit(gpa);
        return null;
    };
    for (list.items, c_items) |link, *c| {
        c.* = .{ .kind = @intFromEnum(link.kind), .target = ns_str.from(link.target) };
    }
    const box = gpa.create(LinkListBox) catch {
        gpa.free(c_items);
        list.deinit(gpa);
        return null;
    };
    box.* = .{ .c = .{ .items = c_items.ptr, .len = c_items.len }, .zig = list, .c_items = c_items };
    return &box.c;
}

export fn ns_link_list_free(list: ?*ns_link_list) void {
    const c = list orelse return;
    const box: *LinkListBox = @fieldParentPtr("c", c);
    box.zig.deinit(gpa);
    gpa.free(box.c_items);
    gpa.destroy(box);
}

// ---- Storm --------------------------------------------------------------

// C only ever sees an opaque pointer; it is really a *Storm.
const ns_storm = opaque {};

fn toStorm(s: *const ns_storm) *const Storm {
    return @ptrCast(@alignCast(s));
}

export fn ns_storm_open(root: [*]const u8, root_len: usize) ?*ns_storm {
    // File access in Zig 0.16 goes through an `Io` object.
    var threaded: std.Io.Threaded = .init(gpa, .{});
    defer threaded.deinit();
    const storm = Storm.open(gpa, threaded.io(), slice(root, root_len)) catch return null;
    return @ptrCast(storm);
}

export fn ns_storm_free(s: ?*ns_storm) void {
    const ptr = s orelse return;
    const storm: *Storm = @ptrCast(@alignCast(ptr));
    storm.deinit();
}

export fn ns_storm_note_count(s: *const ns_storm) usize {
    return toStorm(s).noteCount();
}

export fn ns_storm_link_count(s: *const ns_storm) usize {
    return toStorm(s).link_count;
}

export fn ns_storm_broken_link_count(s: *const ns_storm) usize {
    return toStorm(s).broken_link_count;
}

export fn ns_storm_term_count(s: *const ns_storm) usize {
    return toStorm(s).termCount();
}

const SearchBox = struct { c: ns_search_results, items: []ns_search_hit };

export fn ns_storm_search(s: *const ns_storm, query: [*]const u8, query_len: usize, limit: usize) ?*ns_search_results {
    const hits = toStorm(s).search(gpa, slice(query, query_len), limit) catch return null;
    defer gpa.free(hits);
    const items = gpa.alloc(ns_search_hit, hits.len) catch return null;
    for (hits, items) |h, *c| {
        c.* = .{ .path = ns_str.from(h.path), .title = ns_str.from(h.title), .score = h.score };
    }
    const box = gpa.create(SearchBox) catch {
        gpa.free(items);
        return null;
    };
    box.* = .{ .c = .{ .items = items.ptr, .len = items.len }, .items = items };
    return &box.c;
}

export fn ns_search_results_free(results: ?*ns_search_results) void {
    const c = results orelse return;
    const box: *SearchBox = @fieldParentPtr("c", c);
    gpa.free(box.items);
    gpa.destroy(box);
}

const StrListBox = struct { c: ns_str_list, items: []ns_str };

export fn ns_storm_backlinks(s: *const ns_storm, path: [*]const u8, path_len: usize) ?*ns_str_list {
    const paths = toStorm(s).backlinksOf(gpa, slice(path, path_len)) catch return null;
    defer gpa.free(paths);
    const items = gpa.alloc(ns_str, paths.len) catch return null;
    for (paths, items) |p, *c| c.* = ns_str.from(p);
    const box = gpa.create(StrListBox) catch {
        gpa.free(items);
        return null;
    };
    box.* = .{ .c = .{ .items = items.ptr, .len = items.len }, .items = items };
    return &box.c;
}

export fn ns_str_list_free(list: ?*ns_str_list) void {
    const c = list orelse return;
    const box: *StrListBox = @fieldParentPtr("c", c);
    gpa.free(box.items);
    gpa.destroy(box);
}
