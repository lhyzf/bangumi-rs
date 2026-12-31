use super::*;
use bangumi_core::api;

fn local() -> Arc<Capture> {
    Arc::new(Capture {
        epoch: Instant::now(),
        data: Mutex::default(),
        changed: Box::new(|| {}),
    })
}

#[test]
fn late_completion_does_not_revive_cleared_or_evicted_rows() {
    let log = local();
    let start = || {
        log.begin(
            Source::Demo,
            "GET",
            "https://api.bgm.tv/calendar",
            Default::default,
        )
    };
    let stale = start();
    log.clear();
    let pending = start();
    drop(stale);
    assert!(log.snapshot()[0].reply.is_none());
    log.pause(true);
    drop(start());
    drop(pending);
    assert_eq!(log.snapshot().len(), 1);
    assert!(log.snapshot()[0].reply.as_ref().unwrap().failed());
    log.pause(false);
    let first = start();
    for _ in 0..LIMIT {
        drop(start());
    }
    drop(first);
    assert_eq!(log.snapshot().len(), LIMIT);
    assert_eq!(log.snapshot().first().unwrap().id, LIMIT as u64 + 3);
}

#[test]
fn snapshots_stay_paired_despite_reverse_completion() {
    let log = local();
    let mut first = log.begin(
        Source::Demo,
        "GET",
        "https://api.bgm.tv/calendar",
        Default::default,
    );
    let mut second = log.begin(
        Source::Demo,
        "GET",
        "https://api.bgm.tv/subject/2",
        Default::default,
    );
    let old = log.snapshot();
    second.body(br#"{"code":404,"error":"Not Found"}"#);
    drop(second);
    assert!(log.snapshot()[1].reply.is_none());
    first.body(b"[]");
    drop(first);
    let rows = log.snapshot();
    let error = rows[0].reply.as_ref().unwrap();
    assert!(error.failed());
    assert_eq!((error.status, error.api_error), (Some(200), Some(404)));
    assert_eq!(rows[1].reply.as_ref().unwrap().body, "[]");
    assert!(old.iter().all(|item| item.reply.is_none()));
}

#[test]
fn credentials_are_only_available_in_explicit_originals() {
    let request = Request {
        method: Method::Post,
        url: "https://api.bgm.tv/v0/users/sensitive/collections?type=2&token=sensitive".into(),
        form: Some(vec![
            ("status".into(), "wish".into()),
            ("comment".into(), "sensitive".into()),
        ]),
    };
    let builder = ureq::post(&request.url)
        .set("Authorization", "Bearer sensitive")
        .set("Cookie", "sensitive");
    let response = ureq::Response::new(403, "Forbidden", "sensitive").unwrap();
    let log = local();
    let mut trace = log.begin(Source::Api, builder.method(), &request.url, || {
        (
            redact::request_headers(&builder) + &redact::form(&request),
            Original::request(
                Some(&builder),
                builder.method(),
                &request.url,
                request.form.as_deref(),
                None,
            ),
        )
    });
    trace.response(&Err(ureq::Error::Status(403, response)));
    trace.body(b"sensitive");
    drop(trace);
    let rows = log.snapshot();
    assert!(!format!("{rows:?}").contains("sensitive"));
    assert!(rows[0].original.headers().contains("Bearer sensitive"));
    assert_eq!(
        rows[0].original.full_body(),
        "status=wish&comment=sensitive"
    );
    assert_eq!(
        rows[0].reply.as_ref().unwrap().original.full_body(),
        "sensitive"
    );
    assert!(rows[0].request.contains("wish"));
    assert_eq!(rows[0].reply.as_ref().unwrap().status, Some(403));
    for url in [
        "https://api.bgm.tv/search/subject/sensitive",
        "https://sensitive@api.bgm.tv/user/1",
        "https://lain.bgm.tv/pic/user/sensitive.png?name=sensitive",
    ] {
        assert!(!redact::endpoint(url).contains("sensitive"));
    }
    let (preview, _, _) = redact::json(br#"{"id":123,"nested":[{"username":"sensitive","access_token":"sensitive","comment":"sensitive","avatar":{"large":"sensitive"},"accessToken":45678,"other_secret":45678}]}"#);
    assert!(preview.contains("123"));
    assert!(!preview.contains("sensitive"));
    assert!(!preview.contains("45678"));
    assert!(!redact::can_preview("https://bgm.tv/oauth/access_token"));
}

#[test]
fn previews_only_keep_known_keys_and_distinguish_account_ids() {
    let (preview, _, code) = redact::json(
        br#"{"code":-404,"data":[{"id":321,"username":"hidden","hidden":{"id":456}},{"id":123,"type":2,"name":"test"}]}"#,
    );
    assert_eq!(code, Some(-404));
    assert!(preview.contains("123") && preview.contains("test"));
    assert!(!preview.contains("hidden") && !preview.contains("321") && !preview.contains("456"));
    let req = api::oauth::exchange_code("hidden", "hidden", "hidden", "hidden");
    let grant = redact::form(&req);
    assert!(!grant.contains("hidden"));
    assert!(grant.contains("grant_type = authorization_code"));
    assert!(grant.contains("client_secret = •••") && grant.contains("code = •••"));
}

#[test]
fn redacted_pages_reassemble_without_losing_unicode_or_revealing_late_comments() {
    let body = serde_json::to_vec(&vec![
        serde_json::json!({"id":3,"type":2,"name":"测试📚","comment":"hidden"});
        1000
    ])
    .unwrap();
    let (preview, clipped, _) = redact::json(&body);
    assert!(!clipped && !preview.contains("hidden"));
    let reply = Reply {
        body: preview,
        ..Reply::default()
    };
    assert!(reply.preview_pages() > 2);
    let joined: String = (0..reply.preview_pages())
        .map(|p| reply.preview_page(p))
        .collect();
    assert_eq!(joined, reply.body);
    assert_eq!(joined.matches("测试📚").count(), 1000);
    assert_eq!(
        reply.preview_page(usize::MAX),
        reply.preview_page(reply.preview_pages() - 1)
    );
}

#[test]
fn preview_limits_bound_indentation_and_reject_non_json() {
    let input = format!(
        "{}{}0{}",
        "[".repeat(30),
        "0,".repeat(45000),
        "]".repeat(30)
    );
    let (preview, clipped, _) = redact::json(input.as_bytes());
    assert!(clipped && preview.len() <= 2 * 1024 * 1024);
    assert!(redact::json(b"<html>secret</html>").0.is_empty());
    assert!(redact::json(&vec![0; 1024 * 1024 + 1]).1);
}

#[test]
fn preview_shows_grouped_collections_and_public_subject_fields() {
    let body = serde_json::json!([{
        "name": "anime", "name_cn": "动画",
        "collects": [{"status":{"id":3,"type":"do","name":"在看"},"count":24,
            "list":[{"subject_id":42,"subject":{
                "id":42,"type":2,"name":"A/B?","summary":"第一季\n第二季",
                "url":"https://bgm.tv/subject/42?token=hidden",
                "images":{"large":"https://lain.bgm.tv/pic/cover/l/ab/cd/42_X.jpg?hidden"},
                "crt":[{"name":"星","role_name":"主角","actors":[{"name":"声优"}]}],
                "staff":[{"name":"某人","jobs":["导演","分镜"]}],
                "eps":[{"airdate":"2026-01-01","duration":"24m","comment":28,"status":"Air"}],
                "rating":{"count":{"1":2,"10":5}}
            }}]
        }]
    }]);
    let (preview, clipped, _) = redact::json(body.to_string().as_bytes());
    assert!(!clipped && !preview.contains("hidden"));
    let mut expected = body;
    let subject = &mut expected[0]["collects"][0]["list"][0]["subject"];
    subject["url"] = "https://bgm.tv/subject/42".into();
    subject["images"]["large"] = "https://lain.bgm.tv/pic/cover/l/ab/cd/42_X.jpg".into();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&preview).unwrap(),
        expected
    );
}

