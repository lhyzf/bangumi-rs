//! REST and OAuth models follow the wire field names. Deserialization tolerates unknown
//! fields and uses empty values for nullable text.

use serde::{Deserialize, Serialize};
use std::fmt;

// ---------------------------------------------------------------------------
// Enumerations
// ---------------------------------------------------------------------------

/// Subject (work) category. The numeric values are the API's `type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SubjectType {
    Book = 1,
    Anime = 2,
    Music = 3,
    Game = 4,
    Real = 6,
}

impl SubjectType {
    pub fn from_value(v: i64) -> Option<Self> {
        match v {
            1 => Some(Self::Book),
            2 => Some(Self::Anime),
            3 => Some(Self::Music),
            4 => Some(Self::Game),
            6 => Some(Self::Real),
            _ => None,
        }
    }

    /// The API path / query value: `book`, `anime`, `music`, `game`, `real`.
    pub fn api_value(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::Anime => "anime",
            Self::Music => "music",
            Self::Game => "game",
            Self::Real => "real",
        }
    }

    /// Display name used across the interface: 书籍/动画/音乐/游戏/三次元.
    pub fn desc(self) -> &'static str {
        match self {
            Self::Book => "书籍",
            Self::Anime => "动画",
            Self::Music => "音乐",
            Self::Game => "游戏",
            Self::Real => "三次元",
        }
    }

    pub const ALL: [SubjectType; 5] =
        [Self::Anime, Self::Book, Self::Music, Self::Game, Self::Real];
}

/// User collection status of a subject. Serialized as its numeric id so the
/// cache round-trips (`"Do"` would not parse back).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CollectionStatusType {
    Wish = 1,
    Collect = 2,
    Do = 3,
    OnHold = 4,
    Dropped = 5,
}

impl CollectionStatusType {
    pub fn from_value(v: i64) -> Option<Self> {
        match v {
            1 => Some(Self::Wish),
            2 => Some(Self::Collect),
            3 => Some(Self::Do),
            4 => Some(Self::OnHold),
            5 => Some(Self::Dropped),
            _ => None,
        }
    }

    pub fn from_api_value(v: &str) -> Option<Self> {
        match v {
            "wish" => Some(Self::Wish),
            "collect" => Some(Self::Collect),
            "do" => Some(Self::Do),
            "on_hold" => Some(Self::OnHold),
            "dropped" => Some(Self::Dropped),
            _ => None,
        }
    }

    pub fn api_value(self) -> &'static str {
        match self {
            Self::Wish => "wish",
            Self::Collect => "collect",
            Self::Do => "do",
            Self::OnHold => "on_hold",
            Self::Dropped => "dropped",
        }
    }

    /// Display name with the verb adapted to the subject category, e.g.
    /// 想看/看过/在看 for anime but 想读/读过/在读 for books.
    pub fn desc(self, subject: SubjectType) -> String {
        let verb = match subject {
            SubjectType::Book => "读",
            SubjectType::Music => "听",
            SubjectType::Game => "玩",
            _ => "看",
        };
        match self {
            Self::Wish => format!("想{verb}"),
            Self::Collect => format!("{verb}过"),
            Self::Do => format!("在{verb}"),
            Self::OnHold => "搁置".to_string(),
            Self::Dropped => "抛弃".to_string(),
        }
    }

    /// Generic display name (想看/看过/在看/搁置/抛弃) used for group captions.
    pub fn name_display(self) -> String {
        self.desc(SubjectType::Anime)
    }

    pub const ALL: [CollectionStatusType; 5] = [
        Self::Wish,
        Self::Collect,
        Self::Do,
        Self::OnHold,
        Self::Dropped,
    ];
}

/// Episode (chapter) type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum EpisodeType {
    Main = 0,
    Special = 1,
    Op = 2,
    Ed = 3,
    PreviewPromo = 4,
    Mad = 5,
    Other = 6,
}

impl Default for EpisodeType {
    fn default() -> Self {
        Self::Main
    }
}

impl EpisodeType {
    pub fn from_value(v: i64) -> Self {
        match v {
            1 => Self::Special,
            2 => Self::Op,
            3 => Self::Ed,
            4 => Self::PreviewPromo,
            5 => Self::Mad,
            6 => Self::Other,
            _ => Self::Main,
        }
    }

