//! Narrow EOF recovery for a single outer Markdown fence.
use super::{JsonRepairer, Result};

impl JsonRepairer {
    pub(super) fn repair_terminal_fenced_string(
        &mut self,
        start: usize,
        output: usize,
    ) -> Result<bool> {
        if self.depth > 1 {
            if let Some(end) = self.fenced_nested_value_end(start, output) {
                // The original pass validated these literal bytes. Preserve
                // trailing whitespace and escapes inside the value.
                self.output.truncate(output);
                self.output.extend(&self.chars[start..end]);
                self.output.push('"');
                self.pos = end;
                return Ok(true);
            }
        } else if self.in_object {
            // Keep the original root-only #248 retry unchanged.
            if let Some(end) = self.fenced_value_end(start, output) {
                self.pos = start;
                self.output.truncate(output);
                return self.parse_string_internal(false, Some(end), false, false);
            }
        }
        Ok(false)
    }

    /// Recover a nested final string only when the existing output prefix is
    /// an unchanged JSON prefix inside one outer fence. Replay its lexical
    /// container stack, then require every actual closer before the fence.
    /// Earlier braces/brackets belong to the string, not to this exact suffix.
    fn fenced_nested_value_end(&self, start: usize, output: usize) -> Option<usize> {
        if self.depth < 2 || self.options.is_strict() {
            return None;
        }
        let non_space = |c: &char| !matches!(c, ' ' | '\t' | '\r' | '\n');
        let fence = self.chars.iter().rposition(non_space)?.checked_sub(2)?;
        if fence <= start || !self.matches_at(fence, "```") {
            return None;
        }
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
        if !matches!(prefix.iter().find(|c| non_space(c)), Some('{' | '['))
            || !self.output[..output]
                .chars()
                .eq(self.chars[..open].iter().chain(prefix).copied())
        {
            return None;
        }

        // This check runs only after the original string parser reaches EOF.
        // The prefix has already been parsed and is byte-for-byte unchanged,
        // so one lexical pass suffices; quoted brackets do not open containers.
        let mut stack = Vec::with_capacity(self.depth);
        let mut quoted = false;
        let mut escaped = false;
        for &c in prefix {
            if quoted {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    quoted = false;
                }
            } else {
                match c {
                    '"' => quoted = true,
                    '{' => stack.push('}'),
                    '[' => stack.push(']'),
                    '}' | ']' => match stack.pop() {
                        Some(expected) if expected == c && !stack.is_empty() => {}
                        _ => return None,
                    },
                    _ => {}
                }
            }
        }
        if quoted || stack.len() != self.depth {
            return None;
        }

        // Walking backwards from the final fence consumes just the required
        // outer-to-inner closers, including any intervening JSON whitespace.
        let mut end = fence;
        for closer in stack {
            end = self.chars[..end].iter().rposition(non_space)?;
            if end <= start || self.chars[end] != closer {
                return None;
            }
        }
        let text = &self.chars[start + 1..end];
        // Multiple embedded fence markers, or one following an apparent
        // closer, might be a different document. Leave those ambiguous.
        let mut embedded = text
            .windows(3)
            .enumerate()
            .filter(|(_, w)| *w == ['`', '`', '`']);
        if let Some((offset, _)) = embedded.next() {
            if embedded.next().is_some()
                || text[..offset]
                    .iter()
                    .rfind(|c| non_space(c))
                    .is_some_and(|c| matches!(c, '}' | ']'))
            {
                return None;
            }
        }
        // Do not combine the quote insertion with string-content edits.
        if !self.output[output..]
            .chars()
            .take(end - start)
            .eq(self.chars[start..end].iter().copied())
        {
            return None;
        }
        Some(end)
    }
}
