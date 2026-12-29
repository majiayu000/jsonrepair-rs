# Buffered Reader/Writer API

## Goal

Expose a stable Rust API for repairing JSON-like text from an input stream into
an output stream, so callers do not have to receive an owned repaired `String`
when they are already working with files, stdin/stdout, pipes, or other
`std::io` types.

## MVP API

```rust
pub fn jsonrepair_reader_to_writer<R, W>(
    reader: R,
    writer: &mut W,
) -> Result<(), JsonRepairStreamError>
where
    R: std::io::Read,
    W: std::io::Write + ?Sized;
```

The function accepts any sync `std::io::Read` and writes repaired JSON bytes to
any sync `std::io::Write`.

## Examples

File to file:

```rust,no_run
use jsonrepair_rs::jsonrepair_reader_to_writer;
use std::fs::{self, File};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut repaired = Vec::new();
    jsonrepair_reader_to_writer(File::open("broken.json")?, &mut repaired)?;
    fs::write("repaired.json", repaired)?;
    Ok(())
}
```

Reading and repair finish before the destination is opened. A read or repair
error leaves an existing file unchanged. A write error can still leave a partial
file.

stdin to stdout:

```rust,no_run
use std::io;
use jsonrepair_rs::jsonrepair_reader_to_writer;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let stdout = io::stdout();

    jsonrepair_reader_to_writer(stdin.lock(), &mut stdout.lock())?;
    Ok(())
}
```

## Error Model

`JsonRepairStreamError` separates these failure classes:

- `Read(std::io::Error)` when the source cannot be read as UTF-8 text.
- `InputTooLarge { limit }` when a configured input byte limit is exceeded.
- `Repair(JsonRepairError)` when the input cannot be repaired safely.
- `Write(std::io::Error)` when the destination cannot be written.

## Memory Behavior

The reader/writer interface fully buffers accepted input and repaired output.
It does not incrementally parse or emit JSON.

Current behavior:

1. Read the complete input stream into an internal `String`.
2. Copy the input into the repair parser's `Vec<char>` and run the parser.
3. Buffer the repaired output internally.
4. Write the repaired JSON to the destination.

This keeps behavior identical to `jsonrepair(input)` and avoids exposing a
partially repaired output on repair failure. It also means peak memory is still
proportional to input size plus repaired output size, including the parser's
additional character buffer (four bytes per Unicode scalar value, before
capacity overhead). Use `RepairOptions::with_max_input_bytes` for an input-byte
limit; the nesting limit alone does not impose one.

The reader must reach EOF before repair begins. Bound input size and read time
when using an untrusted source. Use `jsonrepair_reader_to_writer_with_options` with
`RepairOptions::new().with_max_input_bytes(limit)`: it reads at most `limit + 1`
bytes and rejects excess input with `InputTooLarge { limit }`. It never repairs
a silently truncated prefix. Input and output remain fully buffered; a byte
budget does not provide a deadline or a total-memory cap.

Byte-limit, read and repair errors do not call the writer, but `Write` errors can
leave partially written output. These helpers do not provide transactional file
replacement. Use a temporary destination and replace the target after successful
completion if partial writes would be harmful.

## Tool-call previews and completed arguments

Use an incremental decoder for a live preview, and keep partial values out of
tool execution. Wait for the protocol's completion signal (which may arrive
before the connection reaches EOF). Collect the message with a byte budget and
read deadline. Strictly parse the completed text first; if that fails and your
application permits repair, run one bounded repair on the completed text.
Strictly parse the repaired result and validate the application's schema and
content invariants before using it.

Avoid rerunning repair on the entire accumulated prefix for each chunk. With
fixed-size chunks, the total bytes handed to the parser grow roughly
quadratically in message size. In
[Reliakit's pinned harness](https://github.com/satyakwok/reliakit/blob/3d8a7710eb0a2cdc29c508a9a4b571e7a72f0af0/bench/partial-json-compare/src/main.rs),
the repair path calls jsonrepair-rs 0.2.7 followed by `serde_json` for each
prefix of a valid synthetic tool call. The
[author's results](https://github.com/satyakwok/reliakit/blob/3d8a7710eb0a2cdc29c508a9a4b571e7a72f0af0/crates/reliakit-json/README.md#how-it-compares)
report a 51.80-second median for the full 100 KiB simulated stream at nominal
one-byte chunks (three runs), not for a single repair. The harness checks final
values, not intermediate equivalence; its event-only baseline builds no value.
This is not a benchmark of 0.2.8, malformed-input recovery, or repair after
completion. We did not rerun it.

## Non-Goals For The MVP

- Async IO support.
- Partial JSON value emission before the full repair succeeds.
- Constant-memory repair for arbitrarily large inputs.
- Changing parser semantics or whitespace preservation.
- Supporting non-UTF-8 byte streams.

## Future Direction

A true streaming parser can preserve this high-level API while changing the
implementation underneath. The parser would need explicit rollback windows for
repairs such as trailing-comma removal and delayed delimiter insertion, plus a
clear policy for whether repair failures may have already written partial
output.

## True Streaming Parser Design

A lower-memory parser should move from "read all, repair all, write all" to an
incremental state machine with explicit commit points. The high-level
`jsonrepair_reader_to_writer` API can stay source-compatible, but the internal
parser needs to know when bytes are safe to emit.

Required parser states:

| State | Responsibility | Rollback window |
| --- | --- | --- |
| Whitespace/comment scanner | Copy whitespace, skip comments, preserve line info | Until a comment end or newline confirms what to drop. |
| String scanner | Normalize quotes, escapes, control characters, and missing end quotes | From opening quote through the next safe delimiter. |
| Number scanner | Repair `.5`, `2.`, `2e`, signed non-finite values | Until token boundary confirms the number shape. |
| Object scanner | Repair keys, colons, commas, values, and closing braces | At least one property plus trailing whitespace/comma. |
| Array scanner | Repair commas, values, ellipsis, and closing brackets | At least one item plus trailing whitespace/comma. |
| Root scanner | Detect NDJSON/root value lists, JSONP, markdown fences, redundant closers | Until the next root token proves list aggregation is needed. |

Commit policy:

1. Do not write partial output before a repair decision is irreversible.
2. Keep a small pending-output buffer per nesting frame.
3. Commit a frame only after delimiters, comments, and trailing commas are
   resolved.
4. On repair failure, return `JsonRepairStreamError::Repair` without writing
   partial JSON unless a future API explicitly opts into partial output.

Chunk-boundary tests should cover:

- strings and escapes split at every byte position
- comments split across `//`, `/*`, and `*/`
- numbers split across sign, decimal point, exponent, and non-finite keyword
- trailing commas split before and after whitespace
- missing delimiters at EOF
- NDJSON/root value aggregation across chunks

The current tests already assert that a chunked reader produces exactly the same
output as `jsonrepair(input)` for these categories. A parser rewrite should keep
those tests and add lower-level state-machine tests before changing memory
behavior.
