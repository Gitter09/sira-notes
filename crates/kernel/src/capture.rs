use crate::{Error, Result};
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fmt;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

const JSON_MAX_INT: u64 = (1 << 53) - 1;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureManifest {
    pub payload_version: u32,
    pub id: String,
    pub origin_device: String,
    pub captured_at: String,
    pub metadata: Value,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub position: u32,
    pub role: String,
    pub media_type: String,
    pub size_bytes: u64,
    pub digest: String,
}

impl CaptureManifest {
    pub fn parse(input: &str) -> Result<Self> {
        let manifest: Self = serde_json::from_value(parse_json(input)?)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<()> {
        if self.payload_version != 1 {
            return Err(Error::Unsupported("capture payload version".into()));
        }
        if !is_uuid_v7(&self.id) || !is_uuid_v7(&self.origin_device) {
            return Err(invalid("capture IDs must be canonical UUIDv7"));
        }
        if !OffsetDateTime::parse(&self.captured_at, &Rfc3339)
            .is_ok_and(|timestamp| timestamp.offset().is_utc())
        {
            return Err(invalid("captured_at must be RFC 3339 UTC"));
        }
        for (position, asset) in self.assets.iter().enumerate() {
            if asset.position as usize != position {
                return Err(invalid(
                    "asset positions must be contiguous and ordered from zero",
                ));
            }
            if asset.size_bytes > JSON_MAX_INT {
                return Err(invalid("asset size exceeds the exact JSON integer range"));
            }
            if asset.digest.len() != 64
                || !asset
                    .digest
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                return Err(invalid("asset digest must be lowercase SHA-256"));
            }
            if asset.role.trim().is_empty()
                || !asset
                    .media_type
                    .split_once('/')
                    .is_some_and(|(kind, subtype)| media_token(kind) && media_token(subtype))
            {
                return Err(invalid("asset requires a role and media type"));
            }
        }

        let metadata = object(
            &self.metadata,
            &[
                "comment",
                "url",
                "reading_context",
                "passage",
                "selector",
                "derived_from",
            ],
        )?;
        let has_comment =
            optional_text(metadata, "comment")?.is_some_and(|text| !text.trim().is_empty());
        if let Some(source) = optional_text(metadata, "derived_from")? {
            if !is_uuid_v7(source) || source == self.id.as_str() {
                return Err(invalid(
                    "derived_from must be a canonical UUIDv7 distinct from the capture ID",
                ));
            }
            if !has_comment {
                return Err(invalid("derived_from requires a nonblank comment"));
            }
        }
        let url = optional_text(metadata, "url")?;
        if let Some(url) = url {
            let parsed =
                url::Url::parse(url).map_err(|_| invalid("capture URL must be absolute"))?;
            if url.trim() != url
                || url.chars().any(char::is_control)
                || !parsed.username().is_empty()
                || parsed.password().is_some()
            {
                return Err(invalid(
                    "capture URL must not include controls or credentials",
                ));
            }
        }
        if let Some(passage) = metadata.get("passage") {
            let fields = object(
                passage,
                &[
                    "library_id",
                    "object_id",
                    "revision_id",
                    "anchor",
                    "locator",
                    "quote",
                ],
            )?;
            for key in ["library_id", "object_id", "revision_id"] {
                if !optional_text(fields, key)?.is_some_and(is_uuid_v7) {
                    return Err(invalid("invalid passage identity"));
                }
            }
            for key in ["anchor", "quote"] {
                if optional_text(fields, key)?.is_none_or(|s| s.trim().is_empty()) {
                    return Err(invalid("missing passage anchor or quotation"));
                }
            }
            optional_text(fields, "locator")?;
            if !has_comment {
                return Err(invalid("a thought requires an observation"));
            }
        }
        if let Some(context) = metadata.get("reading_context") {
            let context = object(context, &["title", "chapter", "location"])?;
            for field in context.keys() {
                optional_text(context, field)?;
            }
        }
        if let Some(selector) = metadata.get("selector") {
            validate_selector(selector)?;
        }
        if self.assets.is_empty() && url.is_none() && !has_comment {
            return Err(invalid("capture requires a comment, URL, or asset"));
        }
        Ok(())
    }

    pub fn digest(&self) -> Result<String> {
        self.validate()?;
        let canonical = serde_json_canonicalizer::to_vec(self)?;
        Ok(hex::encode(Sha256::digest(canonical)))
    }
}

fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}

pub(crate) fn is_uuid_v7(value: &str) -> bool {
    Uuid::parse_str(value).is_ok_and(|uuid| {
        uuid.get_version_num() == 7
            && uuid.get_variant() == uuid::Variant::RFC4122
            && uuid.hyphenated().encode_lower(&mut Uuid::encode_buffer()) == value
    })
}

fn media_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'+-.^_`|~".contains(&byte))
}

fn object<'a>(value: &'a Value, fields: &[&str]) -> Result<&'a Map<String, Value>> {
    let map = value
        .as_object()
        .ok_or_else(|| invalid("expected JSON object"))?;
    if map.keys().any(|key| !fields.contains(&key.as_str())) {
        return Err(invalid("unexpected capture field"));
    }
    Ok(map)
}

fn optional_text<'a>(map: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>> {
    map.get(key)
        .map(|value| value.as_str().ok_or_else(|| invalid("expected text field")))
        .transpose()
}

