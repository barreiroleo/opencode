use std::cell::RefCell;
use crate::App;
use rune::Tx;

pub(crate) type Writes = Vec<Box<dyn FnOnce(&mut App, &mut Tx) + Send>>;

struct Batch {
    plugin: String,
    vm: u64,
    writes: Writes,
}

thread_local! {
    static ACTIVE: RefCell<Option<Batch>> = const { RefCell::new(None) };
}

// Each cx::enter masks its caller's batch, including nested entries into the same VM.
pub(super) struct Restore(Option<Batch>);

impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.replace(self.0.take());
    }
}

pub(super) fn suspend() -> Restore {
    Restore(ACTIVE.take())
}

pub(crate) fn capture<R>(plugin: &str, vm: u64, run: impl FnOnce() -> R) -> (R, Writes) {
    let _restore = suspend();
    ACTIVE.set(Some(Batch { plugin: plugin.to_owned(), vm, writes: Vec::new() }));
    let result = run();
    (result, ACTIVE.take().unwrap().writes)
}

pub(crate) fn stage<F>(plugin: &str, vm: u64, write: F) -> Result<(), F>
where
    F: FnOnce(&mut App, &mut Tx) + Send + 'static,
{
    ACTIVE.with_borrow_mut(|slot| {
        let Some(batch) = slot else { return Err(write) };
        if batch.vm != vm || batch.plugin != plugin {
            return Err(write);
        }
        batch.writes.push(Box::new(write));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_callbacks_and_other_instances_cannot_write_to_the_outer_batch() {
        let (_, writes) = capture("outer", 1, || {
            assert!(stage("other", 1, |_, _| {}).is_err());
            assert!(stage("outer", 2, |_, _| {}).is_err());
            {
                let _entry = suspend();
                assert!(stage("outer", 1, |_, _| {}).is_err());
            }
            let (_, nested) = capture("outer", 1, || {
                assert!(stage("outer", 1, |_, _| {}).is_ok());
            });
            assert_eq!(nested.len(), 1);
            assert!(stage("outer", 1, |_, _| {}).is_ok());
        });
        assert_eq!(writes.len(), 1);
        assert!(stage("outer", 1, |_, _| {}).is_err());
    }
}
