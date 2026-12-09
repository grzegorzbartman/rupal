//! The task-local values of a request on another thread.
//!
//! A request's task-local values ([`crate::RequestContext`], the active
//! workspace, ...) exist only while the request's task runs. A template
//! thread of rupal-theme runs synchronous request code too: it renders simple render arrays in place, with
//! their `#pre_render` and preprocess callbacks, which read the request's
//! settings and time. [`capture`] takes the values of the current task;
//! [`Captured::enter`] makes them current on the calling thread for one
//! synchronous call (`tokio::task::LocalKey::sync_scope`).
//!
//! A crate with a task-local that synchronous code reads registers a
//! [`Carrier`] with `inventory::submit!`.

/// A task-local value of the current task, taken by a [`Carrier`].
pub trait Entered: Send {
    /// Runs `f` with the value current on this thread.
    fn enter(self: Box<Self>, f: &mut dyn FnMut());
}

/// Takes one task-local value of the current task (`None`: not set).
pub struct Carrier {
    /// Takes the value.
    pub capture: fn() -> Option<Box<dyn Entered>>,
}

impl std::fmt::Debug for Carrier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Carrier").finish_non_exhaustive()
    }
}

inventory::collect!(Carrier);

/// The task-local values of the task that called [`capture`].
pub struct Captured(Vec<Box<dyn Entered>>);

impl std::fmt::Debug for Captured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Captured").field(&self.0.len()).finish()
    }
}

/// The task-local values of the current task (of every registered
/// [`Carrier`]).
#[must_use]
pub fn capture() -> Captured {
    Captured(
        inventory::iter::<Carrier>
            .into_iter()
            .filter_map(|c| (c.capture)())
            .collect(),
    )
}

impl Captured {
    /// Runs `f` on this thread with the captured values current. `None`
    /// only when a carrier did not run its callback.
    pub fn enter<R>(self, f: impl FnOnce() -> R) -> Option<R> {
        let mut f = Some(f);
        let mut out = None;
        enter_all(self.0, &mut || {
            if let Some(f) = f.take() {
                out = Some(f());
            }
        });
        out
    }
}

fn enter_all(mut list: Vec<Box<dyn Entered>>, f: &mut dyn FnMut()) {
    match list.pop() {
        None => f(),
        Some(last) => last.enter(&mut || enter_all(std::mem::take(&mut list), f)),
    }
}
