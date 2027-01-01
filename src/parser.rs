//! The grammar: text to a [`Condition`], once.
//!
//! Rust's own, loosest first: `||`, `&&`, one comparison, `+ -`, `* /`,
//! `as`, `!` and a unary minus, and then what follows a value: its steps
//! and its methods ([`following`]). So `a || b && c` is `a || (b && c)`, and
//! `!` takes what stands directly after it, so a comparison under it is in
//! parentheses. A parenthesized `&&` or `||` stays a group of its own, which
//! is what lets a designer's group inside a group print back as it was
//! drawn.
//!
//! The cursor is the path capability's, shared with `FHIRPath` (ADR-0044);
//! the grammar is this language's.

mod following;

use contract::ContractError;
use path::cursor::Cursor;

use super::condition::{Comparison, Condition};
use super::gone;
use super::lexer::{Token, error, tokenize};
use super::name::Name;
use super::operand::{Operand, Operator, Type};
use super::value::{Decimal, Value};

type Tokens<'a> = Cursor<'a, Token>;

/// What a level of the grammar produced: a condition or a value. Which one
/// a place needs is checked where it is used, so a parenthesis can hold
/// either.
enum Parsed {
    Condition(Condition),
    Operand(Operand),
}

/// Parse `text` as a condition.
///
/// # Errors
/// The text does not lex, does not follow the grammar, or puts a value
/// where a condition belongs or the reverse, said in a sentence.
pub(crate) fn condition(text: &str) -> Result<Condition, ContractError> {
    let parsed = whole(text, |cursor| {
        if cursor.peek().is_none() {
            return Err(error(
                "an expression needs a condition; `true` takes everything",
            ));
        }
        disjunction(cursor)
    })?;
    into_condition(parsed)
}

/// Parse `text` as one value, such as a designer row's property.
///
/// # Errors
/// As [`condition`], for a value.
pub fn operand(text: &str) -> Result<Operand, ContractError> {
    into_operand(whole(text, additive)?)
}

/// Parse `text` as literals with `|` between them, what a `matches!` holds
/// after its value, as a designer's row holds them.
///
/// # Errors
/// As [`condition`], for each literal.
pub fn alternatives(text: &str) -> Result<Vec<Value>, ContractError> {
    whole(text, list)
}

/// Parse `text` as one name.
///
/// # Errors
/// As [`condition`], for a name.
pub(crate) fn name(text: &str) -> Result<Name, ContractError> {
    match operand(text)? {
        Operand::Name(name) => Ok(name),
        other => Err(error(format!(
            "{other} is no name; one is message.OrderNo, or stream.file.name"
        ))),
    }
}

