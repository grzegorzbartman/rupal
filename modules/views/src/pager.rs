//! Pager plugins: `none`, `some`, `mini`, `full` (`SqlBase`).

use rupal_php_compat::{PhpArray, Value};

use crate::ViewsError;

/// The pager plugin ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagerKind {
    /// `none`: all items (or `offset`/`items_per_page` without a pager).
    None,
    /// `some`: a fixed number of items, no pager.
    Some,
    /// `mini`: previous/next.
    Mini,
    /// `full`: page links.
    Full,
}

/// A pager plugin with its options.
#[derive(Debug, Clone)]
pub struct Pager {
    /// The plugin.
    pub kind: PagerKind,
    /// `items_per_page` (0: all).
    pub items_per_page: u64,
    /// `offset`.
    pub offset: u64,
    /// `id`: the pager element.
    pub element: usize,
    /// `total_pages` (0: no limit).
    pub total_pages: u64,
    /// `current_page`.
    pub current_page: u64,
    /// `total_items` (after the count query).
    pub total_items: u64,
    /// The plugin options (tags, quantity, heading level).
    pub options: PhpArray,
}

fn int(a: &PhpArray, key: &str) -> u64 {
    a.get(key)
        .map(rupal_typed_data::php::to_int)
        .and_then(|n| u64::try_from(n).ok())
        .unwrap_or(0)
}

impl Pager {
    /// The plugin of the `pager` option.
    ///
    /// # Errors
    ///
    /// An unported pager plugin.
    pub fn from_option(pager: &PhpArray) -> Result<Self, ViewsError> {
        let kind = match pager.get("type").and_then(Value::as_str).unwrap_or("none") {
            "none" => PagerKind::None,
            "some" => PagerKind::Some,
            "mini" => PagerKind::Mini,
            "full" => PagerKind::Full,
            other => return Err(ViewsError::NotPorted(format!("pager {other}"))),
        };
        let options = match pager.get("options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        let default_items = match kind {
            PagerKind::None => 0,
            _ => 10,
        };
        Ok(Self {
            kind,
            items_per_page: if options.contains_key("items_per_page") {
                int(&options, "items_per_page")
            } else {
                default_items
            },
            offset: int(&options, "offset"),
            element: usize::try_from(int(&options, "id")).unwrap_or(0),
            total_pages: int(&options, "total_pages"),
            current_page: 0,
            total_items: 0,
            options,
        })
    }

    /// `usePager()`.
    pub fn use_pager(&self) -> bool {
        matches!(self.kind, PagerKind::Mini | PagerKind::Full)
    }

    /// `useCountQuery()`: `full` only (`mini` and `some` do not count).
    pub fn use_count_query(&self) -> bool {
        self.kind == PagerKind::Full
    }

    /// `setCurrentPage()` from `PagerParameters::findPage()`: `(int)` of the
    /// element's part of `?page=a,b`, at least 0. `none`/`some` stay at 0.
    pub fn set_current_page_from_query(&mut self, page: Option<&str>) {
        if !self.use_pager() {
            return;
        }
        let part = page
            .and_then(|p| p.split(',').nth(self.element))
            .unwrap_or("0");
        let n = rupal_typed_data::php::to_int(&Value::str(part));
        self.current_page = u64::try_from(n.max(0)).unwrap_or(0);
    }

    /// `query()`: `(limit, offset)` of the select (`mini` asks for one item
    /// more to know whether there is a next page).
    pub fn limit_offset(&self) -> (u64, u64) {
        let mut limit = self.items_per_page;
        let mut offset = self.current_page * self.items_per_page + self.offset;
        if self.total_pages > 0 && self.current_page >= self.total_pages {
            limit = self.items_per_page;
            offset = self.total_pages * self.items_per_page;
        }
        if self.kind == PagerKind::Mini && limit > 0 {
            limit += 1;
        }
        (limit, offset)
    }

    /// `updatePageInfo()`: clamps the current page to the last page after
    /// the count (the query already ran with the requested page).
    pub fn update_page_info(&mut self) {
        if self.total_pages > 0 && self.total_pages * self.items_per_page < self.total_items {
            self.total_items = self.total_pages * self.items_per_page;
        }
        if self.items_per_page > 0 && self.use_pager() {
            let pages = self.total_items.div_ceil(self.items_per_page);
            if self.current_page >= pages {
                self.current_page = pages.saturating_sub(1);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn full(ipp: i64) -> Pager {
        let mut o = PhpArray::new();
        o.insert("items_per_page", Value::Int(ipp));
        let mut p = PhpArray::new();
        p.insert("type", Value::str("full"));
        p.insert("options", Value::Array(o));
        Pager::from_option(&p).unwrap()
    }

    #[test]
    fn requested_page_sets_the_offset_then_clamps() {
        let mut p = full(2);
        p.set_current_page_from_query(Some("9"));
        assert_eq!(p.limit_offset(), (2, 18));
        p.total_items = 6;
        p.update_page_info();
        assert_eq!(p.current_page, 2);
        let mut p = full(2);
        p.set_current_page_from_query(Some("-1"));
        assert_eq!(p.current_page, 0);
    }
}
