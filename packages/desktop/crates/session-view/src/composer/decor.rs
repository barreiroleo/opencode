//! What a plugin paints over the prompt's text: a block caret and highlighted ranges. Paint
//! only. It never changes the text, the selection or the layout.

use std::ops::Range;

use rune::{CaretStyle, Color, El, TextEdit, TextHighlight};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::palette::Pal;

/// How a range is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DecorKind {
    /// A selection.
    Visual,
    /// A yank flash.
    Yank,
    /// A search match, in a warm translucent wash that keeps the text colour.
    Search,
}

/// The decorations of one prompt, in UTF-8 byte offsets of its text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Decor {
    /// Draw the collapsed caret as the character after it, inverted.
    pub block: bool,
    pub ranges: Vec<(Range<usize>, DecorKind)>,
}

impl Decor {
    pub fn is_empty(&self) -> bool {
        !self.block && self.ranges.is_empty()
    }
}

/// How the block caret draws.
enum Cell {
    /// The grapheme under the caret, inverted.
    Glyph(Range<usize>),
    /// A wide bar, where no glyph sits under the caret.
    Wide,
}

/// The block caret's cell. `None` keeps the native caret: while the field has no focus or an IME
/// is composing, with a selection, a secure field or an empty one (the native caret over the
/// placeholder hides none of it).
fn cell(edit: &TextEdit) -> Option<Cell> {
    let at = edit.focus;
    let live = edit.focused && edit.anchor == at && !edit.is_composing() && !edit.is_secure();
    if !live || edit.text.is_empty() {
        return None;
    }
    if edit.pills().any(|(r, _)| r.start <= at && at < r.end) {
        return Some(Cell::Wide);
    }
    let rest = edit.text.get(at..)?;
    Some(match rest.graphemes(true).next() {
        Some(g) if !g.starts_with(['\n', '\r']) => Cell::Glyph(at..at + g.len()),
        _ => Cell::Wide,
    })
}

fn highlight(p: &Pal, range: Range<usize>, kind: DecorKind) -> TextHighlight {
    let mark = match kind {
        DecorKind::Visual => TextHighlight::new(range, p.accent).color(p.bg_deep),
        DecorKind::Yank => TextHighlight::new(range, p.accent.alpha(0.45)),
        DecorKind::Search => TextHighlight::new(range, p.warning.alpha(if p.dark { 0.45 } else { 0.40 })),
    };
    mark.pad(0.0).radius(0.0).vpad(0.0)
}

/// `prompt` with `decor` painted over `edit`'s text. Ranges that do not sit on character
/// boundaries of the text are dropped.
pub(super) fn paint(p: &Pal, prompt: El, edit: &TextEdit, decor: &Decor) -> El {
    let text = &edit.text;
    let mut ranges: Vec<_> = decor
        .ranges
        .iter()
        .filter(|(r, _)| r.start < r.end && text.is_char_boundary(r.start) && text.is_char_boundary(r.end))
        .collect();
    // Search paints first, so a selection or yank flash over a match stays visible.
    ranges.sort_by_key(|(_, kind)| *kind != DecorKind::Search);
    let mut marks: Vec<TextHighlight> = ranges.into_iter().map(|(r, kind)| highlight(p, r.clone(), *kind)).collect();
    let mut prompt = prompt;
    match decor.block.then(|| cell(edit)).flatten() {
        Some(Cell::Glyph(r)) => {
            // The caret's own ink swaps with its background, so the glyph reads inverted.
            marks.push(TextHighlight::new(r, p.text).color(super::composer_fill(p)).pad(0.0).radius(0.0).vpad(0.0));
            prompt = prompt.caret_color(Color::TRANSPARENT);
        }
        Some(Cell::Wide) => {
            prompt = prompt
                .caret_style(CaretStyle::new().width(8.0).inset(0.0).radius(0.0))
                .caret_color(p.text);
        }
        None => {}
    }
    if marks.is_empty() { prompt } else { prompt.text_highlights(marks) }
}
