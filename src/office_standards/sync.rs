//! Compares a project with the office library, and brings items across.
//! The project keeps one small link for each item: its ID, the version it
//! last matched, and hashes of both sides at that moment.
use super::*;

pub(super) const LINKS: &CStr = c"officeStandards";
const LINK_LIMIT: i32 = 4096;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Link {
    pub(super) kind: Kind,
    pub(super) key: CString,
    pub(super) item: CString,
    pub(super) version: f64,
    /// What the project had when it last matched.
    pub(super) local: CString,
    /// What the library had then.
    pub(super) office: CString,
}

fn hash_field(row: PlanRef<'_>, key: &CStr) -> Option<CString> {
    let text = row.text(key).to_bytes();
    (text.len() == 16 && text.iter().all(u8::is_ascii_hexdigit)).then(|| row.text(key).to_owned())
}

impl Link {
    fn read(kind: Kind, key: &CStr, row: PlanRef<'_>) -> Option<Self> {
        let item = row.text(c"item");
        let version = row.num(c"version");
        let sound = (1..=64).contains(&item.count_bytes()) && (1.0..=1e9).contains(&version);
        let local = hash_field(row, c"hash").filter(|_| sound)?;
        let office = hash_field(row, c"office").unwrap_or_else(|| local.clone());
        Some(Self {
            kind,
            key: key.to_owned(),
            item: item.to_owned(),
            version,
            local,
            office,
        })
    }

    fn write(&self, mut row: PlanEdit<'_>) {
        row.set_text(c"item", &self.item);
        row.set_number(c"version", self.version);
        row.set_text(c"hash", &self.local);
        if self.office != self.local {
            row.set_text(c"office", &self.office);
        }
    }
}

/// The links of a plan and of My Templates. Damaged ones are ignored.
pub(super) fn read_links(from: Source<'_>) -> Vec<Link> {
    let mut seen = HashSet::new();
    let rows = from.plan.field(LINKS).field(c"links");
    let mut links: Vec<Link> = (rows.children().take(LINK_LIMIT as usize))
        .filter_map(|row| {
            let kind = Kind::read(row).filter(|kind| *kind != Kind::Template)?;
            Link::read(kind, row.text(c"key"), row)
        })
        .filter(|link| seen.insert((link.kind, link.key.clone())))
        .collect();
    links.extend((from.templates.field(c"items").children()).filter_map(|entry| {
        Link::read(Kind::Template, entry.id(), entry.field(c"office"))
    }));
    links
}

/// Store the links whose items are still in the plan.
pub(super) fn write_links(mut plan: PlanEdit<'_>, links: &[Link]) {
    let mut rows = json::Owned::empty_array();
    let links = links.iter().filter(|link| link.kind != Kind::Template);
    for link in links.filter(|link| exists(plan.view(), link)).take(LINK_LIMIT as usize) {
        let mut list = rows.edit();
        let mut row = list.append_object();
        row.set_text(c"kind", link.kind.key());
        if !link.key.is_empty() {
            row.set_text(c"key", &link.key);
        }
        link.write(row);
    }
    if rows.view().count() == 0 {
        plan.unset(LINKS);
    } else {
        plan.replace_object(LINKS);
        plan.field(LINKS).replace(c"links", rows);
    }
}

fn exists(plan: PlanRef<'_>, link: &Link) -> bool {
    let settings = plan.settings();
    let list = match link.kind {
        Kind::Macro => return find_macro(macro_list(plan), &link.key).is_some(),
        Kind::Dimensions | Kind::TextDefaults | Kind::TitleBlock => return true,
        Kind::TextStyle => settings.field(c"textStyles"),
        Kind::NoteType => settings.field(c"noteTypes"),
        Kind::WallType => plan.field(c"wallTypes"),
        Kind::Assembly => plan.field(c"assemblies"),
        Kind::LayerSet => plan.field(c"layerSets"),
        Kind::Note => plan.field(c"annotations"),
        Kind::Detail => plan.field(c"cadBlockDefs"),
        Kind::Template => return false,
    };
    !list.find_id(&link.key).is_null()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    /// Linked, and the same as the library.
    Current,
    /// Not linked, but with the same content as a library item.
    Match,
    Behind,
    /// Changed in the project only.
    Changed,
    Conflict,
    OfficeOnly,
    ProjectOnly,
    /// The library item cannot be used as it is.
    Review,
    Damaged,
}

