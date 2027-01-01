//! An operand read against one set of names: the value it has, or the
//! reason it has none.
//!
//! A value that is not there is *unknown*, a third truth, and carries its
//! reason — "nothing promoted message.Region", "message.Amount is "about
//! ten", which is not a number" — so a condition over it neither holds nor
//! silently fails. What a name reads is text; it is read as the kind of what
//! it meets, here and only here (see [`super::value`]). Text with a point or
//! an exponent, met by an integer, is compared as the decimal it is.

use std::borrow::Cow;
use std::cmp::Ordering;

use super::Names;
use super::lexer::Quoted;
use super::operand::{Operand, Operator, Type};
use super::value::{Decimal, Value, boolean};

/// The reason an operand has no value.
pub(crate) type Unknown = String;

/// What an operand read.
#[derive(Clone, Debug)]
pub(crate) enum Reading<'a> {
    /// A name's text, not yet read as any kind; the name says whose.
    Raw {
        name: &'a str,
        text: &'a str,
    },
    Text(Cow<'a, str>),
    Number(Number),
    Boolean(bool),
}

/// A number, whole or decimal.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Number {
    Integer(i64),
    Decimal(Decimal),
}

/// Two readings settled on one kind, for a comparison.
pub(crate) enum Settled<'a> {
    Text(Cow<'a, str>, Cow<'a, str>),
    Number(Number, Number),
    Boolean(bool, bool),
}

/// Read `operand`, borrowing what it can from the expression and the names.
pub(crate) fn read<'a>(operand: &'a Operand, names: &'a dyn Names) -> Result<Reading<'a>, Unknown> {
    match operand {
        Operand::Name(name) => names
            .value(name)
            .map(|text| Reading::Raw {
                name: name.text(),
                text,
            })
            .ok_or_else(|| names.absent(name)),
        Operand::Literal(value) => Ok(Reading::of(value)),
        Operand::Negate(inner) => match read(inner, names)?.number()? {
            Number::Integer(number) => number.checked_neg().map(Number::Integer),
            Number::Decimal(number) => Decimal::new(-number.get()).map(Number::Decimal),
        }
        .map(Reading::Number)
        .ok_or_else(|| format!("{operand} overflows")),
        Operand::Binary {
            left,
            operator,
            right,
        } => arithmetic(
            operand,
            *operator,
            read(left, names)?.number()?,
            read(right, names)?.number()?,
        ),
        Operand::Format { pieces, values } => {
            let mut pieces = pieces.iter();
            let mut text = pieces.next().cloned().unwrap_or_default();
            for (value, after) in values.iter().zip(pieces) {
                text.push_str(&read(value, names)?.into_text());
                text.push_str(after);
            }
            Ok(Reading::Text(Cow::Owned(text)))
        }
        Operand::Or { value, other } | Operand::UnwrapOr { value, other } => read(value, names)
            .or_else(|missing| {
                read(other, names).map_err(|other| format!("{missing}; and {other}"))
            }),
        Operand::Cast { value, to } => {
            let number = read(value, names)?.number()?;
            Ok(Reading::Number(match (number, to) {
                (Number::Decimal(decimal), Type::Integer) => Number::Integer(whole(decimal)),
                (number, Type::Decimal) => Number::Decimal(number.decimal()),
                (number, _) => number,
            }))
        }
        Operand::Parse { value, to } => parsed(operand, &read(value, names)?.text(), *to),
    }
}

/// `text`, what `operand` parses, read as `to`.
fn parsed<'a>(operand: &Operand, text: &str, to: Type) -> Result<Reading<'a>, Unknown> {
    let read = match to {
        Type::Integer => text
            .trim()
            .parse()
            .ok()
            .map(Number::Integer)
            .map(Reading::Number),
        Type::Decimal => Decimal::read(text)
            .map(Number::Decimal)
            .map(Reading::Number),
        Type::Boolean => boolean(text).map(Reading::Boolean),
    };
    read.ok_or_else(|| {
        let kind = to.spelling();
        format!("{operand} reads {}, which is not {kind}", Quoted(text))
    })
}

fn arithmetic<'a>(
    operand: &Operand,
    operator: Operator,
    left: Number,
    right: Number,
) -> Result<Reading<'a>, Unknown> {
    let result = if let (Number::Integer(left), Number::Integer(right)) = (left, right) {
        match operator {
            Operator::Add => left.checked_add(right),
            Operator::Subtract => left.checked_sub(right),
            Operator::Multiply => left.checked_mul(right),
            Operator::Divide if right == 0 => return Err(format!("{operand} divides by zero")),
            Operator::Divide => left.checked_div(right),
        }
        .map(Number::Integer)
    } else {
        let (left, right) = (left.decimal().get(), right.decimal().get());
        Decimal::new(match operator {
            Operator::Add => left + right,
            Operator::Subtract => left - right,
            Operator::Multiply => left * right,
            Operator::Divide if right == 0.0 => return Err(format!("{operand} divides by zero")),
            Operator::Divide => left / right,
        })
        .map(Number::Decimal)
    };
    result
        .map(Reading::Number)
        .ok_or_else(|| format!("{operand} overflows"))
}

/// `decimal` as an `i64`, its part after the point left out, as Rust's `as`
/// does it: one past the integers is the last of them.
#[expect(
    clippy::cast_possible_truncation,
    reason = "what the expression's own `as i64` asks for"
)]
const fn whole(decimal: Decimal) -> i64 {
    decimal.get() as i64
}

