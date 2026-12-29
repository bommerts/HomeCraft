//! What a sheet set contains and how its pages look. A saved template is
//! one of these with a name. Everything read from a file is checked.
use super::*;

/// The kinds of pages in the usual order of a drawing set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Kind {
    Cover,
    Notes,
    Site,
    Floor,
    Elevation,
    Foundation,
    Framing,
    Roof,
    Section,
    Electrical,
    Plumbing,
    Hvac,
    Schedule,
    Detail,
    View,
}

pub(super) struct KindInfo {
    pub(super) kind: Kind,
    pub(super) key: &'static CStr,
    /// Choice in the Include form.
    pub(super) label: &'static str,
    /// Title for a page that holds several drawings.
    pub(super) title: &'static str,
    /// Letter and series when pages are numbered by trade.
    pub(super) series: (&'static str, u32),
}

const fn info(
    kind: Kind,
    key: &'static CStr,
    label: &'static str,
    title: &'static str,
    letter: &'static str,
    series: u32,
) -> KindInfo {
    KindInfo {
        kind,
        key,
        label,
        title,
        series: (letter, series),
    }
}

pub(super) const KINDS: [KindInfo; 15] = [
    info(
        Kind::Cover,
        c"cover",
        "Cover with sheet index",
        "Cover Sheet",
        "G",
        0,
    ),
    info(
        Kind::Notes,
        c"notes",
        "General notes",
        "General Notes",
        "G",
        0,
    ),
    info(Kind::Site, c"site", "Site plan", "Site Plan", "C", 1),
    info(Kind::Floor, c"floor", "Floor plans", "Floor Plan", "A", 1),
    info(
        Kind::Elevation,
        c"elevation",
        "Elevations",
        "Exterior Elevations",
        "A",
        2,
    ),
    info(
        Kind::Foundation,
        c"foundation",
        "Foundation plan",
        "Foundation Plan",
        "S",
        1,
    ),
    info(
        Kind::Framing,
        c"framing",
        "Framing plans",
        "Framing Plan",
        "S",
        1,
    ),
    info(Kind::Roof, c"roof", "Roof plan", "Roof Plan", "A", 1),
    info(
        Kind::Section,
        c"section",
        "Building sections",
        "Building Sections",
        "A",
        3,
    ),
    info(
        Kind::Electrical,
        c"electrical",
        "Electrical plans",
        "Electrical Plan",
        "E",
        1,
    ),
    info(
        Kind::Plumbing,
        c"plumbing",
        "Plumbing plans",
        "Plumbing Plan",
        "P",
        1,
    ),
    info(Kind::Hvac, c"hvac", "HVAC plans", "HVAC Plan", "M", 1),
    info(
        Kind::Schedule,
        c"schedule",
        "Schedules",
        "Schedules",
        "A",
        6,
    ),
    info(Kind::Detail, c"detail", "CAD details", "Details", "A", 5),
    info(Kind::View, c"view", "Saved 3D views", "3D Views", "A", 9),
];

impl Kind {
    pub(super) fn info(self) -> &'static KindInfo {
        // The table lists every kind in the order they are declared.
        &KINDS[self as usize]
    }

    /// The kind at the start of a role such as "floor:level-1".
    pub(super) fn of_role(role: &str) -> Option<Self> {
        let key = role.split([':', '#']).next()?;
        KINDS
            .iter()
            .find(|k| k.key.to_bytes() == key.as_bytes())
            .map(|k| k.kind)
    }
}

/// Schedules with a choice of their own. The last covers all the others.
pub(super) const SCHEDULES: [(&CStr, &CStr, &str); 8] = [
    (c"door", c"door-schedule", "Door schedule"),
    (c"window", c"window-schedule", "Window schedule"),
    (c"finish", c"room-finish-schedule", "Room finish schedule"),
    (c"room", c"room-schedule", "Room schedule"),
    (c"cabinet", c"cabinet-schedule", "Cabinet schedule"),
    (c"wall", c"wall-schedule", "Wall schedule"),
    (c"assembly", c"assembly-schedule", "Assembly schedule"),
    (c"other", c"", "Other schedules"),
];

pub(super) const NUMBERING: [(&CStr, &str); 3] = [
    (c"dash", "A-1, A-2, A-3"),
    (c"plain", "A1, A2, A3"),
    (c"trade", "A-101, S-101 (by trade)"),
];

pub(super) const STRIP_NAMES: [(&CStr, &str); 5] = [
    (c"", "Project default"),
    (c"auto", "Automatic"),
    (c"right", "Right side"),
    (c"bottom", "Bottom"),
    (c"none", "None"),
];

const TITLE_LIMIT: usize = 80;
pub(super) const NAME_LIMIT: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Recipe {
    pub(super) paper: usize,
    pub(super) portrait: bool,
    pub(super) numbering: usize,
    pub(super) strip: usize,
    /// Show the page template on new pages.
    pub(super) template: bool,
    pub(super) kinds: [bool; KINDS.len()],
    pub(super) schedules: [bool; SCHEDULES.len()],
    pub(super) revisions: bool,
    pub(super) order: Vec<Kind>,
    pub(super) titles: Vec<(Kind, String)>,
}

