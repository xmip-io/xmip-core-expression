//! What a condition decides, and why it did not hold.

use super::*;
use crate::parser::condition;
use std::collections::BTreeMap;

struct Promoted(BTreeMap<&'static str, &'static str>);

impl Names for Promoted {
    fn value(&self, name: &Name) -> Option<&str> {
        self.0.get(name.text()).copied()
    }

    fn absent(&self, name: &Name) -> String {
        format!("nothing promoted {name}")
    }
}

fn orders() -> Promoted {
    Promoted(BTreeMap::from([
        ("m.MessageType", "Order"),
        ("m.Amount", "1500"),
        ("m.Price", "1500.75"),
        ("m.Customer", "EU-0042"),
        ("m.Urgent", "true"),
        ("stream.http.header[\"x-channel\"]", "web"),
    ]))
}

fn truth(text: &str) -> Truth {
    condition(text)
        .expect("the condition should parse")
        .evaluate(&orders())
}

#[test]
fn a_whole_filter_decides_with_its_reasons() {
    let filter = "m.MessageType == \"Order\" && !(m.Amount > 1000) && \
                  stream.http.header[\"x-channel\"] == \"web\"";
    assert_eq!(
        truth(filter),
        Truth::False("m.Amount > 1000 holds".to_string())
    );
    assert!(truth(&filter.replace("1000", "2000")).holds());
}

#[test]
fn every_comparison_says_why_it_failed() {
    for (text, why) in [
        (
            "m.MessageType == \"Invoice\"",
            "m.MessageType is \"Order\", not \"Invoice\"",
        ),
        ("m.MessageType != \"Order\"", "m.MessageType is \"Order\""),
        ("m.Amount < 900", "m.Amount is 1500, which is not under 900"),
        ("m.Amount <= 900", "m.Amount is 1500, which is over 900"),
        (
            "m.Price > 2000",
            "m.Price is 1500.75, which is not over 2000",
        ),
        ("m.Amount >= 2000", "m.Amount is 1500, which is under 2000"),
        (
            "m.Customer.starts_with(\"US\")",
            "m.Customer is \"EU-0042\", which does not start with \"US\"",
        ),
        (
            "m.Customer.ends_with(\"43\")",
            "m.Customer is \"EU-0042\", which does not end with \"43\"",
        ),
        (
            "m.Customer.contains(\"%\")",
            "m.Customer is \"EU-0042\", which does not contain \"%\"",
        ),
        (
            "matches!(m.Amount, 1 | 2)",
            "m.Amount is \"1500\", which is none of 1 | 2",
        ),
        (
            "!matches!(m.Amount, 1500)",
            "matches!(m.Amount, 1500) holds",
        ),
        ("m.Region.is_some()", "nothing promoted m.Region"),
        ("m.Customer.is_none()", "m.Customer is \"EU-0042\""),
    ] {
        assert_eq!(truth(text), Truth::False(why.to_string()), "{text}");
    }
}

#[test]
fn the_literals_kind_is_the_kind_read() {
    for text in [
        // "1500" read as an integer is over 900; read as text it is not.
        "m.Amount > 900",
        "!(m.Amount > \"900\")",
        "m.Price > 1500",
        "m.Price > 1500.5",
        "m.Price == 1500.750",
        "m.Urgent == true && m.Customer.contains(\"-00\")",
        "matches!(m.Amount, 1500 | 7) && !matches!(m.MessageType, \"Invoice\")",
        "m.Amount + 500 == 2000",
        "format!(\"{}!\", m.Customer) == \"EU-0042!\"",
    ] {
        assert!(truth(text).holds(), "{text}");
    }
}

#[test]
fn a_missing_value_is_unknown_never_a_silent_false() {
    let region = || Truth::Unknown("nothing promoted m.Region".to_string());
    for text in [
        "m.Region == \"SE\"",
        "!(m.Region == \"SE\")",
        "m.Region != \"SE\"",
        "m.Region.starts_with(\"S\")",
        "matches!(m.Region, \"SE\")",
        "m.MessageType == \"Order\" && m.Region == \"SE\"",
        "!(m.Region == \"SE\" && m.MessageType == \"Order\")",
    ] {
        assert_eq!(truth(text), region(), "{text}");
    }
    assert_eq!(
        truth("m.Customer > 5"),
        Truth::Unknown("m.Customer is \"EU-0042\", which is not a number".to_string())
    );
    assert_eq!(
        truth("matches!(m.Customer, 5)"),
        Truth::Unknown("m.Customer is \"EU-0042\", which is not a number".to_string())
    );
    assert_eq!(
        truth("m.MessageType == \"Invoice\" && m.Region == \"SE\""),
        Truth::False("m.MessageType is \"Order\", not \"Invoice\"".to_string())
    );
    assert_eq!(
        truth("m.MessageType == \"Invoice\" || m.Region == \"SE\""),
        Truth::Unknown(
            "m.MessageType is \"Order\", not \"Invoice\"; and nothing promoted m.Region"
                .to_string()
        )
    );
    for text in [
        "m.MessageType == \"Order\" || m.Region == \"SE\"",
        "m.Region.is_none() && m.Region.unwrap_or(\"EU\") == \"EU\"",
    ] {
        assert!(truth(text).holds(), "{text}");
    }
}

#[test]
fn true_takes_everything_and_false_nothing() {
    assert!(truth("true").holds());
    assert_eq!(
        truth("false"),
        Truth::False("no condition was given".to_string())
    );
    assert_eq!(truth("!true"), Truth::False("true holds".to_string()));
}

#[test]
fn two_names_are_put_in_order_as_the_kind_one_of_them_says() {
    let names = Promoted(BTreeMap::from([
        ("m.Temperature", "9"),
        ("m.Limit", "10"),
        ("m.From", "2027-01-01"),
        ("m.To", "2027-02-01"),
    ]));
    for (text, holds) in [
        ("m.Temperature > m.Limit as f64", false),
        ("m.Temperature as f64 < m.Limit", true),
        ("m.From < format!(\"{}\", m.To)", true),
        ("m.From == m.To", false),
    ] {
        let condition = condition(text).expect("the condition should parse");
        assert_eq!(condition.holds(&names), holds, "{text}");
    }
}
