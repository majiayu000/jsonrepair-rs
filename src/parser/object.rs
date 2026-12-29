use crate::chars;
use crate::error::JsonRepairErrorKind;

use super::JsonRepairer;
use super::Result;

impl JsonRepairer {
    pub(super) fn parse_object(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        if self.peek() != Some('{') {
            return Ok(false);
        }

        self.enter_container()?;
        let was_in_object = self.in_object;
        self.in_object = true;
        self.output.push('{');
        let frame_start = self.output.len();
        self.pos += 1;
        self.parse_whitespace_and_comments();

        // Empty separators before the first member do not create properties.
        while self.skip_char(',') {
            self.parse_whitespace_and_comments();
        }

        let mut initial = true;
        while !self.at_end()
            && self.peek() != Some('}')
            && !(is_wrapper_argument && self.peek() == Some(')'))
        {
            if !initial {
                let processed_comma = self.parse_char(',');
                if !processed_comma {
                    // Missing comma.
                    self.insert_before_last_whitespace(",");
                }
                self.parse_whitespace_and_comments();
                if processed_comma {
                    // Keep the first separator and all intervening whitespace.
                    while self.skip_char(',') {
                        self.parse_whitespace_and_comments();
                    }
                }
                if is_wrapper_argument && self.peek() == Some(')') {
                    self.strip_trailing_comma(frame_start);
                    break;
                }
            } else {
                initial = false;
            }

            if self.peek() == Some('.') {
                self.parse_skip_ellipsis();
            }

            let key_start = self.pos;
            let key_output = self.output.len();
            let processed_key = self.parse_object_key()?;
            if !processed_key {
                let near_end = self.at_end()
                    || matches!(self.peek(), Some('}') | Some('{') | Some(']') | Some('['));
                if near_end {
                    // Trailing comma.
                    self.strip_trailing_comma(frame_start);
                } else {
                    return Err(self.error_kind(
                        "Object key expected",
                        JsonRepairErrorKind::ObjectKeyExpected,
                    ));
                }
                break;
            }

            self.parse_whitespace_and_comments();
            let quoted_assignment =
                self.peek() == Some('=') && chars::is_quote(self.chars[key_start]);
            let processed_colon = if self.parse_char(':') {
                true
            } else if self.peek() == Some('=') {
                // Non-standard, commonly seen in JS-ish objects.
                self.output.push(':');
                self.pos += 1;
                true
            } else {
                false
            };

            let truncated = self.at_end();
            if !processed_colon {
                if self.peek().is_some_and(chars::is_start_of_value) || truncated {
                    // Missing colon.
                    self.insert_before_last_whitespace(":");
                } else {
                    return Err(
                        self.error_kind("Colon expected", JsonRepairErrorKind::ColonExpected)
                    );
                }
            }

            let mut processed_value = self.parse_value(false)?;
            if quoted_assignment {
                // A keyword may stop just before a dangling end quote.
                let dangling = self.peek() == Some(self.chars[key_start])
                    && self.peek_at(self.pos + 1) == Some(':');
                if dangling || (self.peek() == Some(':') && self.output.trim_end().ends_with('"')) {
                    let colon = self.pos + usize::from(dangling);
                    self.recover_assignment_key(key_start, key_output, colon)?;
                    processed_value = self.parse_value(false)?;
                }
            }
            if !processed_value {
                if processed_colon || truncated {
                    // Missing object value.
                    self.output.push_str("null");
                } else {
                    return Err(
                        self.error_kind("Colon expected", JsonRepairErrorKind::ColonExpected)
                    );
                }
            }
        }

        if self.peek() == Some('}') {
            self.output.push('}');
            self.pos += 1;
        } else {
            // Missing closing brace.
            self.insert_before_last_whitespace("}");
        }

        self.leave_container();
        self.in_object = was_in_object;
        Ok(true)
    }

    // In {"a"="b":2}, the explicit colon ends a key with embedded quotes.
    // Retry as ordinary string content only through that colon. No lookahead
    // into the next value and no recursive reparse of the object.
    fn recover_assignment_key(
        &mut self,
        start: usize,
        output_start: usize,
        colon: usize,
    ) -> Result<()> {
        let mut key = Self {
            chars: self.chars[start..=colon].to_vec(),
            pos: 0,
            output: String::new(),
            depth: self.depth,
            in_object: true,
            options: self.options,
        };
        key.parse_string(false)
            .map_err(|e| self.error_at_kind(&e.message, start + e.position, e.kind))?;
        if key.pos != colon - start {
            return Err(self.error_at_kind(
                "Object key expected",
                colon,
                JsonRepairErrorKind::ObjectKeyExpected,
            ));
        }
        self.output.truncate(output_start);
        self.output.push_str(&key.output);
        self.output.push(':');
        self.pos = colon + 1;
        Ok(())
    }

    fn parse_object_key(&mut self) -> Result<bool> {
        if self.parse_key_string()? {
            return Ok(true);
        }
        self.parse_unquoted_string(true, false)
    }

    /// Parse and skip `...` (ellipsis), returning true if found.
    pub(super) fn parse_skip_ellipsis(&mut self) -> bool {
        let mut processed = false;
        loop {
            self.parse_whitespace_and_comments();
            if self.peek() != Some('.') || !self.matches_at(self.pos, "...") {
                break;
            }

            processed = true;
            self.pos += 3;
            self.parse_whitespace_and_comments();
            while self.skip_char(',') {
                self.parse_whitespace_and_comments();
            }
        }
        processed
    }
}
