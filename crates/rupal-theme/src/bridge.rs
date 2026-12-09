//! Templates run synchronously (MiniJinja), the renderer is async: the
//! bridge between them.
//!
//! A top-level template (a theme call outside any template) runs on a
//! template thread. When it prints a render array (rupal-twig's render
//! callback), calls `attach_library()` or `url()`, the thread sends the
//! request to the async task that waits for the template and blocks until
//! the answer comes back. The async task renders the array with the renderer
//! and its render context, so metadata bubbles in print order, like PHP
//! `render_var()`, and the template gets the real markup
//! (`{{ content|render|striptags|trim }}` works).
//!
//! Nested templates (theme calls made while the async task renders an array
//! that a template printed) run re-entrantly on the SAME thread: the waiting
//! thread takes the nested template from its inbox and runs it inside the
//! waiting callback, on its own stack. The async task finds the thread of
//! its render in a task-local ([`scope`]). So one top-level render uses one
//! thread whatever the nesting depth, and the thread count is bounded by the
//! number of concurrent top-level renders. A semaphore (acquired only by
//! top-level renders, which hold no other template thread) caps that number;
//! more renders wait asynchronously for a thread. A nested template never
//! needs a second thread, so the cap cannot deadlock.
//!
//! Each hop between a template thread and the async task is two context
//! switches (about 10 µs each on the benchmark host); a full page had
//! thousands of them. Two shortcuts:
//!
//! - A printed array with nothing but `#markup` or `#plain_text` (or an
//!   empty one) renders where the template runs: it bubbles no metadata, so
//!   the renderer would only filter the markup
//!   ([`rupal_render::render_markup_only`]).
//! - Since revision 4, a printed array without lazy builders, placeholders
//!   and render cache keys (a link, an `html_tag`, a dropbutton, a views
//!   field, a form element, `attach_library()`) renders in place too:
//!   [`rupal_render::render_in_place`] runs `Renderer::render()` in one poll
//!   on the template's thread with a copy of the renderer
//!   ([`rupal_render::Renderer::shared`]); the metadata it bubbled waits in
//!   the bridge and goes to the async side in print order, with the next
//!   round trip or with the template's result. A template thread runs with
//!   the request's task-local values (`rupal_kernel::thread_scope`), so the
//!   `#pre_render` and preprocess callbacks see the same request.
//! - A template is first tried on the calling thread (the async worker) when
//!   the bridge expects it to need no renderer: a leaf template
//!   (`views_view_field`, `username`, `time`, ...) prints strings,
//!   attributes and markup arrays only, so it needs no thread hop at all.
//!   The attempt stops at the first printed array that needs the renderer,
//!   `attach_library()` or absolute `url()` (and at a low nesting depth: the
//!   worker's stack is smaller); the template then runs again on a template
//!   thread from the start. Templates have no side effects before their
//!   first renderer call (attributes are converted again for each run), so
//!   the second run gives the same output. The bridge learns which templates
//!   stop and stops trying them ([`try_inline`]).
//!
//! The inbox of a thread carries three messages: `Start` (a top-level
//! template, sent to an idle thread), `Job` (a nested template) and `Answer`
//! (the markup of a printed array, tagged with the request ID). Answers for
//! an outer waiting level that arrive while an inner level waits (concurrent
//! branches inside one render) are kept until that level waits again.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::time::Duration;

use rupal_component::url_helper::AllowedProtocols;
use rupal_php_compat::PhpArray;
use rupal_render::in_place::{self, InPlace};
use rupal_render::{BubbleableMetadata, Renderer};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc as amsc};

use crate::values::Converter;

/// A template run (top-level or nested) on a template thread.
pub(crate) type Job = Box<dyn FnOnce() + Send>;

/// A message to a template thread.
enum Inbox {
    /// A top-level template for an idle thread, with the permit of the
    /// thread limit (released after the thread is idle again).
    Start(Job, Option<OwnedSemaphorePermit>),
    /// A nested template; the thread waits in [`render_array`].
    Job(Job),
    /// The answer to the render request with this ID.
    Answer(u64, Result<String, String>),
}

