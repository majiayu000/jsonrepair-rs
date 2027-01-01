use super::{JsonRepairer, Result};

impl JsonRepairer {
    pub(super) fn parse_inline_example(&mut self, start: usize) -> Result<bool> {
        if self.options.is_strict() {
            return Ok(false);
        }
        let Some(len) = example_len(
            &self.chars[..start],
            &self.chars[start + 1..self.pos],
            &self.chars[self.pos..],
        ) else {
            return Ok(false);
        };
        let end = self.pos + len;
        while self.pos < end {
            self.parse_string_char(self.chars[self.pos])?;
        }
        Ok(true)
    }
}

// Recognize only a one-member example surrounded by words, not general
// nested JSON. No recursion or speculative repairs. Check the prefix
// backwards so a failed attempt never scans past a previous '{'.
fn example_len(before: &[char], prefix: &[char], input: &[char]) -> Option<usize> {
    let [first, .., ' '] = prefix else {
        return None;
    };
    if !first.is_alphabetic()
        || !prefix.iter().rev().all(|c| c.is_alphabetic() || *c == ' ')
        || before.iter().rev().find(|c| !matches!(c, ' ' | '\t')) != Some(&':')
    {
        return None;
    }

    let after_key = plain_string(spaces(&input[1..]))?;
    let [':', value @ ..] = spaces(after_key) else {
        return None;
    };
    let rest = match spaces(value) {
        ['[', items @ ..] => {
            let mut items = spaces(items);
            loop {
                match spaces(plain_string(items)?) {
                    [',', next @ ..] => items = spaces(next),
                    [']', rest @ ..] => break rest,
                    _ => return None,
                }
            }
        }
        ['0', rest @ ..] => rest,
        digits @ ['1'..='9', ..] => {
            &digits[digits.iter().take_while(|c| c.is_ascii_digit()).count()..]
        }
        s => plain_string(s)?,
    };
    let ['}', tail @ ..] = spaces(rest) else {
        return None;
    };

    // Require a separate outer quote before a member boundary. The normal
    // string parser handles the suffix, including an optional quoted word.
    let [' ', first, ..] = tail else { return None };
    if !first.is_alphabetic() {
        return None;
    }
    let n = tail
        .iter()
        .take_while(|c| c.is_alphabetic() || **c == ' ')
        .count();
    let mut end = &tail[n..];
    if tail[n - 1] == ' ' && matches!(end, ['"', c, ..] if c.is_alphabetic()) {
        end = plain_string(end)?;
    }
    let ['"', after @ ..] = end else { return None };
    matches!(spaces(after), [',' | '}', ..]).then_some(input.len() - tail.len())
}

fn spaces(mut s: &[char]) -> &[char] {
    while let [' ', rest @ ..] = s {
        s = rest;
    }
    s
}

fn plain_string(s: &[char]) -> Option<&[char]> {
    let ['"', body @ ..] = s else { return None };
    let n = body
        .iter()
        .take_while(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-'))
        .count();
    (n > 0 && body.get(n) == Some(&'"')).then(|| &body[n + 1..])
}
