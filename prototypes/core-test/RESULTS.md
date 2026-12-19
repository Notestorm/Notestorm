# Core language test: first results

Measured on 2026-12-18 on Athindra's Mac (Apple silicon, 16 GB), macOS desktop
only. Rust 1.100.1, Zig 0.17.1, Tauri 2.13. Test Storm: 5,000 generated notes,
9.5 MB, 20,081 links (953 broken on purpose), 11,614 distinct words.

**Short version:** both cores are far inside every target in the plan, and they
give identical answers. Zig opens the Storm about 20% faster; Rust uses about
25% less memory, gives a slightly smaller app, and needs no glue code at all.
The speed and size gaps are near the plan's "under 20% counts as a tie" line,
so on the plan's own rule, **ease of writing decides**, and the glue-code gap
(0 lines vs 366) points that way toward Rust. The WebAssembly half of the test
is not done yet (see "Not measured yet").

## Decision

**Decided 2026-12-18: the prototype's core is written in Rust.** Athindra
chose Rust because it is more mature (Zig is not yet 1.0) and works directly
with Tauri, with no C header or glue code. The Zig core stays in this folder
for reference but is no longer developed. Record this in the master plan's
ADR-014.

## Numbers

| Measure | Rust core | Zig core | Plan target |
|---|---|---|---|
| Open the Storm and build the index (median of 7, 4 runs of the benchmark) | 190–250 ms | 150–195 ms | under 10 s |
| Search, two-word query, median (200 queries × 20) | 0.013 ms | 0.016 ms | under 100 ms |
| Search, 95th percentile | 0.02–0.04 ms | 0.025–0.035 ms | |
| Peak memory while opening | 30.8 MB | 39.9 MB | under 200 MB |
| App binary | 5.03 MB | 5.40 MB | |
| `.app` bundle | 4.89 MiB | 5.24 MiB | |
| `.dmg` installer | 2.08 MiB | 2.23 MiB | under 15 MB |
| Do the cores agree? | yes: same counts, same results for all 200 queries, same backlinks | | |

Open times vary by about 25% from run to run (disk cache, other apps), so
treat them as ranges. Zig was faster in every run.

## Browser (WebAssembly)

Added 2026-12-18. The Rust core compiled to WebAssembly, run in a Web Worker,
with the notes in OPFS. Same 5,000-note test Storm, same 200 queries.

| Measure | Chrome 158 | Firefox 160 (Zen) | Plan target |
|---|---|---|---|
| `.wasm` file | 102 KB (34 KB gzipped) | same file | |
| Whole web app (HTML, JS, CSS, `.wasm`) | 165 KB (55 KB gzipped) | same | |
| Open the Storm: read from OPFS + build the index (median of 5) | 591 ms (471 + 123) | 622 ms (491 + 132) | under 20 s |
| Search, two-word query, median | 0.014 ms | 0.045 ms | under 100 ms |
| Search, 95th percentile | 0.019 ms | 0.08 ms | |
| WebAssembly memory after opening | 26.5 MB | 26.5 MB | under 200 MB |
| Same answers as the desktop core? | yes, every result and backlink | yes | must match |
| One-time import of the test Storm into OPFS | 6.2 s | 17.4 s | |

- **Indexing in WebAssembly is quick**: about 125 ms in both browsers (the
  desktop app's whole open, file reading included, is about 210 ms). Most of
  the browser's open time is reading 5,000 files out of OPFS.
  Reading 64 files at a time made that about 3 times faster than one at a time.
- **Firefox's search times are rough.** Firefox rounds its timer much more
  coarsely than Chrome, so its numbers are averages over 200 runs of each query
  and may overstate the gap. Both are thousands of times under the target.
- **Import** here fetches the files from the dev server, then writes them into
  OPFS. A real folder upload skips the fetch, so it should be quicker; I could
  only test that path with a few files, not the whole Storm.
- **Memory** is the WebAssembly module's memory, which only grows, so it is the
  peak. It does not count the page's own JavaScript memory.
- Firefox needed one fix: the page now waits for the worker to say it is ready
  before sending it work. Without that, Firefox never answered.

## Glue code

Lines of code, not counting blank lines or comments (`tools/count-lines.sh`):

| Part | Lines |
|---|---|
| Rust core | 497 |
| Zig core (without its tests and C interface) | 635 |
| Glue for the Rust core | **0**: Tauri calls it as a normal Rust library |
| Glue for the Zig core | **366** |
| · C exports (`core-zig/src/c_api.zig`) | 116 |
| · C header (`core-zig/include/notestorm_core.h`) | 52 |
| · Rust bindings and safe wrapper (`core-zig-rs/src/lib.rs`) | 154 |
| · Rust build script that runs `zig build` (`core-zig-rs/build.rs`) | 44 |
| Shared Tauri commands (same for both) | 82 |
| Shared Svelte page and `core.ts` (same for both) | 141 |

The test core has only about 10 functions. The full core in the plan has more
(open, read, save, backlinks, broken links, rename later), and the Zig glue
grows with every function and every type that crosses the boundary. Each one
needs a C struct, a matching Rust struct, a free function, and `unsafe` code
that the Rust compiler cannot check.

## Ease of writing

These are notes from writing both versions. **Athindra's own notes should
replace or join these**: the plan says ease of writing means *your* hours and
*your* confusion, and you have not written either version yet.

**Rust**

- The data here is simple (owned strings, lists of numbers), so ownership rules
  never got in the way. Borrowing helped: word counts borrow from the note's
  text without copying.
- The standard library had everything: sorting, hash maps, binary search,
  splitting text. No outside packages in the core.
- Freeing memory is automatic. Nothing in the core frees anything by hand.
- Tests are built in (`cargo test`), and the shared test file is pulled in with
  one `include!` line.

**Zig**

- The code reads plainly: there are no hidden calls, and every allocation is
  visible.
- Every function that allocates takes an allocator, and every allocation needs
  a matching free or `errdefer` on the error path. That is about 130 more lines
  than Rust for the same work, mostly this bookkeeping.
- The test allocator caught leaks for free, which is a real strength.
- The simple Zig habit (put everything in one arena and free it at once) cost
  extra memory: the first version used 47.7 MB. Moving the search lists out of
  the arena brought it to 39.9 MB, but made the code a little more careful.
- Zig 0.17 file reading takes an `Io` object everywhere. Keeping all file code
  in `storage.zig` (as the plan suggests) meant that was one file.
- `build.zig` needed extra plumbing to let tests read the shared JSON files
  outside the Zig folder, and Zig's build API changed between 0.16 and 0.17
  (one function used in 0.16 examples no longer exists).
- Calling Zig from Tauri needs the C header and the Rust glue above, so a Zig
  core means writing and maintaining some Rust anyway.

## Not measured yet

- **WebAssembly for the Zig core.** Only the Rust core was built for browsers,
  since Rust was chosen before the browser work started.
- **The app by hand.** Both apps build and launch, but I could not click
  through them from here. Please try `npm run app:rust` and `npm run app:zig`
  (see README.md) and check that opening the Storm, searching and backlinks
  work in both.
- **Athindra's ease-of-writing notes**, as above.

## How these were taken

- Speed, memory and agreement: `cargo run --release -p notestorm-bench`
  (`bench/src/main.rs`). Memory is the rise in the process's peak memory while
  opening the Storm, measured in a fresh process for each core.
- App sizes: `npm run build:rust` and `npm run build:zig` in `app/`, release
  builds with link-time optimisation and stripped symbols. The Zig core is built
  `ReleaseFast`.
