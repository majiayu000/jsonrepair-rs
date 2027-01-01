use super::JsonRepairer;

impl JsonRepairer {
    // In ""News": City responds", the colon is prose only if a separate
    // outer quote ends this value. Do not search past punctuation or a
    // record break for a quote that could belong to a different field.
    pub(super) fn closes_leading_quote(&self, start: usize) -> bool {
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
            [',', sibling @ ..] => final_sibling(trim_space(sibling)),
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

// Look at most one member ahead. Only accept a complete, plain quoted
// key and scalar followed by the closing brace, not a truncated key/value.
fn final_sibling(s: &[char]) -> bool {
    let Some(after_key) = after_plain_string(s) else {
        return false;
    };
    let [':', value @ ..] = trim_space(after_key) else {
        return false;
    };
    let value = trim_space(value);
    let rest = match value {
        ['"', ..] => {
            let Some(rest) = after_plain_string(value) else {
                return false;
            };
            rest
        }
        ['t', 'r', 'u', 'e', rest @ ..]
        | ['f', 'a', 'l', 's', 'e', rest @ ..]
        | ['n', 'u', 'l', 'l', rest @ ..] => rest,
        ['0', rest @ ..] => rest,
        ['1'..='9', ..] => &value[value.iter().take_while(|c| c.is_ascii_digit()).count()..],
        _ => return false,
    };
    matches!(trim_space(rest), ['}', ..])
}

fn after_plain_string(s: &[char]) -> Option<&[char]> {
    let ['"', body @ ..] = s else { return None };
    let n = body
        .iter()
        .take_while(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .count();
    (body.get(n) == Some(&'"')).then(|| &body[n + 1..])
}
