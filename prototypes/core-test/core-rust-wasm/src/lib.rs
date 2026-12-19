//! The Rust core, wrapped for the browser.
//!
//! In the browser the core cannot read files itself, so the web page reads
//! the notes (from OPFS, the browser's private storage) and hands them over
//! as two lists: paths and texts. Everything else is the same Rust core the
//! desktop app uses, so both give the same answers.
//!
//! `#[wasm_bindgen]` marks what JavaScript can call. The `wasm-bindgen` tool
//! then writes the matching JavaScript (see app/package.json, `build:wasm`).

use notestorm_core_rust::Storm;
use wasm_bindgen::prelude::*;

/// One search result, as JavaScript sees it.
#[wasm_bindgen(getter_with_clone)]
pub struct Hit {
    pub path: String,
    pub title: String,
    pub score: u32,
}

/// A Storm held in WebAssembly memory.
#[wasm_bindgen]
pub struct WebStorm {
    inner: Storm,
}

#[wasm_bindgen]
impl WebStorm {
    /// Build the index from notes the page has read. `paths[i]` goes with `texts[i]`.
    #[wasm_bindgen(constructor)]
    pub fn new(paths: Vec<String>, texts: Vec<String>) -> WebStorm {
        let files = paths.into_iter().zip(texts).collect();
        WebStorm { inner: Storm::from_files(files) }
    }

    #[wasm_bindgen(js_name = noteCount)]
    pub fn note_count(&self) -> usize {
        self.inner.note_count()
    }

    #[wasm_bindgen(js_name = linkCount)]
    pub fn link_count(&self) -> usize {
        self.inner.link_count()
    }

    #[wasm_bindgen(js_name = brokenLinkCount)]
    pub fn broken_link_count(&self) -> usize {
        self.inner.broken_link_count()
    }

    #[wasm_bindgen(js_name = termCount)]
    pub fn term_count(&self) -> usize {
        self.inner.term_count()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        self.inner
            .search(query, limit)
            .into_iter()
            .map(|h| Hit { path: h.path, title: h.title, score: h.score })
            .collect()
    }

    pub fn backlinks(&self, path: &str) -> Vec<String> {
        self.inner.backlinks(path)
    }
}

/// How much memory the WebAssembly module holds, in bytes. WebAssembly memory
/// only grows, never shrinks, so this is also the peak.
#[wasm_bindgen(js_name = memoryBytes)]
pub fn memory_bytes() -> usize {
    core::arch::wasm32::memory_size(0) * 65536
}
