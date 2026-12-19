// The one door from the web page to the core (the plan's `core.ts`).
// The page never calls Tauri directly; it calls these functions.
// Later, a WebAssembly version of these same functions can run in a browser.

import { invoke } from "@tauri-apps/api/core";

export type AppInfo = { core: string; default_storm: string };
export type StormInfo = { notes: number; links: number; broken_links: number; words: number; open_ms: number };
export type Hit = { path: string; title: string; score: number };
export type SearchResult = { hits: Hit[]; search_ms: number };

export function appInfo(): Promise<AppInfo> {
  return invoke("app_info");
}

export function openStorm(path: string): Promise<StormInfo> {
  return invoke("open_storm", { path });
}

export function search(query: string, limit = 50): Promise<SearchResult> {
  return invoke("search", { query, limit });
}

export function backlinks(path: string): Promise<string[]> {
  return invoke("backlinks", { path });
}
