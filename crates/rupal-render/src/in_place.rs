//! A printed render array rendered in place: where the template that prints it runs, without a hop to the async
//! renderer.
//!
//! [`Renderer::render`] is async for the render cache, lazy builders and
//! templates that need a template thread. An array without lazy builders,
//! placeholders and render cache keys needs none of them: its render future
//! finishes on its first poll. [`render_in_place`] polls it once with a
//! no-op waker, in a render context of its own, and returns the markup and
//! the metadata that the element bubbled; the caller merges that metadata
//! into the real render context at the place of the print
//! ([`apply_bubbled`]). While it runs, [`active`] is true: the renderer
//! refuses lazy builders and cached elements and the theme layer refuses
//! templates that need a thread ([`RenderError::NotInPlace`]), so a render
//! that is not done after one poll never started async work. Such an
//! attempt is undone (its context is dropped, the theme layer forgets the
//! HTML IDs it used, [`crate::ThemeManager::end_attempt`]) and the caller
//! renders the array the normal way. Per `#type`/`#theme`, the attempts that
//! fail are learned and stop being tried.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::metadata::{BubbleableMetadata, RenderContext};
use crate::{Element, Renderer};

thread_local! {
    /// In-place renders that run on this thread (nested).
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// Whether an in-place render runs on this thread: async work (lazy
/// builders, the render cache, template threads) must stop it.
pub fn active() -> bool {
    DEPTH.with(Cell::get) > 0
}

struct Depth;

impl Depth {
    fn enter() -> Self {
        DEPTH.with(|d| d.set(d.get() + 1));
        Depth
    }
}

impl Drop for Depth {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// Whether `key` is the string key `name`.
fn is_prop(key: &ArrayKey, name: &[u8]) -> bool {
    matches!(key, ArrayKey::Str(k) if k.as_slice() == name)
}

fn truthy(v: &Value) -> bool {
    !crate::markup::php_empty(v)
}

/// Whether nothing in `array` (at any depth) asks for async work or has a
/// side effect that an undone attempt would repeat: `#lazy_builder`,
/// `#create_placeholder`, `#cache` keys, `#tabledrag` (a counter per
/// request).
pub fn is_candidate(array: &PhpArray) -> bool {
    candidate_at(array, 0)
}

fn candidate_at(array: &PhpArray, depth: usize) -> bool {
    if depth > 48 {
        return false;
    }
    for (key, value) in array.iter() {
        if let ArrayKey::Str(k) = key
            && k.first() == Some(&b'#')
        {
            match k.as_slice() {
                b"#lazy_builder" | b"#create_placeholder" | b"#tabledrag" if truthy(value) => {
                    return false;
                }
                b"#cache" => {
                    if let Value::Array(c) = value
                        && c.iter().any(|(k, v)| is_prop(k, b"keys") && truthy(v))
                    {
                        return false;
                    }
                    continue;
                }
                _ => {}
            }
        }
        if let Value::Array(child) = value
            && !candidate_at(child, depth + 1)
        {
            return false;
        }
    }
    true
}

/// What the bridge learned about the attempts of one `#type`/`#theme`.
#[derive(Default)]
struct Learned {
    tries: u32,
    wins: u32,
    skipped: u32,
}

type Learning = Mutex<Option<HashMap<Vec<u8>, Learned>>>;
static LEARNING: Learning = Mutex::new(None);

/// The learning key of an array: its `#type`, else its (first) `#theme`.
fn kind(array: &PhpArray) -> &[u8] {
    let mut theme: &[u8] = b"";
    for (key, value) in array.iter() {
        if is_prop(key, b"#type")
            && let Value::String(s) = value
        {
            return s.as_slice();
        }
        if is_prop(key, b"#theme") {
            match value {
                Value::String(s) => theme = s.as_slice(),
                Value::Array(list) => {
                    if let Some((_, Value::String(s))) = list.iter().next() {
                        theme = s.as_slice();
                    }
                }
                _ => {}
            }
        }
    }
    theme
}

/// Whether arrays of this kind are tried: always for the first 8, then
/// while at least half of the tries finished, else once in 64.
fn should_try(kind: &[u8]) -> bool {
    let mut learning = LEARNING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(l) = learning.as_mut().and_then(|m| m.get_mut(kind)) else {
        return true;
    };
    if l.tries < 8 || l.wins.saturating_mul(2) >= l.tries || l.skipped >= 64 {
        return true;
    }
    l.skipped += 1;
    false
}

fn learn(kind: &[u8], won: bool) {
    let mut learning = LEARNING.lock().unwrap_or_else(|e| e.into_inner());
    let map = learning.get_or_insert_with(HashMap::new);
    if !map.contains_key(kind) && map.len() >= 4096 {
        map.clear();
    }
    let l = match map.get_mut(kind) {
        Some(l) => l,
        None => map.entry(kind.to_vec()).or_default(),
    };
    l.tries += 1;
    l.wins += u32::from(won);
    l.skipped = 0;
    if l.tries >= 1024 {
        l.tries /= 2;
        l.wins /= 2;
    }
}

/// The outcome of [`try_render_in_place`].
#[derive(Debug, Clone, PartialEq)]
pub enum InPlace {
    /// Rendered: the markup and the metadata that the element bubbled.
    Done(String, BubbleableMetadata),
    /// Not tried: in-place renders are off for the renderer
    /// ([`crate::RendererBuilder::in_place`]), the array is not a
    /// [candidate](is_candidate), or attempts of its kind mostly stopped.
    NotTried,
    /// Tried and undone: the array needs the async renderer.
    Stopped,
}

/// `Renderer::render()` of `array` in a render context of its own, done in
/// one poll on this thread. Returns the markup and the metadata that the
/// element bubbled (merge it with [`apply_bubbled`] where the array is
/// printed); `None`: the array needs the async renderer (nothing it did is
/// kept, except the theme layer's caches), or in-place renders are off.
pub fn render_in_place(
    renderer: &Renderer,
    array: &PhpArray,
) -> Option<(String, BubbleableMetadata)> {
    match try_render_in_place(renderer, array) {
        InPlace::Done(markup, bubbled) => Some((markup, bubbled)),
        InPlace::NotTried | InPlace::Stopped => None,
    }
}

/// [`render_in_place`] that tells a stopped attempt from one not tried (the
/// caller counts them).
pub fn try_render_in_place(renderer: &Renderer, array: &PhpArray) -> InPlace {
    if !renderer.in_place() || !is_candidate(array) {
        return InPlace::NotTried;
    }
    let kind = kind(array);
    if !should_try(kind) {
        return InPlace::NotTried;
    }
    let result = attempt(renderer, array);
    learn(kind, result.is_some());
    match result {
        Some((markup, bubbled)) => InPlace::Done(markup, bubbled),
        None => InPlace::Stopped,
    }
}

fn attempt(renderer: &Renderer, array: &PhpArray) -> Option<(String, BubbleableMetadata)> {
    let mut el = Element::from_php(array).ok()?;
    let mut context = RenderContext::new();
    context.push(BubbleableMetadata::default());
    let theme = renderer.theme();
    let mark = theme.begin_attempt();
    let polled = {
        let _depth = Depth::enter();
        let mut future = renderer.render(&mut el, &mut context);
        let mut cx = Context::from_waker(Waker::noop());
        future.as_mut().poll(&mut cx)
    };
    let done = match polled {
        Poll::Ready(Ok(markup)) => Some(markup),
        // An error or a pending future: the normal render gives the real
        // result (an error there is the error of the page).
        Poll::Ready(Err(_)) | Poll::Pending => None,
    };
    theme.end_attempt(mark, done.is_none());
    let markup = done?;
    let bubbled = context.pop().unwrap_or_default();
    Some((markup, bubbled))
}

/// Merges metadata that [`render_in_place`] returned into `context` as the
/// render of the array there would have (`RenderContext::bubble()` of its
/// frame).
pub fn apply_bubbled(context: &mut RenderContext, bubbled: BubbleableMetadata) {
    // Without a parent frame the renderer's frame stays on the stack, as
    // `bubble()` leaves it.
    context.push(bubbled);
    context.bubble();
}