pub(super) fn paper_position(name: &CStr) -> Option<usize> {
    paper.iter().position(|size| size.id.text() == name)
}

impl Default for Recipe {
    fn default() -> Self {
        let mut schedules = [true; SCHEDULES.len()];
        for (on, entry) in schedules.iter_mut().zip(SCHEDULES) {
            *on = !matches!(entry.0.to_bytes(), b"room" | b"wall");
        }
        Self {
            paper: paper_position(c"arch-d").unwrap_or(0),
            portrait: false,
            numbering: 0,
            strip: 0,
            template: true,
            kinds: [true; KINDS.len()],
            schedules,
            revisions: true,
            order: KINDS.iter().map(|k| k.kind).collect(),
            titles: Vec::new(),
        }
    }
}

/// Text from a file, on one line and within a limit.
pub(super) fn clean_line(text: &CStr, limit: usize) -> String {
    text.to_string_lossy()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(limit)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn listed(list: PlanRef<'_>, key: &CStr) -> bool {
    list.children().take(64).any(|row| row.as_text() == key)
}

impl Recipe {
    pub(super) fn on(&self, kind: Kind) -> bool {
        self.kinds[kind as usize]
    }

    pub(super) fn rank(&self, kind: Kind) -> usize {
        self.order
            .iter()
            .position(|&k| k == kind)
            .unwrap_or(kind as usize)
    }

    pub(super) fn title(&self, kind: Kind) -> &str {
        self.titles
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(kind.info().title, |(_, title)| title)
    }

    /// Whether a schedule from the catalog is wanted.
    pub(super) fn wants_schedule(&self, key: &CStr) -> bool {
        let at = SCHEDULES
            .iter()
            .position(|entry| entry.1 == key)
            .unwrap_or(SCHEDULES.len() - 1);
        self.schedules[at]
    }

    /// Unknown and missing values keep their defaults.
    pub(super) fn read(source: PlanRef<'_>) -> Self {
        let mut out = Self::default();
        if source.kind() != OBJECT {
            return out;
        }
        if let Some(size) = paper_position(source.text(c"paper")) {
            out.paper = size;
        }
        out.portrait = source.is(c"orientation", c"portrait");
        let pick = |key: &CStr, list: &[(&CStr, &str)]| {
            let value = source.text(key);
            list.iter().position(|entry| entry.0 == value).unwrap_or(0)
        };
        out.numbering = pick(c"numbering", &NUMBERING);
        out.strip = pick(c"strip", &STRIP_NAMES);
        out.template = source.option(c"template", true);
        out.revisions = source.option(c"revisions", true);
        let skip = source.field(c"skip");
        for (on, entry) in out.kinds.iter_mut().zip(&KINDS) {
            *on = !listed(skip, entry.key);
        }
        if source.has(c"skipSchedules") {
            let skip = source.field(c"skipSchedules");
            for (on, entry) in out.schedules.iter_mut().zip(SCHEDULES) {
                *on = !listed(skip, entry.0);
            }
        }
        let mut order: Vec<Kind> = Vec::new();
        for row in source.field(c"order").children().take(64) {
            let kind = KINDS.iter().find(|k| k.key == row.as_text());
            if let Some(kind) = kind.map(|k| k.kind).filter(|k| !order.contains(k)) {
                order.push(kind);
            }
        }
        // A kind that an older template does not name follows its usual neighbor.
        for entry in &KINDS {
            if !order.contains(&entry.kind) {
                let at = order.iter().rposition(|&k| k < entry.kind);
                order.insert(at.map_or(0, |i| i + 1), entry.kind);
            }
        }
        out.order = order;
        let titles = source.field(c"titles");
        for entry in &KINDS {
            let title = clean_line(titles.text(entry.key), TITLE_LIMIT);
            if !title.is_empty() {
                out.set_title(entry.kind, &title);
            }
        }
        out
    }

    pub(super) fn set_title(&mut self, kind: Kind, title: &str) {
        self.titles.retain(|(k, _)| *k != kind);
        let title: String = title.chars().take(TITLE_LIMIT).collect();
        if !title.is_empty() && title != kind.info().title {
            self.titles.push((kind, title));
            self.titles.sort_by_key(|(k, _)| *k);
        }
    }

    pub(super) fn write(&self) -> json::Owned {
        let mut out = json::Owned::empty_object();
        let mut row = out.edit();
        row.set_text(c"paper", paper[self.paper].id.text());
        if self.portrait {
            row.set_text(c"orientation", c"portrait");
        }
        row.set_text(c"numbering", NUMBERING[self.numbering].0);
        if self.strip != 0 {
            row.set_text(c"strip", STRIP_NAMES[self.strip].0);
        }
        for (key, on) in [(c"template", self.template), (c"revisions", self.revisions)] {
            if !on {
                row.set_flag(key, false);
            }
        }
        let skipped = KINDS.iter().zip(self.kinds).filter(|(_, on)| !on);
        push_names(&mut row, c"skip", skipped.map(|(k, _)| k.key), false);
        let skipped = SCHEDULES.iter().zip(self.schedules).filter(|(_, on)| !on);
        push_names(&mut row, c"skipSchedules", skipped.map(|(s, _)| s.0), true);
        if !self.order.is_sorted() {
            push_names(
                &mut row,
                c"order",
                self.order.iter().map(|k| k.info().key),
                false,
            );
        }
        for (kind, title) in &self.titles {
            row.ensure_object(c"titles")
                .set_text(kind.info().key, &native(title));
        }
        out
    }

    /// An empty page as this recipe makes it.
    pub(super) fn page(&self) -> json::Owned {
        let mut page = json::Owned::empty_object();
        let mut row = page.edit();
        row.set_text(c"paper", paper[self.paper].id.text());
        let way = if self.portrait {
            c"portrait"
        } else {
            c"landscape"
        };
        row.set_text(c"orientation", way);
        if self.strip != 0 {
            row.set_text(c"strip", STRIP_NAMES[self.strip].0);
        }
        if !self.template {
            row.set_flag(c"noMaster", true);
        }
        row.replace(c"items", json::Owned::empty_array());
        page
    }
}

fn push_names<'a>(
    row: &mut PlanEdit<'_>,
    key: &CStr,
    names: impl Iterator<Item = &'a CStr>,
    keep_empty: bool,
) {
    let mut list = json::Owned::empty_array();
    for name in names {
        list.edit().append_owned(json::Owned::text(name));
    }
    if keep_empty || list.view().count() != 0 {
        row.replace(key, list);
    }
}

