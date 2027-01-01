//! Which property of a Message Context a name reads, and the name that
//! reads a property: the one place the two meet (the owner, 2026-12-31:
//! *Context properties belong where they belong*).
//!
//! A Message Context is one table of properties. What the incoming stream
//! had, and what Xmip concluded of it — its headers, its file, its media
//! type, who sent it — is the `XmipStream`'s and is read as `stream.…`; what
//! the Message says, what Promotion or an Assignment added, is the
//! `XmipMessage`'s and is read as `message.…`. A name that asks the wrong one is
//! refused with the right one.

use super::lexer::is_word;
use super::name::{Name, Step};
use context::property;

/// The root of what the incoming stream had.
pub const STREAM: &str = "stream";
/// The root of what the Message says and is.
pub const MESSAGE: &str = "message";
/// The root of a Work Process's own values.
pub const WORK_PROCESS: &str = "workprocess";
/// The root of where the Message is going and why.
pub const JOURNEY: &str = "journey";

/// What a Message knows of itself, which is in no Context: a promoted
/// property of the same word is read in brackets, `message["size"]`.
pub const OWN_WORDS: [&str; 7] = [
    "size",
    "generation",
    "created_by",
    "priority",
    "durability",
    "id",
    "section",
];

/// What a Xmip Journey knows of itself, which no Xmip Subscription declares: a
/// context property of a Xmip Journey has another name.
pub const JOURNEY_WORDS: [&str; 5] = ["origin", "subscription", "previous", "send_port", "depth"];

/// A property under a short name of its own, and what it is kept under.
const SHORT: [(&str, &str); 4] = [
    ("media-type", property::PAYLOAD_TYPE),
    ("encoding", property::PAYLOAD_ENCODING),
    ("party.sender", property::PARTY),
    ("party.receiver", property::PARTY_RECEIVER),
];

/// What Xmip concluded of an arrival: kept under `xmip.` and these.
const CONCLUDED: [&str; 5] = [
    "transport",
    "message",
    "identity",
    "arriving",
    "arrival-time",
];

/// The property of a Message Context `name` reads.
///
/// # Errors
/// `name` reads no property of a Context, or one of the other's, in words
/// that say what does and leave the name out.
pub fn context_key(name: &Name) -> Result<String, String> {
    match name.root() {
        STREAM => of_stream(name),
        MESSAGE => of_message(name),
        root => Err(format!(
            "{root} holds no property of a Message Context; {STREAM} and {MESSAGE} do"
        )),
    }
}

fn of_stream(name: &Name) -> Result<String, String> {
    let words = name
        .steps()
        .iter()
        .map(|step| match step {
            // A protocol's own word is written with hyphens, and a word of
            // an expression has none: smtp.mail-from is stream.smtp.mail_from.
            Step::Property(word) => Some(word.replace('_', "-")),
            Step::Key(text) => Some(text.clone()),
            Step::Number(_) | Step::Read { .. } | Step::Count => None,
        })
        .collect::<Option<Vec<String>>>()
        .ok_or("what a stream had is read by name, as in stream.file.name")?;
    if let [protocol, header, called] = words.as_slice()
        && header == "header"
    {
        return Ok(property::header(protocol, called));
    }
    let key = words.join(".");
    if let Some((_, kept)) = SHORT.iter().find(|(short, _)| *short == key) {
        return Ok((*kept).to_string());
    }
    match words.first().map(String::as_str) {
        Some("party") => Err(
            "the parties of a stream are stream.party.sender and stream.party.receiver".to_string(),
        ),
        Some(first) if CONCLUDED.contains(&first) => Ok([property::OWN, &key].concat()),
        _ => Ok(key),
    }
}

fn of_message(name: &Name) -> Result<String, String> {
    if let Some(Step::Property(word)) = name.steps().first()
        && OWN_WORDS.contains(&word.as_str())
    {
        return Err(format!(
            "it is what a Message knows of itself, and nothing here reads it; a property \
             promoted under that name is message[\"{word}\"]"
        ));
    }
    let Some(key) = name.key() else {
        return Err("nothing here reads it".to_string());
    };
    let read = context_name(&key);
    if read.root() == MESSAGE {
        return Ok(key.into_owned());
    }
    Err(format!("it is the XmipStream's: {read}"))
}