#[test]
fn batch_keys_keep_statuses_but_not_profiles_or_free_text_from_errors() {
    let body = serde_json::json!({
        "4321":{"id":2,"type":"collect","name":"看过"},
        "hidden":{"id":9,"type":"wish"},
        "user":{"name":"hidden","id":6543}, "comment":"hidden", "message":"hidden",
        "data":[{"url":"https://bgm.tv/user/hidden","summary":"Bearer hidden",
            "images":{"common":"https://lain.bgm.tv/pic/user/l/hidden.jpg"},
            "avatar":{}, "name":"hidden","id":6543, "refresh_token":"hidden"}]
    });
    let (preview, _, _) = redact::json(body.to_string().as_bytes());
    assert!(preview.contains("4321") && preview.contains("看过"));
    assert!(!preview.contains("hidden") && !preview.contains("6543"));
}

#[test]
fn preview_shows_valid_filters_and_headers_without_credentials() {
    let path = redact::endpoint(&api::search("hidden", Some(SubjectType::Anime), 25, 10).url);
    assert_eq!(
        path,
        "https://api.bgm.tv/search/subject/:query?type=2&responseGroup=small&start=25&max_results=10"
    );
    let batch = redact::endpoint(&api::collection_status_batch(543, &[42, 43])[0].url);
    assert!(batch.ends_with("/user/:user/collection?ids=42,43"));
    let url = "https://api.bgm.tv/subject/2?ids=123,hidden&max_results=hidden&token=hidden";
    assert!(!redact::endpoint(url).contains("hidden"));
    let builder = ureq::get(url)
        .set("Accept", "application/json")
        .set("X-Api-Key", "hidden");
    let headers = redact::request_headers(&builder);
    assert!(headers.contains("Accept: application/json") && !headers.contains("hidden"));
    let response: ureq::Response = concat!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\n",
        "Cache-Control: max-age=3600\r\nDate: Tue, 01 Jan 2030 00:00:00 GMT\r\n",
        "Set-Cookie: hidden\r\nLocation: https://api.bgm.tv/user/hidden\r\n",
        "Report-To: hidden\r\nX-Secret: hidden\r\n\r\n"
    )
    .parse()
    .unwrap();
    let headers = redact::response_headers(&response);
    assert!(headers.contains("charset=utf-8") && headers.contains("max-age=3600"));
    assert!(headers.contains("2030") && headers.contains("Set-Cookie: •••"));
    assert!(!headers.contains("hidden"));
}

