//! Conditions (Drupal: `Query\Condition`, `QueryConditionTrait`).

use crate::driver::{Driver, escape_field};
use crate::query::Select;
use crate::value::{Args, Value};
use crate::{Error, Result};

/// The compile context: driver rules and the placeholder counter of the
/// outermost query (Drupal: `PlaceholderInterface::nextPlaceholder()`).
#[derive(Debug)]
pub struct Ctx {
    /// The driver.
    pub driver: Driver,
    next: u32,
}

impl Ctx {
    /// A context with the counter at 0.
    pub fn new(driver: Driver) -> Self {
        Self { driver, next: 0 }
    }

    /// A context whose counter starts at `next` (placeholders the query
    /// handed out before it was compiled, `Select::next_placeholder()`).
    pub fn starting_at(driver: Driver, next: u32) -> Self {
        Self { driver, next }
    }

    /// The next placeholder number.
    pub fn next_placeholder(&mut self) -> u32 {
        let n = self.next;
        self.next += 1;
        n
    }
}

/// The left side of a condition.
#[derive(Debug, Clone, PartialEq)]
pub enum CondField {
    /// A field name, escaped with `escapeField()` (`n.nid`).
    Name(String),
    /// A nested condition group.
    Group(Condition),
    /// A subquery as the left side.
    Subquery(Box<Select>),
}

/// The right side of a condition.
#[derive(Debug, Clone, PartialEq)]
pub enum CondValue {
    /// No value (`IS NULL`, groups) or SQL `NULL` for `=`.
    None,
    /// One value.
    One(Value),
    /// A list of values (`IN`, `BETWEEN`).
    List(Vec<Value>),
    /// A subquery (`IN (SELECT ...)`, `EXISTS`).
    Subquery(Box<Select>),
}

impl<T: Into<Value>> From<T> for CondValue {
    fn from(v: T) -> Self {
        CondValue::One(v.into())
    }
}

