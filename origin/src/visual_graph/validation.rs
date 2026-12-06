//! Graph validation.
//!
//! A graph that cannot be checked without rendering is a graph nobody will
//! debug. These checks are structural: they say whether the graph is a coherent
//! description at all, before any stage spends time drawing it.
//!
//! Errors make the graph unusable. Warnings are recorded and carried forward,
//! because a plausible graph with a suspicious depth or a very deep parent chain
//! is still worth rendering — it just needs to be visible in the report.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::constraints::ConstraintKind;
use super::VisualGraph;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// A finding is an output, never an input: `code` is a static marker so a
/// report cannot be deserialised into a code the validator would then trust.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub code: &'static str,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Validation {
    pub findings: Vec<Finding>,
}

impl Validation {
    pub fn ok(&self) -> bool {
        self.errors() == 0
    }

    pub fn errors(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .count()
    }

    pub fn warnings(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .count()
    }

    fn error(&mut self, code: &'static str, detail: impl Into<String>) {
        self.findings.push(Finding {
            severity: Severity::Error,
            code,
            detail: detail.into(),
        });
    }

    fn warn(&mut self, code: &'static str, detail: impl Into<String>) {
        self.findings.push(Finding {
            severity: Severity::Warning,
            code,
            detail: detail.into(),
        });
    }
}

pub fn validate(g: &VisualGraph) -> Validation {
    let mut v = Validation::default();
    if g.entities.is_empty() {
        v.warn("empty", "the graph contains no entities");
        return v;
    }

    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for e in &g.entities {
        if !ids.insert(e.id.as_str()) {
            v.error("duplicate-id", format!("entity id '{}' appears twice", e.id));
        }
        if !(0.0..=1.0).contains(&e.importance) {
            v.warn(
                "importance-range",
                format!("'{}' importance {} is outside [0,1]", e.id, e.importance),
            );
        }
        if e.hint.area() <= 0.0 {
            v.error("empty-region", format!("'{}' has an empty region", e.id));
        }
        if e.parent.as_deref() == Some(e.id.as_str()) {
            v.error("self-parent", format!("'{}' is its own parent", e.id));
        }
    }

    for e in &g.entities {
        if let Some(p) = &e.parent {
            match g.get(p) {
                None => v.error(
                    "missing-parent",
                    format!("'{}' names parent '{}' which is not in the graph", e.id, p),
                ),
                Some(parent) => {
                    if !parent.children.contains(&e.id) {
                        v.error(
                            "child-not-listed",
                            format!("'{}' is a child of '{}' but is not listed there", e.id, p),
                        );
                    }
                    // Two entities at the same depth is only a problem when either
                    // could cover the other. Attachments are painted in the same
                    // pass as what they hang on, and a body part is composed into
                    // its figure, so neither is ambiguous. A prop beside a figure
                    // still is, and still warns.
                    if parent.depth == e.depth
                        && !parent.category.is_attachment()
                        && e.category != crate::prompt::Category::Body
                    {
                        v.warn(
                            "same-depth",
                            format!(
                                "'{}' and its parent '{}' share depth {}",
                                e.id, p, e.depth
                            ),
                        );
                    }
                }
            }
        }
        // Cycle detection walks upwards; the graph is small and the check is
        // cheaper than trusting the builder.
        let mut cursor = Some(e.id.clone());
        let mut steps = 0;
        while let Some(c) = cursor {
            cursor = g.get(&c).and_then(|x| x.parent.clone());
            steps += 1;
            if steps > 32 {
                v.error("cycle", format!("parent chain from '{}' does not terminate", e.id));
                break;
            }
        }
    }

    for c in &g.constraints {
        for t in c.kind.targets() {
            if g.get(t).is_none() {
                v.error(
                    "dangling-constraint",
                    format!("constraint '{}' targets unknown entity '{}'", c.id, t),
                );
            }
        }
        if let ConstraintKind::Ratio { min, max, .. } = &c.kind {
            if min > max {
                v.error(
                    "ratio-inverted",
                    format!("constraint '{}' has min {} > max {}", c.id, min, max),
                );
            }
        }
        if !(c.weight > 0.0 && c.weight <= 3.0) {
            v.warn(
                "weight-range",
                format!("constraint '{}' weight {} is outside (0,3]", c.id, c.weight),
            );
        }
    }

    for r in &g.relationships {
        if g.get(&r.a).is_none() || g.get(&r.b).is_none() {
            v.error(
                "dangling-link",
                format!("link {} '{}' -> '{}' has an unknown end", r.link.as_str(), r.a, r.b),
            );
        }
    }

    match &g.focus {
        None => v.warn("no-focus", "no focus entity; the frame has no hierarchy"),
        Some(f) if g.get(f).is_none() => {
            v.error("focus-missing", format!("focus '{}' is not in the graph", f));
        }
        Some(_) => {}
    }

    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;
    use crate::visual_graph::build;

    #[test]
    fn a_real_graph_passes() {
        let g = build(&prompt::interpret("a knight in armor, holding a sword"));
        let v = validate(&g);
        assert!(v.ok(), "{:?}", v.findings);
    }

    #[test]
    fn a_dangling_constraint_is_an_error() {
        let mut g = build(&prompt::interpret("a girl"));
        g.constraints.push(crate::visual_graph::Constraint::new(
            "c/broken",
            ConstraintKind::Within {
                entity: "nobody".into(),
                region: crate::geom::Rect::new(0.0, 0.0, 1.0, 1.0),
            },
            1.0,
            "test",
        ));
        let v = validate(&g);
        assert!(!v.ok());
        assert!(v.findings.iter().any(|f| f.code == "dangling-constraint"));
    }

    #[test]
    fn a_parent_cycle_is_caught_rather_than_hanging() {
        let mut g = build(&prompt::interpret("a girl"));
        if let Some(a) = g.entities.get_mut(0) {
            let id = a.id.clone();
            a.parent = Some(id);
        }
        let v = validate(&g);
        assert!(v.errors() > 0);
    }
}
