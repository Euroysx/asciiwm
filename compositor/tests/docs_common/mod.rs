#![allow(dead_code)]

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

#[allow(unused_macros)]
macro_rules! names {
    ($ty:ty { $($pattern:pat => $name:literal),+ $(,)? }) => {{
        fn of(value: &$ty) -> &'static str {
            match value {
                $($pattern => $name),+
            }
        }
        (vec![$($name),+], of as fn(&$ty) -> &'static str)
    }};
}
#[allow(unused_imports)]
pub(crate) use names;

pub fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

pub fn docs_pages() -> Vec<PathBuf> {
    let mut pages: Vec<PathBuf> = std::fs::read_dir(repo().join("docs"))
        .expect("read docs/")
        .map(|entry| entry.expect("docs/ entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    pages.sort();
    pages
}

pub fn readme_and_docs() -> Vec<PathBuf> {
    let mut pages = vec![repo().join("README.md")];
    pages.extend(docs_pages());
    pages
}

fn lines_outside_fences(markdown: &str) -> Vec<(usize, &str)> {
    let mut in_fence = false;
    let mut lines = Vec::new();
    for (number, line) in markdown.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
        } else if !in_fence {
            lines.push((number, line));
        }
    }
    lines
}

pub fn prose(markdown: &str) -> String {
    let mut out = String::new();
    for (_, line) in lines_outside_fences(markdown) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

pub struct Fence {
    pub lang: String,
    pub body: String,
    pub line: usize,
}

pub fn fences(md: &str) -> Vec<Fence> {
    let mut fences = Vec::new();
    let mut current: Option<Fence> = None;
    for (number, line) in md.lines().enumerate() {
        let fence_line = line.trim_start().strip_prefix("```");
        match (&mut current, fence_line) {
            (Some(_), Some(_)) => fences.extend(current.take()),
            (Some(fence), None) => {
                fence.body.push_str(line);
                fence.body.push('\n');
            }
            (None, Some(info)) => {
                current = Some(Fence {
                    lang: info.split_whitespace().next().unwrap_or("").to_string(),
                    body: String::new(),
                    line: number + 2,
                });
            }
            (None, None) => {}
        }
    }
    fences
}

pub fn toml_fences(md: &str) -> Vec<String> {
    fences(md)
        .into_iter()
        .filter(|fence| fence.lang == "toml")
        .map(|fence| fence.body)
        .collect()
}

pub struct Span {
    pub line: usize,
    pub text: String,
    pub after: String,
    pub range: Range<usize>,
}

pub fn inline_spans(md: &str) -> Vec<Span> {
    let mut paragraphs: Vec<Vec<(usize, &str)>> = Vec::new();
    let mut previous = None;
    for (number, line) in lines_outside_fences(md) {
        if line.trim().is_empty() {
            previous = None;
            continue;
        }
        if previous.is_none_or(|p| p + 1 != number) {
            paragraphs.push(Vec::new());
        }
        paragraphs.last_mut().unwrap().push((number + 1, line));
        previous = Some(number);
    }
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(md.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let mut spans = Vec::new();
    for paragraph in paragraphs {
        let base = line_starts[paragraph[0].0 - 1];
        let mut text = String::new();
        let mut starts = Vec::new();
        for (number, line) in &paragraph {
            starts.push((text.len(), *number));
            text.push_str(line);
            text.push('\n');
        }
        let line_at = |offset: usize| starts.iter().rev().find(|(s, _)| *s <= offset).unwrap().1;
        let run_at = |from: usize| text[from..].bytes().take_while(|b| *b == b'`').count();
        let mut i = 0;
        while i < text.len() {
            if text.as_bytes()[i] != b'`' {
                i += 1;
                continue;
            }
            let ticks = run_at(i);
            let mut j = i + ticks;
            let close = loop {
                match text[j..].find('`') {
                    None => break None,
                    Some(at) => {
                        let found = j + at;
                        let n = run_at(found);
                        if n == ticks {
                            break Some(found);
                        }
                        j = found + n;
                    }
                }
            };
            let Some(close) = close else {
                i += ticks;
                continue;
            };
            spans.push(Span {
                line: line_at(i),
                text: text[i + ticks..close]
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
                after: text[close + ticks..].to_string(),
                range: base + i..base + close + ticks,
            });
            i = close + ticks;
        }
    }
    spans
}

pub fn table_rows(md: &str) -> Vec<(usize, Vec<String>)> {
    let mut rows = Vec::new();
    for (number, line) in lines_outside_fences(md) {
        let Some(inner) = line.trim().strip_prefix('|') else {
            continue;
        };
        let mut cells = vec![String::new()];
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' if chars.peek() == Some(&'|') => {
                    chars.next();
                    cells.last_mut().unwrap().push('|');
                }
                '|' => cells.push(String::new()),
                c => cells.last_mut().unwrap().push(c),
            }
        }
        if cells.last().is_some_and(|c| c.trim().is_empty()) {
            cells.pop();
        }
        let cells: Vec<String> = cells.iter().map(|c| c.trim().to_string()).collect();
        let divider = cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':')));
        if !divider {
            rows.push((number + 1, cells));
        }
    }
    rows
}

