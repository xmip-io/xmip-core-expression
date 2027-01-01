//! The kinds an expression's parts are, checked once when it is compiled —
//! so a comparison of a number with text, or arithmetic on text, is refused
//! when the configuration loads, not when a Message arrives (ADR-0066
//! clause 1).
//!
//! A name has no kind of its own: what it reads is text off the wire, and it
//! takes the kind of what it meets — the literal it is compared with, the
//! arithmetic it is part of. Two names are equal as text, and have no order
//! until one says its kind: as text, 9 comes after 10. Only parts whose kind is
//! known can disagree, and an integer and a decimal disagree as they do in
//! Rust.

use contract::ContractError;

use super::condition::Condition;
use super::lexer::error;
use super::operand::{Operand, Type};
use super::value::Value;

/// What a part of an expression is known to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Integer,
    Decimal,
    /// Arithmetic over names alone: whichever number they read as.
    Number,
    Boolean,
    /// A name, or what is made of names alone: read as whatever it meets.
    Unknown,
}

impl Kind {
    const fn of(value: &Value) -> Self {
        match value {
            Value::Text(_) => Self::Text,
            Value::Integer(_) => Self::Integer,
            Value::Decimal(_) => Self::Decimal,
            Value::Boolean(_) => Self::Boolean,
        }
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "an integer",
            Self::Decimal => "a decimal",
            Self::Number => "a number",
            Self::Boolean => "a boolean",
            Self::Unknown => "a name",
        }
    }

    /// The kind two parts share, when they can meet.
    fn meet(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Unknown, known)
            | (known, Self::Unknown)
            | (Self::Number, known @ (Self::Integer | Self::Decimal))
            | (known @ (Self::Integer | Self::Decimal), Self::Number) => Some(known),
            (left, right) if left == right => Some(left),
            _ => None,
        }
    }
}

/// Check every part of `condition` against what meets it.
///
/// # Errors
/// Two parts whose kinds cannot meet, arithmetic on what is no number, a
/// question of text asked of what is none, an order asked of booleans or of
/// names alone, or a comparison that reads nothing — each said with the part
/// it is about.
pub(crate) fn check(condition: &Condition) -> Result<(), ContractError> {
    match condition {
        Condition::All(parts) | Condition::Any(parts) => parts.iter().try_for_each(check),
        Condition::Not(inner) => check(inner),
        Condition::Compare {
            left,
            comparison,
            right,
        } => {
            let kind = meet(condition, kind(left)?, kind(right)?)?;
            if comparison.orders() && kind == Kind::Boolean {
                return Err(error(format!("{condition}: a boolean has no order")));
            }
            if comparison.orders() && kind == Kind::Unknown {
                return Err(error(format!(
                    "{condition}: nothing says whether numbers or text are put in order; write \
                     {right} as f64 for numbers, or format!(\"{{}}\", {right}) for text"
                )));
            }
            read(condition, &[left, right])
        }
        Condition::Holds { value, part, .. } => {
            textual(condition, kind(value)?)?;
            textual(condition, kind(part)?)?;
            read(condition, &[value])
        }
        Condition::Matches { value, list } => {
            let mut shared = kind(value)?;
            for item in list {
                shared = meet(condition, shared, Kind::of(item))?;
            }
            read(condition, &[value])
        }
        Condition::Present { value, .. } => {
            kind(value)?;
            read(condition, &[value])
        }
    }
}

/// Refuse a condition none of whose `operands` reads a name: it says the
/// same of every Message, so it is a slip, a name in quotes among them.
fn read(condition: &Condition, operands: &[&Operand]) -> Result<(), ContractError> {
    if operands.iter().any(|operand| operand.reads()) {
        return Ok(());
    }
    Err(error(format!(
        "{condition} reads nothing, so it says the same of every Message; true and false say that"
    )))
}

/// Check every part of `operand`, a value on its own ([`super::Computed`]).
///
/// # Errors
/// As [`check`], for the parts of a value.
pub(crate) fn value(operand: &Operand) -> Result<(), ContractError> {
    kind(operand).map(|_| ())
}

fn meet(part: &impl std::fmt::Display, left: Kind, right: Kind) -> Result<Kind, ContractError> {
    left.meet(right).ok_or_else(|| {
        let numbers = [left, right]
            .iter()
            .all(|kind| matches!(kind, Kind::Integer | Kind::Decimal));
        let say = if numbers {
            "; write 1.0 for 1, or `as f64` after the integer"
        } else {
            ""
        };
        error(format!(
            "{part}: {} meets {}{say}",
            left.word(),
            right.word()
        ))
    })
}

fn textual(part: &Condition, kind: Kind) -> Result<(), ContractError> {
    match kind {
        Kind::Text | Kind::Unknown => Ok(()),
        other => Err(error(format!(
            "{part}: {} reads text, not {}",
            part.operator().unwrap_or_default(),
            other.word()
        ))),
    }
}

