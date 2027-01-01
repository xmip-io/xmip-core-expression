//! What an expression decides: conditions over operands, gathered by `&&`
//! and `||`, with `!` before any of them, and its one canonical spelling.
//!
//! A condition is exactly what a designer's row or group holds (ADR-0066
//! clause 3): a comparison, a question of text, `matches!` or `.is_some()`
//! is a row; `&&` and `||` are groups, kept as written, so
//! `a && (b && c)` is a group inside a group and prints back the same way.

use std::fmt;

use super::name::Name;
use super::operand::{Operand, PRIMARY};
use super::value::Value;

/// A condition, parsed once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    /// Every part holds. Empty, it is `true`: everything.
    All(Vec<Self>),
    /// At least one part holds. Empty, it is `false`: nothing.
    Any(Vec<Self>),
    Not(Box<Self>),
    /// `left <comparison> right`.
    Compare {
        left: Operand,
        comparison: Comparison,
        right: Operand,
    },
    /// `value.starts_with(part)` and its two like: every character of
    /// `part` is itself.
    Holds {
        value: Operand,
        place: Place,
        part: Operand,
    },
    /// `matches!(value, "SE" | "NO")`: it is one of these.
    Matches {
        value: Operand,
        list: Vec<Value>,
    },
    /// `value.is_some()`, or `value.is_none()` where `some` is false.
    Present {
        value: Operand,
        some: bool,
    },
}

/// The six comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Comparison {
    /// Every comparison, in the order a designer offers them.
    pub const ALL: [Self; 6] = [
        Self::Equal,
        Self::NotEqual,
        Self::Less,
        Self::LessOrEqual,
        Self::Greater,
        Self::GreaterOrEqual,
    ];

    /// How the comparison is written.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::LessOrEqual => "<=",
            Self::Greater => ">",
            Self::GreaterOrEqual => ">=",
        }
    }

    /// Whether it asks for an order, which a boolean does not have.
    #[must_use]
    pub const fn orders(self) -> bool {
        !matches!(self, Self::Equal | Self::NotEqual)
    }
}

/// Where in a text another is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Start,
    End,
    Anywhere,
}

impl Place {
    /// Every place, in the order a designer offers them.
    pub const ALL: [Self; 3] = [Self::Start, Self::End, Self::Anywhere];

    /// The method that asks there.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Start => "starts_with",
            Self::End => "ends_with",
            Self::Anywhere => "contains",
        }
    }

    pub(crate) fn finds(self, text: &str, part: &str) -> bool {
        match self {
            Self::Start => text.starts_with(part),
            Self::End => text.ends_with(part),
            Self::Anywhere => text.contains(part),
        }
    }
}

/// The words a row's operator is, in the order a designer offers them: the
/// six comparisons, the three questions of text, `matches!`, `is_some` and
/// `is_none`.
pub const OPERATORS: [&str; 12] = [
    "==",
    "!=",
    "<",
    "<=",
    ">",
    ">=",
    "starts_with",
    "ends_with",
    "contains",
    MATCHES,
    IS_SOME,
    IS_NONE,
];

pub(crate) const MATCHES: &str = "matches!";
pub(crate) const IS_SOME: &str = "is_some";
pub(crate) const IS_NONE: &str = "is_none";

impl Condition {
    /// Everything: an empty `&&`, written `true`.
    #[must_use]
    pub const fn everything() -> Self {
        Self::All(Vec::new())
    }

    /// `value` begins with `prefix`, every character of it as itself.
    #[must_use]
    pub fn starts_with(value: Operand, prefix: &str) -> Self {
        Self::Holds {
            value,
            place: Place::Start,
            part: Operand::Literal(Value::Text(prefix.to_string())),
        }
    }

    /// The word of [`OPERATORS`] this condition is a row of; `None` for a
    /// group and for `!`.
    #[must_use]
    pub const fn operator(&self) -> Option<&'static str> {
        Some(match self {
            Self::Compare { comparison, .. } => comparison.spelling(),
            Self::Holds { place, .. } => place.spelling(),
            Self::Matches { .. } => MATCHES,
            Self::Present { some: true, .. } => IS_SOME,
            Self::Present { some: false, .. } => IS_NONE,
            Self::All(_) | Self::Any(_) | Self::Not(_) => return None,
        })
    }

    /// Every name this condition reads, each once, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<&Name> {
        let mut found = Vec::new();
        self.collect_names(&mut found);
        found.sort_unstable();
        found.dedup();
        found
    }

    fn collect_names<'a>(&'a self, into: &mut Vec<&'a Name>) {
        match self {
            Self::All(parts) | Self::Any(parts) => {
                for part in parts {
                    part.collect_names(into);
                }
            }
            Self::Not(inner) => inner.collect_names(into),
            Self::Compare { left, right, .. } => {
                left.collect_names(into);
                right.collect_names(into);
            }
            Self::Holds { value, part, .. } => {
                value.collect_names(into);
                part.collect_names(into);
            }
            Self::Matches { value, .. } | Self::Present { value, .. } => value.collect_names(into),
        }
    }

    /// Written as a part of a group: a group with more than one part in
    /// parentheses, so a group inside a group stays one.
    fn part(&self) -> impl fmt::Display {
        fmt::from_fn(move |f| match self {
            Self::All(parts) | Self::Any(parts) if parts.len() > 1 => write!(f, "({self})"),
            _ => write!(f, "{self}"),
        })
    }

    /// Written after `!`, which takes no more than what follows it directly.
    fn negated(&self) -> impl fmt::Display {
        fmt::from_fn(move |f| match self {
            Self::All(parts) | Self::Any(parts) => match parts.as_slice() {
                [] => write!(f, "{self}"),
                [only] => write!(f, "{}", only.negated()),
                _ => write!(f, "({self})"),
            },
            Self::Compare { .. } => write!(f, "({self})"),
            _ => write!(f, "{self}"),
        })
    }
}