pub struct Table {
    pub line: usize,
    pub header: Vec<String>,
    pub rows: Vec<(usize, Vec<String>)>,
}

pub fn tables(md: &str) -> Vec<Table> {
    let mut tables: Vec<Table> = Vec::new();
    for (line, cells) in table_rows(md) {
        let last = tables
            .last()
            .map(|table| table.rows.last().map_or(table.line + 1, |row| row.0));
        match tables.last_mut() {
            Some(table) if last == Some(line - 1) => table.rows.push((line, cells)),
            _ => tables.push(Table {
                line,
                header: cells,
                rows: Vec::new(),
            }),
        }
    }
    tables
}

pub fn collapsed(text: &str) -> String {
    text.replace("**", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct Generated {
    pub names: String,
    pub body: String,
    pub line: usize,
}

pub fn generated_blocks(markdown: &str) -> Vec<Generated> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut blocks = Vec::new();
    let mut open: Option<Generated> = None;
    for (number, marker) in markers(markdown) {
        match (marker, open.take()) {
            (Marker::Open(names), _) => {
                open = Some(Generated {
                    names,
                    body: String::new(),
                    line: number + 1,
                })
            }
            (Marker::Close, Some(mut block)) => {
                let first_inside = block.line;
                for line in &lines[first_inside..number] {
                    block.body.push_str(line);
                    block.body.push('\n');
                }
                blocks.push(block);
            }
            (_, still) => open = still,
        }
    }
    blocks
}

#[derive(Default)]
pub struct Numbering(HashMap<String, usize>);

impl Numbering {
    pub fn number(&mut self, heading: &str) -> String {
        static LINK: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap());
        let slug: String = LINK
            .replace_all(heading.trim(), "$1")
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let repeats = self.0.entry(slug.clone()).or_insert(0);
        *repeats += 1;
        match *repeats {
            1 => slug,
            n => format!("{slug}-{}", n - 1),
        }
    }
}

pub struct Heading {
    pub line: usize,
    pub level: usize,
    pub text: String,
    pub anchor: String,
}

pub fn headings(markdown: &str) -> Vec<Heading> {
    let mut numbering = Numbering::default();
    let mut headings = Vec::new();
    for (line, text) in lines_outside_fences(markdown) {
        let title = text.trim_start_matches('#');
        let level = text.len() - title.len();
        if level == 0 || !title.starts_with(' ') {
            continue;
        }
        headings.push(Heading {
            line,
            level,
            text: title.trim().to_string(),
            anchor: numbering.number(title),
        });
    }
    headings
}

pub fn anchors(markdown: &str) -> BTreeSet<String> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<a id="([^"]+)">"#).unwrap());
    let mut anchors: BTreeSet<String> = headings(markdown).into_iter().map(|h| h.anchor).collect();
    anchors.extend(
        TAG.captures_iter(&prose(markdown))
            .map(|c| c[1].to_string()),
    );
    anchors
}

pub enum Marker {
    Open(String),
    Close,
    Bad,
}

pub fn markers(markdown: &str) -> Vec<(usize, Marker)> {
    markdown
        .lines()
        .enumerate()
        .filter_map(|(line, text)| {
            let marker = if text == "<!-- /settings -->" {
                Marker::Close
            } else if let Some(names) = text
                .strip_prefix("<!-- settings: ")
                .and_then(|rest| rest.strip_suffix(" -->"))
            {
                Marker::Open(names.to_string())
            } else if text.contains("<!--")
                && text.to_lowercase().contains("settings")
                && !text.starts_with("<!-- description: ")
            {
                Marker::Bad
            } else {
                return None;
            };
            Some((line, marker))
        })
        .collect()
}