#[test]
fn grouped_collection_displays_the_category_without_user_or_app_id() {
    let url = "https://api.bgm.tv/user/9527/collections/anime?app_id=private&max_results=25";
    let endpoint = redact::endpoint(url);
    assert!(endpoint.contains("/user/:user/collections/anime?app_id=…"));
    assert!(endpoint.ends_with("max_results=25"));
    assert!(!endpoint.contains("9527") && !endpoint.contains("private"));
}

#[test]
fn five_pages_are_distinguishable_without_the_username() {
    for status in CollectionStatusType::ALL {
        let url = api::collection_page("sensitive", SubjectType::Anime, status).url;
        assert_eq!(redact::collection(&url), Some((SubjectType::Anime, status)));
        assert!(!redact::endpoint(&url).contains("sensitive"));
    }
    assert_eq!(
        redact::collection("https://api.bgm.tv/v0/users/a/collections?type=99"),
        None
    );
}

#[test]
fn paged_unicode_and_binary_are_lossless() {
    let mut raw = Original::default();
    let text = format!("{}📚{}", "x".repeat(16383), "测试".repeat(18000));
    raw.set_body(text.as_bytes());
    assert!(raw.pages() > 2);
    assert!(!raw.binary());
    assert_eq!(
        (0..raw.pages()).map(|i| raw.page(i)).collect::<String>(),
        text
    );
    assert_eq!(raw.full_body(), text);
    raw.set_body(&[0xff; 4097]);
    assert!(raw.binary());
    assert_eq!(raw.pages(), 2);
    assert_eq!(raw.page(1), "ff");
    assert_eq!(raw.full_body(), format!("{}\nff", raw.page(0)));
}

