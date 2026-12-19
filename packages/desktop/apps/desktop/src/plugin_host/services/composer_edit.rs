//! Applies a plugin key handler's declarative [`spec::ComposerKeyResult`] to the composer,
//! inside the key event that produced it.

use opencode_plugin_spec as spec;
use rune::Tx;
use session_view::composer::ComposerHost as _;

use crate::App;
use crate::plugin_host::editors::utf16_to_utf8;

fn offset(text: &str, utf16: i64) -> usize {
    utf16_to_utf8(text, usize::try_from(utf16.max(0)).unwrap_or(usize::MAX))
}

/// A replace op with its fields present, as UTF-16 offsets.
struct Replace<'a> {
    start: i64,
    stop: i64,
    text: &'a str,
}

fn replace_of(op: &spec::ComposerEditOp) -> Option<Replace<'_>> {
    Some(Replace { start: op.start?, stop: op.stop?, text: op.text.as_deref()? })
}

/// Grows `a..b` to cover every pill it cuts into, like `replace_with_pill`.
fn cover_pills(edit: &rune::TextEdit, mut a: usize, mut b: usize) -> (usize, usize) {
    for (r, _) in edit.pills() {
        let cuts = (r.start < b && a < r.end) || (a == b && r.start < a && a < r.end);
        if cuts {
            a = a.min(r.start);
            b = b.max(r.end);
        }
    }
    (a, b)
}

fn replace_group(app: &mut App, run: &[Replace<'_>]) {
    app.composer.undo_group(|edit| {
        for op in run {
            let a = offset(&edit.text, op.start);
            let b = offset(&edit.text, op.stop);
            let (a, b) = cover_pills(edit, a.min(b), a.max(b));
            edit.set_selection(a, b);
            edit.insert(op.text);
        }
    });
}

/// Applies `ops` in order. Consecutive `replace` ops share one undo group, which is closed
/// before any `undo`/`redo` because Rune ignores history steps inside an open group. Ops that
/// are invalid or of an unknown kind are skipped. Returns whether anything ran.
fn apply_ops(app: &mut App, ops: &[spec::ComposerEditOp]) -> bool {
    let mut run: Vec<Replace<'_>> = Vec::new();
    let mut edited = false;
    for op in ops {
        match op.kind.as_str() {
            "replace" => run.extend(replace_of(op)),
            "undo" | "redo" => {
                replace_group(app, &run);
                edited |= !run.is_empty();
                run.clear();
                if op.kind == "undo" {
                    app.composer.undo();
                } else {
                    app.composer.redo();
                }
                edited = true;
            }
            _ => {}
        }
    }
    replace_group(app, &run);
    edited || !run.is_empty()
}

fn set_selection(app: &mut App, sel: &spec::ComposerKeySelection) {
    let anchor = offset(&app.composer.text, sel.anchor);
    let focus = offset(&app.composer.text, sel.focus);
    app.composer.set_selection(anchor, focus);
}

/// Applies `ops`, then `selection`, then `reveal`, and tells the composer it
/// changed. The caller returns `true` from the key handler whatever this does.
pub fn apply(app: &mut App, result: &spec::ComposerKeyResult, tx: &mut Tx) {
    tx.instant();
    let edited = apply_ops(app, result.ops.as_deref().unwrap_or_default());
    if let Some(sel) = &result.selection {
        set_selection(app, sel);
    }
    if result.reveal == Some(true) {
        tx.scroll_into_view("prompt");
    }
    if edited {
        app.composer.mark_edited();
        app.composer_on_change(tx);
    }
    crate::plugin_host::bump_scope(crate::plugin_host::SurfaceScope::Composer);
}
