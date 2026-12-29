//! What can be shared, and how each kind is read from and put into a plan.
//! An item is kept as a small detached tree with the finishes, pictures,
//! layers and styles it uses, and no links to the plan it came from.
use super::*;
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Kind {
    // Later kinds can use earlier ones, so they are added in this order.
    Macro,
    TextStyle,
    NoteType,
    WallType,
    Assembly,
    LayerSet,
    Dimensions,
    TextDefaults,
    TitleBlock,
    Note,
    Detail,
    Template,
}

impl Kind {
    pub(super) const ALL: [Self; 12] = [
        Self::Macro,
        Self::TextStyle,
        Self::NoteType,
        Self::WallType,
        Self::Assembly,
        Self::LayerSet,
        Self::Dimensions,
        Self::TextDefaults,
        Self::TitleBlock,
        Self::Note,
        Self::Detail,
        Self::Template,
    ];

    pub(super) fn key(self) -> &'static CStr {
        match self {
            Self::Macro => c"macro",
            Self::TextStyle => c"text-style",
            Self::NoteType => c"note-type",
            Self::WallType => c"wall-type",
            Self::Assembly => c"assembly",
            Self::LayerSet => c"layer-set",
            Self::Dimensions => c"dimension-style",
            Self::TextDefaults => c"text-defaults",
            Self::TitleBlock => c"title-block",
            Self::Note => c"note",
            Self::Detail => c"detail",
            Self::Template => c"template",
        }
    }

    pub(super) fn read(row: PlanRef<'_>) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| row.is(c"kind", kind.key()))
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Macro => "Text macro",
            Self::TextStyle => "Text style",
            Self::NoteType => "Note type",
            Self::WallType => "Wall type",
            Self::Assembly => "Assembly",
            Self::LayerSet => "Layer set",
            Self::Dimensions => "Dimension style",
            Self::TextDefaults => "Text defaults",
            Self::TitleBlock => "Title block and page",
            Self::Note => "Note",
            Self::Detail => "CAD detail",
            Self::Template => "Plan template",
        }
    }

    /// A plan has exactly one of these, so two cannot be kept.
    pub(super) fn single(self) -> bool {
        matches!(self, Self::Dimensions | Self::TextDefaults | Self::TitleBlock)
    }

    /// The setting or list that holds this kind of plain row.
    fn setting(self) -> &'static CStr {
        match self {
            Self::TextStyle => c"textStyles",
            Self::NoteType => c"noteTypes",
            Self::Dimensions => c"dimStyle",
            _ => c"textDefaults",
        }
    }

    /// The list of a packed row, named so that its links are recognized.
    fn group(self) -> Option<&'static CStr> {
        match self {
            Self::WallType | Self::Assembly => Some(c"walls"),
            Self::Dimensions => Some(c"dimensions"),
            Self::TextDefaults | Self::Note => Some(c"annotations"),
            _ => None,
        }
    }
}

/// Where the items of a project are read from.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    pub(super) stock: PlanRef<'a>,
    pub(super) catalog: PlanRef<'a>,
    pub(super) plan: PlanRef<'a>,
    pub(super) templates: PlanRef<'a>,
}

const TITLE_VALUES: [&CStr; 9] = [
    c"project", c"address", c"client", c"designer", c"company", c"phone", c"date", c"revision",
    c"notes",
];

/// Fields of a note that belong to its place in one plan.
const NOTE_PLACE: [&CStr; 10] = [
    c"id", c"levelId", c"at", c"leaders", c"target", c"group", c"groupId", c"locked", c"num",
    c"host",
];

pub(super) fn is_title_value(key: &CStr) -> bool {
    TITLE_VALUES.contains(&key)
}

pub(super) fn designation(name: &CStr) -> bool {
    crate::standards::DESIGNATIONS.iter().any(|(other, _)| *other == name)
}

/// Text that names one project, such as its address or client.
pub(super) fn project_words(plan: PlanRef<'_>) -> Vec<String> {
    let title = plan.property(c"layout.titleBlock");
    let mut words = vec![];
    for key in [c"project", c"address", c"client"] {
        words.push(title.text(key));
    }
    for key in [c"project_name", c"project_number", c"client_name", c"site_address"] {
        words.extend(find_macro(macro_list(plan), key).map(|row| row.text(c"value")));
    }
    let mut parts: Vec<String> = (words.iter())
        .flat_map(|text| string(text).split(['\n', '\r', ',']).map(str::to_owned).collect::<Vec<_>>())
        .map(|text| text.trim().to_lowercase())
        .filter(|text| text.chars().count() >= 4 && !text.contains('%'))
        .collect();
    parts.sort();
    parts.dedup();
    parts
}

