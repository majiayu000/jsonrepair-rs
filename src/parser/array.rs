use crate::chars;

use super::JsonRepairer;
use super::Result;

impl JsonRepairer {
    pub(super) fn parse_array(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        Ok(self.parse_array_with_closer(is_wrapper_argument)?.is_some())
    }

    // None means not an array; Some records whether this array consumed its
    // own closing bracket (rather than synthesizing one during repair).
    pub(super) fn parse_array_with_closer(
        &mut self,
        is_wrapper_argument: bool,
    ) -> Result<Option<bool>> {
        if self.peek() != Some('[') {
            return Ok(None);
        }

        self.enter_container()?;
        let was_in_object = self.in_object;
        self.in_object = false;
        self.output.push('[');
        let frame_start = self.output.len();
        self.pos += 1;
        self.parse_whitespace_and_comments();

        // Skip surplus leading commas: [,,1,2]
        while self.skip_char(',') {
            self.parse_whitespace_and_comments();
        }

        let mut initial = true;
        while !self.at_end()
            && self.peek() != Some(']')
            && !(is_wrapper_argument && self.peek() == Some(')'))
        {
            if !initial {
                let processed_comma = self.parse_char(',');
                if processed_comma {
                    // Keep the first separator, discard extra separators in
                    // this array rather than prematurely ending the container.
                    // Whitespace is copied and comments follow existing policy.
                    self.parse_whitespace_and_comments();
                    while self.skip_char(',') {
                        self.parse_whitespace_and_comments();
                    }
                } else {
                    // Missing comma.
                    self.insert_before_last_whitespace(",");
                }
            } else {
                initial = false;
            }

            if self
                .peek()
                .is_some_and(|c| c == '.' || c == '/' || c == '#' || chars::is_whitespace(c))
            {
                self.parse_skip_ellipsis();
            }

            if is_wrapper_argument && self.peek() == Some(')') {
                self.strip_trailing_comma(frame_start);
                break;
            }

            let processed_value = self.parse_value(false)?;
            if !processed_value {
                // Trailing comma or truncated input.
                self.strip_trailing_comma(frame_start);
                break;
            }
        }

        let closed = self.parse_char(']');
        if !closed {
            // Missing closing array bracket.
            self.insert_before_last_whitespace("]");
        }
        self.leave_container();
        self.in_object = was_in_object;
        Ok(Some(closed))
    }
}