// Saved templates

const FILE_KIND: &CStr = c"HomeCraft sheet sets";
const FILE_LIMIT: usize = 256 * 1024;
pub(super) const MAX_TEMPLATES: usize = 40;

/// Templates saved for every project, in one small file in the profile.
#[derive(Clone, Default)]
pub(super) struct Templates {
    pub(super) rows: Vec<(String, Recipe)>,
    /// The file could not be read, so it must not be replaced.
    pub(super) locked: bool,
}

fn templates_path() -> Option<DrawingPath> {
    let settings = ProfileFile::Settings.path();
    let path = wide_content(&settings);
    let end = path.iter().rposition(|&c| c == 92 || c == 47)?;
    let mut result = path[..=end].to_vec();
    result.extend("HomeCraft-sheet-sets.json".encode_utf16());
    DrawingPath::new(&result)
}

impl Templates {
    pub(super) fn load() -> Result<Self, &'static str> {
        templates_path().map_or(Ok(Self::default()), |path| Self::load_at(&path))
    }

    pub(super) fn load_at(path: &DrawingPath) -> Result<Self, &'static str> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let data = read_bounded_json(path.units(), FILE_LIMIT)
            .filter(|data| {
                data.view().is(c"format", FILE_KIND) && data.view().num(c"version") == 1.
            })
            .ok_or(UNREADABLE)?;
        let mut out = Self::default();
        for row in data
            .view()
            .field(c"templates")
            .children()
            .take(MAX_TEMPLATES)
        {
            let name = clean_line(row.text(c"name"), NAME_LIMIT);
            if !name.is_empty() && out.find(&name).is_none() {
                out.rows.push((name, Recipe::read(row.field(c"recipe"))));
            }
        }
        Ok(out)
    }

    pub(super) fn find(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.rows
            .iter()
            .position(|row| row.0.to_lowercase() == name)
    }

    /// Add a template or replace the one with this name.
    pub(super) fn put(&mut self, name: &str, recipe: Recipe) -> Result<usize, &'static str> {
        if let Some(i) = self.find(name) {
            self.rows[i].1 = recipe;
            return Ok(i);
        }
        if self.rows.len() >= MAX_TEMPLATES {
            return Err("You can save up to 40 templates. Delete one first.");
        }
        self.rows.push((name.to_owned(), recipe));
        Ok(self.rows.len() - 1)
    }

    pub(super) fn save(&self) -> Result<(), &'static str> {
        if self.locked {
            return Err(UNREADABLE);
        }
        self.save_at(&templates_path().ok_or(UNSAVED)?)
    }

    pub(super) fn save_at(&self, path: &DrawingPath) -> Result<(), &'static str> {
        let mut data = json::Owned::empty_object();
        let mut root = data.edit();
        root.set_text(c"format", FILE_KIND);
        root.set_number(c"version", 1.);
        let mut rows = root.ensure_array(c"templates");
        for (name, recipe) in &self.rows {
            let mut row = rows.append_object();
            row.set_text(c"name", &native(name));
            row.replace(c"recipe", recipe.write());
        }
        if save_json(path.units(), data.view(), FILE_LIMIT) {
            Ok(())
        } else {
            Err(UNSAVED)
        }
    }
}

const UNSAVED: &str =
    "The template could not be saved. Check that your HomeCraft profile is writable.";
const UNREADABLE: &str = "The saved templates could not be read. The file was left as it is.";
