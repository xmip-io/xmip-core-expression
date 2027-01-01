//! An expression as a whole: its text, its tree, and a document holding it.

use super::*;

const WHOLE: &str = "message.MessageType == \"Order\" && !(message.Amount > 1000) && \
                     stream.http.header[\"x-channel\"] == \"web\"";

const COMPILED: &str = "the expression should compile";

#[test]
fn an_expression_keeps_its_text_and_compares_by_its_tree() {
    let written = "message.MessageType==\"Order\"  &&  message.Amount>1_000";
    let canonical = "message.MessageType == \"Order\" && message.Amount > 1000";
    let spaced = Expression::parse(written).expect(COMPILED);
    assert_eq!(spaced.text(), written);
    assert_eq!(spaced.canonical(), canonical);
    assert_eq!(spaced, Expression::parse(canonical).expect(COMPILED));
    let whole = Expression::parse(WHOLE).expect(COMPILED);
    let names: Vec<&str> = whole.names().into_iter().map(Name::text).collect();
    assert_eq!(
        names,
        [
            "message.Amount",
            "message.MessageType",
            "stream.http.header[\"x-channel\"]"
        ]
    );
    assert_eq!(Expression::everything().text(), "true");
}

/// `holds` decides what `evaluate` does, over every kind of condition.
#[test]
fn whether_it_holds_is_what_it_evaluates_to() {
    struct One;
    impl Names for One {
        fn value(&self, name: &Name) -> Option<&str> {
            (name.text() == "m.Amount").then_some("1500")
        }
    }
    for text in [
        "true",
        "m.Amount > 1000",
        "!(m.Amount > 1000)",
        "m.Region == \"SE\"",
        "!(m.Region == \"SE\")",
        "m.Region == \"SE\" || m.Amount == 1500",
        "m.Region == \"SE\" || m.Amount == 1",
        "m.Region == \"SE\" && m.Amount == 1",
        "matches!(m.Amount, 1 | 1500)",
        "!matches!(m.Amount, 1 | 1500)",
        "m.Amount.starts_with(\"15\")",
        "!m.Amount.starts_with(\"15\")",
        "m.Amount.is_some()",
        "m.Amount.is_none()",
        "m.Region.is_some()",
        "m.Region > 1 + 1",
    ] {
        let compiled = Expression::parse(text).expect(COMPILED);
        assert_eq!(
            compiled.holds(&One),
            compiled.evaluate(&One).holds(),
            "{text}"
        );
    }
}

/// In TOML an expression stands in single quotes, so none of its own is
/// escaped.
#[test]
fn it_is_read_and_written_as_its_text_and_refused_when_it_does_not_compile() {
    #[derive(Debug, Deserialize, Serialize)]
    struct Holder {
        filter: Expression,
    }

    let written = "filter = 'message.edi(\"UNH/2/1\")==\"ORDERS\"'\n";
    let holder: Holder =
        toml::from_str(written).expect("a document with an expression should read");
    assert_eq!(
        holder.filter.canonical(),
        "message.edi(\"UNH/2/1\") == \"ORDERS\""
    );
    assert_eq!(
        toml::to_string(&holder).expect("a document with an expression should be written"),
        written
    );
    let refused = toml::from_str::<Holder>("filter = 'message.Amount > \"x\" + 1'")
        .expect_err("arithmetic on text should be refused");
    assert!(refused.to_string().contains("arithmetic"), "{refused}");
}

#[test]
fn a_prefix_matches_only_what_it_says() {
    struct Party(&'static str);
    impl Names for Party {
        fn value(&self, _: &Name) -> Option<&str> {
            Some(self.0)
        }
    }
    for (prefix, value, holds) in [
        ("a_b", "a_bc", true),
        ("a_b", "axbc", false),
        ("100%", "100%-off", true),
        ("100%", "1000", false),
        (r"C:\in", r"C:\in\x", true),
        (r"C:\in", r"C:xin", false),
    ] {
        let name = Operand::Name(Name::of("identity", "party"));
        let starts =
            Expression::from_condition(Condition::starts_with(name, prefix)).expect(COMPILED);
        assert_eq!(starts.holds(&Party(value)), holds, "{prefix} {value}");
        assert_eq!(
            Expression::parse(starts.text()).expect(COMPILED),
            starts,
            "{prefix}"
        );
    }
}

#[test]
fn a_tree_compiles_with_its_canonical_text() {
    const PARSED: &str = "the condition should parse";
    let condition = parser::condition(WHOLE).expect(PARSED);
    let compiled = Expression::from_condition(condition).expect(COMPILED);
    assert_eq!(compiled.text(), WHOLE);
    let wrong = parser::condition("message.A > 1 + \"x\"").expect(PARSED);
    assert!(Expression::from_condition(wrong).is_err());
}