/// Whether any text of an item contains one of those words.
pub(super) fn mentions(content: PlanRef<'_>, words: &[String]) -> bool {
    !words.is_empty()
        && content.subtree().filter(|n| n.kind() == STRING).any(|node| {
            let text = node.as_text();
            // Pictures are long and cannot hold readable words.
            text.count_bytes() <= 64 * 1024 && {
                let text = string(text).to_lowercase();
                words.iter().any(|word| text.contains(word))
            }
        })
}

fn stripped(row: PlanRef<'_>, drop: &[&CStr]) -> Option<json::Owned> {
    let mut copy = (row.kind() == OBJECT).then(|| row.duplicate())??;
    copy.edit().retain_fields(|key| !drop.contains(&key));
    Some(copy)
}

/// Pack one row with everything it links to.
fn packed(from: Source<'_>, group: &CStr, row: json::Owned) -> Option<json::Owned> {
    let mut pack = json::Owned::empty_object();
    pack.edit().ensure_array(group).append_owned(row);
    crate::clipboard::pack_definitions(pack.edit(), from.plan, from.stock, from.catalog)
        .then_some(pack)
}

/// The page setup and title block layout, without any of its values.
fn title_content(stock: PlanRef<'_>, plan: PlanRef<'_>) -> Option<json::Owned> {
    if plan.field(c"layout").is_null() {
        return None;
    }
    let layout = draft_layout(stock, plan)?;
    let layout = layout.view();
    let mut content = json::Owned::empty_object();
    let mut edit = content.edit();
    edit.copy_field(layout, c"defaults");
    edit.copy_field(layout, c"master");
    let block = stripped(layout.field(c"titleBlock"), &TITLE_VALUES)?;
    edit.replace(c"titleBlock", block);
    let images = plan.field(c"layoutImages");
    let mut used = json::Owned::empty_object();
    for node in layout.field(c"master").subtree() {
        let name = node.as_text();
        if node.kind() == STRING && !name.is_empty() && !used.view().has(name) {
            let data = images.field(name);
            if data.kind() == STRING {
                used.edit().set_text(name, data.as_text());
            }
        }
    }
    edit.replace(c"pictures", used);
    Some(content)
}

/// Leave out what describes one project rather than the way it is drawn.
pub(super) fn clean_template(stock: PlanRef<'_>, plan: &mut json::Owned) {
    let metric = uses_metric(plan.view());
    let blank = blank_drawing(stock, metric).settings();
    let mut edit = plan.edit();
    edit.retain_fields(|key| {
        let key = key.to_bytes();
        !matches!(
            key,
            b"redlines" | b"officeStandards" | b"ifcProjectId" | b"templateInfo"
                // Prices and the packed copy of the existing condition.
                | b"costs" | b"materialsLists" | b"materialsListRows"
                | b"renovation" | b"renovationBase"
        ) && ![b"revision".as_slice(), b"estimate", b"issue", b"review"]
            .iter()
            .any(|start| key.starts_with(start))
    });
    if edit.view().settings().kind() == OBJECT {
        let mut settings = edit.field(c"settings");
        for key in [c"latitude", c"longitude", c"northAngle", c"sun"] {
            if blank.has(key) {
                settings.copy_field(blank, key);
            } else {
                settings.unset(key);
            }
        }
        if settings.view().field(c"textMacros").kind() == ARRAY {
            settings.field(c"textMacros").retain_rows(|row| !designation(row.text(c"name")));
        }
    }
    if edit.view().field(c"layout").kind() == OBJECT {
        let mut layout = edit.field(c"layout");
        layout.unset(c"revisions");
        if layout.view().field(c"titleBlock").kind() == OBJECT {
            let mut block = layout.field(c"titleBlock");
            for key in TITLE_VALUES {
                if block.view().has(key) {
                    block.set_text(key, c"");
                }
            }
        }
    }
}

/// The open drawing as a template: its settings, or all of it.
pub(super) fn drawing_template(from: Source<'_>, building: bool) -> Option<json::Owned> {
    let mut plan = template_drawing(from.stock, from.plan, !building)?;
    clean_template(from.stock, &mut plan);
    let mut content = json::Owned::empty_object();
    let mut edit = content.edit();
    edit.set_text(c"units", template_units(plan.view()));
    edit.replace(c"plan", plan);
    Some(content)
}