    /// Group caption, e.g. 本篇 / 特别篇 / OP / ED / 预告/宣传/广告 / MAD / 其他.
    pub fn desc(self) -> &'static str {
        match self {
            Self::Main => "本篇",
            Self::Special => "特别篇",
            Self::Op => "OP",
            Self::Ed => "ED",
            Self::PreviewPromo => "预告/宣传/广告",
            Self::Mad => "MAD",
            Self::Other => "其他",
        }
    }

    pub const ALL: [EpisodeType; 7] = [
        Self::Main,
        Self::Special,
        Self::Op,
        Self::Ed,
        Self::PreviewPromo,
        Self::Mad,
        Self::Other,
    ];
}

/// User's watch status of a single episode. Serialized as its numeric id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EpStatusType {
    Queue = 1,
    Watched = 2,
    Drop = 3,
    Remove = 4,
}

impl Default for EpStatusType {
    fn default() -> Self {
        Self::Remove
    }
}

impl EpStatusType {
    pub fn from_value(v: i64) -> Self {
        match v {
            1 => Self::Queue,
            2 => Self::Watched,
            3 => Self::Drop,
            _ => Self::Remove,
        }
    }

    pub fn cn_name(self) -> &'static str {
        match self {
            Self::Watched => "看过",
            Self::Queue => "想看",
            Self::Drop => "抛弃",
            Self::Remove => "撤销",
        }
    }

    pub fn css_name(self) -> &'static str {
        match self {
            Self::Watched => "Watched",
            Self::Queue => "Queue",
            Self::Drop => "Drop",
            Self::Remove => "Remove",
        }
    }

    pub fn url_name(self) -> &'static str {
        match self {
            Self::Watched => "watched",
            Self::Queue => "queue",
            Self::Drop => "drop",
            Self::Remove => "remove",
        }
    }

    pub fn from_url_name(v: &str) -> Self {
        match v {
            "watched" => Self::Watched,
            "queue" => Self::Queue,
            "drop" => Self::Drop,
            _ => Self::Remove,
        }
    }
}

// ---------------------------------------------------------------------------
// Images / users
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Images {
    #[serde(default, deserialize_with = "de_null_default")]
    pub large: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub common: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub medium: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub small: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub grid: String,
}

impl Images {
    pub fn normalize_https(&mut self) {
        for img in [
            &mut self.large,
            &mut self.common,
            &mut self.medium,
            &mut self.small,
            &mut self.grid,
        ] {
            *img = crate::html::to_https(img);
        }
    }

