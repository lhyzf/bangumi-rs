//! Parse and query the community
//! [bangumi-data](https://github.com/bangumi-data/bangumi-data) schedule and streaming
//! links. Downloads belong to the application service.

pub mod broadcast;
pub mod de;
pub mod season_map;

pub use broadcast::{Broadcast, IntervalUnit};
pub use season_map::{SeasonAction, SeasonIdCache, SeasonLookupResult};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SiteMeta {
    #[serde(default, deserialize_with = "de::string")]
    pub title: String,
    #[serde(default, rename = "urlTemplate", deserialize_with = "de::string")]
    pub url_template: String,
    /// Region codes where the site is available.
    #[serde(default, deserialize_with = "de::vec_string")]
    pub regions: Vec<String>,
    /// `onair`, `info` or `resource`.
    #[serde(default, rename = "type", deserialize_with = "de::string")]
    pub kind: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Site {
    #[serde(default, deserialize_with = "de::string")]
    pub site: String,
    #[serde(default, deserialize_with = "de::string")]
    pub id: String,
    #[serde(default, deserialize_with = "de::opt_string")]
    pub begin: Option<String>,
    #[serde(default, deserialize_with = "de::opt_broadcast")]
    pub broadcast: Option<Broadcast>,
    #[serde(default, deserialize_with = "de::opt_string")]
    pub url: Option<String>,
    #[serde(default, deserialize_with = "de::opt_string")]
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TitleTranslate {
    #[serde(default, rename = "zh-Hans", deserialize_with = "de::vec_string")]
    pub zh_hans: Vec<String>,
    #[serde(default, rename = "zh-Hant", deserialize_with = "de::vec_string")]
    pub zh_hant: Vec<String>,
    #[serde(default, deserialize_with = "de::vec_string")]
    pub en: Vec<String>,
    #[serde(default, deserialize_with = "de::vec_string")]
    pub ja: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(default, deserialize_with = "de::string")]
    pub title: String,
    #[serde(
        default,
        rename = "titleTranslate",
        deserialize_with = "de::title_translate"
    )]
    pub title_translate: TitleTranslate,
    #[serde(default, rename = "type", deserialize_with = "de::string")]
    pub kind: String,
    #[serde(default, deserialize_with = "de::opt_string")]
    pub lang: Option<String>,
    #[serde(default, rename = "officialSite", deserialize_with = "de::opt_string")]
    pub official_site: Option<String>,
    #[serde(default, deserialize_with = "de::opt_string")]
    pub begin: Option<String>,
    #[serde(default, deserialize_with = "de::opt_string")]
    pub end: Option<String>,
    #[serde(default, deserialize_with = "de::opt_string")]
    pub comment: Option<String>,
    /// `R/{start}/{interval}` recurrence, e.g. `R/2020-01-01T13:00:00Z/P7D`.
    #[serde(default, deserialize_with = "de::opt_broadcast")]
    pub broadcast: Option<Broadcast>,
    #[serde(default, deserialize_with = "de::record_list")]
    pub sites: Vec<Site>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DataSet {
    #[serde(rename = "siteMeta")]
    pub site_meta: BTreeMap<String, SiteMeta>,
    #[serde(default, deserialize_with = "de::record_list")]
    pub items: Vec<Item>,
    /// The dataset's own key order of `siteMeta` (first occurrence wins);
    /// `BTreeMap` alone would sort it away. Never serialized: `data.json` is
    /// stored as downloaded.
    #[serde(skip)]
    pub site_order: Vec<String>,
}

// Manual deserialization fills `site_order` alongside `site_meta`.
impl<'de> Deserialize<'de> for DataSet {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default, rename = "siteMeta", deserialize_with = "de::site_meta_pairs")]
            site_meta: Vec<(String, SiteMeta)>,
            #[serde(default, deserialize_with = "de::record_list")]
            items: Vec<Item>,
        }
        let raw = Raw::deserialize(d)?;
        let mut site_meta = BTreeMap::new();
        let mut site_order = Vec::new();
        for (key, meta) in raw.site_meta {
            if !site_meta.contains_key(&key) {
                site_order.push(key.clone());
            }
            site_meta.insert(key, meta);
        }
        Ok(Self {
            site_meta,
            items: raw.items,
            site_order,
        })
    }
}

/// Settings around the dataset (persisted by the app layer).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataConfig {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub auto_check: bool,
    #[serde(default)]
    pub auto_update: bool,
    #[serde(default)]
    pub last_update: Option<String>,
    /// Check interval in days (0–90).
    #[serde(default = "default_interval")]
    pub check_interval: i64,
    /// Ordered enabled site keys.
    #[serde(default)]
    pub sites_enabled_order: Vec<String>,
}

