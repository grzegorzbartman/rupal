//! Max-age: seconds that a cached item stays valid, or permanent.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Cache max-age. PHP uses `int` with `Cache::PERMANENT = -1`.
///
/// `Seconds(0)` means "do not cache".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MaxAge {
    /// `Cache::PERMANENT` (-1 in PHP).
    #[default]
    Permanent,
    /// A number of seconds. 0 means uncacheable.
    Seconds(u32),
}

impl MaxAge {
    /// Max-age 0: the item must not be cached.
    pub const UNCACHEABLE: Self = Self::Seconds(0);

    /// The PHP integer value (`-1` for permanent).
    pub fn to_php(self) -> i64 {
        match self {
            Self::Permanent => -1,
            Self::Seconds(s) => i64::from(s),
        }
    }

    /// Reads a PHP integer value. Returns `None` for negative values other than -1.
    pub fn from_php(value: i64) -> Option<Self> {
        match value {
            -1 => Some(Self::Permanent),
            v if v >= 0 => Some(Self::Seconds(u32::try_from(v).unwrap_or(u32::MAX))),
            _ => None,
        }
    }

    /// `Cache::mergeMaxAges()`: the lowest value. Permanent counts only if all are permanent.
    pub fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Permanent, x) | (x, Self::Permanent) => x,
            (Self::Seconds(a), Self::Seconds(b)) => Self::Seconds(a.min(b)),
        }
    }

    /// `Cache::mergeMaxAges(...$max_ages)`. Returns permanent for an empty list.
    pub fn merge_all(ages: impl IntoIterator<Item = Self>) -> Self {
        ages.into_iter().fold(Self::Permanent, Self::merge)
    }
}

impl fmt::Display for MaxAge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_php())
    }
}

impl Serialize for MaxAge {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(self.to_php())
    }
}

impl<'de> Deserialize<'de> for MaxAge {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = i64::deserialize(d)?;
        Self::from_php(v).ok_or_else(|| serde::de::Error::custom(format!("invalid max-age {v}")))
    }
}
