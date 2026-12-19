# What both cores do

The Rust core and the Zig core follow these rules exactly, so they give the
same answers. The shared tests in `testdata/` check every rule.

## Links

`parse_links(text)` returns every link in a note, in order. Each link has a
**kind** (`wiki` or `markdown`) and a **target**.

**Wikilinks**: `[[Target]]`

- `[[Target|alias]]` and `[[Target#heading]]` give the target `Target`.
- Spaces around the target are trimmed.
- `![[Target]]` (an embed) counts as a link.
- `[[#heading]]` and `[[]]` point at nothing and are skipped.
- A wikilink must close on the same line and cannot contain `[` or `]`.

**Markdown links**: `[text](destination)`

- `![alt](image.png)` (an image) counts as a link.
- The destination stops at the first space, so `[t](b.md "Title")` gives `b.md`.
  Use `<...>` for spaces: `[t](<My Note.md>)` gives `My Note.md`.
- `#fragment` is removed: `a.md#part` gives `a.md`.
- `%20`-style escapes are decoded: `Big%20Idea.md` gives `Big Idea.md`.
- Web and other `scheme:` links (`https:`, `mailto:`) are skipped, and so is
  a link that is only a `#fragment`.
- The link text cannot contain `[`, and the link must close on the same line.

**Not links**

- Anything inside a fenced code block (` ``` ` or `~~~`, up to 3 spaces of indent;
  the closing fence uses the same character, at least as many times).
- Anything inside inline code (`` `...` ``, matched by the same number of backticks).
- A character after a backslash: `\[[not]]`.

## Storm

`Storm::open(folder)` reads every file ending in `.md` under the folder. Files
and folders whose names start with `.` (such as `.notestorm` and `.git`) are
skipped. A note's **path** is relative to the folder, with `/` between folders.
Notes are sorted by path, byte by byte.

A note's **title** is the text of its first line that starts with `# `, or else
its file name without `.md`.

## Backlinks

Each link is resolved to a note:

- **Wikilink**: a trailing `.md` is dropped and letters are compared without
  case (A–Z only). If the target contains `/`, it is matched against note paths
  without `.md`. Otherwise it is matched against file names without `.md`.
  If two notes share a name, the one that sorts first wins.
- **Markdown link**: resolved relative to the folder of the note that contains
  it; `.` and `..` work, and climbing above the Storm's folder makes the link
  broken. If the result does not end in `.md` but its last part contains a dot
  (such as `chart.png`), it is an **attachment** and is ignored. Otherwise `.md`
  is added if missing and the path must match exactly (case matters).

A link that resolves to no note is **broken**. `link_count` counts resolved and
broken links (not attachments). `backlinks(path)` lists the notes that link to
`path`, sorted, each once.

## Search

- Text is split into **words**: runs of ASCII letters and digits, plus any
  non-ASCII bytes (so `café` and `日本語` stay whole). A–Z is lowercased; other
  letters are compared as they are (so `CAFÉ` does not find `café`, a known
  limit of this test).
- The whole file, including the title and link syntax, is indexed.
- A note matches a query when it contains every word of the query. The last
  word is treated as unfinished: it matches any word that starts with it.
- **Score** = how many times the query words appear in the note (for the last
  word, all words that start with it count).
- Results are sorted by score, highest first; ties go by path. Only the first
  `limit` results are returned. A query with no words returns nothing.
