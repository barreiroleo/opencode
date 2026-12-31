//! Only the handler that consumes the key commits its composer writes.

use std::cell::Cell;

use opencode_plugin_runtime::js::{decode_data, map};
use opencode_plugin_spec as spec;
use rune::{KeyEvent, Tx};
use rune_psychoscript::Data;

use crate::App;
use crate::plugin_host::{contrib, cx};
use crate::plugin_host::cx::key_writes::{capture, Writes};
use crate::plugin_host::editors::utf8_to_utf16;
use crate::plugin_host::runtime::engine;
use crate::plugin_host::ui::surface::key_fields;

thread_local! {
    // Cache only absence. A server switch can change which registered handlers are eligible.
    static EMPTY: Cell<Option<(u64, u64, u64)>> = const { Cell::new(None) };
}

/// What a handler asked for. Anything unparseable is [`Verdict::Pass`].
enum Verdict {
    Pass,
    Consume(spec::ComposerKeyResult),
}

/// Runs the plugin handlers over `ev` in `(order, plugin id)` order. Returns `true` when one
/// consumed the key, after applying its edits.
pub fn handle(app: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if app.composer.is_composing() {
        return false;
    }
    let Some((result, writes)) = first_consumer(app, ev, tx) else { return false };
    for write in writes {
        write(app, tx);
    }
    if let Some(action) = result.action.as_deref() {
        super::action::run(app, action, tx);
    }
    crate::plugin_host::bump_scope(crate::plugin_host::SurfaceScope::Composer);
    true
}

fn first_consumer(app: &App, ev: &KeyEvent, tx: &Tx) -> Option<(spec::ComposerKeyResult, Writes)> {
    let stamp = (rune::Tracked::id(&app.plugins), rune::Tracked::version(&app.plugins), contrib::epoch());
    if EMPTY.get() == Some(stamp) {
        return None;
    }
    let plugins = rune::Tracked::untracked(&app.plugins);
    let mut handlers = Vec::new();
    let mut registered = false;
    for (_, p) in plugins.running() {
        let c = p.half.contribs.borrow();
        registered |= !c.composer_key_handlers.is_empty();
        if !super::matches_server(p.half.server.as_deref(), app) {
            continue;
        }
        for h in &c.composer_key_handlers {
            if let Some(f) = h.f("onKey") {
                handlers.push((h.spec.order.unwrap_or(0.0), p.manifest.id.clone(), p, f.clone()));
            }
        }
    }
    if handlers.is_empty() {
        if !registered {
            EMPTY.set(Some(stamp));
        }
        return None;
    }
    handlers.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let eng = engine::ready(app)?;
    let event = event_data(app, ev, tx);
    for (_, _, p, f) in handlers {
        let Some(script) = p.adopted_script() else { continue };
        let Some(vm) = p.half.adopted_vm.get() else { continue };
        let (raw, writes) = cx::enter(app, || capture(p.manifest.id.as_str(), vm, || {
            (eng.eval_fn)(script, &f, std::slice::from_ref(&event))
        }));
        if let Verdict::Consume(r) = verdict(raw) {
            return Some((r, writes));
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
    all.push(("bufferedWrites", Data::Bool(true)));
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
