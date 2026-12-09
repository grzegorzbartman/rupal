//! The request context: the Rust replacement for `\Drupal::` static calls.
//!
//! Laravel for Rust uses a `tokio::task_local!` context. Rupal does the same: each request task runs inside
//! [`RequestContext::scope`]. Code in that task reads the context with
//! [`RequestContext::with`] instead of a global container.
//!
//! The context holds one registry snapshot for the full request
//!: a module install during the request does not change
//! the hooks that this request sees.

use crate::kernel::RegistrySnapshot;
use crate::settings::Settings;
use crate::time::RequestTime;
use std::future::Future;
use std::sync::Arc;

/// Per-request state.
#[derive(Debug, Clone)]
pub struct RequestContext {
    /// The registry snapshot for this request.
    pub snapshot: Arc<RegistrySnapshot>,
    /// Site settings.
    pub settings: Arc<Settings>,
    /// Request time (`datetime.time`).
    pub time: RequestTime,
}

tokio::task_local! {
    static CONTEXT: RequestContext;
}

impl RequestContext {
    /// Runs `fut` with this context.
    pub async fn scope<F: Future>(self, fut: F) -> F::Output {
        CONTEXT.scope(self, fut).await
    }

    /// Calls `f` with the context of the current task.
    /// Returns `None` outside of [`RequestContext::scope`].
    pub fn with<R>(f: impl FnOnce(&RequestContext) -> R) -> Option<R> {
        CONTEXT.try_with(f).ok()
    }
}

/// The context on a template thread ([`crate::thread_scope`]).
struct EnteredContext(RequestContext);

impl crate::thread_scope::Entered for EnteredContext {
    fn enter(self: Box<Self>, f: &mut dyn FnMut()) {
        CONTEXT.sync_scope(self.0, f);
    }
}

inventory::submit! {
    crate::thread_scope::Carrier {
        capture: || {
            RequestContext::with(Clone::clone).map(|c| {
                Box::new(EnteredContext(c)) as Box<dyn crate::thread_scope::Entered>
            })
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Clock;
    use crate::{CoreExtension, Kernel};

    fn context(clock: i64) -> RequestContext {
        let kernel = Kernel::boot(CoreExtension::default()).unwrap();
        RequestContext {
            snapshot: kernel.snapshot(),
            settings: Arc::new(Settings::default()),
            time: RequestTime::start(Clock::Fixed(clock)),
        }
    }

    #[tokio::test]
    async fn each_task_sees_its_own_context() {
        assert!(RequestContext::with(|_| ()).is_none());
        let a = tokio::spawn(context(100).scope(async {
            tokio::task::yield_now().await;
            RequestContext::with(|c| c.time.request_time())
        }));
        let b = tokio::spawn(
            context(200).scope(async { RequestContext::with(|c| c.time.request_time()) }),
        );
        assert_eq!(a.await.unwrap(), Some(100));
        assert_eq!(b.await.unwrap(), Some(200));
    }

    /// A template thread sees the context of the request that sent its
    /// template (`thread_scope`).
    #[tokio::test]
    async fn captured_context_is_current_on_another_thread() {
        assert_eq!(
            crate::thread_scope::capture()
                .enter(|| RequestContext::with(|c| c.time.request_time()))
                .unwrap(),
            None
        );
        let captured = context(300)
            .scope(async { crate::thread_scope::capture() })
            .await;
        let seen = std::thread::spawn(move || {
            let inside = captured
                .enter(|| RequestContext::with(|c| c.time.request_time()))
                .unwrap();
            (inside, RequestContext::with(|_| ()).is_none())
        })
        .join()
        .unwrap();
        assert_eq!(seen, (Some(300), true));
    }
}
