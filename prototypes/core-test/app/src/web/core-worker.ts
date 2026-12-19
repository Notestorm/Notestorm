// The browser half of the core. It runs in a Web Worker (a background thread),
// so indexing never freezes the page.
//
// The worker keeps the Storm's files in OPFS, the browser's private storage
// for this site, under a folder called "storm". It reads them from there and
// hands them to the Rust core, compiled to WebAssembly (./pkg, made by
// `npm run build:wasm`).
//
// The page talks to the worker with messages: { id, type, args } goes in,
// { id, ok, value } or { id, ok: false, error } comes back. See ./web-core.ts.

import init, { WebStorm, memoryBytes } from "./pkg/notestorm_core_wasm.js";

const STORM_FOLDER = "storm";
let storm: WebStorm | null = null;
const ready = init(); // loads and compiles the .wasm file once

type FileToStore = { path: string; file: Blob };

// ---- Writing into OPFS -------------------------------------------------------

async function stormRoot(create: boolean): Promise<FileSystemDirectoryHandle> {
  const root = await navigator.storage.getDirectory();
  return root.getDirectoryHandle(STORM_FOLDER, { create });
}

/** Delete the stored Storm, if any. */
async function clearStorm() {
  const root = await navigator.storage.getDirectory();
  try {
    await root.removeEntry(STORM_FOLDER, { recursive: true });
  } catch {
    // nothing stored yet
  }
  storm?.free();
  storm = null;
}

/** Write files into OPFS. Folders are made as needed. */
async function storeFiles(files: FileToStore[]): Promise<number> {
  const top = await stormRoot(true);
  const folders = new Map<string, FileSystemDirectoryHandle>([["", top]]);

  async function folderFor(path: string): Promise<FileSystemDirectoryHandle> {
    const slash = path.lastIndexOf("/");
    const dirPath = slash < 0 ? "" : path.slice(0, slash);
    let dir = folders.get(dirPath);
    if (dir) return dir;
    const parent = await folderFor(dirPath);
    dir = await parent.getDirectoryHandle(dirPath.slice(dirPath.lastIndexOf("/") + 1), { create: true });
    folders.set(dirPath, dir);
    return dir;
  }

  let stored = 0;
  for (const { path, file } of files) {
    const dir = await folderFor(path);
    const handle = await dir.getFileHandle(path.slice(path.lastIndexOf("/") + 1), { create: true });
    // The fast, synchronous file access that only workers get.
    // (TypeScript's page types don't list it, hence `as any`.)
    const access = await (handle as any).createSyncAccessHandle();
    access.truncate(0);
    access.write(new Uint8Array(await file.arrayBuffer()), { at: 0 });
    access.close();
    stored++;
  }
  return stored;
}

/** Import from a folder the person picked (folder upload). */
async function importFiles(files: FileToStore[]) {
  const start = performance.now();
  await clearStorm();
  const count = await storeFiles(files.filter((f) => keepPath(f.path)));
  return { files: count, import_ms: performance.now() - start };
}

/** Import the generated test Storm from the dev server (used by the benchmark). */
async function importFromUrl(base: string) {
  const start = performance.now();
  await clearStorm();
  const list = (await (await fetch(base + "files.txt")).text()).split("\n").filter(Boolean);
  const files: FileToStore[] = [];
  // Fetch 32 at a time.
  for (let i = 0; i < list.length; i += 32) {
    const batch = list.slice(i, i + 32);
    const blobs = await Promise.all(
      batch.map((p) => fetch(base + p.split("/").map(encodeURIComponent).join("/")).then((r) => r.blob())),
    );
    batch.forEach((path, j) => files.push({ path, file: blobs[j] }));
  }
  const count = await storeFiles(files.filter((f) => keepPath(f.path)));
  return { files: count, import_ms: performance.now() - start };
}

