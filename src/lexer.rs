//! The tokens of an expression, written as Rust writes them.
//!
//! Text is in double quotes with Rust's escapes (`"say \"hi\""`), or raw, so
//! a pattern's backslashes are written once (`r"^INV-(\d+)$"`,
//! `r#"…"#` where it holds a quote). A number is digits, `_` between them
//! where a person wants it (`1_000_000`), and a decimal has a point or an
//! exponent (`1000.50`, `1e6`). A word is a letter or `_` followed by
//! letters, digits and `_`, of any script.

use std::fmt::{self, Write as _};

use codec::char_reader::CharReader;
use contract::ContractError;

use super::gone;
use super::value::Decimal;

/// One token of an expression.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// A word: a root, a property, a method, `true`, `false`, `as`,
    /// `matches` or `format`.
    Word(String),
    /// Text, its quotes and escapes read.
    Text(String),
    /// Digits. Unsigned, so the parser can fold a minus into the smallest
    /// integer there is.
    Integer(u64),
    Decimal(Decimal),
    /// A sign, as it is written: one of [`SIGNS`].
    Sign(&'static str),
}

/// Every sign, a longer one before the shorter it opens with.
const SIGNS: [&str; 21] = [
    "==", "!=", "<=", ">=", "&&", "||", "::", "<", ">", "!", "|", "+", "-", "*", "/", "(", ")",
    "[", "]", ",", ".",
];

/// How a token reads in a sentence: as it is written.
impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Word(word) => write!(f, "'{word}'"),
            Self::Text(text) => write!(f, "the text {}", Quoted(text)),
            Self::Integer(number) => write!(f, "{number}"),
            Self::Decimal(number) => write!(f, "{number}"),
            Self::Sign(sign) => write!(f, "'{sign}'"),
        }
    }
}

/// Split `expression` into tokens. Whitespace is any Unicode whitespace.
///
/// # Errors
/// A character that begins no token, an unterminated text, an escape Rust
/// does not have, a number too large, or a sign of another language, each
/// named with its offset and, for a sign, with the one there is.
pub(crate) fn tokenize(expression: &str) -> Result<Vec<Token>, ContractError> {
    let mut reader = CharReader::new(expression);
    let mut tokens = Vec::new();
    while let Some(first) = reader.peek() {
        if reader.skip_whitespace() {
            continue;
        }
        let token = match first {
            '"' => Token::Text(text(&mut reader)?),
            'r' if matches!(reader.peek_nth(1), Some('"' | '#')) => Token::Text(raw(&mut reader)?),
            digit if digit.is_ascii_digit() => number(&mut reader)?,
            letter if letter.is_alphabetic() || letter == '_' => {
                Token::Word(reader.take_while(word_character).to_string())
            }
            _ => sign(&mut reader, tokens.last())?,
        };
        tokens.push(token);
    }
    Ok(tokens)
}

/// The sign here, or the refusal of one no expression has.
fn sign(reader: &mut CharReader<'_>, before: Option<&Token>) -> Result<Token, ContractError> {
    let at = reader.offset();
    if reader.starts_with("<>") {
        return Err(error(format!(
            "'<>' at {at}: what is not equal is written !="
        )));
    }
    if let Some(sign) = SIGNS.into_iter().find(|sign| reader.eat_str(sign)) {
        return Ok(Token::Sign(sign));
    }
    let found = reader.peek().unwrap_or_default();
    Err(error(match (found, before) {
        ('=', _) => format!("'=' at {at}: what is equal is written =="),
        ('\'', _) => format!("a single quote at {at}: text is in double quotes, \"Order\""),
        ('&', _) => format!("'&' at {at}: both hold is written &&"),
        (':', Some(Token::Word(prefix))) => format!(
            "'{prefix}:' at {at} names nothing; what it reads is written {}",
            gone::prefix(prefix)
        ),
        _ => format!("unexpected {found:?} at {at} in {}", Quoted(reader.text())),
    }))
}

/// Whether `character` may stand inside a word.
pub(crate) fn word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Whether `text` is one word, so a name may have it after a point.
#[must_use]
pub fn is_word(text: &str) -> bool {
    text.starts_with(|first: char| first.is_alphabetic() || first == '_')
        && text.chars().all(word_character)
}

/// Text as an expression writes it: raw where it holds a backslash, so a
/// pattern reads as it is; else in double quotes with Rust's escapes. What
/// [`text`] and [`raw`] read back.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Quoted<'a>(pub(crate) &'a str);

