//! Applies declarative [`spec::ComposerEditOp`] edits to the composer.

use opencode_plugin_spec as spec;
use rune::Tx;
use session_view::composer::ComposerHost as _;

use crate::App;
use super::ranges::{cover_pills, offset};

/// A replace op with its fields present, as UTF-16 offsets.
struct Replace<'a> {
    start: i64,
    stop: i64,
    text: &'a str,
}

fn replace_of(op: &spec::ComposerEditOp) -> Option<Replace<'_>> {
    Some(Replace { start: op.start?, stop: op.stop?, text: op.text.as_deref()? })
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

/// Applies `ops` then `selection` and tells the composer it changed.
fn apply_edits(app: &mut App, ops: &[spec::ComposerEditOp], selection: Option<&spec::ComposerKeySelection>, tx: &mut Tx) {
    let edited = apply_ops(app, ops);
    if let Some(sel) = selection {
        set_selection(app, sel);
    }
    if edited {
        app.composer.mark_edited();
        app.composer_on_change(tx);
    }
}

/// `Composer.ReplaceRanges`: the hook's edits outside a key event.
pub fn replace_ranges(
    app: &mut App,
    ops: &[spec::ComposerEditOp],
    selection: Option<&spec::ComposerKeySelection>,
    tx: &mut Tx,
) {
    tx.instant();
    apply_edits(app, ops, selection, tx);
    crate::plugin_host::bump_scope(crate::plugin_host::SurfaceScope::Composer);
}
