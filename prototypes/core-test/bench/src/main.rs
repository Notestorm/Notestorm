//! Measures both cores on the same test Storm.
//!
//!   cargo run --release -p notestorm-bench -- [STORM_FOLDER]
//!
//! For each core it reports: time to open the Storm and build the index,
//! search time for two-word queries, and peak memory. It also checks that
//! both cores give exactly the same answers.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use notestorm_core_rust as rust_core;
use notestorm_core_zig as zig_core;

const OPEN_RUNS: usize = 7;
const SEARCH_REPEATS: usize = 20;
const SEARCH_LIMIT: usize = 50;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Child-process mode, used to measure memory: open one Storm with one
    // core, then print the process's peak memory and exit.
    if args.get(1).map(String::as_str) == Some("--memory") {
        let core = args[2].as_str();
        let storm = PathBuf::from(&args[3]);
        let before = peak_memory_bytes();
        match core {
            "rust" => drop(std::hint::black_box(rust_core::Storm::open(&storm).unwrap())),
            "zig" => drop(std::hint::black_box(zig_core::Storm::open(&storm).unwrap())),
            _ => panic!("unknown core {core}"),
        }
        println!("{} {}", before, peak_memory_bytes());
        return;
    }

    // Dump mode: write every search result (and the first hit's backlinks)
    // in the same format the browser benchmark saves, so the two can be compared.
    if args.get(1).map(String::as_str) == Some("--dump") {
        let out = PathBuf::from(&args[2]);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/storm-5000");
        let storm = rust_core::Storm::open(&dir).unwrap();
        let queries = std::fs::read_to_string(dir.join(".notestorm/queries.txt")).unwrap();
        let mut text = String::new();
        for q in queries.lines().filter(|l| !l.is_empty()) {
            let hits = storm.search(q, SEARCH_LIMIT);
            for h in &hits {
                text.push_str(&format!("{q}\t{}\t{}\t{}\n", h.path, h.title, h.score));
            }
            if let Some(first) = hits.first() {
                for from in storm.backlinks(&first.path) {
                    text.push_str(&format!("{q}\tbacklink\t{from}\n"));
                }
            }
        }
        std::fs::write(&out, text).unwrap();
        println!("Wrote {}", out.display());
        return;
    }

    let storm_dir = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata/storm-5000"));
    if !storm_dir.exists() {
        eprintln!("No Storm at {}. Make one with: node testdata/generate-storm.mjs", storm_dir.display());
        std::process::exit(1);
    }
    let queries: Vec<String> = std::fs::read_to_string(storm_dir.join(".notestorm/queries.txt"))
        .expect("read .notestorm/queries.txt")
        .lines()
        .map(str::to_string)
        .collect();

    println!("Storm: {}", storm_dir.display());
    println!();

    // ---- Do the two cores agree? ----
    let r = rust_core::Storm::open(&storm_dir).unwrap();
    let z = zig_core::Storm::open(&storm_dir).unwrap();
    println!(
        "Notes {}, links {}, broken links {}, distinct words {}",
        r.note_count(),
        r.link_count(),
        r.broken_link_count(),
        r.term_count()
    );
    let mut agree = r.note_count() == z.note_count()
        && r.link_count() == z.link_count()
        && r.broken_link_count() == z.broken_link_count()
        && r.term_count() == z.term_count();
    let mut checked_hits = 0;
    for q in &queries {
        let a = r.search(q, SEARCH_LIMIT);
        let b = z.search(q, SEARCH_LIMIT);
        checked_hits += a.len();
        let same = a.len() == b.len()
            && a.iter().zip(&b).all(|(x, y)| x.path == y.path && x.title == y.title && x.score == y.score);
        if !same {
            println!("  DIFFERENT results for {q:?}");
            agree = false;
        }
        for hit in a.iter().take(3) {
            if r.backlinks(&hit.path) != z.backlinks(&hit.path) {
                println!("  DIFFERENT backlinks for {}", hit.path);
                agree = false;
            }
        }
    }
    println!(
        "Cores agree: {} ({} queries, {} hits compared)",
        if agree { "yes" } else { "NO" },
        queries.len(),
        checked_hits
    );
    drop(r);
    drop(z);
    println!();

    // ---- Speed and memory ----
    println!("{:<6} {:>12} {:>14} {:>14} {:>14}", "core", "open+index", "search median", "search p95", "peak memory");
    for core in ["rust", "zig"] {
        let open = time_open(core, &storm_dir);
        let (median, p95) = time_search(core, &storm_dir, &queries);
        let memory = measure_memory(core, &storm_dir);
        println!(
            "{:<6} {:>9.0} ms {:>11.3} ms {:>11.3} ms {:>11.1} MB",
            core,
            ms(open),
            ms(median),
            ms(p95),
            memory as f64 / 1e6
        );
    }
}

/// Median time to open the Storm (read files, parse links, build the index).
fn time_open(core: &str, dir: &Path) -> Duration {
    let mut times = Vec::new();
    for _ in 0..OPEN_RUNS {
        let start = Instant::now();
        match core {
            "rust" => drop(std::hint::black_box(rust_core::Storm::open(dir).unwrap())),
            _ => drop(std::hint::black_box(zig_core::Storm::open(dir).unwrap())),
        }
        times.push(start.elapsed());
    }
    times.sort();
    times[times.len() / 2]
}

/// Median and 95th-percentile time of one search, over every query.
fn time_search(core: &str, dir: &Path, queries: &[String]) -> (Duration, Duration) {
    let rust_storm;
    let zig_storm;
    let search: Box<dyn Fn(&str) -> usize> = if core == "rust" {
        rust_storm = rust_core::Storm::open(dir).unwrap();
        Box::new(|q| rust_storm.search(q, SEARCH_LIMIT).len())
    } else {
        zig_storm = zig_core::Storm::open(dir).unwrap();
        Box::new(|q| zig_storm.search(q, SEARCH_LIMIT).len())
    };
    let mut times = Vec::new();
    for _ in 0..SEARCH_REPEATS {
        for q in queries {
            let start = Instant::now();
            std::hint::black_box(search(q));
            times.push(start.elapsed());
        }
    }
    times.sort();
    (times[times.len() / 2], times[times.len() * 95 / 100])
}

/// Extra peak memory used by opening the Storm, measured in a fresh process
/// so the two cores cannot affect each other.
fn measure_memory(core: &str, dir: &Path) -> u64 {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--memory", core])
        .arg(dir)
        .output()
        .expect("run memory child");
    let text = String::from_utf8_lossy(&out.stdout);
    let mut nums = text.split_whitespace().map(|n| n.parse::<u64>().unwrap());
    let before = nums.next().unwrap();
    let after = nums.next().unwrap();
    after - before
}

/// The most memory this process has used so far (macOS reports bytes,
/// Linux reports kilobytes).
fn peak_memory_bytes() -> u64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    let raw = usage.ru_maxrss as u64;
    if cfg!(target_os = "macos") {
        raw
    } else {
        raw * 1024
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}