impl fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = self.0;
        if text.contains('\\') && !text.chars().any(char::is_control) {
            // One more than the longest run of `#` after a quote in it.
            let hashes = text
                .split('"')
                .skip(1)
                .map(|after| after.len() - after.trim_start_matches('#').len() + 1)
                .max()
                .unwrap_or_default();
            let hashes = "#".repeat(hashes);
            return write!(f, "r{hashes}\"{text}\"{hashes}");
        }
        f.write_char('"')?;
        for character in text.chars() {
            match character {
                '"' | '\\' => write!(f, "\\{character}")?,
                '\n' => f.write_str("\\n")?,
                '\r' => f.write_str("\\r")?,
                '\t' => f.write_str("\\t")?,
                '\0' => f.write_str("\\0")?,
                control if control.is_control() => {
                    write!(f, "\\u{{{:x}}}", u32::from(control))?;
                }
                other => f.write_char(other)?,
            }
        }
        f.write_char('"')
    }
}

fn unterminated(reader: &CharReader<'_>, start: usize) -> ContractError {
    error(format!(
        "unterminated text at {start}: {}",
        reader.since(start)
    ))
}

/// Text in double quotes, its escapes read.
fn text(reader: &mut CharReader<'_>) -> Result<String, ContractError> {
    let start = reader.offset();
    reader.bump();
    let mut text = String::new();
    while let Some(character) = reader.bump() {
        match character {
            '"' => return Ok(text),
            '\\' => text.push(escaped(reader)?),
            other => text.push(other),
        }
    }
    Err(unterminated(reader, start))
}

/// The character an escape stands for, its backslash taken.
fn escaped(reader: &mut CharReader<'_>) -> Result<char, ContractError> {
    let at = reader.offset().saturating_sub(1);
    let digits = |digits: &str| {
        u32::from_str_radix(digits, 16)
            .ok()
            .and_then(char::from_u32)
    };
    let read = match reader.bump() {
        Some('n') => Some('\n'),
        Some('r') => Some('\r'),
        Some('t') => Some('\t'),
        Some('0') => Some('\0'),
        Some(itself @ ('"' | '\'' | '\\')) => Some(itself),
        Some('x') => {
            let start = reader.offset();
            reader.bump();
            reader.bump();
            digits(reader.since(start)).filter(char::is_ascii)
        }
        Some('u') if reader.eat('{') => {
            let found = reader.take_while(|character| character.is_ascii_hexdigit());
            digits(found).filter(|_| reader.eat('}'))
        }
        _ => None,
    };
    read.ok_or_else(|| {
        error(format!(
            "{} at {at} is no escape Rust has; a backslash itself is \\\\, or the text is raw: \
             r\"…\"",
            reader.since(at)
        ))
    })
}

/// Raw text: `r"…"`, or with as many `#` on each side as it needs.
fn raw(reader: &mut CharReader<'_>) -> Result<String, ContractError> {
    let start = reader.offset();
    reader.bump();
    let hashes = reader.take_while(|character| character == '#');
    if !reader.eat('"') {
        return Err(error(format!(
            "{} at {start}: raw text is r\"…\"",
            reader.since(start)
        )));
    }
    let end = ["\"", hashes].concat();
    let from = reader.offset();
    if !reader.skip_past(&end) {
        return Err(unterminated(reader, start));
    }
    let read = reader.since(from);
    Ok(read.strip_suffix(&end).unwrap_or(read).to_string())
}

/// Digits, and a decimal where a point with digits after it or an exponent
/// follows.
#[expect(
    clippy::map_err_ignore,
    reason = "digits fail to parse only past the integer, which the refusal says"
)]
fn number(reader: &mut CharReader<'_>) -> Result<Token, ContractError> {
    let at = reader.offset();
    let digit = |character: char| character.is_ascii_digit() || character == '_';
    reader.take_while(digit);
    let mut decimal = false;
    if reader.peek() == Some('.') && reader.peek_nth(1).is_some_and(|c| c.is_ascii_digit()) {
        decimal = true;
        reader.bump();
        reader.take_while(digit);
    }
    if matches!(reader.peek(), Some('e' | 'E')) {
        let sign = usize::from(matches!(reader.peek_nth(1), Some('+' | '-')));
        if reader
            .peek_nth(1 + sign)
            .is_some_and(|c| c.is_ascii_digit())
        {
            decimal = true;
            for _ in 0..=sign {
                reader.bump();
            }
            reader.take_while(digit);
        }
    }
    let written = reader.since(at);
    if reader.peek().is_some_and(word_character) {
        reader.take_while(word_character);
        return Err(error(format!(
            "{} at {at} is no number, and a name begins with a letter",
            reader.since(at)
        )));
    }
    let digits = written.replace('_', "");
    let too_large = |kind: &str| error(format!("{written} at {at} is too large for {kind}"));
    if decimal {
        Decimal::read(&digits)
            .map(Token::Decimal)
            .ok_or_else(|| too_large("a decimal"))
    } else {
        digits
            .parse()
            .map(Token::Integer)
            .map_err(|_| too_large("an integer"))
    }
}

/// A refusal in the language's name.
pub(crate) fn error(message: impl fmt::Display) -> ContractError {
    ContractError::new(format!("expression: {message}"))
}

#[cfg(test)]
mod tests;