fn kind(operand: &Operand) -> Result<Kind, ContractError> {
    match operand {
        Operand::Name(_) => Ok(Kind::Unknown),
        Operand::Literal(value) => Ok(Kind::of(value)),
        Operand::Negate(inner) => number(operand, kind(inner)?),
        Operand::Binary { left, right, .. } => {
            let left = number(operand, kind(left)?)?;
            let right = number(operand, kind(right)?)?;
            meet(operand, left, right)
        }
        Operand::Format { values, .. } => {
            values.iter().try_for_each(value)?;
            Ok(Kind::Text)
        }
        Operand::Or { value, other } | Operand::UnwrapOr { value, other } => {
            meet(operand, kind(value)?, kind(other)?)
        }
        Operand::Cast { value, to } => match (number(operand, kind(value)?)?, to) {
            (_, Type::Integer) => Ok(Kind::Integer),
            (_, Type::Decimal) => Ok(Kind::Decimal),
            (_, Type::Boolean) => Err(error(format!("{operand}: a number is no boolean"))),
        },
        Operand::Parse { value, to } => match kind(value)? {
            Kind::Text | Kind::Unknown => Ok(match to {
                Type::Integer => Kind::Integer,
                Type::Decimal => Kind::Decimal,
                Type::Boolean => Kind::Boolean,
            }),
            other => Err(error(format!(
                "{operand}: parse reads text, not {}",
                other.word()
            ))),
        },
    }
}

/// `kind` as a number, where it is one or a name that may read as one.
fn number(part: &Operand, kind: Kind) -> Result<Kind, ContractError> {
    match kind {
        Kind::Integer | Kind::Decimal | Kind::Number => Ok(kind),
        Kind::Unknown => Ok(Kind::Number),
        other => Err(error(format!(
            "{part}: arithmetic is over numbers, not {}",
            other.word()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser;

    #[expect(
        clippy::unwrap_in_result,
        reason = "a condition that does not parse fails the test; the Result is the check's"
    )]
    fn checked(text: &str) -> Result<(), String> {
        let condition = parser::condition(text).expect("the condition should parse");
        check(&condition).map_err(|refused| refused.message)
    }

    #[test]
    fn a_name_takes_the_kind_of_what_it_meets() {
        for sound in [
            "x.Amount > 1000",
            "x.Amount > 1000.5",
            "x.Urgent == true",
            "x.MessageType == \"Order\"",
            "x.A == x.B",
            "x.A > x.B as f64",
            "x.From < format!(\"{}\", x.To)",
            "x.Amount + 1 > x.Limit",
            "x.A * x.B > 1.5 && x.A * x.B > 1",
            "x.Lines as f64 * 1.25 > 10.0",
            "x.Total.parse::<f64>() as i64 == 10",
            "format!(\"{}-{}\", x.Id, 1) == \"x-1\"",
            "x.A.or(x.B).unwrap_or(\"none\") == \"none\"",
            "matches!(x.Region, \"EU\" | \"US\")",
            "x.Customer.starts_with(\"EU\") && x.Note.is_some()",
            "x.Customer.ends_with(x.Suffix)",
            "-x.Amount < 0",
            "true",
        ] {
            assert_eq!(checked(sound), Ok(()), "{sound}");
        }
    }

    #[test]
    fn parts_that_cannot_meet_are_refused_with_the_part() {
        for (text, says) in [
            ("1 == \"x\"", "1 == \"x\": an integer meets text"),
            ("x.A + \"x\" > 1", "arithmetic is over numbers, not text"),
            ("-\"x\" == x.A", "arithmetic"),
            ("x.A > 1 + 1.5", "an integer meets a decimal; write 1.0"),
            ("x.Urgent > true", "no order"),
            ("x.A > x.B", "write x.B as f64 for numbers"),
            ("x.A.or(x.B) <= x.C", "nothing says whether numbers or text"),
            (
                "x.A.starts_with(1)",
                "starts_with reads text, not an integer",
            ),
            (
                "(x.A + 1).contains(\"1\")",
                "contains reads text, not an integer",
            ),
            ("matches!(x.A, \"x\" | 1)", "text meets an integer"),
            ("x.A.unwrap_or(1) == \"x\"", "an integer meets text"),
            ("x.A as bool == true", "a number is no boolean"),
            ("(x.A + 1).parse::<f64>() == 1.0", "parse reads text"),
            (
                "x.a == 1 && (x.b == \"x\" || x.c + 2 == true)",
                "meets a boolean",
            ),
        ] {
            let refused = checked(text).expect_err("parts that cannot meet should be refused");
            assert!(refused.contains(says), "{text}: {refused}");
        }
    }

    #[test]
    fn a_comparison_that_reads_nothing_is_refused() {
        for text in [
            "1 == 1",
            "\"content:edi:UNH/2/1\" == \"ORDERS\"",
            "matches!(1, 1 | 2)",
            "\"x\".is_some()",
        ] {
            let refused = checked(text).expect_err("a constant comparison should be refused");
            assert!(refused.contains("reads nothing"), "{text}: {refused}");
        }
    }
}
