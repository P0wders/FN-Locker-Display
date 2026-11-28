//! Locker data: items, rarity tables, the derived index, filters and sorting,
//! plus the small settings file the app remembers between runs.

use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Deserialize, Clone, Default)]
pub struct Images {
    pub icon: Option<String>,
    #[serde(rename = "smallIcon")]
    pub small_icon: Option<String>,
    #[serde(default)]
    pub featured: Option<String>,
}

#[derive(Deserialize, Clone)]
pub struct Item {
    #[serde(default)]
    pub template_id: String,
    #[serde(rename = "type")]
    pub typ: String,
    pub name: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub added: Option<String>,
    #[serde(default)]
    pub season: String,
    #[serde(default)]
    pub season_num: Option<i64>,
    #[serde(default)]
    pub images: Images,
}

impl Item {
    pub fn small_url(&self) -> Option<&str> {
        self.images.small_icon.as_deref().or(self.images.icon.as_deref())
    }
    pub fn big_url(&self) -> Option<&str> {
        self.images
            .icon
            .as_deref()
            .or(self.images.featured.as_deref())
            .or(self.images.small_icon.as_deref())
    }
    pub fn added_date(&self) -> &str {
        self.added.as_deref().map(|s| &s[..s.len().min(10)]).unwrap_or("")
    }
}

#[derive(Deserialize)]
pub struct Locker {
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub fetched_at: Option<String>,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub items: Vec<Item>,
}

pub fn load_locker(path: &str) -> Result<Locker, String> {
    let s = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "Could not open {path}: {e}\nChoose your locker file, or run this app in the folder that holds cosmetics.json."
        )
    })?;
    serde_json::from_str::<Locker>(&s).map_err(|e| format!("Could not parse {path}: {e}"))
}

// (json key, plural label, singular label)
pub const TYPE_ORDER: &[(&str, &str, &str)] = &[
    ("outfit", "Outfits", "Outfit"),
    ("backpack", "Back Blings", "Back Bling"),
    ("pickaxe", "Pickaxes", "Pickaxe"),
    ("glider", "Gliders", "Glider"),
    ("emote", "Emotes", "Emote"),
    ("contrail", "Contrails", "Contrail"),
    ("wrap", "Wraps", "Wrap"),
    ("loadingscreen", "Loading Screens", "Loading Screen"),
    ("music", "Music", "Music"),
    ("spray", "Sprays", "Spray"),
    ("emoji", "Emoticons", "Emoticon"),
    ("toy", "Toys", "Toy"),
    ("petcarrier", "Pets", "Pet"),
    ("pet", "Pets", "Pet"),
    ("unknown", "Other", "Other"),
];

/// Types shown on the Home page banner and "Recently added" (the ones whose
/// icons read well as large cards).
pub const SHOWCASE_TYPES: &[&str] = &["outfit", "backpack", "pickaxe", "glider", "emote", "wrap"];

pub fn type_singular(key: &str) -> &str {
    TYPE_ORDER
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, _, s)| *s)
        .unwrap_or(key)
}

pub fn type_plural(key: &str) -> &str {
    TYPE_ORDER
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, p, _)| *p)
        .unwrap_or(key)
}

fn type_rank(key: &str) -> usize {
    TYPE_ORDER.iter().position(|(k, _, _)| *k == key).unwrap_or(TYPE_ORDER.len())
}

/// Canonical rarity key: lowercase letters/digits only, with known aliases
/// folded together ("Gaming Legends" → "gaminglegends", "IconSeries" → "icon").
pub fn rarity_key(r: &str) -> String {
    let k: String = r
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    match k.as_str() {
        "icseries" | "iconseries" => "icon".into(),
        "gaming" => "gaminglegends".into(),
        "crewseries" | "fortnitecrew" => "crew".into(),
        "mercedesbenz" => "mercedes".into(),
        "starwarsseries" => "starwars".into(),
        _ => k,
    }
}

