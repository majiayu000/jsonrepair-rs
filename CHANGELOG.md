# Changelog

## 0.2.11 - Unreleased

Release notes are in [docs/releases/v0.2.11.md](docs/releases/v0.2.11.md).

### Fixed

- Recognize dollar-prefixed repaired value boundaries ([#176]).
- Preserve object members when discarding redundant comma separators ([#184]).
- Handle bare CR between unquoted and quoted root records and preserve
  numbers such as `1.e3` before a bare CR ([#182], [#195], [#190]).
- Recognize regex-like records after separators and preserve literal `[`
  in character classes ([#183], [#185]).
- Keep embedded slashes in keyword-prefixed labels when preserving comment
  markers ([#186]).
- Skip redundant separators after omitted ellipses in arrays and objects
  ([#191]).
- CLI: only the literal `-` operand selects stdin; `-- -/` is a path ([#197]).

### Performance

- Cache the schema precision feature probe and reduce temporary decimal
  allocations during schema-guided number correction ([#174], [#175]).

### Documentation and maintenance

- Include optional Serde APIs in docs.rs builds ([#188]).
- Validate typed fallback results after either parse path ([#171]).
- Reject duplicate parity corpus metadata fields ([#177]).
- Classify non-runnable prebuilt comparison adapters as unavailable ([#187]).
- Restore issue and PR links in the historical 0.2.8 release notes ([#207]).
- Update file examples, parity checks, benchmark reports and contributor
  tooling. See the candidate notes for the full list.

### Compatibility

- No public API, dependency requirement or feature flag changes. The core
  library and CLI still target Rust 1.70. Strict success preserves the
  input. Parsing can fail before comparison ([#204]); some redundant
  object separator errors change kind or position.

[#171]: https://github.com/majiayu000/jsonrepair-rs/pull/171
[#174]: https://github.com/majiayu000/jsonrepair-rs/pull/174
[#175]: https://github.com/majiayu000/jsonrepair-rs/pull/175
[#176]: https://github.com/majiayu000/jsonrepair-rs/pull/176
[#177]: https://github.com/majiayu000/jsonrepair-rs/pull/177
[#182]: https://github.com/majiayu000/jsonrepair-rs/pull/182
[#183]: https://github.com/majiayu000/jsonrepair-rs/pull/183
[#184]: https://github.com/majiayu000/jsonrepair-rs/pull/184
[#185]: https://github.com/majiayu000/jsonrepair-rs/pull/185
[#186]: https://github.com/majiayu000/jsonrepair-rs/pull/186
[#187]: https://github.com/majiayu000/jsonrepair-rs/pull/187
[#188]: https://github.com/majiayu000/jsonrepair-rs/pull/188
[#190]: https://github.com/majiayu000/jsonrepair-rs/pull/190
[#191]: https://github.com/majiayu000/jsonrepair-rs/pull/191
[#195]: https://github.com/majiayu000/jsonrepair-rs/pull/195
[#197]: https://github.com/majiayu000/jsonrepair-rs/pull/197
[#204]: https://github.com/majiayu000/jsonrepair-rs/pull/204
[#207]: https://github.com/majiayu000/jsonrepair-rs/pull/207

## 0.2.10 - 2026-12-28

Release notes are in [docs/releases/v0.2.10.md](docs/releases/v0.2.10.md).

### Fixed

- Preserve the original array structure when repairing redundant leading,
  internal, or trailing comma separators ([#160]).
- Preserve a repaired root object or array when a terminal untagged Markdown
  closing fence follows redundant root closing brackets ([#172]).

### Maintenance

- Harden benchmark and parity-report validation, adapter availability and
  timeout handling, Cargo artifact selection, and estimate/report provenance.
  See the release notes for the tooling changes since 0.2.9.

### Compatibility

- No public API, dependency requirement, or feature flag changes. The core
  library and CLI retain Rust 1.70 support. These fixes intentionally change
  repair output for some malformed inputs; strict mode remains available.

[#160]: https://github.com/majiayu000/jsonrepair-rs/pull/160
[#172]: https://github.com/majiayu000/jsonrepair-rs/pull/172

## 0.2.9 - 2026-12-23

Release notes are in [`docs/releases/v0.2.9.md`](docs/releases/v0.2.9.md).

### Fixed

- Preserve embedded quotes around phrases ending in a number ([#114]) and before
  wrapper closers and comments ([#118]).
- Keep unquoted clock and ratio labels such as `12:30` and `16:9` as one string
  ([#123]), Unicode text inside unquoted URLs ([#120]), and keyword labels
  followed by a digit-leading domain such as `null@123.test` ([#121]).
- Keep repaired numbers such as `1.e3` numeric when a `#` comment follows
  ([#135]). When comment markers are preserved, keep keyword-prefixed hash
  labels whole ([#136]).
- Accept complete root values separated only by bare CR ([#122]), and count bare
  CR and CRLF as one line ending each in error locations ([#116]).
- CLI: report stdout failures for `--help` and `--version` ([#130]), keep the
  documented exit codes when stderr cannot be written ([#131]), accept
  dash-prefixed input files after `--` ([#132]), and reject dash-prefixed
  non-UTF-8 arguments as unknown options ([#133]).

### Compatibility

- No public API, dependency requirement, or feature flag changes. The core
  library and CLI retain Rust 1.70 support.

[#114]: https://github.com/majiayu000/jsonrepair-rs/pull/114
[#116]: https://github.com/majiayu000/jsonrepair-rs/pull/116
[#118]: https://github.com/majiayu000/jsonrepair-rs/pull/118
[#120]: https://github.com/majiayu000/jsonrepair-rs/pull/120
[#121]: https://github.com/majiayu000/jsonrepair-rs/pull/121
[#122]: https://github.com/majiayu000/jsonrepair-rs/pull/122
[#123]: https://github.com/majiayu000/jsonrepair-rs/pull/123
[#130]: https://github.com/majiayu000/jsonrepair-rs/pull/130
[#131]: https://github.com/majiayu000/jsonrepair-rs/pull/131
[#132]: https://github.com/majiayu000/jsonrepair-rs/pull/132
[#133]: https://github.com/majiayu000/jsonrepair-rs/pull/133
[#135]: https://github.com/majiayu000/jsonrepair-rs/pull/135
[#136]: https://github.com/majiayu000/jsonrepair-rs/pull/136

## 0.2.8 - 2026-12-14

Release notes are in [`docs/releases/v0.2.8.md`](docs/releases/v0.2.8.md).

### Fixed

- Preserve embedded quotes at the end of a malformed string value instead of
  turning part of the value into a new object key or array element ([#98], [#99]).
- Stop `//` line comments at bare CR (`\r`) as well as LF (`\n`) ([#101]).
- Preserve mixed-case unquoted URLs and following fields ([#102]), unquoted
  Unicode labels with keyword prefixes ([#103], [#108]), and Unicode labels at
  value boundaries ([#110]).
- Keep slashes inside regex character classes intact ([#104]), preserve the
  root type after a trailing comma in fenced JSON ([#105]), keep complete
  exponents after a trailing decimal point numeric ([#106]), and keep quoted
  values separate from keys followed by `=` ([#109]).
- Report error offsets against the original UTF-8 BOM-prefixed input ([#111]).
- Report failed buffered stdout flushes in the CLI instead of silently
  succeeding ([#107]).

[#98]: https://github.com/majiayu000/jsonrepair-rs/issues/98
[#99]: https://github.com/majiayu000/jsonrepair-rs/pull/99
[#101]: https://github.com/majiayu000/jsonrepair-rs/pull/101
[#102]: https://github.com/majiayu000/jsonrepair-rs/pull/102
[#103]: https://github.com/majiayu000/jsonrepair-rs/pull/103
[#104]: https://github.com/majiayu000/jsonrepair-rs/pull/104
[#105]: https://github.com/majiayu000/jsonrepair-rs/pull/105
[#106]: https://github.com/majiayu000/jsonrepair-rs/pull/106
[#107]: https://github.com/majiayu000/jsonrepair-rs/pull/107
[#108]: https://github.com/majiayu000/jsonrepair-rs/pull/108
[#109]: https://github.com/majiayu000/jsonrepair-rs/pull/109
[#110]: https://github.com/majiayu000/jsonrepair-rs/pull/110
[#111]: https://github.com/majiayu000/jsonrepair-rs/pull/111

## 0.2.7 - 2026-11-16

Release notes are in [`docs/releases/v0.2.7.md`](docs/releases/v0.2.7.md).

### Fixed

- Treat an escaped CRLF as one quoted-string line continuation, matching the
  existing LF and CR behavior. Preserve adjacent literal newlines and escaped
  backslashes; strict mode still rejects input requiring repair.
- Preserve native OS path units in CLI `--output=...` arguments: Unix bytes and
  Windows UTF-16 code units are no longer forced through UTF-8 conversion.
- Iterate the character prefix directly when computing error coordinates, keeping
  strict Clippy checks clean on Rust 1.100 without changing line/column semantics.

### Compatibility

- No public API, dependency, feature, default content-policy or error-type change
  from 0.2.6. Rust 1.70 remains the core library and CLI minimum.
- Reader/writer helpers still fully buffer input and repaired output. This is
  not an incremental parser, a schema-validation release or a language binding.

## 0.2.6 - 2026-10-09

### Added

- `RepairOptions::with_max_input_bytes` across options helpers, an
  `InputTooLarge` repair classification and
  `JsonRepairStreamError::InputTooLarge { limit }`. Reader limits use one byte
  of lookahead, reject excess input before repair and never call the writer on
  oversize input. Defaults remain unlimited.
- Runnable completed-tool-argument example, input-budget contract tests and
  [0.2.6 release notes](docs/releases/v0.2.6.md).

- Independent `RepairOptions::with_preserve_comment_markers` and
  `RepairOptions::with_decode_unquoted_escapes` toggles for malformed tool-call
  content. Both default to false; preserving comment markers alone keeps
  Windows-path backslashes literal. Neither option enables multiline unquoted
  strings. Complete unquoted Unicode escapes use the quoted-string surrogate
  validation and `InvalidUnicode` error contract.

### Fixed

- Preserve leading backslashes in unquoted object keys, including UNC paths.
  A failed quoted-string probe previously consumed a backslash before falling
  back to unquoted-key repair.
- Keep leading regex values and nested wrapper boundaries intact when comment
  preservation is enabled. Preserve URL `+`, `;` and parentheses without letting
  an unclosed URL parenthesis consume enclosing JSON structure. Unquoted escape
  decoding remains independent, including inside URL and wrapper values.
- Make strict mode take precedence over both content options.

## 0.2.5 - 2026-09-26

Release notes suitable for a GitHub Release are also available at
[`docs/releases/v0.2.5.md`](docs/releases/v0.2.5.md).

### Added

- The optional `serde` feature now provides `jsonrepair_value_with_schema` for
  best-effort correction of tool arguments after JSON syntax repair. It handles
  numeric and boolean strings, unambiguous string enum casing, and non-null
  singleton values where an array is expected, including nested `properties`
  and `items`.

### Compatibility

- This is source-compatible with 0.2.4. Existing APIs, error types, and default
  repair behavior are unchanged.
- The new helper does not validate a full JSON Schema. Values it cannot
  correct safely remain unchanged; callers should validate before use.

## 0.2.4 - 2026-09-25

Release notes suitable for a GitHub Release are also available at
[`docs/releases/v0.2.4.md`](docs/releases/v0.2.4.md).

### Changed

- CI now checks the core library and CLI with Rust 1.70. The README clarifies
  that the optional `serde` feature also depends on upstream Rust support.
- The CLI scripting example preserves the command's original exit code after
  reporting usage, repair, or IO errors.

### Compatibility

- No runtime behavior, public API, or error type changed from 0.2.3.

## 0.2.3 - 2026-09-25

Release notes suitable for a GitHub Release are also available at
[`docs/releases/v0.2.3.md`](docs/releases/v0.2.3.md).

### Fixed

- Return an error for unsupported whitespace-only array values instead of
  looping without advancing the parser and exhausting memory. The case was
  found by the first manual run of the new fuzz workflow after 0.2.2 was published.
- Keep earlier root-list separators when removing the last pending separator,
  so successful repairs remain valid JSON.
- Escape control characters following an invalid backslash escape instead of
  returning a string containing invalid JSON control bytes.
- Avoid recursive string-repair retries on escaped commas followed by an
  ambiguous quote.
- Remove the pending root separator when a following fenced value is empty.
- Reject isolated UTF-16 surrogate escapes instead of returning a string that
  downstream JSON parsers cannot decode. Valid surrogate pairs remain intact.

### Compatibility

- This is a source-compatible patch release. Public APIs and error types are
  unchanged.
- The fuzz validator now accepts JSON numbers and nesting depths supported by
  the repairer, avoiding false failures from `serde_json` default limits.

## 0.2.2 - 2026-09-25

Release notes suitable for a GitHub Release are also available at
[`docs/releases/v0.2.2.md`](docs/releases/v0.2.2.md).

### Fixed

- Reject plus-prefixed exponent-only tokens that cannot form valid JSON
  numbers (#65).
- Repair truncated LLM JSON string snapshots that end after the first slash of
  a URL-like `https:/` value.

### Added

- Add fuzz coverage for chunked reader-to-writer repair and scheduled fuzz runs.
- Add a reproducible CLI-level timing comparison with Python `json-repair`.

### Compatibility

- This is a source-compatible patch release. The reader-to-writer API still
  buffers internally; it does not perform constant-memory streaming.

## 0.2.1 - 2026-06-01

Release notes suitable for a GitHub Release are also available at
[`docs/releases/v0.2.1.md`](docs/releases/v0.2.1.md).

### Fixed

- Rejected plus-prefixed bare-dot numbers such as `+.` instead of repairing
  them into invalid JSON.

### Added

- Added a public feature parity matrix comparing `jsonrepair-rs` with the
  JavaScript `jsonrepair` and Python `json-repair` packages.
- Added an LLM fallback parsing guide with copy-paste examples for
  `serde_json::Value`, typed `serde` deserialization, and strict mode.

### Changed

- Refreshed the README introduction to make the Rust-native positioning,
  trust signals, and known limits clear from the first screen.
- Excluded the README card image from the published crate package while keeping
  it rendered through a repository URL.

### Compatibility

- This release is source-compatible with `0.2.0`.
- The reader-to-writer API remains streaming-oriented at the IO boundary, but
  still buffers internally instead of performing constant-memory repair.
- Schema-guided repair is still not implemented; validate repaired data in the
  application layer.

## 0.2.0 - 2026-04-27

Release notes suitable for a GitHub Release are also available at
[`docs/releases/v0.2.0.md`](docs/releases/v0.2.0.md).

### Added

- Added the `jsonrepair` command-line binary for repairing stdin or files.
- Added `jsonrepair_to_writer` for writing repaired JSON to any
  `std::io::Write` destination.
- Added `jsonrepair_reader_to_writer` as the first streaming-oriented
  `Read -> Write` API.
- Added optional `serde` feature helpers:
  - `jsonrepair_value`
  - `jsonrepair_parse`
  - `JsonRepairParseError`
- Added `JsonRepairWriteError` and `JsonRepairStreamError` for distinguishing
  repair failures from IO failures.
- Added an upstream-style parity fixture corpus under `tests/fixtures/`.

### Changed

- Bumped the crate version to `0.2.0`.
- The CLI now uses the reader-to-writer repair API internally.

### Compatibility

- This release is intended to be source-compatible with `0.1.x` for existing
  `jsonrepair` callers.
- New public error enums are marked `#[non_exhaustive]`; downstream code should
  include fallback match arms.
- `jsonrepair_reader_to_writer` is an IO convenience MVP, not a true
  constant-memory streaming parser. It currently buffers complete input and
  repaired output inside the crate before writing.

### Validation

Release validation should run:

```bash
RUSTFLAGS="-Dwarnings" cargo check --all-targets
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo doc --no-deps
cargo package --allow-dirty
cargo publish --dry-run --allow-dirty
```