impl Status {
    pub(super) const ALL: [Self; 9] = [
        Self::Current,
        Self::Match,
        Self::Behind,
        Self::Changed,
        Self::Conflict,
        Self::OfficeOnly,
        Self::ProjectOnly,
        Self::Review,
        Self::Damaged,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Current => "Up to date",
            Self::Match => "Same content",
            Self::Behind => "Update available",
            Self::Changed => "Changed in project",
            Self::Conflict => "Both changed",
            Self::OfficeOnly => "Not in project",
            Self::ProjectOnly => "Not in library",
            Self::Review => "Review",
            Self::Damaged => "Damaged",
        }
    }

    /// The library has something for the project.
    pub(super) fn offers(self) -> bool {
        matches!(self, Self::Behind | Self::Changed | Self::Conflict | Self::OfficeOnly)
    }

    /// The project has something for the library.
    pub(super) fn publishes(self) -> bool {
        matches!(self, Self::Behind | Self::Changed | Self::Conflict | Self::ProjectOnly)
    }
}

pub(super) struct Row {
    pub(super) kind: Kind,
    /// Its place in the project, if it has one.
    pub(super) key: Option<CString>,
    /// Its library ID, if it has one.
    pub(super) item: Option<CString>,
    pub(super) name: CString,
    pub(super) office_name: CString,
    pub(super) status: Status,
    /// The version the project last matched.
    pub(super) used: Option<f64>,
    pub(super) version: f64,
    pub(super) date: CString,
    pub(super) note: CString,
}

/// Everything in the project that can be shared, with its name.
fn project_items(from: Source<'_>, picked: &[CString], links: &[Link]) -> Vec<(Kind, CString, CString)> {
    let plan = from.plan;
    let settings = plan.settings();
    let mut found = vec![];
    let mut seen = HashSet::new();
    for row in macro_list(plan).children() {
        let name = row.text(c"name");
        if transferable_macro(row) && !designation(name) && seen.insert(name) {
            found.push((Kind::Macro, name.to_owned(), name.to_owned()));
        }
    }
    let lists = [
        (Kind::TextStyle, settings.field(c"textStyles")),
        (Kind::NoteType, settings.field(c"noteTypes")),
        (Kind::WallType, plan.field(c"wallTypes")),
        (Kind::LayerSet, plan.field(c"layerSets")),
        (Kind::Template, from.templates.field(c"items")),
    ];
    for (kind, list) in lists {
        for row in list.children() {
            let name = row.text(c"name");
            if !row.id().is_empty() && !name.is_empty() {
                found.push((kind, row.id().to_owned(), clip_text(name, NAME_BYTES)));
            }
        }
    }
    for row in plan.field(c"assemblies").children() {
        let name = crate::construction::assembly_title(plan.field(c"wallTypes"), row);
        if !row.id().is_empty() && !name.is_empty() {
            let name = clip_text(&owned_text(name), NAME_BYTES);
            found.push((Kind::Assembly, row.id().to_owned(), name));
        }
    }
    for (kind, value) in [
        (Kind::Dimensions, settings.field(c"dimStyle")),
        (Kind::TextDefaults, settings.field(c"textDefaults")),
        (Kind::TitleBlock, plan.field(c"layout")),
    ] {
        if value.kind() == OBJECT {
            found.push((kind, CString::default(), owned_text(kind.label())));
        }
    }
    let notes = plan.field(c"annotations");
    for row in notes.children().filter(|row| shared_note(*row)) {
        let linked = || links.iter().any(|l| l.kind == Kind::Note && l.key.as_c_str() == row.id());
        if picked.iter().any(|id| id.as_c_str() == row.id()) || linked() {
            let words = string(row.text(c"text"));
            let first = words.lines().map(str::trim).find(|line| !line.is_empty());
            let name: String = first.unwrap_or("Note").chars().take(60).collect();
            found.push((Kind::Note, row.id().to_owned(), owned_text(name)));
        }
    }
    for def in plan.field(c"cadBlockDefs").children() {
        if usable_detail(def) && !def.id().is_empty() {
            found.push((Kind::Detail, def.id().to_owned(), detail_name(def)));
        }
    }
    found
}

