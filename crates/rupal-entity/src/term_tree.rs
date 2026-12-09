//! `TermStorage::loadTree()` and `getVocabularyHierarchyType()` (the taxonomy
//! module and the term options of options widgets).

use std::collections::HashMap;

use rupal_database::{Connection, Value as DbValue};

/// One row of a term tree (`loadTree($vid, $parent, $max_depth, FALSE)`):
/// the data table row with `depth` and `parents`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeTerm {
    /// `tid`.
    pub tid: i64,
    /// `name`.
    pub name: String,
    /// `weight`.
    pub weight: i64,
    /// `status`.
    pub status: bool,
    /// The depth below `$parent` (0 for its children).
    pub depth: usize,
    /// The parent IDs (`taxonomy_term__parent` rows in load order).
    pub parents: Vec<i64>,
}

/// `VocabularyInterface::HIERARCHY_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hierarchy {
    /// `HIERARCHY_DISABLED` (0): all terms at the root.
    Disabled,
    /// `HIERARCHY_SINGLE` (1): one parent per term.
    Single,
    /// `HIERARCHY_MULTIPLE` (2): a term with more than one parent.
    Multiple,
}

/// The rows of a vocabulary before the walk (`treeChildren`, `treeParents`,
/// `treeTerms`).
#[derive(Debug, Default)]
pub struct TreeData {
    children: HashMap<i64, Vec<i64>>,
    parents: HashMap<i64, Vec<i64>>,
    terms: HashMap<i64, (String, i64, bool)>,
}

impl TreeData {
    /// Loads the rows of vocabulary `vid` (`ORDER BY weight, name`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(conn: &Connection, vid: &str) -> Result<Self, rupal_database::Error> {
        let rows = conn
            .fetch_all(
                "SELECT [t].[tid], [t].[name], [t].[weight], [t].[status], [p].[parent_target_id] AS [parent] \
                 FROM {taxonomy_term_field_data} [t] INNER JOIN {taxonomy_term__parent} [p] ON [t].[tid] = [p].[entity_id] \
                 WHERE [t].[vid] = :vid AND [t].[default_langcode] = 1 ORDER BY [t].[weight] ASC, [t].[name] ASC",
                &rupal_database::args![":vid" => vid.to_owned()],
            )
            .await?;
        let mut data = Self::default();
        for row in rows {
            let int = |k: &str| row.get(k).and_then(DbValue::as_i64).unwrap_or(0);
            let tid = int("tid");
            let parent = int("parent");
            data.children.entry(parent).or_default().push(tid);
            data.parents.entry(tid).or_default().push(parent);
            data.terms.insert(
                tid,
                (
                    row.get("name")
                        .and_then(DbValue::to_php_string)
                        .unwrap_or_default(),
                    int("weight"),
                    int("status") == 1,
                ),
            );
        }
        Ok(data)
    }

    /// `loadTree($vid, $parent, $max_depth)`: a pre-order walk of the
    /// children lists (a term with several parents appears under each).
    #[must_use]
    pub fn tree(&self, parent: i64, max_depth: Option<usize>) -> Vec<TreeTerm> {
        let max_depth = max_depth.unwrap_or(self.children.len());
        let mut out = Vec::new();
        let mut path = vec![parent];
        self.walk(parent, 0, max_depth, &mut path, &mut out);
        out
    }

    fn walk(
        &self,
        parent: i64,
        depth: usize,
        max_depth: usize,
        path: &mut Vec<i64>,
        out: &mut Vec<TreeTerm>,
    ) {
        if depth >= max_depth {
            return;
        }
        let Some(children) = self.children.get(&parent) else {
            return;
        };
        for &tid in children {
            let Some((name, weight, status)) = self.terms.get(&tid) else {
                continue;
            };
            out.push(TreeTerm {
                tid,
                name: name.clone(),
                weight: *weight,
                status: *status,
                depth,
                parents: self.parents.get(&tid).cloned().unwrap_or_default(),
            });
            // A cycle in the parent rows would loop forever in PHP; stop.
            if !path.contains(&tid) {
                path.push(tid);
                self.walk(tid, depth + 1, max_depth, path, out);
                path.pop();
            }
        }
    }
}

/// `TermStorage::getVocabularyHierarchyType()`.
///
/// # Errors
///
/// A database error.
pub async fn hierarchy(conn: &Connection, vid: &str) -> Result<Hierarchy, rupal_database::Error> {
    let row = conn
        .fetch_all(
            "SELECT MAX([parent_target_id]) AS [max_parent_id], MAX([delta]) AS [max_delta] FROM {taxonomy_term__parent} [p] WHERE [bundle] = :vid",
            &rupal_database::args![":vid" => vid.to_owned()],
        )
        .await?;
    let int = |k: &str| {
        row.first()
            .and_then(|r| r.get(k))
            .and_then(|v| {
                v.as_i64()
                    .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
            })
            .unwrap_or(0)
    };
    Ok(if int("max_parent_id") == 0 {
        Hierarchy::Disabled
    } else if int("max_delta") == 0 {
        Hierarchy::Single
    } else {
        Hierarchy::Multiple
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(rows: &[(i64, &str, i64)]) -> TreeData {
        let mut d = TreeData::default();
        for (tid, name, parent) in rows {
            d.children.entry(*parent).or_default().push(*tid);
            d.parents.entry(*tid).or_default().push(*parent);
            d.terms.insert(*tid, ((*name).to_owned(), 0, true));
        }
        d
    }

    #[test]
    fn pre_order_with_depths() {
        // Rows in weight, name order: A(1) root, B(2) under A, C(3) root, D(4) under B.
        let d = data(&[(1, "A", 0), (2, "B", 1), (3, "C", 0), (4, "D", 2)]);
        let t: Vec<(i64, usize)> = d.tree(0, None).iter().map(|t| (t.tid, t.depth)).collect();
        assert_eq!(t, vec![(1, 0), (2, 1), (4, 2), (3, 0)]);
        let sub: Vec<i64> = d.tree(1, None).iter().map(|t| t.tid).collect();
        assert_eq!(sub, vec![2, 4]);
        let flat: Vec<i64> = d.tree(0, Some(1)).iter().map(|t| t.tid).collect();
        assert_eq!(flat, vec![1, 3]);
    }

    #[test]
    fn multiple_parents_appear_twice() {
        let d = data(&[(1, "A", 0), (2, "B", 0), (3, "C", 1), (3, "C", 2)]);
        let t: Vec<i64> = d.tree(0, None).iter().map(|t| t.tid).collect();
        assert_eq!(t, vec![1, 3, 2, 3]);
        assert_eq!(d.tree(0, None)[1].parents, vec![1, 2]);
    }
}
