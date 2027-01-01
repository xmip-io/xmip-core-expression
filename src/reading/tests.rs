//! What an operand reads, and why it reads nothing.

use super::*;
use crate::Name;
use crate::parser::operand;
use std::collections::BTreeMap;

struct Map(BTreeMap<&'static str, &'static str>);

impl Names for Map {
    fn value(&self, name: &Name) -> Option<&str> {
        self.0.get(name.text()).copied()
    }
}

fn names() -> Map {
    Map(BTreeMap::from([
        ("x.First", "Ada"),
        ("x.Last", "Lovelace"),
        ("x.Amount", "1500"),
        ("x.Price", " 12.50 "),
        ("x.Words", "about ten"),
        ("x.Big", "9223372036854775807"),
        ("x.Past", "9223372036854775808"),
    ]))
}

#[expect(
    clippy::unwrap_in_result,
    reason = "a value that does not parse fails the test; the Result is the reading's"
)]
fn value(text: &str) -> Result<String, Unknown> {
    let parsed = operand(text).expect("the value should parse");
    let names = names();
    read(&parsed, &names).map(|reading| reading.show())
}

#[test]
fn values_are_computed_from_names_and_literals() {
    for (text, reads) in [
        ("format!(\"{} {}!\", x.First, x.Last)", "\"Ada Lovelace!\""),
        ("x.Amount + 1 * 2", "1502"),
        ("x.Amount / 7 - -1", "215"),
        ("-x.Amount", "-1500"),
        ("x.Price * x.Amount", "18750.0"),
        ("x.Amount as f64 / 7.5", "200.0"),
        ("x.Price as i64", "12"),
        ("x.Price.parse::<f64>()", "12.5"),
        ("x.Middle.or(x.First)", "\"Ada\""),
        ("x.Middle.unwrap_or(0) + 1", "1"),
        ("format!(\"n{}{}{}\", 1, true, 1.0)", "\"n1true1\""),
        ("0.1 + 0.2", "0.30000000000000004"),
    ] {
        assert_eq!(value(text), Ok(reads.into()), "{text}");
    }
}

#[test]
fn a_value_that_is_not_there_is_unknown_with_its_reason() {
    for (text, why) in [
        ("x.Middle", "x.Middle has no value"),
        ("format!(\"{}\", x.Middle)", "x.Middle has no value"),
        (
            "x.Words + 1",
            "x.Words is \"about ten\", which is not a number",
        ),
        (
            "x.Past + 1",
            "x.Past is \"9223372036854775808\", which is not a number",
        ),
        ("x.Amount / 0", "x.Amount / 0 divides by zero"),
        ("x.Price / 0", "x.Price / 0 divides by zero"),
        ("x.Big + 1", "x.Big + 1 overflows"),
        ("x.Price * 1e308", "x.Price * 1e308 overflows"),
        (
            "x.Words.parse::<i64>()",
            "x.Words.parse::<i64>() reads \"about ten\", which is not i64",
        ),
        (
            "x.Middle.or(x.Nick)",
            "x.Middle has no value; and x.Nick has no value",
        ),
    ] {
        assert_eq!(value(text), Err(why.into()), "{text}");
    }
}

#[test]
fn a_name_is_read_as_the_kind_it_meets() {
    let read = |text| Reading::Raw { name: "x", text };
    let number = |number| Reading::Number(Number::Integer(number));
    let settled = read(" 0012 ")
        .settle(number(12))
        .expect("digits should read as an integer");
    assert_eq!(settled.shown().0, "12");
    assert_eq!(settled.order(), Ordering::Equal);
    let decimal = read("1500.75")
        .settle(number(1500))
        .expect("a decimal should be compared with an integer");
    assert_eq!(decimal.order(), Ordering::Greater);
    let text = read(" 0012 ")
        .settle(Reading::Text("x".into()))
        .expect("a name's text should read as text");
    assert_eq!(text.shown().0, "\" 0012 \"");
    assert!(read("12").settle(Reading::Boolean(true)).is_err());
    assert!(Reading::Text("x".into()).settle(number(1)).is_err());
}
