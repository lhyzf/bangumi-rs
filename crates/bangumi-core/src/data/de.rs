//! Tolerant field deserializers for the community dataset. Nulls, unexpected types and
//! malformed schedules affect only the field being read.

use super::broadcast::Broadcast;
use serde::{Deserialize, Deserializer};

/// A text field that arrives as another scalar (or `null`) becomes empty.
pub fn string<'de, D>(d: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(opt_string(d)?.unwrap_or_default())
}

/// An optional text field: `null` and non-scalars become `None`.
pub fn opt_string<'de, D>(d: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(scalar_to_string(&serde_json::Value::deserialize(d)?))
}

fn scalar_to_string(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// A list of strings: `null` and non-arrays become empty, scalars inside are
/// stringified, other entries dropped.
pub fn vec_string<'de, D>(d: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Array(items) => items.iter().filter_map(scalar_to_string).collect(),
        _ => Vec::new(),
    })
}

/// Treat a malformed broadcast rule as an absent schedule.
pub fn opt_broadcast<'de, D>(d: D) -> Result<Option<Broadcast>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(opt_string(d)?.and_then(|s| Broadcast::parse(&s)))
}

/// The `titleTranslate` object: anything but an object becomes the default.
pub fn title_translate<'de, D>(d: D) -> Result<super::TitleTranslate, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

/// A list of records (`items`, `sites`): `null`/non-arrays become empty and
/// individually malformed entries are dropped instead of failing the list.
pub fn record_list<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: for<'a> Deserialize<'a>,
{
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect(),
        _ => Vec::new(),
    })
}

/// Read site metadata in input order. Collecting through `serde_json::Value` would sort the
/// keys before the site picker could use them.
pub fn site_meta_pairs<'de, D>(d: D) -> Result<Vec<(String, super::SiteMeta)>, D::Error>
where
    D: Deserializer<'de>,
{
    struct Visitor;

    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = Vec<(String, super::SiteMeta)>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a siteMeta object")
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Vec::new())
        }

        fn visit_seq<A>(self, _seq: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            Ok(Vec::new())
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut out = Vec::new();
            while let Some((key, value)) = map.next_entry::<String, serde_json::Value>()? {
                let meta = serde_json::from_value(value).unwrap_or_default();
                out.push((key, meta));
            }
            Ok(out)
        }
    }

    d.deserialize_any(Visitor)
}