pub fn without_generated(markdown: &str) -> String {
    let markers: HashMap<usize, Marker> = markers(markdown).into_iter().collect();
    let mut inside = false;
    let mut out = String::new();
    for (number, line) in markdown.lines().enumerate() {
        match markers.get(&number) {
            Some(Marker::Open(_)) => inside = true,
            Some(Marker::Close) => {
                inside = false;
                continue;
            }
            _ => {}
        }
        if !inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

pub const REFERENCE: &str = include_str!("../../config.reference.toml");

pub fn reference_section(heading: &str) -> &'static str {
    let start = REFERENCE
        .match_indices(heading)
        .map(|(i, _)| i)
        .find(|&i| i == 0 || REFERENCE.as_bytes()[i - 1] == b'\n')
        .unwrap_or_else(|| panic!("config.reference.toml is missing heading {heading:?}"));
    let body = &REFERENCE[start..];
    let end = body[heading.len()..]
        .find("\n# ## ")
        .map_or(body.len(), |i| heading.len() + i);
    &body[..end]
}

pub fn marker_blocks(section: &str, is_marker: impl Fn(&str) -> bool) -> Vec<Vec<&str>> {
    let lines: Vec<&str> = section.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let opens = lines[i]
            .strip_prefix("# #")
            .is_some_and(|rest| is_marker(rest.trim()));
        if !opens {
            i += 1;
            continue;
        }
        i += 1;
        let mut block: Vec<&str> = Vec::new();
        while i < lines.len() {
            let Some(body) = lines[i].strip_prefix("# #") else {
                break;
            };
            if body.trim().is_empty() || body.starts_with('#') {
                break;
            }
            block.push(body);
            i += 1;
        }
        blocks.push(block);
    }
    blocks
}

pub fn entries(block: &[&str]) -> Vec<(String, String)> {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let base = block.iter().map(|line| indent(line)).min().unwrap_or(0);
    let mut entries: Vec<(String, String)> = Vec::new();
    for line in block {
        if indent(line) > base {
            if let Some((_, description)) = entries.last_mut() {
                description.push_str(&format!(" {}", line.trim()));
            }
        } else if let Some((name, description)) = line.split_once('\u{2014}') {
            entries.push((name.trim().into(), description.trim().into()));
        }
    }
    entries
}

pub fn documented_fields(section: &str) -> BTreeSet<String> {
    marker_blocks(section, |line| line == "Supported fields:")
        .iter()
        .flat_map(|block| entries(block))
        .map(|(name, _)| name)
        .filter(|name| !name.is_empty() && !name.contains(char::is_whitespace))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "\
Text with `one` and a span that
wraps `over two lines` and ``a ` tick``.

```bash
echo `not a span`
```

| Key | Command |
| --- | --- |
| `a \\| b` | plain |

<!-- settings: x, y -->
inside
<!-- /settings -->
";

    #[test]
    fn fences_give_language_body_and_first_line() {
        let found = fences(PAGE);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].lang, "bash");
        assert_eq!(found[0].body, "echo `not a span`\n");
        assert_eq!(found[0].line, 5);
    }

    #[test]
    fn inline_spans_wrap_and_skip_fences() {
        let texts: Vec<(usize, String)> = inline_spans(PAGE)
            .into_iter()
            .map(|s| (s.line, s.text))
            .collect();
        assert_eq!(
            texts,
            [
                (1, "one".to_string()),
                (2, "over two lines".to_string()),
                (2, "a ` tick".to_string()),
                (10, "a \\| b".to_string()),
            ]
        );
    }

    #[test]
    fn a_span_knows_where_it_is() {
        let found: Vec<&str> = inline_spans(PAGE)
            .into_iter()
            .map(|s| &PAGE[s.range])
            .collect();
        assert_eq!(
            found,
            ["`one`", "`over two lines`", "``a ` tick``", "`a \\| b`"]
        );
    }

    #[test]
    fn a_span_knows_the_rest_of_its_paragraph() {
        let spans = inline_spans("`Mod` +\ndrag it.\n\nNext paragraph.\n");
        assert_eq!(spans[0].after, " +\ndrag it.\n");
    }

    #[test]
    fn table_cells_unescape_the_pipe() {
        let rows = table_rows(PAGE);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[1],
            (10, vec!["`a | b`".to_string(), "plain".to_string()])
        );
    }

    #[test]
    fn tables_split_where_a_new_header_starts() {
        let page = "| A | B |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |\n\n| C |\n| --- |\n| 5 |\n";
        let found: Vec<(usize, Vec<String>, Vec<usize>)> = tables(page)
            .into_iter()
            .map(|t| (t.line, t.header, t.rows.iter().map(|r| r.0).collect()))
            .collect();
        assert_eq!(
            found,
            [
                (1, vec!["A".to_string(), "B".to_string()], vec![3, 4]),
                (6, vec!["C".to_string()], vec![8]),
            ]
        );
    }

    #[test]
    fn generated_blocks_and_collapsed_text() {
        let blocks = generated_blocks(PAGE);
        assert_eq!(blocks.len(), 1);
        assert_eq!(
            (blocks[0].names.as_str(), blocks[0].body.as_str()),
            ("x, y", "inside\n")
        );
        assert_eq!(blocks[0].line, 12);
        assert_eq!(collapsed("a **bold**\n  word"), "a bold word");
    }
}
