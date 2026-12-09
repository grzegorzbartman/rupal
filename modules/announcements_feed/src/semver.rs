//! `Composer\Semver\Semver::satisfies($version, $constraints)` for the
//! constraints of the announcements feed (`^10`, `^9 | ^10`, `>=11.1`,
//! `~12.0`, `12.*`, `12.0.0 - 12.2`): `VersionParser::normalize()` and
//! `parseConstraints()` with the stability rules of the comparison
//! operators (`>=`/`<` add `-dev`, `^`/`~`/wildcards are dev-bounded
//! ranges). Unknown syntax satisfies nothing.

use std::cmp::Ordering;

/// A normalized version: four numbers and the stability (`dev` 0, `alpha`
/// 1, `beta` 2, `RC` 3, stable 4, `patch` 5) with its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Version {
    parts: [u64; 4],
    stability: u8,
    stability_number: u64,
}

impl Version {
    fn cmp_to(&self, other: &Self) -> Ordering {
        self.parts
            .cmp(&other.parts)
            .then(self.stability.cmp(&other.stability))
            .then(self.stability_number.cmp(&other.stability_number))
    }

    fn dev(parts: [u64; 4]) -> Self {
        Self {
            parts,
            stability: 0,
            stability_number: 0,
        }
    }
}

/// `VersionParser::normalize()`: `v12.0.0-rc1` => 12.0.0.0 RC 1. The
/// second value is true when the text named a stability.
fn normalize(text: &str) -> Option<(Version, bool, usize)> {
    let t = text.trim();
    let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
    let (nums, rest) = match t.find(|c: char| !(c.is_ascii_digit() || c == '.')) {
        Some(i) => (&t[..i], &t[i..]),
        None => (t, ""),
    };
    let nums = nums.trim_end_matches('.');
    if nums.is_empty() {
        return None;
    }
    let mut parts = [0u64; 4];
    let mut count = 0;
    for (i, n) in nums.split('.').enumerate() {
        if i >= 4 {
            return None;
        }
        parts[i] = n.parse().ok()?;
        count = i + 1;
    }
    let rest = rest
        .trim_start_matches(['-', '_', '.'])
        .to_ascii_lowercase();
    let rest = rest.split('+').next().unwrap_or_default().to_owned();
    if rest.is_empty() {
        return Some((
            Version {
                parts,
                stability: 4,
                stability_number: 0,
            },
            false,
            count,
        ));
    }
    let (name, number) = match rest.find(|c: char| c.is_ascii_digit()) {
        Some(i) => (&rest[..i], rest[i..].trim_start_matches('.')),
        None => (rest.as_str(), ""),
    };
    let stability = match name.trim_end_matches(['.', '-']) {
        "dev" => 0,
        "alpha" | "a" => 1,
        "beta" | "b" => 2,
        "rc" | "c" => 3,
        "stable" => 4,
        "patch" | "pl" | "p" => 5,
        _ => return None,
    };
    let stability_number = if number.is_empty() {
        0
    } else {
        number.parse().ok()?
    };
    Some((
        Version {
            parts,
            stability,
            stability_number,
        },
        true,
        count,
    ))
}

/// One comparison: the operator and its version.
#[derive(Debug, Clone, Copy)]
enum Op {
    Ge,
    Gt,
    Le,
    Lt,
    Eq,
    Ne,
}

#[derive(Debug, Clone, Copy)]
struct Constraint {
    op: Op,
    version: Version,
}

impl Constraint {
    fn matches(&self, v: &Version) -> bool {
        let o = v.cmp_to(&self.version);
        match self.op {
            Op::Ge => o != Ordering::Less,
            Op::Gt => o == Ordering::Greater,
            Op::Le => o != Ordering::Greater,
            Op::Lt => o == Ordering::Less,
            Op::Eq => o == Ordering::Equal,
            Op::Ne => o != Ordering::Equal,
        }
    }
}

/// The upper bound of `^`/`~`/wildcards: bump the part at `index`, zero the
/// rest, as a `-dev` version.
fn bump(parts: [u64; 4], index: usize) -> Version {
    let mut p = [0u64; 4];
    p[..index].copy_from_slice(&parts[..index]);
    p[index] = parts[index] + 1;
    Version::dev(p)
}