/// A detached copy of one item of the project.
pub(super) fn extract(from: Source<'_>, kind: Kind, key: &CStr) -> Option<json::Owned> {
    let settings = from.plan.settings();
    match kind {
        Kind::Macro => {
            let row = find_macro(macro_list(from.plan), key)?;
            let mut content = json::Owned::empty_object();
            content.edit().set_text(c"value", row.text(c"value"));
            if row.flag(smart_macros::LIVE) {
                content.edit().set_flag(smart_macros::LIVE, true);
            }
            Some(content)
        }
        Kind::TextStyle | Kind::NoteType => {
            let row = settings.field(kind.setting()).find_id(key);
            let mut content = json::Owned::empty_object();
            content.edit().replace(c"row", stripped(row, &[c"id", c"name"])?);
            Some(content)
        }
        Kind::WallType => {
            let row = stripped(from.plan.field(c"wallTypes").find_id(key), &[c"id", c"name"])?;
            packed(from, c"walls", row)
        }
        Kind::Assembly => {
            let row = stripped(from.plan.field(c"assemblies").find_id(key), &[c"id"])?;
            packed(from, c"walls", row)
        }
        Kind::LayerSet => {
            let row = from.plan.field(c"layerSets").find_id(key);
            let mut content = json::Owned::empty_object();
            let mut edit = content.edit();
            edit.replace(c"overrides", stripped(row.field(c"overrides"), &[])?);
            let used: Vec<_> = (row.field(c"overrides").children())
                .filter_map(|field| field.key()?.to_bytes().strip_prefix(b"user:"))
                .collect();
            for layer in from.plan.field(c"userLayers").children() {
                if used.contains(&layer.id().to_bytes()) {
                    edit.ensure_array(c"userLayers").append_owned(layer.duplicate()?);
                }
            }
            Some(content)
        }
        Kind::Dimensions => {
            packed(from, c"dimensions", stripped(settings.field(c"dimStyle"), &[])?)
        }
        Kind::TextDefaults => {
            let mut row = stripped(settings.field(c"textDefaults"), &[])?;
            // Its style is only recognized as a link on a text note.
            row.edit().set_text(c"kind", c"text");
            packed(from, c"annotations", row)
        }
        Kind::TitleBlock => title_content(from.stock, from.plan),
        Kind::Note => {
            let row = from.plan.field(c"annotations").find_id(key);
            shared_note(row).then(|| packed(from, c"annotations", stripped(row, &NOTE_PLACE)?))?
        }
        Kind::Detail => {
            let at = from.plan.field(c"cadBlockDefs").id_index(key)?;
            let mut pack = package(from.stock, from.plan, at).ok()?;
            let mut edit = pack.edit();
            edit.field(c"settings")
                .field(c"textMacros")
                .retain_rows(|row| !designation(row.text(c"name")));
            Some(pack)
        }
        Kind::Template => {
            let row = from.templates.field(c"items").find_id(key);
            let mut plan = (row.field(c"plan").kind() == OBJECT)
                .then(|| row.field(c"plan").duplicate())??;
            clean_template(from.stock, &mut plan);
            let mut content = json::Owned::empty_object();
            let mut edit = content.edit();
            edit.set_text(c"units", template_units(row.field(c"plan")));
            edit.replace(c"plan", plan);
            let words = row.text(c"description");
            if !words.is_empty() {
                edit.set_text(c"description", words);
            }
            Some(content)
        }
    }
}

/// A wall assembly describes a wall type and has no layers of its own.
pub(super) fn wall_assembly(kind: Kind, content: PlanRef<'_>) -> bool {
    kind == Kind::Assembly && content.field(c"walls").at(0).is(c"kind", c"wall")
}

pub(super) fn shared_note(row: PlanRef<'_>) -> bool {
    matches!(row.text(c"kind").to_bytes(), b"text" | b"note") && !row.text(c"text").is_empty()
}

/// The part of the content that is compared.
fn root<'a>(kind: Kind, content: PlanRef<'a>) -> PlanRef<'a> {
    match kind {
        Kind::TextStyle | Kind::NoteType => content.field(c"row"),
        Kind::LayerSet => content.field(c"overrides"),
        _ => kind.group().map_or(content, |group| content.field(group).at(0)),
    }
}

