/*
 * notestorm_core.h — the C interface to the Zig core.
 *
 * Tauri is written in Rust, and Rust cannot call Zig directly. Both can
 * speak C, so the Zig core exports these plain C functions and the Rust
 * glue crate (core-zig-sys) calls them.
 *
 * Memory rule: the core frees what the core allocates.
 *   - Everything returned by ns_storm_open must go back to ns_storm_free.
 *   - Every list returned by a function must go back to its matching
 *     ns_..._free function, exactly once.
 *   - Strings inside search results and backlink lists belong to the Storm:
 *     they stay valid until ns_storm_free, so copy them before that.
 *   - Strings inside link lists belong to the list.
 *
 * Strings are UTF-8 and are passed as (pointer, length). They are not
 * zero-terminated.
 *
 * SPDX-License-Identifier: Apache-2.0
 */
#ifndef NOTESTORM_CORE_H
#define NOTESTORM_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* A borrowed piece of text. */
typedef struct {
    const uint8_t *ptr;
    size_t len;
} ns_str;

/* ---- Links -------------------------------------------------------------- */

#define NS_LINK_WIKI 0     /* [[Target]] */
#define NS_LINK_MARKDOWN 1 /* [text](target.md) */

typedef struct {
    uint8_t kind; /* NS_LINK_WIKI or NS_LINK_MARKDOWN */
    ns_str target;
} ns_link;

typedef struct {
    ns_link *items;
    size_t len;
} ns_link_list;

/* Find the links in one note. Returns NULL only if memory runs out. */
ns_link_list *ns_parse_links(const uint8_t *text, size_t text_len);
void ns_link_list_free(ns_link_list *list);

/* ---- Storm -------------------------------------------------------------- */

typedef struct ns_storm ns_storm; /* opaque: only the core knows what is inside */

/* Read a folder of notes and build the index. Returns NULL on failure. */
ns_storm *ns_storm_open(const uint8_t *root, size_t root_len);
void ns_storm_free(ns_storm *storm);

size_t ns_storm_note_count(const ns_storm *storm);
size_t ns_storm_link_count(const ns_storm *storm);
size_t ns_storm_broken_link_count(const ns_storm *storm);
size_t ns_storm_term_count(const ns_storm *storm);

typedef struct {
    ns_str path;  /* belongs to the Storm */
    ns_str title; /* belongs to the Storm */
    uint32_t score;
} ns_search_hit;

typedef struct {
    ns_search_hit *items;
    size_t len;
} ns_search_results;

/* Search the Storm. Returns NULL only if memory runs out. */
ns_search_results *ns_storm_search(const ns_storm *storm, const uint8_t *query, size_t query_len,
                                   size_t limit);
void ns_search_results_free(ns_search_results *results);

typedef struct {
    ns_str *items; /* each string belongs to the Storm */
    size_t len;
} ns_str_list;

/* Paths of the notes that link to `path`. Returns NULL only if memory runs out. */
ns_str_list *ns_storm_backlinks(const ns_storm *storm, const uint8_t *path, size_t path_len);
void ns_str_list_free(ns_str_list *list);

#ifdef __cplusplus
}
#endif

#endif /* NOTESTORM_CORE_H */
