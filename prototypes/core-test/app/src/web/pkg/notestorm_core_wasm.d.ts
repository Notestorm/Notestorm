/* tslint:disable */
/* eslint-disable */

/**
 * One search result, as JavaScript sees it.
 */
export class Hit {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    path: string;
    score: number;
    title: string;
}

/**
 * A Storm held in WebAssembly memory.
 */
export class WebStorm {
    free(): void;
    [Symbol.dispose](): void;
    backlinks(path: string): string[];
    brokenLinkCount(): number;
    linkCount(): number;
    /**
     * Build the index from notes the page has read. `paths[i]` goes with `texts[i]`.
     */
    constructor(paths: string[], texts: string[]);
    noteCount(): number;
    search(query: string, limit: number): Hit[];
    termCount(): number;
}

/**
 * How much memory the WebAssembly module holds, in bytes. WebAssembly memory
 * only grows, never shrinks, so this is also the peak.
 */
export function memoryBytes(): number;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_get_hit_path: (a: number) => [number, number];
    readonly __wbg_get_hit_score: (a: number) => number;
    readonly __wbg_get_hit_title: (a: number) => [number, number];
    readonly __wbg_hit_free: (a: number, b: number) => void;
    readonly __wbg_set_hit_path: (a: number, b: number, c: number) => void;
    readonly __wbg_set_hit_score: (a: number, b: number) => void;
    readonly __wbg_set_hit_title: (a: number, b: number, c: number) => void;
    readonly __wbg_webstorm_free: (a: number, b: number) => void;
    readonly memoryBytes: () => number;
    readonly webstorm_backlinks: (a: number, b: number, c: number) => [number, number];
    readonly webstorm_brokenLinkCount: (a: number) => number;
    readonly webstorm_linkCount: (a: number) => number;
    readonly webstorm_new: (a: number, b: number, c: number, d: number) => number;
    readonly webstorm_noteCount: (a: number) => number;
    readonly webstorm_search: (a: number, b: number, c: number, d: number) => [number, number];
    readonly webstorm_termCount: (a: number) => number;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
