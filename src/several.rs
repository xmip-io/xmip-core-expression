//! A comparison over a name with several values, a token's groups say.
//!
//! `identity.evidence["groups"] == "approvers"` asks whether one of the values is, so it
//! holds where any value makes it hold. Its opposite asks that none is:
//! `!=` holds only where every value makes it hold, so `x != "a"` and
//! `!(x == "a")` decide alike. A value that cannot
//! be read leaves the comparison unknown unless another decides it.

use super::condition::{Comparison, Condition};
use super::{Name, Names, Truth};

/// The names of a comparison with one of its names settled on one value.
struct Settled<'a> {
    names: &'a dyn Names,
    name: &'a Name,
    text: &'a str,
}

impl Names for Settled<'_> {
    fn value(&self, name: &Name) -> Option<&str> {
        if name == self.name {
            Some(self.text)
        } else {
            self.names.value(name)
        }
    }

    fn several(&self, name: &Name) -> Vec<&str> {
        if name == self.name {
            Vec::new()
        } else {
            self.names.several(name)
        }
    }

    fn holds_several(&self) -> bool {
        self.names.holds_several()
    }

    fn absent(&self, name: &Name) -> String {
        self.names.absent(name)
    }
}

impl Condition {
    /// Decide this comparison over every value its names have.
    pub(crate) fn over_each(&self, names: &dyn Names, explain: bool) -> Truth {
        let found = names
            .holds_several()
            .then(|| self.names())
            .into_iter()
            .flatten()
            .find_map(|name| {
                let values = names.several(name);
                (values.len() > 1).then_some((name, values))
            });
        let Some((name, values)) = found else {
            return self.compare(names, explain);
        };

        let every = self.asks_for_none();
        let mut unknown = None;
        let mut decided = None;
        for text in values {
            let truth = self.over_each(&Settled { names, name, text }, explain);
            match (&truth, every) {
                (Truth::True, false) | (Truth::False(_), true) => return truth,
                (Truth::Unknown(_), _) => {
                    unknown.get_or_insert(truth);
                }
                _ => {
                    decided.get_or_insert(truth);
                }
            }
        }
        unknown
            .or(decided)
            .unwrap_or_else(|| Truth::Unknown(names.absent(name)))
    }

    /// Whether the comparison is written as the opposite of another.
    const fn asks_for_none(&self) -> bool {
        matches!(
            self,
            Self::Compare {
                comparison: Comparison::NotEqual,
                ..
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::condition;

    /// `Group` has three values, one of them a number, and `Role` two.
    struct Held;

    impl Names for Held {
        fn value(&self, name: &Name) -> Option<&str> {
            self.several(name).first().copied()
        }

        fn several(&self, name: &Name) -> Vec<&str> {
            match name.text() {
                "x.Group" => vec!["staff", "approvers", "7"],
                "x.Role" => vec!["reader", "approvers"],
                _ => Vec::new(),
            }
        }

        fn holds_several(&self) -> bool {
            true
        }
    }

    fn truth(text: &str) -> Truth {
        condition(text)
            .expect("the condition should parse")
            .evaluate(&Held)
    }

    #[test]
    fn a_comparison_holds_where_any_value_makes_it_hold() {
        for text in [
            "x.Group == \"staff\"",
            "x.Group == \"approvers\"",
            "x.Group.starts_with(\"appr\")",
            "matches!(x.Group, \"approvers\" | \"auditors\")",
            "x.Group > 5",
            "x.Group == \"staff\" && x.Group == \"approvers\"",
            "x.Group == x.Role",
        ] {
            assert!(truth(text).holds(), "{text}");
        }
        assert!(!truth("x.Group == \"auditors\"").holds());
    }

    #[test]
    fn its_opposite_holds_only_where_every_value_makes_it_hold() {
        for text in [
            "x.Group != \"approvers\"",
            "!(x.Group == \"approvers\")",
            "!x.Group.starts_with(\"appr\")",
            "!matches!(x.Group, \"approvers\")",
            "x.Group.is_none()",
        ] {
            assert!(matches!(truth(text), Truth::False(_)), "{text}");
        }
        assert!(truth("x.Group != \"auditors\"").holds());
        assert!(truth("!(x.Group == \"auditors\")").holds());
    }

    #[test]
    fn a_value_that_cannot_be_read_is_unknown_unless_another_decides() {
        assert!(matches!(truth("x.Group > 9"), Truth::Unknown(_)));
        assert!(matches!(truth("!(x.Group > 9)"), Truth::Unknown(_)));
        assert!(matches!(truth("x.Absent == \"x\""), Truth::Unknown(_)));
    }
}