/// The content hash of one project item. Details are compared where they
/// are, since packing thousands of them takes too long.
pub(super) fn local_meaning(
    from: Source<'_>,
    details: &Fingerprint<'_>,
    kind: Kind,
    key: &CStr,
) -> Option<u64> {
    if kind == Kind::Detail {
        let def = from.plan.field(c"cadBlockDefs").find_id(key);
        return (!def.is_null()).then(|| details.detail(def));
    }
    Some(meaning(from.stock, kind, extract(from, kind, key)?.view()))
}

/// Contents that come with HomeCraft, which are not worth publishing.
fn stock_items(stock: PlanRef<'_>) -> HashSet<(Kind, u64)> {
    let mut known = HashSet::new();
    let mut add = |plan: PlanRef<'_>| {
        let from = Source {
            stock,
            catalog: PlanRef::empty(),
            plan,
            templates: PlanRef::empty(),
        };
        let details = Fingerprint::literal(stock, plan);
        for (kind, key, _) in project_items(from, &[], &[]) {
            known.extend(local_meaning(from, &details, kind, &key).map(|hash| (kind, hash)));
        }
    };
    for entry in stock.field(c"templates").children() {
        if entry.id().to_bytes().starts_with(b"blank") {
            add(entry.field(c"plan"));
        }
    }
    let mut lists = json::Owned::empty_object();
    let mut edit = lists.edit();
    let mut settings = edit.ensure_object(c"settings");
    settings.copy_value(c"textStyles", stock.property(c"annotation.styles"));
    settings.copy_value(c"noteTypes", stock.property(c"annotation.notes"));
    settings.copy_value(c"dimStyle", stock.property(c"annotation.dims"));
    add(lists.view());
    known
}

struct Offer<'a> {
    row: PlanRef<'a>,
    kind: Kind,
    meaning: u64,
    unusable: Option<&'static str>,
    taken: bool,
}

/// List the project and the library side by side.
pub(super) fn compare(from: Source<'_>, library: &Library, picked: &[CString]) -> Vec<Row> {
    let links = read_links(from);
    let details = Fingerprint::literal(from.stock, from.plan);
    let stock = stock_items(from.stock);
    let mut rows = vec![];
    let mut offers = vec![];
    let mut by_id = HashMap::new();
    let mut by_name = HashMap::new();
    let mut by_meaning = HashMap::new();
    for (i, row) in library.items().children().enumerate() {
        let kind = Kind::read(row);
        let (Some(kind), true) = (kind, library.is_sound(i)) else {
            // A kind from a later version is left alone.
            if !library.is_sound(i) && !row.id().is_empty() {
                rows.push(office_row(row, kind.unwrap_or(Kind::Macro), Status::Damaged));
            }
            continue;
        };
        let content = row.field(c"content");
        let hash = meaning(from.stock, kind, content);
        let at = offers.len();
        by_id.insert(row.id(), at);
        by_name.entry((kind, name_key(kind, row.text(c"name")))).or_insert(at);
        by_meaning.entry((kind, hash)).or_insert(at);
        offers.push(Offer {
            row,
            kind,
            meaning: hash,
            unusable: unusable(kind, row.text(c"name"), content),
            taken: false,
        });
    }
    let locals: Vec<_> = project_items(from, picked, &links)
        .into_iter()
        .filter_map(|(kind, key, name)| {
            let hash = local_meaning(from, &details, kind, &key)?;
            let link = links.iter().find(|link| link.kind == kind && link.key == key);
            Some((kind, key, name, hash, link))
        })
        .collect();
    // Linked items come first, so that an unlinked one with the same name
    // cannot take their place.
    let mut open = vec![];
    for (kind, key, name, hash, link) in locals {
        let found = link.and_then(|link| Some((link, *by_id.get(link.item.as_c_str())?)));
        let Some((link, at)) = found.filter(|(_, at)| offers[*at].kind == kind) else {
            open.push((kind, key, name, hash));
            continue;
        };
        let offer = &mut offers[at];
        offer.taken = true;
        let changed = hash_text(hash) != link.local;
        let newer = hash_text(offer.meaning) != link.office;
        let status = match (changed, newer) {
            _ if hash == offer.meaning => Status::Current,
            _ if offer.unusable.is_some() => Status::Review,
            (false, false) => Status::Current,
            (false, true) => Status::Behind,
            (true, false) => Status::Changed,
            (true, true) => Status::Conflict,
        };
        let mut row = office_row(offer.row, kind, status);
        row.used = Some(link.version);
        (row.key, row.name) = (Some(key), name);
        rows.push(row);
    }
    for (kind, key, name, hash) in open {
        let supplied = stock.contains(&(kind, hash));
        let same = by_name.get(&(kind, name_key(kind, &name))).copied();
        let at = (same.filter(|at| offers[*at].meaning == hash))
            .or_else(|| by_meaning.get(&(kind, hash)).copied())
            .or(same)
            .filter(|at| !offers[*at].taken || offers[*at].meaning == hash);
        let Some(at) = at else {
            // Title blocks and defaults are only worth sharing once changed.
            if !supplied && !(kind == Kind::TitleBlock && plain_title(from)) {
                rows.push(Row {
                    kind,
                    key: Some(key),
                    item: None,
                    office_name: CString::default(),
                    name,
                    status: Status::ProjectOnly,
                    used: None,
                    version: 0.,
                    date: CString::default(),
                    note: CString::default(),
                });
            }
            continue;
        };
        let offer = &mut offers[at];
        offer.taken = true;
        let was_office = || {
            let older = Library::older(offer.row);
            older.into_iter().find(|row| meaning(from.stock, kind, row.field(c"content")) == hash)
        };
        let old = (offer.meaning != hash).then(was_office).flatten();
        let status = if offer.meaning == hash {
            Status::Match
        } else if offer.unusable.is_some() {
            Status::Review
        } else if supplied || old.is_some() || kind == Kind::TitleBlock && plain_title(from) {
            Status::Behind
        } else {
            Status::Conflict
        };
        let mut row = office_row(offer.row, kind, status);
        row.used = old.map(|row| row.num(c"version"));
        (row.key, row.name) = (Some(key), name);
        rows.push(row);
    }
    for offer in offers.iter().filter(|offer| !offer.taken) {
        let status = match offer.unusable {
            Some(_) => Status::Review,
            None => Status::OfficeOnly,
        };
        rows.push(office_row(offer.row, offer.kind, status));
    }
    rows.sort_by_cached_key(|row| (row.kind, lower(&row.name), row.key.clone()));
    rows
}

