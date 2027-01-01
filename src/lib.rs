#![forbid(unsafe_code)]
//! Xmip's expression language (ADR-0066 clause 2): the one grammar a
//! route's filter, a transform's conditions and a Work Process's decisions
//! are written in. It is a capability of its own, never a technology,
//! because every layer that reads an expression — routing forming a
//! Subscription, the Transforms and Work Processes compiled from designs,
//! the designer's rows in `operate`, and a platform service, which may
//! depend on a capability and never on a technology — must reach the one
//! tree. It uses path, whose parser cursor it walks as `FHIRPath` does;
//! path never uses it (ADR-0066, amendment 2026-11-28).
//!
//! Written as Rust writes it (ADR-0046, amendments 2026-12-30 and
//! 2026-12-31), and deliberately small:
//!
//! ```text
//! message.MessageType == "Order" && !(message.Amount > 1000)
//!     && stream.http.header["x-channel"] == "web"
//! ```
//!
//! - **What it reads** is a [`Name`]: what holds the value, and its steps —
//!   `message.Amount`, `stream.file.name`, `message.section[0].size`,
//!   `message.edi("UNH/2/1")`, `workprocess.Delivered`. A word alone is no
//!   name.
//! - **Comparing**: `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `!`,
//!   parentheses, and `matches!(x, "SE" | "NO")`.
//! - **Text** in double quotes, or raw as `r"…"`; `.starts_with("…")`,
//!   `.ends_with("…")`, `.contains("…")`, `format!("{}-{}", a, b)`.
//! - **What may be missing**: `.is_some()`, `.is_none()`, `.or(…)`,
//!   `.unwrap_or(…)`.
//! - **Numbers**: `1_000`, `1000.50`, `+ - * /`, `as f64`, `as i64`,
//!   `.parse::<f64>()`. A decimal is an `f64`.
//! - A value on its own, with no condition around it, compiles as a
//!   [`Computed`]: what a Work Process keeps of its own is computed from one
//!   (ADR-0066, amendment 2026-11-25).
//! - No loops, no functions of the user's own, no I/O: its cost grows with
//!   its length alone. A form of SQL is refused with the one there is.
//!
//! **One relaxation of Rust's**: nobody unwraps first. A value that is not
//! there is *unknown*, carrying its reason, in three truths ([`Truth`]), and
//! what is unknown does not match — never a silent false. A name reads text
//! through [`Names`], and the text is read as the kind of what it meets:
//! `message.Amount > 1000` reads a number, `message.Amount == "1000"` text.
//! Where a name has several values, a comparison holds if any value makes it
//! hold, and `!=` only if every one does.
//!
//! **Parsed once, evaluated from the tree.** [`Expression::parse`] reads
//! the text, checks every part's kind and keeps the tree; nothing
//! evaluating it ever parses again.
//!
//! **One canonical spelling.** [`Condition`]'s `Display` writes the text a
//! designer writes back when it edits (ADR-0064 clause 4): canonical text
//! parses to a tree that prints as the same text, byte for byte, and any
//! accepted text parses to a tree that prints as its canonical equivalent.
//! Reading never rewrites: an [`Expression`] keeps the text it was written
//! as.

mod computed;
mod condition;
mod gone;
mod held;
mod kind;
mod lexer;
mod name;
mod operand;
mod parser;
mod reading;
mod several;
mod truth;
mod value;

pub use computed::Computed;
pub use condition::{Alternatives, Comparison, Condition, OPERATORS, Place};
pub use held::{
    JOURNEY, JOURNEY_WORDS, MESSAGE, OWN_WORDS, STREAM, WORK_PROCESS, context_key, context_name,
};
pub use lexer::is_word;
pub use name::{Name, Step};
pub use operand::{Operand, Operator, Type};
pub use parser::{alternatives, operand};
pub use truth::Truth;
pub use value::{Decimal, KINDS, Value};

use std::fmt;

use contract::ContractError;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Where an expression's names are read: a Message's promoted properties,
/// a transform's fields. The text a name has, or `None` when it has none.
pub trait Names {
    /// The text `name` has, or `None`.
    fn value(&self, name: &Name) -> Option<&str>;

    /// Every value of a name that may have more than one, asked where
    /// [`Names::holds_several`] says there may be one.
    fn several(&self, _: &Name) -> Vec<&str> {
        Vec::new()
    }

    /// Whether any name read here may have several values.
    fn holds_several(&self) -> bool {
        false
    }

    /// The reason a name has no value, in the reader's own words.
    fn absent(&self, name: &Name) -> String {
        format!("{name} has no value")
    }
}

/// A condition compiled from its text: parsed and checked once, and kept
/// with the text it was written as.
#[derive(Clone, Debug)]
pub struct Expression {
    text: String,
    condition: Condition,
}

impl Expression {
    /// Compile `text`: parse it and check every part's kind.
    ///
    /// # Errors
    /// The text is not an expression, or two of its parts are of kinds that
    /// cannot meet — said in a sentence naming the part.
    pub fn parse(text: &str) -> Result<Self, ContractError> {
        let condition = parser::condition(text)?;
        kind::check(&condition)?;
        Ok(Self {
            text: text.to_string(),
            condition,
        })
    }

    /// Compile a condition built as a tree, a designer's rows; its text is
    /// the canonical one.
    ///
    /// # Errors
    /// As [`Expression::parse`], for the kinds.
    pub fn from_condition(condition: Condition) -> Result<Self, ContractError> {
        kind::check(&condition)?;
        Ok(Self {
            text: condition.to_string(),
            condition,
        })
    }

    /// Everything: `true`.
    #[must_use]
    pub fn everything() -> Self {
        Self {
            text: "true".to_string(),
            condition: Condition::everything(),
        }
    }

    /// The text as it was written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text as a designer writes it back.
    #[must_use]
    pub fn canonical(&self) -> String {
        self.condition.to_string()
    }

    /// The compiled tree.
    #[must_use]
    pub const fn condition(&self) -> &Condition {
        &self.condition
    }

    /// Every name the expression reads, each once, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<&Name> {
        self.condition.names()
    }

    /// Decide it over `names`, from the tree.
    #[must_use]
    pub fn evaluate(&self, names: &dyn Names) -> Truth {
        self.condition.evaluate(names)
    }

    /// Whether it holds over `names`: [`Expression::evaluate`]'s decision
    /// with no reason written, for one that reads none.
    #[must_use]
    pub fn holds(&self, names: &dyn Names) -> bool {
        self.condition.holds(names)
    }
}

/// Two expressions are equal when they compile to the same tree, however
/// each was spaced or spelled.
impl PartialEq for Expression {
    fn eq(&self, other: &Self) -> bool {
        self.condition == other.condition
    }
}

impl Eq for Expression {}

/// The text as it was written.
impl fmt::Display for Expression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Written as the text it was read from, so a document read and written is
/// unchanged.
impl Serialize for Expression {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

/// Read from text and compiled there, so a configuration holding an
/// expression that does not compile is refused as it loads.
impl<'de> Deserialize<'de> for Expression {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(|refused| serde::de::Error::custom(refused.message))
    }
}

#[cfg(test)]
mod tests;
