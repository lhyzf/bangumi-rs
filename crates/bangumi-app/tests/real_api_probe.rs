//! Temporary probe for the live API (run manually).
use bangumi_app::Transport;
use bangumi_core::api;

#[test]
#[ignore = "live network probe; run with --ignored"]
fn probe_all() {
    let transport = bangumi_app::UreqTransport::new();
    let check = |name: &str,
                 req: api::Request,
                 parse: fn(&str) -> Result<String, bangumi_core::CoreError>| {
        match transport.send(&req, None) {
            Ok(body) => match parse(&body) {
                Ok(info) => println!("{name}: OK {info}"),
                Err(e) => println!("{name}: PARSE ERROR {e}"),
            },
            Err(e) => println!("{name}: HTTP ERROR {e}"),
        }
    };
    check("calendar", api::calendar(), |b| {
        Ok(format!("{} groups", api::parse_calendar(b)?.len()))
    });
    check("search", api::search("孤独摇滚", None, 0, 5), |b| {
        Ok(format!("{} hits", api::parse_search(b)?.results.len()))
    });
    // pick a real subject id from the search results and load it
    let body = transport
        .send(&api::search("孤独摇滚", None, 0, 5), None)
        .unwrap();
    let hits = api::parse_search(&body).unwrap();
    let id = hits.results.first().map(|r| r.base.id).unwrap_or(193604);
    check("subject", api::subject(id), |b| {
        let s = api::parse_subject(b)?;
        Ok(format!(
            "{} eps, crt {}",
            s.eps.as_ref().map(|e| e.len()).unwrap_or(0),
            s.characters.len()
        ))
    });
    check("subject_ep", api::subject_ep(id), |b| {
        Ok(format!(
            "{} eps",
            api::parse_subject(b)?
                .eps
                .as_ref()
                .map(|e| e.len())
                .unwrap_or(0)
        ))
    });
}

#[test]
#[ignore = "set BANGUMI_PUBLIC_PROBE_USER to a numeric ID with public anime collections"]
fn public_grouped_collection() {
    use bangumi_core::models::SubjectType;
    let Ok(value) = std::env::var("BANGUMI_PUBLIC_PROBE_USER") else {
        return;
    };
    let uid = value.parse().expect("expected a numeric public user ID");
    let transport = bangumi_app::UreqTransport::new();
    let request = api::collections(uid, SubjectType::Anime);
    let body = transport.send(&request, None).expect("collection request");
    let collection = api::parse_collections(&body).expect("grouped collection");
    let visible: usize = collection.groups.iter().map(|g| g.items.len()).sum();
    println!("visible subjects across all groups: {visible}");
    assert!(visible > 0);
}

/// The merged-subject redirect shape (合并条目重定向形态), run manually.
///
/// Observed 2026-12 against the live API for the known merged id 3
/// (canonical 1836):
/// - `GET /subject/{merged}?responseGroup=large` → **301**, `Location:
///   /subject/{canonical}?responseGroup=large` (relative, query kept);
/// - `GET /v0/subjects/{merged}` (Next endpoint, not used by this app) →
///   **302**, `Location: /v0/subjects/{canonical}`;
/// - `GET /subject/{merged}/ep` does **not** redirect and answers the dead
///   pre-merge stub (its own id, zero episodes) — see
///   `cache::update_subject_ep` for why that payload is discarded.
///
/// The transport (`ureq`) follows the 301 transparently, so the parsed
/// record carries the canonical id while the caller asked with the merged
/// one — `Cache::note_alias` (service layer) records the pair.
#[test]
#[ignore = "live network probe; run with --ignored"]
fn probe_merged_subject_redirect() {
    const MERGED: i64 = 3;

    // A raw agent that does not follow, to see the redirect itself.
    let mut builder = ureq::AgentBuilder::new()
        .redirects(0)
        .user_agent(bangumi_app::USER_AGENT);
    if let Some(p) = bangumi_app::resolve_proxy("system", "")
        && let Ok(p) = ureq::Proxy::new(&p)
    {
        builder = builder.proxy(p);
    }
    let agent = builder.build();
    for url in [
        format!("{}/subject/{MERGED}?responseGroup=large", api::API_HOST),
        format!("{}/v0/subjects/{MERGED}", api::API_HOST),
    ] {
        match agent.get(&url).call() {
            Ok(resp) => println!(
                "{url} -> HTTP {} location={:?}",
                resp.status(),
                resp.header("location")
            ),
            Err(ureq::Error::Status(code, resp)) => println!(
                "{url} -> HTTP {} location={:?}",
                code,
                resp.header("location")
            ),
            Err(e) => println!("{url} -> ERROR {e}"),
        }
    }

    // What the app's transport sees after following the 301.
    let transport = bangumi_app::UreqTransport::new();
    match transport.send(&api::subject(MERGED), None) {
        Ok(body) => {
            let s = api::parse_subject(&body).expect("parsed");
            println!(
                "app transport /subject/{MERGED} -> id={} name={}",
                s.base.id, s.base.name
            );
            assert_ne!(s.base.id, MERGED, "the merged id resolves to its canonical");
        }
        Err(e) => println!("app transport /subject/{MERGED}: HTTP ERROR {e}"),
    }

    // The episode endpoint returns an empty stub under the merged ID.
    match transport.send(&api::subject_ep(MERGED), None) {
        Ok(body) => {
            let s = api::parse_subject(&body).expect("parsed");
            println!(
                "/subject/{MERGED}/ep -> id={} eps={}",
                s.base.id,
                s.eps.as_ref().map(|e| e.len()).unwrap_or(0)
            );
            assert_eq!(s.base.id, MERGED, "the /ep stub keeps the merged id");
        }
        Err(e) => println!("/subject/{MERGED}/ep: HTTP ERROR {e}"),
    }
}

#[test]
fn demo_calendar_smoke() {
    use bangumi_app::Transport as _;
    let t = bangumi_app::demo::DemoTransport;
    let req = bangumi_core::api::calendar();
    let body = t.send(&req, None).unwrap();
    let groups = bangumi_core::api::parse_calendar(&body).unwrap();
    println!(
        "demo calendar groups={} items0={}",
        groups.len(),
        groups.first().map(|g| g.items.len()).unwrap_or(0)
    );
    assert!(!groups.is_empty());
}
