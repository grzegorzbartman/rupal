//! `ManyToOneHelper`: the table joins
//! and conditions of the many-to-one filters and arguments
//! (`taxonomy_index_tid`, `many_to_one`, `list_field`): one `INNER` join
//! for `or`, one join per value for `and` and `reduce_duplicates`, a
//! `LEFT` join with the values for `not` (`IS NULL`).

use rupal_database::{Args, CondValue, Condition, Value as DbValue};

use crate::ViewsError;
use crate::data::{JoinExtra, JoinExtraValue, ViewsData};
use crate::handlers::HandlerItem;
use crate::query::{JoinType, SqlQuery};

/// The operator of a many-to-one handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    /// `or` (any of the values).
    Or,
    /// `and` (all values: one join per value).
    And,
    /// `not` (none of the values).
    Not,
}

/// A many-to-one condition of one handler.
#[derive(Debug, Clone)]
pub struct ManyToOne {
    /// The operator.
    pub operator: Operator,
    /// The values (integers when the definition is `numeric`).
    pub values: Vec<DbValue>,
    /// `reduce_duplicates` (a join per value for `or`).
    pub reduce_duplicates: bool,
    /// The where group (`0` for arguments).
    pub group: i64,
    /// `$this->options['group']` is set (filters): a filter in an `OR`
    /// group keeps the `LEFT` join of the views data.
    pub has_group: bool,
}

fn extra_value(v: &DbValue) -> JoinExtraValue {
    match v {
        DbValue::Int(i) => JoinExtraValue::Int(*i),
        other => JoinExtraValue::Str(other.to_php_string().unwrap_or_default()),
    }
}

impl ManyToOne {
    /// `ensureMyTable()` + `addFilter()`.
    ///
    /// # Errors
    ///
    /// No join to the handler's table.
    pub fn add_filter(
        &self,
        item: &mut HandlerItem,
        query: &mut SqlQuery,
        data: &ViewsData,
    ) -> Result<(), ViewsError> {
        if self.values.is_empty() {
            return Ok(());
        }
        let mut aliases: Vec<(DbValue, String)> = Vec::new();
        let alias = match self.operator {
            Operator::Or if !self.reduce_duplicates => {
                let mut join = query.views_join(data, &item.table, &item.relationship)?;
                let or_group = self.has_group && query.group_conjunction(self.group) == Some("OR");
                if !or_group {
                    join.kind = JoinType::Inner;
                }
                query.ensure_table_join(&item.table, &item.relationship, join)?
            }
            Operator::Not => {
                let mut join = query.views_join(data, &item.table, &item.relationship)?;
                join.kind = JoinType::Left;
                join.extra_or = true;
                join.extra = self
                    .values
                    .iter()
                    .map(|v| JoinExtra {
                        field: item.real_field.clone(),
                        value: extra_value(v),
                        table: None,
                    })
                    .collect();
                query.add_table(&item.table, &item.relationship, join, None)?
            }
            _ => {
                let mut first = None;
                for v in &self.values {
                    let mut join = query.views_join(data, &item.table, &item.relationship)?;
                    if self.operator == Operator::And {
                        join.kind = JoinType::Inner;
                    }
                    join.extra = vec![JoinExtra {
                        field: item.real_field.clone(),
                        value: extra_value(v),
                        table: None,
                    }];
                    let name = query.many_to_one_alias(&item.table);
                    let a = query.add_table(&item.table, &item.relationship, join, Some(&name))?;
                    first.get_or_insert_with(|| a.clone());
                    aliases.push((v.clone(), a));
                }
                first.unwrap_or_default()
            }
        };
        item.table_alias = Some(alias.clone());
        let field = format!("{alias}.{}", item.real_field);
        match self.operator {
            Operator::Not => {
                query.add_where_expression(self.group, &format!("{field} IS NULL"), Args::new());
            }
            Operator::Or if !self.reduce_duplicates => {
                let placeholder = query.placeholder(&format!("{}_{}", item.table, item.field));
                let mut args = Args::new();
                let expression = if self.values.len() > 1 {
                    // `IN($placeholder[])`, expanded like
                    // Connection::expandArguments().
                    let names: Vec<String> = (0..self.values.len())
                        .map(|i| format!("{placeholder}__{i}"))
                        .collect();
                    for (n, v) in names.iter().zip(&self.values) {
                        args.add(n.clone(), v.clone());
                    }
                    format!("{field} IN({})", names.join(", "))
                } else {
                    args.add(placeholder.clone(), self.values[0].clone());
                    format!("{field} = {placeholder}")
                };
                query.add_where_expression(self.group, &expression, args);
            }
            _ => {
                let conjunction = if self.operator == Operator::Or {
                    "OR"
                } else {
                    "AND"
                };
                let mut clause = Condition::new(conjunction);
                for (v, a) in aliases {
                    clause.condition(format!("{a}.{}", item.real_field), CondValue::One(v), "=");
                }
                query.add_where_condition(self.group, clause);
            }
        }
        Ok(())
    }
}

/// A PHP value as a database value: integers stay integers.
#[must_use]
pub fn db_value(v: &rupal_php_compat::Value) -> DbValue {
    match v {
        rupal_php_compat::Value::Int(i) => DbValue::Int(*i),
        rupal_php_compat::Value::Bool(b) => DbValue::Int(i64::from(*b)),
        other => DbValue::Str(rupal_typed_data::php::to_string(other).unwrap_or_default()),
    }
}