/// Hash what an item draws or says. Links are followed to the thing they
/// name, so items from two plans compare equal whatever their IDs are.
pub(super) fn meaning(stock: PlanRef<'_>, kind: Kind, content: PlanRef<'_>) -> u64 {
    match kind {
        Kind::Detail => Fingerprint::literal(stock, content).detail(definition(content)),
        Kind::Macro => {
            let live = u8::from(content.flag(smart_macros::LIVE));
            fnv64(hash_bytes(HASH_START, content.text(c"value").to_bytes()), [live])
        }
        Kind::Template => Fingerprint::value(content, &[c"description"]),
        // Each project numbers its own marks.
        Kind::Assembly => stripped(root(kind, content), &[c"mark"])
            .map_or(HASH_START, |row| Resolver::new(content).value(row.view(), None, 0)),
        _ => Resolver::new(content).value(root(kind, content), None, 0),
    }
}

/// The definitions packed with an item. A file can hold many of them, and
/// links between them, so each is looked up and hashed only once.
struct Resolver<'a> {
    names: [HashMap<&'a CStr, &'a CStr>; 4],
    pictures: HashMap<&'a CStr, PlanRef<'a>>,
    finishes: HashMap<&'a CStr, PlanRef<'a>>,
    known: RefCell<HashMap<(&'a CStr, usize), u64>>,
}

impl<'a> Resolver<'a> {
    fn new(content: PlanRef<'a>) -> Self {
        let settings = content.settings();
        let names = [
            content.field(c"userLayers"),
            settings.field(c"textStyles"),
            settings.field(c"noteTypes"),
            content.field(c"wallTypes"),
        ]
        .map(|list| {
            let mut names = HashMap::new();
            for row in list.children() {
                names.entry(row.id()).or_insert(row.text(c"name"));
            }
            names
        });
        let mut pictures = HashMap::new();
        for row in content.field(c"pictures").children().filter(|row| row.kind() == STRING) {
            pictures.entry(row.key().unwrap_or(c"")).or_insert(row);
        }
        let mut finishes = HashMap::new();
        for list in [c"textures", c"customMaterials"] {
            for row in content.field(list).children() {
                finishes.entry(row.id()).or_insert(row);
            }
        }
        Self {
            names,
            pictures,
            finishes,
            known: RefCell::default(),
        }
    }

    /// The content behind a link, or None for ordinary text.
    fn link(&self, key: Option<&CStr>, text: &CStr, depth: usize) -> Option<u64> {
        let named = |list: usize, id: &CStr| {
            let name = self.names[list].get(id).filter(|_| !id.is_empty())?;
            Some(hash_bytes(HASH_START, lower(name).to_bytes()))
        };
        if let Some(id) = after(text, c"user:") {
            return named(0, id);
        }
        match key.map(CStr::to_bytes) {
            Some(b"style") => return named(1, text),
            Some(b"type") => return named(2, text),
            Some(b"typeId") => return named(3, text),
            _ => {}
        }
        if let Some((name, picture)) = self.pictures.get_key_value(text) {
            // The same picture can be named many times.
            let hash = || hash_bytes(HASH_START, picture.as_text().to_bytes());
            return Some(*self.known.borrow_mut().entry((*name, 0)).or_insert_with(hash));
        }
        // A finish can be based on another one, and a damaged file can make
        // a circle of them.
        if depth > 8 || text.is_empty() {
            return None;
        }
        let id = after(text, c"asset:").unwrap_or(text);
        let (id, row) = self.finishes.get_key_value(id)?;
        // Pictures use depth 0 for the same names.
        let place = (*id, depth + 1);
        if let Some(hash) = self.known.borrow().get(&place) {
            return Some(*hash);
        }
        let hash = self.value(*row, None, depth + 1);
        self.known.borrow_mut().insert(place, hash);
        Some(hash)
    }

    fn value(&self, node: PlanRef<'_>, key: Option<&CStr>, depth: usize) -> u64 {
        match node.kind() {
            OBJECT => {
                let mut names = vec![];
                for field in node.children() {
                    let Some(key) = field.key().filter(|key| *key != c"id") else {
                        continue;
                    };
                    let value = self.value(field, Some(key), depth);
                    let name = self.link(None, key, 100).map(|hash| hash.to_le_bytes().to_vec());
                    names.push((name.unwrap_or_else(|| key.to_bytes().to_vec()), value));
                }
                Fingerprint::object(names.iter().map(|(k, v)| (k.as_slice(), *v)).collect())
            }
            ARRAY => node.children().fold(HASH_START, |hash, child| {
                fnv64(hash, self.value(child, None, depth).to_le_bytes())
            }),
            STRING => (self.link(key, node.as_text(), depth))
                .unwrap_or_else(|| Fingerprint::value(node, &[])),
            _ => Fingerprint::value(node, &[]),
        }
    }
}

