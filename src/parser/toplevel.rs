use crate::chars;
use crate::error::JsonRepairErrorKind;

use super::JsonRepairer;
use super::Result;

impl JsonRepairer {
    pub fn repair(mut self) -> Result<String> {
        let opened_fence = self.parse_markdown_wrapped_open();

        let processed = if opened_fence && !self.options.is_strict() && self.peek() == Some('{') {
            self.parse_object(false, true)?
        } else {
            self.parse_value(false)?
        };
        if !processed {
            if self.at_end() {
                return Err(self.error_kind(
                    "Unexpected end of json string",
                    JsonRepairErrorKind::UnexpectedEnd,
                ));
            }
            return Err(self.error_char_kind(
                "Unexpected character",
                JsonRepairErrorKind::UnexpectedCharacter,
            ));
        }

        let mut closed_fence = self.parse_markdown_wrapped_close();

        let processed_comma = self.parse_char(',');
        if processed_comma {
            self.parse_whitespace_and_comments();
            // A trailing comma inside a fenced block can leave its closing
            // backticks looking like a second value. Keep tagged openers intact.
            if opened_fence
                && !closed_fence
                && self.matches_at(self.pos, "```")
                && !self
                    .peek_at(self.pos + 3)
                    .is_some_and(chars::is_identifier_char)
            {
                closed_fence = self.parse_markdown_wrapped_close();
            }
        }

        // Whitespace/comment scanning has already consumed comments unless preserved.
        // Regex-like literals are values too, including in the second record.
        let processed_ndjson = self
            .peek()
            .is_some_and(|c| c == '/' || chars::is_start_of_value(c))
            && self.output_ends_with_comma_or_newline();
        if processed_ndjson {
            // Newline/comma delimited JSON on root level.
            if !processed_comma {
                self.insert_before_last_whitespace(",");
            }
            self.parse_ndjson()?;
        } else if processed_comma {
            // Remove trailing comma after a single root value.
            self.strip_trailing_comma(0);
        }

        // Repair redundant closing brackets at the root level.
        let surplus_start = self.pos;
        while matches!(self.peek(), Some('}') | Some(']')) {
            self.pos += 1;
            self.parse_whitespace_and_comments();
        }

        // A terminal closing fence may follow surplus root closers. Only
        // consume an exact untagged fence here, not an opener or trailing text.
        if !self.options.is_strict()
            && !closed_fence
            && !processed_ndjson
            && self.pos > surplus_start
            && self.at_terminal_fence()
        {
            self.parse_markdown_wrapped_close();
        }

        // Optional trailing semicolons.
        while self.peek() == Some(';') {
            self.pos += 1;
            self.parse_whitespace_and_comments();
        }

        if self.at_end() {
            return Ok(self.output);
        }

        let error = self.error_char_kind(
            "Unexpected character",
            JsonRepairErrorKind::UnexpectedCharacter,
        );
        if !self.options.is_strict() && self.pos > surplus_start && self.peek() == Some(',') {
            return self.try_swapped_record_closers(surplus_start).ok_or(error);
        }
        if !self.options.is_strict() && self.peek() == Some('[') {
            return self.try_truncated_label().ok_or(error);
        }
        if !self.options.is_strict() && self.peek() == Some('{') {
            return self.try_braced_text().ok_or(error);
        }
        Err(error)
    }

    // The ordinary parser closed the root after a bare string, leaving
    // "{" unconsumed. Only quote a first member of the form word{words}tail.
    // One exact replay checks the enclosing brace and any following fields.
    fn try_braced_text(mut self) -> Option<String> {
        if !self.output.ends_with("\"}") {
            return None;
        }
        let prefix = &self.chars[..self.pos];
        let first = |s: &[char]| s.iter().position(|&c| !chars::is_whitespace(c));
        let open = first(prefix)?;
        let colon = prefix.iter().position(|&c| c == ':')?;
        if prefix[open] != '{' {
            return None;
        }
        let key = open + 1 + first(prefix.get(open + 1..colon)?)?;
        let last = self.prev_non_whitespace_index(colon - 1)?;
        let bare = prefix[key] != '"';
        if bare
            && (!chars::is_identifier_start(prefix[key])
                || !prefix[key..=last]
                    .iter()
                    .copied()
                    .all(chars::is_identifier_char))
        {
            return None;
        }
        let start = colon + 1 + first(&prefix[colon + 1..])?;
        if !prefix[start..].iter().all(|ch| ch.is_alphabetic()) {
            return None;
        }

        let words_end = |i: usize| {
            i + self.chars[i..]
                .iter()
                .take_while(|ch| ch.is_alphabetic() || **ch == ' ')
                .count()
        };
        let inner = self.pos + 1;
        let close = words_end(inner);
        if !self.peek_at(inner)?.is_alphabetic() || self.peek_at(close)? != '}' {
            return None;
        }
        let suffix = close + 1;
        let mut end = if self.peek_at(suffix)?.is_alphabetic() {
            words_end(suffix)
        } else {
            suffix
        };
        while self.chars[end - 1] == ' ' {
            end -= 1;
        }
        self.chars.insert(end, '"');
        self.chars.insert(start, '"');
        if bare {
            self.chars.insert(last + 1, '"');
            self.chars.insert(key, '"');
        }
        self.retry_exact_value()
    }

