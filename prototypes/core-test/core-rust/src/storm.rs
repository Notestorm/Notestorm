//! A Storm: a folder of Markdown notes, loaded into memory.
//! See "Storm" and "Backlinks" in ../SPEC.md for the rules.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use crate::links::{parse_links, LinkKind};
use crate::search::SearchIndex;

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    /// Path inside the Storm, with `/` between folders, e.g. `work/plan.md`.
    pub path: String,
    pub title: String,
    pub score: u32,
}

struct Note {
    path: String,
    title: String,
}

pub struct Storm {
    /// Sorted by path. A note's number is its position in this list.
    notes: Vec<Note>,
    index: SearchIndex,
    /// For each note, the numbers of the notes that link to it (sorted, no repeats).
    backlinks: Vec<Vec<u32>>,
    link_count: usize,
    broken_link_count: usize,
}

impl Storm {
    /// Read every `.md` file under `root` and build the index.
    pub fn open(root: &Path) -> io::Result<Storm> {
        let mut files = Vec::new();
        collect_notes(root, "", &mut files)?;
        Ok(Storm::from_files(files))
    }

    /// Build a Storm from `(path, text)` pairs. This part never touches the
    /// disk, so it can also run in a browser later.
    pub fn from_files(mut files: Vec<(String, String)>) -> Storm {
        files.sort_by(|a, b| a.0.cmp(&b.0));

        let notes: Vec<Note> = files
            .iter()
            .map(|(path, text)| Note { path: path.clone(), title: note_title(path, text) })
            .collect();

        let index = SearchIndex::build(files.iter().map(|(_, text)| text.as_str()));

        // Lookup tables used to resolve links to note numbers.
        let mut by_path: HashMap<&str, u32> = HashMap::new();
        let mut by_name: HashMap<String, u32> = HashMap::new(); // lowercase file name, no .md
        let mut by_path_no_ext: HashMap<String, u32> = HashMap::new(); // lowercase path, no .md
        for (n, note) in notes.iter().enumerate() {
            let n = n as u32;
            let no_ext = strip_md(&note.path);
            by_path.insert(note.path.as_str(), n);
            by_path_no_ext.entry(no_ext.to_ascii_lowercase()).or_insert(n);
            // Notes are sorted, so when two notes share a name, the first one wins.
            by_name.entry(file_name(no_ext).to_ascii_lowercase()).or_insert(n);
        }

        let mut backlinks: Vec<Vec<u32>> = vec![Vec::new(); notes.len()];
        let mut link_count = 0;
        let mut broken_link_count = 0;

        for (source, (path, text)) in files.iter().enumerate() {
            for link in parse_links(text) {
                let found = match link.kind {
                    LinkKind::Wiki => {
                        let key = strip_md(&link.target).to_ascii_lowercase();
                        if key.contains('/') {
                            Resolved::Note(by_path_no_ext.get(&key).copied())
                        } else {
                            Resolved::Note(by_name.get(&key).copied())
                        }
                    }
                    LinkKind::Markdown => resolve_relative(path, &link.target, &by_path),
                };
                match found {
                    Resolved::Attachment => {} // a picture or other file: not counted
                    Resolved::Note(Some(target)) => {
                        link_count += 1;
                        backlinks[target as usize].push(source as u32);
                    }
                    Resolved::Note(None) => {
                        link_count += 1;
                        broken_link_count += 1;
                    }
                }
            }
        }
        for list in &mut backlinks {
            list.sort_unstable();
            list.dedup();
        }

        Storm { notes, index, backlinks, link_count, broken_link_count }
    }

    pub fn note_count(&self) -> usize {
        self.notes.len()
    }

    /// Links that point at notes (resolved or broken). Attachments are not counted.
    pub fn link_count(&self) -> usize {
        self.link_count
    }

    pub fn broken_link_count(&self) -> usize {
        self.broken_link_count
    }

    pub fn term_count(&self) -> usize {
        self.index.term_count()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        self.index
            .search(query, limit)
            .into_iter()
            .map(|m| {
                let note = &self.notes[m.note as usize];
                SearchHit { path: note.path.clone(), title: note.title.clone(), score: m.score }
            })
            .collect()
    }

    /// Paths of the notes that link to `path`, sorted.
    pub fn backlinks(&self, path: &str) -> Vec<String> {
        let Ok(n) = self.notes.binary_search_by(|note| note.path.as_str().cmp(path)) else {
            return Vec::new();
        };
        self.backlinks[n].iter().map(|&s| self.notes[s as usize].path.clone()).collect()
    }
}

enum Resolved {
    Note(Option<u32>),
    Attachment,
}

/// Resolve a Markdown link relative to the folder of the note it is in.
fn resolve_relative(source: &str, target: &str, by_path: &HashMap<&str, u32>) -> Resolved {
    // Start from the source note's folder.
    let mut parts: Vec<&str> = source.split('/').collect();
    parts.pop(); // drop the file name
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Resolved::Note(None); // climbs out of the Storm
                }
            }
            _ => parts.push(part),
        }
    }
    let mut joined = parts.join("/");
    let last = parts.last().copied().unwrap_or("");
    if !joined.ends_with(".md") {
        if last.contains('.') {
            return Resolved::Attachment; // e.g. chart.png
        }
        joined.push_str(".md");
    }
    Resolved::Note(by_path.get(joined.as_str()).copied())
}

/// The note's title: its first `# Heading` line, or else its file name.
fn note_title(path: &str, text: &str) -> String {
    for line in text.split('\n') {
        if let Some(rest) = line.strip_prefix("# ") {
            let title = rest.trim_matches(|c| c == ' ' || c == '\t' || c == '\r');
            if !title.is_empty() {
                return title.to_string();
            }
        }
    }
    file_name(strip_md(path)).to_string()
}

fn strip_md(path: &str) -> &str {
    path.strip_suffix(".md").unwrap_or(path)
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Walk `dir` and collect `(path, text)` for every `.md` file.
/// Files and folders whose names start with `.` are skipped (`.git`, `.notestorm`).
fn collect_notes(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_notes(&entry.path(), &rel, out)?;
        } else if kind.is_file() && name.ends_with(".md") {
            let bytes = fs::read(entry.path())?;
            out.push((rel, String::from_utf8_lossy(&bytes).into_owned()));
        }
    }
    Ok(())
}