/// What a template asks the async side: `Renderer::render()` of an array.
pub(crate) struct Request {
    pub(crate) id: u64,
    pub(crate) array: PhpArray,
    /// The metadata of the arrays rendered in place since the last request
    /// (merge it first, in order).
    pub(crate) bubbled: Vec<BubbleableMetadata>,
}

/// The template thread of one top-level render: where its nested templates
/// and the answers go. Only the async side holds the sender while the
/// thread works, so a dropped render (a closed connection) wakes the
/// waiting thread with an error.
pub(crate) struct TemplateThread {
    tx: mpsc::Sender<Inbox>,
}

impl TemplateThread {
    /// Runs a nested template on this thread.
    pub(crate) fn run_nested(&self, job: Job) -> Result<(), String> {
        self.tx
            .send(Inbox::Job(job))
            .map_err(|_| "rupal-theme: the template thread stopped".to_owned())
    }

    /// Answers the render request `id`.
    pub(crate) fn answer(&self, id: u64, result: Result<String, String>) {
        // A thread that is gone has nothing left to wait for.
        let _ = self.tx.send(Inbox::Answer(id, result));
    }
}

tokio::task_local! {
    /// The template thread of the top-level render that this task is in.
    static CURRENT_THREAD: Arc<TemplateThread>;
}

/// The template thread of the render this task is in (`None`: a top-level
/// render).
pub(crate) fn current() -> Option<Arc<TemplateThread>> {
    CURRENT_THREAD.try_with(Arc::clone).ok()
}

/// Runs `f` (the async rendering of a printed array) as part of the render
/// that owns `thread`: theme calls inside run their templates there.
pub(crate) async fn scope<F: Future>(thread: Arc<TemplateThread>, f: F) -> F::Output {
    CURRENT_THREAD.scope(thread, f).await
}

/// The bridge of the template that runs on this thread.
pub(crate) struct Bridge {
    /// Where printed arrays go; `None`: an inline attempt on the async
    /// worker, which stops at the first printed array ([`InlineAttempt`]).
    pub(crate) requests: Option<amsc::UnboundedSender<Request>>,
    pub(crate) converter: Converter,
    /// The renderer's allowed protocols: a printed `['#markup' => ...]`
    /// renders here ([`rupal_render::render_markup_only`]).
    pub(crate) protocols: Arc<AllowedProtocols>,
    /// The renderer of in-place renders.
    pub(crate) renderer: Option<Arc<Renderer>>,
    /// The metadata of the arrays rendered in place that the async side
    /// has not merged yet.
    pub(crate) pending: Vec<BubbleableMetadata>,
    /// The counts of the theme manager whose template this is.
    pub(crate) counts: Arc<BridgeCounters>,
}

thread_local! {
    /// The bridges of the templates on this thread (innermost last).
    static BRIDGES: RefCell<Vec<Bridge>> = const { RefCell::new(Vec::new()) };
    /// The inbox of this template thread.
    static INBOX: RefCell<Option<Rc<mpsc::Receiver<Inbox>>>> = const { RefCell::new(None) };
    /// Answers that arrived for an outer waiting level.
    static EARLY: RefCell<HashMap<u64, Result<String, String>>> = RefCell::new(HashMap::new());
    /// Whether the inline attempt on this thread needed the renderer.
    static INLINE_STOPPED: Cell<bool> = const { Cell::new(false) };
    /// Inline attempts that run on this thread (nested in in-place
    /// renders).
    static INLINE_DEPTH: Cell<usize> = const { Cell::new(0) };
}

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(0);

/// Makes a bridge the innermost one of this thread for the life of the guard.
pub(crate) struct BridgeGuard {
    popped: bool,
}

impl BridgeGuard {
    pub(crate) fn push(bridge: Bridge) -> Self {
        BRIDGES.with(|b| b.borrow_mut().push(bridge));
        BridgeGuard { popped: false }
    }

    /// Removes the bridge; returns the metadata of its in-place renders
    /// that the async side has not merged (merge it after the template).
    pub(crate) fn finish(mut self) -> Vec<BubbleableMetadata> {
        self.popped = true;
        BRIDGES
            .with(|b| b.borrow_mut().pop())
            .map(|bridge| bridge.pending)
            .unwrap_or_default()
    }
}

