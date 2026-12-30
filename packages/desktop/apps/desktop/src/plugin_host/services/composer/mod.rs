//! Plugin composer key handlers and the edits they return.

mod action;
pub(crate) mod decor;
pub(crate) mod edit;
pub mod keys;

pub(crate) fn matches_server(origin: Option<&str>, app: &crate::App) -> bool {
    let Some(origin) = origin else { return true };
    let origin = origin.trim_end_matches('/');
    let key = crate::servers::runtime::active(app);
    if key.is_sidecar() {
        crate::servers::runtime::own_server().is_some_and(|s| s.base.trim_end_matches('/') == origin)
    } else {
        key.as_str().trim_end_matches('/') == origin
    }
}
