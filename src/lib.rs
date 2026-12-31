//! # jsonrepair-rs
//!
//! Repair broken JSON — fix quotes, commas, comments, trailing content,
//! and 30+ other issues commonly found in LLM outputs.
//!
//! Port of the JavaScript [jsonrepair](https://github.com/josdejong/jsonrepair) library.
//!
//! ## Usage
//!
//! ```
//! use jsonrepair_rs::jsonrepair;
//!
//! // Fix single quotes (whitespace preserved)
//! let result = jsonrepair("{'name': 'John'}").unwrap();
//! assert_eq!(result, r#"{"name": "John"}"#);
//!
//! // Fix trailing commas
//! let result = jsonrepair(r#"{"a": 1, "b": 2,}"#).unwrap();
//! assert_eq!(result, r#"{"a": 1, "b": 2}"#);
//!
//! // Convert Python keywords
//! let result = jsonrepair(r#"{"flag": True, "value": None}"#).unwrap();
//! assert_eq!(result, r#"{"flag": true, "value": null}"#);
//! ```

mod chars;
mod error;
mod parser;

#[cfg(feature = "serde")]
pub use error::JsonRepairParseError;
pub use error::{JsonRepairError, JsonRepairErrorKind};

/// Options controlling repair behavior.
///
/// The default policy keeps the historical forgiving behavior of
/// [`jsonrepair`]. Use [`RepairOptions::strict`] when callers want valid JSON
/// pass-through and an error for any input that would require repair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RepairOptions {
    strict: bool,
    preserve_comment_markers: bool,
    decode_unquoted_escapes: bool,
    max_input_bytes: Option<usize>,
}

impl RepairOptions {
    /// Return the default forgiving repair policy.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return an options value that rejects any input requiring repair.
    pub fn strict() -> Self {
        Self::default().with_strict(true)
    }

    /// Set an input byte limit (including whitespace and a UTF-8 BOM).
    ///
    /// Reader helpers consume at most `limit + 1` bytes to detect excess input.
    /// Oversized input is rejected before parsing or calling the writer.
    /// Defaults to no byte limit. This does not bound total parser memory or
    /// read time; callers must provide reader deadlines separately.
    pub fn with_max_input_bytes(mut self, limit: usize) -> Self {
        self.max_input_bytes = Some(limit);
        self
    }

    /// Enable or disable strict mode.
    pub fn with_strict(mut self, strict: bool) -> Self {
        self.strict = strict;
        self
    }

    /// Whether strict mode is enabled.
    pub fn is_strict(&self) -> bool {
        self.strict
    }

    /// Preserve `#`, `//` and `/* ... */` as content instead of stripping comments.
    ///
    /// Disabled by default. This disables comment parsing throughout the input
    /// and preserves embedded slashes in unquoted strings. An initial single
    /// slash still uses regex repair. This does not enable multiline unquoted
    /// strings or change the independent escape-decoding policy. Strict mode
    /// takes precedence over both content policies.
    pub fn with_preserve_comment_markers(mut self, preserve: bool) -> Self {
        self.preserve_comment_markers = preserve;
        self
    }

    /// Interpret JSON escapes in unquoted strings, including unquoted keys.
    ///
    /// Disabled by default, independently of comment handling. Only complete
    /// JSON escapes are interpreted; other backslashes remain literal. Unicode
    /// surrogate pairs follow the same validation as quoted strings.
    ///
    /// Enabling this turns `C:\new\table.txt` into a string containing a newline
    /// and a tab. Leave it disabled when backslashes should be literal data.
    pub fn with_decode_unquoted_escapes(mut self, decode: bool) -> Self {
        self.decode_unquoted_escapes = decode;
        self
    }
}

/// Error returned by writer-based repair helpers.
#[derive(Debug)]
#[non_exhaustive]
pub enum JsonRepairWriteError {
    /// The input could not be repaired safely.
    Repair(JsonRepairError),
    /// The repaired JSON could not be written to the destination.
    Write(std::io::Error),
}

impl std::fmt::Display for JsonRepairWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Repair(err) => err.fmt(f),
            Self::Write(err) => write!(f, "failed to write repaired JSON: {err}"),
        }
    }
}

