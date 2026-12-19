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

fn replace_ops(app: &mut App, ops: &[spec::ComposerEditOp]) -> bool {
    let ops: Vec<_> = ops.iter().filter(|op| op.kind == "replace").collect();
    if ops.is_empty() {
        return false;
    }
    app.composer.undo_group(|edit| {
        for op in ops {
            let a = offset(&edit.text, op.start);
            let b = offset(&edit.text, op.stop);
            edit.set_selection(a.min(b), a.max(b));
            edit.insert(&op.text);
        }
    });
    true
}

fn set_selection(app: &mut App, sel: &spec::ComposerKeySelection) {
    let anchor = offset(&app.composer.text, sel.anchor);
    let focus = offset(&app.composer.text, sel.focus);
    app.composer.set_selection(anchor, focus);
}

/// Applies `ops` (one undo step), then `selection`, then `reveal`, and tells the composer it
/// changed. The caller returns `true` from the key handler whatever this does.
pub fn apply(app: &mut App, result: &spec::ComposerKeyResult, tx: &mut Tx) {
    tx.instant();
    let edited = replace_ops(app, result.ops.as_deref().unwrap_or_default());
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