fn default_interval() -> i64 {
    7
}

impl Default for DataConfig {
    fn default() -> Self {
        Self {
            version: String::new(),
            auto_check: false,
            auto_update: false,
            last_update: None,
            check_interval: 7,
            sites_enabled_order: Vec::new(),
        }
    }
}

impl DataConfig {
    /// Drop enabled sites absent from the dataset and report whether the order changed.
    pub fn prune_missing_sites(&mut self, data: &DataSet) -> bool {
        let before = self.sites_enabled_order.len();
        self.sites_enabled_order
            .retain(|key| data.site_meta.contains_key(key));
        self.sites_enabled_order.len() != before
    }
}

/// A resolved streaming link ready for display.
#[derive(Debug, Clone, PartialEq)]
pub struct AirSite {
    /// Site key (e.g. `bilibili`).
    pub key: String,
    /// Display name (e.g. 哔哩哔哩).
    pub title: String,
    pub url: String,
    pub is_resource: bool,
    /// The raw site id (a bilibili media id on `bilibili*` keys).
    pub id: String,
}

impl AirSite {
    /// Open the resolved season in the native Bilibili app.
    pub fn apply_season_id(&mut self, season_id: &str) {
        if !season_id.is_empty() {
            self.url = format!("bilibili://bangumi/season/{season_id}");
        }
    }
}

impl DataSet {
    /// The item carrying the given Bangumi subject id in its `sites` list.
    pub fn item_by_bangumi_id(&self, subject_id: i64) -> Option<&Item> {
        self.item_by_site_id("bangumi", &subject_id.to_string())
    }

    /// The item carrying the given id on the named site
    /// (`BangumiDataBaseApi.GetItemById(id, site)`).
    pub fn item_by_site_id(&self, site: &str, id: &str) -> Option<&Item> {
        self.items
            .iter()
            .find(|item| item.sites.iter().any(|s| s.site == site && s.id == id))
    }

