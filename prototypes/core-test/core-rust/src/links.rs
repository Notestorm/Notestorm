//! The link parser. See "Links" in ../SPEC.md for the rules.
//!
//! The parser walks the text one byte at a time. Every character that matters
//! here (`[`, `]`, `(`, `)`, `|`, `#`, `` ` ``, `\`) is plain ASCII, so working
//! with bytes is safe even when notes contain accents or emoji.

/// Which syntax a link was written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// `[[Target]]`, `[[Target|alias]]`, `[[Target#heading]]`, `![[Target]]`
    Wiki,
    /// `[text](target.md)` or `![alt](image.png)`
    Markdown,
}

/// One link found in a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    /// What the link points at, cleaned up: no alias, no `#heading`,
    /// no surrounding spaces, and `%20`-style escapes decoded.
    pub target: String,
}

/// Find every link in a Markdown note, in the order they appear.
pub fn parse_links(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    let mut fence: Option<Fence> = None; // Some(..) while inside a ``` code block

    for line in text.split('\n') {
        let line = line.as_bytes();

        // Fenced code blocks: skip everything between ``` (or ~~~) lines.
        if let Some(found) = fence_marker(line) {
            match fence {
                None => {
                    fence = Some(found);
                    continue;
                }
                Some(open) if found.ch == open.ch && found.len >= open.len => {
                    fence = None;
                    continue;
                }
                Some(_) => {}
            }
        }
        if fence.is_some() {
            continue;
        }

        parse_line(line, &mut links);
    }
    links
}

/// A code fence: which character it uses and how many of them.
#[derive(Clone, Copy)]
struct Fence {
    ch: u8,
    len: usize,
}

/// If this line opens or closes a code fence, describe the fence.
fn fence_marker(line: &[u8]) -> Option<Fence> {
    // Up to three leading spaces are allowed before the fence.
    let indent = line.iter().take(3).take_while(|&&b| b == b' ').count();
    let rest = &line[indent..];
    let ch = *rest.first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = rest.iter().take_while(|&&b| b == ch).count();
    if len >= 3 {
        Some(Fence { ch, len })
    } else {
        None
    }
}

