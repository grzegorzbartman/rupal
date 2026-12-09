//! Ordering of hook implementations, with the semantics of Drupal
//! `HookCollectorPass::calculateImplementations()` and the `OrderOperation`
//! classes (`FirstOrLast`, `BeforeOrAfter`).

use crate::hook::ImplementationMeta;
use crate::module::ModuleName;
use std::collections::{HashMap, HashSet};

/// An ordering rule (Drupal `Order::First`, `Order::Last`, `OrderBefore`, `OrderAfter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Call this implementation first.
    First,
    /// Call this implementation last.
    Last,
    /// Call this implementation before the implementations of these modules
    /// and before these implementation identifiers.
    Before {
        /// Module machine names. A module that is not enabled is ignored.
        modules: &'static [&'static str],
        /// Implementation identifiers (`module_path::function`).
        identifiers: &'static [&'static str],
    },
    /// Call this implementation after the implementations of these modules
    /// and after these implementation identifiers.
    After {
        /// Module machine names. A module that is not enabled is ignored.
        modules: &'static [&'static str],
        /// Implementation identifiers (`module_path::function`).
        identifiers: &'static [&'static str],
    },
}

/// What a [`HookRule`] does to its target implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleAction {
    /// Drupal `#[ReorderHook]`: apply an ordering rule to an implementation of another module.
    Reorder(Order),
    /// Drupal `#[RemoveHook]`: do not call the implementation.
    Remove,
}

/// A rule that a module declares about an implementation of another module.
/// It applies only while the declaring module is enabled.
#[derive(Debug)]
pub struct HookRule {
    /// The hook name.
    pub hook: &'static str,
    /// The module that declares the rule.
    pub declared_by: ModuleName,
    /// The identifier of the target implementation (`module_path::function`).
    pub target: &'static str,
    /// The action.
    pub action: RuleAction,
}

inventory::collect!(HookRule);

/// Declares a `#[ReorderHook]` rule for an implementation of another module.
///
/// ```ignore
/// rupal_hook::reorder_hook!(spike_a::SpikeInfo, "spike_c::spike_info", rupal_hook::Order::First);
/// ```
// `crate::__RUPAL_MODULE` must resolve in the calling crate (defined by `module!`).
#[allow(clippy::crate_in_macro_def)]
#[macro_export]
macro_rules! reorder_hook {
    ($hook:ty, $target:literal, $order:expr $(,)?) => {
        $crate::__private::inventory::submit! {
            $crate::HookRule {
                hook: <$hook as $crate::Hook>::NAME,
                declared_by: crate::__RUPAL_MODULE,
                target: $target,
                action: $crate::RuleAction::Reorder($order),
            }
        }
    };
}

/// Declares a `#[RemoveHook]` rule for an implementation of another module.
///
/// ```ignore
/// rupal_hook::remove_hook!(spike_a::SpikeInfo, "spike_b::spike_info_removable");
/// ```
#[allow(clippy::crate_in_macro_def)]
#[macro_export]
macro_rules! remove_hook {
    ($hook:ty, $target:literal $(,)?) => {
        $crate::__private::inventory::submit! {
            $crate::HookRule {
                hook: <$hook as $crate::Hook>::NAME,
                declared_by: crate::__RUPAL_MODULE,
                target: $target,
                action: $crate::RuleAction::Remove,
            }
        }
    };
}

/// Orders the implementations of one hook. Returns indices into `metas` in
/// call order.
///
/// - `metas`: all compiled-in implementations of the hook.
/// - `module_list`: the enabled modules, sorted by weight, then name.
/// - `rules`: [`HookRule`]s for this hook whose declaring module is enabled.
///
/// The steps follow Drupal `HookCollectorPass`:
/// 1. Remove the targets of `Remove` rules.
/// 2. Base order: module list order; inside one module, the order of `metas`.
/// 3. Apply the declared `order` of each implementation (Drupal weight 0),
///    then the `Reorder` rules (Drupal weight 1). An operation whose target
///    is not in the list is skipped.
#[must_use]
pub fn order_implementations(
    metas: &[ImplementationMeta],
    module_list: &[ModuleName],
    rules: &[&HookRule],
) -> Vec<usize> {
    let removed: HashSet<&str> = rules
        .iter()
        .filter(|r| r.action == RuleAction::Remove)
        .map(|r| r.target)
        .collect();

    let mut by_module: HashMap<ModuleName, Vec<usize>> = HashMap::new();
    for (i, meta) in metas.iter().enumerate() {
        if !removed.contains(meta.identifier) {
            by_module.entry(meta.module).or_default().push(i);
        }
    }
    let mut ids: Vec<usize> = Vec::new();
    for module in module_list {
        if let Some(list) = by_module.get(module) {
            ids.extend_from_slice(list);
        }
    }
    if ids.is_empty() {
        return ids;
    }

    let by_identifier: HashMap<&str, usize> = ids
        .iter()
        .filter_map(|&i| metas.get(i).map(|m| (m.identifier, i)))
        .collect();

    // Weight 0: the order that each implementation declares.
    let mut operations: Vec<(usize, Order)> = ids
        .iter()
        .filter_map(|&i| metas.get(i).and_then(|m| m.order.map(|o| (i, *o))))
        .collect();
    // Weight 1: reorder rules of other modules.
    for rule in rules {
        if let RuleAction::Reorder(order) = rule.action
            && let Some(&i) = by_identifier.get(rule.target)
        {
            operations.push((i, order));
        }
    }

    for (target, order) in operations {
        apply(&mut ids, metas, target, &order);
    }
    ids
}