    /// Default to every on-air site in dataset order.
    pub fn onair_site_keys(&self) -> Vec<String> {
        let keys: Vec<&String> = if self.site_order.is_empty() {
            self.site_meta.keys().collect()
        } else {
            self.site_order
                .iter()
                .filter(|key| self.site_meta.contains_key(*key))
                .collect()
        };
        keys.into_iter()
            .filter(|key| {
                self.site_meta
                    .get(*key)
                    .map(|meta| meta.kind == "onair")
                    .unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    /// Return enabled sites in configured order. When an item omits a resource site, use
    /// its title as the search term.
    pub fn ordered_sites(&self, item: &Item, enabled_order: &[String]) -> Vec<Site> {
        let mut out = Vec::new();
        for key in enabled_order {
            let Some(meta) = self.site_meta.get(key) else {
                continue;
            };
            if let Some(site) = item.sites.iter().find(|s| s.site == *key) {
                out.push(site.clone());
            } else if meta.kind == "resource" {
                let keyword = item
                    .title_translate
                    .zh_hans
                    .first()
                    .or_else(|| item.title_translate.zh_hant.first())
                    .or_else(|| item.title_translate.en.first())
                    .cloned()
                    .unwrap_or_else(|| item.title.clone());
                out.push(Site {
                    site: key.clone(),
                    id: keyword,
                    ..Site::default()
                });
            }
        }
        out
    }

    /// A site ID selects the URL template. Otherwise use the supplied URL. Display titles
    /// come from site metadata.
    pub fn air_sites(&self, item: &Item, enabled_order: &[String]) -> Vec<AirSite> {
        self.ordered_sites(item, enabled_order)
            .into_iter()
            .filter_map(|site| {
                let meta = self.site_meta.get(&site.site)?;
                let mut url = site.url.clone().unwrap_or_default();
                if !site.id.is_empty() && meta.url_template.contains("{{id}}") {
                    url = meta.url_template.replace("{{id}}", &site.id);
                }
                Some(AirSite {
                    key: site.site.clone(),
                    title: if meta.title.is_empty() {
                        site.site.clone()
                    } else {
                        meta.title.clone()
                    },
                    url,
                    is_resource: meta.kind == "resource",
                    id: site.id.clone(),
                })
            })
            .collect()
    }

    /// Estimate the airing nearest the ISO-8601 target using enabled sites. A site without
    /// a valid recurrence uses its start time as a weekly approximation. See
    /// [`Self::air_time_item_level`] for the fallback.
    pub fn air_time(&self, item: &Item, enabled_order: &[String], target: &str) -> Option<String> {
        for site in self.ordered_sites(item, enabled_order) {
            if let Some(rule) = &site.broadcast {
                if let Some(t) = rule.round(target) {
                    return Some(t);
                }
            } else if let Some(begin) = &site.begin
                && let Some(t) = broadcast::weekly_approx(begin, target)
            {
                return Some(t);
            }
        }
        None
    }

    /// Use the item's own schedule only when none of the enabled sites supplies one.
    pub fn air_time_item_level(&self, item: &Item, target: &str) -> Option<String> {
        if let Some(rule) = &item.broadcast
            && let Some(t) = rule.round(target)
        {
            return Some(t);
        }
        if let Some(begin) = &item.begin
            && let Some(t) = broadcast::weekly_approx(begin, target)
        {
            return Some(t);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A site-level recurrence takes precedence.
    fn item_with_site_broadcast(rule: &str) -> Item {
        Item {
            title: "Test".into(),
            sites: vec![Site {
                site: "bangumi".into(),
                id: "1".into(),
                broadcast: Broadcast::parse(rule),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn dataset_with_bangumi_meta() -> DataSet {
        let mut ds = DataSet::default();
        ds.site_meta.insert(
            "bangumi".to_string(),
            SiteMeta {
                title: "Bangumi".into(),
                url_template: "https://bgm.tv/subject/{{id}}".into(),
                kind: "info".into(),
                ..Default::default()
            },
        );
        ds.site_order.push("bangumi".to_string());
        ds
    }

    #[test]
    fn resolves_weekly_broadcast() {
        let ds = dataset_with_bangumi_meta();
        let item = item_with_site_broadcast("R/2020-01-01T13:00:00Z/P7D");
        let t = ds
            .air_time(&item, &["bangumi".into()], "2020-01-08T00:00:00Z")
            .unwrap();
        assert_eq!(t, "2020-01-08T13:00:00Z");
    }

    #[test]
    fn zero_interval_returns_start() {
        let ds = dataset_with_bangumi_meta();
        let item = item_with_site_broadcast("R/2020-01-01T13:00:00Z/P0D");
        assert_eq!(
            ds.air_time(&item, &["bangumi".into()], "2020-05-01T00:00:00Z")
                .unwrap(),
            "2020-01-01T13:00:00Z"
        );
    }

    #[test]
    fn month_rule_clamps_to_the_last_valid_day() {
        // 1-31 + 1M clamps to the end of February; the interval is ignored.
        let ds = dataset_with_bangumi_meta();
        let item = item_with_site_broadcast("R/2020-01-31T13:00:00Z/P2M");
        assert_eq!(
            ds.air_time(&item, &["bangumi".into()], "2020-02-15T00:00:00Z")
                .unwrap(),
            "2020-02-29T13:00:00Z"
        );
        assert_eq!(
            ds.air_time(&item, &["bangumi".into()], "2020-03-20T00:00:00Z")
                .unwrap(),
            "2020-03-31T13:00:00Z"
        );
    }

    #[test]
    fn malformed_rule_falls_back_to_begin() {
        // A malformed broadcast rule counts as absent and the weekly
        // `begin` approximation of the same site takes over.
        let mut item = item_with_site_broadcast("R/2020-01-01T13:00:00Z/P7W");
        item.sites[0].broadcast = None;
        item.sites[0].begin = Some("2020-01-01T13:00:00Z".into());
        let ds = dataset_with_bangumi_meta();
        assert_eq!(
            ds.air_time(&item, &["bangumi".into()], "2020-01-08T00:00:00Z")
                .unwrap(),
            "2020-01-08T13:00:00Z"
        );
    }

    #[test]
    fn item_level_schedule_is_the_fallback_when_enabled_sites_have_none() {
        // With no enabled site schedule, round the item's recurrence by twelve weeks.
        let ds = dataset_with_bangumi_meta();
        let mut item = Item {
            broadcast: Broadcast::parse("R/2026-10-01T14:56:00Z/P7D"),
            begin: Some("2026-10-01T14:56:00Z".into()),
            ..Default::default()
        };
        item.sites = vec![
            Site {
                site: "bangumi".into(),
                id: "665390".into(),
                ..Default::default()
            },
            Site {
                site: "netflix".into(),
                id: "1".into(),
                ..Default::default()
            },
        ];
        let target = "2026-12-24T00:00:00Z";
        assert_eq!(ds.air_time(&item, &["netflix".into()], target), None);
        assert_eq!(
            ds.air_time_item_level(&item, target).unwrap(),
            "2026-12-24T14:56:00Z"
        );
        // No item-level broadcast: the item-level begin takes over with the
        // same weekly approximation the site-level begin branch uses.
        item.broadcast = None;
        assert_eq!(
            ds.air_time_item_level(&item, target).unwrap(),
            "2026-12-24T14:56:00Z"
        );
        // No schedule at all stays absent — never invent a clock.
        item.begin = None;
        assert_eq!(ds.air_time_item_level(&item, target), None);
    }

    #[test]
    fn finds_item_by_site_id() {
        let mut ds = DataSet::default();
        ds.items.push(Item {
            title: "A".into(),
            sites: vec![
                Site {
                    site: "bangumi".into(),
                    id: "123".into(),
                    ..Default::default()
                },
                Site {
                    site: "bilibili".into(),
                    id: "9".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        assert!(ds.item_by_bangumi_id(123).is_some());
        assert!(ds.item_by_bangumi_id(999).is_none());
        assert!(ds.item_by_site_id("bilibili", "9").is_some());
        assert!(ds.item_by_site_id("bilibili", "123").is_none());
    }

    #[test]
    fn resource_sites_fall_back_to_the_translated_title() {
        let ds = dataset_with_bangumi_meta();
        let mut with_resource = ds.clone();
        with_resource.site_meta.insert(
            "dmhy".into(),
            SiteMeta {
                kind: "resource".into(),
                ..Default::default()
            },
        );
        let item = Item {
            title: "オリジナル".into(),
            title_translate: TitleTranslate {
                zh_hans: vec!["中文名".into()],
                ..Default::default()
            },
            sites: vec![Site {
                site: "bangumi".into(),
                id: "1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let order = vec!["bangumi".to_string(), "dmhy".to_string()];
        let sites = with_resource.ordered_sites(&item, &order);
        assert_eq!(sites.len(), 2);
        assert_eq!(sites[1].id, "中文名");
    }

    #[test]
    fn default_order_follows_the_dataset() {
        let json = r#"{
            "siteMeta": {
                "zzz": {"title": "Z", "urlTemplate": "", "type": "onair"},
                "aaa": {"title": "A", "urlTemplate": "", "type": "info"},
                "mmm": {"title": "M", "urlTemplate": "", "type": "onair"}
            },
            "items": []
        }"#;
        let ds: DataSet = serde_json::from_str(json).unwrap();
        assert_eq!(ds.site_order, vec!["zzz", "aaa", "mmm"]);
        assert_eq!(ds.onair_site_keys(), vec!["zzz", "mmm"]);
    }

    #[test]
    fn prunes_removed_sites_from_the_enabled_order() {
        let ds = dataset_with_bangumi_meta();
        let mut config = DataConfig {
            sites_enabled_order: vec!["bangumi".into(), "gone".into()],
            ..Default::default()
        };
        assert!(config.prune_missing_sites(&ds));
        assert_eq!(config.sites_enabled_order, vec!["bangumi".to_string()]);
        assert!(!config.prune_missing_sites(&ds));
    }

    #[test]
    fn parsing_tolerates_type_drift() {
        // Numbers where strings belong, null everywhere, one malformed
        // broadcast and one malformed site entry: the document survives.
        let json = r#"{
            "siteMeta": {
                "bangumi": {"title": 7, "urlTemplate": null, "type": "info", "regions": "CN"}
            },
            "items": [
                {
                    "title": 42,
                    "titleTranslate": "nope",
                    "broadcast": "R/garbage/P7D",
                    "begin": null,
                    "sites": [
                        {"site": "bangumi", "id": 123, "broadcast": "R/2020-01-01T13:00:00Z/P7D"},
                        "junk",
                        {"site": null, "id": null}
                    ]
                },
                17
            ]
        }"#;
        let ds: DataSet = serde_json::from_str(json).unwrap();
        assert_eq!(ds.site_meta["bangumi"].title, "7");
        assert_eq!(ds.site_meta["bangumi"].regions, Vec::<String>::new());
        assert_eq!(ds.items.len(), 1);
        let item = &ds.items[0];
        assert_eq!(item.title, "42");
        assert!(item.broadcast.is_none());
        assert_eq!(item.sites.len(), 2);
        assert_eq!(item.sites[0].id, "123");
        assert!(item.sites[0].broadcast.is_some());
    }
}
