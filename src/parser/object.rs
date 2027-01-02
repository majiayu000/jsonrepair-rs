use crate::chars;
use crate::error::JsonRepairErrorKind;

use super::object_keys::ObjectKeys;
use super::JsonRepairer;
use super::Result;

// After inserting a key quote, require the remaining object to need no
// other edits. Check each span once, up to the next insertion or closing brace.
struct KeyRepair {
    input: usize,
    output: usize,
    failure: usize,
}

impl JsonRepairer {
    pub(super) fn parse_object(
        &mut self,
        is_wrapper_argument: bool,
        fenced_root: bool,
    ) -> Result<bool> {
        if self.peek() != Some('{') {
            return Ok(false);
        }

        self.enter_container()?;
        let was_in_object = self.in_object;
        self.in_object = true;
        self.output.push('{');
        let frame_start = self.output.len();
        self.pos += 1;
        let body_start = self.pos;
        self.parse_whitespace_and_comments();

        // Empty separators before the first member do not create properties.
        while self.skip_char(',') {
            self.parse_whitespace_and_comments();
        }

        let mut initial = true;
        let mut repair: Option<KeyRepair> = None;
        let mut keys = ObjectKeys::default();
        while !self.at_end()
            && self.peek() != Some('}')
            && !(is_wrapper_argument && self.peek() == Some(')'))
        {
            if !initial {
                // Leave the closing fence for the root parser, not a new
                // backtick-quoted key. Only the final brace may be missing.
                if fenced_root
                    && self.at_terminal_fence()
                    && self.chars[body_start..self.pos]
                        .iter()
                        .rev()
                        .find(|&&c| !matches!(c, ' ' | '\t'))
                        == Some(&'\n')
                    && self.output[frame_start..]
                        .chars()
                        .eq(self.chars[body_start..self.pos].iter().copied())
                {
                    break;
                }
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

            // The output key may include whitespace copied after its quote.
            let mut key_end = if keys.active() {
                key_output + self.output[key_output..].trim_end().len()
            } else {
                // The first inferred key records its own rewritten boundary.
                0
            };
            self.parse_whitespace_and_comments();
            let quoted_assignment =
                self.peek() == Some('=') && chars::is_quote(self.chars[key_start]);
            let mut array_key = None;
            let processed_colon = if self.parse_char(':') {
                true
            } else if self.peek() == Some('=') {
                // Non-standard, commonly seen in JS-ish objects.
                self.output.push(':');
                self.pos += 1;
                true
            } else if self.peek().is_some_and(chars::is_start_of_value) || self.at_end() {
                if let Some(colon) = self.array_key_colon(key_start) {
                    // The string parser supplied a quote *after* the separator.
                    // Move it before parsing the array, not after copying its contents.
                    let end = key_output + (colon - key_start); // ASCII identifier
                    self.output.truncate(end);
                    self.output.push('"');
                    key_end = self.output.len();
                    array_key = Some(end);
                    self.pos = colon;
                    self.parse_char(':')
                } else {
                    // Missing colon.
                    self.insert_before_last_whitespace(":");
                    false
                }
            } else if let Some(colon) = self.literal_key_colon(key_start) {
                if let Some(previous) = &repair {
                    self.check_key_tail(previous, key_start, key_output)?;
                }
                self.output.truncate(key_output);
                self.output.extend(&self.chars[key_start..colon]);
                self.output.push('"');
                key_end = self.output.len();
                repair = Some(KeyRepair {
                    input: colon,
                    output: self.output.len(),
                    failure: self.pos,
                });
                self.pos = colon;
                self.parse_char(':')
            } else {
                return Err(self.error_kind("Colon expected", JsonRepairErrorKind::ColonExpected));
            };

            let truncated = self.at_end();
            let mut inferred = false;
            let mut processed_value = if let Some(end) = array_key {
                // Read the array once. Its parser knows whether the closing
                // bracket was consumed or synthesized, even with comments.
                self.parse_whitespace_and_comments();
                let closed = self.parse_array_with_closer(false)?;
                self.parse_whitespace_and_comments();
                if closed != Some(true) || !matches!(self.peek(), Some(',' | '}')) {
                    // Preserve the original key choice for truncated values.
                    self.output.insert(end, ':');
                    key_end += 1;
                } else {
                    inferred = true;
                }
                closed.is_some()
            } else {
                self.parse_value(false)?
            };
            if quoted_assignment {
                // A keyword may stop just before a dangling end quote.
                let dangling = self.peek() == Some(self.chars[key_start])
                    && self.peek_at(self.pos + 1) == Some(':');
                if dangling || (self.peek() == Some(':') && self.output.trim_end().ends_with('"')) {
                    let colon = self.pos + usize::from(dangling);
                    self.recover_assignment_key(key_start, key_output, colon)?;
                    key_end = self.output.len() - 1; // explicit recovered separator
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
            if let Some(position) = keys.observe(
                &self.output,
                frame_start,
                key_output,
                key_end,
                key_start,
                inferred,
            ) {
                return Err(self.error_at_kind(
                    "Ambiguous inferred array key",
                    position,
                    JsonRepairErrorKind::ColonExpected,
                ));
            }
        }

        if self.peek() == Some('}') {
            self.output.push('}');
            self.pos += 1;
        } else {
            // Missing closing brace.
            self.insert_before_last_whitespace("}");
        }

        if let Some(last) = &repair {
            // Include the closing brace: a synthesized one must not match.
            self.check_key_tail(last, self.pos, self.output.len())?;
        }
        self.leave_container();
        self.in_object = was_in_object;
        Ok(true)
    }

    // Inspect only the consumed key, never the array or the remaining document.
    fn identifier_colon(&self, start: usize) -> Option<usize> {
        let key = &self.chars[start..self.pos];
        let ['"', first, ..] = key else { return None };
        if !chars::is_identifier_start(*first) {
            return None;
        }
        let colon = key.iter().position(|&c| c == ':')?;
        if !key[1..colon].iter().copied().all(chars::is_identifier_char) {
            return None;
        }
        Some(start + colon)
    }

    fn array_key_colon(&self, start: usize) -> Option<usize> {
        if self.options.is_strict() || self.peek() != Some('[') {
            return None;
        }
        let colon = self.identifier_colon(start)?;
        self.chars[colon + 1..self.pos]
            .iter()
            .all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
            .then_some(colon)
    }

    // Only reconsider a failed key ending at a member boundary. A real
    // closing quote, escape, or any other text rules out this interpretation.
    fn literal_key_colon(&self, start: usize) -> Option<usize> {
        if self.options.is_strict() || !matches!(self.peek(), Some(',' | '}')) {
            return None;
        }
        let colon = self.identifier_colon(start)?;
        let value = &self.chars[colon + 1..self.pos];
        let non_space = |c: &char| !matches!(c, ' ' | '\t' | '\r' | '\n');
        let left = value.iter().position(non_space)?;
        let right = value.iter().rposition(non_space)?;
        matches!(
            &value[left..=right],
            ['n', 'u', 'l', 'l'] | ['t', 'r', 'u', 'e'] | ['f', 'a', 'l', 's', 'e']
        )
        .then_some(colon)
    }

    fn check_key_tail(&self, repair: &KeyRepair, input: usize, output: usize) -> Result<()> {
        if !self.output.get(repair.output..output).is_some_and(|tail| {
            tail.chars()
                .eq(self.chars[repair.input..input].iter().copied())
        }) {
            return Err(self.error_at_kind(
                "Colon expected",
                repair.failure,
                JsonRepairErrorKind::ColonExpected,
            ));
        }
        Ok(())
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
