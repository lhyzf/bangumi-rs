//! Progress-card assembly shared by the UI jobs and the CLI: the watching
//! list plus the cached subjects/progress become the derived cards the pages
//! render (`bangumi_view_logic::watch::WatchProgress`).

use crate::demo;
use crate::service::BgmService;
use bangumi_core::cache::Cache;
use bangumi_core::data::DataSet;
use bangumi_core::models::*;
use bangumi_view_logic::watch::{WatchProgress, sort_watch_progress};

/// Build the progress cards from the watching list plus cached subjects.
pub fn assemble_watch_progress(service: &BgmService, list: &[Watching]) -> Vec<WatchProgress> {
    let order_by_air_time = service.load_settings().order_by_air_time;
    assemble_progress_cards(service, list, order_by_air_time)
}

/// Build progress cards from the cache while the network refresh is running. Apply the same
/// air-time inference in both passes so a refresh does not reorder unchanged cards.
pub fn assemble_cached(
    service: &BgmService,
    list: &[Watching],
    order_by_air_time: bool,
) -> Vec<WatchProgress> {
    assemble_progress_cards(service, list, order_by_air_time)
}

fn assemble_progress_cards(
    service: &BgmService,
    list: &[Watching],
    order_by_air_time: bool,
) -> Vec<WatchProgress> {
    let cache = service.cache.lock().unwrap();
    let config = service.load_data_config();
    let dataset: DataSet = if service.is_demo() {
        demo::demo_dataset()
    } else {
        service.load_dataset()
    };
    let order = if config.sites_enabled_order.is_empty() {
        // An unconfigured profile uses the same default as the streaming
        // sites list: every `onair` site in dataset order. An empty order
        // would make the inference silently absent.
        dataset.onair_site_keys()
    } else {
        config.sites_enabled_order.clone()
    };
    let air_time_enabled = service.load_settings().use_bangumi_data_air_time;
    assemble_items(
        &cache,
        list,
        air_time_enabled.then_some(AirTime {
            dataset: &dataset,
            order: &order,
        }),
        order_by_air_time,
    )
}

/// The dataset half of the air-time inference (`use_bangumi_data_air_time`).
#[derive(Clone, Copy)]
struct AirTime<'a> {
    dataset: &'a DataSet,
    order: &'a [String],
}

