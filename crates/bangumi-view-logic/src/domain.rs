//! Map domain values to `domain.*` keys so the UI can switch languages
//! without changing the display helpers in the shared API models.
//! [`label`] resolves the key at draw time. Literal keys let the catalog
//! tests check both languages independently of the wording.

use bangumi_core::models::{CollectionStatusType, EpStatusType, EpisodeType, SubjectType};

/// The catalog text for `key` in the current language (missing keys show the
/// key itself; lookups never panic).
pub fn label(key: &str) -> String {
    bangumi_core::i18n::text(key)
}

/// Subject category (models `SubjectType::desc`): 书籍/动画/音乐/游戏/三次元.
pub fn subject_type_key(kind: SubjectType) -> &'static str {
    match kind {
        SubjectType::Book => "domain.subjectType.book",
        SubjectType::Anime => "domain.subjectType.anime",
        SubjectType::Music => "domain.subjectType.music",
        SubjectType::Game => "domain.subjectType.game",
        SubjectType::Real => "domain.subjectType.real",
    }
}

/// The "all" tab of the category filters (not a subject type of its own).
pub const SUBJECT_TYPE_ALL: &str = "domain.subjectType.all";

/// Collection status (models `CollectionStatusType::desc`), with the verb
/// adapted to the subject category: 想看/想读/想听/想玩, 搁置, 抛弃.
pub fn collection_status_key(status: CollectionStatusType, kind: SubjectType) -> &'static str {
    use CollectionStatusType::*;
    use SubjectType::*;
    match (status, kind) {
        (Wish, Book) => "domain.collectionType.wish.read",
        (Wish, Music) => "domain.collectionType.wish.listen",
        (Wish, Game) => "domain.collectionType.wish.play",
        (Wish, _) => "domain.collectionType.wish.watch",
        (Collect, Book) => "domain.collectionType.collect.read",
        (Collect, Music) => "domain.collectionType.collect.listen",
        (Collect, Game) => "domain.collectionType.collect.play",
        (Collect, _) => "domain.collectionType.collect.watch",
        (Do, Book) => "domain.collectionType.do.read",
        (Do, Music) => "domain.collectionType.do.listen",
        (Do, Game) => "domain.collectionType.do.play",
        (Do, _) => "domain.collectionType.do.watch",
        (OnHold, _) => "domain.collectionType.onHold",
        (Dropped, _) => "domain.collectionType.dropped",
    }
}

/// Episode watch status (models `EpStatusType::cn_name`).
pub fn ep_status_key(status: EpStatusType) -> &'static str {
    match status {
        EpStatusType::Queue => "domain.epStatus.queue",
        EpStatusType::Watched => "domain.epStatus.watched",
        EpStatusType::Drop => "domain.epStatus.drop",
        EpStatusType::Remove => "domain.epStatus.remove",
    }
}

/// Episode group caption (models `EpisodeType::desc`).
pub fn ep_type_key(kind: EpisodeType) -> &'static str {
    match kind {
        EpisodeType::Main => "domain.epType.main",
        EpisodeType::Special => "domain.epType.special",
        EpisodeType::Op => "domain.epType.op",
        EpisodeType::Ed => "domain.epType.ed",
        EpisodeType::PreviewPromo => "domain.epType.previewPromo",
        EpisodeType::Mad => "domain.epType.mad",
        EpisodeType::Other => "domain.epType.other",
    }
}

/// Weekday name from the 1..=7 id (Monday = 1; models `air_weekday_cn`).
/// Unknown ids map to no key, like the model's empty string.
pub fn weekday_key(id: i64) -> &'static str {
    match id {
        1 => "domain.weekday.1",
        2 => "domain.weekday.2",
        3 => "domain.weekday.3",
        4 => "domain.weekday.4",
        5 => "domain.weekday.5",
        6 => "domain.weekday.6",
        7 => "domain.weekday.7",
        _ => "",
    }
}

/// Rating descriptions cover integer grades 1 through 10.
pub fn rating_key(grade: i64) -> &'static str {
    match grade {
        1 => "domain.rating.1",
        2 => "domain.rating.2",
        3 => "domain.rating.3",
        4 => "domain.rating.4",
        5 => "domain.rating.5",
        6 => "domain.rating.6",
        7 => "domain.rating.7",
        8 => "domain.rating.8",
        9 => "domain.rating.9",
        10 => "domain.rating.10",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangumi_core::i18n::{Locale, text_in};

    /// Every key the mapping returns resolves in every catalog: the layer is
    /// written as literals, so this is its key-existence gate. Structure
    /// only — never what the text says (Argus `i18n.md:116`). (The two
    /// verb-less statuses share one key across subject categories by
    /// design, like the model's display strings.)
    #[test]
    fn every_mapping_key_resolves_in_both_catalogs() {
        crate::catalog::register();
        let check = |key: &str| {
            if key.is_empty() {
                return;
            }
            for locale in Locale::ALL {
                assert_ne!(text_in(locale, key), key, "{key} in {}", locale.tag());
            }
        };
        check(SUBJECT_TYPE_ALL);
        for kind in SubjectType::ALL {
            check(subject_type_key(kind));
            for status in CollectionStatusType::ALL {
                check(collection_status_key(status, kind));
            }
        }
        for status in [
            EpStatusType::Queue,
            EpStatusType::Watched,
            EpStatusType::Drop,
            EpStatusType::Remove,
        ] {
            check(ep_status_key(status));
        }
        for kind in EpisodeType::ALL {
            check(ep_type_key(kind));
        }
        for id in 1..=7 {
            check(weekday_key(id));
        }
        for grade in 1..=10 {
            check(rating_key(grade));
        }
    }

    /// The coverage shape: one key per value, nothing outside the value
    /// ranges (the same structural contract the replaced display strings had).
    #[test]
    fn the_mapping_covers_each_value_exactly() {
        assert_eq!(weekday_key(0), "");
        assert_eq!(weekday_key(8), "");
        assert_eq!(rating_key(0), "");
        assert_eq!(rating_key(11), "");
        let mut grades = std::collections::BTreeSet::new();
        for grade in 1..=10 {
            grades.insert(rating_key(grade));
        }
        assert_eq!(grades.len(), 10);
    }
}
