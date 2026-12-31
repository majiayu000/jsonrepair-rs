# Competitor Comparison

`jsonrepair-rs` keeps a representative parity corpus in
`tests/fixtures/parity_cases.json`. The corpus is used by Rust tests and can
also be replayed against nearby JSON repair libraries.

The current checked-in report is
[`docs/reports/competitor-comparison.md`](reports/competitor-comparison.md).

## Generate A Report

From the repository root, check the local Rust CLI against the fixtures:

```bash
python3 scripts/compare_competitors.py \
  --adapters jsonrepair-rs --fail-on-difference \
  --output target/reports/parity-local.md
```

This builds the local CLI and leaves the checked-in comparison unchanged. For
a cross-library run, add only the adapters you intend to run to `--adapters`.

| Adapter | Source | Requirement |
| --- | --- | --- |
| `jsonrepair-rs` | This repository's CLI | `cargo build --bin jsonrepair` |
| `js-jsonrepair` | `josdejong/jsonrepair` | `npx` on `PATH`; see below |
| `python-json-repair` | Python `json-repair` | importable `json_repair` package |
| `llm-json` | Rust `llm_json` | `llm_json` binary on `PATH` |

A missing adapter prerequisite yields `skipped`. The JavaScript adapter checks
only for `npx`, then runs `npx --yes jsonrepair` without specifying a version.
If the package is missing locally, npm can fetch it into its cache and run it
without asking. If that command fails on a case, the status is `error`.

## Report Statuses

| Status | Meaning |
| --- | --- |
| `exact` | Output matches the fixture target string exactly. |
| `semantic` | Output parses to the same JSON value but formatting differs. |
| `different` | Output differs semantically or cannot be parsed as JSON. |
| `error` | Adapter execution failed, timed out, or JSON comparison exceeded the nesting limit. |
| `skipped` | The requested adapter was not available locally. |

For semantic comparisons, distinct object names may appear in any order.
When a name is repeated, its number of occurrences and their value order must
match. For example, `{"a":1,"a":2}` does not match `{"a":2}`.

`--fail-on-difference` exits 1 for a difference or an error during a comparison
with an available adapter. Skipped adapters do not fail it: a report with only skipped rows
exits 0 and establishes no compatibility. For a required CLI, check it is
installed before generating the report. For example:

```sh
command -v llm_json >/dev/null &&
  python3 scripts/compare_competitors.py --adapters llm-json --fail-on-difference
```

For the local Rust CLI, select `--adapters jsonrepair-rs` and leave the default
build enabled. Pin required competitor toolchains before using a report in CI.

## Adding Cases

Add new cases to `tests/fixtures/parity_cases.json` first. The corpus must contain
at least one case, and each case name must be unique. Each case must be an object
with string fields for its name, category, source, input and expected JSON. A
malformed required field, empty corpus, duplicate name or corpus/target JSON
that exceeds the parser nesting limit is reported with exit code 2 before
adapters run or the report is written. Keep the target
fixture value as the `jsonrepair-rs` output. If a divergence is intentional, set the
case's `divergence` object with a short `name` and `reason`; the Rust fixture
test validates that metadata.
