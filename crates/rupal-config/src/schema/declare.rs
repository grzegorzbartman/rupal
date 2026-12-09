//! Config schema as Rust declarations.
//!
//! Each extension declares its config schema types in its crate with
//! [`config_schema!`](crate::config_schema): one invocation for each schema
//! file of the extension (the file name orders the types like PHP's
//! `ExtensionInstallStorage`, which reads the files of a `config/schema`
//! folder in name order). The declarations are `inventory` items, so a binary
//! must link the crate (`rupal_kernel::link_modules!`).
//! Core and the core extensions without a crate of their own declare theirs in
//! `rupal-config` (`schema/declared/`).
//!
//! The values keep PHP's open-ended schema arrays (labels, constraints,
//! `form_element_class`, ...): [`SchemaRegistry`](super::SchemaRegistry)
//! resolves them like `TypedConfigManager`, and the oracle tests compare every
//! resolved definition with PHP's (`tests/schema_parity.rs`).
//!
//! ```ignore
//! rupal_config::config_schema! {
//!     provider: "node",
//!     kind: Module,
//!     file: "node.schema",
//!     types: {
//!         "node.settings": {
//!             type: "config_object",
//!             label: "Node settings",
//!             mapping: {
//!                 use_admin_theme: { type: "boolean", label: "Use administration theme" },
//!             },
//!         },
//!     },
//! }
//! ```
//!
//! Keys are identifiers or literals (string or integer); values are string,
//! integer, float and boolean literals, `null`, `{ key: value, ... }`
//! (a PHP array with keys), `[value, ...]` (a list) and `(expr)` (a negative
//! number).

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// The kind of an extension that declares config schema; with the name it
/// gives the discovery order of all core schema (`core/config/schema`, then
/// `core/modules/*`, `core/profiles/*`, `core/themes/*` by name).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtensionKind {
    /// Drupal core itself (`core/config/schema`).
    Core,
    /// A module.
    Module,
    /// An install profile.
    Profile,
    /// A theme.
    Theme,
}

/// One schema file of an extension, declared in Rust.
#[derive(Debug)]
pub struct SchemaDeclaration {
    /// The extension (`core` for core's own types).
    pub provider: &'static str,
    /// The kind of the extension.
    pub kind: ExtensionKind,
    /// The schema file name without `.yml` (`node.schema`).
    pub file: &'static str,
    /// The types of the file: type name => definition, in file order.
    pub types: fn() -> PhpArray,
}

crate::__private::inventory::collect!(SchemaDeclaration);

/// All schema declarations of the linked crates, in the discovery order of
/// all core schema: core first, then the extensions by kind and name, each
/// extension's files by name.
#[must_use]
pub fn all_declarations() -> Vec<&'static SchemaDeclaration> {
    let mut all: Vec<&'static SchemaDeclaration> =
        crate::__private::inventory::iter::<SchemaDeclaration>
            .into_iter()
            .collect();
    all.sort_by(|a, b| {
        (a.kind, a.provider, file_sort_key(a.file)).cmp(&(
            b.kind,
            b.provider,
            file_sort_key(b.file),
        ))
    });
    all
}

/// The declarations of one extension, in file name order.
#[must_use]
pub fn declarations_of(provider: &str) -> Vec<&'static SchemaDeclaration> {
    let mut list: Vec<&'static SchemaDeclaration> =
        crate::__private::inventory::iter::<SchemaDeclaration>
            .into_iter()
            .filter(|d| d.provider == provider)
            .collect();
    list.sort_by_key(|d| file_sort_key(d.file));
    list
}

/// PHP sorts the file names with `.yml`; `a.yml` sorts after `a.b.yml`.
fn file_sort_key(file: &str) -> String {
    format!("{file}.yml")
}

/// The helpers of the declaration macros. Not a stable API.
#[doc(hidden)]
pub mod dsl {
    use super::{ArrayKey, PhpArray, Value};

    /// A literal key.
    pub trait KeyLit {
        /// The PHP array key (`"8"` is `8`).
        fn key(self) -> ArrayKey;
    }

    impl KeyLit for &str {
        fn key(self) -> ArrayKey {
            ArrayKey::php(self.as_bytes())
        }
    }

    impl KeyLit for i64 {
        fn key(self) -> ArrayKey {
            ArrayKey::Int(self)
        }
    }

