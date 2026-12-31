use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

// Validate the entire document without interpreting any object key as a
// serde_json::Value implementation tag. Never skip a string or subtree:
// the parser must still reject malformed escapes and unpaired surrogates.
struct Checked;

impl<'de> Deserialize<'de> for Checked {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        de.deserialize_any(Checked)
    }
}

impl<'de> Visitor<'de> for Checked {
    type Value = Checked;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_str<E>(self, _: &str) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Checked, A::Error> {
        while seq.next_element::<Checked>()?.is_some() {}
        Ok(Checked)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Checked, A::Error> {
        while map.next_entry::<String, Checked>()?.is_some() {}
        Ok(Checked)
    }
}

pub fn validate_json(input: &[u8]) -> serde_json::Result<()> {
    let mut de = serde_json::Deserializer::from_slice(input);
    de.disable_recursion_limit();
    Checked::deserialize(&mut de)?;
    de.end()
}

#[cfg(test)]
mod tests {
    use super::validate_json;

    #[test]
    fn accepts_real_object_keys_and_arbitrary_precision_numbers() {
        for doc in [
            r#"{"$serde_json::private::Number":false}"#,
            r#"[{"\u0024serde_json::private::Number":{},"next":1}]"#,
            r#"{"$serde_json::private::Number":"not numeric"}"#,
            r#"{"a":{"$serde_json::private::Number":"1","next":2}}"#,
            r#"{"n":1e10000,"s":"\uD83D\uDE80"}"#,
        ] {
            validate_json(doc.as_bytes()).unwrap();
        }
        let nested = format!("{}0{}", "[".repeat(128), "]".repeat(128));
        validate_json(nested.as_bytes()).unwrap();
    }

    #[test]
    fn rejects_invalid_syntax_strings_and_trailing_values() {
        for doc in [
            r#"{"x":01}"#,
            r#"{"x":1e+}"#,
            r#"{"x":1,}"#,
            r#"{"\uD800":0}"#,
            r#"{"x":"\uDC00"}"#,
            r#"{"$serde_json::private::Number":false} []"#,
            r#"{"$serde_json::private::Number":false,"n":}"#,
        ] {
            assert!(validate_json(doc.as_bytes()).is_err(), "{doc}");
        }
    }
}