fn after<'a>(text: &'a CStr, start: &CStr) -> Option<&'a CStr> {
    let rest = text.to_bytes_with_nul().strip_prefix(start.to_bytes())?;
    CStr::from_bytes_with_nul(rest).ok()
}

/// Change links in every value and key at once, so that one new name can be
/// another old one.
fn relink(mut node: PlanEdit<'_>, names: &HashMap<(&'static CStr, CString), CString>) {
    let user = |text: &CStr| {
        let id = after(text, c"user:")?.to_owned();
        let id = names.get(&(c"userLayers", id))?;
        Some(owned_text([b"user:", id.to_bytes()].concat()))
    };
    if node.view().kind() == ARRAY {
        for i in 0..node.view().count() {
            relink(node.at(i), names);
        }
        return;
    }
    if node.view().kind() != OBJECT {
        return;
    }
    let keys: Vec<CString> =
        node.view().children().filter_map(|field| Some(field.key()?.to_owned())).collect();
    let mut moved = vec![];
    for key in keys {
        let field = node.view().field(&key);
        let text = field.as_text();
        let linked = match (field.kind(), key.to_bytes()) {
            (STRING, b"style") => names.get(&(c"textStyles", text.to_owned())).cloned(),
            (STRING, b"type") => names.get(&(c"noteTypes", text.to_owned())).cloned(),
            (STRING, _) => user(text),
            _ => {
                relink(node.field(&key), names);
                None
            }
        };
        if let Some(text) = linked {
            node.set_text(&key, &text);
        }
        if let Some(new) = user(&key) {
            if let Some(value) = node.view().field(&key).duplicate() {
                moved.push((new, value));
            }
            node.unset(&key);
        }
    }
    for (key, value) in moved {
        node.replace(&key, value);
    }
}

fn append_limited(mut list: PlanEdit<'_>, row: json::Owned, limit: i32) -> Option<()> {
    (list.view().kind() == ARRAY && list.view().count() < limit && list.append_owned(row))
        .then_some(())
}

/// The plan's own list of text styles or note types. Until one is changed,
/// a plan uses the standard list.
fn own_list<'a>(plan: &'a mut PlanEdit<'_>, stock: PlanRef<'_>, kind: Kind) -> Option<PlanEdit<'a>> {
    let key = kind.setting();
    if plan.view().settings().field(key).count() == 0 {
        let list = match kind {
            Kind::TextStyle => text_styles(stock, plan.view()),
            _ => note_choices_for(stock, plan.view()),
        };
        let list = list.duplicate().unwrap_or_else(json::Owned::empty_array);
        plan.ensure_object(c"settings").replace(key, list);
    }
    let list = plan.reborrow().into_field(c"settings").into_field(key);
    (list.view().kind() == ARRAY).then_some(list)
}

const NAMED: [Option<Kind>; 3] = [None, Some(Kind::TextStyle), Some(Kind::NoteType)];

/// The list of layers, or of one kind of style, that is packed with an item.
fn packed_list<'a>(content: PlanRef<'a>, kind: Option<Kind>) -> PlanRef<'a> {
    match kind {
        None => content.field(c"userLayers"),
        Some(kind) => content.settings().field(kind.setting()),
    }
}

/// The same list in a plan, where styles can be the standard ones.
fn plan_list<'a>(plan: PlanRef<'a>, stock: PlanRef<'a>, kind: Option<Kind>) -> PlanRef<'a> {
    match kind {
        None => plan.field(c"userLayers"),
        Some(Kind::TextStyle) => text_styles(stock, plan),
        Some(_) => note_choices_for(stock, plan),
    }
}

/// Link an item to the plan's layers, text styles and note types with the
/// same names. The packed ones it does not have get new IDs. The office
/// copies of styles are items of their own, so none is changed from here.
pub(super) fn align_names(
    plan: PlanRef<'_>,
    stock: PlanRef<'_>,
    content: &mut json::Owned,
) -> Option<()> {
    let mut names = HashMap::new();
    for kind in NAMED {
        let key = kind.map_or(c"userLayers", Kind::setting);
        let Some(mut rows) = packed_list(content.view(), kind).duplicate() else {
            continue;
        };
        if rows.view().kind() != ARRAY {
            continue;
        }
        rows.edit().retain_rows(|row| row.kind() == OBJECT && !row.text(c"name").is_empty());
        for i in 0..rows.view().count() {
            let row = rows.view().at(i);
            let old = row.id().to_owned();
            let known = plan_list(plan, stock, kind)
                .children()
                .find(|other| same_name(other.text(c"name"), row.text(c"name")) && !other.id().is_empty());
            let id = if let Some(known) = known {
                rows.edit().exchange(i, known.duplicate()?)?;
                known.id().to_owned()
            } else {
                let id = entity_name(b's');
                rows.edit().at(i).set_text(c"id", &id);
                id
            };
            names.insert((key, old), id);
        }
        let mut edit = content.edit();
        match kind {
            None => edit.replace(key, rows),
            Some(_) => edit.field(c"settings").replace(key, rows),
        }
    }
    let keys: Vec<CString> =
        content.view().children().filter_map(|field| Some(field.key()?.to_owned())).collect();
    for key in keys {
        if key.as_c_str() != c"userLayers" && key.as_c_str() != c"settings" {
            relink(content.edit().field(&key), &names);
        }
    }
    Some(())
}

