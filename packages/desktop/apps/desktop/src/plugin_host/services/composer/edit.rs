//! Applies a plugin key handler's declarative [`spec::ComposerKeyResult`] to the composer,
//! inside the key event that produced it.

use opencode_plugin_spec as spec;
use rune::Tx;

use crate::App;
use crate::plugin_host::editors::utf16_to_utf8;

fn offset(text: &str, utf16: i64) -> usize {
    utf16_to_utf8(text, usize::try_from(utf16.max(0)).unwrap_or(usize::MAX))
}

fn set_selection(app: &mut App, sel: &spec::ComposerKeySelection) {
    let anchor = offset(&app.composer.text, sel.anchor);
    let focus = offset(&app.composer.text, sel.focus);
    app.composer.set_selection(anchor, focus);
}

/// Applies `selection`, then `reveal`, then `action`, and bumps the composer surface. The caller
/// returns `true` from the key handler whatever this does.
pub fn apply(app: &mut App, result: &spec::ComposerKeyResult, tx: &mut Tx) {
    tx.instant();
    if let Some(sel) = result.selection.as_ref() {
        set_selection(app, sel);
    }
    if result.reveal == Some(true) {
        tx.scroll_into_view("prompt");
    }
    if let Some(action) = result.action.as_deref() {
        super::action::run(app, action, tx);
    }
    crate::plugin_host::bump_scope(crate::plugin_host::SurfaceScope::Composer);
}
