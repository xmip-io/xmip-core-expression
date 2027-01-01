//! What the grammar reads, prints back and refuses.

use super::*;
use std::assert_matches;

const PARSED: &str = "the condition should parse";

/// `text`'s canonical spelling; `m.` stands for `message.` in both.
fn parsed(text: &str) -> String {
    condition(&text.replace("m.", "message."))
        .expect(PARSED)
        .to_string()
        .replace("message.", "m.")
}

fn refused(text: &str) -> String {
    condition(text)
        .expect_err("what the grammar does not have should be refused")
        .message
}

#[test]
fn a_whole_filter_reads_and_prints_back_as_written() {
    let filter = "message.MessageType == \"Order\" && !(message.Amount > 1000) && \
                  stream.http.header[\"x-channel\"] == \"web\"";
    let read = condition(filter).expect(PARSED);
    let Condition::All(parts) = &read else {
        panic!("&& at the top: {read:?}");
    };
    assert_eq!(parts.len(), 3);
    assert_matches!(parts[1], Condition::Not(_));
    assert_eq!(read.to_string(), filter);
}

/// Every row of the page the owner approved, 2026-12-31.
#[test]
fn every_form_of_the_approved_page_prints_back_as_written() {
    for text in [
        "message.MessageType == \"Order\" && message.Amount > 1000",
        "message.edi(\"UNH/2/1\") == \"ORDERS\" && message.edi(\"UNB/3/1\") == \"PARTY-A\"",
        "message.Country != \"SE\"",
        "message.Amount > 1000.5",
        "message.A == 1 || message.B == 2",
        "!(message.A == 1)",
        "matches!(message.Country, \"SE\" | \"NO\")",
        "!matches!(message.Country, \"SE\" | \"NO\")",
        "message.Name.starts_with(\"INV\")",
        "message.Name.ends_with(\".xml\")",
        "message.Name.contains(\"urgent\")",
        "format!(\"{}-{}\", message.Country, message.Number) == \"SE-7\"",
        "message.Decision.is_some()",
        "message.Decision.is_none()",
        "message.Region.unwrap_or(\"EU\") == \"EU\"",
        "message.Middle.or(message.Nick).unwrap_or(\"none\") != \"none\"",
        "stream.http.method == \"POST\" && stream.http.query[\"tenant\"] == \"a\"",
        "stream.party.sender == stream.party.receiver",
        "message.section.len() > 1 && message.section[0].contract == \"Order\"",
        r#"message.OrderNo.regex(r"^INV-(\d+)$") == 12345"#,
        "workprocess.Accepted >= workprocess.Ordered as f64",
        "message.Total.parse::<f64>() / message.Lines as f64 > 2.5",
    ] {
        assert_eq!(condition(text).expect(PARSED).to_string(), text);
    }
}

#[test]
fn precedence_is_rusts() {
    assert_eq!(
        parsed("m.a == 1 || m.b == 2 && m.c == 3"),
        "m.a == 1 || (m.b == 2 && m.c == 3)"
    );
    for text in [
        "(m.a == 1 || m.b == 2) && m.c == 3",
        "!(m.a == 1) && m.b == 2",
        "!(m.a == 1 && m.b == 2)",
        "!!m.a.is_some()",
        "m.a + m.b * m.c == 7",
        "(m.a + m.b) * m.c == 7",
        "m.a - (m.b - m.c) == 0",
        "-m.a == -5",
        "m.a == -9223372036854775808",
        "m.a == -0.5",
    ] {
        assert_eq!(parsed(text), text);
    }
}

#[test]
fn a_group_in_parentheses_stays_a_group_and_a_chain_is_one() {
    let nested = condition("x.a == 1 && (x.b == 2 && x.c == 3)").expect(PARSED);
    assert_matches!(&nested, Condition::All(parts) if parts.len() == 2);
    let flat = condition("x.a == 1 && x.b == 2 && x.c == 3").expect(PARSED);
    assert_matches!(&flat, Condition::All(parts) if parts.len() == 3);
    assert_eq!(nested.to_string(), "x.a == 1 && (x.b == 2 && x.c == 3)");
}

