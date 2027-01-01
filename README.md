# xmip-core-expression

Xmip's one expression language (ADR-0066 clause 2): the grammar a
Subscription's filter and a Work Process's decisions are written in, and a
Transform's conditions are to be, and what a Work Process keeps of its own
is computed in. A capability of its own, never a technology: routing forming a
Subscription uses it directly, and so do the Work Processes, the designer's
rows and the runtime, while it uses path (ADR-0066, amendment 2026-11-28;
the owner, 2026-11-28: *Expression is expression, used by routing forming a
subscription*). Who depends on it is `architecture.toml`'s to say.

```rust
message.MessageType == "Order" && !(message.Amount > 1000) && stream.http.header["x-channel"] == "web"
```

Written as Rust writes it (ADR-0046, amendments 2026-12-30 and 2026-12-31;
the owner, 2026-12-31: *it should be stream, message, journey. Context
properties belong where they belong*) and deliberately small. Each name
says what holds the value:

| Name | What it reads |
| --- | --- |
| `stream.file.name`, `stream.http.header["x-channel"]`, `stream.party.sender` | how the Xmip Stream came, and from whom |
| `message.Amount`, `message["Ship To"]` | a property of the Xmip Message, what Promotion added among them |
| `message.edi("UNH/2/1")`, `message.section[1].xpath("/Order/Total")` | a path into its content |
| `message.size`, `message.section[0].contract` | what the Xmip Message is |
| `journey.subscription`, `journey.send_port`, `journey.depth`, `journey.Region` | the Xmip Journey it is on, in a Work Process and a Correlation's key |
| `workprocess.Delivered` | a value the Work Process's Instance keeps |

A word alone is no name. What may be done with one:

- **Comparing**: `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `!`,
  parentheses and `matches!(message.Country, "SE" | "NO")`, which takes
  literals.
- **Text**, in double quotes or raw as `r"…"`: `.starts_with("INV")`,
  `.ends_with(".xml")`, `.contains("urgent")`, `.regex(r"^INV-(\d+)$")` and
  `format!("{}-{}", message.Country, message.Number)`.
- **What may be missing**: `.is_some()`, `.is_none()`, `.or(message.Nick)`
  and `.unwrap_or("EU")`. Nobody unwraps first: what is missing makes a
  comparison unknown, and unknown does not match.
- **Numbers**: `1_000`, `1000.50`, `+ - * /`, `as i64`, `as f64` and
  `.parse::<f64>()`. A decimal is an `f64`: right for comparing an amount,
  not exact for adding amounts up.
- **Two names**: `==` and `!=` compare them as text. Which comes first takes a
  kind: `message.Temperature > message.Limit as f64` for numbers,
  `message.From < format!("{}", message.To)` for text. Without one it is
  refused, since as text 9 comes after 10.

No loops, no functions of the user's own, no input or output. A form of SQL
(Structured Query Language) is refused with the one there is: `and` with
`&&`, `=` with `==`.

`Expression::parse` parses once and checks every part's kind — a name takes
the kind of what it meets, so `message.Amount > 1000` reads a number — and
`evaluate` decides the tree over any `Names` without parsing again, in three
truths: a value that is not there is *unknown* with its reason,
never a silent false. `Computed` is a value on its own, compiled and checked
the same way. A `Condition` prints as the one canonical spelling a designer
writes back; an `Expression` keeps the text it was read from, and is read
from and written to configuration as that text. Measured on a release
build, 2027-01-01: the line above compiles in about 3 µs and is decided in
about 0.1 µs.

## Responsibility

- The grammar, its one parse and its kinds, checked once as the text is
  compiled, never at a Message.
- The tree (`Condition`, `Operand`, `Value`) and its one canonical text, so
  a designer's rows are a view of it.
- Deciding a condition (`Truth`) and computing a value (`Computed`) over
  whatever reads names (`Names`).

## Exclusions

- **Where a name's value comes from.** A reader hands the text through
  `Names`: route's promoted properties, an attribute rule's attributes, a
  Work Process Instance's values. Which technology reads a name is route's (`route::compile`,
  ADR-0046).
- **Addressing content.** A Path is `xmip-core-path`'s and its
  technologies'; a filter's `message.edi("…")` is a Path compiled by path's
  engine in route's `content` technology, never here.
- **A route technology.** There is none for this language: a filter is
  itself one expression (ADR-0046, amendment 2026-09-26).
- **FHIRPath**, which stays a language of its own in path (ADR-0044); the
  two share path's parser `cursor` and nothing else.

## Dependencies

`xmip-core-path`, for the parser cursor; `xmip-core-contract`, for the error
a refusal is; `xmip-core-library-codec`, whose character reader the lexer
reads through; and `serde`. Path never depends on this crate, so the
dependency points one way.

## Build and test

Inside the estate, as a member of its one Cargo workspace:

```powershell
cargo test --package xmip-core-expression
```
