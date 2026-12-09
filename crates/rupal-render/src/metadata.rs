//! `BubbleableMetadata` (cacheability + attachments) and `RenderContext`.

use crate::Element;
use crate::markup::php_empty;
use rupal_cache::CacheableMetadata;
use rupal_component::nested_array::merge_deep_array;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// `BubbleableMetadata`: cacheability plus `#attached` (PHP array shape).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BubbleableMetadata {
    /// Cache contexts, tags and max-age.
    pub cacheability: CacheableMetadata,
    /// The attachments (`library`, `drupalSettings`, `placeholders`, ...).
    pub attachments: PhpArray,
}

/// `CacheableMetadata::createFromRenderArray()`.
pub fn cacheability_of(el: &Element) -> CacheableMetadata {
    let c = el.cache.as_ref();
    CacheableMetadata {
        contexts: c.and_then(|c| c.contexts.clone()).unwrap_or_default(),
        tags: c.and_then(|c| c.tags.clone()).unwrap_or_default(),
        max_age: c.and_then(|c| c.max_age).unwrap_or_default(),
    }
}

/// `CacheableMetadata::applyTo()`.
pub fn apply_cacheability(meta: &CacheableMetadata, el: &mut Element) {
    let c = el.cache_mut();
    c.contexts = Some(meta.contexts.clone());
    c.tags = Some(meta.tags.clone());
    c.max_age = Some(meta.max_age);
}

impl BubbleableMetadata {
    /// `BubbleableMetadata::createFromRenderArray()`.
    pub fn from_element(el: &Element) -> Self {
        Self {
            cacheability: cacheability_of(el),
            attachments: el.attached.clone().unwrap_or_default(),
        }
    }

    /// `merge()`.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let attachments = if self.attachments.is_empty() {
            other.attachments.clone()
        } else if other.attachments.is_empty() {
            self.attachments.clone()
        } else {
            merge_attachments(&self.attachments, &other.attachments)
        };
        Self {
            cacheability: self.cacheability.merge(&other.cacheability),
            attachments,
        }
    }

    /// `applyTo()`.
    pub fn apply_to(&self, el: &mut Element) {
        apply_cacheability(&self.cacheability, el);
        el.attached = Some(self.attachments.clone());
    }
}

/// `Renderer::mergeBubbleableMetadata($a, $b)`.
pub fn merge_bubbleable(a: &mut Element, b: &Element) {
    let merged = BubbleableMetadata::from_element(a).merge(&BubbleableMetadata::from_element(b));
    merged.apply_to(a);
}

fn non_empty<'a>(a: &'a PhpArray, key: &str) -> Option<&'a Value> {
    a.get(key).filter(|v| !php_empty(v))
}

/// PHP `isset($a[$key])`.
fn isset(a: &PhpArray, key: &str) -> bool {
    a.get(key).is_some_and(|v| !matches!(v, Value::Null))
}

fn as_array(v: Option<Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a,
        _ => PhpArray::new(),
    }
}

/// `BubbleableMetadata::mergeAttachments($a, $b)`.
pub fn merge_attachments(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut a = a.clone();
    let mut b = b.clone();
    let mut settings = None;
    if let (Some(Value::Array(sa)), Some(Value::Array(sb))) = (
        non_empty(&a, "drupalSettings"),
        non_empty(&b, "drupalSettings"),
    ) {
        settings = Some(merge_deep_array(&[sa.clone(), sb.clone()], true));
        a.remove("drupalSettings");
        b.remove("drupalSettings");
    }
    let mut placeholders = None;
    if let (Some(Value::Array(pa)), Some(Value::Array(pb))) =
        (non_empty(&a, "placeholders"), non_empty(&b, "placeholders"))
    {
        placeholders = Some(array_union(pa, pb));
        a.remove("placeholders");
        b.remove("placeholders");
    }
    let mut regions = PhpArray::new();
    for region in ["page_top", "page_bottom"] {
        if isset(&a, region) || isset(&b, region) {
            let ra = as_array(a.remove(region));
            let rb = as_array(b.remove(region));
            regions.insert(region, Value::Array(array_merge(&[&ra, &rb])));
        }
    }
    let mut out = array_merge_recursive(&a, &b);
    if let Some(s) = settings {
        out.insert("drupalSettings", Value::Array(s));
    }
    if let Some(p) = placeholders {
        out.insert("placeholders", Value::Array(p));
    }
    array_union(&out, &regions)
}