#[test]
fn other_spellings_read_as_the_canonical_one() {
    assert_eq!(parsed("m.a>=1_000"), "m.a >= 1000");
    assert_eq!(parsed("m.a > 1000.50"), "m.a > 1000.5");
    assert_eq!(parsed("m.a == - 5"), "m.a == -5");
    assert_eq!(parsed("(false)"), "false");
    assert_eq!(parsed("!true"), "!true");
    assert_eq!(parsed("m.a == r\"x\""), "m.a == \"x\"");
    assert_eq!(parsed("m.a == \"\\\\d\""), "m.a == r\"\\d\"");
    assert_eq!(parsed("matches!( m.a ,1|-2, )"), "matches!(m.a, 1 | -2)");
}

/// SQL's words and signs are each refused with the form there is.
#[test]
fn a_form_of_sql_is_refused_with_the_one_there_is() {
    for (text, says) in [
        ("message.A == 1 and message.B == 2", "'and' is written &&"),
        ("message.A == 1 OR message.B == 2", "'OR' is written ||"),
        ("not message.A == 1", "'not' is written !( )"),
        ("message.A in (\"SE\", \"NO\")", "'in' is written matches!("),
        ("message.A like \"INV%\"", "'like' is written .starts_with("),
        ("exists message.A", "'exists' is written .is_some()"),
        (
            "message.A is null",
            "'is' is written .is_some() or .is_none()",
        ),
        (
            "coalesce(message.A, 1) == 1",
            "'coalesce' is written .unwrap_or(",
        ),
        ("message.A == null", "'null' is written .is_none()"),
        ("message.A = 1", "written =="),
        ("message.A <> 1", "written !="),
        ("message.A == 'x'", "double quotes"),
        ("party:sender == \"x\"", "stream.party.sender"),
        (
            "Amount > 1000",
            "Amount stands alone; an expression says what holds it, as in message.Amount",
        ),
    ] {
        assert!(refused(text).contains(says), "{text}: {}", refused(text));
    }
}

#[test]
fn a_value_where_a_condition_belongs_and_the_reverse_are_refused() {
    assert_eq!(
        refused("message.Urgent"),
        "expression: message.Urgent is a value where a condition belongs; compare it, as in \
         message.Urgent == true"
    );
    assert!(refused("x.a == 1 && x.b").contains("x.b is a value"));
    assert!(refused("!x.a == 1").contains("in parentheses, as in !(x.a == 1)"));
    assert!(refused("(x.a == 1) == true").contains("is a condition where a value belongs"));
    assert!(refused("(x.a == 1).is_some()").contains("where a value belongs"));
    assert!(refused("x.a || \"-\" || x.b == \"\"").contains("x.a is a value"));
}

#[test]
fn what_the_grammar_does_not_have_is_refused() {
    for (text, says) in [
        ("", "needs a condition"),
        ("x.a ==", "found the end"),
        ("x.a == 1 x.b == 2", "unexpected 'x'"),
        ("x.a == 1 == 2", "unexpected '=='"),
        ("(x.a == 1", "expected ')'"),
        ("length(x.a) == 1", "length(…) is nothing an expression has"),
        ("x.a == 9223372036854775808", "too large"),
        ("x.a == -9223372036854775809", "too small"),
        ("x. == 1", "expected a property"),
        ("x[a] == 1", "in brackets is a number"),
        ("x.a.trim() == \"\"", ".trim("),
        ("x.a.or(x.b).size == 1", ".size follows no name"),
        ("x.a.or(\"EU\") == \"EU\"", ".unwrap_or(\"EU\")"),
        ("x.a.parse::<u8>() == 1", "expected i64, f64 or bool"),
        ("x.a as String == \"\"", "expected i64, f64 or bool"),
        ("matches!(x.a, x.b)", "values written out"),
        ("format!(\"{}\") == \"\"", "1 places {} and 0 values"),
        ("format!(\"{a}\") == \"\"", "a brace itself is doubled"),
    ] {
        assert!(refused(text).contains(says), "{text}: {}", refused(text));
    }
}

#[test]
fn a_value_and_alternatives_parse_on_their_own() {
    let value = operand("message.a + 1").expect("a value should parse");
    assert_eq!(value.to_string(), "message.a + 1");
    assert!(operand("message.a == 1").is_err());
    let list = alternatives("\"EU\" | \"US\"").expect("alternatives should parse");
    assert_eq!(list.len(), 2);
    assert!(alternatives("").is_err());
}