    /// The best usable image URL, falling back through the sizes.
    pub fn best(&self) -> String {
        for img in [
            &self.common,
            &self.medium,
            &self.large,
            &self.small,
            &self.grid,
        ] {
            if !img.is_empty() {
                return img.clone();
            }
        }
        String::new()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct User {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub username: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub nickname: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub avatar: Images,
    #[serde(default, deserialize_with = "de_null_default")]
    pub sign: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub usergroup: i64,
}

impl User {
    pub fn normalize(&mut self) {
        self.nickname = crate::html::decode(&self.nickname);
        self.username = crate::html::decode(&self.username);
        self.avatar.normalize_https();
    }
}

// ---------------------------------------------------------------------------
// Subjects
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubjectCollectionCounts {
    #[serde(default, deserialize_with = "de_null_default")]
    pub wish: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub collect: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub doing: i64,
    #[serde(default, rename = "on_hold", deserialize_with = "de_null_default")]
    pub on_hold: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub dropped: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RatingCount {
    #[serde(default, rename = "10", deserialize_with = "de_null_default")]
    pub s10: i64,
    #[serde(default, rename = "9", deserialize_with = "de_null_default")]
    pub s9: i64,
    #[serde(default, rename = "8", deserialize_with = "de_null_default")]
    pub s8: i64,
    #[serde(default, rename = "7", deserialize_with = "de_null_default")]
    pub s7: i64,
    #[serde(default, rename = "6", deserialize_with = "de_null_default")]
    pub s6: i64,
    #[serde(default, rename = "5", deserialize_with = "de_null_default")]
    pub s5: i64,
    #[serde(default, rename = "4", deserialize_with = "de_null_default")]
    pub s4: i64,
    #[serde(default, rename = "3", deserialize_with = "de_null_default")]
    pub s3: i64,
    #[serde(default, rename = "2", deserialize_with = "de_null_default")]
    pub s2: i64,
    #[serde(default, rename = "1", deserialize_with = "de_null_default")]
    pub s1: i64,
}

impl RatingCount {
    /// Counts ordered from 10 to 1 points.
    pub fn descending(&self) -> [(i64, i64); 10] {
        [
            (10, self.s10),
            (9, self.s9),
            (8, self.s8),
            (7, self.s7),
            (6, self.s6),
            (5, self.s5),
            (4, self.s4),
            (3, self.s3),
            (2, self.s2),
            (1, self.s1),
        ]
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    #[serde(default, deserialize_with = "de_null_default")]
    pub total: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub count: RatingCount,
    #[serde(default, deserialize_with = "de_null_default")]
    pub score: f64,
}

/// Fields shared by every subject variant.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubjectBase {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url: String,
    #[serde(default, rename = "type", deserialize_with = "de_null_default")]
    pub kind: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name_cn: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub summary: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub air_date: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub air_weekday: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub images: Images,
}

impl SubjectBase {
    pub fn subject_type(&self) -> SubjectType {
        SubjectType::from_value(self.kind).unwrap_or(SubjectType::Anime)
    }

    /// Chinese display name falling back to the original name.
    pub fn display_name(&self) -> String {
        if !self.name_cn.is_empty() {
            self.name_cn.clone()
        } else {
            self.name.clone()
        }
    }

    /// "星期一" … "星期日"; empty for unknown values.
    pub fn air_weekday_cn(&self) -> String {
        match self.air_weekday {
            1 => "星期一".to_string(),
            2 => "星期二".to_string(),
            3 => "星期三".to_string(),
            4 => "星期四".to_string(),
            5 => "星期五".to_string(),
            6 => "星期六".to_string(),
            7 => "星期日".to_string(),
            _ => String::new(),
        }
    }

    pub fn normalize(&mut self) {
        self.name = crate::html::decode(&self.name);
        self.name_cn = crate::html::decode(&self.name_cn);
        self.summary = crate::html::decode(&self.summary);
        self.images.normalize_https();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url: String,
    #[serde(default, rename = "type", deserialize_with = "de_null_default")]
    pub kind: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub sort: f64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name_cn: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub duration: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub airdate: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub comment: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub desc: String,
    /// `Air`, `Today` or `NA`.
    #[serde(default, deserialize_with = "de_null_default")]
    pub status: String,
}

impl Default for SubjectType {
    fn default() -> Self {
        Self::Anime
    }
}

impl Episode {
    pub fn is_main(&self) -> bool {
        self.episode_type() == EpisodeType::Main
    }

    pub fn episode_type(&self) -> EpisodeType {
        EpisodeType::from_value(self.kind)
    }

    pub fn is_aired(&self) -> bool {
        matches!(self.status.as_str(), "Air" | "Today")
    }

    pub fn is_today(&self) -> bool {
        self.status == "Today"
    }

    /// Chinese title falling back to the original.
    pub fn display_name(&self) -> String {
        if !self.name_cn.is_empty() {
            self.name_cn.clone()
        } else {
            self.name.clone()
        }
    }

    pub fn normalize(&mut self) {
        self.name = crate::html::decode(&self.name);
        self.name_cn = crate::html::decode(&self.name_cn);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubjectLarge {
    #[serde(flatten)]
    pub base: SubjectBase,
    #[serde(default, deserialize_with = "de_null_default")]
    pub eps_count: Option<i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub vols_count: Option<i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub rank: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub rating: Rating,
    #[serde(default, deserialize_with = "de_null_default")]
    pub collection: SubjectCollectionCounts,
    /// `null` means the episode list is unknown (shows 无章节); `[]` is a
    /// work without episodes.
    #[serde(default, deserialize_with = "de_null_default")]
    pub eps: Option<Vec<Episode>>,
    #[serde(default, rename = "crt", deserialize_with = "de_null_default")]
    pub characters: Vec<Character>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub staff: Vec<Person>,
    #[serde(default, rename = "topic", deserialize_with = "de_null_default")]
    pub topics: Vec<Topic>,
    #[serde(default, rename = "blog", deserialize_with = "de_null_default")]
    pub blogs: Vec<Blog>,
}

impl Default for SubjectLarge {
    fn default() -> Self {
        Self {
            base: SubjectBase::default(),
            eps_count: None,
            vols_count: None,
            rank: 0,
            rating: Rating::default(),
            collection: SubjectCollectionCounts::default(),
            eps: None,
            characters: Vec::new(),
            staff: Vec::new(),
            topics: Vec::new(),
            blogs: Vec::new(),
        }
    }
}

impl SubjectLarge {
    /// Normalize decoded names, HTTPS links and episode ordering after a fetch.
    pub fn normalize(&mut self) {
        self.base.normalize();
        if let Some(eps) = &mut self.eps {
            for ep in eps.iter_mut() {
                ep.normalize();
            }
            // Main episodes first by type, then ascending sort number.
            eps.sort_by(|a, b| {
                a.kind.cmp(&b.kind).then(
                    a.sort
                        .partial_cmp(&b.sort)
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
            });
        }
        for c in &mut self.characters {
            c.normalize();
        }
        for p in &mut self.staff {
            p.normalize();
        }
        for t in &mut self.topics {
            t.normalize();
        }
        for b in &mut self.blogs {
            b.normalize();
        }
    }

    /// Number of "main" episodes (本篇).
    pub fn main_eps_count(&self) -> i64 {
        self.eps
            .as_ref()
            .map(|eps| {
                eps.iter()
                    .filter(|e| e.episode_type() == EpisodeType::Main)
                    .count() as i64
            })
            .unwrap_or(-1)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubjectForWatching {
    #[serde(flatten)]
    pub base: SubjectBase,
    #[serde(default, deserialize_with = "de_null_default")]
    pub eps_count: Option<i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub vols_count: Option<i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub collection: SubjectCollectionCounts,
}

impl SubjectForWatching {
    pub fn normalize(&mut self) {
        self.base.normalize();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubjectForCalendar {
    #[serde(flatten)]
    pub base: SubjectBase,
    #[serde(default, deserialize_with = "de_null_default")]
    pub rank: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub rating: Rating,
    #[serde(default, deserialize_with = "de_null_default")]
    pub collection: SubjectCollectionCounts,
    /// Filled from the user's collection after fetching; never sent by the API.
    #[serde(default, deserialize_with = "de_null_default")]
    pub status: Option<CollectionStatusType>,
}

impl SubjectForCalendar {
    pub fn normalize(&mut self) {
        self.base.normalize();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubjectForSearch {
    #[serde(flatten)]
    pub base: SubjectBase,
    #[serde(default, deserialize_with = "de_null_default")]
    pub status: Option<CollectionStatusType>,
}

impl SubjectForSearch {
    pub fn normalize(&mut self) {
        self.base.normalize();
    }
}

// ---------------------------------------------------------------------------
// Collections
// ---------------------------------------------------------------------------

/// `subject_id` + `subject` pair used by collection lists.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubjectBaseE {
    #[serde(default, deserialize_with = "de_null_default")]
    pub subject_id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub subject: SubjectBase,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CollectionStatus {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, rename = "type", deserialize_with = "de_null_default")]
    pub api_type: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name: String,
}

impl CollectionStatus {
    pub fn status_type(&self) -> Option<CollectionStatusType> {
        CollectionStatusType::from_value(self.id)
            .or_else(|| CollectionStatusType::from_api_value(&self.api_type))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CollectionGroup {
    #[serde(default, deserialize_with = "de_null_default")]
    pub status: CollectionStatus,
    #[serde(default, deserialize_with = "de_null_default")]
    pub count: i64,
    #[serde(default, rename = "list", deserialize_with = "de_null_default")]
    pub items: Vec<SubjectBaseE>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CollectionE {
    #[serde(default, rename = "type", deserialize_with = "de_null_default")]
    pub kind: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name_cn: String,
    #[serde(default, rename = "collects", deserialize_with = "de_null_default")]
    pub groups: Vec<CollectionGroup>,
}

impl CollectionE {
    pub fn normalize(&mut self) {
        for g in &mut self.groups {
            for item in &mut g.items {
                item.subject.normalize();
            }
        }
    }
}

/// The user's own collection entry for one subject.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CollectionStatusE {
    #[serde(default, deserialize_with = "de_null_default")]
    pub status: CollectionStatus,
    #[serde(default, deserialize_with = "de_null_default")]
    pub rating: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub comment: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub tag: Vec<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub ep_status: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub vol_status: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub lasttouch: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub private: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub user: User,
}

// ---------------------------------------------------------------------------
// Watching / progress
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Watching {
    #[serde(default, deserialize_with = "de_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub subject_id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub ep_status: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub vol_status: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub lasttouch: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub subject: SubjectForWatching,
}

impl Watching {
    pub fn normalize(&mut self) {
        self.name = crate::html::decode(&self.name);
        self.subject.normalize();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EpStatus {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: EpStatusType,
    #[serde(default, deserialize_with = "de_null_default")]
    pub css_name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url_name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub cn_name: String,
}

impl EpStatusType {
    pub fn to_ep_status(self) -> EpStatus {
        EpStatus {
            id: self,
            css_name: self.css_name().to_string(),
            url_name: self.url_name().to_string(),
            cn_name: self.cn_name().to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EpStatusE {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub status: EpStatus,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    #[serde(default, deserialize_with = "de_null_default")]
    pub subject_id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub eps: Vec<EpStatusE>,
}

// ---------------------------------------------------------------------------
// Calendar
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Weekday {
    #[serde(default, deserialize_with = "de_null_default")]
    pub en: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub cn: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub ja: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Calendar {
    #[serde(default, deserialize_with = "de_null_default")]
    pub weekday: Weekday,
    #[serde(default, deserialize_with = "de_null_default")]
    pub items: Vec<SubjectForCalendar>,
}

impl Calendar {
    pub fn normalize(&mut self) {
        for item in &mut self.items {
            item.normalize();
        }
    }
}

// ---------------------------------------------------------------------------
// Mono (characters / staff)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MonoBase {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub images: Images,
}

impl MonoBase {
    pub fn normalize(&mut self) {
        self.name = crate::html::decode(&self.name);
        self.images.normalize_https();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Character {
    #[serde(flatten)]
    pub base: MonoBase,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name_cn: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub comment: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub collects: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub actors: Vec<MonoBase>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub role_name: String,
}

impl Character {
    pub fn normalize(&mut self) {
        self.base.normalize();
        self.name_cn = crate::html::decode(&self.name_cn);
        for a in &mut self.actors {
            a.normalize();
        }
    }

    /// "CV：A、B"
    pub fn actors_desc(&self) -> String {
        let names: Vec<&str> = self.actors.iter().map(|a| a.name.as_str()).collect();
        if names.is_empty() {
            return self.role_name.clone();
        }
        format!("CV：{}", names.join("、"))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    #[serde(flatten)]
    pub base: MonoBase,
    #[serde(default, deserialize_with = "de_null_default")]
    pub name_cn: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub comment: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub collects: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub role_name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub jobs: Vec<String>,
}

impl Person {
    pub fn normalize(&mut self) {
        self.base.normalize();
        self.name_cn = crate::html::decode(&self.name_cn);
    }

    /// "A、B" job list.
    pub fn jobs_desc(&self) -> String {
        self.jobs.join("、")
    }
}

// ---------------------------------------------------------------------------
// Topics / blogs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub main_id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub timestamp: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub lastpost: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub replies: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub user: User,
}

impl Topic {
    pub fn normalize(&mut self) {
        self.title = crate::html::decode(&self.title);
        self.user.normalize();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Blog {
    #[serde(default, deserialize_with = "de_null_default")]
    pub id: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub summary: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub image: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub replies: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub timestamp: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub dateline: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub user: User,
}

impl Blog {
    pub fn normalize(&mut self) {
        self.title = crate::html::decode(&self.title);
        let mut summary = crate::html::decode(&self.summary);
        // Compress runs of newlines and trim surrounding whitespace.
        while summary.contains("\r\n\r\n") {
            summary = summary.replace("\r\n\r\n", "\r\n");
        }
        self.summary = summary.trim().to_string();
        self.image = crate::html::to_https(&self.image);
        self.user.normalize();
    }
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    #[serde(default, rename = "results", deserialize_with = "de_null_default")]
    pub result_count: i64,
    #[serde(default, rename = "list", deserialize_with = "de_null_default")]
    pub results: Vec<SubjectForSearch>,
}

impl SearchResult {
    pub fn normalize(&mut self) {
        for r in &mut self.results {
            r.normalize();
        }
    }
}

// ---------------------------------------------------------------------------
// OAuth
// ---------------------------------------------------------------------------

/// Response of `POST /oauth/access_token` and `POST /oauth/token_status`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AccessToken {
    #[serde(default, deserialize_with = "de_null_default")]
    pub access_token: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub expires_in: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub expires: i64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub token_type: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub scope: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub refresh_token: String,
    /// The API accepts both a number and a string here.
    #[serde(default, deserialize_with = "de_flexible_i64")]
    pub user_id: i64,
}

/// Accepts `null` for any field whose type has a sensible default: the live
/// API returns nulls (e.g. `"images": null`) where the models expect objects.
pub(crate) fn de_null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn de_flexible_i64<'de, D>(d: D) -> Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::{self, Visitor};
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = i64;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an integer or a numeric string")
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<i64, E> {
            Ok(v)
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<i64, E> {
            Ok(v as i64)
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<i64, E> {
            v.trim().parse().map_err(E::custom)
        }
    }
    d.deserialize_any(V)
}

impl AccessToken {
    pub fn is_expired_at(&self, now_js: i64) -> bool {
        self.expires < now_js + 24 * 3600
    }
}

// ---------------------------------------------------------------------------
// Tolerant deserializers: the API mixes numeric ids, "type" strings and
// nested objects (`{"id": 3, "type": "do"}`) for the same concepts.
// ---------------------------------------------------------------------------

use serde::de::{self, MapAccess, Visitor};

impl Serialize for CollectionStatusType {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(*self as i64)
    }
}

impl<'de> Deserialize<'de> for CollectionStatusType {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = CollectionStatusType;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a collection status id, name or object")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                CollectionStatusType::from_value(v).ok_or_else(|| E::custom("unknown status"))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                self.visit_i64(v as i64)
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                CollectionStatusType::from_api_value(v)
                    .or_else(|| CollectionStatusType::from_value(v.parse().unwrap_or(0)))
                    .or_else(|| match v {
                        "Wish" => Some(CollectionStatusType::Wish),
                        "Collect" => Some(CollectionStatusType::Collect),
                        "Do" => Some(CollectionStatusType::Do),
                        "OnHold" => Some(CollectionStatusType::OnHold),
                        "Dropped" => Some(CollectionStatusType::Dropped),
                        _ => None,
                    })
                    .ok_or_else(|| E::custom("unknown status"))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut id: Option<i64> = None;
                let mut api_type: Option<String> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "id" => id = Some(map.next_value()?),
                        "type" => api_type = map.next_value().ok(),
                        _ => {
                            let _ = map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }
                api_type
                    .as_deref()
                    .and_then(CollectionStatusType::from_api_value)
                    .or_else(|| id.and_then(CollectionStatusType::from_value))
                    .ok_or_else(|| de::Error::custom("unknown status object"))
            }
        }
        d.deserialize_any(V)
    }
}

impl Serialize for EpStatusType {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(*self as i64)
    }
}

impl<'de> Deserialize<'de> for EpStatusType {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = EpStatusType;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an episode status id, name or object")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(EpStatusType::from_value(v))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(EpStatusType::from_value(v as i64))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(match v {
                    "watched" | "Watched" => EpStatusType::Watched,
                    "queue" | "Queue" => EpStatusType::Queue,
                    "drop" | "Drop" => EpStatusType::Drop,
                    _ => EpStatusType::from_value(v.parse().unwrap_or(0)),
                })
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut id: Option<i64> = None;
                let mut url_name: Option<String> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "id" => id = map.next_value().ok(),
                        "url_name" => url_name = map.next_value().ok(),
                        _ => {
                            let _ = map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }
                if let Some(name) = url_name {
                    return Ok(EpStatusType::from_url_name(&name));
                }
                Ok(id
                    .map(EpStatusType::from_value)
                    .unwrap_or(EpStatusType::Remove))
            }
        }
        d.deserialize_any(V)
    }
}

#[cfg(test)]
mod tolerant_tests {
    use super::*;

    #[test]
    fn reads_status_in_every_shape() {
        let a: CollectionStatusType = serde_json::from_str("3").unwrap();
        assert_eq!(a, CollectionStatusType::Do);
        let b: CollectionStatusType = serde_json::from_str("\"wish\"").unwrap();
        assert_eq!(b, CollectionStatusType::Wish);
        let c: CollectionStatusType =
            serde_json::from_str("{\"id\": 5, \"type\": \"dropped\", \"name\": \"抛弃\"}").unwrap();
        assert_eq!(c, CollectionStatusType::Dropped);
    }

    #[test]
    fn reads_ep_status_in_every_shape() {
        assert_eq!(
            serde_json::from_str::<EpStatusType>("2").unwrap(),
            EpStatusType::Watched
        );
        assert_eq!(
            serde_json::from_str::<EpStatusType>(r#""drop""#).unwrap(),
            EpStatusType::Drop
        );
        assert_eq!(
            serde_json::from_str::<EpStatusType>(r#"{"id": 1, "cn_name": "想看"}"#).unwrap(),
            EpStatusType::Queue
        );
    }
}