impl std::error::Error for JsonRepairWriteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Repair(err) => Some(err),
            Self::Write(err) => Some(err),
        }
    }
}

impl From<JsonRepairError> for JsonRepairWriteError {
    fn from(err: JsonRepairError) -> Self {
        Self::Repair(err)
    }
}

impl From<std::io::Error> for JsonRepairWriteError {
    fn from(err: std::io::Error) -> Self {
        Self::Write(err)
    }
}

/// Error returned by reader-to-writer repair helpers.
#[derive(Debug)]
#[non_exhaustive]
pub enum JsonRepairStreamError {
    /// The input stream could not be read as UTF-8 text.
    Read(std::io::Error),
    /// The reader exceeded its configured input byte limit. No writer was called.
    InputTooLarge { limit: usize },
    /// The input could not be repaired safely.
    Repair(JsonRepairError),
    /// The repaired JSON could not be written to the destination.
    Write(std::io::Error),
}

impl std::fmt::Display for JsonRepairStreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(err) => write!(f, "failed to read JSON input: {err}"),
            Self::InputTooLarge { limit } => write!(f, "JSON input exceeds {limit} bytes"),
            Self::Repair(err) => err.fmt(f),
            Self::Write(err) => write!(f, "failed to write repaired JSON: {err}"),
        }
    }
}

impl std::error::Error for JsonRepairStreamError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read(err) => Some(err),
            Self::InputTooLarge { .. } => None,
            Self::Repair(err) => Some(err),
            Self::Write(err) => Some(err),
        }
    }
}

/// Repair a broken JSON string and write the valid JSON to a writer.
///
/// This is a writer convenience API. It repairs the input first, then writes
/// the repaired JSON bytes to the provided [`std::io::Write`] destination.
pub fn jsonrepair_to_writer<W>(input: &str, writer: &mut W) -> Result<(), JsonRepairWriteError>
where
    W: std::io::Write + ?Sized,
{
    jsonrepair_to_writer_with_options(input, writer, RepairOptions::default())
}

/// Repair a broken JSON string using options and write the valid JSON to a writer.
///
/// The complete repaired output is buffered before writing. Repair and byte
/// limit errors do not call the writer; write errors can leave partial output.
pub fn jsonrepair_to_writer_with_options<W>(
    input: &str,
    writer: &mut W,
    options: RepairOptions,
) -> Result<(), JsonRepairWriteError>
where
    W: std::io::Write + ?Sized,
{
    let repaired = jsonrepair_with_options(input, options)?;
    writer.write_all(repaired.as_bytes())?;
    Ok(())
}

/// Repair JSON-like text from a reader and write valid JSON to a writer.
///
/// This is a fully buffered IO convenience API, not incremental parsing.
/// It reads to EOF, buffers complete input and repaired output, then writes.
/// Read and repair errors do not call the writer. Write errors can leave partial
/// output; this helper does not provide atomic destination replacement.
pub fn jsonrepair_reader_to_writer<R, W>(
    mut reader: R,
    writer: &mut W,
) -> Result<(), JsonRepairStreamError>
where
    R: std::io::Read,
    W: std::io::Write + ?Sized,
{
    jsonrepair_reader_to_writer_with_options(&mut reader, writer, RepairOptions::default())
}

