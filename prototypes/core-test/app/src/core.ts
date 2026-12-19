// The one door from the web page to the core (the plan's `core.ts`).
// The page never calls Tauri or WebAssembly directly; it calls these functions.
//
// - In the desktop app, each function calls a Tauri command (Rust core, native).
// - In a browser, each function messages a Web Worker that runs the same Rust
//   core compiled to WebAssembly, with the notes kept in OPFS.

import { invoke } from "@tauri-apps/api/core";

export type StormInfo = {
  notes: number;
  links: number;
  broken_links: number;
  words: number;
  open_ms: number;
  // Only in the browser:
  read_ms?: number;
  index_ms?: number;
  wasm_memory_bytes?: number;
};
export type Hit = { path: string; title: string; score: number };
export type SearchResult = { hits: Hit[]; search_ms: number };

/** True inside the Tauri desktop app, false in a plain browser tab. */
export const isDesktop = "__TAURI_INTERNALS__" in window;

// The browser path loads only when needed, so the desktop app never starts the worker.
const web = isDesktop ? null : import("./web/web-core");
async function webCall<T>(type: string, ...args: unknown[]): Promise<T> {
  return (await web!).call<T>(type, ...args);
}

/** Which core is running, for the badge at the top of the page. */
export async function coreName(): Promise<string> {
  if (isDesktop) return (await invoke<{ core: string }>("app_info")).core;
  return "Rust (WebAssembly)";
}

/** Desktop: the generated test Storm's folder, to fill in the path box. */
export async function defaultStormPath(): Promise<string> {
  if (!isDesktop) return "";
  return (await invoke<{ default_storm: string }>("app_info")).default_storm;
}

/** Desktop only: open a folder on disk. */
export function openStorm(path: string): Promise<StormInfo> {
  return invoke("open_storm", { path });
}

/** Browser only: copy the files of a picked folder into the browser's storage. */
export function importFolder(files: FileList): Promise<{ files: number; import_ms: number }> {
  // A picked file's path starts with the folder's own name ("storm-5000/Work/a.md"); drop it.
  const list = Array.from(files).map((file) => ({
    path: file.webkitRelativePath.split("/").slice(1).join("/"),
    file,
  }));
  return webCall("importFiles", list);
}

/** Browser only: open the Storm stored in the browser. */
export function openStoredStorm(): Promise<StormInfo> {
  return webCall("open");
}

export function search(query: string, limit = 50): Promise<SearchResult> {
  if (isDesktop) return invoke("search", { query, limit });
  return webCall("search", query, limit);
}

export function backlinks(path: string): Promise<string[]> {
  if (isDesktop) return invoke("backlinks", { path });
  return webCall("backlinks", path);
}

/** Browser only, for the benchmark page. */
export const webBench = {
  importFromUrl: (base: string) => webCall<{ files: number; import_ms: number }>("importFromUrl", base),
  benchSearch: (queries: string[], repeats: number, limit: number) =>
    webCall<{ median_ms: number; p95_ms: number }>("benchSearch", queries, repeats, limit),
};
