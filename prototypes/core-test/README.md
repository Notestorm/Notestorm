# Core language test: Rust or Zig

This folder is weeks 1 to 5 of the prototype plan: the same small core written
twice, once in **Rust** and once in **Zig**, plugged into one shared **Tauri 2**
app with a search box and a results list. Everything except the core is shared,
so the comparison is fair.

Both cores do the same two jobs (the exact rules are in [SPEC.md](SPEC.md)):

1. Find `[[wikilinks]]` and `[standard](links.md)` in Markdown.
2. Read a folder of notes, build an in-memory search index, and answer
   searches and backlinks.

## What is where

| Folder | What it is | Language |
|---|---|---|
| `core-rust/` | The Rust core | Rust |
| `core-zig/` | The Zig core, plus its C interface (`src/c_api.zig`, `include/notestorm_core.h`) | Zig, C header |
| `core-zig-rs/` | Glue: builds the Zig core and wraps the C interface so Rust (and Tauri) can call it | Rust |
| `core-rust-wasm/` | The Rust core wrapped for browsers (WebAssembly) | Rust |
| `app/` | The shared Tauri app. `src/` is the web page, `src/web/` the browser-only worker, `src-tauri/` the Rust side | Svelte, TypeScript, Rust |
| `bench/` | Measures both cores on the test Storm and checks they agree | Rust |
| `testdata/` | Shared tests, the mini test Storm, and the 5,000-note Storm generator | JSON, Markdown, JavaScript |
| `tools/count-lines.sh` | Counts lines of code, including glue | Bash |

### How the app reaches each core

```
Svelte page ──invoke()──▶ Tauri commands (app/src-tauri/src/lib.rs)
                                │
               ┌────────────────┴─────────────────┐
         Rust core                        core-zig-rs (Rust glue)
       (a normal Rust                          │  calls C functions
        library)                         notestorm_core.h
                                               │
                                          Zig core
```

## One-time setup

You need Xcode (already installed), Node (already installed), Rust and Zig.

**Rust**, with the official installer. It installs into your home folder.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
```

Then open a new terminal (or run `source ~/.cargo/env`) so `cargo` is found.

**Zig 0.17.1**, pinned. It goes into `.tools/zig/` at the top of the repo, and
the build finds it there automatically.

```bash
cd ~/dev/Notestorm && mkdir -p .tools && curl -L https://ziglang.org/download/0.17.1/zig-aarch64-macos-0.17.1.tar.xz | tar -xJ -C .tools && mv .tools/zig-aarch64-macos-0.17.1 .tools/zig
```

**The app's web packages** (Tauri CLI, Svelte, Vite), into `app/node_modules`:

```bash
cd ~/dev/Notestorm/prototypes/core-test/app && npm install
```

**The 5,000-note test Storm** (about 9.5 MB, not stored in git):

```bash
cd ~/dev/Notestorm/prototypes/core-test && node testdata/generate-storm.mjs
```

## Run the tests

Both cores run the same tests from `testdata/` (link cases, plus searches and
backlinks on `testdata/mini-storm`).

```bash
cd ~/dev/Notestorm/prototypes/core-test && cargo test -p notestorm-core-rust -p notestorm-core-zig
```

The Zig core also has its own Zig tests, which check for memory leaks too:

```bash
cd ~/dev/Notestorm/prototypes/core-test/core-zig && ../../../.tools/zig/zig build test
```

## Run the app

With the Rust core:

```bash
cd ~/dev/Notestorm/prototypes/core-test/app && npm run app:rust
```

With the Zig core:

```bash
cd ~/dev/Notestorm/prototypes/core-test/app && npm run app:zig
```

The first run compiles a lot and takes a few minutes; later runs are quick.
The window opens with the test Storm's folder filled in. Click **Open Storm**,
type in the search box, and click a result to see its backlinks. The badge at
the top says which core is running.

## Run in a browser

The same page runs in Chrome and Firefox (and their forks), with the Rust core
compiled to WebAssembly. The notes are kept in the browser's private storage
(OPFS), so you import a folder once and it stays there.

```bash
cd ~/dev/Notestorm/prototypes/core-test/app && npm run web
```

Then open http://localhost:1420 in Chrome or Firefox. Click **Import a
folder…**, pick `testdata/storm-5000` (or any folder of notes), and wait while
it copies the files in. Next time, **Open stored Storm** opens it straight away.
The badge says "Rust (WebAssembly) core".

`npm run web` rebuilds the WebAssembly file first. That needs the WebAssembly
target and the wasm-bindgen tool (one-time setup):

```bash
rustup target add wasm32-unknown-unknown && cargo install wasm-bindgen-cli --version 0.2.130 --locked
```

How it fits together:

- `core-rust-wasm/` wraps the Rust core for the browser (about 60 lines).
- `app/src/web/core-worker.ts` runs in a Web Worker: it copies imported files
  into OPFS, reads them back, and calls the WebAssembly core.
- `app/src/core.ts` is still the one door: in the desktop app it calls Tauri,
  in a browser it calls the worker. The Svelte page does not know which.

### Browser benchmark

With `npm run web` running, open http://localhost:1420/bench.html in each
browser. It imports the 5,000-note Storm, opens it 5 times, times 200 searches,
and saves the numbers to `results/web-chrome.json` or `results/web-firefox.json`.
To check the browser gives exactly the desktop's answers:

```bash
cd ~/dev/Notestorm/prototypes/core-test && cargo run --release -p notestorm-bench -- --dump results/desktop-results.raw && cmp results/desktop-results.raw results/web-chrome-results.raw && echo "Same results"
```

## Measure

Speed, memory and whether the two cores agree:

```bash
cd ~/dev/Notestorm/prototypes/core-test && cargo run --release -p notestorm-bench
```

App size: build both apps, then look at the `.dmg` and `.app` sizes.

```bash
cd ~/dev/Notestorm/prototypes/core-test/app && npm run build:rust && npm run build:zig
```

Lines of code and glue:

```bash
cd ~/dev/Notestorm/prototypes/core-test && tools/count-lines.sh
```

Results and the comparison are in [RESULTS.md](RESULTS.md).

## Licence

Apache-2.0. Commits are signed off under the Developer Certificate of Origin
(`git commit -s`).