/// Find links in one line (that is not inside a code block).
fn parse_line(line: &[u8], links: &mut Vec<Link>) {
    let mut i = 0;
    while i < line.len() {
        match line[i] {
            // A backslash means "the next character is just a character".
            b'\\' => i += 2,

            // Inline code: skip to the matching run of backticks.
            b'`' => i = skip_inline_code(line, i),

            b'[' => {
                if line.get(i + 1) == Some(&b'[') {
                    if let Some((link, next)) = parse_wikilink(line, i) {
                        if let Some(link) = link {
                            links.push(link);
                        }
                        i = next;
                        continue;
                    }
                } else if let Some((link, next)) = parse_markdown_link(line, i) {
                    if let Some(link) = link {
                        links.push(link);
                    }
                    i = next;
                    continue;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
}

/// `start` points at a backtick. Returns where to continue after the code span.
/// If there is no closing run of the same length, the backticks are plain text.
fn skip_inline_code(line: &[u8], start: usize) -> usize {
    let run = count_run(line, start, b'`');
    let mut j = start + run;
    while j < line.len() {
        if line[j] == b'`' {
            let other = count_run(line, j, b'`');
            if other == run {
                return j + other;
            }
            j += other;
        } else {
            j += 1;
        }
    }
    start + run
}

fn count_run(line: &[u8], start: usize, ch: u8) -> usize {
    line[start..].iter().take_while(|&&b| b == ch).count()
}

/// `start` points at `[[`. On success returns the link (or `None` for an
/// empty one like `[[#heading]]`) and the position just after `]]`.
/// Returns `None` if this is not a well-formed wikilink.
fn parse_wikilink(line: &[u8], start: usize) -> Option<(Option<Link>, usize)> {
    let inner_start = start + 2;
    let mut j = inner_start;
    while j < line.len() {
        match line[j] {
            b']' => {
                if line.get(j + 1) != Some(&b']') {
                    return None;
                }
                let inner = &line[inner_start..j];
                return Some((wikilink_target(inner), j + 2));
            }
            b'[' | b'\r' => return None,
            _ => j += 1,
        }
    }
    None
}

/// Turn the inside of `[[ ... ]]` into a link: drop `|alias` and `#heading`.
fn wikilink_target(inner: &[u8]) -> Option<Link> {
    let before_alias = split_at_byte(inner, b'|');
    let before_heading = split_at_byte(before_alias, b'#');
    let target = trim_spaces(before_heading);
    if target.is_empty() {
        return None;
    }
    Some(Link {
        kind: LinkKind::Wiki,
        target: bytes_to_string(target),
    })
}

/// `start` points at a single `[`. Recognises `[text](destination)`.
fn parse_markdown_link(line: &[u8], start: usize) -> Option<(Option<Link>, usize)> {
    // The link text runs to the first `]`, and may not contain another `[`.
    let mut j = start + 1;
    loop {
        match line.get(j)? {
            b']' => break,
            b'[' | b'\r' => return None,
            _ => j += 1,
        }
    }
    if line.get(j + 1) != Some(&b'(') {
        return None;
    }
    // The destination runs to the first `)`.
    let dest_start = j + 2;
    let mut k = dest_start;
    loop {
        match line.get(k)? {
            b')' => break,
            b'\r' => return None,
            _ => k += 1,
        }
    }
    let dest = &line[dest_start..k];
    Some((markdown_target(dest), k + 1))
}

/// Clean up a Markdown link destination. Returns `None` for links that do not
/// point at a file in the Storm (web links, `#same-note` links, empty ones).
fn markdown_target(dest: &[u8]) -> Option<Link> {
    let dest = trim_spaces(dest);
    let path = if dest.first() == Some(&b'<') {
        // `<My Note.md>` allows spaces inside the angle brackets.
        let close = dest.iter().position(|&b| b == b'>')?;
        &dest[1..close]
    } else {
        // Otherwise the path stops at the first space (a "title" may follow).
        let end = dest.iter().position(|&b| b == b' ' || b == b'\t').unwrap_or(dest.len());
        &dest[..end]
    };
    if has_scheme(path) {
        return None; // https:, mailto:, and so on
    }
    let path = split_at_byte(path, b'#');
    if path.is_empty() {
        return None;
    }
    Some(Link {
        kind: LinkKind::Markdown,
        target: percent_decode(path),
    })
}

/// True for `https://...`, `mailto:...` and other `scheme:` links.
fn has_scheme(path: &[u8]) -> bool {
    for (i, &b) in path.iter().enumerate() {
        match b {
            b':' => return i > 0,
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'+' | b'-' | b'.' => {}
            _ => return false,
        }
    }
    false
}

/// Decode `%20`-style escapes. If the result would not be valid text,
/// keep the original.
fn percent_decode(input: &[u8]) -> String {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%' && i + 2 < input.len() {
            if let (Some(hi), Some(lo)) = (hex_value(input[i + 1]), hex_value(input[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(input[i]);
        i += 1;
    }
    match String::from_utf8(out) {
        Ok(s) => s,
        Err(_) => bytes_to_string(input),
    }
}

fn hex_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Everything before the first `sep`, or all of it if there is none.
fn split_at_byte(bytes: &[u8], sep: u8) -> &[u8] {
    match bytes.iter().position(|&b| b == sep) {
        Some(i) => &bytes[..i],
        None => bytes,
    }
}

fn trim_spaces(bytes: &[u8]) -> &[u8] {
    let is_space = |b: &u8| *b == b' ' || *b == b'\t';
    let start = bytes.iter().position(|b| !is_space(b)).unwrap_or(bytes.len());
    let end = bytes.iter().rposition(|b| !is_space(b)).map_or(start, |i| i + 1);
    &bytes[start..end]
}

/// The slices we cut always start and end at ASCII characters, so they are
/// still valid UTF-8. `from_utf8_lossy` is a safety net that never fires.
fn bytes_to_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
