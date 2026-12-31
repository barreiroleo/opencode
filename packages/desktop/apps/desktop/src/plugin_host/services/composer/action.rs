//! The host actions a plugin key handler's result can ask for (`ComposerKeyResult.action`),
//! each the entry point the matching native key reaches.

use rune::{Key, KeyEvent, Mods, Tx};
use session_view::composer::ComposerHost as _;

use crate::App;

fn press(key: Key) -> KeyEvent {
    KeyEvent { key, mods: Mods::default() }
}

/// Runs `action` after the result's selection and reveal. Unknown or inapplicable actions do nothing.
pub fn run(app: &mut App, action: &str, tx: &mut Tx) {
    match action {
        // Auto-repeat never submits, as the native submit bind.
        "submit" => {
            if !tx.key_repeat() {
                app.send(tx);
            }
        }
        "newline" => {
            app.composer.insert("\n");
            app.composer_on_change(tx);
        }
        "historyPrev" => {
            app.history_key(&press(Key::Up), tx);
        }
        "historyNext" => {
            app.history_key(&press(Key::Down), tx);
        }
        "suggestNext" => {
            app.suggest_key(&press(Key::Down), tx);
        }
        "suggestPrev" => {
            app.suggest_key(&press(Key::Up), tx);
        }
        "suggestAccept" => {
            app.suggest_key(&press(Key::Tab), tx);
        }
        _ => {}
    }
}