/// Align the names, and add the layers and styles the plan does not have.
fn adopt_names(
    plan: &mut PlanEdit<'_>,
    stock: PlanRef<'_>,
    content: &mut json::Owned,
) -> Option<()> {
    align_names(plan.view(), stock, content)?;
    for kind in NAMED {
        for row in packed_list(content.view(), kind).children() {
            if !plan_list(plan.view(), stock, kind).find_id(row.id()).is_null() {
                continue;
            }
            let (list, limit) = match kind {
                None => (plan.ensure_array(c"userLayers"), 256),
                Some(kind) => (own_list(plan, stock, kind)?, MAX_NOTE_STYLES),
            };
            append_limited(list, row.duplicate()?, limit)?;
        }
    }
    content.edit().unset(c"userLayers");
    content.edit().unset(c"settings");
    Some(())
}

/// Where a note goes if the plan does not have it yet.
#[derive(Clone, Default)]
pub(super) struct Place {
    pub(super) level: CString,
    pub(super) at: V,
}

/// Put an item other than a detail or a template into a plan. A target is
/// replaced in place, so everything that uses it follows. Returns the key.
/// On None the plan may be partly changed and must be restored.
pub(super) fn put(
    mut plan: PlanEdit<'_>,
    stock: PlanRef<'_>,
    kind: Kind,
    name: &CStr,
    mut content: json::Owned,
    target: Option<&CStr>,
    place: &Place,
) -> Option<CString> {
    adopt_names(&mut plan, stock, &mut content)?;
    if wall_assembly(kind, content.view()) {
        link_wall_type(plan.view(), &mut content, target);
    }
    if let Some(group) = kind.group() {
        if !crate::clipboard::adopt_definitions(plan.reborrow(), content.edit(), stock) {
            return None;
        }
        let mut row = content.edit().into_field(group).take_slot(0)?;
        return match kind {
            Kind::WallType => put_wall_type(plan, name, row, target),
            Kind::Assembly => crate::construction::put_assembly(plan, row, target),
            Kind::Note => put_note(plan, row, target, place),
            _ => {
                if kind == Kind::TextDefaults {
                    row.edit().unset(c"kind");
                }
                plan.ensure_object(c"settings").replace(kind.setting(), row);
                Some(CString::default())
            }
        };
    }
    match kind {
        Kind::Macro => {
            let value = content.view();
            let live = value.flag(smart_macros::LIVE);
            let mut settings = plan.ensure_object(c"settings");
            let mut list = settings.ensure_array(c"textMacros");
            let key = target.unwrap_or(name);
            let at = list.view().children().position(|row| row.is(c"name", key));
            let mut row = if let Some(at) = at {
                list.at(at as i32)
            } else {
                if list.view().kind() != ARRAY || list.view().count() >= MACRO_LIMIT {
                    return None;
                }
                let mut row = list.append_object();
                row.set_text(c"name", key);
                row
            };
            row.set_text(c"value", value.text(c"value"));
            if live {
                row.set_flag(smart_macros::LIVE, true);
            } else {
                row.unset(smart_macros::LIVE);
                row.unset(smart_macros::OBJECT);
            }
            Some(key.to_owned())
        }
        Kind::TextStyle | Kind::NoteType => {
            let mut row = content.edit().into_field(c"row").into_view().duplicate()?;
            let mut list = own_list(&mut plan, stock, kind)?;
            row.edit().set_text(c"name", name);
            let at = target.and_then(|key| list.view().id_index(key));
            let id = match at {
                Some(at) => list.view().at(at).id().to_owned(),
                None => entity_name(b's'),
            };
            row.edit().set_text(c"id", &id);
            match at {
                Some(at) => {
                    list.exchange(at, row)?;
                }
                None => append_limited(list, row, MAX_NOTE_STYLES)?,
            }
            Some(id)
        }
        Kind::LayerSet => {
            let overrides = content.view().field(c"overrides").duplicate()?;
            let at = target.and_then(|key| plan.view().field(c"layerSets").id_index(key));
            let mut row = if let Some(at) = at {
                plan.reborrow().into_field(c"layerSets").into_at(at)
            } else {
                if plan.view().field(c"layerSets").count() >= MAX_LAYER_SETS {
                    return None;
                }
                plan.append_entity(c"layerSets", None)
            };
            row.set_text(c"name", name);
            row.replace(c"overrides", overrides);
            Some(row.view().id().to_owned())
        }
        Kind::TitleBlock => put_title_block(plan, stock, content),
        _ => None,
    }
}

