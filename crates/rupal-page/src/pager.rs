//! `pager.manager` (`PagerManager`, `PagerParameters`, `Pager`) and
//! `PagerPreprocess::preprocessPager()` (the `pager` template variables).

use std::sync::Mutex;

use rupal_php_compat::{PhpArray, Value};

/// `Pager`: total pages and the current page (clamped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pager {
    /// `getTotalItems()`.
    pub total_items: u64,
    /// `getLimit()`.
    pub limit: u64,
    /// `getTotalPages()`: `ceil(total / limit)`.
    pub total_pages: u64,
    /// `getCurrentPage()`: `max(0, min(page, total_pages - 1))`.
    pub current_page: u64,
}

impl Pager {
    /// `new Pager($total, $limit, $current_page)`.
    pub fn new(total_items: u64, limit: u64, current_page: i64) -> Self {
        let total_pages = if limit == 0 {
            0
        } else {
            total_items.div_ceil(limit)
        };
        let max = i64::try_from(total_pages).unwrap_or(i64::MAX) - 1;
        let current = current_page.min(max).max(0);
        Self {
            total_items,
            limit,
            total_pages,
            current_page: u64::try_from(current).unwrap_or(0),
        }
    }
}

/// `pager.manager` of one request: the pagers by element ID and the query
/// of the request (`pager.parameters`).
#[derive(Debug, Default)]
pub struct PagerManager {
    query: Vec<(String, String)>,
    pagers: Mutex<Vec<(usize, Pager)>>,
}

impl PagerManager {
    /// The manager for a request query (`$request->query->all()`).
    pub fn new(query: Vec<(String, String)>) -> Self {
        Self {
            query,
            pagers: Mutex::new(Vec::new()),
        }
    }

    /// `PagerParameters::findPage()`: `(int)` of the element's part of
    /// `?page=a,b,...`.
    pub fn find_page(&self, element: usize) -> i64 {
        let page = self
            .query
            .iter()
            .find(|(k, _)| k == "page")
            .map(|(_, v)| v.as_str())
            .unwrap_or_default();
        if page.is_empty() {
            return 0;
        }
        page.split(',').nth(element).map_or(0, php_int)
    }

    /// `createPager($total, $limit, $element)`.
    pub fn create_pager(&self, total: u64, limit: u64, element: usize) -> Pager {
        let pager = Pager::new(total, limit, self.find_page(element));
        let mut p = self.pagers.lock().unwrap_or_else(|e| e.into_inner());
        p.retain(|(e, _)| *e != element);
        p.push((element, pager));
        pager
    }

    /// `getPager($element)`.
    pub fn get_pager(&self, element: usize) -> Option<Pager> {
        self.pagers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(e, _)| *e == element)
            .map(|(_, p)| *p)
    }

    /// `getUpdatedParameters($query, $element, $index)`: the request query
    /// (without `page`) merged with `$query` and `page` for every element.
    pub fn updated_parameters(&self, query: &PhpArray, element: usize, index: u64) -> PhpArray {
        let max = self
            .pagers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(e, _)| *e)
            .max()
            .unwrap_or(0);
        let pages: Vec<String> = (0..=max)
            .map(|i| {
                if i == element {
                    index.to_string()
                } else {
                    self.get_pager(i)
                        .map(|p| p.current_page.to_string())
                        .unwrap_or_default()
                }
            })
            .collect();
        let mut out = PhpArray::new();
        // array_merge($current_query, $query): the request query first.
        for (k, v) in &self.query {
            if k != "page" {
                out.insert(k.as_str(), Value::str(v));
            }
        }
        for (k, v) in query.iter() {
            out.insert(k.clone(), v.clone());
        }
        out.insert("page", Value::str(&pages.join(",")));
        out
    }
}

/// PHP `(int)` of a numeric string prefix.
fn php_int(s: &str) -> i64 {
    let t = s.trim_start();
    let end = t
        .char_indices()
        .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
        .map(|(i, c)| i + c.len_utf8())
        .last()
        .unwrap_or(0);
    t[..end].parse().unwrap_or(0)
}

/// One pager link: the `href` (the URL of `<none>` with the query) and
/// whether it is the current page (`aria-current="page"`).
#[derive(Debug, Clone, PartialEq)]
pub struct PagerLink {
    /// The query of the link.
    pub query: PhpArray,
    /// The current page.
    pub current: bool,
}

/// The `items` and the other variables of `preprocessPager()`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PagerItems {
    /// `first`, `previous` (when not on the first page).
    pub first_previous: Option<(PhpArray, PhpArray)>,
    /// `pages` by page number (1-based).
    pub pages: Vec<(u64, PagerLink)>,
    /// `next`, `last` (when not on the last page).
    pub next_last: Option<(PhpArray, PhpArray)>,
    /// `current`.
    pub current: Option<u64>,
    /// `ellipses.previous`.
    pub ellipsis_previous: bool,
    /// `ellipses.next`.
    pub ellipsis_next: bool,
}

/// `PagerPreprocess::preprocessPager()` without the rendering: `None` when
/// the element has no pager or only one page.
pub fn pager_items(
    manager: &PagerManager,
    element: usize,
    parameters: &PhpArray,
    quantity: u64,
) -> Option<PagerItems> {
    let pager = manager.get_pager(element)?;
    let pager_max = i64::try_from(pager.total_pages).ok()?;
    if pager_max <= 1 {
        return None;
    }
    let quantity = i64::try_from(quantity).ok()?;
    let middle = (quantity + 1) / 2;
    let current_page = i64::try_from(pager.current_page).ok()?;
    let pager_current = current_page + 1;
    let pager_first = pager_current - middle + 1;
    let mut pager_last = pager_current + quantity - middle;
    let mut i = pager_first;
    if pager_last > pager_max {
        i += pager_max - pager_last;
        pager_last = pager_max;
    }
    if i <= 0 {
        pager_last += 1 - i;
        i = 1;
    }
    let q = |index: i64| {
        manager.updated_parameters(parameters, element, u64::try_from(index).unwrap_or(0))
    };
    let mut items = PagerItems::default();
    if current_page > 0 {
        items.first_previous = Some((q(0), q(current_page - 1)));
    }
    items.ellipsis_previous = i > 1;
    while i <= pager_last && i <= pager_max {
        let current = i == pager_current;
        if current {
            items.current = u64::try_from(i).ok();
        }
        items.pages.push((
            u64::try_from(i).unwrap_or(0),
            PagerLink {
                query: q(i - 1),
                current,
            },
        ));
        i += 1;
    }
    items.ellipsis_next = i < pager_max + 1;
    if current_page < pager_max - 1 {
        items.next_last = Some((q(current_page + 1), q(pager_max - 1)));
    }
    Some(items)
}
