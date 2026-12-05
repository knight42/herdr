//! Hyperlinks for plain-text URLs on soft-wrapped lines.
//!
//! The host terminal sees each pane row as a separate line next to Herdr's
//! borders and scrollbars, so its own URL detection splices that chrome into a
//! URL that wraps. An explicit hyperlink carries the whole URL.

use std::ops::Range;

use ratatui::layout::Rect;

use crate::ghostty::viewport_lines::ViewportLine;
use crate::ghostty::{Error, Terminal};
use crate::protocol::CellData;

/// Characters besides whitespace that end a URL: URLs cannot contain them
/// unescaped.
const TERMINATORS: &[char] = &['"', '<', '>', '`'];

/// Hyperlinked cells, as ((x, y), symbol, URI), for the URLs on the visible
/// soft-wrapped lines.
pub(super) fn links(terminal: &Terminal, area: Rect) -> Result<super::VisibleHyperlinks, Error> {
    let height = area.height.min(terminal.rows()?);
    let mut links = Vec::new();
    let mut y = 0;
    while y < height {
        let line = terminal.viewport_line(y)?;
        y = line.rows.end;
        if line.rows.len() < 2
            || !terminal
                .viewport_plain_text(line.rows.clone())?
                .contains("://")
        {
            continue;
        }
        let text = terminal.viewport_text(line.rows.clone())?;
        for url in urls(&text.text, &line) {
            let uri = &text.text[url.clone()];
            for (index, cell) in text.cells.iter().enumerate() {
                if !url.contains(&cell.byte) || cell.x >= area.width || cell.y >= height {
                    continue;
                }
                let end = text
                    .cells
                    .get(index + 1)
                    .map_or(text.text.len(), |next| next.byte);
                links.push((
                    (area.x + cell.x, area.y + cell.y),
                    text.text[cell.byte..end].to_owned(),
                    uri.to_owned(),
                ));
            }
        }
    }
    Ok(links)
}

/// Whether a soft-wrapped line through a row of `patch` shows a URL. Rows in
/// the patch are read from it.
pub(super) fn in_patch(terminal: &Terminal, patch: &[(u16, Vec<CellData>)]) -> Result<bool, Error> {
    let mut checked_end = 0;
    let mut text = String::new();
    for (y, _) in patch {
        if *y < checked_end {
            continue;
        }
        let line = terminal.viewport_line(*y)?;
        checked_end = line.rows.end;
        if line.rows.len() < 2 {
            continue;
        }
        text.clear();
        for row in line.rows.clone() {
            match patch.binary_search_by_key(&row, |(y, _)| *y) {
                Ok(index) => text.extend(patch[index].1.iter().map(|cell| cell.symbol.as_str())),
                Err(_) => text.push_str(&terminal.viewport_plain_text(row..row + 1)?),
            }
        }
        if !urls(&text, &line).is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Byte ranges of the `scheme://` URLs in `text`, the visible text of `line`,
/// that the viewport shows whole.
fn urls(text: &str, line: &ViewportLine) -> Vec<Range<usize>> {
    let mut urls = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find("://") {
        let separator = from + found;
        let end = text[separator..]
            .find(|ch: char| ch.is_whitespace() || TERMINATORS.contains(&ch))
            .map_or(text.len(), |len| separator + len);
        from = end;
        // RFC 3986 scheme: a letter, then letters, digits, "+", "-" or ".".
        let scheme_len = text[..separator]
            .chars()
            .rev()
            .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
            .count();
        let start = separator - scheme_len;
        if !text[start..].starts_with(|ch: char| ch.is_ascii_alphabetic()) {
            continue;
        }
        // The part outside the viewport is unknown.
        if (start == 0 && line.continues_above) || (end == text.len() && line.continues_below) {
            continue;
        }
        let url = trim_end(&text[start..end]);
        if url.len() > scheme_len + "://".len() {
            urls.push(start..start + url.len());
        }
    }
    urls
}

/// `url` without trailing punctuation. A closing bracket stays when it closes
/// one opened inside the URL.
fn trim_end(mut url: &str) -> &str {
    const CLOSERS: &str = ")]}";
    let mut unclosed = ["()", "[]", "{}"].map(|pair| {
        let (open, close) = pair.split_at(1);
        url.matches(open).count() as isize - url.matches(close).count() as isize
    });
    while let Some(last) = url.chars().next_back() {
        let trim = match last {
            '\'' | '.' | ',' | ';' | ':' | '!' | '?' => true,
            ')' | ']' | '}' => {
                let unclosed = &mut unclosed[CLOSERS.find(last).unwrap_or_default()];
                *unclosed += 1;
                *unclosed <= 0
            }
            _ => false,
        };
        if !trim {
            break;
        }
        url = &url[..url.len() - last.len_utf8()];
    }
    url
}