/// `parseConstraint()` of one constraint: the AND list it stands for.
fn parse_one(text: &str) -> Option<Vec<Constraint>> {
    let t = text.trim();
    if t == "*" || t == "x" || t == "X" {
        return Some(Vec::new());
    }
    if let Some(rest) = t.strip_prefix('^') {
        let (v, _, count) = normalize(rest)?;
        // The first non-zero part is the one that must not change.
        let mut index = 0;
        while index + 1 < count.max(1) && v.parts[index] == 0 {
            index += 1;
        }
        let low = Version::dev(v.parts).max_stability(v);
        return Some(vec![
            Constraint {
                op: Op::Ge,
                version: low,
            },
            Constraint {
                op: Op::Lt,
                version: bump(v.parts, index),
            },
        ]);
    }
    if let Some(rest) = t.strip_prefix('~') {
        let (v, _, count) = normalize(rest)?;
        let index = count.saturating_sub(2);
        let low = Version::dev(v.parts).max_stability(v);
        return Some(vec![
            Constraint {
                op: Op::Ge,
                version: low,
            },
            Constraint {
                op: Op::Lt,
                version: bump(v.parts, index),
            },
        ]);
    }
    // Wildcards: 12.*, 12.x, 12.0.*.
    if let Some(prefix) = t
        .strip_suffix(".*")
        .or_else(|| t.strip_suffix(".x"))
        .or_else(|| t.strip_suffix(".X"))
    {
        let (v, _, count) = normalize(prefix)?;
        return Some(vec![
            Constraint {
                op: Op::Ge,
                version: Version::dev(v.parts),
            },
            Constraint {
                op: Op::Lt,
                version: bump(v.parts, count - 1),
            },
        ]);
    }
    let (op, rest) = [
        (">=", Op::Ge),
        ("<=", Op::Le),
        ("<>", Op::Ne),
        ("!=", Op::Ne),
        ("==", Op::Eq),
        (">", Op::Gt),
        ("<", Op::Lt),
        ("=", Op::Eq),
    ]
    .iter()
    .find_map(|(p, op)| t.strip_prefix(p).map(|r| (*op, r)))
    .unwrap_or((Op::Eq, t));
    let (mut v, named, _) = normalize(rest)?;
    // `>=1.0` and `<1.0` mean the dev versions too.
    if matches!(op, Op::Ge | Op::Lt) && !named {
        v.stability = 0;
    }
    Some(vec![Constraint { op, version: v }])
}

impl Version {
    /// The lower bound of `^1.2-beta`: the named stability, else `-dev`.
    fn max_stability(self, named: Version) -> Version {
        if named.stability == 4 { self } else { named }
    }
}

/// An AND group: `>=1.0 <2.0`, `>=1.0,<2.0` or a hyphen range.
fn parse_and(text: &str) -> Option<Vec<Constraint>> {
    let t = text.trim();
    if let Some((from, to)) = t.split_once(" - ") {
        let (low, named, _) = normalize(from)?;
        let low = if named { low } else { Version::dev(low.parts) };
        let (high, high_named, count) = normalize(to)?;
        let upper = if count < 3 && !high_named {
            Constraint {
                op: Op::Lt,
                version: bump(high.parts, count - 1),
            }
        } else {
            Constraint {
                op: Op::Le,
                version: high,
            }
        };
        return Some(vec![
            Constraint {
                op: Op::Ge,
                version: low,
            },
            upper,
        ]);
    }
    // Operators may be followed by spaces (`>= 1.0`): glue them first.
    let mut glued = String::new();
    let mut pending_op = false;
    for token in t.split([' ', ',']).filter(|s| !s.is_empty()) {
        if pending_op {
            glued.push_str(token);
            pending_op = false;
        } else {
            if !glued.is_empty() {
                glued.push(' ');
            }
            glued.push_str(token);
        }
        if token
            .chars()
            .all(|c| matches!(c, '<' | '>' | '=' | '!' | '^' | '~'))
        {
            pending_op = true;
        }
    }
    let mut out = Vec::new();
    for token in glued.split(' ') {
        out.extend(parse_one(token)?);
    }
    Some(out)
}

/// `Semver::satisfies($version, $constraints)`.
#[must_use]
pub fn satisfies(version: &str, constraints: &str) -> bool {
    let Some((v, _, _)) = normalize(version) else {
        return false;
    };
    let groups: Vec<&str> = constraints.split("||").flat_map(|g| g.split('|')).collect();
    let mut parsed = Vec::new();
    for g in groups {
        match parse_and(g) {
            Some(c) => parsed.push(c),
            // Composer throws UnexpectedValueException; the fetcher's
            // array_filter() callback would fail the fetch. Rupal treats
            // the item as not relevant.
            None => return false,
        }
    }
    parsed.iter().any(|and| and.iter().all(|c| c.matches(&v)))
}

#[cfg(test)]
mod tests {
    use super::satisfies;

    #[test]
    fn constraints_follow_composer() {
        let rc = "12.0.0-rc1";
        for (c, want) in [
            ("^12", true),
            ("^12.0", true),
            ("^12.1", false),
            ("^11", false),
            ("^9 | ^10", false),
            ("^11 || ^12", true),
            ("^10 | ^12", true),
            (">=12", true),
            (">=12.0.0", true),
            (">12", false),
            ("<12", false),
            ("<=12.0.0", true),
            ("<13", true),
            (">=11.1 <13", true),
            (">=11.1, <12", false),
            ("~12.0", true),
            ("~12.0.1", false),
            ("12.*", true),
            ("11.*", false),
            ("12.0.0", false),
            ("12.0.0-rc1", true),
            ("12.0.0 - 12.2", true),
            ("*", true),
            ("garbage", false),
            ("^12.0.0-beta1", true),
        ] {
            assert_eq!(satisfies(rc, c), want, "{c}");
        }
        assert!(satisfies("10.2.3", "^9 | ^10"));
        assert!(!satisfies("10.2.3", "^9"));
        assert!(satisfies("0.3.5", "^0.3"));
        assert!(!satisfies("0.4.0", "^0.3"));
    }
}