pub fn rarity_color(r: &str) -> Color32 {
    let rgb = Color32::from_rgb;
    match rarity_key(r).as_str() {
        // series
        "crew" => rgb(104, 96, 214),
        "gaminglegends" => rgb(124, 58, 190),
        "icon" => rgb(47, 201, 192),
        "dc" => rgb(52, 98, 200),
        "marvel" => rgb(212, 44, 44),
        "starwars" => rgb(40, 54, 96),
        "frozen" => rgb(140, 200, 240),
        "lava" => rgb(226, 112, 40),
        "dark" => rgb(150, 30, 160),
        "shadow" => rgb(70, 70, 78),
        "slurp" => rgb(36, 140, 225),
        "golden" => rgb(200, 150, 50),
        // rarities
        "mythic" => rgb(242, 214, 63),
        "legendary" => rgb(232, 134, 44),
        "epic" => rgb(162, 79, 214),
        "rare" => rgb(58, 142, 230),
        "uncommon" => rgb(105, 187, 30),
        "common" => rgb(150, 155, 160),
        // brands
        "adidas" => rgb(196, 204, 218),
        "alanwalker" => rgb(64, 112, 190),
        "astonmartin" => rgb(24, 128, 104),
        "bmw" => rgb(28, 84, 200),
        "bugatti" => rgb(190, 44, 64),
        "chevrolet" => rgb(214, 172, 76),
        "chrysler" => rgb(32, 52, 104),
        "defender" => rgb(32, 98, 66),
        "dodge" => rgb(212, 88, 88),
        "ferrari" => rgb(240, 84, 52),
        "ford" => rgb(24, 40, 120),
        "hyundai" => rgb(30, 52, 104),
        "jeep" => rgb(116, 144, 84),
        "lamborghini" => rgb(112, 44, 184),
        "maserati" => rgb(30, 56, 108),
        "mercedes" => rgb(30, 30, 36),
        "mclaren" => rgb(170, 62, 30),
        "nissan" => rgb(24, 44, 96),
        "pontiac" => rgb(160, 42, 46),
        "porsche" => rgb(204, 172, 104),
        "puma" => rgb(240, 64, 76),
        "ram" => rgb(204, 56, 52),
        "rivian" => rgb(214, 162, 44),
        "tesla" => rgb(152, 152, 158),
        _ => rgb(120, 125, 132),
    }
}

pub fn rarity_label(r: &str) -> String {
    match rarity_key(r).as_str() {
        "icon" => "Icon Series".into(),
        "dc" => "DC".into(),
        "gaminglegends" => "Gaming Legends".into(),
        "starwars" => "Star Wars".into(),
        "alanwalker" => "Alan Walker".into(),
        "astonmartin" => "Aston Martin".into(),
        "bmw" => "BMW".into(),
        "mclaren" => "McLaren".into(),
        "ram" => "RAM".into(),
        _ => cap_first(r),
    }
}

/// Locker order: series, then rarities, then brand collabs. Every rarity has
/// its own slot, so each always forms one group. (Mythic isn't in the in-game
/// list; it sits just above Legendary.)
const RARITY_ORDER: &[&str] = &[
    // series
    "crew", "gaminglegends", "icon", "dc", "marvel", "starwars", "frozen", "lava", "dark",
    "shadow", "slurp", "golden",
    // rarities
    "mythic", "legendary", "epic", "rare", "uncommon", "common",
    // brands
    "adidas", "alanwalker", "astonmartin", "bmw", "bugatti", "chevrolet", "chrysler",
    "defender", "dodge", "ferrari", "ford", "hyundai", "jeep", "lamborghini", "maserati",
    "mercedes", "mclaren", "nissan", "pontiac", "porsche", "puma", "ram", "rivian", "tesla",
];
const SERIES_END: u8 = 12;
const RARITIES_END: u8 = 18;

pub fn rarity_rank(r: &str) -> u8 {
    let k = rarity_key(r);
    RARITY_ORDER
        .iter()
        .position(|x| *x == k)
        .unwrap_or(RARITY_ORDER.len()) as u8
}

