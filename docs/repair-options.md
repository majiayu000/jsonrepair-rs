# Repair Options

`jsonrepair-rs` defaults to forgiving repair behavior for LLM output, copied JS
objects, markdown-fenced JSON, and other JSON-like input.

Use `RepairOptions` when the caller needs an explicit policy.

## Default Policy

```rust
use jsonrepair_rs::{jsonrepair_with_options, RepairOptions};

fn main() -> Result<(), jsonrepair_rs::JsonRepairError> {
    let repaired = jsonrepair_with_options(
        "{name: 'Ada', active: True}",
        RepairOptions::default(),
    )?;
    assert_eq!(repaired, r#"{"name": "Ada", "active": true}"#);
    Ok(())
}
```

`RepairOptions::default()` is equivalent to `jsonrepair(input)`.

## Strict Mode

Strict mode returns valid JSON unchanged and rejects input that would require
repair:

```rust
use jsonrepair_rs::{jsonrepair_with_options, JsonRepairErrorKind, RepairOptions};

fn main() -> Result<(), jsonrepair_rs::JsonRepairError> {
    let valid = r#"{"name": "Ada", "active": true}"#;
    assert_eq!(
        jsonrepair_with_options(valid, RepairOptions::strict())?,
        valid
    );

    let err = jsonrepair_with_options("{name: 'Ada'}", RepairOptions::strict())
        .unwrap_err();
    assert_eq!(err.kind, JsonRepairErrorKind::StrictModeViolation);
    Ok(())
}
```

Use strict mode when accepting user input that should already be JSON, or when a
caller needs to distinguish "valid as submitted" from "repairable but
non-standard."

## Comment Markers and Unquoted Escapes

Two independent options address content in malformed tool-call arguments:

| Builder method | Default | Effect when enabled |
| --- | --- | --- |
| `with_preserve_comment_markers(true)` | `false` | Disable comment stripping throughout the input and preserve embedded slashes and `#`, `//` and `/* ... */` content in unquoted strings. An initial single slash still uses regex repair. |
| `with_decode_unquoted_escapes(true)` | `false` | Interpret complete JSON escapes in unquoted strings, including keys. |

For example, preserve a Markdown heading while keeping backslashes literal:

```rust
use jsonrepair_rs::{jsonrepair_with_options, RepairOptions};

fn main() -> Result<(), jsonrepair_rs::JsonRepairError> {
    let options = RepairOptions::new().with_preserve_comment_markers(true);
    assert_eq!(
        jsonrepair_with_options(r##"{"plan": # Title\nSub"}"##, options)?,
        r##"{"plan": "# Title\\nSub"}"##,
    );
    assert_eq!(
        jsonrepair_with_options(r#"{"path": C:\new\table.txt}"#, options)?,
        r#"{"path": "C:\\new\\table.txt"}"#,
    );
    Ok(())
}
```

Enable escape decoding separately when the caller intends literal `\n` input
to become a newline in the parsed value:

```rust
use jsonrepair_rs::{jsonrepair_with_options, RepairOptions};

fn main() -> Result<(), jsonrepair_rs::JsonRepairError> {
    let options = RepairOptions::new()
        .with_preserve_comment_markers(true)
        .with_decode_unquoted_escapes(true);
    assert_eq!(
        jsonrepair_with_options(r##"{"plan": # Title\nSub"}"##, options)?,
        r##"{"plan": "# Title\nSub"}"##,
    );
    Ok(())
}
```

Escape decoding recognizes `\"`, `\\`, `\/`, `\b`, `\f`, `\n`, `\r`, `\t` and
complete `\uXXXX` escapes. Invalid or incomplete escapes stay literal; lone or
mismatched Unicode surrogates return `InvalidUnicode`, as in quoted strings.
Escaped quotes inside an unquoted token become content rather than terminating
the token. Properly quoted strings retain their existing behavior.

**Escape decoding also interprets the `\n` and `\t` in `C:\new\table.txt`.**
Leave it disabled for literal paths. The parser cannot determine whether an
unquoted backslash is intended as data or an escape.

Comment preservation disables comment syntax globally. Embedded slashes such as
`foo/bar` remain content; a value starting with a single slash, such as `/a,b/g`,
retains the existing regex repair behavior, including inside wrappers.

With preservation enabled, an unquoted value beginning with raw `//` or a
recognized URL scheme such as `https://` retains URL `+`, `;` and parentheses.
JSON delimiters and closing quotes still end the URL token when its parentheses
are unbalanced. Ordinary non-URL text ends the URL-specific delimiter exception;
with escape decoding enabled, a decoded non-URL character such as `\u0020` also
ends that exception. Escaped quotes remain token content.

Escape decoding interprets content within an unquoted token; it does not
reinterpret decoded content as new syntax. In particular, raw `https:\/\/` and
`\/\/` prefixes do not activate URL recognition. An unquoted
`{url:https:\/\/example.com/a+b;c}` still returns an error because `+` and `;`
keep their ordinary delimiter meanings. Use a raw URL prefix or a quoted JSON
string for that input.

The options do not recover arbitrary malformed arguments or enable actual
multiline unquoted strings: a real line break still ends an unquoted token.
Strict mode takes precedence over both options and continues to reject input
requiring repair with the same behavior as `RepairOptions::strict()`.

## Supported Helpers

Options are available on the string, writer, reader-to-writer, and serde helper
surfaces:

```rust
jsonrepair_with_options(input, options)
jsonrepair_to_writer_with_options(input, writer, options)
jsonrepair_reader_to_writer_with_options(reader, writer, options)
jsonrepair_value_with_options(input, options)
jsonrepair_parse_with_options::<T>(input, options)
```

The serde helpers require the `serde` feature.

## Future Policy Toggles

Further policy fields can be added without changing `jsonrepair(input)` callers.
Candidate toggles include:

- Python and JavaScript keywords
- markdown fences
- JSONP wrappers
- NDJSON aggregation
- non-finite numbers

Those toggles should be added only when each policy has representative tests and
clear default compatibility behavior.

## Input byte budget

Set `RepairOptions::new().with_max_input_bytes(1024 * 1024)` (or combine it with
the independent content options) to reject oversized input. Defaults remain
unlimited.

The limit counts UTF-8 bytes, including whitespace and a BOM, before repair.
String/writer/serde helpers return `JsonRepairErrorKind::InputTooLarge` through
their existing repair-error wrappers. Reader helpers return
`JsonRepairStreamError::InputTooLarge { limit }` and read at most `limit + 1`
bytes. They reject excess input instead of repairing a truncated prefix. Zero
is supported; an empty input still fails repair. The maximum `usize` limit does
not overflow the lookahead calculation.

No writer is called on byte-limit, read, or repair errors. A write error can
leave partial output. The reader still buffers the complete input and repaired
output and waits for EOF for an accepted input; the limit bounds input bytes,
not total memory or read time. Invalid UTF-8 below the limit is a `Read` error;
an oversized bounded buffer returns the byte-limit error before UTF-8 checking.
