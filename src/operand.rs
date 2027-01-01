//! What a condition compares: a name, a literal, or a value computed from
//! them, and its one canonical spelling.
//!
//! Precedence is Rust's, loosest first: `+` and `-`, then `*` and `/`, then
//! `as`, then a unary minus, then a method. Each binary operator groups to
//! the left, so the printer puts parentheses around a right operand of the
//! same precedence and nowhere else: `a - (b - c)` keeps them, `(a - b) - c`
//! is `a - b - c`.

use std::fmt::{self, Write as _};

use super::lexer::Quoted;
use super::name::Name;
use super::value::Value;

/// A value in an expression, parsed once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// A name another reader answers: `message.Amount`,
    /// `stream.http.header["x-channel"]`.
    Name(Name),
    /// A literal, of the kind its spelling says.
    Literal(Value),
    /// `-x`, over a number.
    Negate(Box<Self>),
    /// `left <operator> right`.
    Binary {
        left: Box<Self>,
        operator: Operator,
        right: Box<Self>,
    },
    /// `format!("{}-{}", a, b)`: the text before, between and after the
    /// values, one piece more than there are values.
    Format {
        pieces: Vec<String>,
        values: Vec<Self>,
    },
    /// `value.or(other)`: the first of two that has a value.
    Or { value: Box<Self>, other: Box<Self> },
    /// `value.unwrap_or(other)`: the value, or `other` where there is none.
    UnwrapOr { value: Box<Self>, other: Box<Self> },
    /// `value as f64`: a number as the other kind of number.
    Cast { value: Box<Self>, to: Type },
    /// `value.parse::<f64>()`: text read as a kind.
    Parse { value: Box<Self>, to: Type },
}

/// The binary operators over numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Add,
    Subtract,
    Multiply,
    /// `/`; over two integers, rounding toward zero.
    Divide,
}

impl Operator {
    /// How the operator is written.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
        }
    }

    /// How tightly it binds: higher binds tighter.
    const fn precedence(self) -> u8 {
        match self {
            Self::Add | Self::Subtract => 1,
            Self::Multiply | Self::Divide => 2,
        }
    }
}

/// The kinds `as` and `.parse` name, by Rust's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// `i64`, a whole number.
    Integer,
    /// `f64`, a decimal.
    Decimal,
    /// `bool`, a truth.
    Boolean,
}

impl Type {
    pub(crate) const ALL: [Self; 3] = [Self::Integer, Self::Decimal, Self::Boolean];

    /// How the kind is written.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Integer => "i64",
            Self::Decimal => "f64",
            Self::Boolean => "bool",
        }
    }
}

const CAST: u8 = 3;
/// The precedence of a unary minus, and of what needs no parentheses at all.
const UNARY: u8 = 4;
pub(crate) const PRIMARY: u8 = 5;

impl Operand {
    /// Every name this operand reads, in the order written.
    pub(crate) fn collect_names<'a>(&'a self, into: &mut Vec<&'a Name>) {
        match self {
            Self::Name(name) => into.push(name),
            Self::Literal(_) => {}
            Self::Negate(value) | Self::Cast { value, .. } | Self::Parse { value, .. } => {
                value.collect_names(into);
            }
            Self::Binary { left, right, .. } => {
                left.collect_names(into);
                right.collect_names(into);
            }
            Self::Or { value, other } | Self::UnwrapOr { value, other } => {
                value.collect_names(into);
                other.collect_names(into);
            }
            Self::Format { values, .. } => {
                for value in values {
                    value.collect_names(into);
                }
            }
        }
    }

    /// Whether it reads any name.
    pub(crate) fn reads(&self) -> bool {
        let mut names = Vec::new();
        self.collect_names(&mut names);
        !names.is_empty()
    }

    const fn precedence(&self) -> u8 {
        match self {
            Self::Binary { operator, .. } => operator.precedence(),
            Self::Cast { .. } => CAST,
            Self::Negate(_) => UNARY,
            Self::Literal(Value::Integer(number)) if *number < 0 => UNARY,
            Self::Literal(Value::Decimal(number)) if number.get().is_sign_negative() => UNARY,
            _ => PRIMARY,
        }
    }

    /// Written at a place that needs at least `wanted` precedence.
    pub(crate) fn at(&self, wanted: u8) -> impl fmt::Display {
        fmt::from_fn(move |f| {
            if self.precedence() < wanted {
                write!(f, "({self})")
            } else {
                write!(f, "{self}")
            }
        })
    }
}