/// Repair JSON-like text from a reader using options and write valid JSON to a writer.
///
/// Fully buffers input and output. With an input byte limit, reads at most
/// `limit + 1` bytes and rejects excess input without calling the writer.
/// Excess bytes take precedence over UTF-8 validation of the bounded buffer.
/// Read and repair errors also leave the writer untouched; write failures may
/// leave partial output. A byte limit does not impose a read timeout.
pub fn jsonrepair_reader_to_writer_with_options<R, W>(
    mut reader: R,
    writer: &mut W,
    options: RepairOptions,
) -> Result<(), JsonRepairStreamError>
where
    R: std::io::Read,
    W: std::io::Write + ?Sized,
{
    let input = if let Some(limit) = options.max_input_bytes {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::io::Read::take(&mut reader, (limit as u64).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(JsonRepairStreamError::Read)?;
        if bytes.len() > limit {
            return Err(JsonRepairStreamError::InputTooLarge { limit });
        }
        String::from_utf8(bytes).map_err(|err| {
            JsonRepairStreamError::Read(std::io::Error::new(std::io::ErrorKind::InvalidData, err))
        })?
    } else {
        let mut input = String::new();
        reader
            .read_to_string(&mut input)
            .map_err(JsonRepairStreamError::Read)?;
        input
    };

    let repaired = repair_with_options(&input, options).map_err(JsonRepairStreamError::Repair)?;
    writer
        .write_all(repaired.as_bytes())
        .map_err(JsonRepairStreamError::Write)?;

    Ok(())
}

/// Repair a broken JSON string, returning valid JSON.
///
/// Handles 30+ categories of issues including:
/// - Single/curly quotes → double quotes
/// - Trailing/missing commas
/// - Comments (`//`, `/* */`, `#`)
/// - Python keywords (`True`, `False`, `None`)
/// - JavaScript keywords (`undefined`, `NaN`, `Infinity`)
/// - Markdown code fences
/// - JSONP wrappers
/// - Unquoted keys and strings
/// - Truncated JSON (auto-closes brackets)
/// - String concatenation (`"a" + "b"`)
/// - Invalid escape sequences
/// - Leading zeros, truncated numbers
/// - MongoDB constructors (`ObjectId(...)`)
/// - NDJSON (newline-delimited JSON)
/// - Ellipsis operators (`...`)
///
/// Returns `Err(JsonRepairError)` if the input cannot be repaired.
pub fn jsonrepair(input: &str) -> Result<String, JsonRepairError> {
    jsonrepair_with_options(input, RepairOptions::default())
}

/// Repair a JSON string using explicit options.
///
/// With default options, this behaves exactly like [`jsonrepair`]. With
/// [`RepairOptions::strict`], a successful result is identical to the input.
/// A changed result returns [`JsonRepairErrorKind::StrictModeViolation`]. The
/// parser can also return another error before it produces a result, even for
/// input that forgiving mode can repair.
/// A configured byte limit is checked before parsing and returns
/// [`JsonRepairErrorKind::InputTooLarge`].
pub fn jsonrepair_with_options(
    input: &str,
    options: RepairOptions,
) -> Result<String, JsonRepairError> {
    if let Some(limit) = options.max_input_bytes {
        if input.len() > limit {
            return Err(JsonRepairError::with_kind(
                format!("JSON input exceeds {limit} bytes"),
                0,
                JsonRepairErrorKind::InputTooLarge,
            ));
        }
    }
    repair_with_options(input, options)
}

fn repair_with_options(input: &str, options: RepairOptions) -> Result<String, JsonRepairError> {
    let parser_options = if options.strict {
        RepairOptions::strict()
    } else {
        options
    };
    let body = chars::strip_bom(input);
    let repairer = parser::JsonRepairer::new(body, parser_options);
    let repaired = repairer.repair().map_err(|mut error| {
        // Parser offsets exclude the leading BOM, which is one input character.
        if body.len() != input.len() {
            error.position += 1;
            if error.line == 1 {
                error.column += 1;
            }
        }
        error
    })?;

    if options.strict {
        reject_if_changed(input, &repaired)?;
    }

    Ok(repaired)
}

/// Repair a broken JSON string and parse it into [`serde_json::Value`].
///
/// This helper is available with the `serde` feature.
#[cfg(feature = "serde")]
pub fn jsonrepair_value(input: &str) -> Result<serde_json::Value, JsonRepairParseError> {
    jsonrepair_parse(input)
}

/// Repair a broken JSON string using options and parse it into [`serde_json::Value`].
///
/// This helper is available with the `serde` feature.
#[cfg(feature = "serde")]
pub fn jsonrepair_value_with_options(
    input: &str,
    options: RepairOptions,
) -> Result<serde_json::Value, JsonRepairParseError> {
    jsonrepair_parse_with_options(input, options)
}

/// Repair JSON-like text, then correct common value mismatches using a JSON Schema.
///
/// This opt-in helper supports `type` values `number`, `integer`, `boolean`, and
/// `array`, string `enum` values, nested `properties`, and array `items`. It
/// converts numeric and boolean strings, matches a string enum only when its
/// ASCII case-insensitive match is unambiguous, and wraps a non-null singleton
/// in an array. Values that cannot be corrected safely are left unchanged.
///
/// This is best-effort correction, not JSON Schema validation. Validate the
/// returned value against the full schema before using it as tool arguments.
/// This helper is available with the `serde` feature.
#[cfg(feature = "serde")]
pub fn jsonrepair_value_with_schema(
    input: &str,
    schema: &serde_json::Value,
) -> Result<serde_json::Value, JsonRepairParseError> {
    let mut value = jsonrepair_value(input)?;
    correct_value_with_schema(&mut value, schema);
    Ok(value)
}

#[cfg(feature = "serde")]
fn correct_value_with_schema(value: &mut serde_json::Value, schema: &serde_json::Value) {
    use serde_json::Value;

    match schema.get("type").and_then(Value::as_str) {
        Some("array") if !value.is_array() && !value.is_null() => {
            *value = Value::Array(vec![std::mem::take(value)]);
        }
        Some(expected @ ("number" | "integer")) => {
            if let Some(text) = value.as_str() {
                if let Ok(number) = text.parse::<serde_json::Number>() {
                    if number.is_i64()
                        || number.is_u64()
                        || (expected == "number" && numeric_string_round_trips(text, &number))
                    {
                        *value = Value::Number(number);
                    }
                }
            }
        }
        Some("boolean") => {
            if let Some(text) = value.as_str() {
                if text.eq_ignore_ascii_case("true") {
                    *value = Value::Bool(true);
                } else if text.eq_ignore_ascii_case("false") {
                    *value = Value::Bool(false);
                }
            }
        }
        _ => {}
    }

    if let (Some(object), Some(properties)) = (
        value.as_object_mut(),
        schema.get("properties").and_then(Value::as_object),
    ) {
        for (name, child) in object {
            if let Some(child_schema) = properties.get(name) {
                correct_value_with_schema(child, child_schema);
            }
        }
    }

    if let (Some(array), Some(items_schema)) = (value.as_array_mut(), schema.get("items")) {
        for item in array {
            correct_value_with_schema(item, items_schema);
        }
    }

    if let Some(corrected) = matching_enum_string(value, schema) {
        *value = Value::String(corrected);
    }
}

#[cfg(feature = "serde")]
fn numeric_string_round_trips(text: &str, number: &serde_json::Number) -> bool {
    // Only arbitrary_precision can store u128::MAX. The dependency's
    // unified feature set is fixed for the process; probe once rather than
    // allocating the sentinel's decimal representation for every conversion.
    static ARBITRARY_PRECISION: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ARBITRARY_PRECISION.get_or_init(|| serde_json::Number::from_u128(u128::MAX).is_some()) {
        // Compare the retained decimal directly, since as_f64() may round
        // an exact Number.
        // Parsing can lowercase E and insert an exponent's optional + sign.
        // Compare those spellings without imposing a bound on the exponent.
        let decimal_spelling = |text: &str| text.replace('E', "e").replace("e+", "e");
        return decimal_spelling(text) == decimal_spelling(&number.to_string());
    }
    // The shortest float representation can hide rounding of large integers.
    // Render integral floats in full; ordinary fractions use JSON's decimal form.
    // Finite integral f64 values need at most 309 digits plus a sign.
    // Format ordinary numbers into stack storage and keep the former
    // allocation fallback if a future display implementation exceeds it.
    use std::io::Write as _;
    let mut buffer = [0u8; 320];
    let capacity = buffer.len();
    let mut remaining = buffer.as_mut_slice();
    let result = match number.as_f64() {
        Some(value) if value.fract() == 0.0 => write!(&mut remaining, "{value:.0}"),
        _ => write!(&mut remaining, "{number}"),
    };
    let written = capacity - remaining.len();
    let fallback;
    let rendered = if result.is_ok() {
        std::str::from_utf8(&buffer[..written]).expect("number display is ASCII")
    } else {
        fallback = match number.as_f64() {
            Some(value) if value.fract() == 0.0 => format!("{value:.0}"),
            _ => number.to_string(),
        };
        &fallback
    };
    // Identical finite number spellings cannot differ after normalization.
    if text == rendered {
        return true;
    }
    match (normalized_decimal(text), normalized_decimal(rendered)) {
        (Some(original), Some(converted)) => original == converted,
        _ => false,
    }
}

#[cfg(feature = "serde")]
fn normalized_decimal(text: &str) -> Option<(String, i64)> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent),
        None => (text, "0"),
    };
    let fraction_len = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa
        .trim_start_matches('-')
        .chars()
        .filter(|ch| *ch != '.')
        .collect();
    let significant = digits.trim_start_matches('0').trim_end_matches('0');
    if significant.is_empty() {
        // A zero mantissa is exact regardless of the exponent's magnitude.
        return Some(("0".to_owned(), 0));
    }
    let trailing_zeros = digits.len() - digits.trim_end_matches('0').len();
    let exponent = exponent
        .parse::<i64>()
        .ok()?
        .checked_sub(i64::try_from(fraction_len).ok()?)?
        .checked_add(i64::try_from(trailing_zeros).ok()?)?;
    let signed_digits = if negative {
        format!("-{significant}")
    } else {
        significant.to_owned()
    };
    Some((signed_digits, exponent))
}