/// "Series", "Rarity" or "Brand" (used to group the rarity filter).
pub fn rarity_group(r: &str) -> &'static str {
    match rarity_rank(r) {
        x if x < SERIES_END => "Series",
        x if x < RARITIES_END => "Rarity",
        _ => "Brand",
    }
}

pub fn is_series(r: &str) -> bool {
    rarity_rank(r) < SERIES_END
}

pub fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

/// "2026-09-03…" → "3 Sep 2026".
pub fn pretty_date(iso: &str) -> String {
    let p: Vec<&str> = iso.get(..10).unwrap_or("").split('-').collect();
    match (p.first(), p.get(1).and_then(|m| m.parse::<usize>().ok()), p.get(2).and_then(|d| d.parse::<u32>().ok())) {
        (Some(y), Some(m), Some(d)) if (1..=12).contains(&m) => {
            format!("{d} {} {y}", &MONTHS[m - 1][..3])
        }
        _ => iso.to_string(),
    }
}

/// "2026-09-03…" → "Sep 03".
pub fn short_date(iso: &str) -> String {
    let p: Vec<&str> = iso.get(..10).unwrap_or("").split('-').collect();
    match (p.get(1).and_then(|m| m.parse::<usize>().ok()), p.get(2)) {
        (Some(m), Some(d)) if (1..=12).contains(&m) => format!("{} {d}", &MONTHS[m - 1][..3]),
        _ => String::new(),
    }
}

/// "Chapter 2 Season 6" → "Ch. 2 S6"; anything else is returned unchanged.
pub fn short_season(s: &str) -> String {
    s.replace("Chapter ", "Ch. ").replace(" Season ", " S")
}

// ---------------------------------------------------------------------------
// Index: everything derived once from the locker
// ---------------------------------------------------------------------------

pub struct SeasonInfo {
    pub num: i64,
    pub name: String,
    pub count: usize,
}

pub struct Index {
    /// (key, plural label, count), in locker order, only types you own.
    pub types: Vec<(&'static str, &'static str, usize)>,
    /// Rarities you own, in locker order.
    pub rarities: Vec<String>,
    pub rarity_counts: BTreeMap<String, usize>,
    /// Seasons you own items from, oldest first.
    pub seasons: Vec<SeasonInfo>,
    /// All items, newest first.
    pub newest: Vec<usize>,
    pub total: usize,
    pub series_items: usize,
    /// Latest year with additions, and how many items were added that year.
    pub latest_year: (String, usize),
    pub latest_added: String,
}

impl Index {
    pub fn build(l: &Locker) -> Self {
        let types = TYPE_ORDER
            .iter()
            .map(|(k, label, _)| (*k, *label, l.items.iter().filter(|i| i.typ == *k).count()))
            .filter(|(_, _, n)| *n > 0)
            .collect();
        let mut rarity_counts = BTreeMap::new();
        for it in &l.items {
            if !it.rarity.is_empty() {
                *rarity_counts.entry(it.rarity.clone()).or_insert(0usize) += 1;
            }
        }
        let mut rarities: Vec<String> = rarity_counts.keys().cloned().collect();
        rarities.sort_by(|a, b| rarity_rank(a).cmp(&rarity_rank(b)).then(a.cmp(b)));

        let mut m: BTreeMap<i64, (String, usize)> = BTreeMap::new();
        for it in &l.items {
            if !it.season.is_empty() {
                let e = m
                    .entry(it.season_num.unwrap_or(i64::MAX))
                    .or_insert_with(|| (it.season.clone(), 0));
                e.1 += 1;
            }
        }
        let seasons = m
            .into_iter()
            .map(|(num, (name, count))| SeasonInfo { num, name, count })
            .collect();

        let mut newest: Vec<usize> = (0..l.items.len()).collect();
        newest.sort_by(|&a, &b| l.items[b].added.cmp(&l.items[a].added));
        let latest_added = newest
            .first()
            .map(|&i| l.items[i].added_date().to_string())
            .unwrap_or_default();
        let year = latest_added.get(..4).unwrap_or("").to_string();
        let in_year = l
            .items
            .iter()
            .filter(|i| !year.is_empty() && i.added_date().starts_with(&year))
            .count();
        Self {
            types,
            rarities,
            rarity_counts,
            seasons,
            newest,
            total: l.total.max(l.items.len()),
            series_items: l.items.iter().filter(|i| is_series(&i.rarity)).count(),
            latest_year: (year, in_year),
            latest_added,
        }
    }

