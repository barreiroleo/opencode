//! Plugins can style the caret and highlight ranges without changing the text or selection.

use std::ops::Range;

use rune::{CaretShape, CaretStyle, El, TextEdit, TextHighlight};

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
    /// Draw a block at the collapsed caret.
    pub block: bool,
    pub underline: bool,
    pub ranges: Vec<(Range<usize>, DecorKind)>,
}

impl Decor {
    pub fn is_empty(&self) -> bool {
        !self.block && !self.underline && self.ranges.is_empty()
    }
}

fn caret(p: &Pal, prompt: El, edit: &TextEdit, decor: &Decor) -> El {
    let at = edit.focus;
    let live = edit.focused && edit.anchor == at && !edit.is_composing() && !edit.is_secure();
    if !live {
        return prompt;
    }
    let style = CaretStyle::new().inset(0.0).radius(0.0);
    let style = if decor.underline {
        style.shape(CaretShape::Underline).width(2.0)
    } else if !decor.block || edit.text.is_empty() {
        return prompt;
    } else if edit.pills().any(|(r, _)| r.contains(&at)) {
        style.width(8.0)
    } else {
        style.shape(CaretShape::Block).ink(super::composer_fill(p))
    };
    prompt.caret_style(style).caret_color(p.text)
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
    let marks: Vec<_> = ranges.into_iter().map(|(r, kind)| highlight(p, r.clone(), *kind)).collect();
    let prompt = caret(p, prompt, edit, decor);
    if marks.is_empty() { prompt } else { prompt.text_highlights(marks) }
}