#[cfg(feature = "serde")]
fn matching_enum_string(value: &serde_json::Value, schema: &serde_json::Value) -> Option<String> {
    let current = value.as_str()?;
    let choices = schema.get("enum")?.as_array()?;
    if choices.iter().any(|choice| choice == value) {
        return None;
    }

    let mut matching = None;
    for choice in choices.iter().filter_map(serde_json::Value::as_str) {
        if choice.eq_ignore_ascii_case(current) {
            match matching {
                None => matching = Some(choice),
                Some(previous) if previous == choice => {}
                Some(_) => return None,
            }
        }
    }
    matching.map(str::to_owned)
}

/// Repair a broken JSON string and deserialize it into the requested type.
///
/// This helper is available with the `serde` feature.
#[cfg(feature = "serde")]
pub fn jsonrepair_parse<T>(input: &str) -> Result<T, JsonRepairParseError>
where
    T: serde::de::DeserializeOwned,
{
    jsonrepair_parse_with_options(input, RepairOptions::default())
}

/// Repair a broken JSON string using options and deserialize it into the requested type.
///
/// This helper is available with the `serde` feature.
#[cfg(feature = "serde")]
pub fn jsonrepair_parse_with_options<T>(
    input: &str,
    options: RepairOptions,
) -> Result<T, JsonRepairParseError>
where
    T: serde::de::DeserializeOwned,
{
    let repaired = jsonrepair_with_options(input, options)?;
    serde_json::from_str(&repaired).map_err(JsonRepairParseError::from)
}

fn reject_if_changed(input: &str, repaired: &str) -> Result<(), JsonRepairError> {
    if input == repaired {
        return Ok(());
    }

    let position = first_difference(input, repaired);
    let (line, column) = line_column(input.chars().take(position));
    Err(JsonRepairError::with_kind(
        "Strict mode rejected input that requires JSON repair",
        position,
        JsonRepairErrorKind::StrictModeViolation,
    )
    .with_location(line, column))
}

fn first_difference(left: &str, right: &str) -> usize {
    for (index, (left_char, right_char)) in left.chars().zip(right.chars()).enumerate() {
        if left_char != right_char {
            return index;
        }
    }

    left.chars().count().min(right.chars().count())
}

/// Both strict and parser diagnostics count Unicode scalar values.
fn line_column(prefix: impl Iterator<Item = char>) -> (usize, usize) {
    let (mut line, mut column) = (1, 1);
    let mut after_cr = false;
    for ch in prefix {
        match ch {
            '\n' if after_cr => {}
            '\r' | '\n' => {
                line += 1;
                column = 1;
            }
            _ => column += 1,
        }
        after_cr = ch == '\r';
    }
    (line, column)
}
