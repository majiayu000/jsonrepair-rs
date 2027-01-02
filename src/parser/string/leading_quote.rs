use super::JsonRepairer;
use crate::chars;

impl JsonRepairer {
    // Recognize embedded double quotes with an unambiguous outer boundary.
    // The caller has already excluded keys, wrappers and escaped starts.
    pub(super) fn keeps_object_value_quote(&self, start: usize, embedded_quote_open: bool) -> bool {
        !self.options.is_strict()
            && (self.is_inch_mark(start)
                || (embedded_quote_open && self.closes_leading_quote(start)))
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

    // In ""News": City responds", the colon is prose only if a separate
    // outer quote ends this value. Do not search past punctuation or a
    // record break for a quote that could belong to a different field.
    fn closes_leading_quote(&self, start: usize) -> bool {
        let [':', ' ', first, ..] = &self.chars[self.pos + 1..] else {
            return false;
        };
        let ['"', '"', initial, rest @ ..] = &self.chars[start..self.pos] else {
            return false;
        };
        if !first.is_alphabetic()
            || !initial.is_alphabetic()
            || !rest.iter().all(|c| c.is_alphabetic() || *c == ' ')
            || self.chars[..start]
                .iter()
                .rev()
                .find(|c| !matches!(c, ' ' | '\t'))
                != Some(&':')
        {
            return false;
        }

        let tail_start = self.pos + 3;
        let tail = &self.chars[tail_start..];
        let word = tail.iter().take_while(|c| c.is_alphabetic()).count();
        if self
            .keyword_replacement(tail_start, tail_start + word)
            .is_some()
        {
            return false;
        }
        let mut n = 0;
        while n < tail.len() && (tail[n].is_alphabetic() || matches!(tail[n], ' ' | '.')) {
            n += 1;
        }
        // A single bare identifier could be a literal rather than prose.
        if !tail[..n].windows(2).any(|p| {
            (p[0] == ' ' && p[1].is_alphabetic()) || (!p[0].is_ascii() && !p[1].is_ascii())
        }) {
            return false;
        }

        let ['"', after @ ..] = &tail[n..] else {
            return false;
        };
        match trim_space(after) {
            ['}', ..] => true,
            [',', sibling @ ..] => complete_siblings(trim_space(sibling)),
            _ => false,
        }
    }
}

fn trim_space(mut s: &[char]) -> &[char] {
    while let [' ' | '\t', rest @ ..] = s {
        s = rest;
    }
    s
}

// Preserve the old one-scalar-member acceptance rule. A wider lookahead is
// limited to an entirely plain, syntactically complete same-object suffix.
// No recursion, repair or unbounded speculative rescan of later fields.
fn complete_siblings(s: &[char]) -> bool {
    if after_member_value(s)
        .and_then(after_plain_scalar)
        .is_some_and(|rest| matches!(trim_space(rest), ['}', ..]))
    {
        return true;
    }
    const MAX_SUFFIX_CHARS: usize = 8192;
    let mut rest = &s[..s.len().min(MAX_SUFFIX_CHARS)];
    loop {
        let Some(value) = after_member_value(rest) else {
            return false;
        };
        let Some(after_value) = after_plain_scalar(value).or_else(|| after_plain_array(value))
        else {
            return false;
        };
        match trim_space(after_value) {
            ['}', ..] => return true,
            [',', next @ ..] => rest = trim_space(next),
            _ => return false,
        }
    }
}

fn after_member_value(s: &[char]) -> Option<&[char]> {
    let after_key = after_plain_string(s)?;
    let [':', value @ ..] = trim_space(after_key) else {
        return None;
    };
    Some(trim_space(value))
}

fn after_plain_scalar(value: &[char]) -> Option<&[char]> {
    match value {
        ['"', ..] => after_plain_string(value),
        ['t', 'r', 'u', 'e', rest @ ..]
        | ['f', 'a', 'l', 's', 'e', rest @ ..]
        | ['n', 'u', 'l', 'l', rest @ ..]
        | ['0', rest @ ..] => Some(rest),
        ['1'..='9', ..] => Some(&value[value.iter().take_while(|c| c.is_ascii_digit()).count()..]),
        _ => None,
    }
}

// Listing metadata uses flat string arrays. Do not guess at escaped strings,
// nested containers, missing separators, trailing commas or other repairs.
fn after_plain_array(value: &[char]) -> Option<&[char]> {
    let ['[', elements @ ..] = value else {
        return None;
    };
    let mut next = trim_space(elements);
    if let [']', rest @ ..] = next {
        return Some(rest);
    }
    loop {
        let after = after_plain_string(next)?;
        match trim_space(after) {
            [']', rest @ ..] => return Some(rest),
            [',', rest @ ..] => next = trim_space(rest),
            _ => return None,
        }
    }
}

fn after_plain_string(s: &[char]) -> Option<&[char]> {
    let ['"', body @ ..] = s else { return None };
    let n = body
        .iter()
        .take_while(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .count();
    (body.get(n) == Some(&'"')).then(|| &body[n + 1..])
}
