use std::fmt::Write;

use crate::chars;
use crate::error::{JsonRepairError, JsonRepairErrorKind};
use crate::RepairOptions;

pub(crate) type Result<T> = std::result::Result<T, JsonRepairError>;

mod array;
mod format;
mod keyword;
mod number;
mod object;
mod object_keys;
mod string;
mod toplevel;
mod wrapper;

// Bound both containers and recursive repairs on a 2 MiB worker stack.
const MAX_DEPTH: usize = 128;

/// Recursive-descent JSON repair parser.
/// Copy-on-repair: preserves original whitespace, only modifies what needs fixing.
pub struct JsonRepairer {
    pub(super) chars: Vec<char>,
    pub(super) pos: usize,
    pub(super) output: String,
    pub(super) depth: usize,
    pub(super) in_object: bool,
    pub(super) options: RepairOptions,
}

impl JsonRepairer {
    pub fn new(input: &str, options: RepairOptions) -> Self {
        // Chars only guarantees a lower bound on length. Count scalars first to
        // avoid growing the input buffer or reserving a char per UTF-8 byte.
        let mut chars = Vec::with_capacity(input.chars().count());
        chars.extend(input.chars());
        Self {
            chars,
            pos: 0,
            output: String::with_capacity(input.len()),
            depth: 0,
            in_object: false,
            options,
        }
    }

    // repair() and parse_ndjson() are in toplevel.rs
    // The closing-parenthesis boundary applies only to a direct wrapper argument.
    pub(super) fn parse_value(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        self.parse_whitespace_and_comments();
        let c = self.peek();
        macro_rules! finish {
            ($processed:expr) => {{
                let processed = $processed;
                self.parse_whitespace_and_comments();
                return Ok(processed);
            }};
        }

        if c == Some('{') {
            finish!(self.parse_object(is_wrapper_argument, false)?);
        }
        if c == Some('[') {
            finish!(self.parse_array(is_wrapper_argument)?);
        }
        if c == Some('`') && self.matches_at(self.pos, "```") {
            finish!(self.parse_markdown_fenced()?);
        }
        if c.is_some_and(chars::is_quote)
            || (c == Some('\\') && self.peek_at(self.pos + 1).is_some_and(chars::is_quote))
        {
            finish!(self.parse_string(is_wrapper_argument)?);
        }
        if c == Some('+') && self.parse_plus_number(is_wrapper_argument)? {
            finish!(true);
        }
        if matches!(c, Some('+') | Some('-')) && self.parse_signed_keyword()? {
            finish!(true);
        }
        if (c.is_some_and(chars::is_number_start)
            || (c == Some('.') && self.peek_at(self.pos + 1).is_some_and(chars::is_digit)))
            && self.parse_number(is_wrapper_argument)?
        {
            finish!(true);
        }
        if c.is_some_and(chars::is_identifier_start)
            && self.parse_keyword_or_unquoted(is_wrapper_argument)?
        {
            finish!(true);
        }
        if self.parse_unquoted_string(false, is_wrapper_argument)? {
            finish!(true);
        }
        if c == Some('/') {
            finish!(self.parse_slash(is_wrapper_argument)?);
        }

        self.parse_whitespace_and_comments();
        Ok(false)
    }

    fn parse_slash(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        self.parse_regex_as_string(is_wrapper_argument)
    }

    // ── Depth tracking ────────────────────────────────────