/// The canonical spelling: one space around a binary operator, parentheses
/// only where precedence needs them.
impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => write!(f, "{name}"),
            Self::Literal(value) => write!(f, "{value}"),
            // A minus directly before digits is the literal's own sign.
            Self::Negate(value) if matches!(**value, Self::Literal(_)) => write!(f, "-({value})"),
            Self::Negate(value) => write!(f, "-{}", value.at(PRIMARY)),
            Self::Binary {
                left,
                operator,
                right,
            } => write!(
                f,
                "{} {} {}",
                left.at(operator.precedence()),
                operator.spelling(),
                right.at(operator.precedence() + 1)
            ),
            Self::Format { pieces, values } => {
                let mut template = String::new();
                for (index, piece) in pieces.iter().enumerate() {
                    if index > 0 {
                        template.push_str("{}");
                    }
                    for character in piece.chars() {
                        template.push(character);
                        if matches!(character, '{' | '}') {
                            template.push(character);
                        }
                    }
                }
                write!(f, "format!({}", Quoted(&template))?;
                for value in values {
                    write!(f, ", {value}")?;
                }
                f.write_char(')')
            }
            Self::Or { value, other } => write!(f, "{}.or({other})", value.at(PRIMARY)),
            Self::UnwrapOr { value, other } => {
                write!(f, "{}.unwrap_or({other})", value.at(PRIMARY))
            }
            Self::Cast { value, to } => write!(f, "{} as {}", value.at(CAST), to.spelling()),
            Self::Parse { value, to } => {
                write!(f, "{}.parse::<{}>()", value.at(PRIMARY), to.spelling())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Operand {
        Operand::Name(Name::of("message", text))
    }

    fn integer(number: i64) -> Operand {
        Operand::Literal(Value::Integer(number))
    }

    fn binary(left: Operand, operator: Operator, right: Operand) -> Operand {
        Operand::Binary {
            left: Box::new(left),
            operator,
            right: Box::new(right),
        }
    }

    #[test]
    fn parentheses_stand_only_where_precedence_needs_them() {
        let a = || name("a");
        let b = || name("b");
        let c = || name("c");
        let subtract = Operator::Subtract;
        let left = binary(binary(a(), subtract, b()), subtract, c());
        assert_eq!(left.to_string(), "message.a - message.b - message.c");
        let right = binary(a(), subtract, binary(b(), subtract, c()));
        assert_eq!(right.to_string(), "message.a - (message.b - message.c)");
        let sum = || Box::new(binary(a(), Operator::Add, b()));
        let mixed = binary(*sum(), Operator::Multiply, c());
        assert_eq!(mixed.to_string(), "(message.a + message.b) * message.c");
        assert_eq!(
            Operand::Negate(sum()).to_string(),
            "-(message.a + message.b)"
        );
        let cast = |value| Operand::Cast {
            value,
            to: Type::Decimal,
        };
        assert_eq!(cast(sum()).to_string(), "(message.a + message.b) as f64");
        assert_eq!(
            binary(cast(Box::new(a())), Operator::Multiply, b()).to_string(),
            "message.a as f64 * message.b"
        );
        assert_eq!(
            binary(a(), subtract, integer(-5)).to_string(),
            "message.a - -5"
        );
        assert_eq!(
            Operand::Negate(Box::new(integer(5))).to_string(),
            "-(5)",
            "-5 is the literal"
        );
        let other = Operand::UnwrapOr {
            value: Box::new(Operand::Or {
                value: Box::new(a()),
                other: Box::new(b()),
            }),
            other: Box::new(Operand::Literal(Value::Text("x".into()))),
        };
        assert_eq!(
            other.to_string(),
            "message.a.or(message.b).unwrap_or(\"x\")"
        );
    }

    #[test]
    fn names_are_gathered_in_the_order_written() {
        let operand = Operand::Format {
            pieces: vec!["{".into(), "-".into(), String::new()],
            values: vec![
                binary(name("b"), Operator::Add, name("a")),
                Operand::Negate(Box::new(name("c"))),
            ],
        };
        assert_eq!(
            operand.to_string(),
            "format!(\"{{{}-{}\", message.b + message.a, -message.c)"
        );
        let mut names = Vec::new();
        operand.collect_names(&mut names);
        let names: Vec<&str> = names.into_iter().map(Name::text).collect();
        assert_eq!(names, ["message.b", "message.a", "message.c"]);
    }
}
