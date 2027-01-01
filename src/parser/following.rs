//! What follows a word and what follows a value: a name's steps, the
//! methods the language has, and `matches!` and `format!`.

use contract::ContractError;

use super::{Parsed, Tokens, additive, eat, expect, found, into_operand, kind, list, primary};
use crate::condition::{Condition, IS_NONE, IS_SOME, Place};
use crate::gone;
use crate::lexer::{Token, error};
use crate::name::{Name, Step};
use crate::operand::Operand;

/// The methods the language itself has; any other method reads, and is a
/// step of the name it follows.
const METHODS: [&str; 8] = [
    "starts_with",
    "ends_with",
    "contains",
    IS_SOME,
    IS_NONE,
    "or",
    "unwrap_or",
    "parse",
];

/// A value and every method after it.
pub(super) fn value(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    let mut value = primary(cursor)?;
    while eat(cursor, ".") {
        let method = match cursor.take() {
            Some(Token::Word(method)) => method.as_str(),
            other => {
                return Err(error(format!(
                    "expected a method after the point, found {}",
                    found(other)
                )));
            }
        };
        if !METHODS.contains(&method) {
            return Err(error(format!(
                ".{method} follows no name; what follows a value is {}",
                METHODS.map(|known| format!(".{known}")).join(", ")
            )));
        }
        value = called(cursor, into_operand(value)?, method)?;
    }
    Ok(value)
}

/// `method`, one of [`METHODS`], called on `value`.
fn called(cursor: &mut Tokens<'_>, value: Operand, method: &str) -> Result<Parsed, ContractError> {
    let value = Box::new(value);
    if method == "parse" {
        expect(cursor, "::", "after .parse, as in .parse::<f64>()")?;
        expect(cursor, "<", "after .parse::, as in .parse::<f64>()")?;
        let to = kind(cursor)?;
        expect(cursor, ">", "after the kind, as in .parse::<f64>()")?;
        empty(cursor, method)?;
        return Ok(Parsed::Operand(Operand::Parse { value, to }));
    }
    if method == IS_SOME || method == IS_NONE {
        empty(cursor, method)?;
        return Ok(Parsed::Condition(Condition::Present {
            value: *value,
            some: method == IS_SOME,
        }));
    }
    expect(cursor, "(", &format!("after .{method}"))?;
    let given = into_operand(additive(cursor)?)?;
    expect(cursor, ")", &format!("to close .{method}"))?;
    if let Some(place) = Place::ALL
        .into_iter()
        .find(|place| place.spelling() == method)
    {
        return Ok(Parsed::Condition(Condition::Holds {
            value: *value,
            place,
            part: given,
        }));
    }
    let other = Box::new(given);
    if method == "or" {
        if matches!(*other, Operand::Literal(_)) {
            return Err(error(format!(
                "{value}.or({other}): or takes what may be missing too; a value is given by \
                 .unwrap_or({other})"
            )));
        }
        return Ok(Parsed::Operand(Operand::Or { value, other }));
    }
    Ok(Parsed::Operand(Operand::UnwrapOr { value, other }))
}

fn empty(cursor: &mut Tokens<'_>, method: &str) -> Result<(), ContractError> {
    expect(cursor, "(", &format!("after .{method}"))?;
    expect(cursor, ")", &format!("directly, .{method} taking nothing"))
}

/// What `word`, taken, opens: `matches!`, `format!` or a name.
pub(super) fn word(cursor: &mut Tokens<'_>, word: &str) -> Result<Parsed, ContractError> {
    if (word == "matches" || word == "format")
        && cursor.peek_at(1) == Some(&Token::Sign("("))
        && eat(cursor, "!")
    {
        cursor.advance(1);
        let read = if word == "matches" {
            matches(cursor)?
        } else {
            format(cursor)?
        };
        eat(cursor, ",");
        expect(cursor, ")", &format!("to close {word}!"))?;
        return Ok(read);
    }

    let mut steps = Vec::new();
    while let Some(step) = step(cursor)? {
        steps.push(step);
    }
    if steps.is_empty() {
        return Err(alone(cursor, word));
    }
    Ok(Parsed::Operand(Operand::Name(Name::new(word, steps))))
}