#[test]
fn full_json_survives_the_clients_string_limit_and_history_eviction() {
    let log = local();
    let start = || {
        log.begin(
            Source::Api,
            "GET",
            "https://api.bgm.tv/calendar",
            Default::default,
        )
    };
    let mut trace = start();
    let mut other = start();
    other.body(b"earlier");
    drop(other);
    let body = format!(
        r#"{{"text":"{}","last":"end-of-document"}}"#,
        "文".repeat(3_500_000)
    );
    let response = ureq::Response::new(200, "OK", &body).unwrap();
    assert!(trace.read_api(response).is_err());
    drop(trace);
    log.data.lock().unwrap().trim(1, 1024);
    let rows = log.snapshot();
    assert_eq!(rows.len(), 1);
    let reply = rows[0].reply.as_ref().unwrap();
    assert_eq!(reply.failure.as_deref(), Some("BodyTooLarge"));
    assert!(reply.body.is_empty());
    assert_eq!(reply.bytes, body.len());
    assert_eq!(reply.original.full_body(), body);
    assert!(
        reply
            .original
            .page(reply.original.pages() - 1)
            .ends_with(r#""end-of-document"}"#)
    );
}

#[test]
fn original_form_matches_wire_encoding() {
    let req = api::oauth::exchange_code("a b", "c&d", "文", "a://b");
    let raw = Original::request(None, "POST", &req.url, req.form.as_deref(), None);
    assert_eq!(
        raw.full_body(),
        "grant_type=authorization_code&client_id=a+b&client_secret=c%26d&code=%E6%96%87&redirect_uri=a%3A%2F%2Fb"
    );
    assert!(!format!("{raw:?}").contains("client_secret"));
}

#[test]
fn formatting_retains_tokens_and_escape_state_across_pages() {
    // The backslash and escaped quote fall on opposite sides of a page.
    let prefix = r#"{"key":""#;
    let input = format!(
        r#"{prefix}{}\"a, [ 中 ]","number":1.2300,"key":{{}},"array":[[],true]}}"#,
        "a".repeat(16383 - prefix.len())
    );
    let mut original = Original::default();
    original.set_body(input.as_bytes());
    assert!(original.is_json());
    let formatted: String = (0..original.pages())
        .map(|i| original.formatted_page(i))
        .collect();
    assert!(formatted.contains(r#"\"a, [ 中 ]"#));
    assert!(formatted.contains("\n  \"number\": 1.2300,"));
    assert_eq!(formatted.matches("\"key\":").count(), 2);
    assert_eq!(original.full_body(), input);
    original.set_body(b"[not JSON");
    assert!(!original.is_json());
    assert_eq!(original.formatted_page(0), "[not JSON");
}

#[test]
fn save_binary_preserves_every_byte_even_when_the_body_is_valid_text() {
    let response: ureq::Response =
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\r\n"
            .parse()
            .unwrap();
    let mut original = Original::response(&response);
    let bytes = b"printable".repeat(2048);
    original.set_body(&bytes);
    let file = original.file().unwrap();
    assert!(!file.is_image());
    assert!(original.pages() > 1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(file.suggested_name(7));
    assert!(path.ends_with("response-7.bin"));
    file.save(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(file.save(dir.path()).is_err());
}

#[test]
fn image_preview_uses_the_captured_bytes_and_never_reencodes_the_export() {
    let png = include_bytes!("../../../../resources/err_404.png");
    let mut original = Original::default();
    original.set_body(png);
    let file = original.file().unwrap();
    let preview = file.preview().unwrap();
    assert!(preview.width > 0 && preview.height > 0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(file.suggested_name(8));
    assert!(path.ends_with("response-8.png"));
    file.save(&path).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), png);
    original.set_body(&png[..16]);
    let corrupt = original.file().unwrap();
    assert!(corrupt.is_image() && corrupt.preview().is_none());
    original.set_body(br#"{"message":"ok"}"#);
    assert!(original.file().is_none());
}