impl Drop for BridgeGuard {
    fn drop(&mut self) {
        // Drops the request sender: the async side sees the end.
        if !self.popped {
            BRIDGES.with(|b| b.borrow_mut().pop());
        }
    }
}

const GONE: &str = "rupal-theme: the renderer is gone";
const INLINE_STOP: &str = "rupal-theme: the template needs the renderer (inline attempt)";

/// The rupal-twig renders (Twig `include`, `block()`, components) that an
/// inline attempt may nest; a deeper template runs on a template thread.
/// Jinja's own `include` and macros stay in one MiniJinja state (its
/// recursion limit), as on a template thread: the worker needs a stack like
/// a template thread's ([`STACK_SIZE`]; `rupal serve` sets it).
const INLINE_NESTING: usize = 8;

/// Whether templates are tried on the calling thread first.
static INLINE: AtomicBool = AtomicBool::new(true);

/// What the bridge learned about the inline attempts of one template.
#[derive(Default)]
struct Learned {
    tries: u32,
    /// Tries that needed no renderer.
    wins: u32,
    /// Renders since the last try.
    skipped: u32,
}

type InlineLearning = Mutex<Option<HashMap<String, Learned>>>;
/// By template name.
static INLINE_LEARNING: InlineLearning = Mutex::new(None);

/// Turns the inline attempts on or off (default: on). Off, every template
/// runs on a template thread (the design.
pub fn set_inline_templates(on: bool) {
    INLINE.store(on, Ordering::SeqCst);
}

/// Whether the template `name` is tried inline: always for its first 8
/// renders, then while at least a quarter of its tries needed no renderer,
/// else once in 64 renders (its variables may change).
pub(crate) fn try_inline(name: &str) -> bool {
    if !INLINE.load(Ordering::Relaxed) {
        return false;
    }
    let mut learning = INLINE_LEARNING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(l) = learning.as_mut().and_then(|m| m.get_mut(name)) else {
        return true;
    };
    if l.tries < 8 || l.wins.saturating_mul(4) >= l.tries || l.skipped >= 64 {
        return true;
    }
    l.skipped += 1;
    false
}

fn learn_inline(name: &str, won: bool) {
    let mut learning = INLINE_LEARNING.lock().unwrap_or_else(|e| e.into_inner());
    let map = learning.get_or_insert_with(HashMap::new);
    if !map.contains_key(name) && map.len() >= 4096 {
        // A bound for the names; the counts are a hint only.
        map.clear();
    }
    let l = map.entry(name.to_owned()).or_default();
    l.tries += 1;
    l.wins += u32::from(won);
    l.skipped = 0;
    if l.tries >= 1024 {
        // Recent renders weigh more.
        l.tries /= 2;
        l.wins /= 2;
    }
}

/// A template rendered on the calling thread with a bridge that stops at the
/// first call that needs the renderer.
pub(crate) struct InlineAttempt {
    stopped_before: bool,
    /// The lowered nesting limit; `None` inside an outer attempt (an
    /// in-place render): the outer limit stays.
    limit: Option<rupal_twig::NestingLimit>,
    bridge: Option<BridgeGuard>,
    counts: Arc<BridgeCounters>,
}

impl InlineAttempt {
    pub(crate) fn start(
        converter: Converter,
        protocols: Arc<AllowedProtocols>,
        renderer: Option<Arc<Renderer>>,
        counts: Arc<BridgeCounters>,
    ) -> Self {
        let stopped_before = INLINE_STOPPED.with(|s| s.replace(false));
        let outer = INLINE_DEPTH.with(|d| d.replace(d.get() + 1));
        InlineAttempt {
            stopped_before,
            limit: (outer == 0).then(|| rupal_twig::NestingLimit::lower(INLINE_NESTING)),
            bridge: Some(BridgeGuard::push(Bridge {
                requests: None,
                converter,
                protocols,
                renderer,
                pending: Vec::new(),
                counts: Arc::clone(&counts),
            })),
            counts,
        }
    }