    pub fn peak_season(&self) -> Option<&SeasonInfo> {
        self.seasons.iter().max_by_key(|s| s.count)
    }
}

// ---------------------------------------------------------------------------
// Filters and sorting
// ---------------------------------------------------------------------------

#[derive(PartialEq, Eq, Clone, Copy, Serialize, Deserialize, Hash, Default)]
pub enum Sort {
    #[default]
    Rarity,
    Name,
    Added,
    Season,
    Type,
}

impl Sort {
    pub const ALL: [Sort; 5] = [Sort::Rarity, Sort::Name, Sort::Added, Sort::Season, Sort::Type];
    pub fn label(self) -> &'static str {
        match self {
            Sort::Rarity => "Rarity",
            Sort::Name => "Name",
            Sort::Added => "Date Added",
            Sort::Season => "Season",
            Sort::Type => "Type",
        }
    }
    /// The direction that feels natural when picking this sort.
    pub fn default_descending(self) -> bool {
        matches!(self, Sort::Added)
    }
}

#[derive(Default, Clone, Hash)]
pub struct Filters {
    pub search: String,
    pub regex: bool,
    pub typ: Option<String>,
    pub rarities: BTreeSet<String>,
    pub season: Option<String>,
    pub favorites_only: bool,
}

impl Filters {
    /// Number of filters set in the Filters menu (shown on its button).
    pub fn menu_count(&self) -> usize {
        self.rarities.len() + self.season.is_some() as usize
    }
    pub fn any(&self) -> bool {
        !self.search.is_empty() || self.menu_count() > 0 || self.favorites_only
    }
}

/// Indices of the items matching `f`, sorted. An invalid regex matches nothing
/// (the search box shows it in red).
pub fn filtered(l: &Locker, f: &Filters, sort: Sort, desc: bool, favs: &HashSet<String>) -> Vec<usize> {
    let q = f.search.trim().to_lowercase();
    let re = if f.regex && !q.is_empty() {
        match regex::RegexBuilder::new(f.search.trim()).case_insensitive(true).build() {
            Ok(r) => Some(r),
            Err(_) => return Vec::new(),
        }
    } else {
        None
    };
    let mut v: Vec<usize> = l
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| {
            f.typ.as_deref().map_or(true, |t| it.typ == t)
                && (f.rarities.is_empty() || f.rarities.contains(&it.rarity))
                && f.season.as_deref().map_or(true, |s| it.season == s)
                && (!f.favorites_only || favs.contains(&it.template_id))
                && (q.is_empty()
                    || match &re {
                        Some(re) => re.is_match(&it.name) || re.is_match(&it.template_id),
                        None => {
                            it.name.to_lowercase().contains(&q)
                                || it.template_id.to_lowercase().contains(&q)
                        }
                    })
        })
        .map(|(i, _)| i)
        .collect();
    let items = &l.items;
    let by_name = |a: usize, b: usize| items[a].name.to_lowercase().cmp(&items[b].name.to_lowercase());
    match sort {
        Sort::Type => v.sort_by(|&a, &b| type_rank(&items[a].typ).cmp(&type_rank(&items[b].typ))),
        Sort::Name => v.sort_by(|&a, &b| by_name(a, b)),
        Sort::Rarity => v.sort_by(|&a, &b| {
            rarity_rank(&items[a].rarity)
                .cmp(&rarity_rank(&items[b].rarity))
                .then(items[a].rarity.cmp(&items[b].rarity))
                .then(by_name(a, b))
        }),
        Sort::Added => v.sort_by(|&a, &b| items[a].added.cmp(&items[b].added).then(by_name(a, b))),
        Sort::Season => v.sort_by(|&a, &b| {
            items[a]
                .season_num
                .unwrap_or(i64::MAX)
                .cmp(&items[b].season_num.unwrap_or(i64::MAX))
                .then(by_name(a, b))
        }),
    }
    if desc {
        v.reverse();
    }
    v
}

