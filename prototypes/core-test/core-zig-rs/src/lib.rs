//! Rust glue around the Zig core.
//!
//! Tauri is written in Rust; the Zig core speaks C. This crate has two layers:
//!
//! 1. `ffi`: Rust copies of the declarations in ../core-zig/include/notestorm_core.h.
//!    Calling these is `unsafe`, because Rust cannot check what Zig does.
//! 2. A safe wrapper with the same names and shapes as the Rust core
//!    (`parse_links`, `Storm`, `SearchHit`, ...), so the app and the tests can
//!    use either core without caring which one it is.
//!
//! Every line in this file is "glue": code the Rust core does not need.

use std::io;
use std::path::Path;

/// Same as the Rust core's `LinkKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Wiki,
    Markdown,
}

/// Same as the Rust core's `Link`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    pub target: String,
}

/// Same as the Rust core's `SearchHit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub title: String,
    pub score: u32,
}

/// The raw C interface. Must match notestorm_core.h exactly.
mod ffi {
    #[repr(C)]
    pub struct NsStr {
        pub ptr: *const u8,
        pub len: usize,
    }

    #[repr(C)]
    pub struct NsLink {
        pub kind: u8,
        pub target: NsStr,
    }

    #[repr(C)]
    pub struct NsList<T> {
        pub items: *mut T,
        pub len: usize,
    }

    #[repr(C)]
    pub struct NsSearchHit {
        pub path: NsStr,
        pub title: NsStr,
        pub score: u32,
    }

    /// Opaque: Rust never looks inside.
    #[repr(C)]
    pub struct NsStorm {
        _private: [u8; 0],
    }

    pub const NS_LINK_WIKI: u8 = 0;

    extern "C" {
        pub fn ns_parse_links(text: *const u8, text_len: usize) -> *mut NsList<NsLink>;
        pub fn ns_link_list_free(list: *mut NsList<NsLink>);

        pub fn ns_storm_open(root: *const u8, root_len: usize) -> *mut NsStorm;
        pub fn ns_storm_free(storm: *mut NsStorm);
        pub fn ns_storm_note_count(storm: *const NsStorm) -> usize;
        pub fn ns_storm_link_count(storm: *const NsStorm) -> usize;
        pub fn ns_storm_broken_link_count(storm: *const NsStorm) -> usize;
        pub fn ns_storm_term_count(storm: *const NsStorm) -> usize;

        pub fn ns_storm_search(
            storm: *const NsStorm,
            query: *const u8,
            query_len: usize,
            limit: usize,
        ) -> *mut NsList<NsSearchHit>;
        pub fn ns_search_results_free(results: *mut NsList<NsSearchHit>);

        pub fn ns_storm_backlinks(storm: *const NsStorm, path: *const u8, path_len: usize) -> *mut NsList<NsStr>;
        pub fn ns_str_list_free(list: *mut NsList<NsStr>);
    }
}

/// Copy a C string (pointer + length) into an owned Rust `String`.
///
/// Safety: `s` must point at `s.len` readable bytes.
unsafe fn to_string(s: &ffi::NsStr) -> String {
    let bytes = std::slice::from_raw_parts(s.ptr, s.len);
    String::from_utf8_lossy(bytes).into_owned()
}

/// View a C list as a Rust slice.
///
/// Safety: `list` must be a valid, non-null list returned by the core.
unsafe fn items<'a, T>(list: *mut ffi::NsList<T>) -> &'a [T] {
    let list = &*list;
    if list.len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(list.items, list.len)
    }
}

fn out_of_memory() -> ! {
    panic!("the Zig core ran out of memory")
}

/// Find every link in a Markdown note, in the order they appear.
pub fn parse_links(text: &str) -> Vec<Link> {
    unsafe {
        let list = ffi::ns_parse_links(text.as_ptr(), text.len());
        if list.is_null() {
            out_of_memory();
        }
        let links = items(list)
            .iter()
            .map(|l| Link {
                kind: if l.kind == ffi::NS_LINK_WIKI { LinkKind::Wiki } else { LinkKind::Markdown },
                target: to_string(&l.target),
            })
            .collect();
        ffi::ns_link_list_free(list); // the core frees what it allocated
        links
    }
}

/// A Storm held by the Zig core. Freed automatically when dropped.
pub struct Storm {
    raw: *mut ffi::NsStorm,
}

// The Zig core never changes a Storm after building it, and the C functions
// only read it, so sharing one between threads is safe. Tauri needs this.
unsafe impl Send for Storm {}
unsafe impl Sync for Storm {}

impl Storm {
    pub fn open(root: &Path) -> io::Result<Storm> {
        let root = root.to_str().ok_or_else(|| io::Error::other("folder path is not UTF-8"))?;
        let raw = unsafe { ffi::ns_storm_open(root.as_ptr(), root.len()) };
        if raw.is_null() {
            return Err(io::Error::other(format!("the Zig core could not open {root}")));
        }
        Ok(Storm { raw })
    }

    pub fn note_count(&self) -> usize {
        unsafe { ffi::ns_storm_note_count(self.raw) }
    }

    pub fn link_count(&self) -> usize {
        unsafe { ffi::ns_storm_link_count(self.raw) }
    }

    pub fn broken_link_count(&self) -> usize {
        unsafe { ffi::ns_storm_broken_link_count(self.raw) }
    }

    pub fn term_count(&self) -> usize {
        unsafe { ffi::ns_storm_term_count(self.raw) }
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        unsafe {
            let list = ffi::ns_storm_search(self.raw, query.as_ptr(), query.len(), limit);
            if list.is_null() {
                out_of_memory();
            }
            let hits = items(list)
                .iter()
                .map(|h| SearchHit { path: to_string(&h.path), title: to_string(&h.title), score: h.score })
                .collect();
            ffi::ns_search_results_free(list);
            hits
        }
    }

    pub fn backlinks(&self, path: &str) -> Vec<String> {
        unsafe {
            let list = ffi::ns_storm_backlinks(self.raw, path.as_ptr(), path.len());
            if list.is_null() {
                out_of_memory();
            }
            let paths = items(list).iter().map(|s| to_string(s)).collect();
            ffi::ns_str_list_free(list);
            paths
        }
    }
}

impl Drop for Storm {
    fn drop(&mut self) {
        unsafe { ffi::ns_storm_free(self.raw) }
    }
}