fn assemble_items(
    cache: &Cache,
    list: &[Watching],
    air: Option<AirTime<'_>>,
    order_by_air_time: bool,
) -> Vec<WatchProgress> {
    let mut items: Vec<WatchProgress> = Vec::new();
    for watching in list {
        let mut wp = WatchProgress::from_watching(watching);
        let subject = cache.subjects.get(&watching.subject_id);
        let progress = cache.progress.get(&watching.subject_id);
        let mut precise = None;
        if let Some(air) = air
            && let Some(item) = air.dataset.item_by_bangumi_id(watching.subject_id)
            && let Some(target) = subject
                .and_then(|s| s.eps.as_deref())
                .and_then(bangumi_view_logic::watch::air_time_anchor)
        {
            // Anchor the broadcast date at local midnight and present times in the local
            // zone.
            let target_instant = bangumi_view_logic::format::local_midnight_utc(target)
                .map(|ts| {
                    bangumi_view_logic::format::format_js_datetime(ts).replace(' ', "T") + ":00Z"
                })
                .unwrap_or_else(|| format!("{target}T00:00:00Z"));
            precise = air
                .dataset
                .air_time(item, air.order, &target_instant)
                // Streaming sites can omit the broadcast time. The dataset also supplies a
                // primary schedule independent of the enabled sites.
                .or_else(|| air.dataset.air_time_item_level(item, &target_instant))
                .and_then(|iso| bangumi_view_logic::format::air_time_from_utc(&iso));
        }
        wp.process_episodes(subject, precise);
        wp.process_progress(progress);
        items.push(wp);
    }
    sort_watch_progress(&mut items, order_by_air_time);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn dataset(rule: &str) -> DataSet {
        serde_json::from_value(serde_json::json!({
            "siteMeta": {
                "bangumi": {"title": "Bangumi", "urlTemplate": "https://example.invalid/subject/{{id}}", "type": "info"},
                "bilibili": {"title": "Bilibili", "urlTemplate": "https://example.invalid/anime/{{id}}", "type": "onair"}
            },
            "items": [{
                "title": "Sample",
                "sites": [
                    {"site": "bangumi", "id": "42"},
                    {"site": "bilibili", "id": "100", "broadcast": rule}
                ]
            }]
        }))
        .expect("sample dataset")
    }

    fn dataset_with_item_broadcast(rule: &str) -> DataSet {
        serde_json::from_value(serde_json::json!({
            "siteMeta": {
                "bangumi": {"title": "Bangumi", "urlTemplate": "https://example.invalid/subject/{{id}}", "type": "info"},
                "bilibili": {"title": "Bilibili", "urlTemplate": "https://example.invalid/anime/{{id}}", "type": "onair"}
            },
            "items": [{
                "title": "Sample",
                "begin": "2024-01-04T12:00:00Z",
                "broadcast": rule,
                "sites": [
                    {"site": "bangumi", "id": "42"},
                    {"site": "bilibili", "id": "100"}
                ]
            }]
        }))
        .expect("sample dataset")
    }

    fn sample_subject() -> SubjectLarge {
        serde_json::from_value(serde_json::json!({
            "id": 42, "type": 2, "name": "Sample", "air_date": "2024-01-04",
            "eps": [
                {"id": 4201, "type": 0, "sort": 1, "airdate": "2024-01-04", "status": "Air"},
                {"id": 4202, "type": 0, "sort": 2, "airdate": "2024-01-11", "status": "Air"},
                {"id": 4203, "type": 0, "sort": 3, "airdate": "2024-01-18", "status": "NA"}
            ]
        }))
        .expect("sample subject")
    }

    fn sample_watching() -> Watching {
        serde_json::from_value(serde_json::json!({
            "subject_id": 42,
            "subject": {"id": 42, "type": 2, "name": "Sample", "air_date": "2024-01-04"}
        }))
        .expect("sample watching")
    }

    fn demo_progress_service(dir: &TempDir) -> (BgmService, Vec<Watching>) {
        // A reused process ID must not restore a previous run's disabled dataset.
        let store = crate::store::Store::open(dir.path().to_owned()).expect("temp store");
        let service = BgmService::new(Box::new(crate::demo::DemoTransport), store, true);
        let list = service
            .refresh_progress_data(crate::service::now_seconds())
            .expect("demo progress list");
        (service, list)
    }

    #[test]
    fn inferred_air_time_reaches_the_card_as_local_time() {
        let ds = dataset("R/2024-01-04T12:00:00Z/P7D");
        let order = vec!["bilibili".to_string()];
        let mut cache = Cache::default();
        cache.subjects.insert(42, sample_subject());

        // Cache-first: the latest aired main episode's date alone.
        let cached = assemble_items(&cache, &[sample_watching()], None, false);
        assert_eq!(cached[0].air_time, "2024-01-11");

        // Refresh: the weekly occurrence nearest the anchor, converted from
        // the dataset's UTC instant into the card's local display string.
        let items = assemble_items(
            &cache,
            &[sample_watching()],
            Some(AirTime {
                dataset: &ds,
                order: &order,
            }),
            false,
        );
        let air_time = &items[0].air_time;
        assert!(
            air_time.contains(' '),
            "the dataset inference must carry a clock: {air_time}"
        );
        let target = bangumi_view_logic::format::local_midnight_utc("2024-01-11")
            .map(|ts| bangumi_view_logic::format::format_js_datetime(ts).replace(' ', "T") + ":00Z")
            .expect("local midnight of the anchor");
        let iso = ds
            .air_time(&ds.items[0], &order, &target)
            .expect("the weekly rule yields an instant");
        assert_eq!(
            air_time,
            &bangumi_view_logic::format::air_time_from_utc(&iso).unwrap()
        );
    }

    #[test]
    fn item_level_schedule_covers_enabled_sites_without_a_broadcast() {
        // The real profile of a work can list sites without a schedule (a
        // streaming-only selection); the dataset's own broadcast then still
        // gives the card its precise time.
        let ds = dataset_with_item_broadcast("R/2024-01-04T12:00:00Z/P7D");
        let order = vec!["bilibili".to_string()];
        let target = bangumi_view_logic::format::local_midnight_utc("2024-01-11")
            .map(|ts| bangumi_view_logic::format::format_js_datetime(ts).replace(' ', "T") + ":00Z")
            .expect("local midnight of the anchor");
        assert_eq!(
            ds.air_time(&ds.items[0], &order, &target),
            None,
            "the enabled site carries no schedule"
        );
        let mut cache = Cache::default();
        cache.subjects.insert(42, sample_subject());
        let items = assemble_items(
            &cache,
            &[sample_watching()],
            Some(AirTime {
                dataset: &ds,
                order: &order,
            }),
            false,
        );
        let iso = ds
            .air_time_item_level(&ds.items[0], &target)
            .expect("the item-level schedule yields an instant");
        assert_eq!(
            items[0].air_time,
            bangumi_view_logic::format::air_time_from_utc(&iso).unwrap()
        );
        assert!(items[0].air_time.contains(' '));
    }

    #[test]
    fn demo_progress_shows_the_inferred_clock_without_a_saved_site_config() {
        let dir = TempDir::new().unwrap();
        let (service, list) = demo_progress_service(&dir);
        let cards = assemble_watch_progress(&service, &list);
        let card = cards
            .iter()
            .find(|card| card.subject_id == 1)
            .expect("the demo's first progress card");
        assert!(
            card.air_time.contains(' '),
            "a fresh profile defaults to the onair sites, so the demo card gets its clock: {}",
            card.air_time
        );
    }

    #[test]
    fn cache_first_cards_carry_the_inferred_air_time() {
        let dir = TempDir::new().unwrap();
        let (service, list) = demo_progress_service(&dir);
        let cached = service.cached_progress_cards(true);
        assert_eq!(cached, assemble_watch_progress(&service, &list));
        assert!(
            cached.iter().any(|card| card.air_time.contains(' ')),
            "the cache-first cards already carry the dataset clock: {:?}",
            cached.iter().map(|card| &card.air_time).collect::<Vec<_>>()
        );

        // The air-time switch gates the cache-first pass exactly as it gates
        // the refresh assembly.
        let mut settings = service.load_settings();
        settings.use_bangumi_data_air_time = false;
        service.save_settings(&settings);
        let off = service.cached_progress_cards(true);
        assert!(
            off.iter().all(|card| !card.air_time.contains(' ')),
            "switching it off leaves the date-only airdate: {:?}",
            off.iter().map(|card| &card.air_time).collect::<Vec<_>>()
        );

        // The master switch clears the air-time switch through sanitize.
        let mut settings = service.load_settings();
        settings.use_bangumi_data_air_time = true;
        settings.use_bangumi_data = false;
        service.save_settings(&settings);
        let master_off = service.cached_progress_cards(true);
        assert!(master_off.iter().all(|card| !card.air_time.contains(' ')));
    }

    #[test]
    fn cache_first_cards_fall_back_when_the_dataset_is_missing() {
        let dir = TempDir::new().unwrap();
        let store = crate::store::Store::open(dir.path().to_owned()).expect("temp store");
        let service = BgmService::new(Box::new(crate::demo::DemoTransport), store, false);
        {
            let mut cache = service.cache.lock().unwrap();
            cache.subjects.insert(42, sample_subject());
            cache.watching = vec![sample_watching()];
        }
        let cards = service.cached_progress_cards(false);
        assert_eq!(
            cards[0].air_time, "2024-01-11",
            "without a dataset the cache-first card keeps the API airdate"
        );
    }
}