/** Same rule as the core (SPEC.md): only .md files, nothing whose name starts with "." */
function keepPath(path: string): boolean {
  return path.endsWith(".md") && !path.split("/").some((part) => part.startsWith("."));
}

// ---- Opening the Storm ---------------------------------------------------------

/** Read every note from OPFS, then build the index in WebAssembly. */
async function open() {
  await ready;
  const start = performance.now();
  const paths: string[] = [];
  const handles: FileSystemFileHandle[] = [];

  async function walk(dir: FileSystemDirectoryHandle, prefix: string) {
    // `entries()` is in every current browser but not yet in TypeScript's types.
    for await (const [name, handle] of (dir as any).entries() as AsyncIterable<[string, FileSystemHandle]>) {
      const path = prefix ? `${prefix}/${name}` : name;
      if (handle.kind === "directory") {
        if (!name.startsWith(".")) await walk(handle as FileSystemDirectoryHandle, path);
      } else if (keepPath(path)) {
        paths.push(path);
        handles.push(handle as FileSystemFileHandle);
      }
    }
  }
  let top: FileSystemDirectoryHandle;
  try {
    top = await stormRoot(false);
  } catch {
    throw new Error("No Storm is stored in this browser yet. Import a folder first.");
  }
  await walk(top, "");

  // Read the files 64 at a time: each read waits on the browser, so asking
  // for many at once is several times faster than one after another.
  const texts: string[] = new Array(handles.length);
  for (let i = 0; i < handles.length; i += 64) {
    const batch = handles.slice(i, i + 64).map((h) => h.getFile().then((f) => f.text()));
    (await Promise.all(batch)).forEach((text, j) => (texts[i + j] = text));
  }
  const readDone = performance.now();

  storm?.free();
  storm = new WebStorm(paths, texts);
  const end = performance.now();

  return {
    notes: storm.noteCount(),
    links: storm.linkCount(),
    broken_links: storm.brokenLinkCount(),
    words: storm.termCount(),
    open_ms: end - start,
    read_ms: readDone - start,
    index_ms: end - readDone,
    wasm_memory_bytes: memoryBytes(),
  };
}

function requireStorm(): WebStorm {
  if (!storm) throw new Error("No Storm is open");
  return storm;
}

function search(query: string, limit: number) {
  const s = requireStorm();
  const start = performance.now();
  const found = s.search(query, limit);
  const search_ms = performance.now() - start;
  // Copy into plain objects (and free the WebAssembly ones) before sending.
  const hits = found.map((h) => {
    const hit = { path: h.path, title: h.title, score: h.score };
    h.free();
    return hit;
  });
  return { hits, search_ms };
}

/** Time searches inside the worker, so message passing is not counted.
 *  Browsers round `performance.now()` to about 0.1 ms, which is longer than one
 *  search, so each query runs `repeats` times in a row and we take the average. */
function benchSearch(queries: string[], repeats: number, limit: number) {
  const s = requireStorm();
  const times: number[] = [];
  for (const q of queries) {
    const start = performance.now();
    for (let r = 0; r < repeats; r++) {
      for (const h of s.search(q, limit)) h.free();
    }
    times.push((performance.now() - start) / repeats);
  }
  times.sort((a, b) => a - b);
  return { median_ms: times[Math.floor(times.length / 2)], p95_ms: times[Math.floor(times.length * 0.95)] };
}

const handlers: Record<string, (...args: any[]) => unknown> = {
  importFiles,
  importFromUrl,
  open,
  search,
  backlinks: (path: string) => requireStorm().backlinks(path),
  benchSearch,
  memoryBytes: async () => {
    await ready;
    return memoryBytes();
  },
};

self.onmessage = async (event: MessageEvent) => {
  const { id, type, args } = event.data;
  try {
    const value = await handlers[type](...args);
    self.postMessage({ id, ok: true, value });
  } catch (e) {
    self.postMessage({ id, ok: false, error: String(e) });
  }
};

// Tell the page we can take messages now (see web-core.ts).
self.postMessage("ready");