fn integer(value: &Value) -> Result<u64> {
    value
        .as_u64()
        .filter(|&n| n <= JSON_MAX_INT)
        .ok_or_else(|| invalid("selector requires an exact nonnegative JSON integer"))
}

const RECT: &[&str] = &["x", "y", "width", "height"];

fn validate_rect(value: &Value) -> Result<()> {
    let coordinate = |key| {
        value[key]
            .as_f64()
            .filter(|n| (0.0..=1.0).contains(n))
            .ok_or_else(|| invalid("selector rectangle requires normalized coordinates"))
    };
    let (x, y, width, height) = (
        coordinate("x")?,
        coordinate("y")?,
        coordinate("width")?,
        coordinate("height")?,
    );
    if width <= 0.0 || height <= 0.0 || x + width > 1.0 || y + height > 1.0 {
        return Err(invalid(
            "selector rectangle exceeds source bounds or is empty",
        ));
    }
    Ok(())
}

pub(crate) fn validate_selector(selector: &Value) -> Result<()> {
    if integer(&selector["v"])? != 1 {
        return Err(Error::Unsupported("capture selector version".into()));
    }
    match selector["kind"].as_str() {
        Some("time") => {
            let map = object(selector, &["v", "kind", "start_ms", "end_ms"])?;
            let start = integer(&selector["start_ms"])?;
            if map
                .get("end_ms")
                .map(integer)
                .transpose()?
                .is_some_and(|end| end <= start)
            {
                return Err(invalid("selector end_ms must be greater than start_ms"));
            }
        }
        Some("text") => {
            let map = object(
                selector,
                &[
                    "v",
                    "kind",
                    "start_byte",
                    "end_byte",
                    "quote",
                    "prefix",
                    "suffix",
                ],
            )?;
            let start = integer(&selector["start_byte"])?;
            let end = integer(&selector["end_byte"])?;
            let quote = optional_text(map, "quote")?
                .filter(|quote| !quote.is_empty())
                .ok_or_else(|| invalid("text selector requires an exact quote"))?;
            if end.checked_sub(start) != Some(quote.len() as u64) {
                return Err(invalid("text selector offsets must span the UTF-8 quote"));
            }
            optional_text(map, "prefix")?;
            optional_text(map, "suffix")?;
        }
        Some("pdf") => {
            let map = object(selector, &["v", "kind", "page", "rects"])?;
            if integer(&selector["page"])? == 0 {
                return Err(invalid("PDF selector page must be one-based"));
            }
            if let Some(rects) = map.get("rects") {
                for rect in rects
                    .as_array()
                    .ok_or_else(|| invalid("PDF rects must be an array"))?
                {
                    object(rect, RECT)?;
                    validate_rect(rect)?;
                }
            }
        }
        Some("image") => {
            object(selector, &["v", "kind", "x", "y", "width", "height"])?;
            validate_rect(selector)?;
        }
        _ => return Err(invalid("unknown selector kind")),
    }
    Ok(())
}

/// Decode a single operation object without silently accepting duplicate keys.
pub fn parse_input(input: &str) -> Result<Value> {
    let value = parse_json(input)?;
    if !value.is_object() {
        return Err(invalid("expected JSON object"));
    }
    Ok(value)
}

fn parse_json(input: &str) -> Result<Value> {
    let UniqueJson(value) = serde_json::from_str(input)?;
    Ok(value)
}

// serde_json::Value normally keeps the last value of duplicate object keys.
struct UniqueJson(Value);

impl<'de> Deserialize<'de> for UniqueJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct UniqueVisitor;

        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = UniqueJson;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("JSON without duplicate object keys")
            }

            fn visit_map<M: MapAccess<'de>>(
                self,
                mut access: M,
            ) -> std::result::Result<UniqueJson, M::Error> {
                let mut map = Map::new();
                while let Some(key) = access.next_key::<String>()? {
                    if map.contains_key(&key) {
                        return Err(de::Error::custom("duplicate JSON object key"));
                    }
                    let UniqueJson(value) = access.next_value()?;
                    map.insert(key, value);
                }
                Ok(UniqueJson(Value::Object(map)))
            }

            fn visit_seq<S: SeqAccess<'de>>(
                self,
                mut access: S,
            ) -> std::result::Result<UniqueJson, S::Error> {
                let mut values = Vec::new();
                while let Some(UniqueJson(value)) = access.next_element()? {
                    values.push(value);
                }
                Ok(UniqueJson(Value::Array(values)))
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(value.into()))
            }

            fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(value.into()))
            }

            fn visit_string<E: de::Error>(
                self,
                value: String,
            ) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(value.into()))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(value.into()))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(value.into()))
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> std::result::Result<UniqueJson, E> {
                serde_json::Number::from_f64(value)
                    .map(|value| UniqueJson(Value::Number(value)))
                    .ok_or_else(|| de::Error::custom("non-finite JSON number"))
            }

            fn visit_unit<E: de::Error>(self) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::Null))
            }
        }

        deserializer.deserialize_any(UniqueVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_input;
    use serde_json::json;

    #[test]
    fn operation_input_preserves_numbers_and_rejects_duplicate_keys() {
        let value = parse_input(r#"{"items":[-9223372036854775808,0.125]}"#).unwrap();
        assert_eq!(value["items"], json!([i64::MIN, 0.125]));
        assert!(parse_input(r#"{"items":[{"x":1,"x":2}]}"#).is_err());
        assert!(parse_input(r#"{} {}"#).is_err());
        assert!(parse_input(r#"[]"#).is_err());
    }
}
