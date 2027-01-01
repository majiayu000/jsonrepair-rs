use super::{JsonRepairer, Result};

impl JsonRepairer {
    // A straight quote after a comma can trigger a rewind to the comma.
    // Only override that ambiguity for one complete quotation in prose.
    pub(super) fn parse_curly_speech(&mut self) -> Result<()> {
        if self.options.is_strict()
            || self.chars[..self.pos - 1]
                .iter()
                .rev()
                .find(|c| !matches!(c, ' ' | '\t'))
                != Some(&':')
        {
            return Ok(());
        }
        if let Some(len) = speech_len(&self.chars[self.pos..]) {
            let end = self.pos + len;
            while self.pos < end {
                self.parse_string_char(self.chars[self.pos])?;
            }
        }
        Ok(())
    }
}

fn word(c: char) -> bool {
    c.is_alphabetic() || matches!(c, ' ' | '\'' | '’')
}

// Scan once from the opening curly quote, not from each possible inner
// quote. Stop at structural characters instead of searching later members.
fn speech_len(input: &[char]) -> Option<usize> {
    let n = input.iter().take_while(|&&c| word(c) || c == ',').count();
    let [.., prev, ' '] = &input[..n] else {
        return None;
    };
    let ['"', first, ..] = &input[n..] else {
        return None;
    };
    if !prev.is_alphabetic() || !first.is_alphabetic() {
        return None;
    }
    let body = &input[n + 1..];
    let end = body.iter().take_while(|&&c| word(c)).count();
    let tail = match &body[end..] {
        [',', '"', ' ', tail @ ..] | ['"', ',', ' ', tail @ ..] => tail,
        ['!' | '?' | '.', '"', '”', rest @ ..] => return boundary(input, rest),
        _ => return None,
    };
    let suffix = tail.iter().take_while(|&&c| word(c)).count();
    let ['.' | '?' | '!', '”', rest @ ..] = &tail[suffix..] else {
        return None;
    };
    // After an exterior comma, a single quote can already start a
    // separate value for an unquoted key with a missing colon.
    if !tail[0].is_alphabetic()
        || (body[end] == '"' && tail[..suffix].iter().any(|c| matches!(c, '\'' | '’')))
    {
        return None;
    }
    boundary(input, rest)
}

fn boundary(input: &[char], rest: &[char]) -> Option<usize> {
    let next = rest.iter().find(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'));
    matches!(next, Some(',' | '}')).then_some(input.len() - rest.len() - 1)
}