/// Sheets without their own title block design.
fn plain_title(from: Source<'_>) -> bool {
    let layout = from.plan.field(c"layout");
    let kept = layout.field(c"titleBlock").children().any(|field| {
        let blank = field.kind() == STRING && field.as_text().is_empty() || field.kind() == NIL;
        field.key().is_some_and(|key| !is_title_value(key) && key != c"autoTitles") && !blank
    });
    let page = layout.field(c"defaults");
    let first = blank_drawing(from.stock, uses_metric(from.plan)).property(c"layout.defaults");
    layout.field(c"master").count() == 0
        && !kept
        && (page.children()).all(|f| f.key().is_none_or(|key| f.same_value(first.field(key)) || !first.has(key)))
}

fn office_row(item: PlanRef<'_>, kind: Kind, status: Status) -> Row {
    let name = clip_text(item.text(c"name"), NAME_BYTES);
    let name = if name.is_empty() { c"Unnamed".to_owned() } else { name };
    Row {
        kind,
        key: None,
        item: Some(item.id().to_owned()),
        name: name.clone(),
        office_name: name,
        status,
        used: None,
        version: item.num(c"version"),
        date: item.text(c"date").to_owned(),
        note: clip_text(item.text(c"note"), NOTE_BYTES),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Office,
    Project,
    Both,
}

pub(super) struct Pick {
    pub(super) kind: Kind,
    pub(super) key: Option<CString>,
    pub(super) item: CString,
    pub(super) choice: Choice,
    /// An older version to use instead of the current one.
    pub(super) version: Option<f64>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Outcome {
    pub(super) used: usize,
    pub(super) kept: usize,
    pub(super) templates: usize,
    /// Macros added because a chosen item shows them.
    pub(super) extra: usize,
}

/// One checked item, ready to put into the project.
pub(super) struct Ready {
    kind: Kind,
    key: Option<CString>,
    name: CString,
    link: Link,
    content: json::Owned,
}

const FULL: &str = "The project could not take these items. It may have reached a limit. Nothing was changed.";

const NO_FIT: &str = "The project could not take an assembly. It may be too thick for the floor heights, or the project may have reached a limit. Nothing was changed.";

/// The item's row, or the older version of it that was asked for.
fn wanted<'a>(library: &'a Library, id: &CStr, version: Option<f64>) -> PlanRef<'a> {
    let item = library.item(id);
    match version.filter(|v| *v != item.num(c"version")) {
        None => item,
        Some(version) => (Library::older(item).into_iter())
            .find(|row| row.num(c"version") == version)
            .unwrap_or(PlanRef::empty()),
    }
}