    /// The result of the attempt and the metadata of its in-place renders
    /// (merge it after the template); `None`: the template needs a template
    /// thread (it printed an array that needs the async renderer or nested
    /// too deep).
    pub(crate) fn finish(
        mut self,
        name: &str,
        result: Result<String, String>,
    ) -> Option<(Result<String, String>, Vec<BubbleableMetadata>)> {
        let hit = match &self.limit {
            Some(limit) => limit.hit(),
            None => rupal_twig::NestingLimit::limit_hit(),
        };
        let pending = self.bridge.take().map(BridgeGuard::finish);
        self.limit = None;
        INLINE_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
        let stopped = INLINE_STOPPED.with(|s| s.replace(self.stopped_before)) || hit;
        learn_inline(name, !stopped);
        bump(if stopped {
            &self.counts.inline_stops
        } else {
            &self.counts.inline_renders
        });
        (!stopped).then(|| (result, pending.unwrap_or_default()))
    }
}

impl Drop for InlineAttempt {
    fn drop(&mut self) {
        if self.bridge.is_some() {
            // Not finished (a panic): restore the flags of this thread.
            INLINE_STOPPED.with(|s| s.set(self.stopped_before));
            INLINE_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
        }
    }
}

/// Counts of the template bridge of one theme manager: how its templates were rendered
/// ([`crate::TwigThemeManager::bridge_counts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TemplateBridgeCounts {
    /// Templates rendered on the calling thread (no thread hop).
    pub inline_renders: u64,
    /// Inline attempts that stopped (the template ran on a template thread).
    pub inline_stops: u64,
    /// Templates sent to a template thread (top-level and nested).
    pub thread_renders: u64,
    /// Arrays that templates printed through the bridge (one round trip each).
    pub requests: u64,
    /// Printed arrays rendered where the template runs (`#markup` or
    /// `#plain_text` only, or empty): no round trip.
    pub local_arrays: u64,
    /// Printed arrays rendered in place with the renderer: no round trip.
    pub in_place_arrays: u64,
    /// In-place attempts that stopped (the array took the round trip, or
    /// stopped an inline attempt).
    pub in_place_stops: u64,
}

/// The live counters behind [`TemplateBridgeCounts`]. They belong to one
/// theme manager (one request, or one test), never to the process: two
/// renders at once must not see each other's counts.
#[derive(Debug, Default)]
pub(crate) struct BridgeCounters {
    pub(crate) inline_renders: AtomicU64,
    pub(crate) inline_stops: AtomicU64,
    pub(crate) thread_renders: AtomicU64,
    requests: AtomicU64,
    local_arrays: AtomicU64,
    in_place_arrays: AtomicU64,
    in_place_stops: AtomicU64,
}

impl BridgeCounters {
    pub(crate) fn snapshot(&self) -> TemplateBridgeCounts {
        let get = |c: &AtomicU64| c.load(Ordering::Relaxed);
        TemplateBridgeCounts {
            inline_renders: get(&self.inline_renders),
            inline_stops: get(&self.inline_stops),
            thread_renders: get(&self.thread_renders),
            requests: get(&self.requests),
            local_arrays: get(&self.local_arrays),
            in_place_arrays: get(&self.in_place_arrays),
            in_place_stops: get(&self.in_place_stops),
        }
    }
}

