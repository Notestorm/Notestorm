//! The Tauri side of the shared app. It is the same for both cores: the only
//! difference is which crate is called `core` below.
//!
//! Each `#[tauri::command]` function can be called from the web page with
//! `invoke("name", { ...arguments })` (see ../../src/core.ts).

use std::path::PathBuf;
use std::sync::RwLock;
use std::time::Instant;

use serde::Serialize;

// Pick the core at compile time. `--features zig-core` switches to Zig.
#[cfg(feature = "zig-core")]
use notestorm_core_zig as core;
#[cfg(feature = "zig-core")]
const CORE_NAME: &str = "Zig";

#[cfg(not(feature = "zig-core"))]
use notestorm_core_rust as core;
#[cfg(not(feature = "zig-core"))]
const CORE_NAME: &str = "Rust";

/// The open Storm, shared by all commands. `None` until one is opened.
struct AppState {
    storm: RwLock<Option<core::Storm>>,
}

#[derive(Serialize)]
struct AppInfo {
    core: &'static str,
    default_storm: String,
}

#[derive(Serialize)]
struct StormInfo {
    notes: usize,
    links: usize,
    broken_links: usize,
    words: usize,
    open_ms: f64,
}

#[derive(Serialize)]
struct Hit {
    path: String,
    title: String,
    score: u32,
}

#[derive(Serialize)]
struct SearchResult {
    hits: Vec<Hit>,
    search_ms: f64,
}

/// Which core this build uses, and where the generated test Storm is.
#[tauri::command]
fn app_info() -> AppInfo {
    let default_storm = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/storm-5000");
    let default_storm = default_storm.canonicalize().unwrap_or(default_storm);
    AppInfo { core: CORE_NAME, default_storm: default_storm.display().to_string() }
}

/// Open a folder of notes and build the index.
#[tauri::command]
fn open_storm(path: String, state: tauri::State<AppState>) -> Result<StormInfo, String> {
    let start = Instant::now();
    let storm = core::Storm::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    let info = StormInfo {
        notes: storm.note_count(),
        links: storm.link_count(),
        broken_links: storm.broken_link_count(),
        words: storm.term_count(),
        open_ms: start.elapsed().as_secs_f64() * 1000.0,
    };
    *state.storm.write().unwrap() = Some(storm);
    Ok(info)
}

#[tauri::command]
fn search(query: String, limit: usize, state: tauri::State<AppState>) -> Result<SearchResult, String> {
    let guard = state.storm.read().unwrap();
    let storm = guard.as_ref().ok_or("No Storm is open")?;
    let start = Instant::now();
    let hits = storm.search(&query, limit);
    let search_ms = start.elapsed().as_secs_f64() * 1000.0;
    let hits = hits.into_iter().map(|h| Hit { path: h.path, title: h.title, score: h.score }).collect();
    Ok(SearchResult { hits, search_ms })
}

#[tauri::command]
fn backlinks(path: String, state: tauri::State<AppState>) -> Result<Vec<String>, String> {
    let guard = state.storm.read().unwrap();
    let storm = guard.as_ref().ok_or("No Storm is open")?;
    Ok(storm.backlinks(&path))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState { storm: RwLock::new(None) })
        .invoke_handler(tauri::generate_handler![app_info, open_storm, search, backlinks])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri app");
}