/// Names of the macros that an item shows.
pub(super) fn shown_macros(kind: Kind, content: PlanRef<'_>) -> Vec<CString> {
    if kind == Kind::Template {
        return vec![];
    }
    let texts = content.subtree().filter(|node| node.kind() == STRING);
    texts.filter(|t| t.as_text().count_bytes() <= 64 * 1024).flat_map(|t| references(t.as_text())).collect()
}

/// The macros packed with a detail can be older than their own library items.
fn refresh_macros(library: &Library, content: &mut json::Owned) {
    let mut edit = content.edit();
    let mut settings = edit.field(c"settings");
    let mut macros = settings.ensure_array(c"textMacros");
    macros.retain_rows(|row| !designation(row.text(c"name")));
    for i in 0..macros.view().count() {
        let mut row = macros.at(i);
        let office = library.named(Kind::Macro, row.view().text(c"name"));
        let current = office.field(c"content");
        let name = office.text(c"name");
        if name == row.view().text(c"name") && unusable(Kind::Macro, name, current).is_none() {
            row.copy_field(current, c"value");
            row.unset(smart_macros::LIVE);
            if current.flag(smart_macros::LIVE) {
                row.set_flag(smart_macros::LIVE, true);
            }
        }
    }
}

/// Check the chosen items and add the library macros they need.
///
/// # Safety
/// The editor's catalog and preferences must be live.
pub(super) unsafe fn prepare(
    from: Source<'_>,
    library: &Library,
    picks: &[Pick],
) -> Result<(Vec<Ready>, usize), String> {
    let mut ready: Vec<Ready> = vec![];
    let mut queue: Vec<(Kind, Option<CString>, CString, Choice, Option<f64>)> = (picks.iter())
        .filter(|pick| pick.choice != Choice::Project)
        .map(|pick| (pick.kind, pick.key.clone(), pick.item.clone(), pick.choice, pick.version))
        .collect();
    let mut chosen: HashSet<CString> = queue.iter().map(|row| row.2.clone()).collect();
    let mut extra = 0;
    let mut next = 0;
    while next < queue.len() {
        let (kind, key, item, choice, version) = queue[next].clone();
        next += 1;
        let row = wanted(library, &item, version);
        let name = row.text(c"name");
        let failed = || {
            format!(
                "'{}' could not be read from the office library. Nothing was changed.",
                string(library.item(&item).text(c"name"))
            )
        };
        if row.is_null() {
            return Err(failed());
        }
        let content = unsafe { cleaned(from.stock, kind, name, row.field(c"content")) };
        let mut content = content.ok_or_else(failed)?;
        if kind == Kind::Detail {
            refresh_macros(library, &mut content);
        }
        for needed in shown_macros(kind, content.view()) {
            let other = library.named(Kind::Macro, &needed);
            let known = find_macro(macro_list(from.plan), &needed).is_some();
            let wanted = other.text(c"name") == needed.as_c_str()
                && unusable(Kind::Macro, &needed, other.field(c"content")).is_none();
            if wanted && !known && chosen.insert(other.id().to_owned()) {
                queue.push((Kind::Macro, None, other.id().to_owned(), Choice::Office, None));
                extra += 1;
            }
        }
        if wall_assembly(kind, content.view()) {
            // Bring the library's own wall type rather than the packed copy.
            let wall = content.view().field(c"wallTypes").at(0).text(c"name");
            let types = from.plan.field(c"wallTypes");
            let known = types.children().any(|row| same_name(row.text(c"name"), wall));
            let other = library.named(Kind::WallType, wall);
            let usable = !other.is_null()
                && unusable(Kind::WallType, wall, other.field(c"content")).is_none();
            if key.is_none() && !known && usable && chosen.insert(other.id().to_owned()) {
                queue.push((Kind::WallType, None, other.id().to_owned(), Choice::Office, None));
            }
        }
        let office = library.item(&item);
        let older = version.is_some_and(|v| v != office.num(c"version"));
        ready.push(Ready {
            kind,
            key: key.filter(|_| choice == Choice::Office),
            name: name.to_owned(),
            link: Link {
                kind,
                key: CString::default(),
                item,
                version: if older { row.num(c"version") } else { office.num(c"version") },
                local: CString::default(),
                office: hash_text(meaning(from.stock, kind, row.field(c"content"))),
            },
            content,
        });
    }
    ready.sort_by_key(|item| item.kind);
    Ok((ready, extra))
}

