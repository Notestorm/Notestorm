//! Notestorm core-language test: the Zig version.
//!
//! This small library does two jobs, exactly like the Rust version next door:
//!
//! 1. `parseLinks` finds [[wikilinks]] and [standard](links.md) in Markdown.
//! 2. `Storm` reads a folder of Markdown notes, builds an in-memory search
//!    index, and answers searches and backlinks.
//!
//! The rules both versions follow are written down in ../../SPEC.md.
//! The C interface that Tauri's Rust code calls is in c_api.zig.

const std = @import("std");

pub const links = @import("links.zig");
pub const search = @import("search.zig");
pub const storm = @import("storm.zig");
pub const parseLinks = links.parseLinks;
pub const Storm = storm.Storm;

// Make sure the C functions are compiled into the library.
comptime {
    _ = @import("c_api.zig");
}

test {
    // Run the small tests inside each file too.
    std.testing.refAllDecls(@This());
    _ = @import("shared_tests.zig");
}