// ---------------------------------------------------------------------------
// Settings (fnld-settings.json next to cosmetics.json)
// ---------------------------------------------------------------------------

pub const SETTINGS_FILE: &str = "fnld-settings.json";
/// The locker file used unless another one is chosen.
pub const DEFAULT_LOCKER: &str = "cosmetics.json";

/// Where the locker JSON is read from.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum LockerSource {
    /// `cosmetics.json` in the folder the app runs from.
    #[default]
    Default,
    /// A file picked in the file explorer (`Settings::locker_custom`).
    Custom,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub locker_source: LockerSource,
    /// Last file picked with "Browse…"; kept when switching back to Default
    /// so switching to Custom again doesn't need a new pick.
    pub locker_custom: Option<String>,
    pub accent: [u8; 3],
    /// Tile size multiplier for the locker grid (1.0 = 96 × 120 px).
    pub tile_scale: f32,
    pub show_names: bool,
    pub sort: Sort,
    pub descending: bool,
    /// Template IDs of favourite cosmetics.
    pub favorites: Vec<String>,
    pub export_per_image: usize,
    pub export_by_rarity: bool,
    pub export_names: bool,
    pub export_footer: bool,
    pub export_transparent: bool,
    pub export_style: crate::export::IconStyle,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            locker_source: LockerSource::Default,
            locker_custom: None,
            accent: crate::theme::ACCENTS[0].1,
            tile_scale: 1.0,
            show_names: true,
            sort: Sort::Rarity,
            descending: false,
            favorites: Vec::new(),
            export_per_image: 100,
            export_by_rarity: true,
            export_names: true,
            export_footer: true,
            export_transparent: false,
            export_style: crate::export::IconStyle::Default,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(SETTINGS_FILE)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(SETTINGS_FILE, s);
        }
    }

    /// The locker file to read: a path given on the command line wins, then
    /// the picked file (when "Custom" is selected), else `cosmetics.json`.
    pub fn locker_path(&self) -> String {
        locker_path_arg().unwrap_or_else(|| match (self.locker_source, &self.locker_custom) {
            (LockerSource::Custom, Some(p)) => p.clone(),
            _ => DEFAULT_LOCKER.to_string(),
        })
    }
}

