//! A value compiled from its text: the language's names, literals,
//! arithmetic, `format!` and `.unwrap_or`, with no condition around them — what a
//! Work Process computes the values it keeps from (ADR-0066, amendment
//! 2026-11-25). Parsed and checked once, as an [`super::Expression`] is,
//! and computed from the tree.

use std::fmt;

use contract::ContractError;

use super::operand::Operand;
use super::{Name, Names, Value, kind, parser, reading};

/// A value compiled from its text, kept with the text it was written as.
#[derive(Clone, Debug)]
pub struct Computed {
    text: String,
    operand: Operand,
}

impl Computed {
    /// Compile `text`: parse it as one value and check every part's kind.
    ///
    /// # Errors
    /// The text is not one value, or two of its parts are of kinds that
    /// cannot meet, said in a sentence naming the part.
    pub fn parse(text: &str) -> Result<Self, ContractError> {
        let operand = parser::operand(text)?;
        kind::value(&operand)?;
        Ok(Self {
            text: text.to_string(),
            operand,
        })
    }

    /// The text as it was written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The compiled tree.
    #[must_use]
    pub const fn operand(&self) -> &Operand {
        &self.operand
    }

    /// Every name it reads, each once, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<&Name> {
        let mut found = Vec::new();
        self.operand.collect_names(&mut found);
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Its value over `names`, as text: a number and a truth as written.
    ///
    /// # Errors
    /// The value is *unknown*: a name with no value, text that does not
    /// read as the kind asked, a division by zero or an overflow, each with
    /// its reason.
    pub fn compute(&self, names: &dyn Names) -> Result<String, ContractError> {
        reading::read(&self.operand, names)
            .map(|reading| reading.into_text().into_owned())
            .map_err(ContractError::new)
    }

    /// Its value over `names`, of its own kind: a name's alone is text.
    ///
    /// # Errors
    /// As [`Self::compute`].
    pub fn value(&self, names: &dyn Names) -> Result<Value, ContractError> {
        reading::read(&self.operand, names)
            .map(reading::Reading::value)
            .map_err(ContractError::new)
    }
}

/// Two values are equal when they compile to the same tree.
impl PartialEq for Computed {
    fn eq(&self, other: &Self) -> bool {
        self.operand == other.operand
    }
}

impl Eq for Computed {}

/// The text as it was written.
impl fmt::Display for Computed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    struct Map(BTreeMap<&'static str, &'static str>);

    impl Names for Map {
        fn value(&self, name: &Name) -> Option<&str> {
            self.0.get(name.text()).copied()
        }
    }

    const COMPILED: &str = "the value should compile";
    const KNOWN: &str = "the value should be known";

    #[test]
    fn a_value_is_computed_from_names_as_the_kind_it_meets() {
        let names = Map(BTreeMap::from([
            ("workprocess.Delivered", "3"),
            ("message.Quantity", "2"),
        ]));
        let counted = Computed::parse("workprocess.Delivered.unwrap_or(0) + message.Quantity")
            .expect(COMPILED);
        assert_eq!(counted.compute(&names).expect(KNOWN), "5");
        let read: Vec<&str> = counted.names().into_iter().map(Name::text).collect();
        assert_eq!(read, ["message.Quantity", "workprocess.Delivered"]);
        assert_eq!(
            counted.text(),
            "workprocess.Delivered.unwrap_or(0) + message.Quantity"
        );
        let started = Computed::parse("workprocess.Accepted.unwrap_or(0)").expect(COMPILED);
        assert_eq!(started.compute(&Map(BTreeMap::new())).expect(KNOWN), "0");
        let joined = Computed::parse("format!(\"order {}\", message.Quantity)").expect(COMPILED);
        assert_eq!(joined.compute(&names).expect(KNOWN), "order 2");
        assert_eq!(counted.value(&names).expect(KNOWN), Value::Integer(5));
        assert_eq!(
            joined.value(&names).expect(KNOWN),
            Value::Text("order 2".into())
        );
        assert_eq!(
            Computed::parse("message.Delivered+message.Quantity").expect(COMPILED),
            Computed::parse("message.Delivered + message.Quantity").expect(COMPILED),
            "compared by the tree, however spaced"
        );
    }

    #[test]
    fn a_value_that_cannot_be_known_says_why_and_a_condition_is_no_value() {
        let names = Map(BTreeMap::from([("message.Delivered", "three")]));
        let counted = Computed::parse("message.Delivered + 1").expect(COMPILED);
        assert_eq!(
            counted
                .compute(&names)
                .expect_err("words should not be added to")
                .message,
            "message.Delivered is \"three\", which is not a number"
        );
        assert!(
            Computed::parse("message.Delivered + \"x\"").is_err(),
            "arithmetic on text"
        );
        assert!(
            Computed::parse("message.Delivered > 1").is_err(),
            "a condition, not a value"
        );
        assert!(Computed::parse("").is_err(), "nothing");
    }
}
