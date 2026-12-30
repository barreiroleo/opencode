//! Plugin composer decorations (`Composer.SetDecorations`): a block or underline caret and
//! highlighted ranges painted over the prompt's text. Paint only, so the text and the selection
//! are never touched.
//!
//! Each plugin owns one entry that every call replaces. An entry belongs to the route and the
//! exact text it was set for, so it never paints over other text. Edits and route changes drop
//! it, and so do stopping or reloading the plugin that set it.

use std::collections::BTreeMap;
use std::hash::{Hash as _, Hasher as _};

use opencode_kernel::Slot;
use opencode_plugin_spec as spec;
use rune::Tx;
use session_view::composer::{Decor, DecorKind};

use crate::App;
use crate::plugin_host::editors::utf16_to_utf8;
use crate::plugin_host::services::composer_state::{current_route_key, route_key_matches};

/// More ranges than a plugin can need (one per line of a block selection). The rest are dropped.
const MAX_RANGES: usize = 1024;

/// Who paints: the plugin and the VM it paints from, so a hot reload drops what the old VM left.
#[derive(Clone)]
pub struct Owner {
    pub plugin: String,
    pub vm: Option<u64>,
}

struct Painted {
    vm: Option<u64>,
    seq: u64,
    route_key: String,
    /// Fingerprint of the text the ranges were set for.
    text: u64,
    decor: Decor,
}

pub enum Event {
    Set { owner: Owner, route_key: String, text: u64, decor: Decor },
    Clear { plugin: String },
    ClearAll,
    RouteChanged(String),
    Reap { plugin: String, keep_vm: Option<u64> },
}

/// Idle is no entry. Painted is an entry. [`DecorStore::step`] is the only transition.
#[derive(Default)]
pub struct DecorStore {
    seq: u64,
    version: u64,
    entries: BTreeMap<String, Painted>,
}

impl DecorStore {
    /// Steps the store. Returns `true` when what is painted may have changed.
    pub fn step(&mut self, event: Event) -> bool {
        let changed = match event {
            Event::Set { owner, route_key, text, decor } => {
                self.seq = self.seq.wrapping_add(1);
                let painted = Painted { vm: owner.vm, seq: self.seq, route_key, text, decor };
                self.entries.insert(owner.plugin, painted);
                true
            }
            Event::Clear { plugin } => self.entries.remove(&plugin).is_some(),
            Event::ClearAll => {
                let any = !self.entries.is_empty();
                self.entries.clear();
                any
            }
            Event::RouteChanged(key) => {
                let before = self.entries.len();
                self.entries.retain(|_, e| e.route_key == key);
                self.entries.len() != before
            }
            Event::Reap { plugin, keep_vm } => {
                let stale = self.entries.get(&plugin).is_some_and(|e| keep_vm.is_none() || e.vm != keep_vm);
                if stale {
                    self.entries.remove(&plugin);
                }
                stale
            }
        };
        if changed {
            self.version = self.version.wrapping_add(1);
        }
        changed
    }
}

/// Kernel-registered slot storing per-plugin composer decorations.
pub(crate) static COMPOSER_DECOR: Slot<DecorStore> = Slot::new();

fn offset(text: &str, utf16: i64) -> usize {
    utf16_to_utf8(text, usize::try_from(utf16.max(0)).unwrap_or(usize::MAX))
}

/// Grows `a..b` to cover every pill it cuts into.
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

fn text_stamp(text: &str) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    text.hash(&mut h);
    h.finish()
}

/// The ranges as UTF-8 offsets of the composer's text. Ranges that are empty, inverted or of an
/// unknown kind are dropped, and one that cuts a pill grows to cover it.
fn decor_of(app: &App, d: &spec::ComposerDecorations) -> Decor {
    let edit = rune::Tracked::untracked(&app.composer);
    let mut ranges = Vec::new();
    for r in d.ranges.iter().flatten().take(MAX_RANGES) {
        let kind = match r.kind.as_str() {
            "visual" => DecorKind::Visual,
            "yank" => DecorKind::Yank,
            "search" => DecorKind::Search,
            _ => continue,
        };
        if r.start >= r.end {
            continue;
        }
        let (a, b) = (offset(&edit.text, r.start), offset(&edit.text, r.end));
        if a < b {
            let (a, b) = cover_pills(edit, a, b);
            ranges.push((a..b, kind));
        }
    }
    Decor { block: d.block == Some(true), underline: d.underline == Some(true), ranges }
}

/// Sets what `owner` paints over the composer's current text. An empty value clears it.
pub fn set(app: &mut App, owner: &Owner, d: &spec::ComposerDecorations, tx: &mut Tx) {
    let decor = decor_of(app, d);
    let event = if decor.is_empty() {
        if !app.kernel.slots.untracked(&COMPOSER_DECOR).entries.contains_key(&owner.plugin) {
            return;
        }
        Event::Clear { plugin: owner.plugin.clone() }
    } else {
        let text = text_stamp(&rune::Tracked::untracked(&app.composer).text);
        Event::Set { owner: owner.clone(), route_key: current_route_key(app), text, decor }
    };
    if app.kernel.slots.get_mut(&COMPOSER_DECOR).step(event) {
        tx.instant();
    }
}

/// What `ComposerHost::composer_decor` paints: the latest entry that still belongs to the
/// current route and the current text.
pub fn active(app: &App) -> Option<&Decor> {
    let store = app.kernel.slots.get(&COMPOSER_DECOR);
    if store.entries.is_empty() {
        return None;
    }
    let text = text_stamp(&rune::Tracked::untracked(&app.composer).text);
    store
        .entries
        .values()
        .filter(|e| e.text == text && route_key_matches(app, &e.route_key))
        .max_by_key(|e| e.seq)
        .map(|e| &e.decor)
}

/// Version stamp for composer memoization.
pub fn version(app: &App) -> u64 {
    app.kernel.slots.untracked(&COMPOSER_DECOR).version
}

/// Drops every entry when the user edits or submits the composer's text.
pub fn on_edit(app: &mut App) {
    if !app.kernel.slots.untracked(&COMPOSER_DECOR).entries.is_empty() {
        app.kernel.slots.get_mut(&COMPOSER_DECOR).step(Event::ClearAll);
    }
}

/// Drops entries set for a route that is no longer the active one.
pub fn poll_route(app: &mut App) -> bool {
    let store = app.kernel.slots.untracked(&COMPOSER_DECOR);
    if store.entries.values().all(|e| route_key_matches(app, &e.route_key)) {
        return false;
    }
    let route = current_route_key(app);
    app.kernel.slots.get_mut(&COMPOSER_DECOR).step(Event::RouteChanged(route))
}

/// Drops a plugin's entry when it stops or reloads. `keep_vm` is the VM that survives a reload.
pub fn reap(app: &mut App, plugin: &str, keep_vm: Option<u64>) {
    if app.kernel.slots.untracked(&COMPOSER_DECOR).entries.contains_key(plugin) {
        app.kernel.slots.get_mut(&COMPOSER_DECOR).step(Event::Reap { plugin: plugin.to_owned(), keep_vm });
    }
}