pub(crate) fn bump(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// Renders an array on the async side and waits for the markup; runs the
/// nested templates that arrive meanwhile. `None`: no bridge on this thread
/// (the template does not run through `TwigThemeManager::render`).
pub(crate) fn render_array(
    build: impl FnOnce(&Converter) -> PhpArray,
) -> Option<Result<String, String>> {
    /// What the innermost bridge does with the array.
    enum Step {
        Done(Result<String, String>),
        InPlace(PhpArray, Arc<Renderer>, Arc<BridgeCounters>),
        Send(PhpArray),
    }
    let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
    let step = BRIDGES.with(|b| {
        let b = b.borrow();
        let bridge = b.last()?;
        let array = build(&bridge.converter);
        if array.is_empty() {
            // Renderer::render([]) is '' and bubbles nothing.
            bump(&bridge.counts.local_arrays);
            return Some(Step::Done(Ok(String::new())));
        }
        if let Some(markup) = rupal_render::render_markup_only(&array, &bridge.protocols) {
            // Bubbles nothing either: no round trip.
            bump(&bridge.counts.local_arrays);
            return Some(Step::Done(Ok(markup)));
        }
        Some(match &bridge.renderer {
            Some(renderer) => {
                Step::InPlace(array, Arc::clone(renderer), Arc::clone(&bridge.counts))
            }
            None => Step::Send(array),
        })
    })?;
    // The in-place render runs outside the borrow: its templates push
    // bridges of their own.
    let array = match step {
        Step::Done(result) => return Some(result),
        Step::Send(array) => array,
        Step::InPlace(array, renderer, counts) => {
            match in_place::try_render_in_place(&renderer, &array) {
                InPlace::Done(markup, bubbled) => {
                    bump(&counts.in_place_arrays);
                    if bubbled != BubbleableMetadata::default() {
                        BRIDGES.with(|b| {
                            if let Some(bridge) = b.borrow_mut().last_mut() {
                                bridge.pending.push(bubbled);
                            }
                        });
                    }
                    return Some(Ok(markup));
                }
                InPlace::Stopped => {
                    bump(&counts.in_place_stops);
                    array
                }
                InPlace::NotTried => array,
            }
        }
    };
    let sent = BRIDGES.with(|b| {
        let mut b = b.borrow_mut();
        let bridge = b.last_mut()?;
        let Some(requests) = &bridge.requests else {
            // An inline attempt: the template runs again on a template
            // thread (nothing was rendered through the async renderer).
            INLINE_STOPPED.with(|s| s.set(true));
            return Some(Err(Err(INLINE_STOP.to_owned())));
        };
        bump(&bridge.counts.requests);
        let bubbled = std::mem::take(&mut bridge.pending);
        Some(
            requests
                .send(Request { id, array, bubbled })
                .map_err(|_| Err(GONE.to_owned())),
        )
    })?;
    // Ok: sent, wait for the answer; Err: the result without a round trip.
    Some(match sent {
        Ok(()) => wait(id),
        Err(done) => done,
    })
}

/// Waits for the answer `id`, running nested templates meanwhile.
fn wait(id: u64) -> Result<String, String> {
    let Some(inbox) = INBOX.with(|i| i.borrow().clone()) else {
        return Err(GONE.to_owned());
    };
    loop {
        if let Some(r) = EARLY.with(|e| e.borrow_mut().remove(&id)) {
            return r;
        }
        match inbox.recv() {
            Ok(Inbox::Job(job)) => job(),
            Ok(Inbox::Answer(a, r)) if a == id => return r,
            Ok(Inbox::Answer(a, r)) => {
                EARLY.with(|e| e.borrow_mut().insert(a, r));
            }
            // Only idle threads get a Start; dropping it frees its permit.
            Ok(Inbox::Start(..)) => {}
            Err(_) => return Err(GONE.to_owned()),
        }
    }
}

/// Idle template threads: (id, inbox sender).
static IDLE: Mutex<Vec<(u64, mpsc::Sender<Inbox>)>> = Mutex::new(Vec::new());
static NEXT_THREAD: AtomicU64 = AtomicU64::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static MAX_LIVE: AtomicUsize = AtomicUsize::new(0);

/// How long an idle template thread waits for work before it ends.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Nested templates run on the stack of one thread.
const STACK_SIZE: usize = 16 * 1024 * 1024;

/// The limit of template threads (`None`: no limit).
static LIMIT: RwLock<Option<Option<Arc<Semaphore>>>> = RwLock::new(None);

/// The default limit: 8 template threads per CPU, at least 16.
fn default_limit() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get() * 8)
        .unwrap_or(16)
        .max(16)
}

/// Sets the most template threads that render at once (`None`: no limit,
/// one per concurrent top-level render). Top-level renders above the limit
/// wait (asynchronously) for a thread. Renders that already wait for a
/// thread keep the old limit. Default: 8 per CPU, at least 16.
pub fn set_template_thread_limit(limit: Option<usize>) {
    let semaphore = limit.map(|n| Arc::new(Semaphore::new(n.max(1))));
    *LIMIT.write().unwrap_or_else(|e| e.into_inner()) = Some(semaphore);
}

