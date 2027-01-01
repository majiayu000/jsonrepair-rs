use crate::chars;

use super::JsonRepairer;
use super::Result;

impl JsonRepairer {
    /// Parse JSON/Python/JS keywords or fall back to unquoted string.
    /// Compares directly on char slice without allocating.
    pub(super) fn parse_keyword_or_unquoted(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        let start = self.pos;
        if !self.peek().is_some_and(chars::is_identifier_start) {
            return Ok(false);
        }
        while self.peek().is_some_and(chars::is_identifier_char) {
            self.pos += 1;
        }

        let replacement = match self.keyword_replacement(start, self.pos) {
            Some(value) if !self.continues_unquoted_label() => value,
            _ => {
                self.pos = start;
                return self.parse_unquoted_string(false, is_wrapper_argument);
            }
        };

        self.output.push_str(replacement);
        Ok(true)
    }

    fn continues_unquoted_label(&self) -> bool {
        // The ASCII identifier scan stops inside labels such as NaN值,
        // false-positive, None.txt and null@123.test. A domain may start
        // with a digit; '-' and '.' can instead start adjacent numbers.
        match self.peek() {
            Some('@') => self
                .peek_at(self.pos + 1)
                .is_some_and(char::is_alphanumeric),
            Some(ch @ ('-' | '.')) => {
                self.peek_at(self.pos + 1).is_some_and(char::is_alphabetic)
                    && (ch != '-' || self.non_finite_end(self.pos + 1).is_none())
            }
            Some('#' | '/') if self.options.preserve_comment_markers => true,
            Some(ch) => ch.is_alphanumeric(),
            None => false,
        }
    }

    /// Parse signed special values like `-Infinity` and `+NaN`.
    pub(super) fn parse_signed_keyword(&mut self) -> Result<bool> {
        let start = self.pos;
        if !matches!(self.peek(), Some('+') | Some('-')) {
            return Ok(false);
        }

        self.pos += 1;
        while let Some(c) = self.peek() {
            if matches!(c, ' ' | '\t' | '\r') || (c != '\n' && chars::is_special_whitespace(c)) {
                self.pos += 1;
                continue;
            }
            break;
        }
        if let Some(end) = self.non_finite_end(self.pos) {
            self.pos = end;
            self.output.push_str("null");
            return Ok(true);
        }

        self.pos = start;
        Ok(false)
    }

    fn keyword_replacement(&self, start: usize, end: usize) -> Option<&'static str> {
        let first_lower = self.chars[start].to_ascii_lowercase();
        match end.saturating_sub(start) {
            3 if first_lower == 'n' && self.is_case_insensitive_keyword(start, end, "nan") => {
                return Some("null");
            }
            4 => {
                if first_lower == 't' && self.is_case_insensitive_keyword(start, end, "true") {
                    return Some("true");
                }
                if first_lower == 'n'
                    && (self.is_case_insensitive_keyword(start, end, "null")
                        || self.is_case_insensitive_keyword(start, end, "none"))
                {
                    return Some("null");
                }
            }
            5 if first_lower == 'f' && self.is_case_insensitive_keyword(start, end, "false") => {
                return Some("false");
            }
            8 if first_lower == 'i' && self.is_case_insensitive_keyword(start, end, "infinity") => {
                return Some("null");
            }
            9 if first_lower == 'u'
                && self.is_case_insensitive_keyword(start, end, "undefined") =>
            {
                return Some("null");
            }
            _ => {}
        }
        None
    }

    fn is_case_insensitive_keyword(&self, start: usize, end: usize, keyword: &str) -> bool {
        if end - start != keyword.len() {
            return false;
        }

        keyword
            .chars()
            .enumerate()
            .all(|(offset, expected)| self.chars[start + offset].eq_ignore_ascii_case(&expected))
    }

    // Use the same boundary when a missing comma precedes -NaN or -Infinity.
    fn non_finite_end(&self, start: usize) -> Option<usize> {
        ["nan", "infinity"].iter().find_map(|word| {
            let end = start + word.len();
            (end <= self.chars.len()
                && self.is_case_insensitive_keyword(start, end, word)
                && self.peek_at(end).map_or(true, |c| {
                    (chars::is_delimiter(c) || chars::is_whitespace(c))
                        && !(self.options.preserve_comment_markers && c == '/')
                }))
            .then_some(end)
        })
    }
}
