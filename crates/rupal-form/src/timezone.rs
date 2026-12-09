//! `Drupal\Core\Datetime\TimeZoneFormHelper`: the time zone options of
//! the user account form and the regional settings form.

use rupal_php_compat::{PhpArray, Value};

use crate::php::t;

/// `DateTimeZone::listIdentifiers()` of the reference PHP 8.5 (system
/// tzdata): the time zone select must list PHP's zones, not jiff's.
const PHP_TIMEZONES: &str = include_str!("../data/timezones.txt");

/// `TimeZoneFormHelper::getOptionsListByRegion()`: zones grouped by region
/// (`America/Argentina/Buenos_Aires` => `America` => `Buenos Aires
/// (Argentina)`), zones without a region (`UTC`) at the top level; both
/// sorted by label (`asort()`).
pub fn options_list_by_region(blank: bool) -> PhpArray {
    let mut zones: Vec<(&str, String)> = PHP_TIMEZONES
        .lines()
        .filter(|l| !l.is_empty())
        .map(|z| (z, z.replace('_', " ")))
        .collect();
    zones.sort_by(|a, b| a.1.as_bytes().cmp(b.1.as_bytes()));
    // A region (its zones) or a zone without a region (its label).
    enum Entry {
        Region(Vec<(String, String)>),
        Zone(String),
    }
    let mut grouped: Vec<(String, Entry)> = Vec::new();
    for (key, label) in zones {
        let mut split: Vec<&str> = label.split('/').collect();
        let city = split.pop().unwrap_or_default().to_owned();
        if split.is_empty() {
            grouped.push((key.to_owned(), Entry::Zone(label.clone())));
            continue;
        }
        let region = split.remove(0).to_owned();
        let text = if split.is_empty() {
            city
        } else {
            format!("{city} ({})", split.join("/"))
        };
        match grouped
            .iter_mut()
            .find(|(k, v)| *k == region && matches!(v, Entry::Region(_)))
        {
            Some((_, Entry::Region(list))) => list.push((key.to_owned(), text)),
            _ => grouped.push((region, Entry::Region(vec![(key.to_owned(), text)]))),
        }
    }
    let mut out = PhpArray::new();
    if blank {
        out.insert("", t("- None selected -", &[]));
    }
    for (key, value) in grouped {
        match value {
            Entry::Region(mut list) => {
                list.sort_by(|a, b| a.1.as_bytes().cmp(b.1.as_bytes()));
                let mut group = PhpArray::new();
                for (k, v) in list {
                    group.insert(k.as_str(), Value::str(&v));
                }
                out.insert(key.as_str(), Value::Array(group));
            }
            Entry::Zone(label) => {
                // getOptionsList(): `t()` of the label (markup), kept
                // as it is for a zone without a region.
                out.insert(key.as_str(), t(&label, &[]));
            }
        }
    }
    out
}