/// The canonical spelling: one space around an operator, parentheses around
/// a group inside a group and nowhere else.
impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::All(parts) if parts.is_empty() => f.write_str("true"),
            Self::Any(parts) if parts.is_empty() => f.write_str("false"),
            Self::All(parts) | Self::Any(parts) => {
                let join = if matches!(self, Self::All(_)) {
                    " && "
                } else {
                    " || "
                };
                for (index, part) in parts.iter().enumerate() {
                    if index > 0 {
                        f.write_str(join)?;
                    }
                    if parts.len() == 1 {
                        write!(f, "{part}")?;
                    } else {
                        write!(f, "{}", part.part())?;
                    }
                }
                Ok(())
            }
            Self::Not(inner) => write!(f, "!{}", inner.negated()),
            // Rust reads `x as f64 < y` as the opening of a type's
            // parameters, so a cast there stands in parentheses.
            Self::Compare {
                left: left @ Operand::Cast { .. },
                comparison: comparison @ (Comparison::Less | Comparison::LessOrEqual),
                right,
            } => write!(f, "({left}) {} {right}", comparison.spelling()),
            Self::Compare {
                left,
                comparison,
                right,
            } => write!(f, "{left} {} {right}", comparison.spelling()),
            Self::Holds { value, place, part } => {
                write!(f, "{}.{}({part})", value.at(PRIMARY), place.spelling())
            }
            Self::Matches { value, list } => {
                write!(f, "{MATCHES}({value}, {})", Alternatives(list))
            }
            Self::Present { value, .. } => write!(
                f,
                "{}.{}()",
                value.at(PRIMARY),
                self.operator().unwrap_or(IS_SOME)
            ),
        }
    }
}

/// Literals written as a pattern's alternatives, ` | ` between them.
#[derive(Clone, Copy, Debug)]
pub struct Alternatives<'a>(pub &'a [Value]);

impl fmt::Display for Alternatives<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, value) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(" | ")?;
            }
            write!(f, "{value}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operand::Type;

    fn name(text: &str) -> Operand {
        Operand::Name(Name::of("message", text))
    }

    fn equals(text: &str, number: i64) -> Condition {
        Condition::Compare {
            left: name(text),
            comparison: Comparison::Equal,
            right: Operand::Literal(Value::Integer(number)),
        }
    }

    #[test]
    fn a_group_inside_a_group_keeps_its_parentheses() {
        let filter = Condition::All(vec![
            equals("a", 1),
            Condition::Any(vec![equals("b", 2), equals("c", 3)]),
            Condition::All(vec![equals("d", 4), equals("e", 5)]),
            Condition::Not(Box::new(Condition::All(vec![
                equals("f", 6),
                equals("g", 7),
            ]))),
            Condition::Not(Box::new(Condition::All(vec![equals("h", 8)]))),
            Condition::everything(),
        ]);
        assert_eq!(
            filter.to_string().replace("message.", ""),
            "a == 1 && (b == 2 || c == 3) && (d == 4 && e == 5) && !(f == 6 && g == 7) \
             && !(h == 8) && true"
        );
        assert_eq!(Condition::Any(Vec::new()).to_string(), "false");
        assert_eq!(
            Condition::All(vec![equals("a", 1)]).to_string(),
            "message.a == 1"
        );
    }

    #[test]
    fn every_row_prints_as_its_operator() {
        let text = |t: &str| Value::Text(t.into());
        let rows = [
            Condition::starts_with(name("Region"), "E_1%"),
            Condition::Not(Box::new(Condition::Matches {
                value: name("Region"),
                list: vec![text("EU"), text("US")],
            })),
            Condition::Present {
                value: name("Region"),
                some: true,
            },
            Condition::Not(Box::new(Condition::Present {
                value: name("Region"),
                some: false,
            })),
            Condition::Compare {
                left: Operand::Cast {
                    value: Box::new(name("Amount")),
                    to: Type::Decimal,
                },
                comparison: Comparison::Less,
                right: name("Limit"),
            },
        ];
        let printed: Vec<String> = rows.iter().map(ToString::to_string).collect();
        assert_eq!(
            printed,
            [
                "message.Region.starts_with(\"E_1%\")",
                "!matches!(message.Region, \"EU\" | \"US\")",
                "message.Region.is_some()",
                "!message.Region.is_none()",
                "(message.Amount as f64) < message.Limit",
            ]
        );
        assert_eq!(rows[0].operator(), Some("starts_with"));
        assert_eq!(rows[1].operator(), None);
        assert_eq!(rows[2].operator(), Some("is_some"));
        for (operator, comparison) in OPERATORS.iter().zip(Comparison::ALL) {
            assert_eq!(*operator, comparison.spelling());
        }
        for (operator, place) in OPERATORS[6..].iter().zip(Place::ALL) {
            assert_eq!(*operator, place.spelling());
        }
    }

    #[test]
    fn names_are_each_read_once_and_sorted() {
        let filter = Condition::Any(vec![equals("b", 1), equals("a", 2), equals("b", 3)]);
        let names: Vec<&str> = filter.names().into_iter().map(Name::text).collect();
        assert_eq!(names, ["message.a", "message.b"]);
    }
}
