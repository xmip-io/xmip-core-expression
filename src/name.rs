//! A name: what an expression reads, written from what holds it.
//!
//! `message.Amount`, `stream.http.header["x-channel"]`,
//! `message.section[0].size`, `message.edi("UNH/2/1")`,
//! `workprocess.Delivered`. The first word is the root, what holds the
//! value; each step after it is a property by its word, a property by its
//! exact text in brackets, one of several by its number, or a method that
//! reads: a path into the content by its language's word, a pattern, or how
//! many there are. Which roots and steps answer is each reader's own to say
//! ([`super::Names`]); the language knows only how a name is written.

use std::borrow::Cow;
use std::fmt::{self, Write as _};
use std::hash::{Hash, Hasher};

use contract::ContractError;

use super::lexer::{Quoted, is_word};

/// One step of a [`Name`] after its root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// `.Amount`, a property by its word.
    Property(String),
    /// `["x-channel"]`, a property by its exact text.
    Key(String),
    /// `[0]`, one of several by its number, from zero.
    Number(usize),
    /// `.edi("UNH/2/1")`, a method that reads by the text it is given.
    Read { method: String, text: String },
    /// `.len()`, how many there are.
    Count,
}

/// A name an expression reads. Two names are one where they are written
/// alike.
#[derive(Clone, Debug)]
pub struct Name {
    /// As the language writes it, kept: a reader looks a name up by it for
    /// every Message.
    text: String,
    root: String,
    steps: Vec<Step>,
}

impl Name {
    /// The name `root` and `steps` are.
    #[must_use]
    pub fn new(root: impl Into<String>, steps: Vec<Step>) -> Self {
        let root = root.into();
        let mut text = root.clone();
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a write to a String never fails"
        )]
        let _ = steps.iter().try_for_each(|step| write!(text, "{step}"));
        Self { text, root, steps }
    }

    /// The property `key` of `root`: `message.Amount`, or
    /// `message["Ship To"]` where `key` is no word.
    #[must_use]
    pub fn of(root: impl Into<String>, key: impl Into<String>) -> Self {
        let key = key.into();
        let step = if is_word(&key) {
            Step::Property(key)
        } else {
            Step::Key(key)
        };
        Self::new(root, vec![step])
    }

    /// `text` read as one name and nothing else.
    ///
    /// # Errors
    /// It is no name, said in a sentence.
    pub fn parse(text: &str) -> Result<Self, ContractError> {
        super::parser::name(text)
    }

    /// The name as it is written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The word it opens with: what holds the value.
    #[must_use]
    pub fn root(&self) -> &str {
        &self.root
    }

    /// Its steps after the root, one or more.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Its steps as one key, a point between them, where each is a property
    /// by its word or its text: `order.id` of `message.order.id`.
    #[must_use]
    pub fn key(&self) -> Option<Cow<'_, str>> {
        let mut words = self.steps.iter().map(|step| match step {
            Step::Property(word) | Step::Key(word) => Some(word.as_str()),
            Step::Number(_) | Step::Read { .. } | Step::Count => None,
        });
        let first = words.next()??;
        let mut key = Cow::Borrowed(first);
        for word in words {
            let key = key.to_mut();
            key.push('.');
            key.push_str(word?);
        }
        Some(key)
    }

    /// The name its last step reads of, and that step: `message.OrderNo` and
    /// the pattern of `message.OrderNo.regex(r"…")`. `None` where the step
    /// reads of the root itself.
    #[must_use]
    pub fn before_last(&self) -> Option<(Self, &Step)> {
        let (last, before) = self.steps.split_last()?;
        (!before.is_empty()).then(|| (Self::new(self.root.clone(), before.to_vec()), last))
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Eq for Name {}

impl Hash for Name {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.text.hash(state);
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Name {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.text.cmp(&other.text)
    }
}

/// The name as it is written.
impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The step as it is written after what it steps from.
impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Property(word) => write!(f, ".{word}"),
            Self::Key(text) => write!(f, "[{}]", Quoted(text)),
            Self::Number(number) => write!(f, "[{number}]"),
            Self::Read { method, text } => write!(f, ".{method}({})", Quoted(text)),
            Self::Count => f.write_str(".len()"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMED: &str = "the name should parse";

    #[test]
    fn a_name_writes_back_as_it_was_written() {
        for text in [
            "message.Amount",
            "stream.http.header[\"x-channel\"]",
            "message.section[0].size",
            "message.section.len()",
            "message.edi(\"UNH/2/1\")",
            "message.section[1].xpath(\"/Order/Total\")",
            r#"message.OrderNo.regex(r"^INV-(\d+)$")"#,
        ] {
            let name = Name::parse(text).expect(NAMED);
            assert_eq!(name.text(), text);
            assert_eq!(Name::new(name.root(), name.steps().to_vec()), name);
        }
        assert_eq!(
            Name::of("message", "Ship To").text(),
            "message[\"Ship To\"]"
        );
        assert_eq!(Name::of("message", "Amount").text(), "message.Amount");
    }

    #[test]
    fn a_names_key_is_its_properties_and_a_method_has_none() {
        let key = |text: &str| Name::parse(text).expect(NAMED).key().map(Cow::into_owned);
        assert_eq!(key("message.Amount"), Some("Amount".into()));
        assert_eq!(
            key("stream.http.query[\"tenant\"]"),
            Some("http.query.tenant".into())
        );
        assert_eq!(key("message.section.len()"), None);
        assert_eq!(key("message.edi(\"UNH/2/1\")"), None);
    }

    #[test]
    fn what_a_last_step_reads_of_is_a_name_too() {
        let name = Name::parse("message.A.B.regex(\"x\")").expect(NAMED);
        let (before, step) = name.before_last().expect("two steps before it");
        assert_eq!(before.text(), "message.A.B");
        assert!(matches!(step, Step::Read { method, .. } if method == "regex"));
        assert!(
            Name::parse("message.A")
                .expect(NAMED)
                .before_last()
                .is_none()
        );
    }

    #[test]
    fn what_is_no_name_is_refused() {
        for text in [
            "",
            "Amount",
            "message",
            "message.A + 1",
            "message.A.is_some()",
            "\"A\"",
        ] {
            assert!(Name::parse(text).is_err(), "{text}");
        }
    }
}
