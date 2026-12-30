//! Plugin composer key handlers (`ctx.AddComposerKeyHandler`). The host calls each handler
//! synchronously, before any other key handling, and applies the declarative result it returns.

use opencode_kit::servers::ServerKey;
use opencode_plugin_runtime::js::{decode_data, map};
use opencode_plugin_spec as spec;
use rune::{KeyEvent, Tx};
use rune_psychoscript::Data;

use crate::App;
use crate::plugin_host::cx;
use crate::plugin_host::editors::utf8_to_utf16;
use crate::plugin_host::runtime::engine;
use crate::plugin_host::ui::surface::key_fields;

use super::edit as composer_edit;

/// What a handler asked for. Anything unparseable is [`Verdict::Pass`].
enum Verdict {
    Pass,
    Consume(spec::ComposerKeyResult),
}

/// Runs the plugin handlers over `ev` in `(order, plugin id)` order. Returns `true` when one
/// consumed the key, after applying its result.
pub fn handle(app: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if app.composer.is_composing() {
        return false;
    }
    let Some(result) = first_consumer(app, ev, tx) else { return false };
    composer_edit::apply(app, &result, tx);
    true
}

fn origin_matches_key(origin: &str, key: &ServerKey) -> bool {
    let norm = origin.trim_end_matches('/');
    if key.is_sidecar() {
        crate::servers::runtime::own_server().is_some_and(|s| s.base.trim_end_matches('/') == norm)
    } else {
        key.as_str().trim_end_matches('/') == norm
    }
}

fn origin_matches_app(origin: Option<&str>, app: &App) -> bool {
    origin.is_none_or(|o| origin_matches_key(o, crate::servers::runtime::active(app)))
}

fn first_consumer(app: &App, ev: &KeyEvent, tx: &Tx) -> Option<spec::ComposerKeyResult> {
    let plugins = rune::Tracked::untracked(&app.plugins);
    let mut handlers = Vec::new();
    for (_, p) in plugins.running() {
        if !origin_matches_app(p.half.server.as_deref(), app) {
            continue;
        }
        let c = p.half.contribs.borrow();
        for h in &c.composer_key_handlers {
            if let Some(f) = h.f("onKey") {
                handlers.push((h.spec.order.unwrap_or(0.0), p.manifest.id.clone(), p, f.clone()));
            }
        }
    }
    if handlers.is_empty() {
        return None;
    }
    handlers.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let eng = engine::ready(app)?;
    let event = event_data(app, ev, tx);
    for (_, _, p, f) in handlers {
        let Some(script) = p.adopted_script() else { continue };
        let raw = cx::enter(app, || (eng.eval_fn)(script, &f, std::slice::from_ref(&event)));
        if let Verdict::Consume(r) = verdict(raw) {
            return Some(r);
        }
    }
    None
}

fn utf16(text: &str, utf8: usize) -> i64 {
    i64::try_from(utf8_to_utf16(text, utf8)).unwrap_or(i64::MAX)
}

/// Whether the host takes the arrows, Tab and Enter for a list: the suggestions or history
/// popover, the + menu or a picker (the blockers `history_key` itself checks).
fn popover_open(app: &App) -> bool {
    app.kernel.slots.get(&crate::suggestions::SUGGEST).state.is_open()
        || app.kernel.slots.get(&crate::add_menu::ADD_MENU).open()
        || app.composer_ext.pickers.open().is_some()
}

fn event_data(app: &App, ev: &KeyEvent, tx: &Tx) -> Data {
    let fields = key_fields("", ev).into_iter().filter(|(k, _)| *k != "kind");
    let mut all: Vec<_> = fields.collect();
    all.push(("repeat", Data::Bool(tx.key_repeat())));
    all.push(("popoverOpen", Data::Bool(popover_open(app))));
    let text = &app.composer.text;
    all.push(("anchor", Data::Integer(utf16(text, app.composer.anchor))));
    all.push(("focus", Data::Integer(utf16(text, app.composer.focus))));
    map(all)
}

fn verdict(raw: Option<Data>) -> Verdict {
    match raw {
        Some(Data::Bool(true)) => Verdict::Consume(spec::ComposerKeyResult { consume: true, ..Default::default() }),
        Some(d @ Data::Map(_)) => match decode_data::<spec::ComposerKeyResult>(&d) {
            Ok(r) if r.consume => Verdict::Consume(r),
            _ => Verdict::Pass,
        },
        _ => Verdict::Pass,
    }
}
