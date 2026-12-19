//! The in-memory search index. See "Search" in ../SPEC.md for the rules.
//!
//! It is an "inverted index": for every word, a list of the notes that contain
//! it and how many times. Answering a search means looking words up in that
//! list instead of reading every note again.

use std::collections::HashMap;

/// One entry in a word's list: this note has the word `count` times.
#[derive(Debug, Clone, Copy)]
struct Posting {
    note: u32,
    count: u32,
}

pub struct SearchIndex {
    /// Every word, sorted, with its list of notes. Sorting lets us find all
    /// words that start with a prefix with two binary searches.
    terms: Vec<(Vec<u8>, Vec<Posting>)>,
    note_count: usize,
}

/// A note that matched, with its score. The caller adds the path and title.
pub struct Match {
    pub note: u32,
    pub score: u32,
}

impl SearchIndex {
    /// Build the index. `texts` must be in note order (note 0 first).
    pub fn build<'a>(texts: impl Iterator<Item = &'a str>) -> SearchIndex {
        let mut map: HashMap<Vec<u8>, Vec<Posting>> = HashMap::new();
        let mut note_count = 0;

        for (note, text) in texts.enumerate() {
            note_count += 1;

            // Count each word in this note. The keys borrow from `lower`,
            // so no word is copied yet.
            let lower = text.as_bytes().to_ascii_lowercase();
            let mut counts: HashMap<&[u8], u32> = HashMap::new();
            for word in words(&lower) {
                *counts.entry(word).or_insert(0) += 1;
            }

            // Add this note to each word's list. A word is copied only the
            // first time any note uses it.
            for (word, count) in counts {
                let posting = Posting { note: note as u32, count };
                match map.get_mut(word) {
                    Some(list) => list.push(posting),
                    None => {
                        map.insert(word.to_vec(), vec![posting]);
                    }
                }
            }
        }

        let mut terms: Vec<(Vec<u8>, Vec<Posting>)> = map.into_iter().collect();
        terms.sort_by(|a, b| a.0.cmp(&b.0));
        SearchIndex { terms, note_count }
    }

    /// Notes that contain every word of the query. The last word may be
    /// unfinished, so it matches any word that starts with it.
    /// Results are sorted best first, then by note number (path order).
    pub fn search(&self, query: &str, limit: usize) -> Vec<Match> {
        let lower = query.as_bytes().to_ascii_lowercase();
        let words: Vec<&[u8]> = words(&lower).collect();
        if words.is_empty() {
            return Vec::new();
        }

        // `matched[n]` counts how many query words note n has matched so far.
        let mut matched = vec![0u32; self.note_count];
        let mut score = vec![0u32; self.note_count];

        for (i, word) in words.iter().enumerate() {
            let i = i as u32;
            let is_last = i as usize == words.len() - 1;
            let range = if is_last { self.prefix_range(word) } else { self.exact_range(word) };
            for (_, postings) in &self.terms[range] {
                for p in postings {
                    let n = p.note as usize;
                    // A note counts for word i only if it matched every word before it.
                    if matched[n] == i {
                        matched[n] = i + 1;
                        score[n] += p.count;
                    } else if matched[n] == i + 1 {
                        // Same query word, another matching index word (prefix case).
                        score[n] += p.count;
                    }
                }
            }
        }

        let all = words.len() as u32;
        let mut results: Vec<Match> = (0..self.note_count)
            .filter(|&n| matched[n] == all)
            .map(|n| Match { note: n as u32, score: score[n] })
            .collect();
        results.sort_by(|a, b| b.score.cmp(&a.score).then(a.note.cmp(&b.note)));
        results.truncate(limit);
        results
    }

    /// Positions in `terms` of the word exactly equal to `word` (0 or 1 items).
    fn exact_range(&self, word: &[u8]) -> std::ops::Range<usize> {
        match self.terms.binary_search_by(|(t, _)| t.as_slice().cmp(word)) {
            Ok(i) => i..i + 1,
            Err(_) => 0..0,
        }
    }

    /// Positions in `terms` of every word that starts with `prefix`.
    fn prefix_range(&self, prefix: &[u8]) -> std::ops::Range<usize> {
        let start = self.terms.partition_point(|(t, _)| t.as_slice() < prefix);
        let end = start + self.terms[start..].partition_point(|(t, _)| t.starts_with(prefix));
        start..end
    }

    pub fn term_count(&self) -> usize {
        self.terms.len()
    }
}

/// Split already-lowercased text into words. A word is a run of ASCII
/// letters and digits, plus any non-ASCII bytes (so "café" and "日本" stay whole).
fn words(lower: &[u8]) -> impl Iterator<Item = &[u8]> {
    lower
        .split(|&b| !(b.is_ascii_alphanumeric() || b >= 0x80))
        .filter(|w| !w.is_empty())
}