/// `text` read by `read`, which must take every token it lexes to.
fn whole<T>(
    text: &str,
    read: impl FnOnce(&mut Tokens<'_>) -> Result<T, ContractError>,
) -> Result<T, ContractError> {
    let tokens = tokenize(text)?;
    let mut cursor = Cursor::new("expression", &tokens);
    let read = read(&mut cursor)?;
    match cursor.peek() {
        None => Ok(read),
        Some(token) => Err(error(match token {
            Token::Word(word) if let Some(written) = gone::word(word) => {
                format!("{token:?} is written {written}")
            }
            _ => format!("unexpected {token:?} after the expression"),
        })),
    }
}

/// Take `sign` if it is next.
fn eat(cursor: &mut Tokens<'_>, sign: &'static str) -> bool {
    let found = cursor.peek() == Some(&Token::Sign(sign));
    if found {
        cursor.advance(1);
    }
    found
}

fn expect(cursor: &mut Tokens<'_>, sign: &'static str, why: &str) -> Result<(), ContractError> {
    if eat(cursor, sign) {
        return Ok(());
    }
    Err(error(format!(
        "expected '{sign}' {why}, found {}",
        found(cursor.peek())
    )))
}

fn found(token: Option<&Token>) -> String {
    token.map_or_else(|| "the end".to_string(), |token| format!("{token:?}"))
}

/// Parts of a group with `sign` between them, or the one part there is.
fn group(
    cursor: &mut Tokens<'_>,
    sign: &'static str,
    tighter: fn(&mut Tokens<'_>) -> Result<Parsed, ContractError>,
    gathered: fn(Vec<Condition>) -> Condition,
) -> Result<Parsed, ContractError> {
    let first = tighter(cursor)?;
    if cursor.peek() != Some(&Token::Sign(sign)) {
        return Ok(first);
    }
    let mut parts = vec![into_condition(first)?];
    while eat(cursor, sign) {
        parts.push(into_condition(tighter(cursor)?)?);
    }
    Ok(Parsed::Condition(gathered(parts)))
}

fn disjunction(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    group(cursor, "||", conjunction, Condition::Any)
}

fn conjunction(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    group(cursor, "&&", comparison, Condition::All)
}

/// One comparison: what it gives is not compared again.
fn comparison(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    let left = additive(cursor)?;
    let Some(comparison) = Comparison::ALL
        .into_iter()
        .find(|comparison| cursor.peek() == Some(&Token::Sign(comparison.spelling())))
    else {
        return Ok(left);
    };
    cursor.advance(1);
    Ok(Parsed::Condition(Condition::Compare {
        left: into_operand(left)?,
        comparison,
        right: into_operand(additive(cursor)?)?,
    }))
}

/// One precedence level of binary operators over values, left to right.
fn binary(
    cursor: &mut Tokens<'_>,
    operators: [Operator; 2],
    tighter: fn(&mut Tokens<'_>) -> Result<Parsed, ContractError>,
) -> Result<Parsed, ContractError> {
    let mut left = tighter(cursor)?;
    while let Some(operator) = operators
        .into_iter()
        .find(|operator| cursor.peek() == Some(&Token::Sign(operator.spelling())))
    {
        cursor.advance(1);
        let right = into_operand(tighter(cursor)?)?;
        left = Parsed::Operand(Operand::Binary {
            left: Box::new(into_operand(left)?),
            operator,
            right: Box::new(right),
        });
    }
    Ok(left)
}

fn additive(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    binary(cursor, [Operator::Add, Operator::Subtract], multiplicative)
}

fn multiplicative(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    binary(cursor, [Operator::Multiply, Operator::Divide], cast)
}

fn cast(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    let mut value = unary(cursor)?;
    while matches!(cursor.peek(), Some(Token::Word(word)) if word == "as") {
        cursor.advance(1);
        value = Parsed::Operand(Operand::Cast {
            value: Box::new(into_operand(value)?),
            to: kind(cursor)?,
        });
    }
    Ok(value)
}

/// The kind `as` or `.parse` names.
fn kind(cursor: &mut Tokens<'_>) -> Result<Type, ContractError> {
    let named = cursor.take();
    Type::ALL
        .into_iter()
        .find(|kind| matches!(named, Some(Token::Word(word)) if word == kind.spelling()))
        .ok_or_else(|| error(format!("expected i64, f64 or bool, found {}", found(named))))
}

/// `!`, or a minus. A minus directly before digits is the literal's sign,
/// so `-5` is one integer and the smallest integer there is can be written.
fn unary(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    if eat(cursor, "!") {
        return match unary(cursor)? {
            Parsed::Condition(inner) => Ok(Parsed::Condition(Condition::Not(Box::new(inner)))),
            Parsed::Operand(Operand::Literal(value @ Value::Boolean(_))) => {
                let inner = into_condition(Parsed::Operand(Operand::Literal(value)))?;
                Ok(Parsed::Condition(Condition::Not(Box::new(inner))))
            }
            Parsed::Operand(value) => Err(error(format!(
                "! takes the condition directly after it, and {value} is a value; a comparison \
                 is in parentheses, as in !({value} == 1)"
            ))),
        };
    }
    if !eat(cursor, "-") {
        return following::value(cursor);
    }
    let literal = |value| Ok(Parsed::Operand(Operand::Literal(value)));
    match cursor.peek() {
        Some(Token::Integer(digits)) => {
            cursor.advance(1);
            let number = 0i64
                .checked_sub_unsigned(*digits)
                .ok_or_else(|| error(format!("-{digits} is too small for an integer")))?;
            literal(Value::Integer(number))
        }
        Some(Token::Decimal(number)) => {
            cursor.advance(1);
            let negative = Decimal::new(-number.get())
                .ok_or_else(|| error(format!("-{number} is too small for a decimal")))?;
            literal(Value::Decimal(negative))
        }
        _ => {
            let inner = into_operand(unary(cursor)?)?;
            Ok(Parsed::Operand(Operand::Negate(Box::new(inner))))
        }
    }
}

/// A value that stands alone: a parenthesis, a literal, a name, `matches!`
/// or `format!`.
fn primary(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    match cursor.peek() {
        Some(Token::Sign("(")) => {
            cursor.advance(1);
            let inner = disjunction(cursor)?;
            expect(cursor, ")", "to close the parenthesis")?;
            Ok(inner)
        }
        Some(Token::Word(word)) if word != "true" && word != "false" => {
            cursor.advance(1);
            following::word(cursor, word)
        }
        _ => literal(cursor).map(|value| Parsed::Operand(Operand::Literal(value))),
    }
}

/// Text, a number or a truth.
#[expect(
    clippy::map_err_ignore,
    reason = "a TryFromIntError says the digits are past the integer, as the refusal does"
)]
fn literal(cursor: &mut Tokens<'_>) -> Result<Value, ContractError> {
    match cursor.take() {
        Some(Token::Text(text)) => Ok(Value::Text(text.clone())),
        Some(Token::Integer(digits)) => i64::try_from(*digits)
            .map(Value::Integer)
            .map_err(|_| error(format!("{digits} is too large for an integer"))),
        Some(Token::Decimal(number)) => Ok(Value::Decimal(*number)),
        Some(Token::Word(word)) if word == "true" || word == "false" => {
            Ok(Value::Boolean(word == "true"))
        }
        other => Err(error(format!("expected a value, found {}", found(other)))),
    }
}

/// One or more literals with `|` between them.
fn list(cursor: &mut Tokens<'_>) -> Result<Vec<Value>, ContractError> {
    let mut list = Vec::new();
    loop {
        let at = cursor.peek();
        match unary(cursor)? {
            Parsed::Operand(Operand::Literal(value)) => list.push(value),
            _ => {
                return Err(error(format!(
                    "matches! compares with values written out, and {} opens none; compare with \
                     what is read by ==, and || between them",
                    found(at)
                )));
            }
        }
        if !eat(cursor, "|") {
            return Ok(list);
        }
    }
}

/// A parsed part where a condition belongs. `true` and `false` are the
/// empty `&&` and the empty `||`; any other value is refused, because a
/// condition compares it.
fn into_condition(parsed: Parsed) -> Result<Condition, ContractError> {
    match parsed {
        Parsed::Condition(condition) => Ok(condition),
        Parsed::Operand(Operand::Literal(Value::Boolean(true))) => Ok(Condition::All(Vec::new())),
        Parsed::Operand(Operand::Literal(Value::Boolean(false))) => Ok(Condition::Any(Vec::new())),
        Parsed::Operand(value) => Err(error(format!(
            "{value} is a value where a condition belongs; compare it, as in {value} == true"
        ))),
    }
}

/// A parsed part where a value belongs.
fn into_operand(parsed: Parsed) -> Result<Operand, ContractError> {
    match parsed {
        Parsed::Operand(operand) => Ok(operand),
        Parsed::Condition(condition) => Err(error(format!(
            "({condition}) is a condition where a value belongs"
        ))),
    }
}

#[cfg(test)]
mod tests;
