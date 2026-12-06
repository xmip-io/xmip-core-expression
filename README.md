# xmip-core-expression

Xmip's one expression language (ADR-0066 clause 2): the grammar a
Subscription's filter and a Work Process's decisions are written in, and a
Transform's conditions are to be, and what a Work Process keeps of its own
is computed in. A capability of its own, never a technology: routing forming a
Subscription uses it directly, and so do the Work Processes, the designer's
rows and the runtime, while it uses path (ADR-0066, amendment 2026-11-28;
the owner, 2026-11-28: *Expression is expression, used by routing forming a
subscription*). Who depends on it is `architecture.toml`'s to say.

```text
MessageType = 'Order' and not Amount > 1000 and header:http.x-channel = 'web'
```

Shaped like the WHERE clause of SQL (Structured Query Language) and
deliberately small: names bare with
their source's prefix, or in double quotes; text in single quotes, a quote
doubled; 64-bit integers and `true`/`false`, no decimals; `=`, `<>` (`!=`
reads as it, `==` is refused), `<`, `<=`, `>`, `>=`, `[not] like` (with SQL's
`escape 'c'`; `Condition::starts_with` writes a prefix that matches only as
written), `[not] in (…)`, `exists` (and `is [not] null`), `and`, `or`,
`not`; `||`, `+ - * /` and `coalesce`. No loops, no functions of the user's
own, no input or output.

`Expression::parse` parses once and checks every part's kind — a name takes
the kind of what it meets, so `Amount > 1000` reads Amount as an integer —
and `evaluate` decides the tree over any `Names` without parsing again, in
SQL's three truths: a value that is not there is *unknown* with its reason,
never a silent false. `Computed` is a value on its own, compiled and checked
the same way. A `Condition` prints as the one canonical spelling a designer
writes back; an `Expression` keeps the text it was read from, and is read
from and written to configuration as that text. Measured on a release
build: the line above compiles in about 6 µs and is decided in under 2 µs.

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
  Work Process Instance's values. Which source reads a prefixed name is
  route's (`route::promote`, ADR-0046).
- **Addressing content.** A Path is `xmip-core-path`'s and its
  technologies'; a filter's `content:` name is a Path compiled by path's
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
