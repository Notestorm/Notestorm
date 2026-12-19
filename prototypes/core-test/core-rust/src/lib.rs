//! Notestorm core-language test: the Rust version.
//!
//! This small library does two jobs, exactly like the Zig version next door:
//!
//! 1. `parse_links` finds `[[wikilinks]]` and `[standard](links.md)` in Markdown.
//! 2. `Storm` reads a folder of Markdown notes, builds an in-memory search
//!    index, and answers searches and backlinks.
//!
//! The rules both versions follow are written down in `../SPEC.md`.

mod links;
mod search;
mod storm;

pub use links::{parse_links, Link, LinkKind};
pub use storm::{SearchHit, Storm};