/// The name that reads the property a Message Context keeps under `key`.
#[must_use]
pub fn context_name(key: &str) -> Name {
    let stream = |key: &str| {
        let steps = key
            .split('.')
            .map(|word| {
                let written = word.replace('-', "_");
                if is_word(&written) && !word.contains('_') {
                    Step::Property(written)
                } else {
                    Step::Key(word.to_string())
                }
            })
            .collect();
        Name::new(STREAM, steps)
    };
    if let Some((protocol, called)) = property::header_of(key) {
        return Name::new(
            STREAM,
            vec![
                Step::Property(protocol.replace('-', "_")),
                Step::Property("header".to_string()),
                Step::Key(called.to_string()),
            ],
        );
    }
    if let Some(parameter) = key.strip_prefix(property::HTTP_QUERY_PREFIX) {
        return Name::new(
            STREAM,
            vec![
                Step::Property("http".to_string()),
                Step::Property("query".to_string()),
                Step::Key(parameter.to_string()),
            ],
        );
    }
    if let Some((short, _)) = SHORT.iter().find(|(_, kept)| *kept == key) {
        return stream(short);
    }
    if let Some(concluded) = key.strip_prefix(property::OWN) {
        return stream(concluded);
    }
    let debatched = [
        property::DEBATCH_MESSAGE,
        property::DEBATCH_POSITION,
        property::DEBATCH_COUNT,
    ];
    if property::ALL.contains(&key) && !debatched.contains(&key) {
        return stream(key);
    }
    let words: Vec<&str> = key.split('.').collect();
    let own = words.first().is_some_and(|word| OWN_WORDS.contains(word));
    if own || !words.iter().all(|word| is_word(word)) {
        return Name::new(MESSAGE, vec![Step::Key(key.to_string())]);
    }
    let steps = words
        .into_iter()
        .map(|word| Step::Property(word.to_string()))
        .collect();
    Name::new(MESSAGE, steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(
        clippy::unwrap_in_result,
        reason = "a name that does not parse fails the test; the Result is the key's"
    )]
    fn key(text: &str) -> Result<String, String> {
        context_key(&Name::parse(text).expect("the name should parse"))
    }

    #[test]
    fn a_name_reads_one_property_and_the_property_gives_the_name_back() {
        let transport = [property::OWN, "transport.identity"].concat();
        for (name, property) in [
            ("message.Amount", "Amount"),
            ("message.order.id", "order.id"),
            ("message[\"Ship To\"]", "Ship To"),
            ("message[\"size\"]", "size"),
            ("message.debatch.position", property::DEBATCH_POSITION),
            ("stream.file.name", "file.name"),
            ("stream.http.method", "http.method"),
            ("stream.http.header[\"x-channel\"]", "http.header.x-channel"),
            ("stream.http.query[\"tenant_id\"]", "http.query.tenant_id"),
            ("stream.smtp.mail_from", "smtp.mail-from"),
            ("stream.source.uri", "source.uri"),
            ("stream.media_type", property::PAYLOAD_TYPE),
            ("stream.encoding", property::PAYLOAD_ENCODING),
            ("stream.party.sender", property::PARTY),
            ("stream.party.receiver", property::PARTY_RECEIVER),
            ("stream.transport.identity", &transport),
            ("stream.arriving", property::ARRIVING),
            ("stream.arrival_time", property::ARRIVAL_TIME),
            ("stream.file.modified", property::FILE_MODIFIED),
            ("stream.identity.misaligned", property::MISALIGNED),
        ] {
            assert_eq!(key(name), Ok(property.to_string()), "{name}");
            assert_eq!(context_name(property).text(), name);
        }
        for known in property::ALL {
            let name = context_name(known);
            if *known != property::HTTP_QUERY_PREFIX {
                assert_eq!(context_key(&name), Ok((*known).to_string()), "{name}");
            }
        }
    }

    #[test]
    fn a_header_is_found_as_its_protocol_compares_it() {
        assert_eq!(
            key("stream.http.header[\"X-Channel\"]"),
            key("stream.http.header[\"x-channel\"]")
        );
        assert_ne!(
            key("stream.kafka.header[\"Trace-Id\"]"),
            key("stream.kafka.header[\"trace-id\"]")
        );
    }

    #[test]
    fn a_property_asked_of_the_wrong_one_is_refused_with_the_right_one() {
        for (name, says) in [
            ("message.file.name", "is the XmipStream's: stream.file.name"),
            ("message[\"xmip.party\"]", "stream.party.sender"),
            ("message.size", "message[\"size\"]"),
            ("message.edi(\"UNH/2/1\")", "nothing here reads it"),
            ("stream.party.owner", "stream.party.receiver"),
            ("stream.file.len()", "read by name"),
            ("journey.depth", "journey holds no property"),
        ] {
            let refused = key(name).expect_err("it should be refused");
            assert!(refused.contains(says), "{name}: {refused}");
        }
    }
}