    /// A literal key.
    pub fn key(k: impl KeyLit) -> ArrayKey {
        k.key()
    }

    /// An identifier key.
    #[must_use]
    pub fn ident(k: &str) -> ArrayKey {
        ArrayKey::php(k.as_bytes())
    }

    /// A literal value.
    pub trait Lit {
        /// The PHP value.
        fn value(self) -> Value;
    }

    impl Lit for &str {
        fn value(self) -> Value {
            Value::str(self)
        }
    }

    impl Lit for i64 {
        fn value(self) -> Value {
            Value::Int(self)
        }
    }

    impl Lit for f64 {
        fn value(self) -> Value {
            Value::Float(self)
        }
    }

    impl Lit for bool {
        fn value(self) -> Value {
            Value::Bool(self)
        }
    }

    /// A literal value.
    pub fn lit(v: impl Lit) -> Value {
        v.value()
    }

    /// An empty array to fill.
    #[must_use]
    pub fn array() -> PhpArray {
        PhpArray::new()
    }

    /// `$a[] = $v`.
    pub fn push(a: &mut PhpArray, v: Value) {
        a.push(v);
    }
}

/// A PHP value in the declaration syntax of [`config_schema!`](crate::config_schema).
#[doc(hidden)]
#[macro_export]
macro_rules! schema_value {
    ({ $($k:tt : $v:tt),* $(,)? }) => {{
        #[allow(unused_mut)]
        let mut a = $crate::schema::declare::dsl::array();
        $( a.insert($crate::schema_key!($k), $crate::schema_value!($v)); )*
        $crate::__private::Value::Array(a)
    }};
    ([ $($v:tt),* $(,)? ]) => {{
        #[allow(unused_mut)]
        let mut a = $crate::schema::declare::dsl::array();
        $( $crate::schema::declare::dsl::push(&mut a, $crate::schema_value!($v)); )*
        $crate::__private::Value::Array(a)
    }};
    (null) => {
        $crate::__private::Value::Null
    };
    ($l:literal) => {
        $crate::schema::declare::dsl::lit($l)
    };
    (($e:expr)) => {
        $crate::schema::declare::dsl::lit($e)
    };
}

/// A PHP array key in the declaration syntax.
#[doc(hidden)]
#[macro_export]
macro_rules! schema_key {
    ($k:literal) => {
        $crate::schema::declare::dsl::key($k)
    };
    ($k:ident) => {
        $crate::schema::declare::dsl::ident(stringify!($k))
    };
}

/// Declares the config schema types of one schema file of an extension
/// (see [`schema::declare`](crate::schema::declare)).
#[macro_export]
macro_rules! config_schema {
    (
        provider: $provider:literal,
        kind: $kind:ident,
        file: $file:literal,
        types: { $($t:tt : $v:tt),* $(,)? } $(,)?
    ) => {
        const _: () = {
            fn types() -> $crate::__private::PhpArray {
                #[allow(unused_mut)]
                let mut a = $crate::schema::declare::dsl::array();
                $( a.insert($crate::schema_key!($t), $crate::schema_value!($v)); )*
                a
            }
            $crate::__private::inventory::submit! {
                $crate::schema::declare::SchemaDeclaration {
                    provider: $provider,
                    kind: $crate::schema::declare::ExtensionKind::$kind,
                    file: $file,
                    types,
                }
            }
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_keys_are_php_arrays() {
        let v = crate::schema_value!({
            type: "mapping",
            "a.b": [1, (-2), 0.5, true, null, "x"],
            8: { "8": "eight", _core: {} },
        });
        let Value::Array(a) = v else {
            panic!("array");
        };
        assert_eq!(a.get("type"), Some(&Value::str("mapping")));
        let list = a
            .get("a.b")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let items: Vec<&Value> = list.iter().map(|(_, v)| v).collect();
        assert_eq!(
            items,
            vec![
                &Value::Int(1),
                &Value::Int(-2),
                &Value::Float(0.5),
                &Value::Bool(true),
                &Value::Null,
                &Value::str("x"),
            ]
        );
        let inner = a
            .get(8)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert_eq!(inner.get(8), Some(&Value::str("eight")));
        assert_eq!(inner.get("_core"), Some(&Value::Array(PhpArray::new())));
    }
}