/// Use the wall type that the plan has under the same name. The office copy
/// of a wall type is an item of its own, so none is changed from here.
fn link_wall_type(plan: PlanRef<'_>, content: &mut json::Owned, target: Option<&CStr>) {
    let row = content.view().field(c"walls").at(0);
    let packed = content.view().field(c"wallTypes").find_id(row.text(c"typeId"));
    let own = target.map(|key| plan.field(c"assemblies").find_id(key).text(c"typeId").to_owned());
    let own = own.or_else(|| {
        let mut types = plan.field(c"wallTypes").children();
        let same = types.find(|row| same_name(row.text(c"name"), packed.text(c"name")))?;
        Some(same.id().to_owned())
    });
    if let Some(id) = own.filter(|id| !id.is_empty()) {
        let mut edit = content.edit();
        edit.unset(c"wallTypes");
        edit.field(c"walls").into_at(0).set_text(c"typeId", &id);
    }
}

fn put_wall_type(
    mut plan: PlanEdit<'_>,
    name: &CStr,
    mut row: json::Owned,
    target: Option<&CStr>,
) -> Option<CString> {
    row.edit().set_text(c"name", name);
    let at = target.and_then(|key| plan.view().field(c"wallTypes").id_index(key));
    let id = match at {
        Some(at) => plan.view().field(c"wallTypes").at(at).id().to_owned(),
        None => entity_name(b'w'),
    };
    row.edit().set_text(c"id", &id);
    let Some(at) = at else {
        append_limited(plan.ensure_array(c"wallTypes"), row, MAX_WALL_TYPES)?;
        return Some(id);
    };
    let mut types = plan.view().field(c"wallTypes").duplicate()?;
    // Texts can name a layer of an assembly by its ID.
    let old = types.view().at(at).field(c"layers");
    crate::construction::keep_layer_ids(row.edit().field(c"layers"), old);
    // Walls keep their own thickness, so they have to follow the type.
    types.edit().exchange(at, row)?;
    fit_walls(plan, types);
    Some(id)
}

fn put_note(
    mut plan: PlanEdit<'_>,
    mut row: json::Owned,
    target: Option<&CStr>,
    place: &Place,
) -> Option<CString> {
    let at = target.and_then(|key| plan.view().field(c"annotations").id_index(key));
    let Some(at) = at else {
        let level = plan.view().field(c"levels").find_id(&place.level);
        if level.is_null() {
            return None;
        }
        let id = entity_name(b'a');
        let mut edit = row.edit();
        edit.set_text(c"id", &id);
        edit.set_text(c"levelId", &place.level);
        edit.set_point(c"at", place.at);
        plan.ensure_array(c"annotations").append_owned(row).then_some(())?;
        return Some(id);
    };
    let old = plan.view().field(c"annotations").at(at);
    for key in NOTE_PLACE {
        if old.has(key) {
            row.edit().copy_field(old, key);
        }
    }
    let id = old.id().to_owned();
    plan.field(c"annotations").exchange(at, row)?;
    Some(id)
}

