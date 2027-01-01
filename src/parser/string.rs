use crate::chars;
use crate::error::JsonRepairErrorKind;

use super::JsonRepairer;
use super::Result;

mod curly_speech;
mod inline_object;

// Match only these schemes, ignoring ASCII case without rewriting the URL.
const URL_SCHEMES: &[&str] = &[
    "http:", "https:", "ftp:", "mailto:", "file:", "data:", "irc:",
];

impl JsonRepairer {
    /// Parse a quoted string value.
    pub(super) fn parse_string(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        self.parse_string_internal(false, None, is_wrapper_argument, false)
    }

    /// Parse a quoted object key; value-end heuristics do not apply to keys.
    pub(super) fn parse_key_string(&mut self) -> Result<bool> {
        self.parse_string_internal(false, None, false, true)
    }

    fn parse_string_internal(
        &mut self,
        stop_at_delimiter: bool,
        stop_at_index: Option<usize>,
        is_wrapper_argument: bool,
        is_key: bool,
    ) -> Result<bool> {
        let skip_escape_chars =
            self.peek() == Some('\\') && self.peek_at(self.pos + 1).is_some_and(chars::is_quote);
        if skip_escape_chars {
            // repair escaped string start: \"foo\"
            self.pos += 1;
        }

        let quote = match self.peek() {
            Some(c) if chars::is_quote(c) => c,
            _ => return Ok(false),
        };
        let quote_kind = if chars::is_double_quote(quote) {
            0u8
        } else if chars::is_single_quote(quote) {
            1u8
        } else if chars::is_single_quote_like(quote) {
            2u8
        } else {
            3u8
        };

        let input_start = self.pos;
        let output_start = self.output.len();
        self.output.push('"');
        self.pos += 1;
        let mut parenthesis_depth = 0usize;
        let is_wrapper_close = |input: &[char], pos: usize, depth: usize| {
            if !is_wrapper_argument || input.get(pos) != Some(&')') || depth != 0 {
                return false;
            }
            // A colon still belongs to the string; enclosing boundaries end it.
            let next = input[pos + 1..]
                .iter()
                .copied()
                .find(|&ch| !chars::is_whitespace(ch) || matches!(ch, '\n' | '\r'));
            next.map_or(true, |ch| {
                (chars::is_delimiter(ch) && ch != ':') || ch == '#'
            })
        };
        let mut url_followed_by_content = false;
        let mut embedded_quote_open = false;
        let direct = self.in_object && !is_key && !is_wrapper_argument && !skip_escape_chars;
        let try_prose = direct && !stop_at_delimiter && stop_at_index.is_none();
        if quote == '“' && try_prose {
            self.parse_curly_speech()?;
        }

        loop {
            if self.at_end() {
                if try_prose && quote == '"' {
                    if let Some(end) = self.fenced_value_end(input_start, output_start) {
                        self.pos = input_start;
                        self.output.truncate(output_start);
                        return self.parse_string_internal(false, Some(end), false, false);
                    }
                }
                if !stop_at_delimiter
                    && self
                        .pos
                        .checked_sub(1)
                        .and_then(|idx| self.prev_non_whitespace_index(idx))
                        .is_some_and(|idx| chars::is_delimiter(self.chars[idx]))
                {
                    // Retry in conservative mode when we ended after a delimiter.
                    self.pos = input_start;
                    self.output.truncate(output_start);
                    return self.parse_string_internal(true, None, is_wrapper_argument, is_key);
                }

                self.insert_before_last_output_whitespace(output_start + 1, "\"");
                return Ok(true);
            }

            if let Some(idx) = stop_at_index {
                if self.pos == idx {
                    self.insert_before_last_output_whitespace(output_start + 1, "\"");
                    return Ok(true);
                }
            }

            let c = self.chars[self.pos];
            if c == '{' && quote == '"' && try_prose && self.parse_inline_example(input_start)? {
                continue;
            }
            let is_end_quote = match quote_kind {
                0 => chars::is_double_quote(c),
                1 => chars::is_single_quote(c),
                2 => chars::is_single_quote_like(c),
                _ => chars::is_double_quote_like(c),
            };
            if is_end_quote {
                if c == '"'
                    && self.in_object
                    && !is_key
                    && !is_wrapper_argument
                    && !skip_escape_chars
                    && !self.options.is_strict()
                    && self.is_inch_mark(input_start)
                {
                    self.parse_string_char(c)?;
                    continue;
                }

                let quote_pos = self.pos;
                let quote_output_pos = self.output.len();
                // ["a "b""] -> the first quote of `""` closes the embedded "b.
                let closes_embedded_quote = !is_key
                    && embedded_quote_open
                    && self.peek_at(quote_pos + 1) == Some(c)
                    && self.value_ends_after(quote_pos + 2);
                self.output.push('"');
                self.pos += 1;

                self.parse_whitespace_and_comments_with_newline(false);
                let next = self.peek();
                // {"a":"b"2} -> 2 is the next value; {"a":"b"2c"} -> keep the quote.
                let next_value_is_number = |ch: char| {
                    chars::is_digit(ch)
                        && (self.pos > quote_pos + 1
                            || self.number_ends_at(
                                self.pos,
                                (!is_key && !embedded_quote_open).then_some(c),
                            ))
                };
                if !closes_embedded_quote
                    && (stop_at_delimiter
                        || next.is_none()
                        || next.is_some_and(|ch| {
                            ch == '\r'
                                || chars::is_delimiter(ch)
                                || (is_key && ch == '=')
                                || chars::is_quote(ch)
                                || next_value_is_number(ch)
                        }))
                {
                    self.parse_concatenated_string(is_wrapper_argument)?;
                    return Ok(true);
                }

                let prev_non_ws = quote_pos
                    .checked_sub(1)
                    .and_then(|idx| self.prev_non_whitespace_index(idx));
                let prev_char = prev_non_ws.and_then(|idx| self.peek_at(idx));

                if !closes_embedded_quote && prev_char == Some(',') && stop_at_index != prev_non_ws
                {
                    // {"a":"b,c,"d":"e"} -> stop at comma before quote.
                    self.pos = input_start;
                    self.output.truncate(output_start);
                    return self.parse_string_internal(
                        false,
                        prev_non_ws,
                        is_wrapper_argument,
                        is_key,
                    );
                }

                if !closes_embedded_quote && prev_char.is_some_and(chars::is_delimiter) {
                    // End quote likely missing earlier.
                    self.pos = input_start;
                    self.output.truncate(output_start);
                    return self.parse_string_internal(true, None, is_wrapper_argument, is_key);
                }

                // Not a real closing quote: preserve it as string content.
                embedded_quote_open = !embedded_quote_open;
                self.output.truncate(quote_output_pos);
                if c == '"' {
                    self.output.push_str("\\\"");
                } else {
                    self.output.push(c);
                }
                self.pos = quote_pos + 1;
            } else if stop_at_delimiter
                && (chars::is_unquoted_string_delimiter(c)
                    || is_wrapper_close(&self.chars, self.pos, parenthesis_depth))
                && !(c == '/'
                    && url_followed_by_content
                    && !matches!(self.peek_at(self.pos + 1), Some('/' | '*')))
            {
                // Keep a URL on the next line inside the truncated string.
                if c == '\n' {
                    let mut next_start = self.pos + 1;
                    while self
                        .peek_at(next_start)
                        .is_some_and(|ch| matches!(ch, ' ' | '\t' | '\r'))
                    {
                        next_start += 1;
                    }
                    let mut slash_idx = next_start;
                    while self
                        .peek_at(slash_idx)
                        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == ':')
                    {
                        slash_idx += 1;
                    }
                    if self.looks_like_url_start(next_start, slash_idx)
                        || (self.peek_at(slash_idx) == Some('/')
                            && slash_idx + 1 == self.chars.len()
                            && self.ends_with_url_scheme(next_start, slash_idx))
                    {
                        self.parse_string_char(c)?;
                        continue;
                    }
                }

                // URL schemes can follow prose as well as start the string.
                if c == '/'
                    && self.pos > input_start + 1
                    && self.peek_at(self.pos - 1) == Some(':')
                    && self.ends_with_url_scheme(input_start + 1, self.pos)
                {
                    while self.peek().is_some_and(chars::is_url_char) {
                        let url_char = self.chars[self.pos];
                        if is_wrapper_close(&self.chars, self.pos, parenthesis_depth) {
                            break;
                        }
                        if url_char == '(' {
                            parenthesis_depth += 1;
                        } else if url_char == ')' {
                            parenthesis_depth = parenthesis_depth.saturating_sub(1);
                        }
                        self.output.push(self.chars[self.pos]);
                        self.pos += 1;
                    }
                    if self
                        .peek()
                        .is_some_and(|ch| !chars::is_unquoted_string_delimiter(ch))
                    {
                        // Later slashes belong to the continuing quoted content.
                        url_followed_by_content = true;
                        continue;
                    }
                }

                self.insert_before_last_output_whitespace(output_start + 1, "\"");
                self.parse_concatenated_string(is_wrapper_argument)?;
                return Ok(true);
            } else if c == '\\' {
                self.parse_string_escape()?;
            } else {
                if c == '(' {
                    parenthesis_depth += 1;
                } else if c == ')' {
                    parenthesis_depth = parenthesis_depth.saturating_sub(1);
                }
                self.parse_string_char(c)?;
            }

            if skip_escape_chars {
                // Repair escaped outer string wrappers: consume \ before a quote.
                if self.peek() == Some('\\') {
                    self.pos += 1;
                }
            }
        }
    }

    fn parse_string_escape(&mut self) -> Result<()> {
        self.pos += 1; // skip '\'
        let esc = match self.peek() {
            Some(c) => c,
            None => {
                return Ok(());
            }
        };

        if matches!(esc, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') {
            self.output.push('\\');
            self.output.push(esc);
            self.pos += 1;
            return Ok(());
        }

        match esc {
            'u' => {
                let backslash_pos = self.pos.saturating_sub(1);
                let mut digits = 0;
                while digits < 4
                    && self
                        .peek_at(self.pos + 1 + digits)
                        .is_some_and(chars::is_hex)
                {
                    digits += 1;
                }

                if digits == 4 {
                    let code_unit = self.hex_quad(self.pos + 1).ok_or_else(|| {
                        self.error_at_kind(
                            "Invalid unicode escape",
                            backslash_pos,
                            JsonRepairErrorKind::InvalidUnicode,
                        )
                    })?;
                    if (0xD800..=0xDBFF).contains(&code_unit) {
                        let next = self.pos + 5;
                        let low = if self.peek_at(next) == Some('\\')
                            && self.peek_at(next + 1) == Some('u')
                        {
                            self.hex_quad(next + 2)
                        } else {
                            None
                        };
                        if !low.is_some_and(|unit| (0xDC00..=0xDFFF).contains(&unit)) {
                            return Err(self.error_at_kind(
                                "Invalid unicode surrogate pair",
                                backslash_pos,
                                JsonRepairErrorKind::InvalidUnicode,
                            ));
                        }
                        self.output.push_str("\\u");
                        for i in 0..4 {
                            self.output.push(self.chars[self.pos + 1 + i]);
                        }
                        self.output.push_str("\\u");
                        for i in 0..4 {
                            self.output.push(self.chars[next + 2 + i]);
                        }
                        self.pos += 11;
                        return Ok(());
                    }
                    if (0xDC00..=0xDFFF).contains(&code_unit) {
                        return Err(self.error_at_kind(
                            "Invalid unicode surrogate pair",
                            backslash_pos,
                            JsonRepairErrorKind::InvalidUnicode,
                        ));
                    }
                    self.output.push_str("\\u");
                    for i in 0..4 {
                        self.output.push(self.chars[self.pos + 1 + i]);
                    }
                    self.pos += 5; // 'u' + 4 hex digits
                } else if self.pos + 1 + digits >= self.chars.len() {
                    // Truncated unicode at end: end string here.
                    self.pos = self.chars.len();
                } else {
                    let end = (backslash_pos + 6).min(self.chars.len());
                    let snippet: String = self.chars[backslash_pos..end].iter().collect();
                    return Err(self.error_at_kind(
                        &format!("Invalid unicode character \"{snippet}\""),
                        backslash_pos,
                        JsonRepairErrorKind::InvalidUnicode,
                    ));
                }
            }
            '\'' => {
                // Keep a raw apostrophe when escaping single quote.
                self.output.push('\'');
                self.pos += 1;
            }
            '\n' | '\r' => {
                // Line continuation: CRLF is one line ending, not content.
                self.pos += 1;
                if esc == '\r' && self.peek() == Some('\n') {
                    self.pos += 1;
                }
            }
            _ => {
                // Invalid escape: drop '\' and keep char.
                self.push_string_char(esc);
                self.pos += 1;
            }
        }
        Ok(())
    }

    fn hex_quad(&self, start: usize) -> Option<u16> {
        let mut value = 0u16;
        for offset in 0..4 {
            let digit = self.peek_at(start + offset)?.to_digit(16)? as u16;
            value = value * 16 + digit;
        }
        Some(value)
    }

    fn parse_string_char(&mut self, c: char) -> Result<()> {
        if c >= '\u{0020}' && c != '"' && c != '\\' {
            self.output.push(c);
            self.pos += 1;
            return Ok(());
        }

        if c == '"' {
            self.output.push_str("\\\"");
            self.pos += 1;
            return Ok(());
        }

        match c {
            '\n' => self.output.push_str("\\n"),
            '\r' => self.output.push_str("\\r"),
            '\t' => self.output.push_str("\\t"),
            '\x08' => self.output.push_str("\\b"),
            '\x0C' => self.output.push_str("\\f"),
            _ => {
                if !chars::is_valid_string_character(c) {
                    return Err(self.error_kind(
                        &format!("Invalid character {:?}", c),
                        JsonRepairErrorKind::InvalidCharacter,
                    ));
                }
                self.output.push(c);
            }
        }

        self.pos += 1;
        Ok(())
    }

    fn parse_concatenated_string(&mut self, is_wrapper_argument: bool) -> Result<bool> {
        let mut processed = false;

        self.parse_whitespace_and_comments();
        while self.peek() == Some('+') {
            processed = true;
            self.pos += 1;
            self.parse_whitespace_and_comments();

            // Remove end quote and any trailing whitespace/comments after it.
            if let Some(idx) = self.output.rfind('"') {
                self.output.truncate(idx);
            }
            let second_start = self.output.len();
            self.enter_container()?;
            let parsed = self.parse_string(is_wrapper_argument)?;
            self.leave_container();
            if parsed {
                // Remove start quote from second string.
                if second_start < self.output.len() {
                    self.output.remove(second_start);
                }
            } else {
                // '+' not followed by a string.
                self.insert_before_last_whitespace("\"");
            }
        }

        Ok(processed)
    }

    /// Parse unquoted string values and function-call wrappers (MongoDB/JSONP).
    pub(super) fn parse_unquoted_string(
        &mut self,
        is_key: bool,
        is_wrapper_argument: bool,
    ) -> Result<bool> {
        let start = self.pos;

        if !is_key
            && self.peek().is_some_and(chars::is_identifier_start)
            && self.maybe_known_wrapper_start()
            && self.parse_known_wrapper_call()?
        {
            return Ok(true);
        }

        let mut parenthesis_depth = 0usize;
        let mut in_url = !is_key
            && (self.options.preserve_comment_markers || self.options.decode_unquoted_escapes)
            && (self.has_url_scheme_at(start)
                || (self.options.preserve_comment_markers && self.matches_at(start, "//")));
        while let Some(c) = self.peek() {
            if let Some(length) = self.unquoted_json_escape_length(self.pos) {
                // Escaped quotes and slashes belong to the token, not its boundary.
                // Only decoded URL characters keep the URL delimiter exception.
                // Rendering below still owns Unicode validation and error positions.
                if in_url {
                    let decoded = self.unquoted_url_char_at(self.pos);
                    in_url = decoded.is_some_and(chars::is_url_char);
                    if !in_url {
                        parenthesis_depth = 0;
                    } else {
                        match decoded {
                            Some('(') => parenthesis_depth += 1,
                            Some(')') => parenthesis_depth = parenthesis_depth.saturating_sub(1),
                            _ => {}
                        }
                    }
                }
                self.pos += length;
                continue;
            }

            let quote_boundary = chars::is_quote(c)
                && !(in_url
                    && c == '\''
                    && self
                        .unquoted_url_char_at(self.pos + 1)
                        .is_some_and(chars::is_url_char)
                    && !(is_wrapper_argument
                        && self.peek_at(self.pos + 1) == Some(')')
                        && parenthesis_depth == 0));

            if quote_boundary
                && matches!(c, '\'' | '’')
                && !in_url
                && !is_key
                && !is_wrapper_argument
                && self.is_lead_in_apostrophe(start)
            {
                self.pos += 1;
                continue;
            }

            // URL parentheses are content, even when unbalanced. They must
            // not hide enclosing JSON boundaries or a dangling closing quote.
            // Check before non-URL text ends the URL-prefix state below.
            if in_url
                && ((chars::is_unquoted_string_delimiter(c) && !matches!(c, '/' | '+' | ';'))
                    || quote_boundary)
            {
                break;
            }

            if in_url && !chars::is_url_char(c) {
                if c == '\\' && self.options.decode_unquoted_escapes {
                    // Incomplete and non-JSON escapes stay literal, even in URLs.
                    self.pos += 1;
                    continue;
                }
                // The default URL continuation ends before ordinary text,
                // letting the caller consume whitespace and actual comments.
                if !self.options.preserve_comment_markers {
                    break;
                }
                in_url = false;
                parenthesis_depth = 0;
            }

            if c == '(' {
                parenthesis_depth += 1;
                self.pos += 1;
                continue;
            }

            if c == ')' && parenthesis_depth > 0 {
                parenthesis_depth -= 1;
                self.pos += 1;
                continue;
            }

            // Preserve embedded slashes under the content policy, but leave
            // an initial non-comment slash to the existing regex parser.
            // URL values retain '+' and ';' only while their prefix remains a
            // URL. Do not re-enter this mode after ordinary non-URL content.
            let starts_regex = !is_key
                && self.pos == start
                && c == '/'
                && !matches!(self.peek_at(self.pos + 1), Some('/' | '*'));
            let delimiter = (c == '\r' || chars::is_unquoted_string_delimiter(c))
                && !(self.options.preserve_comment_markers && c == '/' && !starts_regex)
                && !(in_url && matches!(c, '/' | '+' | ';'));
            if parenthesis_depth == 0
                && (delimiter
                    || quote_boundary
                    || (is_key && matches!(c, ':' | '='))
                    || (is_wrapper_argument && c == ')'))
            {
                break;
            }
            self.pos += 1;
        }

        if self.pos > start
            && self.peek_at(self.pos.saturating_sub(1)) == Some(':')
            && self.looks_like_url_start(start, self.pos)
        {
            while let Some(c) = self.peek().filter(|&c| chars::is_url_char(c)) {
                if is_wrapper_argument && c == ')' && parenthesis_depth == 0 {
                    break;
                }
                if c == '(' {
                    parenthesis_depth += 1;
                } else if c == ')' {
                    parenthesis_depth = parenthesis_depth.saturating_sub(1);
                }
                self.pos += 1;
            }
        }

        if self.pos == start {
            return Ok(false);
        }

        while self.pos > start && chars::is_whitespace(self.chars[self.pos - 1]) {
            self.pos -= 1;
        }

        // A whitespace-only token has no value. Form feed is trimmed here but
        // is not consumed by parse_whitespace_and_comments. Returning false
        // prevents the array parser from looping at an unchanged position.
        if self.pos == start {
            return Ok(false);
        }

        // Compare directly on char slice — no String allocation.
        if !is_key && self.slice_eq(start, self.pos, "undefined") {
            self.output.push_str("null");
        } else {
            self.output.push('"');
            let end = self.pos;
            self.pos = start;
            while self.pos < end {
                if self.unquoted_json_escape_length(self.pos).is_some() {
                    // Reuse quoted-string Unicode validation and error locations.
                    self.parse_string_escape()?;
                } else {
                    self.push_string_char(self.chars[self.pos]);
                    self.pos += 1;
                }
            }
            self.output.push('"');
        }

        if self.peek().is_some_and(chars::is_quote) {
            // Missing start quote: consume dangling end quote.
            self.pos += 1;
        }

        Ok(true)
    }

    /// Length of a complete JSON escape at an unquoted-token position.
    /// Non-JSON and incomplete escapes stay literal rather than losing backslashes.
    fn unquoted_json_escape_length(&self, pos: usize) -> Option<usize> {
        if !self.options.decode_unquoted_escapes || self.peek_at(pos) != Some('\\') {
            return None;
        }
        match self.peek_at(pos + 1)? {
            '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' => Some(2),
            'u' if self.hex_quad(pos + 2).is_some() => Some(6),
            _ => None,
        }
    }

    fn unquoted_url_char_at(&self, pos: usize) -> Option<char> {
        if self.unquoted_json_escape_length(pos).is_none() {
            return self.peek_at(pos);
        }
        match self.peek_at(pos + 1)? {
            '/' => Some('/'),
            'u' => self
                .hex_quad(pos + 2)
                .and_then(|unit| char::from_u32(u32::from(unit))),
            _ => None,
        }
    }

    /// Check if chars starting at `start` look like a URL scheme (no allocation).
    fn looks_like_url_start(&self, start: usize, slash_idx: usize) -> bool {
        if self.peek_at(slash_idx) != Some('/') || self.peek_at(slash_idx + 1) != Some('/') {
            return false;
        }
        if slash_idx + 2 > self.chars.len() || start >= slash_idx + 2 {
            return false;
        }
        self.has_url_scheme_at(start)
    }

    fn has_url_scheme_at(&self, start: usize) -> bool {
        URL_SCHEMES.iter().any(|scheme| {
            let end = start + scheme.len();
            self.matches_at(end, "//") && self.slice_eq_ignore_ascii_case(start, end, scheme)
        })
    }

    pub(super) fn ends_with_url_scheme(&self, start: usize, slash_idx: usize) -> bool {
        URL_SCHEMES.iter().any(|scheme| {
            slash_idx >= start + scheme.len()
                && self.slice_eq_ignore_ascii_case(slash_idx - scheme.len(), slash_idx, scheme)
        })
    }

    // Only "(5'3")" as a whole object value has an unambiguous outer
    // quote. Keep ')' as a delimiter everywhere else, including wrappers.
    fn is_inch_mark(&self, start: usize) -> bool {
        let ['"', '(', body @ ..] = &self.chars[start..self.pos] else {
            return false;
        };
        let [')', '"', tail @ ..] = &self.chars[self.pos + 1..] else {
            return false;
        };

        // Scan back over just the two digit runs, not the entire prefix
        // at each possible embedded quote.
        let Some(split) = body.iter().rposition(|c| !c.is_ascii_digit()) else {
            return false;
        };
        split > 0
            && split + 1 < body.len()
            && body[split] == '\''
            && body[..split].iter().rev().all(char::is_ascii_digit)
            && matches!(
                tail.iter().find(|&&c| !chars::is_whitespace(c)),
                Some(',' | '}')
            )
    }

    /// Look through trivia after a possible embedded closing quote.
    /// The enclosing parser still has to accept the actual terminator.
    fn value_ends_after(&self, mut cursor: usize) -> bool {
        loop {
            match self.peek_at(cursor) {
                None | Some(',' | '}' | ']' | ')' | ';') => return true,
                Some(ch) if chars::is_whitespace(ch) => cursor += 1,
                _ if self.options.preserve_comment_markers => return false,
                Some('#') => cursor = self.line_comment_end(cursor + 1),
                Some('/') if self.peek_at(cursor + 1) == Some('/') => {
                    cursor = self.line_comment_end(cursor + 2);
                }
                Some('/') if self.peek_at(cursor + 1) == Some('*') => {
                    cursor += 2;
                    while self.peek_at(cursor).is_some() && !self.matches_at(cursor, "*/") {
                        cursor += 1;
                    }
                    cursor += 2;
                }
                _ => return false,
            }
        }
    }

    /// Whether a number (digits, fraction, signed exponent) starts at `start`
    /// and is followed by a value boundary: whitespace, a delimiter, a quote
    /// or the end. A sign outside the exponent is a delimiter, as in
    /// `parse_number`.
    fn number_ends_at(&self, start: usize, phrase_quote: Option<char>) -> bool {
        let skip_digits = |mut idx: usize| {
            while self.peek_at(idx).is_some_and(chars::is_digit) {
                idx += 1;
            }
            idx
        };
        let mut idx = skip_digits(start);
        if self.peek_at(idx) == Some('.') {
            idx = skip_digits(idx + 1);
        }
        if matches!(self.peek_at(idx), Some('e' | 'E')) {
            idx += 1;
            if matches!(self.peek_at(idx), Some('+' | '-')) {
                idx += 1;
            }
            idx = skip_digits(idx);
        }
        // In a value like "order "123"" the adjacent pair closes the
        // inner phrase and the outer string, not a number and an empty field.
        if phrase_quote.is_some()
            && self.peek_at(idx) == phrase_quote
            && self.peek_at(idx + 1) == phrase_quote
            && self.value_ends_after(idx + 2)
        {
            return false;
        }
        self.peek_at(idx).map_or(true, |ch| {
            chars::is_whitespace(ch) || chars::is_delimiter(ch) || chars::is_quote(ch)
        })
    }

    fn insert_before_last_output_whitespace(&mut self, start: usize, text: &str) {
        let bytes = self.output.as_bytes();
        let mut idx = bytes.len();
        while idx > start && matches!(bytes[idx - 1], b' ' | b'\n' | b'\r' | b'\t') {
            idx -= 1;
        }
        self.output.insert_str(idx, text);
    }
}