/// PHP `$a + $b`.
pub fn array_union(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = a.clone();
    for (k, v) in b.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// PHP `array_merge(...$arrays)`: integer keys are renumbered, string keys
/// overwrite.
pub fn array_merge(arrays: &[&PhpArray]) -> PhpArray {
    let mut out = PhpArray::new();
    for a in arrays {
        for (k, v) in a.iter() {
            match k {
                ArrayKey::Int(_) => {
                    out.push(v.clone());
                }
                ArrayKey::Str(_) => out.insert(k.clone(), v.clone()),
            }
        }
    }
    out
}

/// PHP `array_merge_recursive($a, $b)`.
pub fn array_merge_recursive(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = array_merge(&[a]);
    merge_recursive_into(&mut out, b);
    out
}

/// `php_array_merge_recursive()`: merges `src` into `dest`.
fn merge_recursive_into(dest: &mut PhpArray, src: &PhpArray) {
    for (k, v) in src.iter() {
        match k {
            ArrayKey::Int(_) => {
                dest.push(v.clone());
            }
            ArrayKey::Str(_) => {
                if let Some(existing) = dest.get_mut(k.clone()) {
                    let mut target = match std::mem::replace(existing, Value::Null) {
                        Value::Array(x) => x,
                        Value::Null => PhpArray::new(),
                        other => {
                            let mut x = PhpArray::new();
                            x.push(other);
                            x
                        }
                    };
                    match v {
                        Value::Array(src_arr) => merge_recursive_into(&mut target, src_arr),
                        other => {
                            target.push(other.clone());
                        }
                    }
                    *existing = Value::Array(target);
                } else {
                    dest.insert(k.clone(), v.clone());
                }
            }
        }
    }
}

/// `RenderContext`: a stack of [`BubbleableMetadata`] frames.
#[derive(Debug, Clone, Default)]
pub struct RenderContext {
    stack: Vec<BubbleableMetadata>,
}

impl RenderContext {
    /// An empty context.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of frames.
    pub fn len(&self) -> usize {
        self.stack.len()
    }

    /// `true` when there are no frames.
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    /// Pushes a frame.
    pub fn push(&mut self, frame: BubbleableMetadata) {
        self.stack.push(frame);
    }

    /// Pops a frame.
    pub fn pop(&mut self) -> Option<BubbleableMetadata> {
        self.stack.pop()
    }

    /// The top frame.
    pub fn top(&self) -> Option<&BubbleableMetadata> {
        self.stack.last()
    }

    /// `update(&$element)`: merges the element's metadata into the top
    /// frame and applies the result to the element.
    pub fn update(&mut self, el: &mut Element) {
        let frame = self.stack.pop().unwrap_or_default();
        let updated = BubbleableMetadata::from_element(el).merge(&frame);
        updated.apply_to(el);
        self.stack.push(updated);
    }

    /// `bubble()`: merges the top frame into its parent.
    pub fn bubble(&mut self) {
        if self.stack.len() <= 1 {
            return;
        }
        let current = self.stack.pop().unwrap_or_default();
        let parent = self.stack.pop().unwrap_or_default();
        self.stack.push(current.merge(&parent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::php_json::{array_from_json, array_to_json};
    use serde_json::json;

    #[test]
    fn merge_recursive_like_php() {
        // php > echo json_encode(array_merge_recursive(['k' => 'v1', 'l' => ['a']], ['k' => 'v2', 'l' => ['b'], 3 => 'x']));
        // {"k":["v1","v2"],"l":["a","b"],"0":"x"}
        let a = array_from_json(&json!({"k": "v1", "l": ["a"]})).unwrap();
        let b = array_from_json(&json!({"k": "v2", "l": ["b"], "3": "x"})).unwrap();
        assert_eq!(
            array_to_json(&array_merge_recursive(&a, &b)),
            json!({"k": ["v1", "v2"], "l": ["a", "b"], "0": "x"})
        );
    }
}