    pub(super) fn enter_container(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error_kind(
                "Maximum nesting depth exceeded",
                JsonRepairErrorKind::MaxDepthExceeded,
            ));
        }
        Ok(())
    }

    pub(super) fn leave_container(&mut self) {
        self.depth -= 1;
    }

    // ── Whitespace / comments ───────────────────────────────

    /// Copy whitespace to output, strip comments. Returns true if anything was consumed.
    pub(super) fn parse_whitespace_and_comments(&mut self) -> bool {
        self.parse_whitespace_and_comments_with_newline(true)
    }

    /// Copy whitespace to output, strip comments.
    /// When `skip_newline` is false, newlines are not consumed as whitespace.
    pub(super) fn parse_whitespace_and_comments_with_newline(
        &mut self,
        skip_newline: bool,
    ) -> bool {
        if self.at_end() {
            return false;
        }
        let c = self.chars[self.pos];
        if !(matches!(c, ' ' | '\t' | '/' | '#')
            || (skip_newline && matches!(c, '\r' | '\n'))
            || (!c.is_ascii() && chars::is_special_whitespace(c)))
        {
            return false;
        }

        let start = self.pos;
        loop {
            while let Some(c) = self.peek() {
                match c {
                    ' ' | '\t' => {
                        self.output.push(c);
                        self.pos += 1;
                    }
                    '\r' | '\n' if skip_newline => {
                        self.output.push(c);
                        self.pos += 1;
                    }
                    _ if !c.is_ascii() && chars::is_special_whitespace(c) => {
                        self.output.push(' ');
                        self.pos += 1;
                    }
                    _ => break,
                }
            }

            if self.options.preserve_comment_markers {
                break;
            }

            if self.peek() == Some('/') {
                if self.pos + 1 < self.chars.len() && self.chars[self.pos + 1] == '/' {
                    self.pos += 2;
                    self.pos = self.line_comment_end(self.pos);
                    continue;
                }

                if self.pos + 1 < self.chars.len() && self.chars[self.pos + 1] == '*' {
                    self.pos += 2;
                    while !self.at_end() {
                        if self.chars[self.pos] == '*'
                            && self.pos + 1 < self.chars.len()
                            && self.chars[self.pos + 1] == '/'
                        {
                            self.pos += 2;
                            break;
                        }
                        self.pos += 1;
                    }
                    continue;
                }
            }

            if self.peek() == Some('#') {
                self.pos += 1;
                self.pos = self.line_comment_end(self.pos);
                continue;
            }

            break;
        }
        self.pos > start
    }

    // ── Helpers ─────────────────────────────────────────────

    #[inline(always)]
    pub(super) fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    #[inline(always)]
    pub(super) fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }

    #[inline(always)]
    pub(super) fn peek_at(&self, idx: usize) -> Option<char> {
        self.chars.get(idx).copied()
    }

    /// If next char equals `c`, copy it to output and advance. Returns true if matched.
    #[inline(always)]
    pub(super) fn parse_char(&mut self, c: char) -> bool {
        if self.pos < self.chars.len() && self.chars[self.pos] == c {
            self.output.push(c);
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// If next char equals `c`, advance without copying to output.
    #[inline(always)]
    pub(super) fn skip_char(&mut self, c: char) -> bool {
        if self.pos < self.chars.len() && self.chars[self.pos] == c {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Leave the complete line ending for the whitespace parser.
    fn line_comment_end(&self, mut cursor: usize) -> usize {
        while self
            .peek_at(cursor)
            .is_some_and(|ch| !matches!(ch, '\r' | '\n'))
        {
            cursor += 1;
        }
        cursor
    }

    /// Check if `pattern` matches at position `pos` in the input.
    /// Iterates pattern chars directly — no allocation.
    pub(super) fn matches_at(&self, pos: usize, pattern: &str) -> bool {
        for (i, pc) in pattern.chars().enumerate() {
            if pos + i >= self.chars.len() || self.chars[pos + i] != pc {
                return false;
            }
        }
        true
    }

    /// Fast path for the common trailing-comma rollback case.
    /// Never remove a separator before the current container's output.
    pub(super) fn strip_trailing_comma(&mut self, min_index: usize) {
        let bytes = self.output.as_bytes();
        let mut idx = bytes.len();
        while idx > min_index && matches!(bytes[idx - 1], b' ' | b'\n' | b'\r' | b'\t') {
            idx -= 1;
        }

        if idx > min_index && bytes[idx - 1] == b',' {
            self.output.remove(idx - 1);
            return;
        }

        if let Some(relative_index) = self.output[min_index..].rfind(',') {
            self.output.remove(min_index + relative_index);
        }
    }

    /// Insert `text` before any trailing whitespace in the output buffer.
    pub(super) fn insert_before_last_whitespace(&mut self, text: &str) {
        let bytes = self.output.as_bytes();
        let mut idx = bytes.len();
        while idx > 0 && matches!(bytes[idx - 1], b' ' | b'\n' | b'\r' | b'\t') {
            idx -= 1;
        }
        self.output.insert_str(idx, text);
    }

    /// Write chars from input slice directly to output — no intermediate String.
    pub(super) fn push_slice_to_output(&mut self, start: usize, end: usize) {
        for i in start..end {
            self.output.push(self.chars[i]);
        }
    }

    /// Check if input char slice equals a keyword — no allocation.
    pub(super) fn slice_eq(&self, start: usize, end: usize, keyword: &str) -> bool {
        if end - start != keyword.len() {
            return false;
        }
        keyword
            .chars()
            .enumerate()
            .all(|(i, c)| self.chars[start + i] == c)
    }

    /// Push a char to output, escaping it for JSON strings.
    pub(super) fn push_string_char(&mut self, c: char) {
        if c >= '\u{0020}' && c != '"' && c != '\\' {
            self.output.push(c);
            return;
        }

        match c {
            '"' => self.output.push_str("\\\""),
            '\\' => self.output.push_str("\\\\"),
            '\n' => self.output.push_str("\\n"),
            '\r' => self.output.push_str("\\r"),
            '\t' => self.output.push_str("\\t"),
            '\x08' => self.output.push_str("\\b"),
            '\x0C' => self.output.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(self.output, "\\u{:04x}", c as u32);
            }
            _ => self.output.push(c),
        }
    }

    fn compute_line_col(&self, pos: usize) -> (usize, usize) {
        crate::line_column(self.chars.iter().take(pos).copied())
    }

    pub(super) fn error_kind(&self, msg: &str, kind: JsonRepairErrorKind) -> JsonRepairError {
        let (line, col) = self.compute_line_col(self.pos);
        JsonRepairError::with_kind(msg, self.pos, kind).with_location(line, col)
    }

    pub(super) fn error_at_kind(
        &self,
        msg: &str,
        pos: usize,
        kind: JsonRepairErrorKind,
    ) -> JsonRepairError {
        let (line, col) = self.compute_line_col(pos);
        JsonRepairError::with_kind(msg, pos, kind).with_location(line, col)
    }

    pub(super) fn error_char_kind(
        &self,
        prefix: &str,
        kind: JsonRepairErrorKind,
    ) -> JsonRepairError {
        let msg = if let Some(c) = self.peek() {
            format!("{prefix} \"{c}\"")
        } else {
            prefix.to_string()
        };
        let (line, col) = self.compute_line_col(self.pos);
        JsonRepairError::with_kind(msg, self.pos, kind).with_location(line, col)
    }

    /// Find previous non-whitespace character index from `start` backwards.
    pub(super) fn prev_non_whitespace_index(&self, start: usize) -> Option<usize> {
        let mut idx = start;
        loop {
            let c = self.peek_at(idx)?;
            if !chars::is_whitespace(c) {
                return Some(idx);
            }
            if idx == 0 {
                return None;
            }
            idx -= 1;
        }
    }

    /// A comma, LF or bare CR can separate complete values before spaces/tabs.
    /// Works on bytes to avoid UTF-8 decoding overhead.
    pub(super) fn output_ends_with_comma_or_newline(&self) -> bool {
        let bytes = self.output.as_bytes();
        let mut i = bytes.len();
        while i > 0 {
            match bytes[i - 1] {
                b' ' | b'\t' => i -= 1,
                b',' | b'\n' | b'\r' => return true,
                _ => return false,
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_buffer_is_sized_by_scalar_count_not_utf8_bytes() {
        for text in ["a", "é", "汉", "🦀", "e\u{301}混合🦀"] {
            let input = format!(r#"{{"text":"{}"}}"#, text.repeat(257));
            let parser = JsonRepairer::new(&input, RepairOptions::default());
            assert_eq!(parser.chars.capacity(), input.chars().count());
            assert!(parser.chars.iter().copied().eq(input.chars()));
            assert_eq!(parser.repair().unwrap(), input);
        }
    }
}
