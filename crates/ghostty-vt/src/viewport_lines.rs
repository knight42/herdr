//! Soft-wrapped lines of the viewport, read as text.
use std::mem;
use std::ops::Range;

use super::{
    ffi, ghostty_viewport_point, grid_ref_graphemes_into, grid_ref_wide, grid_ref_wrap_state,
    CellWide, Error, FormatterFormat, Terminal,
};

/// The visible rows of a soft-wrapped line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewportLine {
    pub rows: Range<u16>,
    /// The line starts above the viewport.
    pub continues_above: bool,
    /// The line ends below the viewport.
    pub continues_below: bool,
}

/// Text of viewport cells, joined across soft wraps.
#[derive(Debug, Default)]
pub struct ViewportText {
    /// A blank cell reads as a space.
    pub text: String,
    /// Each cell's text starts at `byte` in `text`, in reading order.
    pub cells: Vec<ViewportTextCell>,
}

#[derive(Debug, Clone, Copy)]
pub struct ViewportTextCell {
    pub byte: usize,
    pub x: u16,
    pub y: u16,
}

impl Terminal {
    /// The soft-wrapped line through viewport row `y`.
    pub fn viewport_line(&self, y: u16) -> Result<ViewportLine, Error> {
        let rows = self.rows()?;
        let wrap_state =
            |y: u16| grid_ref_wrap_state(&self.grid_ref(ghostty_viewport_point(0, y.into()))?);
        let mut start = y;
        let mut continues_above = wrap_state(start)?.1;
        while continues_above && start > 0 {
            start -= 1;
            continues_above = wrap_state(start)?.1;
        }
        let mut end = y;
        let mut continues_below = wrap_state(end)?.0;
        while continues_below && end + 1 < rows {
            end += 1;
            continues_below = wrap_state(end)?.0;
        }
        Ok(ViewportLine {
            rows: start..end + 1,
            continues_above,
            continues_below,
        })
    }

    /// Plain text of viewport `rows`, joined across soft wraps. One call
    /// formats all of it, so it is much cheaper than
    /// [`Terminal::viewport_text`], but it has no cell positions.
    pub fn viewport_plain_text(&self, rows: Range<u16>) -> Result<String, Error> {
        if rows.is_empty() {
            return Ok(String::new());
        }
        let selection = ffi::GhosttySelection {
            size: mem::size_of::<ffi::GhosttySelection>(),
            start: self.grid_ref(ghostty_viewport_point(0, rows.start.into()))?,
            end: self.grid_ref(ghostty_viewport_point(
                self.cols()?.saturating_sub(1),
                (rows.end - 1).into(),
            ))?,
            rectangle: false,
        };
        self.format_selection(&selection, FormatterFormat::Plain, true, false)
    }

    /// Text of viewport `rows`, read as one line.
    pub fn viewport_text(&self, rows: Range<u16>) -> Result<ViewportText, Error> {
        let cols = self.cols()?;
        let mut text = ViewportText::default();
        let mut graphemes = Vec::new();
        for y in rows {
            let mut cell = self.grid_ref(ghostty_viewport_point(0, y.into()))?;
            for x in 0..cols {
                cell.x = x;
                // A wide character's spacer cells carry no text.
                if matches!(
                    grid_ref_wide(&cell)?,
                    CellWide::SpacerHead | CellWide::SpacerTail
                ) {
                    continue;
                }
                grid_ref_graphemes_into(&cell, &mut graphemes)?;
                text.cells.push(ViewportTextCell {
                    byte: text.text.len(),
                    x,
                    y,
                });
                if graphemes.is_empty() {
                    text.text.push(' ');
                }
                text.text
                    .extend(graphemes.iter().copied().filter_map(char::from_u32));
            }
        }
        Ok(text)
    }
}
