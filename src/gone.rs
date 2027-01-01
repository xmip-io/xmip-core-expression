//! The words and signs an expression is not written with, each with the one
//! it is: what a person who writes SQL, or wrote a filter before 2026-12-31,
//! is told (ADR-0046, amendment that day). Nothing here is read as anything;
//! each is refused, and the refusal says the form there is.

/// What is written instead of `word`, standing where a name or a value
/// belongs, where it is one an expression does not have.
pub(crate) fn word(word: &str) -> Option<&'static str> {
    const WORDS: [(&str, &str); 12] = [
        ("and", "&&"),
        ("or", "||"),
        ("not", "!( )"),
        ("in", "matches!(message.Country, \"SE\" | \"NO\")"),
        (
            "like",
            ".starts_with(\"…\"), .ends_with(\"…\") or .contains(\"…\")",
        ),
        ("exists", ".is_some() after the name"),
        ("is", ".is_some() or .is_none() after the name"),
        ("null", ".is_none() after the name"),
        ("coalesce", ".unwrap_or(\"…\") after the name"),
        (
            "escape",
            ".contains(\"…\"), which reads every character as itself",
        ),
        ("None", ".is_none() after the name"),
        ("Some", ".is_some() after the name"),
    ];
    WORDS
        .iter()
        .find(|(gone, _)| gone.eq_ignore_ascii_case(word))
        .map(|(_, written)| *written)
}

/// What is written instead of a name that opens with `prefix` and a colon.
pub(crate) fn prefix(prefix: &str) -> &'static str {
    match prefix {
        "header" => "stream.http.header[\"x-channel\"]",
        "content" => "message.edi(\"UNH/2/1\"), the path language its method",
        "contract" => "message.section[0].contract",
        "metadata" => "message.size",
        "party" => "stream.party.sender",
        "regex" => "message.OrderNo.regex(r\"^INV-(\\d+)$\")",
        "journey" => "journey.subscription",
        "evidence" => "identity.evidence[\"department\"]",
        _ => "message.OrderNo",
    }
}