/// Pick a name the project does not use yet for anything it adds.
fn free_project_name(plan: PlanRef<'_>, kind: Kind, name: &CStr) -> CString {
    let list = match kind {
        Kind::Macro => macro_list(plan),
        Kind::TextStyle => plan.settings().field(c"textStyles"),
        Kind::NoteType => plan.settings().field(c"noteTypes"),
        Kind::WallType => plan.field(c"wallTypes"),
        Kind::LayerSet => plan.field(c"layerSets"),
        _ => return name.to_owned(),
    };
    let used: HashSet<CString> = list.children().map(|row| name_key(kind, row.text(c"name"))).collect();
    let mut free = name.to_owned();
    let mut n = 2;
    while used.contains(&name_key(kind, &free)) {
        free = numbered(kind, name, n);
        n += 1;
    }
    free
}

/// Follow a macro that was added under another name.
fn rename_macros(item: &mut Ready, renames: &[(CString, CString)]) -> Option<()> {
    let mut none = json::Owned::empty_array();
    let mut holder = json::Owned::empty_array();
    for (old, new) in renames {
        let ok = match item.kind {
            Kind::Macro => {
                holder.edit().append_owned(item.content.view().duplicate()?);
                let ok = rename_references(none.edit(), holder.edit(), old, new);
                item.content = holder.edit().take_slot(0)?;
                ok
            }
            Kind::Note => {
                rename_references(item.content.edit().field(c"annotations"), none.edit(), old, new)
            }
            Kind::Detail => {
                let mut edit = item.content.edit();
                let mut settings = edit.field(c"settings");
                let mut macros = settings.ensure_array(c"textMacros");
                let at = macros.view().children().position(|row| row.is(c"name", old));
                if let Some(at) = at {
                    macros.at(at as i32).set_text(c"name", new);
                }
                let other = rename_references(none.edit(), settings.field(c"textMacros"), old, new);
                let def = edit.field(c"cadBlockDefs").into_at(0);
                other
                    && (def.view().field(c"texts").is_null()
                        || rename_references(def.into_field(c"texts"), none.edit(), old, new))
            }
            _ => true,
        };
        ok.then_some(())?;
    }
    Some(())
}