impl CondValue {
    /// A list of values (`IN`, `NOT IN`, `BETWEEN`).
    pub fn list<T: Into<Value>>(values: impl IntoIterator<Item = T>) -> Self {
        CondValue::List(values.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value> + Clone, const N: usize> From<[T; N]> for CondValue {
    fn from(v: [T; N]) -> Self {
        CondValue::List(v.into_iter().map(Into::into).collect())
    }
}

impl From<Select> for CondValue {
    fn from(s: Select) -> Self {
        CondValue::Subquery(Box::new(s))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Cond {
        field: CondField,
        value: CondValue,
        operator: String,
    },
    Where {
        snippet: String,
        args: Args,
    },
}

/// A group of conditions joined with `AND`, `OR` or `XOR`.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    conjunction: String,
    items: Vec<Item>,
}

impl Default for Condition {
    fn default() -> Self {
        Self::and()
    }
}

/// Operator rules (Drupal: `$conditionOperatorMap` and driver maps).
#[derive(Debug, Default)]
struct OpInfo {
    operator: String,
    field_suffix: &'static str,
    prefix: &'static str,
    postfix: &'static str,
    delimiter: &'static str,
    use_value: bool,
}

fn base_map(op: &str) -> Option<OpInfo> {
    let mut i = OpInfo {
        use_value: true,
        ..OpInfo::default()
    };
    match op {
        "BETWEEN" | "NOT BETWEEN" => i.delimiter = " AND ",
        "IN" | "NOT IN" => {
            i.delimiter = ", ";
            i.prefix = "(";
            i.postfix = ")";
        }
        "IS NULL" | "IS NOT NULL" => i.use_value = false,
        "LIKE" | "NOT LIKE" => i.postfix = " ESCAPE '\\\\'",
        "EXISTS" | "NOT EXISTS" | "=" | "<" | ">" | ">=" | "<=" => {}
        _ => return None,
    }
    Some(i)
}

fn driver_map(driver: Driver, op: &str) -> Option<OpInfo> {
    let mut i = OpInfo {
        use_value: true,
        ..OpInfo::default()
    };
    match driver {
        Driver::MySql => return None,
        Driver::PgSql => {
            let o = match op {
                "LIKE" => "ILIKE",
                "LIKE BINARY" => "LIKE",
                "NOT LIKE" => "NOT ILIKE",
                "REGEXP" => "~*",
                "NOT REGEXP" => "!~*",
                "ILIKE" => "ILIKE",
                "NOT ILIKE" => "NOT ILIKE",
                "~*" => "~*",
                "!~*" => "!~*",
                _ => return None,
            };
            i.operator = o.to_owned();
            i.field_suffix = "::text";
        }
        Driver::Sqlite => {
            i.postfix = " ESCAPE '\\'";
            match op {
                "LIKE" | "NOT LIKE" => i.operator = op.to_owned(),
                "LIKE BINARY" => i.operator = "GLOB".into(),
                "NOT LIKE BINARY" => i.operator = "NOT GLOB".into(),
                _ => return None,
            }
        }
    }
    Some(i)
}

/// The operators a condition may hold (any letter case): the ones of
/// `Condition::mapConditionOperator()` and the drivers' maps, plus the
/// comparison operators of MySQL, PostgreSQL and SQLite that Drupal code
/// and views handlers use. An operator is SQL text (not a placeholder), so
/// anything else is refused, whatever its characters.
pub const COMPARISON_OPERATORS: &[&str] = &[
    "=",
    "<>",
    "!=",
    "<",
    ">",
    "<=",
    ">=",
    "<=>",
    "LIKE",
    "NOT LIKE",
    "LIKE BINARY",
    "NOT LIKE BINARY",
    "ILIKE",
    "NOT ILIKE",
    "IN",
    "NOT IN",
    "BETWEEN",
    "NOT BETWEEN",
    "IS NULL",
    "IS NOT NULL",
    "EXISTS",
    "NOT EXISTS",
    "REGEXP",
    "NOT REGEXP",
    "RLIKE",
    "NOT RLIKE",
    "GLOB",
    "NOT GLOB",
    "~",
    "~*",
    "!~",
    "!~*",
];

/// Whether `operator` is one of [`COMPARISON_OPERATORS`] (case-insensitive).
#[must_use]
pub fn is_comparison_operator(operator: &str) -> bool {
    COMPARISON_OPERATORS
        .iter()
        .any(|o| o.eq_ignore_ascii_case(operator))
}

/// `Connection::mapConditionOperator()` then `Condition::mapConditionOperator()`.
fn map_operator(driver: Driver, op: &str) -> OpInfo {
    if let Some(i) = driver_map(driver, op) {
        return i;
    }
    if let Some(mut i) = base_map(op) {
        i.operator = op.to_owned();
        return i;
    }
    let upper = op.to_uppercase();
    let mut i = base_map(&upper).unwrap_or(OpInfo {
        use_value: true,
        ..OpInfo::default()
    });
    i.operator = upper;
    i
}

impl Condition {
    /// An `AND` group.
    pub fn and() -> Self {
        Self::new("AND")
    }

    /// An `OR` group.
    pub fn or() -> Self {
        Self::new("OR")
    }

    /// A group with any conjunction.
    pub fn new(conjunction: &str) -> Self {
        Self {
            conjunction: conjunction.to_owned(),
            items: Vec::new(),
        }
    }

    /// Number of conditions (Drupal: `count()`).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `true` if the group has no condition.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The conjunction.
    pub fn conjunction(&self) -> &str {
        &self.conjunction
    }

    /// `condition($field, $value, $operator)`.
    ///
    /// An empty list or a list with a scalar operator is an error (Drupal
    /// throws `InvalidQueryException`); the error is reported when the query
    /// is compiled.
    pub fn condition(
        &mut self,
        field: impl Into<String>,
        value: impl Into<CondValue>,
        operator: &str,
    ) -> &mut Self {
        let operator = if operator.is_empty() { "=" } else { operator };
        self.items.push(Item::Cond {
            field: CondField::Name(field.into()),
            value: value.into(),
            operator: operator.to_owned(),
        });
        self
    }

    /// `condition($field, $value)` with `=`.
    pub fn eq(&mut self, field: impl Into<String>, value: impl Into<CondValue>) -> &mut Self {
        self.condition(field, value, "=")
    }

    /// Adds a nested group (Drupal: `condition($group)`).
    pub fn group(&mut self, group: Condition) -> &mut Self {
        self.items.push(Item::Cond {
            field: CondField::Group(group),
            value: CondValue::None,
            operator: "=".into(),
        });
        self
    }

    /// A condition with a subquery on the left side.
    pub fn subquery_condition(
        &mut self,
        query: Select,
        value: impl Into<CondValue>,
        operator: &str,
    ) -> &mut Self {
        self.items.push(Item::Cond {
            field: CondField::Subquery(Box::new(query)),
            value: value.into(),
            operator: operator.to_owned(),
        });
        self
    }

    /// `isNull($field)`.
    pub fn is_null(&mut self, field: impl Into<String>) -> &mut Self {
        self.condition(field, CondValue::None, "IS NULL")
    }

    /// `isNotNull($field)`.
    pub fn is_not_null(&mut self, field: impl Into<String>) -> &mut Self {
        self.condition(field, CondValue::None, "IS NOT NULL")
    }

    /// `exists($select)`.
    pub fn exists(&mut self, query: Select) -> &mut Self {
        self.condition("", query, "EXISTS")
    }

    /// `notExists($select)`.
    pub fn not_exists(&mut self, query: Select) -> &mut Self {
        self.condition("", query, "NOT EXISTS")
    }

    /// `where($snippet, $args)`: a raw SQL snippet with its own placeholders.
    pub fn where_(&mut self, snippet: impl Into<String>, args: Args) -> &mut Self {
        self.items.push(Item::Where {
            snippet: snippet.into(),
            args,
        });
        self
    }

    /// `alwaysFalse()`.
    pub fn always_false(&mut self) -> &mut Self {
        self.where_("1 = 0", Args::new())
    }

    /// Builder form of [`Condition::condition`].
    pub fn with(mut self, field: impl Into<String>, value: impl Into<CondValue>, op: &str) -> Self {
        self.condition(field, value, op);
        self
    }

    /// Builder form of [`Condition::group`].
    pub fn with_group(mut self, group: Condition) -> Self {
        self.group(group);
        self
    }

    /// Builder form of [`Condition::is_null`].
    pub fn with_null(mut self, field: impl Into<String>) -> Self {
        self.is_null(field);
        self
    }

    /// Compiles the group to SQL and arguments (Drupal: `compile()` and
    /// `__toString()`).
    pub fn compile(&self, ctx: &mut Ctx) -> Result<(String, Args)> {
        let mut fragments = Vec::with_capacity(self.items.len());
        let mut args = Args::new();
        for item in &self.items {
            let (field_fragment, ignore_operator, value, operator) = match item {
                Item::Where { snippet, args: a } => {
                    args.merge(a);
                    fragments.push(format!("({snippet})"));
                    continue;
                }
                Item::Cond {
                    field,
                    value,
                    operator,
                } => match field {
                    CondField::Group(g) => {
                        let (s, a) = g.compile(ctx)?;
                        args.merge(&a);
                        let ignore = operator == "=" && matches!(value, CondValue::None);
                        (s, ignore, value, operator)
                    }
                    CondField::Subquery(q) => {
                        let (s, a) = q.compile_with(ctx)?;
                        args.merge(&a);
                        let ignore = operator == "=" && matches!(value, CondValue::None);
                        (format!("({s})"), ignore, value, operator)
                    }
                    CondField::Name(name) => {
                        if let CondValue::List(l) = value {
                            if l.is_empty() {
                                return Err(Error::InvalidQuery(format!(
                                    "Query condition '{name} {operator} ()' cannot be empty."
                                )));
                            }
                            if ["=", "<", ">", "<=", ">=", "IS NULL", "IS NOT NULL"]
                                .contains(&operator.as_str())
                            {
                                return Err(Error::InvalidQuery(format!(
                                    "Query condition '{name} {operator}' must have an array compatible operator."
                                )));
                            }
                        }
                        (escape_field(name), false, value, operator)
                    }
                },
            };
            let info = if ignore_operator {
                OpInfo::default()
            } else {
                if operator.to_uppercase().contains("UNION")
                    || operator.contains(['[', '-', '\'', '"', '(', ')', ';'])
                {
                    return Err(Error::InvalidQuery(format!(
                        "Invalid characters in query operator: {operator}"
                    )));
                }
                // Rupal only (PHP checks the characters above): the operator
                // is SQL text, so only comparison operators pass. `= 0 OR 1 =`
                // has none of PHP's characters (security review S-01).
                if !is_comparison_operator(operator) {
                    return Err(Error::InvalidQuery(format!(
                        "Unknown query operator: {operator}"
                    )));
                }
                map_operator(ctx.driver, operator)
            };
            let mut value_fragment = String::new();
            if info.use_value {
                let (mut prefix, mut postfix) = (info.prefix, info.postfix);
                let values: Vec<ValueRef<'_>> = match value {
                    CondValue::List(l) => l.iter().map(ValueRef::Value).collect(),
                    CondValue::One(v) => vec![ValueRef::Value(v)],
                    CondValue::None => vec![ValueRef::Null],
                    CondValue::Subquery(q) => {
                        if info.operator == "IN" || info.operator == "NOT IN" {
                            prefix = "";
                            postfix = "";
                        }
                        vec![ValueRef::Select(q)]
                    }
                };
                let mut parts = Vec::with_capacity(values.len());
                for v in values {
                    match v {
                        ValueRef::Select(q) => {
                            let (s, a) = q.compile_with(ctx)?;
                            args.merge(&a);
                            parts.push(format!("({s})"));
                        }
                        ValueRef::Value(v) => {
                            let p = format!(":db_condition_placeholder_{}", ctx.next_placeholder());
                            args.add(p.clone(), v.clone());
                            parts.push(p);
                        }
                        ValueRef::Null => {
                            let p = format!(":db_condition_placeholder_{}", ctx.next_placeholder());
                            args.add(p.clone(), Value::Null);
                            parts.push(p);
                        }
                    }
                }
                value_fragment = format!("{prefix}{}{postfix}", parts.join(info.delimiter));
            }
            let joined = format!(
                "{field_fragment}{} {} {value_fragment}",
                info.field_suffix, info.operator
            );
            fragments.push(php_trim(&joined).to_owned());
        }
        let sql = if fragments.len() > 1 {
            format!("({})", fragments.join(&format!(") {} (", self.conjunction)))
        } else {
            fragments.concat()
        };
        Ok((sql, args))
    }
}

enum ValueRef<'a> {
    Value(&'a Value),
    Null,
    Select(&'a Select),
}

/// PHP `trim()` with the default character list.
pub(crate) fn php_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}'])
}