/// Why `word`, with nothing after it, is no name.
fn alone(cursor: &Tokens<'_>, word: &str) -> ContractError {
    if let Some(written) = gone::word(word) {
        return error(format!("'{word}' is written {written}"));
    }
    if cursor.peek() == Some(&Token::Sign("(")) {
        return error(format!("{word}(…) is nothing an expression has"));
    }
    error(format!(
        "{word} stands alone; an expression says what holds it, as in message.{word}, \
         stream.file.name or workprocess.{word}"
    ))
}

/// The next step of a name, taken, where one follows.
fn step(cursor: &mut Tokens<'_>) -> Result<Option<Step>, ContractError> {
    if eat(cursor, "[") {
        let step = match cursor.take() {
            Some(Token::Text(text)) => Step::Key(text.clone()),
            Some(Token::Integer(number)) => match usize::try_from(*number) {
                Ok(number) => Step::Number(number),
                Err(why) => return Err(error(format!("[{number}]: {why}"))),
            },
            other => {
                return Err(error(format!(
                    "in brackets is a number, or a property in double quotes, not {}",
                    found(other)
                )));
            }
        };
        expect(cursor, "]", "to close the bracket")?;
        return Ok(Some(step));
    }
    if cursor.peek() != Some(&Token::Sign(".")) {
        return Ok(None);
    }
    let word = match cursor.peek_at(1) {
        Some(Token::Word(word)) => word,
        other => {
            return Err(error(format!(
                "expected a property after the point, found {}; one that is no word is in \
                 brackets, as in message[\"Ship To\"]",
                found(other)
            )));
        }
    };
    let method = matches!(cursor.peek_at(2), Some(Token::Sign("(" | "::")));
    if !method {
        cursor.advance(2);
        return Ok(Some(Step::Property(word.clone())));
    }
    if METHODS.contains(&word.as_str()) {
        return Ok(None);
    }
    cursor.advance(3);
    let step = match cursor.peek() {
        Some(Token::Sign(")")) if word == "len" => Step::Count,
        Some(Token::Text(text)) => {
            cursor.advance(1);
            Step::Read {
                method: word.clone(),
                text: text.clone(),
            }
        }
        other => {
            return Err(error(format!(
                ".{word}({}: what reads takes its path or its pattern in double quotes, as in \
                 .edi(\"UNH/2/1\"), and the methods beside are {}",
                found(other),
                METHODS.map(|known| format!(".{known}")).join(", ")
            )));
        }
    };
    expect(cursor, ")", &format!("to close .{word}"))?;
    Ok(Some(step))
}

/// `matches!(value, "SE" | "NO")`, up to its close.
fn matches(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    let value = into_operand(additive(cursor)?)?;
    expect(cursor, ",", "after the value matches! asks of")?;
    let list = list(cursor)?;
    Ok(Parsed::Condition(Condition::Matches { value, list }))
}

/// `format!("{}-{}", a, b)`, up to its close.
fn format(cursor: &mut Tokens<'_>) -> Result<Parsed, ContractError> {
    let template = match cursor.take() {
        Some(Token::Text(text)) => text,
        other => {
            return Err(error(format!(
                "format! opens with its text in double quotes, not {}",
                found(other)
            )));
        }
    };
    let pieces = pieces(template)?;
    let mut values = Vec::new();
    while cursor.peek_at(1) != Some(&Token::Sign(")")) && eat(cursor, ",") {
        values.push(into_operand(additive(cursor)?)?);
    }
    if pieces.len() != values.len() + 1 {
        return Err(error(format!(
            "format! has {} places {{}} and {} values",
            pieces.len() - 1,
            values.len()
        )));
    }
    Ok(Parsed::Operand(Operand::Format { pieces, values }))
}

/// The text of `template` before, between and after its places `{}`, a
/// doubled brace read as one.
fn pieces(template: &str) -> Result<Vec<String>, ContractError> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut characters = template.chars().peekable();
    while let Some(character) = characters.next() {
        match (character, characters.peek()) {
            ('{', Some('{')) | ('}', Some('}')) => {
                characters.next();
                piece.push(character);
            }
            ('{', Some('}')) => {
                characters.next();
                pieces.push(std::mem::take(&mut piece));
            }
            ('{' | '}', _) => {
                return Err(error(
                    "format! has {} where a value goes, and a brace itself is doubled",
                ));
            }
            _ => piece.push(character),
        }
    }
    pieces.push(piece);
    Ok(pieces)
}
