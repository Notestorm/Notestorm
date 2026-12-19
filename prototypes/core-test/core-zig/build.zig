//! How to build the Zig core. Run from this folder:
//!
//!   zig build                         builds zig-out/lib/libnotestorm_core_zig.a
//!   zig build -Doptimize=ReleaseFast  the same, optimised
//!   zig build test                    runs the Zig tests (shared JSON tests included)
//!
//! Pinned to Zig 0.17.1 (the copy in ../../../.tools/zig).

const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});

    // The library that Rust links against, plus its C header.
    const lib = b.addLibrary(.{
        .name = "notestorm_core_zig",
        .linkage = .static,
        .root_module = b.createModule(.{
            .root_source_file = b.path("src/root.zig"),
            .target = target,
            .optimize = optimize,
        }),
    });
    lib.bundle_compiler_rt = true; // include Zig's small runtime helpers
    lib.installHeader(b.path("include/notestorm_core.h"), "notestorm_core.h");
    b.installArtifact(lib);

    // Tests. The shared test files live in ../testdata, outside this folder,
    // so we hand them to the test code explicitly.
    const test_options = b.addOptions();
    test_options.addOptionPathUntracked("testdata_dir", b.path("../testdata"));

    const test_module = b.createModule(.{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
    });
    test_module.addOptions("test_options", test_options);
    test_module.addAnonymousImport("link_cases", .{ .root_source_file = b.path("../testdata/link_cases.json") });
    test_module.addAnonymousImport("mini_storm_cases", .{ .root_source_file = b.path("../testdata/mini_storm_cases.json") });

    const tests = b.addTest(.{ .root_module = test_module });
    const run_tests = b.addRunArtifact(tests);
    b.step("test", "Run the Zig core's tests").dependOn(&run_tests.step);
}
