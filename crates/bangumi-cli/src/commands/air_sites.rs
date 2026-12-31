//! Shared result fields for standalone site queries and enriched subjects.

use bangumi_app::service::{AirSiteLookup, BgmService};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct AirSitesOut {
    air_sites_status: &'static str,
    air_sites: Vec<AirSiteOut>,
}

#[derive(Serialize)]
struct AirSiteOut {
    key: String,
    name: String,
    url: String,
    is_resource: bool,
}

impl AirSitesOut {
    pub(super) fn lookup(service: &BgmService, id: i64) -> Self {
        // Settings are re-read on every request in a long-running MCP session.
        if !service.load_settings().use_bangumi_data_air_sites {
            return Self::empty("disabled");
        }
        let sites = match service.lookup_air_sites(id) {
            AirSiteLookup::DatasetUnavailable => return Self::empty("dataset_unavailable"),
            AirSiteLookup::Unmatched => return Self::empty("unmatched"),
            AirSiteLookup::Matched(sites) => sites,
        };
        let air_sites: Vec<_> = sites
            .into_iter()
            .filter(|site| usable_link(&site.url))
            .map(|site| AirSiteOut {
                key: site.key,
                name: site.title,
                url: site.url,
                is_resource: site.is_resource,
            })
            .collect();
        Self {
            air_sites_status: if air_sites.is_empty() {
                "no_links"
            } else {
                "ok"
            },
            air_sites,
        }
    }

    fn empty(status: &'static str) -> Self {
        Self {
            air_sites_status: status,
            air_sites: Vec::new(),
        }
    }
}

// Only expose web links and the desktop client's Bilibili season scheme.
fn usable_link(url: &str) -> bool {
    if url.chars().any(char::is_control) {
        return false;
    }
    if let Some(id) = url.strip_prefix("bilibili://bangumi/season/") {
        return !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    }
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty() && !host.contains(['@', '\\']) && !host.contains(char::is_whitespace)
}
