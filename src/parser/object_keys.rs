//! Same-object collision checks for inferred ASCII array keys only.
use crate::chars;
use std::{borrow::Cow, collections::HashMap};

type Seen = HashMap<String, Option<usize>>;

#[derive(Default)]
pub(super) struct ObjectKeys(Option<Seen>);

impl ObjectKeys {
    pub fn active(&self) -> bool {
        self.0.is_some()
    }

    pub fn observe(
        &mut self,
        output: &str,
        frame_start: usize,
        key_start: usize,
        key_end: usize,
        input: usize,
        inferred: bool,
    ) -> Option<usize> {
        if self.0.is_none() {
            if !inferred {
                return None;
            }
            // No allocation or prefix traversal until the first actual inference
            // in this object. A doubtful prefix must not permit a guessed key.
            let Some(seen) = output.get(frame_start..key_start).and_then(prior_keys) else {
                return Some(input);
            };
            self.0 = Some(seen);
        }
        let seen = self.0.as_mut().unwrap();
        let Some(name) = output.get(key_start..key_end).and_then(identifier) else {
            return inferred.then_some(input);
        };
        if let Some(previous) = seen.get(name.as_ref()) {
            if inferred {
                return Some(input);
            }
            return *previous;
        }
        seen.insert(name.into_owned(), inferred.then_some(input));
        None
    }
}

// The prefix is already repaired output, ending just before this member.
// Read just its immediate keys, ignoring nested containers and quoted values.
// One scan per affected object; nesting is independently bounded by MAX_DEPTH.
fn prior_keys(prefix: &str) -> Option<Seen> {
    let bytes = prefix.as_bytes();
    let mut seen = HashMap::new();
    let mut stack = [0; super::MAX_DEPTH];
    let mut depth = 0;
    let mut want_key = true;
    let mut i = 0;
    while let Some(&c) = bytes.get(i) {
        match c {
            b'"' => {
                let start = i;
                i += 1;
                loop {
                    match *bytes.get(i)? {
                        b'\\' => i += 2,
                        b'"' => {
                            i += 1;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                if depth == 0 && want_key {
                    if let Some(name) = identifier(&prefix[start..i]) {
                        if !seen.contains_key(name.as_ref()) {
                            seen.insert(name.into_owned(), None);
                        }
                    }
                    want_key = false;
                }
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {}
            b',' if depth == 0 => want_key = true,
            _ if depth == 0 && want_key => return None,
            b'{' | b'[' => {
                *stack.get_mut(depth)? = if c == b'{' { b'}' } else { b']' };
                depth += 1;
            }
            b'}' | b']' => {
                depth = depth.checked_sub(1)?;
                if stack[depth] != c {
                    return None;
                }
            }
            _ => {}
        }
        i += 1;
    }
    (depth == 0 && want_key).then_some(seen)
}

// An inferred key can only be an ASCII identifier. Other decoded strings
// cannot collide with it; an escaped ASCII \uXXXX spelling can.
fn identifier(key: &str) -> Option<Cow<'_, str>> {
    let body = key.trim_end().strip_prefix('"')?.strip_suffix('"')?;
    let valid = |text: &str| {
        let mut cs = text.chars();
        cs.next().is_some_and(chars::is_identifier_start) && cs.all(chars::is_identifier_char)
    };
    if !body.contains('\\') {
        return valid(body).then_some(Cow::Borrowed(body));
    }
    let mut decoded = String::new();
    let mut bytes = body.as_bytes();
    while let Some((&first, rest)) = bytes.split_first() {
        let (ch, tail) = if first == b'\\' {
            let hex = rest.strip_prefix(b"u")?.get(..4)?;
            let unit = u16::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
            (char::from_u32(u32::from(unit))?, &rest[5..])
        } else {
            (char::from(first), rest)
        };
        if !(if decoded.is_empty() {
            chars::is_identifier_start(ch)
        } else {
            chars::is_identifier_char(ch)
        }) {
            return None;
        }
        decoded.push(ch);
        bytes = tail;
    }
    (!decoded.is_empty()).then_some(Cow::Owned(decoded))
}
