//! The settings page reads the dataset tag and date from config.json. The dataset itself
//! carries no version. Distinguish a dataset without a tag from an empty installation and
//! show a pending tag until the download succeeds.

use bangumi_core::i18n::Locale;

/// What the settings rows show about the dataset's version and refresh date
/// (数据版本 / 上次更新日期).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataVersion {
    /// `config.json`'s version record: the tag name a download recorded,
    /// empty before any download (or after a forced one).
    pub version: String,
    /// A local dataset without a recorded version has an unknown version.
    pub has_data: bool,
    /// A version discovered by a check and awaiting download.
    pub latest: Option<String>,
    /// Date of the most recent check or download, recorded as YYYY-MM-DD.
    pub last_update: Option<String>,
}

impl DataVersion {
    /// Format the installed version and any pending update.
    pub fn display(&self) -> String {
        self.display_in(bangumi_core::i18n::locale())
    }

    /// [`Self::display`] against an explicit catalog (tests pin both locales
    /// without touching the process-wide locale).
    pub fn display_in(&self, locale: Locale) -> String {
        let shown = if self.version.is_empty() {
            let key = if self.has_data {
                "settings.data.versionUnknown"
            } else {
                "settings.data.versionNone"
            };
            bangumi_core::i18n::text_in(locale, key)
        } else {
            self.version.clone()
        };
        match self.latest.as_deref() {
            // Show the pending tag only when it differs from the installed version.
            Some(latest) if !latest.is_empty() && latest != self.version => {
                format!("{shown} -> {latest}")
            }
            _ => shown,
        }
    }

    /// Use the localized first-run message until a check or download records a date.
    pub fn date_display(&self) -> String {
        self.date_display_in(bangumi_core::i18n::locale())
    }

    /// [`Self::date_display`] against an explicit catalog.
    pub fn date_display_in(&self, locale: Locale) -> String {
        match self.last_update.as_deref().filter(|v| !v.is_empty()) {
            // The record is written as `yyyy-MM-dd` (`data_repo`'s `now_iso`);
            // a longer timestamp still shows its date part only.
            Some(date) => date.get(..10).unwrap_or(date).to_string(),
            None => bangumi_core::i18n::text_in(locale, "settings.data.neverUpdated"),
        }
    }

    /// Whether the 「数据版本」 card should carry the download hint: no
    /// dataset is on disk yet (the 「无数据」 state). It disappears as soon
    /// as the dataset is downloaded and `has_data` turns true.
    pub fn needs_download_hint(&self) -> bool {
        !self.has_data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exercise both catalogs without hard-coding their wording.
    #[test]
    fn distinguishes_an_absent_dataset_from_an_unversioned_one() {
        crate::catalog::register();
        // An absent dataset and an unversioned dataset have distinct labels.
        let none = DataVersion::default();
        let unknown = DataVersion {
            has_data: true,
            ..DataVersion::default()
        };
        for locale in Locale::ALL {
            assert_eq!(
                none.display_in(locale),
                bangumi_core::i18n::text_in(locale, "settings.data.versionNone"),
                "no data in {}",
                locale.tag()
            );
            assert_eq!(
                unknown.display_in(locale),
                bangumi_core::i18n::text_in(locale, "settings.data.versionUnknown"),
                "data without a record in {}",
                locale.tag()
            );
        }
    }

    #[test]
    fn a_record_shows_verbatim() {
        crate::catalog::register();
        let v = DataVersion {
            version: "20240101".into(),
            has_data: true,
            ..DataVersion::default()
        };
        for locale in Locale::ALL {
            assert_eq!(v.display_in(locale), "20240101");
        }
    }

    #[test]
    fn a_pending_download_appends_the_marker() {
        crate::catalog::register();
        let v = DataVersion {
            version: "20240101".into(),
            has_data: true,
            latest: Some("20240202".into()),
            ..DataVersion::default()
        };
        assert_eq!(v.display_in(Locale::ZhCn), "20240101 -> 20240202");
        let up_to_date = DataVersion {
            latest: Some("20240101".into()),
            ..v.clone()
        };
        assert_eq!(up_to_date.display_in(Locale::ZhCn), "20240101");
        let empty = DataVersion {
            latest: Some(String::new()),
            ..v.clone()
        };
        assert_eq!(empty.display_in(Locale::ZhCn), "20240101");
    }

    /// Display the recorded date verbatim after the first update.
    #[test]
    fn the_update_date_shows_or_says_never() {
        crate::catalog::register();
        let v = DataVersion {
            last_update: Some("2024-01-01".into()),
            ..DataVersion::default()
        };
        for locale in Locale::ALL {
            assert_eq!(v.date_display_in(locale), "2024-01-01");
            // A longer timestamp still shows its date part only.
            let timed = DataVersion {
                last_update: Some("2024-01-01T12:34:56+08:00".into()),
                ..DataVersion::default()
            };
            assert_eq!(timed.date_display_in(locale), "2024-01-01");
            // The empty record reads as 「从未更新」.
            assert_eq!(
                DataVersion::default().date_display_in(locale),
                bangumi_core::i18n::text_in(locale, "settings.data.neverUpdated"),
                "no update record in {}",
                locale.tag()
            );
        }
    }

    #[test]
    fn the_download_hint_is_only_for_a_missing_dataset() {
        // No dataset on disk: the 数据版本 card explains how to get it.
        assert!(DataVersion::default().needs_download_hint());
        // A dataset present — recorded version or not — hides the hint.
        assert!(
            !DataVersion {
                has_data: true,
                ..DataVersion::default()
            }
            .needs_download_hint()
        );
        // A stale version record without the file still needs the download.
        let stale = DataVersion {
            version: "20240101".into(),
            ..DataVersion::default()
        };
        assert!(stale.needs_download_hint());
    }
}
