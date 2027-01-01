//! What the lexer splits a text into, and what it refuses.

use super::*;

const LEXED: &str = "every character should begin a token";

fn word(text: &str) -> Token {
    Token::Word(text.into())
}

fn refused(text: &str) -> String {
    tokenize(text)
        .expect_err("what begins no token should be refused")
        .message
}

#[test]
fn tokenizes_every_kind() {
    let decimal = |text: &str| Token::Decimal(Decimal::read(text).expect("a decimal"));
    let tokens = tokenize(
        "message.Type == \"O'Brien\" && !(x[0] >= 1_000) || y - 12.5 * 1e3::<f64> != r\"\\d\"",
    )
    .expect(LEXED);
    assert_eq!(
        tokens,
        [
            word("message"),
            Token::Sign("."),
            word("Type"),
            Token::Sign("=="),
            Token::Text("O'Brien".into()),
            Token::Sign("&&"),
            Token::Sign("!"),
            Token::Sign("("),
            word("x"),
            Token::Sign("["),
            Token::Integer(0),
            Token::Sign("]"),
            Token::Sign(">="),
            Token::Integer(1000),
            Token::Sign(")"),
            Token::Sign("||"),
            word("y"),
            Token::Sign("-"),
            decimal("12.5"),
            Token::Sign("*"),
            decimal("1000"),
            Token::Sign("::"),
            Token::Sign("<"),
            word("f64"),
            Token::Sign(">"),
            Token::Sign("!="),
            Token::Text("\\d".into()),
        ]
    );
}

#[test]
fn text_reads_as_rust_reads_it_and_writes_back_as_it_reads() {
    for (written, read) in [
        (r#""say \"hi\"""#, "say \"hi\""),
        (r#""a\nb\t\r\0\u{e5}\x41\\ \'""#, "a\nb\t\r\0åA\\ '"),
        (r##"r#"a "b" \d"#"##, r#"a "b" \d"#),
        ("r\"C:\\in\"", "C:\\in"),
        ("\"\"", ""),
    ] {
        assert_eq!(
            tokenize(written).expect(LEXED),
            [Token::Text(read.into())],
            "{written}"
        );
    }
    for text in [
        "say \"hi\"",
        r"C:\in",
        "a\\\"#b\"##c",
        "\u{1b}\n\\",
        "å",
        "",
    ] {
        assert_eq!(
            tokenize(&Quoted(text).to_string()).expect(LEXED),
            [Token::Text(text.into())],
            "{}",
            Quoted(text)
        );
    }
    assert_eq!(Quoted(r"^INV-(\d+)$").to_string(), r#"r"^INV-(\d+)$""#);
}

#[test]
fn a_sign_of_another_language_is_refused_with_the_one_there_is() {
    for (text, says) in [
        ("a = 1", "'=' at 2: what is equal is written =="),
        ("a <> 1", "'<>' at 2: what is not equal is written !="),
        ("a == 'x'", "text is in double quotes"),
        ("a & b", "written &&"),
        (
            "header:http.x == \"web\"",
            "'header:' at 6 names nothing; what it reads is written \
             stream.http.header[\"x-channel\"]",
        ),
        ("regex:A", r#"message.OrderNo.regex(r"^INV-(\d+)$")"#),
    ] {
        assert!(refused(text).contains(says), "{text}: {}", refused(text));
    }
}

#[test]
fn refuses_what_begins_no_token_and_says_where() {
    assert!(refused("a ? 1").contains("'?' at 2"));
    assert!(refused("\"open").contains("unterminated text at 0"));
    assert!(refused("r#\"open\"").contains("unterminated text at 0"));
    assert!(refused("r#x").contains("raw text is"));
    assert!(refused(r#""\d""#).contains(r"\d at 1 is no escape"));
    assert!(refused(r#""\u{110000}""#).contains("no escape"));
    assert!(refused("99999999999999999999").contains("too large for an integer"));
    assert!(refused("1e999").contains("too large for a decimal"));
    assert!(refused("12ab").contains("12ab at 0 is no number"));
}

#[test]
fn multibyte_whitespace_and_letters_lex_without_panic() {
    assert_eq!(
        tokenize("naïve\u{a0}==\u{3000}\"Zoë 名前\"\u{2003}&&\u{a0}größer").expect(LEXED),
        [
            word("naïve"),
            Token::Sign("=="),
            Token::Text("Zoë 名前".into()),
            Token::Sign("&&"),
            word("größer"),
        ]
    );
    assert!(tokenize("a == 1\u{a0}€").is_err());
}