/// Locker path given on the command line (first argument that isn't a flag).
pub fn locker_path_arg() -> Option<String> {
    std::env::args().skip(1).find(|a| !a.starts_with("--"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, typ: &str, rarity: &str, added: &str, season: &str, num: i64) -> Item {
        Item {
            template_id: name.to_lowercase().replace(' ', "_"),
            typ: typ.into(),
            name: name.into(),
            rarity: rarity.into(),
            added: Some(added.into()),
            season: season.into(),
            season_num: Some(num),
            images: Images::default(),
        }
    }

    fn locker() -> Locker {
        Locker {
            display_name: "Tester".into(),
            fetched_at: None,
            total: 0,
            items: vec![
                item("Zed", "outfit", "rare", "2021-01-01", "Chapter 2 Season 5", 15),
                item("Alpha", "outfit", "icon", "2024-05-01", "Chapter 5 Season 3", 30),
                item("Midas", "outfit", "legendary", "2020-02-20", "Chapter 2 Season 2", 12),
                item("Pick", "pickaxe", "rare", "2026-09-03", "Chapter 7 Season 4", 40),
                item("Wolverine", "outfit", "marvel", "2020-08-27", "Chapter 2 Season 4", 14),
            ],
        }
    }

    fn names(l: &Locker, v: &[usize]) -> Vec<String> {
        v.iter().map(|&i| l.items[i].name.clone()).collect()
    }

    #[test]
    fn sorts_by_rarity_in_locker_order() {
        let l = locker();
        let v = filtered(&l, &Filters::default(), Sort::Rarity, false, &HashSet::new());
        assert_eq!(names(&l, &v), ["Alpha", "Wolverine", "Midas", "Pick", "Zed"]);
        let v = filtered(&l, &Filters::default(), Sort::Rarity, true, &HashSet::new());
        assert_eq!(names(&l, &v), ["Zed", "Pick", "Midas", "Wolverine", "Alpha"]);
    }

    #[test]
    fn sorts_by_date_and_season() {
        let l = locker();
        let v = filtered(&l, &Filters::default(), Sort::Added, true, &HashSet::new());
        assert_eq!(names(&l, &v)[0], "Pick");
        let v = filtered(&l, &Filters::default(), Sort::Season, false, &HashSet::new());
        assert_eq!(names(&l, &v), ["Midas", "Wolverine", "Zed", "Alpha", "Pick"]);
    }

    #[test]
    fn filters_combine() {
        let l = locker();
        let f = Filters {
            typ: Some("outfit".into()),
            rarities: ["rare".to_string(), "marvel".to_string()].into_iter().collect(),
            ..Default::default()
        };
        let v = filtered(&l, &f, Sort::Name, false, &HashSet::new());
        assert_eq!(names(&l, &v), ["Wolverine", "Zed"]);
        assert_eq!(f.menu_count(), 2);
    }

    #[test]
    fn search_plain_regex_and_invalid_regex() {
        let l = locker();
        let mut f = Filters { search: "MID".into(), ..Default::default() };
        assert_eq!(names(&l, &filtered(&l, &f, Sort::Name, false, &HashSet::new())), ["Midas"]);
        f.search = "^(a|z)".into();
        f.regex = true;
        assert_eq!(names(&l, &filtered(&l, &f, Sort::Name, false, &HashSet::new())), ["Alpha", "Zed"]);
        f.search = "(".into();
        assert!(filtered(&l, &f, Sort::Name, false, &HashSet::new()).is_empty());
    }

    #[test]
    fn favorites_only() {
        let l = locker();
        let favs: HashSet<String> = ["midas".to_string()].into_iter().collect();
        let f = Filters { favorites_only: true, ..Default::default() };
        assert_eq!(names(&l, &filtered(&l, &f, Sort::Name, false, &favs)), ["Midas"]);
    }

    #[test]
    fn index_stats() {
        let ix = Index::build(&locker());
        assert_eq!(ix.total, 5);
        assert_eq!(ix.series_items, 2);
        assert_eq!(ix.latest_added, "2026-09-03");
        assert_eq!(ix.latest_year, ("2026".to_string(), 1));
        assert_eq!(ix.seasons.first().map(|s| s.num), Some(12));
        assert_eq!(rarity_group("marvel"), "Series");
        assert_eq!(rarity_group("epic"), "Rarity");
        assert_eq!(rarity_group("tesla"), "Brand");
    }

    #[test]
    fn date_and_season_formatting() {
        assert_eq!(pretty_date("2026-09-03T00:00:00Z"), "3 Sep 2026");
        assert_eq!(short_date("2026-09-03"), "Sep 03");
        assert_eq!(short_season("Chapter 2 Season 6"), "Ch. 2 S6");
        assert_eq!(thousands(2359), "2,359");
    }

    #[test]
    fn settings_tolerate_missing_fields() {
        let s: Settings = serde_json::from_str(r#"{"show_names": false}"#).unwrap();
        assert!(!s.show_names);
        assert_eq!(s.export_per_image, 100);
        assert_eq!(crate::export::IconStyle::from_arg("none"), Some(crate::export::IconStyle::NoBackground));
    }
}