/// Put a detail into the live plan. Returns its ID.
///
/// # Safety
/// As for `Transfer::apply`.
unsafe fn put_detail(
    stock: PlanRef<'_>,
    item: &mut Ready,
) -> Result<CString, String> {
    let mut def = item.content.edit().into_field(c"cadBlockDefs").into_at(0);
    def.set_text(c"name", &item.name);
    // SAFETY: the plan is live, and this borrow ends before it is edited.
    let transfer = unsafe {
        let live = PlanRef::from_raw(plan());
        align_names(live, stock, &mut item.content).ok_or(FULL)?;
        Transfer::prepare_with(stock, item.content.view(), live, &[0], &[], true)?
    };
    let id = definition(transfer.clip.view()).id().to_owned();
    if !unsafe { transfer.apply() } {
        return Err(FULL.into());
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let mut defs = drawing.field(c"cadBlockDefs");
    // The paste can have given it another ID, but it always comes last.
    let last = defs.view().count() - 1;
    let added = defs.view().at(last).id().to_owned();
    if added.is_empty() || id.is_empty() {
        return Err(FULL.into());
    }
    let Some(key) = &item.key else {
        return Ok(added);
    };
    let at = defs.view().id_index(key).filter(|at| *at != last).ok_or(FULL)?;
    let mut new = defs.take_slot(last).ok_or(FULL)?;
    let old = defs.view().at(at);
    let mut edit = new.edit();
    edit.set_text(c"id", key);
    // Placed copies and sheets refer to the detail by this ID.
    edit.unset(c"detail");
    if old.has(c"detail") {
        edit.copy_field(old, c"detail");
    }
    defs.exchange(at, new).ok_or(FULL)?;
    Ok(key.clone())
}

/// Bring the chosen items into the open project as one undo step. Templates
/// go to My Templates, which is not part of the drawing.
///
/// # Safety
/// The editor owns a live, unborrowed plan. The caller has checked that it
/// is still the plan the picks were made for.
pub(super) unsafe fn apply(
    library: &Library,
    picks: &[Pick],
    place: &Place,
) -> Result<Outcome, String> {
    let (mut ready, extra) = {
        let from = unsafe { live_source() };
        unsafe { prepare(from, library, picks) }?
    };
    let mut outcome = Outcome {
        extra,
        ..Outcome::default()
    };
    let templates: Vec<Ready> =
        ready.extract_if(.., |item| item.kind == Kind::Template).collect();
    let kept: Vec<&Pick> = (picks.iter())
        .filter(|pick| pick.choice == Choice::Project && pick.key.is_some())
        .collect();
    if !ready.is_empty() || !kept.is_empty() {
        let result = unsafe { apply_to_plan(library, &mut ready, &kept, picks, place) };
        let changed = !matches!(result, Ok(false));
        if changed && !unsafe { publish(c"Office Standards", result.is_ok()) } {
            return Err(result.err().unwrap_or_else(|| FULL.into()));
        }
    }
    (outcome.used, outcome.kept) = (ready.len(), kept.len());
    if !templates.is_empty() || kept.iter().any(|pick| pick.kind == Kind::Template) {
        unsafe { apply_templates(library, &templates, &kept) }?;
        outcome.templates = templates.len();
    }
    Ok(outcome)
}

/// Returns whether the plan was changed.
pub(super) unsafe fn apply_to_plan(
    library: &Library,
    ready: &mut [Ready],
    kept: &[&Pick],
    picks: &[Pick],
    place: &Place,
) -> Result<bool, String> {
    let stock = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut links = read_links(unsafe { live_source() });
    // A project item that stays beside the office one is no longer linked.
    for pick in picks.iter().filter(|pick| pick.choice == Choice::Both) {
        links.retain(|link| (link.kind, Some(&link.key)) != (pick.kind, pick.key.as_ref()));
    }
    let mut renames: Vec<(CString, CString)> = vec![];
    // Every new macro name must be known before any text is changed.
    let mut used: HashSet<CString> = HashSet::new();
    for item in ready.iter_mut().filter(|item| item.kind == Kind::Macro && item.key.is_none()) {
        let live = unsafe { PlanRef::from_raw(plan()) };
        let mut name = free_project_name(live, Kind::Macro, &item.name);
        let mut n = 2;
        while !used.insert(name.clone()) || find_macro(macro_list(live), &name).is_some() {
            name = numbered(Kind::Macro, &item.name, n);
            n += 1;
        }
        if name != item.name {
            renames.push((std::mem::replace(&mut item.name, name.clone()), name));
        }
    }
    for item in ready.iter_mut() {
        rename_macros(item, &renames).ok_or(FULL)?;
        let key = if item.kind == Kind::Detail {
            unsafe { put_detail(stock, item) }?
        } else {
            let mut live = unsafe { PlanEdit::from_raw(plan()) };
            if item.key.is_none() {
                item.name = free_project_name(live.view(), item.kind, &item.name);
            }
            let content = item.content.view().duplicate().ok_or(FULL)?;
            let target = item.key.as_deref();
            let problem = if item.kind == Kind::Assembly { NO_FIT } else { FULL };
            put(live.reborrow(), stock, item.kind, &item.name, content, target, place)
                .ok_or(problem)?
        };
        item.link.key = key;
    }
    // Hash last, since one item can change how another one reads.
    let from = unsafe { live_source() };
    let details = Fingerprint::literal(stock, from.plan);
    for item in ready.iter() {
        let mut link = item.link.clone();
        let hash = local_meaning(from, &details, link.kind, &link.key).ok_or(FULL)?;
        link.local = hash_text(hash);
        links.retain(|old| (old.kind, &old.key) != (link.kind, &link.key));
        links.push(link);
    }
    for pick in kept.iter().filter(|pick| pick.kind != Kind::Template) {
        links.retain(|old| (old.kind, Some(&old.key)) != (pick.kind, pick.key.as_ref()));
        links.extend(kept_link(stock, library, pick));
    }
    let before = unsafe { PlanRef::from_raw(plan()) }.field(LINKS).stamp(0);
    write_links(unsafe { PlanEdit::from_raw(plan()) }, &links);
    let after = unsafe { PlanRef::from_raw(plan()) }.field(LINKS).stamp(0);
    Ok(!ready.is_empty() || before != after)
}

/// Remember that this version was seen and the project's own was kept.
fn kept_link(stock: PlanRef<'_>, library: &Library, pick: &Pick) -> Option<Link> {
    let item = library.item(&pick.item);
    let office = hash_text(meaning(stock, pick.kind, item.field(c"content")));
    Some(Link {
        kind: pick.kind,
        key: pick.key.clone()?,
        item: pick.item.clone(),
        version: item.num(c"version"),
        local: office.clone(),
        office,
    })
}

unsafe fn apply_templates(
    library: &Library,
    ready: &[Ready],
    kept: &[&Pick],
) -> Result<(), String> {
    const FAILED: &str = "The templates could not be added. My Templates can hold 32 templates and 32 MB. Other chosen items were added.";
    let from = unsafe { live_source() };
    let mut data = (from.templates.duplicate()).unwrap_or_else(json::Owned::empty_object);
    let mut link_entry = |data: &mut json::Owned, link: &Link| {
        let mut items = data.edit().into_field(c"items");
        if let Some(at) = items.view().id_index(&link.key) {
            items.at(at).replace_object(c"office");
            link.write(items.at(at).into_field(c"office"));
        }
    };
    for item in ready {
        let content = item.content.view();
        let list = data.view().field(c"items");
        let replace = item.key.as_deref().and_then(|key| list.id_index(key));
        let mut name = item.name.clone();
        let mut n = 2;
        while (list.children().enumerate())
            .any(|(i, row)| replace != Some(i as i32) && same_name(row.text(c"name"), &name))
        {
            name = numbered(Kind::Template, &item.name, n);
            n += 1;
        }
        let sample = content.field(c"plan").duplicate().ok_or(FAILED)?;
        let units = template_units(content.field(c"plan"));
        let words = content.text(c"description");
        let added = put_template(data.edit(), sample, units, &name, words, replace, &timestamp());
        let items = data.view().field(c"items");
        let at = replace.unwrap_or(items.count() - 1);
        if !added {
            return Err(FAILED.into());
        }
        let key = items.at(at).id().to_owned();
        let view = Source {
            templates: data.view(),
            ..from
        };
        let stored = extract(view, Kind::Template, &key).ok_or(FAILED)?;
        let mut link = item.link.clone();
        link.local = hash_text(meaning(from.stock, Kind::Template, stored.view()));
        link.key = key;
        link_entry(&mut data, &link);
    }
    for pick in kept.iter().filter(|pick| pick.kind == Kind::Template) {
        if let Some(link) = kept_link(from.stock, library, pick) {
            link_entry(&mut data, &link);
        }
    }
    unsafe { store_templates(data) }.then_some(()).ok_or_else(|| FAILED.into())
}

/// Link project items to the versions that were just published from them.
///
/// # Safety
/// The editor owns a live, unborrowed plan that matches the caller's mark.
pub(super) unsafe fn link_published(library: &Library, items: &[(Kind, CString, CString)]) {
    let from = unsafe { live_source() };
    let details = Fingerprint::literal(from.stock, from.plan);
    let mut links = read_links(from);
    let mut entries = vec![];
    for (kind, key, id) in items {
        let item = library.item(id);
        let Some(hash) = local_meaning(from, &details, *kind, key).filter(|_| !item.is_null())
        else {
            continue;
        };
        let link = Link {
            kind: *kind,
            key: key.clone(),
            item: id.clone(),
            version: item.num(c"version"),
            local: hash_text(hash),
            office: hash_text(meaning(from.stock, *kind, item.field(c"content"))),
        };
        if *kind == Kind::Template {
            entries.push(link);
        } else {
            links.retain(|old| (old.kind, &old.key) != (link.kind, &link.key));
            links.push(link);
        }
    }
    if !entries.is_empty() {
        if let Some(mut data) = from.templates.duplicate() {
            for link in &entries {
                let mut list = data.edit().into_field(c"items");
                if let Some(at) = list.view().id_index(&link.key) {
                    list.at(at).replace_object(c"office");
                    link.write(list.at(at).into_field(c"office"));
                }
            }
            unsafe { store_templates(data) };
        }
    }
    if items.iter().any(|item| item.0 != Kind::Template) {
        write_links(unsafe { PlanEdit::from_raw(plan()) }, &links);
        unsafe { publish(c"Link Office Standards", true) };
    }
}
