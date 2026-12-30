use crate::plugin_host::editors::utf16_to_utf8;

pub(super) fn offset(text: &str, utf16: i64) -> usize {
    utf16_to_utf8(text, usize::try_from(utf16.max(0)).unwrap_or(usize::MAX))
}

/// Grows `a..b` to cover every pill it cuts into, like `replace_with_pill`.
pub(super) fn cover_pills(edit: &rune::TextEdit, mut a: usize, mut b: usize) -> (usize, usize) {
    for (r, _) in edit.pills() {
        let cuts = (r.start < b && a < r.end) || (a == b && r.start < a && a < r.end);
        if cuts {
            a = a.min(r.start);
            b = b.max(r.end);
        }
    }
    (a, b)
}