fn put_title_block(
    mut plan: PlanEdit<'_>,
    stock: PlanRef<'_>,
    content: json::Owned,
) -> Option<CString> {
    let content = content.view();
    let mut layout = draft_layout(stock, plan.view())?;
    let mut master = content.field(c"master").duplicate()?;
    let mut pictures = json::Owned::empty_object();
    let known = plan.view().field(c"layoutImages");
    for picture in content.field(c"pictures").children() {
        let (Some(name), data) = (picture.key(), picture.as_text()) else {
            continue;
        };
        let old = known.field(name);
        if !old.is_null() && old.as_text() == data {
            continue;
        }
        let new = if old.is_null() {
            name.to_owned()
        } else {
            let new = entity_name(b'i');
            rename_text(master.edit(), name, &new);
            new
        };
        pictures.edit().set_text(&new, data);
    }
    let mut edit = layout.edit();
    edit.copy_field(content, c"defaults");
    edit.replace(c"master", master);
    if pictures.view().count() > 0 {
        edit.replace(c"_pictures", pictures);
    }
    let mut block = edit.ensure_object(c"titleBlock");
    block.retain_fields(|key| TITLE_VALUES.contains(&key));
    for flag in content.field(c"titleBlock").children() {
        if let Some(key) = flag.key().filter(|key| !TITLE_VALUES.contains(key)) {
            block.copy_value(key, flag);
        }
    }
    install_layout(plan, stock, layout).then(CString::default)
}

/// Replace every text value that is exactly this name.
fn rename_text(mut node: PlanEdit<'_>, old: &CStr, new: &CStr) {
    for i in 0..node.view().count() {
        let mut child = node.at(i);
        if matches!(child.view().kind(), ARRAY | OBJECT) {
            rename_text(child, old, new);
        } else if child.view().kind() == STRING && child.view().as_text() == old {
            child.replace_contents(json::Owned::text(new));
        }
    }
}

/// Why an item cannot be used in a project, if it cannot.
pub(super) fn unusable(kind: Kind, name: &CStr, content: PlanRef<'_>) -> Option<&'static str> {
    match kind {
        Kind::Macro => {
            if content.field(c"value").kind() != STRING {
                return Some("Rewrite this macro by hand to use it");
            }
            let mut row = json::Owned::empty_object();
            row.edit().set_text(c"name", name);
            row.edit().copy_field(content, c"value");
            let live = content.flag(smart_macros::LIVE);
            let value = string(content.text(c"value"));
            (designation(name)
                || !transferable_macro(row.view())
                || live && smart_macros::problem(&value).is_some())
            .then_some("This macro cannot be used in a plan")
        }
        Kind::Detail => (!checked_pack(content)).then_some("This detail is empty or damaged"),
        Kind::Template => {
            let plan = content.field(c"plan");
            (plan.kind() != OBJECT || plan.field(c"levels").count() == 0)
                .then_some("This template is damaged")
        }
        Kind::TitleBlock => {
            let (defaults, master) = (content.field(c"defaults"), content.field(c"master"));
            let wrong = |part: PlanRef<'_>, kind| !part.is_null() && part.kind() != kind;
            (content.kind() != OBJECT || wrong(defaults, OBJECT) || wrong(master, ARRAY))
                .then_some("This title block is damaged")
        }
        _ => (root(kind, content).kind() != OBJECT).then_some("This item is damaged"),
    }
}

/// Check an item from a file by opening it in a blank plan, which repairs or
/// drops anything a plan cannot hold. Nothing in the project is touched.
///
/// # Safety
/// The editor's catalog and preferences must be live.
pub(super) unsafe fn cleaned(
    stock: PlanRef<'_>,
    kind: Kind,
    name: &CStr,
    content: PlanRef<'_>,
) -> Option<json::Owned> {
    if unusable(kind, name, content).is_some() {
        return None;
    }
    match kind {
        // The transfer checks and links details itself.
        Kind::Macro | Kind::Detail => return content.duplicate(),
        Kind::Template => {
            let plan = content.field(c"plan").duplicate()?;
            // SAFETY: the plan is a detached copy with no other owner.
            unsafe { PreviewDocument::load(plan) }?;
            return content.duplicate();
        }
        _ => {}
    }
    let mut plan = blank_drawing(stock, false).duplicate()?;
    let wall = match kind {
        Kind::WallType => Some(name),
        Kind::Assembly => Some(content.field(c"wallTypes").at(0).text(c"name")),
        _ => None,
    };
    if let Some(name) = wall {
        // Keep the standard types, and leave room for a full list.
        plan.edit().field(c"wallTypes").retain_rows(|row| !same_name(row.text(c"name"), name));
    }
    let place = Place {
        level: plan.view().field(c"levels").at(0).id().to_owned(),
        at: V::default(),
    };
    let key = put(plan.edit(), stock, kind, name, content.duplicate()?, None, &place)?;
    // SAFETY: as above.
    let doc = unsafe { PreviewDocument::load(plan) }?;
    let from = Source {
        stock,
        catalog: PlanRef::empty(),
        plan: doc.drawing(),
        templates: PlanRef::empty(),
    };
    extract(from, kind, &key)
}