    // At EOF the conservative string parser can leave a label like [INFO]
    // outside the object. Only reconsider a failed parse, and only if adding
    // the final quote and brace yields one otherwise unchanged object.
    fn try_truncated_label(mut self) -> Option<String> {
        if self.chars.iter().find(|&&c| !chars::is_whitespace(c)) != Some(&'{') {
            return None;
        }
        let end = self.prev_non_whitespace_index(self.chars.len() - 1)?;
        let ['[', tag @ .., ']'] = self.chars.get(self.pos..=end)? else {
            return None;
        };
        if tag.is_empty() || !tag.iter().all(|c| c.is_alphanumeric()) {
            return None;
        }
        self.chars.splice(end + 1..end + 1, ['"', '}']);
        self.retry_exact_value()
    }

    pub(super) fn at_terminal_fence(&self) -> bool {
        self.matches_at(self.pos, "```")
            && self.chars[self.pos + 3..].iter().all(|&ch| {
                matches!(ch, ' ' | '\t' | '\r' | '\n') || chars::is_special_whitespace(ch)
            })
    }

    // In an array of records, a transposed inner pair can make the parser
    // close the root early: ...}}]},{... instead of ...}]}},{...
    // Only retry at the failed sibling separator, never on a successful parse.
    fn try_swapped_record_closers(mut self, surplus_start: usize) -> Option<String> {
        let first = |s: &[char]| s.iter().copied().find(|&c| !chars::is_whitespace(c));
        if first(&self.chars) != Some('[') || first(&self.chars[self.pos + 1..]) != Some('{') {
            return None;
        }
        let prev = |i: usize| self.prev_non_whitespace_index(i.checked_sub(1)?);
        let record = prev(self.pos)?;
        let bracket = prev(record)?;
        let brace = prev(bracket)?;
        if record != surplus_start
            || self.chars[record] != '}'
            || self.chars[bracket] != ']'
            || self.chars[brace] != '}'
            || self.chars[prev(brace)?] != '}'
        {
            return None;
        }

        self.chars.swap(brace, bracket);
        self.retry_exact_value()
    }

    // Reuse the root buffers. One complete value must now parse without
    // any further changes. parse_value cannot re-enter these fallbacks.
    fn retry_exact_value(mut self) -> Option<String> {
        self.output.clear();
        self.pos = 0;
        self.options = crate::RepairOptions::strict();
        if self.parse_value(false).ok()? && self.at_end() && self.output.chars().eq(self.chars) {
            Some(self.output)
        } else {
            None
        }
    }

    // Only the first bare line may contain a contraction like "Here's".
    // Look for plain prose followed by an object on the next line; leave
    // quotes, escapes and structural punctuation to the normal scanner.
    pub(super) fn is_lead_in_apostrophe(&self, start: usize) -> bool {
        if self.options.is_strict()
            || self.depth != 0
            || self.pos == start
            || !self.chars[self.pos - 1].is_alphabetic()
            || !self.peek_at(self.pos + 1).is_some_and(char::is_alphabetic)
            || !self.chars[..start].iter().rev().all(|c| c.is_whitespace())
            || !self.chars[start..self.pos]
                .iter()
                .all(|c| c.is_alphabetic() || matches!(c, ' ' | '\t'))
        {
            return false;
        }

        let mut end = self.pos + 1;
        while self
            .peek_at(end)
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, ' ' | '\t' | ':'))
        {
            end += 1;
        }
        if self.peek_at(end) == Some('\r') {
            end += 1;
        }
        if self.peek_at(end) != Some('\n') {
            return false;
        }
        end += 1;
        while matches!(self.peek_at(end), Some(' ' | '\t')) {
            end += 1;
        }
        self.peek_at(end) == Some('{')
    }

    fn parse_ndjson(&mut self) -> Result<()> {
        let mut initial = true;
        let mut processed_value = true;
        // repair() has already inserted or consumed the separator before the
        // first additional value.
        let mut pending_comma = self.output.rfind(',');
        while processed_value {
            if !initial {
                let processed_comma = self.parse_char(',');
                if !processed_comma {
                    self.insert_before_last_whitespace(",");
                }
                pending_comma = self.output.rfind(',');
            } else {
                initial = false;
            }

            processed_value = self.parse_value(false)?;
        }

        if !processed_value {
            if let Some(index) = pending_comma {
                self.output.remove(index);
            }
        }

        self.output.insert_str(0, "[\n");
        self.output.push_str("\n]");
        Ok(())
    }
}