/// Applies one operation (Drupal `OrderOperation::apply()`).
fn apply(ids: &mut Vec<usize>, metas: &[ImplementationMeta], target: usize, order: &Order) {
    let Some(index) = ids.iter().position(|&i| i == target) else {
        return;
    };
    match order {
        Order::First => {
            ids.remove(index);
            ids.insert(0, target);
        }
        Order::Last => {
            ids.remove(index);
            ids.push(target);
        }
        Order::Before {
            modules,
            identifiers,
        }
        | Order::After {
            modules,
            identifiers,
        } => {
            let is_after = matches!(order, Order::After { .. });
            // Drupal `array_intersect($identifiers, $identifiers_to_order_against)`:
            // the positions of all matching entries. This can include the target itself.
            let positions = ids.iter().enumerate().filter_map(|(pos, &i)| {
                let meta = metas.get(i)?;
                let matches = identifiers.contains(&meta.identifier)
                    || modules.contains(&meta.module.as_str());
                matches.then_some(pos)
            });
            if is_after {
                let Some(max) = positions.max() else { return };
                if index >= max {
                    return;
                }
                ids.insert(max + 1, target);
                ids.remove(index);
            } else {
                let Some(min) = positions.min() else { return };
                if index <= min {
                    return;
                }
                ids.remove(index);
                ids.insert(min, target);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &'static str) -> ModuleName {
        ModuleName::from_static(name).unwrap()
    }

    fn meta(
        module: &'static str,
        id: &'static str,
        order: Option<&'static Order>,
    ) -> ImplementationMeta {
        ImplementationMeta {
            module: m(module),
            identifier: id,
            order,
        }
    }

    fn names(metas: &[ImplementationMeta], ids: &[usize]) -> Vec<&'static str> {
        ids.iter().map(|&i| metas[i].identifier).collect()
    }

    #[test]
    fn base_order_follows_module_list() {
        let metas = [
            meta("b", "b::h", None),
            meta("a", "a::h", None),
            meta("c", "c::h", None),
        ];
        let ids = order_implementations(&metas, &[m("c"), m("a"), m("b")], &[]);
        assert_eq!(names(&metas, &ids), ["c::h", "a::h", "b::h"]);
    }

    #[test]
    fn disabled_modules_are_skipped() {
        let metas = [meta("a", "a::h", None), meta("b", "b::h", None)];
        let ids = order_implementations(&metas, &[m("a")], &[]);
        assert_eq!(names(&metas, &ids), ["a::h"]);
    }

    #[test]
    fn first_and_last() {
        static FIRST: Order = Order::First;
        static LAST: Order = Order::Last;
        let metas = [
            meta("a", "a::h", Some(&LAST)),
            meta("b", "b::h", None),
            meta("c", "c::h", Some(&FIRST)),
        ];
        let ids = order_implementations(&metas, &[m("a"), m("b"), m("c")], &[]);
        assert_eq!(names(&metas, &ids), ["c::h", "b::h", "a::h"]);
    }

    #[test]
    fn before_and_after_modules() {
        static BEFORE_A: Order = Order::Before {
            modules: &["a"],
            identifiers: &[],
        };
        static AFTER_C: Order = Order::After {
            modules: &["c"],
            identifiers: &[],
        };
        let metas = [
            meta("a", "a::h", Some(&AFTER_C)),
            meta("b", "b::h", None),
            meta("c", "c::h", Some(&BEFORE_A)),
        ];
        // Base: a b c. a after c -> b c a. c before a: c is already before a.
        let ids = order_implementations(&metas, &[m("a"), m("b"), m("c")], &[]);
        assert_eq!(names(&metas, &ids), ["b::h", "c::h", "a::h"]);
    }

    #[test]
    fn before_identifier_moves_to_min_position() {
        static BEFORE: Order = Order::Before {
            modules: &[],
            identifiers: &["b::h"],
        };
        let metas = [
            meta("a", "a::h", None),
            meta("b", "b::h", None),
            meta("c", "c::h", Some(&BEFORE)),
        ];
        let ids = order_implementations(&metas, &[m("a"), m("b"), m("c")], &[]);
        assert_eq!(names(&metas, &ids), ["a::h", "c::h", "b::h"]);
    }

    #[test]
    fn missing_order_target_is_ignored() {
        static AFTER_X: Order = Order::After {
            modules: &["x"],
            identifiers: &["x::h"],
        };
        let metas = [meta("a", "a::h", Some(&AFTER_X)), meta("b", "b::h", None)];
        let ids = order_implementations(&metas, &[m("a"), m("b")], &[]);
        assert_eq!(names(&metas, &ids), ["a::h", "b::h"]);
    }

    #[test]
    fn rules_apply_after_own_orders_and_remove() {
        static FIRST: Order = Order::First;
        let metas = [
            meta("a", "a::h", Some(&FIRST)),
            meta("b", "b::h", None),
            meta("b", "b::h2", None),
            meta("c", "c::h", None),
        ];
        let reorder = HookRule {
            hook: "h",
            declared_by: m("c"),
            target: "c::h",
            action: RuleAction::Reorder(Order::First),
        };
        let remove = HookRule {
            hook: "h",
            declared_by: m("c"),
            target: "b::h2",
            action: RuleAction::Remove,
        };
        let ids = order_implementations(&metas, &[m("a"), m("b"), m("c")], &[&reorder, &remove]);
        assert_eq!(names(&metas, &ids), ["c::h", "a::h", "b::h"]);
    }
}