fn limit() -> Option<Arc<Semaphore>> {
    if let Some(l) = LIMIT.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return l.clone();
    }
    let mut l = LIMIT.write().unwrap_or_else(|e| e.into_inner());
    l.get_or_insert_with(|| Some(Arc::new(Semaphore::new(default_limit()))))
        .clone()
}

/// Template thread counts of this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateThreadStats {
    /// Template threads that exist now (working or idle).
    pub live: usize,
    /// The highest `live` count since the start or [`reset_template_thread_max`].
    pub max_live: usize,
}

/// The template thread counts.
pub fn template_thread_stats() -> TemplateThreadStats {
    TemplateThreadStats {
        live: LIVE.load(Ordering::SeqCst),
        max_live: MAX_LIVE.load(Ordering::SeqCst),
    }
}

/// Sets the highest count to the current count.
pub fn reset_template_thread_max() {
    MAX_LIVE.store(LIVE.load(Ordering::SeqCst), Ordering::SeqCst);
}

/// Runs a top-level template on a template thread (an idle one, else a new
/// one) once the limit allows; returns the thread for its nested templates.
pub(crate) async fn start(job: Job) -> Result<Arc<TemplateThread>, String> {
    let permit = match limit() {
        Some(semaphore) => Some(
            semaphore
                .acquire_owned()
                .await
                .map_err(|e| format!("rupal-theme: template thread limit: {e}"))?,
        ),
        None => None,
    };
    let mut message = Inbox::Start(job, permit);
    loop {
        let idle = IDLE.lock().unwrap_or_else(|e| e.into_inner()).pop();
        match idle {
            Some((_, tx)) => match tx.send(message) {
                Ok(()) => return Ok(Arc::new(TemplateThread { tx })),
                // The thread ended: try the next one.
                Err(mpsc::SendError(m)) => message = m,
            },
            None => {
                let (tx, rx) = mpsc::channel();
                // The receiver is alive: this cannot fail.
                let _ = tx.send(message);
                start_thread(rx)?;
                return Ok(Arc::new(TemplateThread { tx }));
            }
        }
    }
}

/// Counts a live template thread.
struct Live;

impl Live {
    fn new() -> Self {
        let n = LIVE.fetch_add(1, Ordering::SeqCst) + 1;
        MAX_LIVE.fetch_max(n, Ordering::SeqCst);
        Live
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

fn start_thread(rx: mpsc::Receiver<Inbox>) -> Result<(), String> {
    let id = NEXT_THREAD.fetch_add(1, Ordering::Relaxed);
    std::thread::Builder::new()
        .name("rupal-template".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || thread_main(id, rx))
        .map(|_| ())
        .map_err(|e| format!("rupal-theme: cannot start a template thread: {e}"))
}

fn thread_main(id: u64, rx: mpsc::Receiver<Inbox>) {
    let _live = Live::new();
    let mut rx = Rc::new(rx);
    loop {
        INBOX.with(|i| *i.borrow_mut() = Some(rx.clone()));
        let message = match rx.recv_timeout(IDLE_TIMEOUT) {
            Ok(m) => m,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let mut idle = IDLE.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(pos) = idle.iter().position(|(i, _)| *i == id) {
                    idle.remove(pos);
                    return;
                }
                drop(idle);
                // Someone took this thread from the list: a template is on
                // its way.
                match rx.recv() {
                    Ok(m) => m,
                    Err(_) => return,
                }
            }
        };
        let Inbox::Start(job, permit) = message else {
            // A nested template or an answer without a waiting template
            // (its render was dropped): nothing to do.
            continue;
        };
        job();
        // A fresh inbox for the next top-level render: late messages for
        // this one are dropped with the old inbox.
        let (tx, fresh) = mpsc::channel();
        rx = Rc::new(fresh);
        INBOX.with(|i| *i.borrow_mut() = Some(rx.clone()));
        EARLY.with(|e| e.borrow_mut().clear());
        IDLE.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, tx));
        // After the thread is listed as idle: a render that gets this
        // permit finds an idle thread and starts none (live <= limit).
        drop(permit);
    }
}
