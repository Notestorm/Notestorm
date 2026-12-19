//! Cargo runs this before compiling the crate. It builds the Zig core with
//! `zig build` and tells Cargo where the resulting static library is.
//!
//! Which `zig` is used: the ZIG environment variable if set, otherwise the
//! project-local copy in ../../../.tools/zig/zig, otherwise `zig` on PATH.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let zig_dir = manifest_dir.join("../core-zig");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    // Rebuild when any Zig source changes.
    println!("cargo:rerun-if-changed={}", zig_dir.join("src").display());
    println!("cargo:rerun-if-changed={}", zig_dir.join("include").display());
    println!("cargo:rerun-if-changed={}", zig_dir.join("build.zig").display());
    println!("cargo:rerun-if-env-changed=ZIG");

    // Match Cargo's mode: a release build of the app gets a ReleaseFast Zig core.
    let optimize = if env::var("PROFILE").as_deref() == Ok("release") { "ReleaseFast" } else { "Debug" };

    // Tell Zig which CPU and OS Cargo is building for.
    let target = match env::var("TARGET").unwrap().as_str() {
        "aarch64-apple-darwin" => "aarch64-macos",
        "x86_64-apple-darwin" => "x86_64-macos",
        "x86_64-pc-windows-msvc" => "x86_64-windows-msvc",
        "x86_64-unknown-linux-gnu" => "x86_64-linux-gnu",
        other => panic!("core-zig-rs: no Zig target set up for Rust target {other}"),
    };

    let status = Command::new(find_zig(&manifest_dir))
        .current_dir(&zig_dir)
        .arg("build")
        .arg(format!("-Doptimize={optimize}"))
        .arg(format!("-Dtarget={target}"))
        .arg("--prefix")
        .arg(&out_dir)
        .arg("--cache-dir")
        .arg(out_dir.join("zig-cache"))
        .status()
        .expect("could not run zig: is it installed? See prototypes/core-test/README.md");
    assert!(status.success(), "zig build failed");

    println!("cargo:rustc-link-search=native={}", out_dir.join("lib").display());
    println!("cargo:rustc-link-lib=static=notestorm_core_zig");
}

fn find_zig(manifest_dir: &Path) -> PathBuf {
    if let Ok(zig) = env::var("ZIG") {
        return PathBuf::from(zig);
    }
    let local = manifest_dir.join("../../../.tools/zig/zig");
    if local.exists() {
        return local;
    }
    PathBuf::from("zig")
}
