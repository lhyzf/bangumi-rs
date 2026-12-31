//! GET /v0/users/{username}/collections returns one status per filtered
//! request. Adapt the five first pages to the existing grouped cache model.

use super::*;
use crate::CoreError;
use serde::Deserialize;

pub fn collection_page(username: &str, kind: SubjectType, status: CollectionStatusType) -> Request {
    Request::get(format!(
        "{API_HOST}/v0/users/{}/collections?subject_type={}&type={}&limit={COLLECTION_MAX_RESULTS}&offset=0",
        encode_path(username),
        kind as u8,
        status as u8
    ))
}

#[derive(Deserialize)]
struct Page {
    total: i64,
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    subject_id: i64,
    subject_type: i64,
    #[serde(rename = "type")]
    status: CollectionStatusType,
    #[serde(default)]
    updated_at: String,
    subject: Option<Summary>,
}

#[derive(Deserialize)]
struct Summary {
    #[serde(flatten)]
    base: SubjectBase,
    date: Option<String>,
    short_summary: Option<String>,
}

/// Return the newest timestamp for group ordering and the server total
/// independently of the number of visible subjects on this page.
pub fn parse_collection_page(
    body: &str,
    kind: SubjectType,
    status: CollectionStatusType,
) -> Result<(String, CollectionGroup), CoreError> {
    let invalid = || CoreError::Parse("收藏响应无效".into());
    let page: Page = serde_json::from_str(body).map_err(|_| invalid())?;
    if page.total < page.data.len() as i64 || (page.total != 0 && page.data.is_empty()) {
        return Err(invalid());
    }
    let mut newest = String::new();
    let mut items = Vec::new();
    for entry in page.data {
        if entry.status != status || entry.subject_type != kind as i64 || entry.subject_id <= 0 {
            return Err(invalid());
        }
        newest = newest.max(entry.updated_at);
        // A withheld subject must not turn into a clickable blank card.
        let Some(summary) = entry.subject else {
            continue;
        };
        let mut subject = summary.base;
        if subject.id != entry.subject_id || subject.kind != kind as i64 {
            return Err(invalid());
        }
        if subject.name.trim().is_empty() && subject.name_cn.trim().is_empty() {
            continue;
        }
        subject.air_date = summary.date.unwrap_or_default();
        subject.summary = summary.short_summary.unwrap_or_default();
        subject.url = format!("https://bgm.tv/subject/{}", subject.id);
        subject.normalize();
        items.push(SubjectBaseE {
            subject_id: subject.id,
            subject,
        });
    }
    Ok((
        newest,
        CollectionGroup {
            status: CollectionStatus {
                id: status as i64,
                api_type: status.api_value().into(),
                name: status.desc(kind),
            },
            count: page.total,
            items,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtered_page_preserves_totals_and_maps_nested_fields() {
        let kind = SubjectType::Anime;
        let status = CollectionStatusType::Do;
        let req = collection_page("demo user", kind, status);
        assert_eq!(
            req.url,
            "https://api.bgm.tv/v0/users/demo%20user/collections?subject_type=2&type=3&limit=25&offset=0"
        );
        let body = r#"{"total":38,"data":[
            {"type":3,"subject_type":2,"subject_id":9,"updated_at":"2026-01-01T12:00:00Z",
             "subject":{"type":2,"id":9,"name":"A &amp; B","date":"2025-09-04","short_summary":"summary"}},
            {"type":3,"subject_type":2,"subject_id":10,"subject":null}]}"#;
        let (_, group) = parse_collection_page(body, kind, status).unwrap();
        assert_eq!(group.count, 38);
        assert_eq!(group.items.len(), 1);
        let item = &group.items[0].subject;
        assert_eq!(item.name, "A & B");
        assert_eq!(item.air_date, "2025-09-04");
        assert_eq!(item.summary, "summary");
        assert!(parse_collection_page(body, SubjectType::Book, status).is_err());
        assert!(parse_collection_page(body, kind, CollectionStatusType::Wish).is_err());
    }

    #[test]
    fn empty_grouped_collections_accept_null_and_empty_arrays_only() {
        for body in ["null", " \r\nnull\t", "[]"] {
            assert_eq!(parse_collections(body).unwrap(), CollectionE::default());
        }
        for body in [
            "",
            r#""null""#,
            "[null]",
            "{}",
            "bad json",
            r#"{"code":404}"#,
        ] {
            assert!(parse_collections(body).is_err());
        }
    }

    #[test]
    fn errors_are_not_empty_pages_or_valid_records() {
        let parse =
            |body| parse_collection_page(body, SubjectType::Book, CollectionStatusType::Wish);
        assert_eq!(parse(r#"{"total":0,"data":[]}"#).unwrap().1.count, 0);
        for body in [
            r#"{"code":404,"error":"unavailable"}"#,
            "{}",
            "null",
            "bad json",
        ] {
            assert!(parse(body).is_err());
            assert!(parse_subject(body).is_err());
            assert!(parse_collection_status(body).is_err());
        }
    }
}
