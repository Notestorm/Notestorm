// The browser benchmark (bench.html). It copies the generated test Storm from
// the dev server into OPFS, opens it, times searches, and sends the numbers
// (plus every search result, to compare with the desktop core) back to the
// dev server, which saves them in results/.

import * as core from "../core";

const log = document.getElementById("log")!;
function say(line: string) {
  fetch("/bench-log", { method: "POST", body: line }); // also show it in the dev server's log
  log.textContent = (log.textContent === "Starting…" ? "" : log.textContent + "\n") + line;
}

const OPEN_RUNS = 5;
const SEARCH_REPEATS = 200;
const LIMIT = 50;

function median(values: number[]) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

async function run() {
  const browser = navigator.userAgent;
  say(browser);

  // The .wasm file's size, as served.
  const wasmUrl = new URL("./pkg/notestorm_core_wasm_bg.wasm", import.meta.url);
  const wasmBytes = (await (await fetch(wasmUrl)).arrayBuffer()).byteLength;
  say(`.wasm file: ${(wasmBytes / 1024).toFixed(0)} KB`);

  const imported = await core.webBench.importFromUrl("/test-storm/");
  say(`Imported ${imported.files} notes into OPFS in ${imported.import_ms.toFixed(0)} ms`);

  const opens: core.StormInfo[] = [];
  for (let i = 0; i < OPEN_RUNS; i++) opens.push(await core.openStoredStorm());
  const last = opens[opens.length - 1];
  const open = {
    open_ms: median(opens.map((o) => o.open_ms)),
    read_ms: median(opens.map((o) => o.read_ms!)),
    index_ms: median(opens.map((o) => o.index_ms!)),
  };
  say(`Notes ${last.notes}, links ${last.links}, broken ${last.broken_links}, words ${last.words}`);
  say(`Open (median of ${OPEN_RUNS}): ${open.open_ms.toFixed(0)} ms = read ${open.read_ms.toFixed(0)} ms + index ${open.index_ms.toFixed(0)} ms`);
  say(`WebAssembly memory: ${(last.wasm_memory_bytes! / 1e6).toFixed(1)} MB`);

  const queries = (await (await fetch("/test-storm/.notestorm/queries.txt")).text()).split("\n").filter(Boolean);
  const timing = await core.webBench.benchSearch(queries, SEARCH_REPEATS, LIMIT);
  say(`Search: median ${timing.median_ms.toFixed(3)} ms, p95 ${timing.p95_ms.toFixed(3)} ms`);

  // Every result, one line per hit, to compare with the desktop core.
  const lines: string[] = [];
  for (const q of queries) {
    const result = await core.search(q, LIMIT);
    for (const h of result.hits) lines.push(`${q}\t${h.path}\t${h.title}\t${h.score}`);
    if (result.hits.length > 0) {
      for (const from of await core.backlinks(result.hits[0].path)) lines.push(`${q}\tbacklink\t${from}`);
    }
  }

  const report = {
    browser,
    wasm_file_bytes: wasmBytes,
    import_ms: imported.import_ms,
    ...open,
    notes: last.notes,
    links: last.links,
    broken_links: last.broken_links,
    words: last.words,
    wasm_memory_bytes: last.wasm_memory_bytes,
    search_median_ms: timing.median_ms,
    search_p95_ms: timing.p95_ms,
  };
  await fetch("/bench-results", { method: "POST", body: JSON.stringify({ report, results: lines.join("\n") + "\n" }) });
  say("Saved to results/. Done.");
  document.title = "DONE";
}

window.addEventListener("error", (e) => say("ERROR: " + e.message));
window.addEventListener("unhandledrejection", (e) => say("ERROR: " + e.reason));

run().catch((e) => {
  say("FAILED: " + e);
  fetch("/bench-results", { method: "POST", body: JSON.stringify({ error: String(e), browser: navigator.userAgent }) });
});