impl Number {
    /// `text` as the number it is written as: whole, or with a point or an
    /// exponent a decimal. Digits past the integers are no number here,
    /// since an `f64` would read two of them as one.
    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Ok(number) = text.parse() {
            return Some(Self::Integer(number));
        }
        text.contains(['.', 'e', 'E'])
            .then(|| Decimal::read(text))?
            .map(Self::Decimal)
    }

    /// The number as a decimal, as Rust's `as f64` gives it.
    #[expect(
        clippy::cast_precision_loss,
        reason = "an integer past 2^53 is the nearest f64, as Rust's `as f64` has it"
    )]
    fn decimal(self) -> Decimal {
        match self {
            // Every i64 has a finite f64 nearest it.
            Self::Integer(number) => Decimal::new(number as f64).unwrap_or(Decimal::ZERO),
            Self::Decimal(number) => number,
        }
    }

    /// Two numbers in order: whole ones as they are, else as decimals.
    fn order(self, other: Self) -> Ordering {
        if let (Self::Integer(left), Self::Integer(right)) = (self, other) {
            return left.cmp(&right);
        }
        // Neither is ever what is no number, so they have an order.
        let (left, right) = (self.decimal().get(), other.decimal().get());
        left.partial_cmp(&right).unwrap_or(Ordering::Equal)
    }

    fn show(self) -> String {
        match self {
            Self::Integer(number) => number.to_string(),
            Self::Decimal(number) => number.to_string(),
        }
    }
}

impl<'a> Reading<'a> {
    /// What a literal reads.
    pub(crate) fn of(value: &'a Value) -> Self {
        match value {
            Value::Text(text) => Self::Text(Cow::Borrowed(text)),
            Value::Integer(number) => Self::Number(Number::Integer(*number)),
            Value::Decimal(number) => Self::Number(Number::Decimal(*number)),
            Value::Boolean(flag) => Self::Boolean(*flag),
        }
    }

    /// Read as a number; a name's text that is not one is unknown, said.
    fn number(&self) -> Result<Number, Unknown> {
        match self {
            Self::Number(number) => Ok(*number),
            Self::Raw { name, text } => Number::read(text)
                .ok_or_else(|| format!("{name} is {}, which is not a number", Quoted(text))),
            other => Err(format!("{} is not a number", other.show())),
        }
    }

    fn boolean(&self) -> Result<bool, Unknown> {
        match self {
            Self::Boolean(flag) => Ok(*flag),
            Self::Raw { name, text } => boolean(text)
                .ok_or_else(|| format!("{name} is {}, which is not true or false", Quoted(text))),
            other => Err(format!("{} is not true or false", other.show())),
        }
    }

    /// Read as text: a name's as it is, a number and a truth as Rust's `{}`
    /// writes them.
    pub(crate) fn text(&self) -> Cow<'a, str> {
        match self {
            Self::Raw { text, .. } => Cow::Borrowed(text),
            Self::Text(text) => text.clone(),
            Self::Number(Number::Integer(number)) => Cow::Owned(number.to_string()),
            Self::Number(Number::Decimal(number)) => Cow::Owned(number.get().to_string()),
            Self::Boolean(flag) => Cow::Owned(flag.to_string()),
        }
    }

    /// Read as text, as [`Self::text`] does, the reading given up: text it
    /// already owns is moved, never copied.
    pub(crate) fn into_text(self) -> Cow<'a, str> {
        match self {
            Self::Text(text) => text,
            other => other.text(),
        }
    }

    /// The value itself, a name's as the text it is.
    pub(crate) fn value(self) -> Value {
        match self {
            Self::Number(Number::Integer(number)) => Value::Integer(number),
            Self::Number(Number::Decimal(number)) => Value::Decimal(number),
            Self::Boolean(flag) => Value::Boolean(flag),
            text => Value::Text(text.into_text().into_owned()),
        }
    }

    /// As an explanation shows it: text quoted, the rest as written.
    pub(crate) fn show(&self) -> String {
        match self {
            Self::Raw { text, .. } => Quoted(text).to_string(),
            Self::Text(text) => Quoted(text).to_string(),
            Self::Number(number) => number.show(),
            Self::Boolean(flag) => flag.to_string(),
        }
    }

    /// This and `other` read as one kind: a name's text as the kind of what
    /// it meets, two names' as text.
    pub(crate) fn settle(self, other: Self) -> Result<Settled<'a>, Unknown> {
        use Reading::{Boolean, Number, Raw, Text};
        Ok(match (self, other) {
            (left @ (Raw { .. } | Text(_)), right @ (Raw { .. } | Text(_))) => {
                Settled::Text(left.into_text(), right.into_text())
            }
            (left @ (Raw { .. } | Number(_)), right @ (Raw { .. } | Number(_))) => {
                Settled::Number(left.number()?, right.number()?)
            }
            (left @ (Raw { .. } | Boolean(_)), right @ (Raw { .. } | Boolean(_))) => {
                Settled::Boolean(left.boolean()?, right.boolean()?)
            }
            (left, right) => {
                return Err(format!(
                    "{} cannot be compared with {}",
                    left.show(),
                    right.show()
                ));
            }
        })
    }
}

impl Settled<'_> {
    pub(crate) fn order(&self) -> Ordering {
        match self {
            Self::Text(left, right) => left.cmp(right),
            Self::Number(left, right) => left.order(*right),
            Self::Boolean(left, right) => left.cmp(right),
        }
    }

    /// Both sides as an explanation shows them.
    pub(crate) fn shown(&self) -> (String, String) {
        match self {
            Self::Text(left, right) => (Quoted(left).to_string(), Quoted(right).to_string()),
            Self::Number(left, right) => (left.show(), right.show()),
            Self::Boolean(left, right) => (left.to_string(), right.to_string()),
        }
    }
}

#[cfg(test)]
mod tests;
