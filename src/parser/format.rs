use crate::chars;

use super::JsonRepairer;
use super::Result;

impl JsonRepairer {
    // Only after a direct string ran to EOF: accept a single missing quote
    // before the root brace, not a fence embedded in a completed string.
    pub(super) fn fenced_value_end(&self, start: usize, output: usize) -> Option<usize> {
        if self.depth != 1 || self.options.is_strict() {
            return None;
        }
        let non_space = |c: &char| !matches!(c, ' ' | '\t' | '\r' | '\n');
        let fence = self.chars.iter().rposition(non_space)?.checked_sub(2)?;
        if !self.matches_at(fence, "```") || fence <= start {
            return None;
        }
        let brace = self.chars[..fence].iter().rposition(non_space)?;
        if self.chars[brace] != '}'
            || self.chars[start + 1..brace]
                .iter()
                .any(|c| c.is_control() || matches!(c, '"' | '\\' | '{' | '}' | '`'))
        {
            return None;
        }

        // The prefix must be an unaltered object after removing just the
        // opening marker. Do not combine this retry with other repairs.
        let open = self.chars.iter().position(non_space)?;
        if !self.matches_at(open, "```") {
            return None;
        }
        let body = if self.matches_at(open + 3, "json") {
            open + 7
        } else {
            open + 3
        };
        let prefix = self.chars.get(body..start)?;
        (prefix.iter().find(|c| non_space(c)) == Some(&'{')
            && self.output[..output]
                .chars()
                .eq(self.chars[..open].iter().chain(prefix).copied()))
        .then_some(brace)
    }

    pub(super) fn parse_markdown_fenced(&mut self) -> Result<bool> {
        if !self.matches_at(self.pos, "```") {
            return Ok(false);
        }

        self.enter_container()?;
        self.pos += 3; // skip opening ```

        // Optional language tag: ```json
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' || c == '$' {
                self.pos += 1;
            } else {
                break;
            }
        }

        self.parse_whitespace_and_comments();

        let processed_value = self.parse_value(false)?;
        if !processed_value {
            self.leave_container();
            return Ok(false);
        }

        self.parse_whitespace_and_comments();

        if self.matches_at(self.pos, "```") {
            self.pos += 3;
        }

        self.leave_container();
        Ok(true)
    }

    pub(super) fn parse_markdown_wrapped_open(&mut self) -> bool {
        self.parse_whitespace_and_comments();
        for block in ["```", "[```", "{```"] {
            if self.matches_at(self.pos, block) {
                self.pos += block.len();

                // Optional language tag like ```json
                while self.peek().is_some_and(chars::is_identifier_char) {
                    self.pos += 1;
                }

                self.parse_whitespace_and_comments();
                return true;
            }
        }
        false
    }

    pub(super) fn parse_markdown_wrapped_close(&mut self) -> bool {
        self.parse_whitespace_and_comments();
        for block in ["```", "```]", "```}"] {
            if self.matches_at(self.pos, block) {
                self.pos += block.len();
                self.parse_whitespace_and_comments();
                return true;
            }
        }
        false
    }

    /// Return the end of a regex-like token, including its flags. Both parsing
    /// and wrapper lookahead must ignore unescaped slashes inside a class.
    pub(super) fn regex_end(&self, mut pos: usize) -> Option<usize> {
        let mut escaped = false;
        let mut in_class = false;
        let mut fallback = None;
        // A slash in an unfinished class can end a malformed value only at
        // an actual value boundary. Otherwise a second '[' is class data.
        let ends_value = |end| {
            self.peek_at(end).map_or(true, |ch| {
                chars::is_whitespace(ch)
                    || matches!(ch, ',' | '}' | ']' | ')' | ';' | '#')
                    || self.matches_at(end, "//")
                    || self.matches_at(end, "/*")
            })
        };
        while let Some(c) = self.peek_at(pos) {
            if matches!(c, '\n' | '\r') {
                break;
            }
            if !escaped {
                match c {
                    '[' if in_class && fallback.is_some_and(ends_value) => break,
                    '[' => in_class = true,
                    ']' => in_class = false,
                    '/' => {
                        let mut end = pos + 1;
                        while self.peek_at(end).is_some_and(|ch| ch.is_ascii_alphabetic()) {
                            end += 1;
                        }
                        if !in_class {
                            // An unmatched '[' may have led us into the next value.
                            if fallback.is_some() && !ends_value(end) {
                                break;
                            }
                            return Some(end);
                        }
                        fallback.get_or_insert(end);
                    }
                    _ => {}
                }
            }
            escaped = c == '\\' && !escaped;
            pos += 1;
        }
        fallback
    }

    pub(super) fn parse_regex_as_string(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        if self.peek() != Some('/') {
            return Ok(false);
        }
        self.pos += 1;
        self.output.push('"');
        self.output.push('/');
        let mut escaped = false;
        let regex_end = self.regex_end(self.pos);
        let mut parenthesis_depth = 0usize;
        let mut in_character_class = false;
        let mut wrapper_boundary = None;

        loop {
            match self.peek() {
                None | Some('\n') | Some('\r') => {
                    if let Some((input_end, output_end)) = wrapper_boundary {
                        // Only a missing slash permits repairing before the wrapper close.
                        self.pos = input_end;
                        self.output.truncate(output_end);
                    }
                    self.output.push('/');
                    self.output.push('"');
                    return Ok(true);
                }
                Some(c) => {
                    if is_wrapper_argument && !escaped && wrapper_boundary.is_none() {
                        match c {
                            '[' => in_character_class = true,
                            ']' => in_character_class = false,
                            '(' if !in_character_class => parenthesis_depth += 1,
                            ')' if !in_character_class => {
                                if parenthesis_depth > 0 {
                                    parenthesis_depth -= 1;
                                } else {
                                    // Keep scanning when regex data follows this candidate.
                                    let next =
                                        self.chars[self.pos + 1..].iter().copied().find(|&ch| {
                                            !chars::is_whitespace(ch) || matches!(ch, '\n' | '\r')
                                        });
                                    if next.map_or(true, |ch| {
                                        chars::is_unquoted_string_delimiter(ch)
                                            || matches!(ch, ')' | '#')
                                    }) {
                                        wrapper_boundary = Some((self.pos, self.output.len()));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    self.pos += 1;
                    self.push_string_char(c);
                    if Some(self.pos) == regex_end {
                        self.output.push('"');
                        return Ok(true);
                    }
                    escaped = c == '\\' && !escaped;
                }
            }
        }
    }
}
