use crate::*;
use std::ffi::{CStr, CString};

const ROOT_NAMES: [&CStr; 2] = [c"Core Catalogs", c"User Catalog"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum AssetSource {
    Object = LIB_OBJECT,
    Style = LIB_STYLE,
    Material = LIB_MATERIAL,
    Custom = LIB_CUSTOM,
    User = LIB_USER,
}

impl AssetSource {
    const ALL: [Self; 5] = [
        Self::Object,
        Self::Style,
        Self::Material,
        Self::Custom,
        Self::User,
    ];

    fn from_id(source: i32) -> Option<Self> {
        match source {
            LIB_OBJECT => Some(Self::Object),
            LIB_STYLE => Some(Self::Style),
            LIB_MATERIAL => Some(Self::Material),
            LIB_CUSTOM => Some(Self::Custom),
            LIB_USER => Some(Self::User),
            _ => None,
        }
    }

    fn prefix(self) -> &'static CStr {
        match self {
            Self::Object => c"obj",
            Self::Style => c"open",
            _ => c"mat",
        }
    }

    fn kind(self, item: PlanRef<'_>) -> &'static CStr {
        match self {
            Self::Object => c"object",
            Self::Style if item.is(c"kind", c"door") => c"door",
            Self::Style if item.is(c"kind", c"window") => c"window",
            Self::Style => c"doorway opening",
            _ => c"material",
        }
    }

    // Paths are stable preference keys. Presentation labels belong only
    // in the search text and folder headings.
    pub(crate) fn path(self, item: PlanRef<'_>) -> Option<CString> {
        if item.is_null() {
            return None;
        }
        let category = clean_category(item.text(c"category"));
        let slash = category
            .iter()
            .position(|&c| c == b'/')
            .unwrap_or(category.len());
        let (head, tail) = category.split_at(slash);
        let folder;
        let mut user = matches!(self, Self::Custom | Self::User);
        let (group, rest): (&[u8], &[u8]) = match self {
            Self::Object => match head {
                b"Cabinets" | b"Electrical" | b"Fireplaces" | b"Structure" | b"Mechanical"
                | b"Stairs" => (b"Architectural", &category),
                b"Appliances" | b"Furniture" | b"Lighting" | b"Decor" => (b"Interiors", &category),
                b"Plumbing" => (b"Interiors/Bath and Kitchen Fixtures", tail),
                b"Plants" | b"Outdoor" => (b"Exteriors", &category),
                b"Shapes" => (b"Shapes", tail),
                b"" => (b"Other", b"Other"),
                _ => (b"Other", &category),
            },
            Self::Style if matches!(head, b"Windows" | b"Doors") => (b"Architectural", &category),
            Self::Style if head == b"Openings" || item.is(c"kind", c"opening") => {
                (b"Architectural/Doorways", tail)
            }
            Self::Style if item.is(c"kind", c"window") => (b"Architectural/Windows", &category),
            Self::Style => (b"Architectural/Doors", &category),
            _ if head == b"My Materials" => {
                user = true;
                (b"Materials", tail)
            }
            _ if user && !item.text(c"folder").is_empty() => {
                folder = clean_category(item.text(c"folder"));
                (b"Materials", &folder)
            }
            _ if !user && category.is_empty() => (b"Materials", b"Other"),
            _ => (b"Materials", &category),
        };
        let mut path = if user {
            b"user/".to_vec()
        } else {
            b"core/".to_vec()
        };
        path.extend_from_slice(group);
        if !rest.is_empty() && !rest.starts_with(b"/") {
            path.push(b'/');
        }
        path.extend_from_slice(rest);
        if path.len() >= 1024 {
            return None;
        }
        CString::new(path).ok()
    }
}

fn asset_name(item: PlanRef<'_>, source: i32) -> &CStr {
    item.text(if source == LIB_STYLE {
        c"label"
    } else {
        c"name"
    })
}

fn clean_category(raw: &CStr) -> Vec<u8> {
    let mut out = Vec::new();
    for &byte in raw.to_bytes() {
        if out.len() == 766 {
            break;
        }
        if byte == b'/' {
            while out.last() == Some(&b' ') {
                out.pop();
            }
        }
        if matches!(byte, b' ' | b'/') && (out.is_empty() || out.last() == Some(&b'/')) {
            continue;
        }
        out.push(byte);
    }
    while matches!(out.last(), Some(b' ' | b'/')) {
        out.pop();
    }
    out
}

fn path_term(input: &[u16]) -> Vec<u16> {
    let mut term = Vec::with_capacity(input.len());
    for &ch in input {
        if ch == 47 {
            while term.last().copied().is_some_and(wide_space) {
                term.pop();
            }
        } else if wide_space(ch) && (term.is_empty() || term.last() == Some(&47)) {
            continue;
        }
        term.push(ch);
    }
    while term.last().copied().is_some_and(wide_space) {
        term.pop();
    }
    term
}

fn after_spaces(mut value: &[u16]) -> &[u16] {
    while value.first().copied().is_some_and(wide_space) {
        value = &value[1..];
    }
    value
}

struct CatalogSearch {
    words: Vec<u16>,
    folder: Vec<u16>,
}

impl CatalogSearch {
    fn new(item: PlanRef<'_>, source: AssetSource, path: &CStr, unit: i32) -> Self {
        let path = path.to_bytes();
        let slash = path.iter().position(|&byte| byte == b'/');
        let sub = slash.map_or(&[][..], |pos| &path[pos..]);
        let root = ROOT_NAMES[usize::from(path.starts_with(b"user"))];
        let mut folder = root.to_bytes().to_vec();
        folder.extend_from_slice(&sub[..sub.len().min(4095 - folder.len())]);
        let folder = CString::new(folder).unwrap_or_default();
        let mut folder: Vec<_> = windows_units(&folder).collect();
        if folder.len() >= 1536 {
            folder.clear();
        }

        let code = if source == AssetSource::Style {
            opening_size_text(item.field(c"defaults"), unit)
        } else {
            CString::default()
        };
        let mut text = Vec::new();
        for (i, part) in [
            asset_name(item, source as i32).to_bytes(),
            slash.map_or(path, |pos| &path[pos + 1..]),
            source.kind(item).to_bytes(),
            item.id().to_bytes(),
            code.as_bytes(),
            item.text(c"collection").to_bytes(),
            item.text(c"creator").to_bytes(),
        ]
        .into_iter()
        .enumerate()
        {
            if text.len() == 4095 {
                break;
            }
            if i > 0 {
                text.push(b' ');
            }
            text.extend_from_slice(&part[..part.len().min(4095 - text.len())]);
        }
        for keyword in item.field(c"keywords").children() {
            if text.len() + 2 >= 4096 {
                break;
            }
            let word = keyword.as_text().to_bytes();
            text.push(b' ');
            text.extend_from_slice(&word[..word.len().min(4095 - text.len())]);
        }
        let text = CString::new(text).unwrap_or_default();
        let words = windows_units(&text)
            .map(|ch| if ch == 47 { 32 } else { ch })
            .collect();
        Self { words, folder }
    }

    fn matches(&self, query: &[u16]) -> bool {
        let mut rest = wide_content(query);
        while !rest.is_empty() {
            if wide_space(rest[0]) || rest[0] == 59 {
                rest = &rest[1..];
                continue;
            }
            let mut path = false;
            if rest.len() >= 4
                && rest.iter().take(4).zip(b"path").all(|(&ch, &expected)| {
                    ch == u16::from(expected) || ch == u16::from(expected.to_ascii_uppercase())
                })
            {
                if let Some(tail) = after_spaces(&rest[4..]).strip_prefix(&[58]) {
                    rest = after_spaces(tail);
                    path = true;
                }
            }
            let quoted = rest.first() == Some(&34);
            if quoted {
                rest = &rest[1..];
            }
            let end = rest
                .iter()
                .position(|&ch| {
                    if quoted {
                        ch == 34
                    } else {
                        ch == 59 || (!path && wide_space(ch))
                    }
                })
                .unwrap_or(rest.len());
            if end >= 512 {
                return false;
            }
            let (term, tail) = rest.split_at(end);
            rest = if quoted && !tail.is_empty() {
                &tail[1..]
            } else {
                tail
            };
            let found = if path {
                SearchLocale::Invariant.contains(&self.folder, &path_term(term))
            } else {
                SearchLocale::Invariant.contains(&self.words, term)
            };
            if !found {
                return false;
            }
        }
        true
    }
}

pub(crate) fn catalog_matches(
    item: PlanRef<'_>,
    source: AssetSource,
    path: &CStr,
    query: &[u16],
    unit: i32,
) -> bool {
    wide_content(query).is_empty() || CatalogSearch::new(item, source, path, unit).matches(query)
}

/// # Safety
/// Supply a readable item and 1024 writable bytes for the path.
#[no_mangle]
pub unsafe extern "C" fn library_path(item: *mut Json, source: i32, path: *mut i8) -> bool {
    let Some(source) = AssetSource::from_id(source) else {
        return false;
    };
    if path.is_null() {
        return false;
    }
    let Some(text) = source.path(unsafe { PlanRef::from_raw(item) }) else {
        return false;
    };
    let bytes = text.as_bytes_with_nul();
    // SAFETY: construction capped the terminated label at 1024 bytes.
    unsafe {
        path.copy_from_nonoverlapping(bytes.as_ptr().cast(), bytes.len());
    }
    true
}

/// # Safety
/// On the editor thread, supply a readable catalog item, terminated UTF-8
/// path and terminated UTF-16 query. Null or empty queries match everything.
#[no_mangle]
pub unsafe extern "C" fn library_match(
    item: *mut Json,
    source: i32,
    path: *mut i8,
    query: *mut u16,
) -> bool {
    let query = unsafe { wide_units(query) };
    if query.is_empty() {
        return true;
    }
    let Some(source) = AssetSource::from_id(source) else {
        return false;
    };
    if item.is_null() || path.is_null() {
        return false;
    }
    // SAFETY: the original ABI lends all inputs through the synchronous search.
    unsafe {
        catalog_matches(
            PlanRef::from_raw(item),
            source,
            CStr::from_ptr(path),
            query,
            plan_units(PlanRef::from_raw(plan())),
        )
    }
}

impl AssetSource {
    fn replacement_group(self) -> Option<&'static CStr> {
        match self {
            Self::Object => Some(c"objects"),
            Self::Style => Some(c"openings"),
            _ => None,
        }
    }
}

/// # Safety
/// The editor can read its plan for the duration of this query.
unsafe fn replaceable(source: i32) -> i32 {
    if !editor_available() {
        return 0;
    }
    can_replace(unsafe { PlanRef::from_raw(plan()) }, source)
}

fn can_replace(drawing: PlanRef<'_>, source: i32) -> i32 {
    let objects = drawing.field(c"objects");
    let openings = drawing.field(c"openings");
    (0..selection_count())
        .filter(|&i| {
            let key = selected_at(i);
            ((source < 0 || source == LIB_OBJECT) && objects.child_index(key).is_some())
                || ((source < 0 || source == LIB_STYLE) && openings.child_index(key).is_some())
        })
        .count() as i32
}

fn assign_object(mut object: PlanEdit, item: PlanRef, level: PlanRef) {
    object.set_text(c"catalogId", item.id());
    let mut size = ObjectDimensions::read(item);
    if item.is(c"mount", c"ceiling") && !level.is_null() {
        size.elevation = fmax(0., level.num(c"height") - size.height);
    }
    size.apply(object.reborrow());
    if let Some(props) = item.field(c"defaultProps").duplicate() {
        object.replace(c"props", props);
    } else {
        object.unset(c"props");
    }
    object.unset(c"label");
}

fn assign_opening(mut opening: PlanEdit, style: PlanRef) {
    let kind = style.text(c"kind");
    if !opening.view().is(c"kind", kind) {
        let defaults = style.field(c"defaults");
        opening.set_number(c"height", defaults.num(c"height"));
        opening.set_number(
            c"sill",
            if kind == c"door" {
                0.
            } else {
                defaults.num(c"sill")
            },
        );
    }
    opening.set_text(c"style", style.id());
    opening.set_text(c"kind", kind);
}

/// Preserve the back of an object placed against the face of a wall.
fn aligned_position(walls: PlanRef, object: PlanRef, depth: f64) -> Option<V> {
    let angle = object.num(c"rotation");
    let normal = v(-sin(angle), cos(angle));
    let back = sub(object.xy(), mul(normal, object.num(c"depth") * 0.5));
    for wall in walls.children() {
        if !wall.is(c"levelId", object.text(c"levelId")) {
            continue;
        }
        let a = wall.point(c"a");
        let d = wall.direction();
        let along = dot(sub(back, a), d);
        if along <= 0. || along >= dot(d, d) {
            continue;
        }
        let gap = dist(back, closest(back, a, wall.point(c"b"))) - wall.num(c"thickness") * 0.5;
        if gap.abs() <= 1.5 {
            let next = add(back, mul(normal, depth * 0.5));
            return Some(v(round(next.x * 100.) / 100., round(next.y * 100.) / 100.));
        }
    }
    None
}

fn replace_rows(
    mut drawing: PlanEdit,
    item: PlanRef,
    source: AssetSource,
    selection: &[*mut Json],
) -> i32 {
    if item.id().is_empty() {
        return 0;
    }
    let Some(group) = source.replacement_group() else {
        return 0;
    };
    let Some([mut rows, levels, walls]) = drawing.split_fields([group, c"levels", c"walls"]) else {
        return 0;
    };
    let mut total = 0;
    for &key in selection {
        let Some(index) = rows.view().child_index(key) else {
            continue;
        };
        let mut row = rows.at(index);
        if source == AssetSource::Style {
            assign_opening(row, item);
        } else {
            let level = levels.view().find_id(row.view().text(c"levelId"));
            if let Some(position) = aligned_position(walls.view(), row.view(), item.num(c"depth")) {
                row.set_xy(position);
            }
            assign_object(row, item, level);
        }
        total += 1;
    }
    total
}

/// # Safety
/// The editor owns the current drawing exclusively during replacement.
/// Copy the source first, since a native reference can be a selected row.
unsafe fn replace_selected(item: PlanRef, source: AssetSource) -> i32 {
    let Some(source_item) = item.duplicate() else {
        return 0;
    };
    let keys: Vec<_> = (0..selection_count()).map(|i| selected_at(i)).collect();
    replace_rows(
        unsafe { PlanEdit::from_raw(plan()) },
        source_item.view(),
        source,
        &keys,
    )
}

/// # Safety
/// The source must be null or readable, and the drawing must be editable
/// on the editor thread. Retired selection identities are ignored.
#[no_mangle]
pub unsafe extern "C" fn replace_from_library(item: *mut Json, source: i32) -> i32 {
    if !editor_available() || item.is_null() {
        return 0;
    }
    let Some(kind) = AssetSource::from_id(source) else {
        return 0;
    };
    unsafe { replace_selected(PlanRef::from_raw(item), kind) }
}

fn asset_drawing(
    library: PlanRef,
    drawing: PlanRef,
    item: PlanRef,
    source: AssetSource,
    elevation: bool,
    placement: Option<PlanRef>,
) -> Option<PreviewDrawing> {
    if item.is_null() {
        return None;
    }
    let mut model = library
        .field(c"templates")
        .at(0)
        .field(c"plan")
        .duplicate()?;
    let level = model.view().field(c"levels").at(0);
    if level.is_null() {
        return None;
    }
    let floor = level.id().to_owned();
    let mut hosts = json::Owned::empty_object();
    match source {
        AssetSource::Style => {
            let draft = placement.unwrap_or_else(PlanRef::empty);
            let width = draft.number(c"width", item.field(c"defaults").number(c"width", 32.));
            let span = width + 24.;
            let wall_index = WallSpec::new(&floor, c"interior", 5.).insert(
                &mut model.edit(),
                v(0., 0.),
                v(span, 0.),
            )?;
            let index = model.view().field(c"openings").count();
            let height = {
                let mut plan = model.edit();
                let mut opening = plan.append_entity(c"openings", None);
                assign_opening(opening.reborrow(), item);
                if !draft.is_null() {
                    opening.set_number(c"height", draft.num(c"height"));
                    opening.set_number(c"sill", draft.num(c"sill"));
                }
                opening.set_number(c"width", width);
                if elevation {
                    opening.set_flag(c"showOpen3d", false);
                }
                opening.view().num(c"height") + opening.view().num(c"sill") + 8.
            };
            let mut wall = model.edit().into_field(c"walls").into_at(wall_index);
            let h = fmax(wall.view().num(c"height"), height);
            wall.set_number(c"height", h);
            hosts.edit().set_flag(wall.view().id(), true);
            let plan = model.view();
            let position = opening_position(
                plan,
                plan.field(c"walls").at(wall_index),
                plan.field(c"openings").at(index),
                span * 0.5,
            )?;
            position.apply(model.edit().into_field(c"openings").into_at(index));
        }
        AssetSource::Object => {
            let mut plan = model.edit();
            let index = plan.view().field(c"objects").count();
            plan.append_entity(c"objects", Some(&floor));
            let (mut objects, levels) = plan.field_with(c"objects", c"levels");
            let mut row = objects.at(index);
            if row.view().is_null() {
                return None;
            }
            row.set_xy(v(0., 0.));
            assign_object(row.reborrow(), item, levels.at(0));
            if let Some(options) = placement {
                if let Some(mut size) = ObjectDimensions::for_item(library, drawing, item) {
                    if options.has(c"width") {
                        size.width = options.num(c"width");
                    }
                    size.apply(row);
                }
            }
        }
        _ => return None,
    }
    Some(PreviewDrawing::new(model, hosts))
}

fn align_elevation(view: &mut SpecPreview) {
    view.yaw = 0.;
    view.pitch = 0.;
    let bounds = view.ground;
    let height = view.high - view.low;
    let extent = fmax(height, bounds.hi.x - bounds.lo.x);
    if extent > 0. {
        view.scale = hypot(dist(bounds.hi, bounds.lo), height) / extent;
    }
}

/// # Safety
/// The active catalog, drawing and placement options must be readable.
/// No pointers to any of them are stored in the new model.
unsafe fn prepare_asset(
    item: PlanRef,
    source: AssetSource,
    elevation: bool,
    placement: bool,
) -> Option<PreviewDrawing> {
    let preset = if placement && source == AssetSource::Style {
        // SAFETY: each opening preset is a new detached object.
        unsafe { json::Owned::take_root(opening_preset()) }
    } else {
        None
    };
    let options = match (placement, source) {
        (true, AssetSource::Style) => preset.as_ref().map(json::Owned::view),
        (true, AssetSource::Object) => Some(unsafe { PlanRef::from_raw(app().tool_options.get()) }),
        _ => None,
    };
    asset_drawing(
        unsafe { PlanRef::from_raw(scene_library().data) },
        unsafe { PlanRef::from_raw(plan()) },
        item,
        source,
        elevation,
        options,
    )
}

/// # Safety
/// The active catalog, item and placement options are readable throughout
/// preparation. Only the independent model is retained.
unsafe fn catalog_model(
    item: PlanRef,
    source: AssetSource,
    elevation: bool,
    placement: bool,
) -> ModelPreview {
    let Some(mut drawing) = (unsafe { prepare_asset(item, source, elevation, placement) }) else {
        return ModelPreview::default();
    };
    let mut view = SpecPreview::default();
    let ready = unsafe { drawing.measure(&mut view) };
    if ready && elevation {
        align_elevation(&mut view);
    }
    ModelPreview::new(drawing, view, ready)
}

/// # Safety
/// The preview is exclusively writable on the editor thread. The source
/// is readable until preparation finishes and may belong to the previous
/// model. The preview owns the prepared scene upon return.
#[no_mangle]
pub unsafe extern "C" fn preview_asset(
    preview: *mut SpecPreview,
    item: *mut Json,
    source: i32,
) -> bool {
    if !editor_available() || preview.is_null() || item.is_null() {
        return false;
    }
    let Some(kind) = AssetSource::from_id(source).filter(|s| s.replacement_group().is_some())
    else {
        return false;
    };
    let Some(mut drawing) = (unsafe { prepare_asset(PlanRef::from_raw(item), kind, false, false) })
    else {
        unsafe { preview_dispose(preview) };
        return false;
    };
    let mut view = SpecPreview::default();
    let ready = unsafe { drawing.measure(&mut view) };
    unsafe { drawing.publish(preview, view) };
    ready
}

const NODE_FOLDER: i32 = 0;
const NODE_COMMAND: i32 = 1;
const NODE_ASSET: i32 = 2;
const NODE_FLOOR: i32 = 3;
const NODE_CAMERA: i32 = 4;
const NODE_PATH: i32 = 5;
const NODE_LAYER: i32 = 6;
const NODE_STEP: i32 = 7;
const NODE_SHEET: i32 = 8;
const NODE_LIST: i32 = 9;
const NODE_LAYER_SET: i32 = 10;
const NODE_ENTITY: i32 = 11;
const NODE_SCHEDULE: i32 = 12;
const NODE_FIELD: i32 = 13;
const NODE_COST: i32 = 14;
const NODE_INFO: i32 = 15;
const B_SEARCH: i32 = 1;
const B_TREE: i32 = 2;
const B_PREVIEW: i32 = 3;
const B_INFO: i32 = 4;
const B_HOME: i32 = 5;
const B_FILTER: i32 = 6;
const B_USE: i32 = 7;
const B_MORE: i32 = 8;
const B_FAV: i32 = 9;
const B_STATUS: i32 = 10;
const B_SLIDER: i32 = 11;
const B_ACTIVE: i32 = 12;
const B_PAINT: i32 = 13;
const B_PICK: i32 = 14;
const B_COPY: i32 = 15;
const B_SCOPE: i32 = 16;
const B_ONLY: i32 = 17;
const B_MATCH: i32 = 18;
const B_BLEND: i32 = 19;
const B_NEW: i32 = 20;
const B_IMPORT: i32 = 21;
const B_PLAN: i32 = 22;
const B_DEFAULT: i32 = 23;
const B_RECENT: i32 = 24;
const SWATCH_PIXELS: i32 = 26;
const RECENT_SWATCHES: i32 = 9;
#[derive(Default)]
struct FinishStrip {
    pub active: *mut c_void,
    pub paint: *mut c_void,
    pub pick: *mut c_void,
    pub edit: *mut c_void,
    pub scope: *mut c_void,
    pub only: *mut c_void,
    pub match_: *mut c_void,
    pub blend: *mut c_void,
    pub make: *mut c_void,
    pub load: *mut c_void,
    pub plan0: *mut c_void,
    pub restore: *mut c_void,
    pub recent: [*mut c_void; 9],
    count: Cell<i32>,
    icons: RefCell<Option<Rc<FinishImages>>>,
    stamp: Cell<u64>,
    used: Cell<bool>,
    uses: RefCell<Option<Rc<json::Owned>>>,
    revision: Cell<u64>,
}
const B_PREV_KEY: i32 = 40;
const B_BACK: i32 = 41;
const B_AHEAD: i32 = 42;
const B_NEXT_KEY: i32 = 43;
const B_RESTART: i32 = 44;
const B_PLAY: i32 = 45;
const B_DEFINE: i32 = 46;
const B_CAMERA: i32 = 47;
const B_RECORD: i32 = 48;
const B_EDIT_KEY: i32 = 49;
const B_KEY_LIST: i32 = 50;
const B_RESULTS: i32 = 60;
const B_PREVIOUS: i32 = 61;
const B_FORWARD: i32 = 62;
const B_STARRED: i32 = 63;
const B_MODE: i32 = 64;
const B_SUBFOLDERS: i32 = 65;
const B_PLANTS: i32 = 66;
const B_PARAMETER: i32 = 67;
const B_TERMS: i32 = 68;
const B_SPLIT0: i32 = 69;
const B_SPLIT1: i32 = 70;
const B_FOLDERS_TITLE: i32 = 71;
const B_RESULTS_TITLE: i32 = 72;
const CATALOG_ICONS: i32 = 256;
const CATALOG_TILE: i32 = 56;
const CATALOG_SMALL: i32 = 18;
const CATALOG_TREE: i32 = 36;
const CATALOG_HISTORY: usize = 50;
const CATALOG_TERMS: usize = 16;
const PANEL_ROWS: usize = 4096;

#[derive(Clone)]
struct CatalogVisit {
    folder: CString,
    favorites: bool,
    terms: Vec<CString>,
}

#[derive(Default)]
struct CatalogNavigation {
    terms: Vec<CString>,
    visits: std::collections::VecDeque<CatalogVisit>,
    cursor: Option<usize>,
}

impl CatalogNavigation {
    fn remember(&mut self, folder: &CStr, favorites: bool) {
        self.visits.truncate(self.cursor.map_or(0, |i| i + 1));
        if self.visits.len() >= CATALOG_HISTORY {
            self.visits.pop_front();
        }
        self.visits.push_back(CatalogVisit {
            folder: folder.into(),
            favorites,
            terms: self.terms.clone(),
        });
        self.cursor = self.visits.len().checked_sub(1);
    }

    fn position(&self, delta: i32) -> Option<usize> {
        let index = self.cursor?.checked_add_signed(delta as isize)?;
        (index < self.visits.len()).then_some(index)
    }

    fn go(&mut self, delta: i32) -> Option<(CString, bool)> {
        let index = self.position(delta)?;
        let visit = self.visits.get(index)?;
        self.cursor = Some(index);
        self.terms.clone_from(&visit.terms);
        Some((visit.folder.clone(), visit.favorites))
    }

    fn remove(&mut self, index: i32) {
        if let Ok(i) = usize::try_from(index) {
            if i < self.terms.len() {
                self.terms.remove(i);
            }
        }
    }

    fn push(&mut self, query: &[u16]) -> bool {
        let term = after_spaces(wide_content(query));
        let Some(last) = term.iter().rposition(|&ch| !wide_space(ch)) else {
            return false;
        };
        if last >= 511 || self.terms.len() >= CATALOG_TERMS {
            return false;
        }
        let Ok(text) = CString::new(String::from_utf16_lossy(&term[..=last])) else {
            return false;
        };
        if !self.terms.contains(&text) {
            self.terms.push(text);
        }
        true
    }

    fn searches(&self) -> Vec<Vec<u16>> {
        self.terms
            .iter()
            .map(|s| windows_units(s).collect())
            .collect()
    }
}

// Numeric control data identifies both a specific population of the
// control and one row. Delayed notifications for replaced rows are stale.
fn row_tag(generation: u32, index: usize) -> Option<i64> {
    if index >= PANEL_ROWS {
        return None;
    }
    control_tag(generation, index)
}

fn row_index(tag: i64, generation: u32, len: usize) -> Option<usize> {
    control_index(tag, generation, len.min(PANEL_ROWS))
}

#[derive(Clone, Copy)]
struct CatalogDrag {
    first: usize,
    second: usize,
    start: [f64; 3],
    pixels: [i32; 3],
    y: i32,
}

impl CatalogDrag {
    fn begin(sid: u64, y: i32, start: [f64; 3], pixels: [i32; 3]) -> Option<Self> {
        let mut panes = (0..3).filter(|&i| pixels[i] > 0);
        let first = panes.nth(usize::try_from(sid).ok()?)?;
        let second = panes.next()?;
        Some(Self {
            first,
            second,
            start,
            pixels,
            y,
        })
    }

    fn move_by(self, delta: i32) -> [f64; 3] {
        let mut size = self.start;
        let span = f64::from(self.pixels[self.first]) + f64::from(self.pixels[self.second]);
        if span < 120. {
            return size;
        }
        let share =
            (f64::from(self.pixels[self.first]) + f64::from(delta)).clamp(60., span - 60.) / span;
        let total = size[self.first] + size[self.second];
        size[self.first] = share * total;
        size[self.second] = (1. - share) * total;
        size
    }
}

#[derive(Default)]
struct CatalogPane {
    list: *mut c_void,
    previous: *mut c_void,
    forward: *mut c_void,
    starred: *mut c_void,
    mode: *mut c_void,
    subfolders: *mut c_void,
    plants: *mut c_void,
    parameter: *mut c_void,
    terms: *mut c_void,
    split: [*mut c_void; 2],
    folders_title: *mut c_void,
    results_title: *mut c_void,
    items: RefCell<Option<Rc<[AssetEntry]>>>,
    navigation: RefCell<CatalogNavigation>,
    generation: Cell<u32>,
    folders: Cell<bool>,
    results: Cell<bool>,
    tiles: Cell<bool>,
    forced: Cell<bool>,
    size: Cell<[f64; 3]>,
    sizes: Cell<[i32; 3]>,
    drag: Cell<Option<CatalogDrag>>,
}

impl CatalogPane {
    fn term_count(&self) -> i32 {
        self.navigation.borrow().terms.len() as i32
    }
    fn count(&self) -> usize {
        self.items.borrow().as_ref().map_or(0, |v| v.len())
    }
    fn can_go(&self, delta: i32) -> bool {
        self.navigation.borrow().position(delta).is_some()
    }
}

/// The list views use LVS_SHAREIMAGELISTS. The panel retains one owner
/// until the list is detached, and active drawing callbacks keep a clone.
struct BrowserImages(std::ptr::NonNull<c_void>);

impl BrowserImages {
    fn new(side: i32, capacity: i32, grow: i32) -> Option<Self> {
        if !(1..=112).contains(&side) || !(0..=PANEL_ROWS as i32).contains(&capacity) {
            return None;
        }
        // SAFETY: supported sizes with independent 32-bit image storage.
        std::ptr::NonNull::new(unsafe { ImageList_Create(side, side, 32, capacity, grow) })
            .map(Self)
    }

    fn fixed(side: i32) -> Option<Self> {
        let list = Self::new(side, CATALOG_ICONS, 1)?;
        // SAFETY: this new list has not yet been shared with a control.
        (unsafe { ImageList_SetImageCount(list.handle(), CATALOG_ICONS as u32) } != 0)
            .then_some(list)
    }

    fn handle(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    fn add(&self, bitmap: &OwnedBitmap) -> Option<usize> {
        // SAFETY: the list copies the unselected bitmap before returning.
        usize::try_from(unsafe { ImageList_Add(self.handle(), bitmap.handle(), null_mut()) }).ok()
    }

    fn replace(&self, slot: usize, bitmap: &OwnedBitmap) -> bool {
        if slot >= CATALOG_ICONS as usize {
            return false;
        }
        // SAFETY: both the list and the bitmap are live on this thread.
        unsafe { ImageList_Replace(self.handle(), slot as i32, bitmap.handle(), null_mut()) != 0 }
    }
}

impl Drop for BrowserImages {
    fn drop(&mut self) {
        // SAFETY: the last owner releases the independent native list.
        unsafe {
            ImageList_Destroy(self.handle());
        }
    }
}

struct ThumbnailSlots {
    hashes: [Option<u64>; CATALOG_ICONS as usize],
    next: usize,
}

impl Default for ThumbnailSlots {
    fn default() -> Self {
        Self {
            hashes: [None; CATALOG_ICONS as usize],
            next: 0,
        }
    }
}

impl ThumbnailSlots {
    fn lookup(&self, stamp: u64) -> Option<usize> {
        self.hashes.iter().position(|&key| key == Some(stamp))
    }

    fn reserve(&mut self) -> usize {
        let slot = self.next;
        self.next = (self.next + 1) % self.hashes.len();
        self.hashes[slot] = None;
        slot
    }
}

struct Thumbnails {
    large: BrowserImages,
    small: Option<BrowserImages>,
    slots: RefCell<ThumbnailSlots>,
}

impl Thumbnails {
    fn new(list: bool) -> Option<Rc<Self>> {
        let large =
            BrowserImages::fixed(thumbnail_px(if list { CATALOG_TILE } else { CATALOG_TREE }))?;
        let small = if list {
            Some(BrowserImages::fixed(thumbnail_px(CATALOG_SMALL))?)
        } else {
            None
        };
        Some(Rc::new(Self {
            large,
            small,
            slots: RefCell::default(),
        }))
    }

    fn insert(&self, stamp: u64, big: &OwnedBitmap, small: Option<&OwnedBitmap>) -> Option<i32> {
        let slot = self.slots.borrow_mut().reserve();
        if !self.large.replace(slot, big) {
            return None;
        }
        if let Some(list) = &self.small {
            if !list.replace(slot, small?) {
                return None;
            }
        }
        self.slots.borrow_mut().hashes[slot] = Some(stamp);
        Some(slot as i32)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ThumbnailRequest {
    generation: u32,
    row: i32,
}

#[derive(Default)]
struct CatalogImages {
    cache: Option<Rc<Thumbnails>>,
    pending: std::collections::VecDeque<ThumbnailRequest>,
}

impl CatalogImages {
    /// Return true only for the transition that needs to start the timer.
    fn enqueue(&mut self, request: ThumbnailRequest) -> bool {
        if !(0..PANEL_ROWS as i32).contains(&request.row)
            || self.pending.len() >= CATALOG_ICONS as usize
            || self.pending.contains(&request)
        {
            return false;
        }
        self.pending.push_back(request);
        self.pending.len() == 1
    }
}

struct FinishImages {
    list: BrowserImages,
    slots: RefCell<ThumbnailSlots>,
}

impl FinishImages {
    fn new(side: i32) -> Option<Rc<Self>> {
        Some(Rc::new(Self {
            list: BrowserImages::new(side, 16, 16)?,
            slots: RefCell::default(),
        }))
    }

    fn clear(&self) {
        // SAFETY: the strip owns this list. The special slot -1 clears it.
        unsafe {
            ImageList_Remove(self.list.handle(), -1);
        }
        self.slots.replace(ThumbnailSlots::default());
    }

    fn insert(&self, stamp: u64, bitmap: &OwnedBitmap) -> Option<i32> {
        // SAFETY: the active paint callback retains this image list.
        let count = unsafe { ImageList_GetImageCount(self.list.handle()) };
        if count < 0 || count > CATALOG_ICONS {
            return None;
        }
        let slot = if count < CATALOG_ICONS {
            self.list.add(bitmap)?
        } else {
            let i = self.slots.borrow_mut().reserve();
            if !self.list.replace(i, bitmap) {
                return None;
            }
            i
        };
        *self.slots.borrow_mut().hashes.get_mut(slot)? = Some(stamp);
        Some(slot as i32)
    }
}

struct Browser {
    pub host: *mut c_void,
    pub search: *mut c_void,
    pub tree: *mut c_void,
    pub preview: *mut c_void,
    pub info: *mut c_void,
    pub home: *mut c_void,
    pub filter: *mut c_void,
    pub use_: *mut c_void,
    pub more: *mut c_void,
    pub favorite: *mut c_void,
    pub status: *mut c_void,
    pub slider: *mut c_void,
    pub layer_grid: *mut c_void,
    pub dpi: i32,
    pub index: i32,
    pub level: i32,
    pub view: i32,
    pub tool: i32,
    pub variant: i32,
    pub open_views: i32,
    pub open_page: i32,
    pub file_stamp: u32,
    pub revision: u64,
    pub catalog_stamp: u64,
    pub selection_stamp: u64,
    pub generation: u32,
    pub filling: bool,
    pub visible: bool,
    pub favorites: bool,
    pub deep: bool,
    pub show_preview: bool,
    pub show_details: bool,
    pub selected: [i8; 1024],
    pub filter_path: [i8; 1024],
    pub active_item: [i8; 512],
    pub query: [u16; 512],
    rows: Option<json::Owned>,
    tree_generation: u32,
    history: Option<HistoryPosition>,
    pub handles: Vec<*mut c_void>,
    pub ticket: u64,
    model: ModelPreview,
    map: Option<Rc<BrowserMaterial>>,
    strip: Option<Rc<FinishStrip>>,
    catalog: Option<Rc<CatalogPane>>,
    pub pictures: CatalogImages,
    pub child_list: *mut c_void,
    pub value: *mut c_void,
    pub option: *mut c_void,
    pub placement: i32,
    pub defaults_key: [i8; 64],
    pub tool_stamp: u64,
    fields: Option<json::Owned>,
    pub key_list: *mut c_void,
    pub preview_shown: bool,
    pub preview_mode: i32,
    pub moved: bool,
    pub tracking: bool,
    pub previous: tagPOINT,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            host: Default::default(),
            search: Default::default(),
            tree: Default::default(),
            preview: Default::default(),
            info: Default::default(),
            home: Default::default(),
            filter: Default::default(),
            use_: Default::default(),
            more: Default::default(),
            favorite: Default::default(),
            status: Default::default(),
            slider: Default::default(),
            layer_grid: Default::default(),
            dpi: Default::default(),
            index: Default::default(),
            level: Default::default(),
            view: Default::default(),
            tool: Default::default(),
            variant: Default::default(),
            open_views: Default::default(),
            open_page: Default::default(),
            file_stamp: Default::default(),
            revision: Default::default(),
            catalog_stamp: Default::default(),
            selection_stamp: Default::default(),
            generation: Default::default(),
            filling: Default::default(),
            visible: Default::default(),
            favorites: Default::default(),
            deep: Default::default(),
            show_preview: Default::default(),
            show_details: Default::default(),
            selected: [0; 1024],
            filter_path: [0; 1024],
            active_item: [0; 512],
            query: [0; 512],
            rows: Default::default(),
            tree_generation: 0,
            history: None,
            handles: Default::default(),
            ticket: Default::default(),
            model: Default::default(),
            map: Default::default(),
            strip: Default::default(),
            catalog: Default::default(),
            pictures: Default::default(),
            child_list: Default::default(),
            value: Default::default(),
            option: Default::default(),
            placement: Default::default(),
            defaults_key: [0; 64],
            tool_stamp: Default::default(),
            fields: Default::default(),
            key_list: Default::default(),
            preview_shown: Default::default(),
            preview_mode: Default::default(),
            moved: Default::default(),
            tracking: Default::default(),
            previous: Default::default(),
        }
    }
}

impl Browser {
    fn handle(&self, index: i32) -> *mut c_void {
        self.handles
            .get(index as usize)
            .copied()
            .unwrap_or(null_mut())
    }

    fn store_handle(&mut self, index: usize, handle: *mut c_void) {
        if index >= 4096 {
            return;
        }
        if index == 0 {
            self.handles.clear();
        }
        if index >= self.handles.len() {
            self.handles.resize(index + 1, null_mut());
        }
        self.handles[index] = handle;
    }
}

impl Browser {
    fn property_table(&self) -> PlanRef<'_> {
        self.fields
            .as_ref()
            .map_or_else(PlanRef::empty, |table| table.view())
    }
}

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
struct Panel {
    ticket: u64,
    state: Cell<Browser>,
    route: RefCell<Option<Rc<PanelWalk>>>,
    resume: RefCell<Option<(std::ffi::CString, f64)>>,
    preview_epoch: Cell<u64>,
    property_epoch: Cell<u64>,
    palette: PalettePane,
    applying: Cell<bool>,
}

type Panels = [Option<Rc<Panel>>; PANEL_COUNT as usize];
thread_local! {
    static PANELS:RefCell<Panels>=const {RefCell::new([const {None};PANEL_COUNT as usize])};
    static NEXT_TICKET:Cell<u64>=const {Cell::new(1)};
    static CLOSING_PANELS:Cell<bool>=const {Cell::new(false)};
}

fn panel(index: i32) -> Option<Rc<Panel>> {
    PANELS.with_borrow(|panels| panels.get(index as usize)?.clone())
}

// A ticket identifies one registration, even after the panel is reopened
// in the same slot. Windows never retains the address of a Rust record.
fn registered_panel(ticket: u64) -> Option<Rc<Panel>> {
    PANELS.with_borrow(|panels| {
        panels
            .iter()
            .flatten()
            .find(|p| p.ticket == ticket)
            .cloned()
    })
}

fn register_panel(index: i32) -> Option<Rc<Panel>> {
    if CLOSING_PANELS.get() {
        return None;
    }
    PANELS.with_borrow_mut(|panels| {
        let slot = panels.get_mut(index as usize)?;
        if slot.is_some() {
            return None;
        }
        let ticket = NEXT_TICKET.get();
        NEXT_TICKET.set(ticket.checked_add(1)?);
        let mut browser = Browser::default();
        browser.ticket = ticket;
        browser.index = index;
        browser.filling = true;
        let owner = Rc::new(Panel {
            ticket,
            state: Cell::new(browser),
            route: RefCell::default(),
            resume: RefCell::default(),
            preview_epoch: Cell::new(0),
            property_epoch: Cell::new(0),
            palette: PalettePane::default(),
            applying: Cell::new(false),
        });
        *slot = Some(Rc::clone(&owner));
        Some(owner)
    })
}

fn unregister_panel(index: i32, ticket: u64) {
    let previous = PANELS.with_borrow_mut(|panels| {
        let slot = panels.get_mut(index as usize)?;
        if slot.as_ref()?.ticket != ticket {
            return None;
        }
        slot.take()
    });
    std::mem::drop(previous);
}

#[test]
fn browser_registration_expires_before_callback_storage() {
    assert!(register_panel(-1).is_none());
    assert!(register_panel(PANEL_COUNT).is_none());
    let owner = register_panel(0).unwrap();
    let callback = registered_panel(owner.ticket).unwrap();
    let first = PreviewUpdate::begin(owner.state.as_ptr()).unwrap();
    let second = PreviewUpdate::begin(owner.state.as_ptr()).unwrap();
    assert!(!first.current() && second.current());
    assert!(register_panel(0).is_none());
    unregister_panel(0, owner.ticket);
    let replacement = register_panel(0).unwrap();
    assert!(!second.current());
    assert!(registered_panel(owner.ticket).is_none());
    assert!(Rc::ptr_eq(&owner, &callback));
    unregister_panel(0, owner.ticket);
    assert!(Rc::ptr_eq(&panel(0).unwrap(), &replacement));
    unregister_panel(0, replacement.ticket);
}

#[test]
fn browser_rows_have_a_hard_limit_and_restart_without_stale_handles() {
    let mut browser = Browser::default();
    let marker = std::ptr::dangling_mut();
    browser.store_handle(4095, marker);
    browser.store_handle(4096, marker);
    assert!(browser.handle(-1).is_null());
    assert_eq!(browser.handle(4095), marker);
    assert!(browser.handle(4096).is_null());
    browser.store_handle(0, marker);
    assert!(browser.handle(4095).is_null());
}

fn asset_panel(p: i32) -> bool {
    return p == P_BROWSER || p == P_MATERIALS || p == P_LIBRARY || p == P_OPENINGS;
}

fn doc_panel(p: i32) -> bool {
    return p == P_PROJECT || p == P_WALK || p == P_CAMERAS;
}

fn has_preview(p: i32) -> bool {
    return (asset_panel(p) as i32) != 0 || (doc_panel(p) as i32) != 0 || p == P_PROPERTIES;
}

#[derive(Clone, Copy)]
struct Catalogs<'a> {
    library: PlanRef<'a>,
    plan: PlanRef<'a>,
    user: PlanRef<'a>,
    favorites: PlanRef<'a>,
}

impl<'a> Catalogs<'a> {
    fn collection(self, source: AssetSource) -> PlanRef<'a> {
        match source {
            AssetSource::Object => self.library.field(c"items"),
            AssetSource::Style => self.library.field(c"styles"),
            AssetSource::Material => self.library.field(c"materials"),
            AssetSource::Custom => self.plan.field(c"customMaterials"),
            AssetSource::User => self.user.field(c"customMaterials"),
        }
    }

    fn resolve(self, row: PlanRef<'_>) -> PlanRef<'a> {
        let Some(source) = AssetSource::from_id(row.num(c"source") as i32) else {
            return PlanRef::empty();
        };
        let index = row.field(c"objectIndex");
        self.lookup(
            source,
            (!index.is_null()).then(|| index.scalar_number() as i32),
            row.text(c"ref"),
        )
    }

    fn lookup(self, source: AssetSource, index: Option<i32>, key: &CStr) -> PlanRef<'a> {
        let items = self.collection(source);
        if let (AssetSource::Object, Some(index)) = (source, index) {
            let candidate = items.at(index);
            if candidate.is(c"id", key) {
                return candidate;
            }
        }
        if items.kind() == OBJECT {
            items.field(key)
        } else {
            items.find_id(key)
        }
    }

    // Build the rows before calling Windows. An edit or a filter change
    // during insertion cannot free a label, category, or preference we use.
    fn rows(self, filter: Option<AssetFilter<'_>>) -> Vec<AssetEntry> {
        let mut result = Vec::new();
        let custom = self.collection(AssetSource::Custom);
        let unit = plan_units(self.plan);
        for source in AssetSource::ALL {
            if filter.as_ref().is_some_and(|f| !f.includes(source)) {
                continue;
            }
            for (index, item) in self.collection(source).children().enumerate() {
                if result.len() >= PANEL_ROWS {
                    return result;
                }
                let id = item.id();
                if id.is_empty()
                    || (matches!(source, AssetSource::Material | AssetSource::User)
                        && !custom.find_id(id).is_null())
                {
                    continue;
                }
                let Some(path) = source.path(item) else {
                    continue;
                };
                if filter.is_none() && source.prefix().count_bytes() + 1 + id.count_bytes() >= 1024
                {
                    continue;
                }
                let key = joined_label(&[source.prefix(), c":", id]);
                let mut starred = false;
                if let Some(f) = &filter {
                    starred = includes_key(self.favorites, &key);
                    if f.favorites && !starred {
                        continue;
                    }
                    if let Some(uses) = f.uses {
                        let entry = uses.find_id(id);
                        if entry.num(c"uses") == 0.
                            && !entry.flag(c"assigned")
                            && !entry.flag(c"linked")
                        {
                            continue;
                        }
                    }
                    if !in_folder(&path, f.folder, f.deep || !f.query.is_empty())
                        || !catalog_matches(item, source, &path, f.query, unit)
                    {
                        continue;
                    }
                }
                let name = asset_name(item, source as i32);
                let title = if filter.is_some() {
                    joined_label(&[if starred { c"* " } else { c"" }, name])
                } else {
                    name.into()
                };
                result.push(AssetEntry {
                    cached: Default::default(),
                    source,
                    index,
                    key,
                    id: id.into(),
                    path,
                    title,
                    note: if filter.is_some() {
                        item.text(c"note").into()
                    } else {
                        CString::default()
                    },
                });
            }
        }
        result
    }
}

struct AssetEntry {
    source: AssetSource,
    index: usize,
    key: CString,
    id: CString,
    path: CString,
    title: CString,
    note: CString,
    cached: std::cell::OnceCell<Rc<json::Owned>>,
}

impl AssetEntry {
    fn annotate(&self, mut row: PlanEdit<'_>) {
        row.set_number(c"source", self.source as i32 as f64);
        row.set_text(c"ref", &self.id);
        row.set_text(c"path", &self.path);
        if !self.note.is_empty() {
            row.set_text(c"hint", &self.note);
        }
    }

    fn record(&self) -> Rc<json::Owned> {
        self.cached
            .get_or_init(|| {
                let mut item = json::Owned::empty_object();
                let mut row = item.edit();
                row.set_text(c"id", &self.key);
                row.set_number(c"type", f64::from(NODE_ASSET));
                row.set_text(c"label", &self.title);
                if self.source == AssetSource::Object {
                    row.set_number(c"objectIndex", self.index as f64);
                }
                self.annotate(row);
                Rc::new(item)
            })
            .clone()
    }
}

struct AssetFilter<'a> {
    panel: i32,
    folder: &'a CStr,
    deep: bool,
    query: &'a [u16],
    favorites: bool,
    uses: Option<PlanRef<'a>>,
}

impl AssetFilter<'_> {
    fn includes(&self, source: AssetSource) -> bool {
        match self.panel {
            P_MATERIALS => !matches!(source, AssetSource::Object | AssetSource::Style),
            P_LIBRARY => source == AssetSource::Object,
            P_OPENINGS => source == AssetSource::Style,
            _ => true,
        }
    }
}

fn in_folder(path: &CStr, folder: &CStr, deep: bool) -> bool {
    if folder.is_empty() {
        return true;
    }
    path.to_bytes()
        .strip_prefix(folder.to_bytes())
        .is_some_and(|tail| tail.is_empty() || (tail.starts_with(b"/") && deep))
}

fn includes_key(list: PlanRef<'_>, key: &CStr) -> bool {
    list.children().any(|item| item.as_text() == key)
}

/// # Safety
/// Read the current editor catalogs without dispatching or changing them.
/// Only owned values or opaque identities may leave the read.
unsafe fn read_catalogs<T>(read: impl for<'a> FnOnce(Catalogs<'a>) -> T) -> T {
    // SAFETY: the scope keeps all borrowed fields within this call.
    unsafe {
        read(Catalogs {
            library: PlanRef::from_raw(scene_library().data),
            plan: PlanRef::from_raw(plan()),
            user: PlanRef::from_raw(app().catalog.get()),
            favorites: PlanRef::from_raw(app().prefs.get())
                .field(c"libraryBrowser")
                .field(c"favorites"),
        })
    }
}

unsafe fn asset_collection(source: i32) -> *mut Json {
    let Some(source) = AssetSource::from_id(source) else {
        return null_mut();
    };
    unsafe { read_catalogs(|data| data.collection(source).as_ptr().cast_mut()) }
}

unsafe fn asset_of(row: *mut Json) -> *mut Json {
    unsafe { read_catalogs(|data| data.resolve(PlanRef::from_raw(row)).as_ptr().cast_mut()) }
}

unsafe fn recent_finish(mut index: i32) -> *mut Json {
    let current: *mut Json = paint_current();
    let recent: *mut Json = property(app().prefs.get(), c"materials.recent".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(recent) {
            {
                let m: *mut Json = catalog_material(plan(), str(at(recent, i)));
                if !m.is_null() && m != current && {
                    let old = index;
                    index -= 1;
                    old
                } == 0
                {
                    return m;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

// Limit each 256-entry thumbnail cache to about 13 MiB, even at the
// largest Windows text and icon scales.

fn thumbnail_px(size: i32) -> i32 {
    return fmin(112.0f64, ui_px(size) as f64) as i32;
}

/// Material pixels are independent of the plan once prepared. A selection
/// change may retire the preview while an earlier paint still uses it.
struct BrowserMaterial(MaterialMap);

impl BrowserMaterial {
    /// # Safety
    /// On the editor thread, the plan and definition must remain readable
    /// until their current finish has been prepared.
    unsafe fn prepare(plan: *mut Json, item: *mut Json, pixels: i32) -> Self {
        // SAFETY: the catalog and item stay live until the new map owns
        // both of its decoded images.
        let mut value = Self(unsafe {
            surface_map(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(item),
            )
        });
        unsafe {
            material_pixels(&mut value.0, plan, pixels, false);
        }
        value.0.def = null_mut();
        value
    }

    fn sample(&self) -> MaterialSample<'_> {
        // SAFETY: the private map cannot be changed after preparation.
        unsafe { MaterialSample::borrow(&self.0) }
    }

    fn paint(&self, target: &mut SavedDc, rect: tagRECT) -> bool {
        if let Some(image) = self.sample().dib() {
            target.stretch(rect, image)
        } else {
            target.fill(rect, swap_red_blue(self.0.color) & 0xffffff);
            true
        }
    }
}

impl Drop for BrowserMaterial {
    fn drop(&mut self) {
        // SAFETY: only prepare can populate the private map.
        unsafe {
            free_material_map(&mut self.0);
        }
    }
}

fn swatch_pixels(sample: &MaterialSample<'_>, size: usize, pixels: &mut [u32]) -> bool {
    if size == 0 || size.checked_mul(size) != Some(pixels.len()) {
        return false;
    }
    for (y, row) in pixels.chunks_exact_mut(size).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let uv = v(
                (x as f64 + 0.5) / size as f64,
                (y as f64 + 0.5) / size as f64,
            );
            let color = sample.color(uv);
            let opacity = sample.opacity * f64::from(color >> 24) / 255.;
            let base = if (x / 5 + y / 5) & 1 != 0 {
                0xc0c0c0
            } else {
                0xf4f4f4
            };
            *pixel = 0xff000000 | blend_color(base, color & 0xffffff, opacity);
        }
    }
    true
}

unsafe fn swatch_bitmap(item: *mut Json, size: i32) -> Option<OwnedBitmap> {
    if item.is_null() || !(1..=112).contains(&size) {
        return None;
    }
    // SAFETY: the current plan and catalog remain live through material
    // preparation. The independent sample no longer needs either of them.
    let material = unsafe {
        let user = PlanRef::from_raw(app().catalog.get()).field(c"customMaterials");
        let in_catalog = user.find_id(PlanRef::from_raw(item).id()).as_ptr() == item;
        let owner = if in_catalog {
            app().catalog.get()
        } else {
            plan()
        };
        BrowserMaterial::prepare(owner, item, size)
    };
    let mut surface = MemorySurface::dib(size, -size)?;
    // SAFETY: no drawing code has seen the new surface.
    let pixels = unsafe { surface.pixels_mut()? };
    if !swatch_pixels(&material.sample(), size as usize, pixels) {
        return None;
    }
    Some(surface.finish())
}

unsafe fn swatch_index(images: &FinishImages, item: *mut Json) -> Option<i32> {
    if item.is_null() {
        return None;
    }
    // SAFETY: the incoming material belongs to a live catalog. Resolve its
    // fingerprint before decoding, without holding a cache borrow.
    let stamp = unsafe { json_stamp(0, item) };
    if let Some(index) = images.slots.borrow().lookup(stamp) {
        return Some(index as i32);
    }
    let bitmap = unsafe { swatch_bitmap(item, thumbnail_px(SWATCH_PIXELS))? };
    images.insert(stamp, &bitmap)
}

struct StripSettings {
    name: [u16; 512],
    edit: bool,
    copy: bool,
    selected: bool,
    paint: bool,
    pick: bool,
    scope: usize,
    blend: bool,
    can_blend: bool,
    matching: bool,
    recent: Vec<[u16; 512]>,
}

impl StripSettings {
    /// # Safety
    /// Read the active editor's materials without processing messages.
    unsafe fn snapshot(prefs: PlanRef<'_>) -> Self {
        let material = unsafe { PlanRef::from_raw(paint_current()) };
        let paint = app().tool.get() == PAINT_TOOL;
        let variant = app().variant.get();
        let edit = paint && variant == PAINT_EDIT;
        let scopes = [c"component", c"object", c"room", c"floor", c"plan"];
        let key = prefs.text(if edit { c"adjustScope" } else { c"scope" });
        let scope = scopes
            .iter()
            .position(|&name| name == key)
            .unwrap_or(if edit { 4 } else { 0 });
        let mut name = [0; 512];
        let selected = !material.is_null();
        write_wide(
            &mut name,
            if selected {
                material.text(c"name")
            } else {
                c"Default finish"
            },
        );
        let mut recent = Vec::new();
        for i in 0..RECENT_SWATCHES {
            let item = unsafe { PlanRef::from_raw(recent_finish(i)) };
            if item.is_null() {
                break;
            }
            let mut text = [0; 512];
            write_wide(&mut text, item.text(c"name"));
            recent.push(text);
        }
        let custom = unsafe { PlanRef::from_raw(plan()) }.field(c"customMaterials");
        Self {
            name,
            selected,
            edit,
            paint: paint && variant == 0,
            pick: paint && variant == PAINT_PICK,
            copy: custom.find_id(material.id()).is_null(),
            scope,
            matching: prefs.option(c"match", true),
            blend: prefs.flag(c"blend"),
            can_blend: !edit && selected && material.text(c"texture").is_empty(),
            recent,
        }
    }
}

unsafe fn update_strip(b: *mut Browser, force: bool) {
    let Some(f) = (unsafe { (*b).strip.clone() }) else {
        return;
    };
    if app().prefs.get().is_null() {
        return;
    }
    // SAFETY: snapshot all labels and options before any button can
    // dispatch a nested message that changes the current material.
    let mut state = unsafe {
        let prefs = PlanRef::from_raw(app().prefs.get()).field(c"materials");
        let stamp = json_stamp(0, prefs.as_ptr().cast_mut());
        if !force && stamp == f.stamp.get() {
            return;
        }
        f.stamp.set(stamp);
        StripSettings::snapshot(prefs)
    };
    // SAFETY: these calls copy the local strings. The strip and browser
    // stay pinned until this callback returns.
    unsafe {
        SetWindowTextW(f.active, state.name.as_mut_ptr());
        SetWindowTextW(
            f.paint,
            if state.paint {
                wide_ptr!("Stop")
            } else {
                wide_ptr!("Paint")
            },
        );
        SetWindowTextW(
            f.pick,
            if state.pick {
                wide_ptr!("Picking")
            } else {
                wide_ptr!("Pick")
            },
        );
        SetWindowTextW(
            f.edit,
            if state.copy {
                wide_ptr!("Copy...")
            } else {
                wide_ptr!("Edit...")
            },
        );
        EnableWindow(f.edit, i32::from(state.selected));
        SetWindowTextW(
            f.restore,
            if state.selected {
                wide_ptr!("Default")
            } else {
                wide_ptr!("Previous")
            },
        );
        SendMessageW(f.scope, 334, state.scope as u64, 0);
        CheckDlgButton((*b).host, B_MATCH, u32::from(state.matching));
        CheckDlgButton((*b).host, B_BLEND, u32::from(state.blend));
        CheckDlgButton((*b).host, B_ONLY, u32::from(f.used.get()));
        EnableWindow(
            f.match_,
            i32::from(!state.edit && matches!(state.scope, 1 | 2)),
        );
        EnableWindow(f.blend, i32::from(state.can_blend));
        let old = f.count.replace(state.recent.len() as i32);
        for (&control, label) in f.recent.iter().zip(&mut state.recent) {
            SetWindowTextW(control, label.as_mut_ptr());
            InvalidateRect(control, null_mut(), 1);
        }
        if old != f.count.get() {
            size_browser(b);
        }
    }
}

// Resolve control data against the current row collection. A selected
// row is copied before a command can open a menu or replace the collection.
#[derive(Default)]
struct RowSnapshot(Option<Rc<json::Owned>>);

impl RowSnapshot {
    fn copy(row: PlanRef<'_>) -> Self {
        Self(row.duplicate().map(Rc::new))
    }
    fn view(&self) -> PlanRef<'_> {
        self.0
            .as_deref()
            .map_or(PlanRef::empty(), json::Owned::view)
    }
    fn raw(&self) -> *mut Json {
        self.view().as_ptr().cast_mut()
    }
}

impl Browser {
    fn rows_view(&self) -> PlanRef<'_> {
        self.rows
            .as_ref()
            .map_or(PlanRef::empty(), json::Owned::view)
    }

    fn tagged_index(&self, tag: i64) -> Option<usize> {
        row_index(tag, self.tree_generation, self.rows_view().count() as usize)
    }

    fn tagged_row(&self, tag: i64) -> PlanRef<'_> {
        self.tagged_index(tag)
            .map_or(PlanRef::empty(), |i| self.rows_view().at(i as i32))
    }

    fn catalog_list(&self) -> *mut c_void {
        self.catalog.as_ref().map_or(null_mut(), |c| c.list)
    }

    fn start_rows(&mut self) {
        self.tree_generation = self.tree_generation.wrapping_add(1);
        self.history = None;
        self.rows = Some(json::Owned::empty_array());
        self.handles.clear();
    }

    fn append_row(&mut self, kind: i32, key: &CStr, label: &CStr) -> Option<(usize, i64)> {
        let rows = self.rows.as_mut()?;
        let index = append_panel_row(rows, kind, key, label)?;
        Some((index, row_tag(self.tree_generation, index)?))
    }
}

fn append_panel_row(rows: &mut json::Owned, kind: i32, key: &CStr, label: &CStr) -> Option<usize> {
    let index = usize::try_from(rows.view().count()).ok()?;
    if index >= PANEL_ROWS {
        return None;
    }
    let mut table = rows.edit();
    let mut row = table.append_object();
    row.set_number(c"index", index as f64);
    row.set_number(c"type", f64::from(kind));
    row.set_text(c"id", key);
    row.set_text(c"label", label);
    Some(index)
}

/// Build a complete table from borrowed source data. Every parent
/// precedes its children. Only owned labels and checked positions reach
/// the window code, so an insertion can safely replace the source.
struct PanelRows {
    query: [u16; 512],
    rows: json::Owned,
    parent: Vec<Option<usize>>,
    sort: Vec<usize>,
    selected: Option<[i8; 1024]>,
}

impl PanelRows {
    fn new(query: [u16; 512]) -> Self {
        Self {
            query,
            rows: json::Owned::empty_array(),
            parent: Vec::new(),
            sort: Vec::new(),
            selected: None,
        }
    }
    fn matches(&self, label: &CStr, hint: &CStr) -> bool {
        label_matches(&self.query, label, hint)
    }
    fn push(
        &mut self,
        parent: Option<usize>,
        kind: i32,
        key: &CStr,
        label: &CStr,
    ) -> Option<usize> {
        if parent.is_some_and(|parent| parent >= self.parent.len()) {
            return None;
        }
        let i = append_panel_row(&mut self.rows, kind, key, label)?;
        self.parent.push(parent);
        Some(i)
    }
    fn row(&self, i: usize) -> PlanRef<'_> {
        self.rows.view().at(i32::try_from(i).unwrap_or(-1))
    }
    fn edit(&mut self, i: usize) -> PlanEdit<'_> {
        self.rows.edit().into_at(i32::try_from(i).unwrap_or(-1))
    }
    fn group(
        &mut self,
        parent: Option<usize>,
        key: &CStr,
        name: &CStr,
        expanded: bool,
    ) -> Option<usize> {
        if let Some(i) = self.rows.view().id_index(key) {
            return Some(i as usize);
        }
        let i = self.push(parent, NODE_FOLDER, key, name)?;
        self.edit(i).set_flag(c"expanded", expanded);
        Some(i)
    }
    fn mark_open(&mut self, i: Option<usize>, open: bool) {
        if let Some(i) = i.filter(|_| open) {
            self.edit(i).set_flag(c"open", true)
        }
    }
    fn select(&mut self, i: usize) {
        self.selected = Some(fixed_text(self.row(i).id()));
    }
    fn command(
        &mut self,
        parent: Option<usize>,
        cmd: i32,
        label: &CStr,
        hint: Option<&CStr>,
    ) -> Option<usize> {
        if !self.matches(label, hint.unwrap_or(c"")) {
            return None;
        }
        let key = CString::new(format!("cmd:{cmd}")).ok()?;
        let i = self.push(parent, NODE_COMMAND, &key, label)?;
        let mut row = self.edit(i);
        row.set_number(c"command", cmd as f64);
        if let Some(hint) = hint {
            row.set_text(c"hint", hint)
        }
        Some(i)
    }
    fn project(
        &mut self,
        parent: Option<usize>,
        source: PlanRef<'_>,
        kind: i32,
        name: &CStr,
        hint: Option<&CStr>,
    ) -> Option<usize> {
        if !self.matches(name, hint.unwrap_or(c"")) {
            return None;
        }
        let key = bounded_label(
            &[parent.map_or(c"", |i| self.row(i).id()), c"/", source.id()],
            1023,
        );
        let i = self.push(parent, kind, &key, name)?;
        let mut row = self.edit(i);
        row.set_text(c"ref", source.id());
        if let Some(hint) = hint {
            row.set_text(c"hint", hint)
        }
        Some(i)
    }
    /// # Safety
    /// Called by the owner of a newly cleared, registered tree. The rows
    /// become visible to the notification handler before the first insert.
    unsafe fn publish(self, tree: &PanelTree) {
        if !tree.current() {
            return;
        }
        let b = tree.owner.state.as_ptr();
        unsafe {
            (*b).rows = Some(self.rows);
            if let Some(key) = self.selected {
                (*b).selected = key
            }
        }
        for (index, parent) in self.parent.into_iter().enumerate() {
            if !tree.current() {
                return;
            }
            let Some(tag) = row_tag(tree.generation, index) else {
                return;
            };
            let mut title = [0; 1024];
            let (kind, open, parent) = unsafe {
                let panel = &*b;
                let row = panel.rows_view().at(index as i32);
                write_wide(&mut title, row.text(c"label"));
                (
                    row.num(c"type") as i32,
                    row.flag(c"open"),
                    parent.map_or(-65536isize as *mut c_void, |p| panel.handle(p as i32)),
                )
            };
            // SAFETY: the item data is a generation tag, and the tree
            // copies the title from the stack before returning.
            let Some(handle) =
                (unsafe { tree.insert_handle(index, tag, parent, kind, &mut title) })
            else {
                return;
            };
            if open {
                let mut item = tagTVITEMW {
                    mask: 8,
                    hItem: handle,
                    stateMask: 16,
                    state: 16,
                    ..Default::default()
                };
                unsafe {
                    SendMessageW((*b).tree, 4352 + 63, 0, &raw mut item as i64);
                }
            }
        }
        for index in self.sort {
            if !tree.current() {
                return;
            }
            unsafe {
                SendMessageW((*b).tree, 4352 + 19, 0, (*b).handle(index as i32) as i64);
            }
        }
    }
}

#[test]
fn panel_rows_bound_parent_positions_and_keep_labels_after_source_changes() {
    let mut table = PanelRows::new([0; 512]);
    assert!(table.push(Some(0), NODE_LAYER, c"x", c"bad").is_none());
    let parent = table.group(None, c"doc", c"Project", true);
    assert_eq!(parent, table.group(None, c"doc", c"Duplicate", false));
    let mut item = json::Owned::from_bytes(br#"{"id":"upper","name":"View"}"#).unwrap();
    let i = table
        .project(
            parent,
            item.view(),
            NODE_CAMERA,
            item.view().text(c"name"),
            None,
        )
        .unwrap();
    item.edit().set_text(c"name", c"replacement");
    table.mark_open(Some(i), true);
    assert!(table.row(i).is(c"id", c"doc/upper"));
    assert!(table.row(i).is(c"label", c"View") && table.row(i).flag(c"open"));
    assert_eq!(table.parent, [None, Some(0)]);
    assert!(table.row(usize::MAX).is_null());
    for _ in 2..PANEL_ROWS {
        table.push(None, NODE_INFO, c"", c"").unwrap();
    }
    assert!(table.push(None, NODE_INFO, c"", c"").is_none());
    assert_eq!(table.parent.len(), PANEL_ROWS);
}

unsafe fn row_of(b: *mut Browser, h: *mut c_void) -> *mut Json {
    if h.is_null() {
        return null_mut();
    }
    let mut tv = tagTVITEMW {
        mask: 4,
        hItem: h,
        ..Default::default()
    };
    // SAFETY: the control fills the local structure synchronously. Resolve
    // against the active generation only after the message has returned.
    unsafe {
        if SendMessageW((*b).tree, 4352 + 62, 0, &raw mut tv as i64) == 0 {
            return null_mut();
        }
        (*b).tagged_row(tv.lParam).as_ptr().cast_mut()
    }
}

unsafe fn current_row(b: *mut Browser) -> RowSnapshot {
    // SAFETY: the callback pins the panel through all control messages.
    unsafe {
        if let Some(c) = (*b).catalog.clone() {
            let i = SendMessageW(c.list, 4096 + 12, u64::MAX, 2) as i32;
            if i >= 0 {
                return catalog_row(&c, i);
            }
        }
        let item = SendMessageW((*b).tree, 4352 + 10, 9, 0) as *mut c_void;
        RowSnapshot::copy(PlanRef::from_raw(row_of(b, item)))
    }
}

unsafe fn handle_of(b: *mut Browser, row: *mut Json) -> *mut c_void {
    if row.is_null() {
        return null_mut();
    }
    let row = unsafe { PlanRef::from_raw(row) };
    let index = row.number(c"index", -1.) as i32;
    let state = unsafe { &*b };
    if state.rows_view().at(index).id() != row.id() {
        return null_mut();
    }
    state.handle(index)
}

unsafe fn add_tree_row(
    b: *mut Browser,
    parent: *mut c_void,
    kind: i32,
    key: &CStr,
    label: &CStr,
) -> *mut Json {
    // SAFETY: the panel owns this row table. Release the mutable borrow
    // before sending TVM_INSERTITEM, which may request an icon immediately.
    let Some((index, tag)) = (unsafe { (*b).append_row(kind, key, label) }) else {
        return null_mut();
    };
    let mut title = [0; 1024];
    write_wide(&mut title, label);
    let Some(tree) = PanelTree::capture(b) else {
        return null_mut();
    };
    if unsafe { tree.insert_handle(index, tag, parent, kind, &mut title) }.is_none() {
        return null_mut();
    }
    unsafe { (*b).tagged_row(tag).as_ptr().cast_mut() }
}

impl PanelTree {
    /// # Safety
    /// The caller owns this generation of the UI tree. The parent item
    /// belongs to this control or is the special root handle.
    unsafe fn insert_handle(
        &self,
        index: usize,
        tag: i64,
        parent: *mut c_void,
        kind: i32,
        title: &mut [u16; 1024],
    ) -> Option<*mut c_void> {
        if !self.current() || !title.contains(&0) {
            return None;
        }
        let b = self.owner.state.as_ptr();
        // SAFETY: zero is valid for this Windows union. Only fields selected
        // by the item mask are read, and the text is copied by the control.
        let handle = unsafe {
            let mut t = zeroed::<tagTVINSERTSTRUCTW>();
            t.hParent = parent;
            t.hInsertAfter = -65534isize as *mut c_void;
            let item = &mut t.anon.item;
            item.mask = 1 | 4;
            if (*b).strip.is_some() || ((*b).catalog.is_none() && (*b).pictures.cache.is_some()) {
                item.mask |= 2 | 32;
                item.iImage = if kind == NODE_ASSET { -1 } else { -2 };
                item.iSelectedImage = item.iImage;
            }
            item.pszText = title.as_mut_ptr();
            item.lParam = tag;
            SendMessageW((*b).tree, 4352 + 50, 0, &raw mut t as i64) as *mut c_void
        };
        if !self.current() || unsafe { (*b).tagged_index(tag) } != Some(index) {
            return None;
        }
        unsafe {
            (*b).store_handle(index, handle);
        }
        Some(handle)
    }
}

unsafe fn new_row(
    b: *mut Browser,
    parent: *mut Json,
    kind: i32,
    key: *mut i8,
    label: *mut i8,
) -> *mut Json {
    // SAFETY: these legacy labels are borrowed only to make independent
    // copies, since a notification may change the owning preferences.
    let key = if key.is_null() {
        CString::default()
    } else {
        unsafe { CStr::from_ptr(key) }.to_owned()
    };
    let label = if label.is_null() {
        CString::default()
    } else {
        unsafe { CStr::from_ptr(label) }.to_owned()
    };
    unsafe {
        let handle = if parent.is_null() {
            -65536isize as *mut c_void
        } else {
            handle_of(b, parent)
        };
        add_tree_row(b, handle, kind, &key, &label)
    }
}

fn label_matches(query: &[u16], label: &CStr, extra: &CStr) -> bool {
    if wide_content(query).is_empty() {
        return true;
    }
    let mut buf = [0; 1400];
    [label, extra].into_iter().any(|value| {
        write_wide(&mut buf, value);
        SearchLocale::Invariant.contains(&buf, query)
    })
}

unsafe fn match_label(b: *mut Browser, label: *mut i8, extra: *mut i8) -> bool {
    // SAFETY: the panel and native labels are borrowed only during search.
    unsafe {
        let label = if label.is_null() {
            c""
        } else {
            CStr::from_ptr(label)
        };
        let extra = if extra.is_null() {
            c""
        } else {
            CStr::from_ptr(extra)
        };
        label_matches(&(*b).query, label, extra)
    }
}

unsafe fn group_row(
    b: *mut Browser,
    parent: *mut Json,
    key: *mut i8,
    label: *mut i8,
    expanded: bool,
) -> *mut Json {
    let mut row: *mut Json = (*b)
        .rows_view()
        .find_id(CStr::from_ptr(key))
        .as_ptr()
        .cast_mut();
    if !row.is_null() {
        return row;
    }
    row = new_row(b, parent, NODE_FOLDER, key, label);
    if !row.is_null() {
        setbool(row, c"expanded".as_ptr().cast_mut(), expanded);
    }
    return row;
}

unsafe fn command_row(
    b: *mut Browser,
    parent: *mut Json,
    cmd: i32,
    mut name: *mut i8,
    hint: *mut i8,
) -> *mut Json {
    if name.is_null() || (*name) == 0 {
        name = action_name(cmd);
    }
    if !match_label(b, name, hint) {
        return null_mut::<Json>();
    }
    let mut key: [i8; 128] = [0; 128];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 128]>(),
        c"cmd:%d".as_ptr().cast_mut(),
        cmd,
    );
    let r: *mut Json = new_row(b, parent, NODE_COMMAND, &raw mut key as *mut i8, name);
    if !r.is_null() {
        setnum(r, c"command".as_ptr().cast_mut(), cmd as f64);
        if !hint.is_null() {
            setstr(r, c"hint".as_ptr().cast_mut(), hint);
        }
    }
    return r;
}

unsafe fn member(a: *mut Json, key: *mut i8) -> bool {
    !key.is_null() && unsafe { includes_key(PlanRef::from_raw(a), CStr::from_ptr(key)) }
}

unsafe fn fav_items() -> *mut Json {
    return property(
        app().prefs.get(),
        c"libraryBrowser.favorites".as_ptr().cast_mut(),
    );
}

unsafe fn favorite(b: *mut Browser, r: *mut Json) {
    if r.is_null() || num(r, c"type".as_ptr().cast_mut()) != (NODE_ASSET as f64) {
        return;
    }
    let prefs: *mut Json = ensure(
        app().prefs.get(),
        c"libraryBrowser".as_ptr().cast_mut(),
        OBJECT,
    );
    let fav: *mut Json = ensure(prefs, c"favorites".as_ptr().cast_mut(), ARRAY);
    if fav.is_null() {
        return;
    }
    if member(fav, id(r)) {
        {
            let mut i: i32 = count(fav) - 1;
            while i >= 0 {
                if strcmp(str(at(fav, i)), id(r)) == 0 {
                    remove_at(fav, i);
                }
                i -= 1;
            }
        }
    } else {
        while count(fav) >= 512 {
            remove_at(fav, 0);
        }
        push(fav, string_value(id(r)));
    }
    SetTimer(app().main.get(), 8u64, 300u32, None);
    populate(b);
}

struct CatalogFolder {
    key: CString,
    label: CString,
    expanded: bool,
    count: usize,
}

enum CatalogNode {
    Folder(CatalogFolder),
    Asset(usize),
}

#[derive(Default)]
struct CatalogTree {
    positions: std::collections::HashMap<CString, usize>,
    nodes: Vec<(Option<usize>, CatalogNode)>,
}

struct TreeOptions<'a> {
    panel: i32,
    folder: &'a CStr,
    query: bool,
    favorites: bool,
    saved: Option<PlanRef<'a>>,
}

impl TreeOptions<'_> {
    fn compact(&self) -> bool {
        matches!(self.panel, P_OPENINGS | P_LIBRARY)
    }

    fn expanded(&self, path: &CStr, name: &CStr, root: bool) -> bool {
        if let Some(saved) = self.saved {
            return if saved.is_null() {
                matches!(
                    path.to_bytes(),
                    b"core" | b"core/Architectural" | b"core/Interiors"
                )
            } else {
                includes_key(saved, path)
            };
        }
        root || self.query
            || self.favorites
            || (self.panel == P_OPENINGS
                && matches!(
                    name.to_bytes(),
                    b"Doors" | b"Windows" | b"Hinged" | b"Hung & Fixed"
                ))
            || self.folder.to_bytes().starts_with(path.to_bytes())
    }
}

impl CatalogTree {
    // Work out the parents and counts in memory. Populating the controls
    // then requires no queries for parent handles or borrowed editor data.
    fn folder(&mut self, path: &CStr, view: &TreeOptions<'_>) -> Option<usize> {
        if let Some(&index) = self.positions.get(path) {
            return Some(index);
        }
        let bytes = path.to_bytes();
        let mut parent = None;
        let mut offset = 0;
        for segment in bytes.split(|&c| c == b'/') {
            let first = offset;
            let end = first + segment.len();
            offset = end + 1;
            if segment.is_empty()
                || (view.compact() && (first == 0 || (first == 5 && end != bytes.len())))
            {
                continue;
            }
            let key = CString::new(&bytes[..end]).ok()?;
            if let Some(&index) = self.positions.get(&key) {
                parent = Some(index);
                continue;
            }
            if self.nodes.len() >= PANEL_ROWS {
                return None;
            }
            let label = if first == 0 {
                ROOT_NAMES[usize::from(segment == b"user")].into()
            } else {
                CString::new(segment).ok()?
            };
            let expanded = view.expanded(&key, &label, first == 0);
            let index = self.nodes.len();
            self.positions.insert(key.clone(), index);
            self.nodes.push((
                parent,
                CatalogNode::Folder(CatalogFolder {
                    key,
                    label,
                    expanded,
                    count: 0,
                }),
            ));
            parent = Some(index);
        }
        parent
    }

    fn build(entries: &mut Vec<AssetEntry>, view: TreeOptions<'_>) -> Self {
        let mut tree = Self::default();
        let separate_list = view.saved.is_some();
        if separate_list || (view.folder.is_empty() && !view.compact()) {
            tree.folder(c"core", &view);
            if separate_list || matches!(view.panel, P_BROWSER | P_MATERIALS) {
                tree.folder(c"user", &view);
            }
        }
        let mut index = 0;
        entries.retain(|entry| {
            let parent = if view.compact() && view.query {
                None
            } else {
                tree.folder(&entry.path, &view)
            };
            if separate_list {
                if parent.is_none() {
                    return false;
                }
                let mut folder = parent;
                while let Some(i) = folder {
                    let (next, node) = &mut tree.nodes[i];
                    if let CatalogNode::Folder(item) = node {
                        item.count += 1;
                    }
                    folder = *next;
                }
            } else {
                if tree.nodes.len() >= PANEL_ROWS {
                    return false;
                }
                tree.nodes.push((parent, CatalogNode::Asset(index)));
            }
            index += 1;
            true
        });
        tree
    }
}

fn folder_order(key: &CStr) -> usize {
    const ORDER: [&CStr; 10] = [
        c"core",
        c"user",
        c"core/Architectural",
        c"core/Interiors",
        c"core/Exteriors",
        c"core/Materials",
        c"core/Shapes",
        c"core/Architectural/Doors",
        c"core/Architectural/Windows",
        c"core/Architectural/Doorways",
    ];
    ORDER
        .iter()
        .position(|&folder| folder == key)
        .unwrap_or(ORDER.len())
}

fn compare_tree_rows(
    panel: i32,
    a: PlanRef<'_>,
    b: PlanRef<'_>,
    catalogs: Catalogs<'_>,
) -> std::cmp::Ordering {
    let kind = a.num(c"type") as i32;
    kind.cmp(&(b.num(c"type") as i32))
        .then_with(|| match kind {
            NODE_FOLDER => folder_order(a.id()).cmp(&folder_order(b.id())),
            NODE_ASSET if panel == P_OPENINGS => catalogs
                .resolve(a)
                .num(c"order")
                .partial_cmp(&catalogs.resolve(b).num(c"order"))
                .unwrap_or(std::cmp::Ordering::Equal),
            _ => std::cmp::Ordering::Equal,
        })
        .then_with(|| name_order(a.text(c"label"), b.text(c"label")))
}

unsafe extern "C" fn compare_assets(left: i64, right: i64, data: i64) -> i32 {
    let Some(owner) = registered_panel(data as u64) else {
        return 0;
    };
    // SAFETY: the registered panel pins the table. This comparator does
    // not send messages or mutate the editor while reading the two rows.
    unsafe {
        let panel = &*owner.state.as_ptr();
        let (a, b) = (panel.tagged_row(left), panel.tagged_row(right));
        if a.is_null() || b.is_null() {
            return 0;
        }
        read_catalogs(|catalogs| compare_tree_rows(panel.index, a, b, catalogs)) as i32
    }
}

unsafe fn publish_tree(
    b: *mut Browser,
    tree: CatalogTree,
    entries: &[AssetEntry],
    separate_list: bool,
) {
    let generation = unsafe { (*b).tree_generation };
    let compact = unsafe { matches!((*b).index, P_LIBRARY | P_OPENINGS) };
    let mut sort = Vec::new();
    if compact {
        sort.push(-65536isize as *mut c_void);
    }
    for (index, (parent, node)) in tree.nodes.into_iter().enumerate() {
        // SAFETY: the parent always precedes the child. Only a handle, not
        // a reference to the table, is passed across control callbacks.
        let parent = parent.map_or(-65536isize as *mut c_void, |i| unsafe {
            (*b).handle(i as i32)
        });
        match node {
            CatalogNode::Folder(folder) => {
                let title = if separate_list {
                    let count = CString::new(format!(" ({})", folder.count)).unwrap_or_default();
                    bounded_label(&[&folder.label, &count], 1099)
                } else {
                    folder.label.clone()
                };
                // SAFETY: labels are owned here. add_tree_row validates
                // the generation on return, before the row is edited.
                unsafe {
                    let r = add_tree_row(b, parent, NODE_FOLDER, &folder.key, &title);
                    if r.is_null() {
                        return;
                    }
                    let mut row = PlanEdit::from_raw(r);
                    row.set_flag(c"expanded", folder.expanded);
                    if separate_list {
                        row.set_text(c"label", &folder.label);
                        row.set_number(c"count", folder.count as f64);
                    }
                    if compact || separate_list {
                        sort.push((*b).handle(index as i32));
                    }
                }
            }
            CatalogNode::Asset(i) => {
                let Some(entry) = entries.get(i) else {
                    return;
                };
                // SAFETY: take a short edit of the newly inserted row.
                unsafe {
                    let r = add_tree_row(b, parent, NODE_ASSET, &entry.key, &entry.title);
                    if r.is_null() {
                        return;
                    }
                    entry.annotate(PlanEdit::from_raw(r));
                }
            }
        }
    }
    for parent in sort {
        // SAFETY: TVM_SORTCHILDRENCB only borrows the sort descriptor
        // during the synchronous call. The callback uses an opaque ticket.
        unsafe {
            if (*b).tree_generation != generation {
                return;
            }
            let mut request = tagTVSORTCB {
                hParent: parent,
                lpfnCompare: Some(compare_assets),
                lParam: (*b).ticket as i64,
            };
            SendMessageW((*b).tree, 4352 + 21, 0, &raw mut request as i64);
        }
    }
}

unsafe fn catalog_stamp(b: *mut Browser) -> u64 {
    let mut stamp: u64 = json_stamp(0u64, fav_items());
    if (*b).index == P_BROWSER || (*b).index == P_MATERIALS {
        stamp = json_stamp(stamp, asset_collection(LIB_CUSTOM));
        stamp = json_stamp(stamp, asset_collection(LIB_USER));
    }
    return stamp;
}

unsafe fn catalog_rows(b: *mut Browser) {
    // SAFETY: populate marks this panel as filling. No control messages are
    // sent until all source data and active filters have been copied.
    let (mut entries, tree, pane) = unsafe {
        (*b).catalog_stamp = catalog_stamp(b);
        let pane = (*b).catalog.clone();
        if let Some(c) = &pane {
            (*b).pictures.pending.clear();
            KillTimer((*b).host, 3);
            c.invalidate();
            c.items.take();
            SendMessageW(c.list, 4096 + 9, 0, 0);
        }
        let strip = (*b).strip.clone();
        let assignments = if let Some(strip) = strip.as_ref().filter(|s| s.used.get()) {
            if strip.uses.borrow().is_none() || strip.revision.get() != (*b).revision {
                let current = json::Owned::take_root(used_materials(plan())).map(Rc::new);
                strip.uses.replace(current);
                strip.revision.set((*b).revision);
            }
            strip.uses.borrow().clone()
        } else {
            None
        };
        let uses = assignments.as_ref().map(|rows| rows.view());
        let saved = pane
            .as_ref()
            .map(|_| PlanRef::from_raw(catalog_prefs()).field(c"expanded"));
        let panel = &*b;
        let folder = fixed_cstr(&panel.filter_path);
        let query = wide_content(&panel.query);
        let filter = pane.is_none().then_some(AssetFilter {
            panel: panel.index,
            folder,
            deep: panel.deep,
            query,
            favorites: panel.favorites,
            uses,
        });
        let mut entries = read_catalogs(|catalogs| catalogs.rows(filter));
        let tree = CatalogTree::build(
            &mut entries,
            TreeOptions {
                panel: panel.index,
                folder,
                query: !query.is_empty(),
                favorites: panel.favorites,
                saved,
            },
        );
        (entries, tree, pane)
    };
    // SAFETY: the active panel remains pinned by its callback.
    unsafe {
        publish_tree(b, tree, &entries, pane.is_some());
    }
    if let Some(c) = pane {
        entries.sort_by(catalog_order);
        c.items.replace(Some(entries.into()));
        // SAFETY: only the selected folder is accessed after publication.
        unsafe {
            if (*b)
                .rows_view()
                .find_id(fixed_cstr(&(*b).filter_path))
                .is_null()
            {
                (*b).filter_path[0] = 0;
                c.forced.set(false);
            }
            if c.navigation.borrow().visits.is_empty() {
                catalog_remember(b);
            }
        }
    }
}

unsafe fn project_row(
    b: *mut Browser,
    g: *mut Json,
    o: *mut Json,
    type_: i32,
    name: *mut i8,
    hint: *mut i8,
) -> *mut Json {
    if !match_label(b, name, hint) {
        return null_mut::<Json>();
    }
    let mut key: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s/%s".as_ptr().cast_mut(),
        id(g),
        id(o),
    );
    let r: *mut Json = new_row(b, g, type_, &raw mut key as *mut i8, name);
    if !r.is_null() {
        setstr(r, c"ref".as_ptr().cast_mut(), id(o));
        if !hint.is_null() {
            setstr(r, c"hint".as_ptr().cast_mut(), hint);
        }
    }
    return r;
}

/// # Safety
/// The panel is pinned and the row, when present, is a live node.
unsafe fn mark_open(b: *mut Browser, r: *mut Json, open: bool) {
    if !open || r.is_null() {
        return;
    }
    // SAFETY: resolve and update the row before the control can replace it.
    let mut item = tagTVITEMW {
        mask: 8,
        hItem: unsafe { handle_of(b, r) },
        stateMask: 16,
        state: 16,
        ..Default::default()
    };
    unsafe { PlanEdit::from_raw(r) }.set_flag(c"open", true);
    // SAFETY: only this stack-local item crosses the synchronous call.
    unsafe { SendMessageW((*b).tree, 4352 + 63, 0, &raw mut item as i64) };
}

unsafe fn open_page() -> i32 {
    let h: *mut c_void = workspace_find(SHEETS);
    return if !h.is_null() {
        (((SendMessageW(GetDlgItem(h, 10), 392u32, 0u64, 0i64) as u32) as i32) - 1)
    } else {
        (-2i32)
    };
}

unsafe fn project_rows(b: *mut Browser) {
    let p: i32 = (*b).index;
    let mut doc: *mut Json = null_mut::<Json>();
    let mut document: [i8; 1024] = [
        85i8, 110, 116, 105, 116, 108, 101, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if (*(app().path.as_ptr().cast::<u16>())) != 0 {
        let file: *mut u16 = wcsrchr(app().path.as_ptr().cast::<u16>(), 92u16);
        if (WideCharToMultiByte(
            65001u32,
            0u32,
            if !file.is_null() {
                file.offset(1isize)
            } else {
                (app().path.as_ptr().cast::<u16>())
            },
            -1i32,
            &raw mut document as *mut i8,
            ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
        {
            strcpy(
                &raw mut document as *mut i8,
                c"Current plan".as_ptr().cast_mut(),
            );
        }
    }
    let mut label: [i8; 1280] = [0; 1280];
    let mut hint: [i8; 1536] = [0; 1536];
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    if p == P_PROJECT {
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 1280]>(),
            c"%s (plan)".as_ptr().cast_mut(),
            &raw mut document as *mut i8,
        );
        doc = group_row(
            b,
            null_mut::<Json>(),
            c"doc".as_ptr().cast_mut(),
            &raw mut label as *mut i8,
            true,
        );
        mark_open(b, doc, true);
        let mut path: [i8; 1280] = [0; 1280];
        if (*(app().path.as_ptr().cast::<u16>())) == 0 {
            strcpy(
                &raw mut path as *mut i8,
                c"Not saved to a file yet".as_ptr().cast_mut(),
            );
        } else if (WideCharToMultiByte(
            65001u32,
            0u32,
            app().path.as_ptr().cast::<u16>(),
            -1i32,
            &raw mut path as *mut i8,
            ((size_of::<[i8; 1280]>() / size_of::<i8>()) as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
        {
            strcpy(&raw mut path as *mut i8, &raw mut document as *mut i8);
        }
        snprintf(
            &raw mut hint as *mut i8,
            size_of::<[i8; 1536]>(),
            c"Floors  %d\r\n%s".as_ptr().cast_mut(),
            count(levels),
            &raw mut path as *mut i8,
        );
        setstr(doc, c"hint".as_ptr().cast_mut(), &raw mut hint as *mut i8);
    }
    if p != P_WALK {
        let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
        let normal: *mut Json = group_row(
            b,
            doc,
            c"doc/cameras".as_ptr().cast_mut(),
            c"Cameras".as_ptr().cast_mut(),
            true,
        );
        let sections: *mut Json = group_row(
            b,
            doc,
            c"doc/sections".as_ptr().cast_mut(),
            c"Cross Sections".as_ptr().cast_mut(),
            true,
        );
        {
            let mut i: i32 = 0;
            while i < count(cams) {
                {
                    let c: *mut Json = at(cams, i);
                    let section: bool = (get(c, c"section".as_ptr().cast_mut())
                        != (null_mut::<c_void>() as *mut Json));
                    let floor0: *mut Json =
                        find_id(levels, text(c, c"levelId".as_ptr().cast_mut()));
                    let mut projection: [i8; 128] = [0; 128];
                    if is(
                        c,
                        c"kind".as_ptr().cast_mut(),
                        c"orthographic".as_ptr().cast_mut(),
                    ) {
                        strcpy(
                            &raw mut projection as *mut i8,
                            c"Orthographic".as_ptr().cast_mut(),
                        );
                    } else {
                        snprintf(
                            &raw mut projection as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"Perspective, %.0f\xc2\xb0 field of view"
                                .as_ptr()
                                .cast_mut(),
                            number(c, c"fov".as_ptr().cast_mut(), 60.0f64),
                        );
                    }
                    snprintf(
                        &raw mut hint as *mut i8,
                        size_of::<[i8; 1536]>(),
                        c"%s  %s%s%s\r\n%s".as_ptr().cast_mut(),
                        camera_type_name(c),
                        text(c, c"label".as_ptr().cast_mut()),
                        if !floor0.is_null() {
                            c"\r\n".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        text(floor0, c"name".as_ptr().cast_mut()),
                        &raw mut projection as *mut i8,
                    );
                    let row: *mut Json = project_row(
                        b,
                        if (section as i32) != 0 {
                            sections
                        } else {
                            normal
                        },
                        c,
                        NODE_CAMERA,
                        if (*text(c, c"name".as_ptr().cast_mut()) as i32) != 0 {
                            text(c, c"name".as_ptr().cast_mut())
                        } else {
                            c"Camera".as_ptr().cast_mut()
                        },
                        &raw mut hint as *mut i8,
                    );
                    mark_open(b, row, saved_camera_slot(id(c)) > 0);
                }
                i += 1;
            }
        }
        (SendMessageW(
            (*b).tree,
            (4352 + 19) as u32,
            0u64,
            handle_of(b, normal) as i64,
        ) as i32);
        (SendMessageW(
            (*b).tree,
            (4352 + 19) as u32,
            0u64,
            handle_of(b, sections) as i64,
        ) as i32);
        if p == P_CAMERAS {
            command_row(
                b,
                null_mut::<Json>(),
                CAM_PLACE,
                c"Place a camera".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                CAM_SECTION,
                c"Draw a cross section".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                CAM_SAVE,
                c"Save the current view".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
    }
    let walks: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    if count(walks) != 0 || p != P_PROJECT {
        let paths: *mut Json = group_row(
            b,
            doc,
            c"doc/walks".as_ptr().cast_mut(),
            c"Walkthroughs".as_ptr().cast_mut(),
            true,
        );
        {
            let mut i: i32 = 0;
            while i < count(walks) {
                {
                    let path: *mut Json = at(walks, i);
                    project_row(
                        b,
                        paths,
                        path,
                        NODE_PATH,
                        if (*text(path, c"name".as_ptr().cast_mut()) as i32) != 0 {
                            text(path, c"name".as_ptr().cast_mut())
                        } else {
                            c"Walkthrough".as_ptr().cast_mut()
                        },
                        c"Open this path and preview the walkthrough."
                            .as_ptr()
                            .cast_mut(),
                    );
                }
                i += 1;
            }
        }
        if p == P_WALK {
            command_row(
                b,
                null_mut::<Json>(),
                WALK_PATH,
                c"Draw a walkthrough path".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                CAM_PATH,
                c"Create an orbital path".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_PLAY,
                c"Play".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_STOP,
                c"Stop".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_KEY_ADD,
                c"Add a key frame".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_KEY_DELETE,
                c"Remove a key frame".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_FILE,
                c"Export movie...".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
    }
    if p != P_PROJECT {
        return;
    }
    let floors: *mut Json = group_row(
        b,
        doc,
        c"doc/floors".as_ptr().cast_mut(),
        c"Floor Levels".as_ptr().cast_mut(),
        true,
    );
    let mut first: i32 = 0;
    while first < count(levels)
        && !is(
            at(levels, first),
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        )
    {
        first += 1;
    }
    if first >= count(levels) {
        first = 0;
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let level: *mut Json = at(levels, i);
                let mut a: [i8; 64] = [0; 64];
                let mut h: [i8; 64] = [0; 64];
                plan_length(
                    &raw mut a as *mut i8,
                    num(level, c"elevation".as_ptr().cast_mut()),
                    plan(),
                );
                plan_length(
                    &raw mut h as *mut i8,
                    num(level, c"height".as_ptr().cast_mut()),
                    plan(),
                );
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 1536]>(),
                    c"Floor %d\r\nElevation %s, wall height %s"
                        .as_ptr()
                        .cast_mut(),
                    (i - first) + 1,
                    &raw mut a as *mut i8,
                    &raw mut h as *mut i8,
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 1280]>(),
                    c"%s%s".as_ptr().cast_mut(),
                    text(level, c"name".as_ptr().cast_mut()),
                    if i == app().level.get() {
                        c" (current)".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                mark_open(
                    b,
                    project_row(
                        b,
                        floors,
                        level,
                        NODE_FLOOR,
                        &raw mut label as *mut i8,
                        &raw mut hint as *mut i8,
                    ),
                    i == app().level.get(),
                );
            }
            i += 1;
        }
    }
    let lists: *mut Json = group_row(
        b,
        doc,
        c"doc/mlists".as_ptr().cast_mut(),
        c"Materials Lists".as_ptr().cast_mut(),
        false,
    );
    mark_open(
        b,
        command_row(
            b,
            lists,
            ESTIMATE,
            c"Materials List".as_ptr().cast_mut(),
            c"Calculate the materials for this plan."
                .as_ptr()
                .cast_mut(),
        ),
        workspace_find(ESTIMATE) != null_mut::<c_void>(),
    );
    let saved: *mut Json = get(plan(), c"materialsLists".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(saved) {
            {
                let o: *mut Json = at(saved, i);
                project_row(
                    b,
                    lists,
                    o,
                    NODE_LIST,
                    text(o, c"name".as_ptr().cast_mut()),
                    if (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"report".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"Saved report".as_ptr().cast_mut()
                    } else {
                        c"Live list".as_ptr().cast_mut()
                    },
                );
            }
            i += 1;
        }
    }
    let views: *mut Json = group_row(
        b,
        doc,
        c"doc/planviews".as_ptr().cast_mut(),
        c"Plan Views".as_ptr().cast_mut(),
        false,
    );
    let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let o: *mut Json = at(sets, i);
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 1280]>(),
                    c"%s View%s".as_ptr().cast_mut(),
                    text(o, c"name".as_ptr().cast_mut()),
                    if (is(plan(), c"activeLayerSet".as_ptr().cast_mut(), id(o)) as i32) != 0 {
                        c" (current)".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 1536]>(),
                    c"Saved Plan View\r\nLayer set  %s".as_ptr().cast_mut(),
                    text(o, c"name".as_ptr().cast_mut()),
                );
                mark_open(
                    b,
                    project_row(
                        b,
                        views,
                        o,
                        NODE_LAYER_SET,
                        &raw mut label as *mut i8,
                        &raw mut hint as *mut i8,
                    ),
                    is(plan(), c"activeLayerSet".as_ptr().cast_mut(), id(o)),
                );
            }
            i += 1;
        }
    }
    let schedules: *mut Json = group_row(
        b,
        doc,
        c"doc/schedules".as_ptr().cast_mut(),
        c"Schedules".as_ptr().cast_mut(),
        false,
    );
    let defs: *mut Json = get(scene_library().data, c"schedules".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defs) {
            {
                let o: *mut Json = at(defs, i);
                let cols: *mut Json = get(o, c"columns".as_ptr().cast_mut());
                strcpy(
                    &raw mut hint as *mut i8,
                    c"Schedule\r\n".as_ptr().cast_mut(),
                );
                {
                    let mut j: i32 = 0;
                    while j < count(cols) {
                        {
                            let used: usize = strlen(&raw mut hint as *mut i8);
                            snprintf(
                                (&raw mut hint as *mut i8).offset(used as isize),
                                size_of::<[i8; 1536]>() - used,
                                c"%s%s".as_ptr().cast_mut(),
                                if j != 0 {
                                    c", ".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                text(at(cols, j), c"label".as_ptr().cast_mut()),
                            );
                        }
                        j += 1;
                    }
                }
                project_row(
                    b,
                    schedules,
                    o,
                    NODE_SCHEDULE,
                    text(o, c"title".as_ptr().cast_mut()),
                    &raw mut hint as *mut i8,
                );
            }
            i += 1;
        }
    }
    (SendMessageW(
        (*b).tree,
        (4352 + 19) as u32,
        0u64,
        handle_of(b, schedules) as i64,
    ) as i32);
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 1280]>(),
        c"%s (layout)".as_ptr().cast_mut(),
        &raw mut document as *mut i8,
    );
    let layout: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"layout".as_ptr().cast_mut(),
        &raw mut label as *mut i8,
        true,
    );
    let pages: *mut Json = group_row(
        b,
        layout,
        c"layout/pages".as_ptr().cast_mut(),
        c"Pages".as_ptr().cast_mut(),
        true,
    );
    let current: i32 = open_page();
    mark_open(b, layout, current >= (-1i32));
    mark_open(
        b,
        command_row(
            b,
            pages,
            SHEETS,
            c"Open Layout".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        current >= (-1i32),
    );
    let sheets: *mut Json = property(plan(), c"layout.sheets".as_ptr().cast_mut());
    snprintf(
        &raw mut hint as *mut i8,
        size_of::<[i8; 1536]>(),
        c"Pages  %d".as_ptr().cast_mut(),
        count(sheets),
    );
    setstr(
        layout,
        c"hint".as_ptr().cast_mut(),
        &raw mut hint as *mut i8,
    );
    {
        let mut i: i32 = 0;
        while i < count(sheets) {
            {
                let s: *mut Json = at(sheets, i);
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 1280]>(),
                    c"%s   %s".as_ptr().cast_mut(),
                    text(s, c"number".as_ptr().cast_mut()),
                    text(s, c"name".as_ptr().cast_mut()),
                );
                let items: i32 = count(get(s, c"items".as_ptr().cast_mut()));
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 1536]>(),
                    c"%s page    %s %s\r\nItems  %d%s%s".as_ptr().cast_mut(),
                    if items != 0 {
                        c"Used".as_ptr().cast_mut()
                    } else {
                        c"Blank".as_ptr().cast_mut()
                    },
                    text(s, c"paper".as_ptr().cast_mut()),
                    text(s, c"orientation".as_ptr().cast_mut()),
                    items,
                    if (*text(s, c"description".as_ptr().cast_mut()) as i32) != 0 {
                        c"\r\n".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    text(s, c"description".as_ptr().cast_mut()),
                );
                mark_open(
                    b,
                    project_row(
                        b,
                        pages,
                        s,
                        NODE_SHEET,
                        &raw mut label as *mut i8,
                        &raw mut hint as *mut i8,
                    ),
                    current == i,
                );
            }
            i += 1;
        }
    }
}

impl PanelRows {
    fn layers(
        &mut self,
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        prefs: PlanRef<'_>,
        stats: PlanRef<'_>,
        three: bool,
        has_selection: bool,
    ) {
        let sets = drawing.field(c"layerSets");
        if sets.count() > 0 {
            let group = self.group(None, c"sets", c"Saved Plan Views", false);
            for set in sets.children() {
                self.project(
                    group,
                    set,
                    NODE_LAYER_SET,
                    set.text(c"name"),
                    Some(c"Change the active layer set."),
                );
            }
        }
        let imported = imported_layer_rows(drawing);
        let used = prefs.flag(c"layersUsedOnly");
        let follow = has_selection && prefs.flag(c"layersSelectedOnly");
        for (items, user) in [
            (library.field(c"layers"), false),
            (drawing.field(c"userLayers"), true),
            (imported.view(), false),
        ] {
            for entry in items.children() {
                if self.parent.len() >= PANEL_ROWS {
                    return;
                }
                let category = if user {
                    c"User Defined"
                } else {
                    entry.text(c"group")
                };
                let name = entry.text(c"name");
                if !self.matches(name, category) {
                    continue;
                }
                let key = bounded_label(&[if user { c"user:" } else { c"" }, entry.id()], 511);
                let stat = stats.field(&key);
                let count = stat.num(c"total");
                let selected = stat.num(c"selected");
                if (used && count == 0.) || (follow && selected <= 0.) {
                    continue;
                }
                let group = bounded_label(&[c"layers/", category], 511);
                let parent = self.group(
                    None,
                    &group,
                    if category.is_empty() {
                        c"Other"
                    } else {
                        category
                    },
                    true,
                );
                let locked = !key.is_empty() && drawing.field(c"layerLocks").flag(&key);
                let shown = layer_visible(drawing, &key, three);
                let label = bounded_label(
                    &[
                        if shown { c"[x] " } else { c"[ ] " },
                        name,
                        if locked { c" (locked)" } else { c"" },
                        if selected > 0. { c" (selected)" } else { c"" },
                    ],
                    1023,
                );
                let Some(i) = self.push(parent, NODE_LAYER, &key, &label) else {
                    return;
                };
                let status = |dim| {
                    if layer_visible(drawing, &key, dim) {
                        "on"
                    } else {
                        "off"
                    }
                };
                let action = if locked {
                    "Locked. Right-click to unlock."
                } else {
                    "Right-click for layer options."
                };
                let hint = CString::new(format!(
                    "{} objects, {} selected. Plan {}, 3D {}. {action}",
                    count as i32,
                    selected as i32,
                    status(false),
                    status(true)
                ))
                .unwrap_or_default();
                self.edit(i).set_text(c"hint", &hint);
            }
        }
        self.command(None, MANAGE_LAYERS, c"Layer Display Options...", None);
        self.command(None, NEW_LAYER, c"New Layer...", None);
    }
}

/// # Safety
/// The editor thread owns the floor graph and the live document. Copy
/// all labels and hints before the first tree control notification.
unsafe fn layer_rows(b: *mut Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let mut table = PanelRows::new(unsafe { (*b).query });
    let stats = unsafe { drawing_layer_stats() };
    unsafe {
        read_catalogs(|data| {
            table.layers(
                data.library,
                data.plan,
                PlanRef::from_raw(app().prefs.get()),
                stats.view(),
                app().view.get() != PLAN_VIEW,
                selection_count() != 0,
            )
        })
    };
    unsafe { table.publish(&tree) }
}

#[test]
fn layer_browser_filters_use_selected_user_layer_and_keep_the_full_hint() {
    let drawing=json::Owned::from_bytes(br#"{"userLayers":[{"id":"wall","name":"Wall"},{"id":"light","name":"Lighting"}],"layerLocks":{"user:light":true},"layers3d":{"user:light":false}}"#).unwrap();
    let stats = json::Owned::from_bytes(
        br#"{"user:wall":{"total":3},"user:light":{"total":5,"selected":1}}"#,
    )
    .unwrap();
    let prefs =
        json::Owned::from_bytes(br#"{"layersUsedOnly":true,"layersSelectedOnly":true}"#).unwrap();
    let mut table = PanelRows::new([0; 512]);
    table.layers(
        PlanRef::empty(),
        drawing.view(),
        prefs.view(),
        stats.view(),
        true,
        true,
    );
    assert_eq!(table.parent.len(), 4);
    assert_eq!(table.parent[1], Some(0));
    assert!(table.row(1).is(c"id", c"user:light"));
    assert!(table
        .row(1)
        .is(c"label", c"[ ] Lighting (locked) (selected)"));
    assert!(table.row(1).is(
        c"hint",
        c"5 objects, 1 selected. Plan on, 3D off. Locked. Right-click to unlock."
    ));
}

/// # Safety
/// The caller is filling the history panel on its owning thread.
unsafe fn history_rows(b: *mut Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let Some(list) = HistoryList::capture() else {
        return;
    };
    let position = list.position;
    let current = || tree.current() && position.active();
    // SAFETY: the ticket pins the panel. Enabling a child can notify
    // its parent and replace the history, the tree, or both.
    unsafe { EnableWindow((*b).home, i32::from(position.current > 0)) };
    if !current() {
        return;
    }
    unsafe { EnableWindow((*b).favorite, i32::from(position.current < position.last)) };
    if !current() {
        return;
    }
    if position.limit == 0 {
        unsafe {
            command_row(
                b,
                null_mut(),
                PREFERENCES,
                c"Undo is turned off".as_ptr().cast_mut(),
                c"Open Preferences and choose General to enable Undo."
                    .as_ptr()
                    .cast_mut(),
            )
        };
        return;
    }
    // SAFETY: all entries are owned and the query is copied before
    // inserting anything in the native tree.
    let query = unsafe { (*b).query };
    unsafe { (*b).history = Some(position) };
    for entry in list.entries {
        if !label_matches(&query, &entry.label, c"") {
            continue;
        }
        let index = entry.index;
        let key = CString::new(format!("step:{index}")).unwrap_or_default();
        let root = -65536isize as *mut c_void;
        // SAFETY: the panel is pinned, and insertion copies both strings.
        let row = unsafe { add_tree_row(b, root, NODE_STEP, &key, &entry.label) };
        if !current() || row.is_null() {
            return;
        }
        let hint = if index <= position.current {
            c"Return to this step. You can redo later steps until the next edit."
        } else {
            c"Redo through this step."
        };
        // SAFETY: only this generation can hold the inserted row. End
        // its mutable borrow before notifying the control.
        {
            let mut step = unsafe { PlanEdit::from_raw(row) };
            step.set_number(c"step", f64::from(index));
            step.set_text(c"hint", hint);
        }
        if index == position.current {
            unsafe {
                (*b).selected = fixed_text(&key);
                mark_open(b, row, true)
            };
            if !current() {
                return;
            }
        }
    }
}

unsafe fn info_row(b: *mut Browser, g: *mut Json, key: *mut i8, label: *mut i8, value: *mut i8) {
    if (*value) == 0 {
        return;
    }
    let mut line: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut line as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s   %s".as_ptr().cast_mut(),
        label,
        value,
    );
    if match_label(b, &raw mut line as *mut i8, null_mut::<i8>()) {
        new_row(b, g, NODE_INFO, key, &raw mut line as *mut i8);
    }
}

const B_VALUE: i32 = 76;
const B_OPTION: i32 = 77;
#[derive(Clone, Copy)]
struct PropertyFormat {
    length: LengthFormat,
    unit: i32,
    pitch_degrees: bool,
}

impl PropertyFormat {
    fn read(drawing: PlanRef<'_>) -> Self {
        Self {
            length: LengthFormat::of(drawing),
            unit: plan_units(drawing),
            pitch_degrees: drawing.settings().flag(c"roofPitchDegrees"),
        }
    }

    fn units(self, kind: i32) -> i32 {
        if kind == ROOF_PITCH && self.pitch_degrees {
            PITCH_ANGLE
        } else {
            kind
        }
    }

    fn value(self, field: PlanRef<'_>) -> CString {
        if field.flag(c"mixed") {
            return c"Multiple values".to_owned();
        }
        let value = field.text(c"value");
        let n = field.num(c"value");
        let kind = self.units(field.num(c"type") as i32);
        match kind {
            CHECK_BOX => if field.flag(c"value") { c"Yes" } else { c"No" }.to_owned(),
            CHOICE => {
                let item = field.field(c"items").find_id(value);
                let label = if item.is_null() {
                    value
                } else {
                    item.text(c"label")
                };
                bounded_label(&[label], 4095)
            }
            LABEL | HEX_COLOR => bounded_label(&[value], 4095),
            DISTANCE | POSITIVE => CString::new(self.length.text(n).as_bytes()).unwrap_or_default(),
            PAPER_LENGTH | PAPER_HEIGHT => {
                let inches = if kind == PAPER_HEIGHT {
                    n * 0.718 / 72.
                } else {
                    n
                };
                let unit = if self.unit >= MM { MM } else { INCHES };
                CString::new(measurement_text(inches, unit, 64, 1).as_bytes()).unwrap_or_default()
            }
            DEGREES => decimal_key(n * 180. / std::f64::consts::PI),
            PITCH_ANGLE => decimal_key((n / 12.).atan() * 180. / std::f64::consts::PI),
            _ => decimal_key(n),
        }
    }

    fn line(self, field: PlanRef<'_>, query: &[u16]) -> Option<PropertyLine> {
        let kind = field.num(c"type") as i32;
        if matches!(kind, ACTION_FIELD | READ_FIELD) {
            return None;
        }
        let suffix = match (kind, self.pitch_degrees) {
            (ROOF_PITCH, true) => c" (degrees)",
            (ROOF_PITCH, false) => c" (in 12)",
            _ => c"",
        };
        let value = bounded_label(&[&self.value(field)], 800);
        let label = bounded_label(&[field.text(c"label"), suffix, c"   ", &value], 1023);
        let section = field.text(c"page");
        if !label_matches(query, &label, section) {
            return None;
        }
        let name = field.key()?;
        Some(PropertyLine {
            page: bounded_label(&[c"page:", section], 1099),
            section: section.to_owned(),
            key: bounded_label(&[c"prop:", name], 1099),
            name: name.to_owned(),
            label,
        })
    }
}

struct PropertyLine {
    page: CString,
    section: CString,
    key: CString,
    name: CString,
    label: CString,
}

/// Keep the panel alive and remember the exact tree being filled. A
/// synchronous tree message may close the panel or replace all its rows.
struct PanelTree {
    owner: Rc<Panel>,
    generation: u32,
}

impl PanelTree {
    fn capture(b: *mut Browser) -> Option<Self> {
        let owner = browser_owner(b)?;
        // SAFETY: the registration pins this Cell on its owning thread.
        let generation = unsafe { (*owner.state.as_ptr()).tree_generation };
        Some(Self { owner, generation })
    }

    fn current(&self) -> bool {
        registered_panel(self.owner.ticket).is_some_and(|p| Rc::ptr_eq(&self.owner,&p))
            // SAFETY: the registered panel is pinned during this scalar read.
            && unsafe { (*self.owner.state.as_ptr()).tree_generation == self.generation }
    }

    /// # Safety
    /// The registered tree is live on its editor thread. Windows takes
    /// a copy of the strings during insertion. A notification can rebuild
    /// or close the panel, so only the current generation can continue.
    unsafe fn group(&self, key: &CStr, label: &CStr, expanded: bool) -> Option<*mut c_void> {
        if !self.current() {
            return None;
        }
        let b = self.owner.state.as_ptr();
        // SAFETY: no control messages while the old row is inspected.
        let existing = unsafe { (*b).rows_view().find_id(key) };
        if !existing.is_null() {
            return Some(unsafe { (*b).handle(existing.number(c"index", -1.) as i32) });
        }
        let root = -65536isize as *mut c_void;
        let row = unsafe { add_tree_row(b, root, NODE_FOLDER, key, label) };
        if !self.current() || row.is_null() {
            return None;
        }
        // SAFETY: the table still owns this new row. Save only its native
        // handle across subsequent calls, never its address.
        let mut row = unsafe { PlanEdit::from_raw(row) };
        row.set_flag(c"expanded", expanded);
        let index = row.view().number(c"index", -1.) as i32;
        Some(unsafe { (*b).handle(index) })
    }

    /// # Safety
    /// The caller owns the live panel's controls on the editor thread.
    unsafe fn insert(&self, line: PropertyLine) -> bool {
        let Some(handle) = (unsafe { self.group(&line.page, &line.section, true) }) else {
            return false;
        };
        let row = unsafe {
            add_tree_row(
                self.owner.state.as_ptr(),
                handle,
                NODE_FIELD,
                &line.key,
                &line.label,
            )
        };
        if !self.current() || row.is_null() {
            return false;
        }
        // SAFETY: no more messages before writing to this checked row.
        unsafe { PlanEdit::from_raw(row) }.set_text(c"field", &line.name);
        true
    }

    /// # Safety
    /// Run on the current panel's thread. The supplied page is private.
    unsafe fn show(&self, page: PropertyPage) {
        if !self.current() {
            return;
        }
        let b = self.owner.state.as_ptr();
        // SAFETY: publish all field descriptors in one step, then release
        // the panel borrow before any nested notification can use it.
        let query = unsafe {
            (*b).fields = page.fields;
            (*b).placement = page.placement;
            (*b).defaults_key = fixed_text(page.defaults.as_deref().unwrap_or(c""));
            (*b).query
        };
        let root = -65536isize as *mut c_void;
        let mut parent = root;
        for line in page.lines {
            if !self.current() {
                return;
            }
            match line {
                PanelLine::Group(key, label, expanded) => {
                    let Some(handle) = (unsafe { self.group(key, &label, expanded) }) else {
                        return;
                    };
                    parent = handle;
                }
                PanelLine::Root => parent = root,
                PanelLine::Fields => unsafe { property_field_rows(b) },
                PanelLine::Info(key, label) => {
                    if label_matches(&query, &label, c"") {
                        unsafe { add_tree_row(b, parent, NODE_INFO, &key, &label) };
                    }
                }
                PanelLine::Command {
                    cmd,
                    caption,
                    hint,
                    section,
                    tool,
                } => {
                    if !label_matches(&query, caption, hint.unwrap_or(c"")) {
                        continue;
                    }
                    let key = if tool {
                        c"tool:defaults".to_owned()
                    } else {
                        CString::new(format!("cmd:{cmd}")).unwrap_or_default()
                    };
                    let row = unsafe { add_tree_row(b, parent, NODE_COMMAND, &key, caption) };
                    if !self.current() || row.is_null() {
                        return;
                    }
                    // SAFETY: the row was resolved in this generation and
                    // none of the following changes can send messages.
                    let mut row = unsafe { PlanEdit::from_raw(row) };
                    row.set_number(c"command", f64::from(cmd));
                    if let Some(hint) = hint {
                        row.set_text(c"hint", hint);
                    }
                    if let Some(section) = section {
                        row.set_text(c"section", &section);
                    }
                }
            }
        }
    }
}

/// # Safety
/// The panel is registered on the editor thread and owns its controls.
unsafe fn property_field_rows(b: *mut Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    // SAFETY: snapshot all labels and IDs before inserting any of them.
    let lines: Vec<_> = unsafe {
        let format = PropertyFormat::read(PlanRef::from_raw(plan()));
        let state = &*b;
        state
            .property_table()
            .children()
            .filter_map(|row| format.line(row, &state.query))
            .collect()
    };
    for line in lines {
        if !unsafe { tree.insert(line) } {
            break;
        }
    }
}

struct FloorProperties {
    fields: json::Owned,
    name: CString,
    elevation: CString,
    totals: [(&'static CStr, &'static CStr, CString); 4],
}

impl FloorProperties {
    fn read(drawing: PlanRef<'_>, index: i32, active: FaceView<'_>) -> Self {
        let levels = drawing.field(c"levels");
        let level = levels.at(index);
        let lo = if level.is(c"kind", c"floor") { 24. } else { 1. };
        let mut fields = json::Owned::empty_object();
        for (key, label, kind, min, max) in [
            (c"name", c"Floor name", LABEL, 0., 0.),
            (c"height", c"Ceiling height", POSITIVE, lo, 12000.),
            (c"floorThickness", c"Floor thickness", DISTANCE, 0., 1200.),
        ] {
            let mut table = fields.edit();
            let mut row = table.ensure_object(key);
            row.set_text(c"page", c"Floor");
            row.set_text(c"label", label);
            row.set_number(c"type", f64::from(kind));
            row.set_number(c"min", min);
            row.set_number(c"max", max);
            row.copy_value(c"value", level.field(key));
        }
        let mut total = 0.;
        let mut current = 0.;
        for (i, floor) in levels.children().enumerate() {
            let area = if i as i32 == index {
                current = active.rooms().iter().map(|room| room.area).sum::<f64>();
                current
            } else {
                let graph = DetectedFaces::new(drawing, floor.id());
                graph.rooms().iter().map(|room| room.area).sum::<f64>()
            };
            total += area;
        }
        let area = |n| {
            CString::new(area_text(n, plan_units(drawing) >= MM).as_bytes()).unwrap_or_default()
        };
        let number = |n: usize| CString::new(n.to_string()).unwrap_or_default();
        Self {
            fields,
            name: level.text(c"name").to_owned(),
            elevation: CString::new(plan_length_text(drawing, level.num(c"elevation")).as_bytes())
                .unwrap_or_default(),
            totals: [
                (
                    c"roomCount",
                    c"Rooms on this floor",
                    number(active.rooms().len()),
                ),
                (c"floorArea", c"Area on this floor", area(current)),
                (c"floorCount", c"Floors", number(levels.count() as usize)),
                (c"planArea", c"Total interior area", area(total)),
            ],
        }
    }
}

/// Build a complete page without lending the active drawing, selection
/// or field table to a tree notification.
#[derive(Default)]
struct PropertyPage {
    fields: Option<json::Owned>,
    placement: i32,
    defaults: Option<CString>,
    lines: Vec<PanelLine>,
}

enum PanelLine {
    Group(&'static CStr, CString, bool),
    Root,
    Fields,
    Info(CString, CString),
    Command {
        cmd: i32,
        caption: &'static CStr,
        hint: Option<&'static CStr>,
        section: Option<CString>,
        tool: bool,
    },
}

impl PropertyPage {
    fn group(&mut self, key: &'static CStr, caption: &CStr, expanded: bool) {
        self.lines
            .push(PanelLine::Group(key, caption.to_owned(), expanded));
    }

    fn info(&mut self, key: &CStr, name: &CStr, value: &CStr) {
        if !value.is_empty() {
            self.lines.push(PanelLine::Info(
                key.to_owned(),
                bounded_label(&[name, c"   ", value], 1023),
            ));
        }
    }

    fn command(&mut self, cmd: i32, caption: &'static CStr) {
        self.action(cmd, caption, None);
    }

    fn action(&mut self, cmd: i32, caption: &'static CStr, hint: Option<&'static CStr>) {
        self.lines.push(PanelLine::Command {
            cmd,
            caption,
            hint,
            section: None,
            tool: false,
        });
    }

    fn edit_defaults(&mut self, section: &CStr, tool: bool) {
        self.lines.push(PanelLine::Command {
            cmd: DEFAULTS,
            caption: c"Edit Tool Defaults...",
            hint: Some(c"These settings are saved in the plan."),
            section: Some(section.to_owned()),
            tool,
        });
    }

    fn show_fields(&mut self, fields: Option<json::Owned>) {
        self.fields = fields;
        self.lines.push(PanelLine::Fields);
    }

    fn floor(floor: FloorProperties) -> Self {
        let mut page = Self::default();
        page.group(c"page:Floor", &floor.name, true);
        page.show_fields(Some(floor.fields));
        page.info(c"elevation", c"Floor elevation", &floor.elevation);
        page.group(c"totals", c"Plan totals", true);
        for (key, label, value) in floor.totals {
            page.info(key, label, &value);
        }
        page
    }

    fn selected(
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        rows: &[SelectedRow<'_>],
        fields: json::Owned,
    ) -> Self {
        let mut page = Self::default();
        let Some(first) = rows.first() else {
            return page;
        };
        // A framing preview has its own display layer, but no saved group.
        let group = |entry: &SelectedRow<'_>| {
            if entry.source == SelectionOrigin::FramingPreview {
                c""
            } else {
                entry.group
            }
        };
        let kind = group(first);
        let row = first.row;
        let title = if rows.len() > 1 {
            CString::new(format!("{} objects selected", rows.len())).unwrap_or_default()
        } else {
            bounded_label(&[c"Selected   ", kind], 1023)
        };
        page.group(c"main", &title, true);
        page.action(SPEC, c"Open Object...", Some(c"Edit the selected objects."));
        if kind == c"decks" && !row.is(c"kind", c"patio") {
            page.action(
                DECK_TO_ROOM,
                c"Convert to Room...",
                Some(c"Create a deck or porch room bounded by editable railing walls."),
            );
        }
        if rows.len() > 1 {
            // Keep first-occurrence order for the selection summary.
            let mut counts: Vec<(&CStr, usize)> = Vec::new();
            for entry in rows {
                let key = group(entry);
                let key = if key.is_empty() { c"items" } else { key };
                if let Some((_, count)) = counts.iter_mut().find(|(name, _)| *name == key) {
                    *count += 1;
                } else {
                    counts.push((key, 1));
                }
            }
            for (key, count) in counts {
                let count = CString::new(count.to_string()).unwrap_or_default();
                page.lines.push(PanelLine::Info(
                    bounded_label(&[c"summary:", key], 159),
                    bounded_label(&[&count, c" ", key], 159),
                ));
            }
            page.command(ROTATE_ITEM, c"Rotate 90 degrees");
            page.command(DELETE_ITEM, c"Delete selected objects");
        }
        let layer = fields.view().has(c"$layer");
        page.show_fields(Some(fields));
        page.lines.push(PanelLine::Root);
        if layer {
            page.command(NEW_LAYER, c"New Layer...");
        }
        if rows.len() == 1 {
            page.group(c"details", c"Object details", false);
            page.info(c"identifier", c"ID", row.id());
            for (key, label, name) in [
                (c"name", c"Name", c"name"),
                (c"label", c"Label", c"label"),
                (c"type", c"Type", c"kind"),
                (c"catalog", c"Library item", c"catalogId"),
                (c"style", c"Style", c"style"),
            ] {
                page.info(key, label, row.text(name));
            }
            let floor = drawing.field(c"levels").find_id(row.text(c"levelId"));
            page.info(c"floor", c"Floor", floor.text(c"name"));
            let fallback = if first.source == SelectionOrigin::FramingPreview {
                c"framing"
            } else {
                group_layer_name(library, drawing, kind, row)
            };
            let layer = assigned_layer(drawing, kind, row, Some(fallback)).unwrap_or(fallback);
            page.info(c"layer", c"Layer", layer);
            let lengths = LengthFormat::of(drawing);
            let format = |n| CString::new(lengths.text(n).as_bytes()).unwrap_or_default();
            for (key, label) in [
                (c"x", c"X"),
                (c"y", c"Y"),
                (c"elevation", c"Elevation"),
                (c"width", c"Width"),
                (c"depth", c"Depth"),
                (c"height", c"Height"),
                (c"sill", c"Sill"),
                (c"thickness", c"Thickness"),
                (c"offset", c"Offset"),
                (c"radius", c"Radius"),
            ] {
                if row.field(key).kind() == NUMBER {
                    page.info(key, label, &format(row.num(key)));
                }
            }
            if kind == c"walls" {
                page.info(c"length", c"Length", &format(length(row.direction())));
            }
            if row.has(c"rotation") {
                let degrees = row.num(c"rotation") * 180. / std::f64::consts::PI;
                let number = CString::new(format!("{degrees:.2} degrees")).unwrap_or_default();
                page.info(c"rotation", c"Rotation", &bounded_label(&[&number], 63));
            }
            page.lines.push(PanelLine::Root);
        }
        page.command(MANAGE_LAYERS, c"Active Layer Display Options...");
        page
    }
}

impl Browser {
    fn property(&self, row: PlanRef<'_>) -> PlanRef<'_> {
        if row.num(c"type") as i32 == NODE_FIELD {
            self.property_table().field(row.text(c"field"))
        } else {
            PlanRef::empty()
        }
    }

    fn input_for(&self, row: PlanRef<'_>) -> *mut c_void {
        let field = self.property(row);
        if field.is_null() {
            null_mut()
        } else if matches!(field.num(c"type") as i32, CHECK_BOX | CHOICE) {
            self.option
        } else {
            self.value
        }
    }
}

/// A panel can survive several complete trees. A single tree can load
/// several fields while a control message is still on the stack.
struct PropertyControls {
    tree: PanelTree,
    selection: u64,
    field: u64,
    edit: *mut c_void,
    combo: *mut c_void,
    apply: *mut c_void,
    info: *mut c_void,
    list: *mut c_void,
}

impl PropertyControls {
    fn capture(b: *mut Browser, loading: bool) -> Option<Self> {
        let tree = PanelTree::capture(b)?;
        let owner = &tree.owner;
        if loading {
            owner
                .property_epoch
                .set(owner.property_epoch.get().wrapping_add(1));
        }
        // SAFETY: registration pins the current controls. No window
        // messages occur during these short scalar reads from the Cell.
        let state = unsafe { &*owner.state.as_ptr() };
        if state.value.is_null() || state.option.is_null() {
            return None;
        }
        Some(Self {
            selection: owner.preview_epoch.get(),
            field: owner.property_epoch.get(),
            edit: state.value,
            combo: state.option,
            apply: state.use_,
            info: state.info,
            list: state.tree,
            tree,
        })
    }

    fn current(&self) -> bool {
        self.tree.current()
            && self.tree.owner.property_epoch.get() == self.field
            && self.tree.owner.preview_epoch.get() == self.selection
    }

    fn snapshot(&self, row: PlanRef<'_>) -> Option<json::Owned> {
        if !self.current() {
            return None;
        }
        // SAFETY: the caller holds this panel on the editor thread. No
        // borrow of its table survives the copy.
        unsafe { (*self.tree.owner.state.as_ptr()).property(row) }.duplicate()
    }

    /// # Safety
    /// The pinned panel owns a live edit or combo control on this thread.
    unsafe fn focus(&self, choice: bool) {
        if !self.current() {
            return;
        }
        // SAFETY: focusing can synchronously select another field.
        unsafe { SetFocus(if choice { self.combo } else { self.edit }) };
        if !choice && self.current() {
            unsafe { SendMessageW(self.edit, 177, 0, -1) };
        }
    }

    /// # Safety
    /// The panel is live on its owning thread. The private descriptor is
    /// independent of all panel state, including the current row table.
    unsafe fn load(&self, field: PlanRef<'_>, format: PropertyFormat) {
        if !self.current() {
            return;
        }
        if field.is_null() {
            unsafe { ShowWindow(self.edit, 0) };
            if self.current() {
                unsafe { ShowWindow(self.combo, 0) };
            }
            return;
        }
        let mixed = field.flag(c"mixed");
        let kind = field.num(c"type") as i32;
        if matches!(kind, CHECK_BOX | CHOICE) {
            // SAFETY: the control copies the supplied text synchronously.
            // Recheck the row after every potentially reentrant message.
            unsafe { SendMessageW(self.combo, 331, 0, 0) };
            let mut selected = -1;
            if kind == CHECK_BOX {
                for caption in [wide_ptr!("No"), wide_ptr!("Yes")] {
                    if !self.current() {
                        return;
                    }
                    unsafe { SendMessageW(self.combo, 323, 0, caption as i64) };
                }
                selected = i32::from(field.flag(c"value"));
            } else {
                for (slot, item) in field.field(c"items").children().enumerate() {
                    if !self.current() {
                        return;
                    }
                    let mut caption = [0; 512];
                    write_wide(&mut caption, item.text(c"label"));
                    let result =
                        unsafe { SendMessageW(self.combo, 323, 0, caption.as_ptr() as i64) };
                    let Ok(index) = i32::try_from(result) else {
                        return;
                    };
                    if !self.current() {
                        return;
                    }
                    if index >= 0 {
                        unsafe { SendMessageW(self.combo, 337, index as u64, slot as i64) };
                    }
                    if field.is(c"value", item.id()) {
                        selected = index;
                    }
                }
            }
            if !self.current() {
                return;
            }
            let index = if mixed { -1 } else { selected };
            unsafe { SendMessageW(self.combo, 334, index as u64, 0) };
        } else {
            let mut label = [0; 1024];
            if !mixed {
                write_wide(&mut label, &format.value(field));
            }
            // SAFETY: label is terminated and remains live until SetWindowText
            // returns. A nested selection owns any newer value and cue.
            unsafe { SetWindowTextW(self.edit, label.as_mut_ptr()) };
            if !self.current() {
                return;
            }
            unsafe { SendMessageW(self.edit, 185, 0, 0) };
            if !self.current() {
                return;
            }
            let cue = if mixed {
                wide_ptr!("Multiple values")
            } else {
                wide_ptr!("")
            };
            unsafe { SendMessageW(self.edit, 5377, 1, cue as i64) };
        }
        if self.current() {
            unsafe { EnableWindow(self.apply, 0) };
        }
    }

    /// # Safety
    /// The panel's editor controls belong to the current thread.
    unsafe fn restore(&self, field: PlanRef<'_>, format: PropertyFormat) {
        unsafe { self.load(field, format) };
        if self.current() {
            unsafe { SetFocus(self.list) };
        }
    }
}

/// # Safety
/// The registered panel and current drawing must be live on this thread.
/// The supplied tree row is borrowed only to locate an owned field.
unsafe fn property_load(b: *mut Browser, row: PlanRef<'_>) {
    let Some(ui) = PropertyControls::capture(b, true) else {
        return;
    };
    let field = ui.snapshot(row);
    let format = PropertyFormat::read(unsafe { PlanRef::from_raw(plan()) });
    // SAFETY: only the copied field and display settings are used from now on.
    unsafe {
        ui.load(
            field.as_ref().map_or_else(PlanRef::empty, |f| f.view()),
            format,
        )
    };
}

// Placement choices affect the live tool. They never become plan settings.
fn tool_choices<'a>(
    fields: PlanEdit<'a>,
    page: &CStr,
    key: &CStr,
    label: &CStr,
    value: &CStr,
) -> PlanEdit<'a> {
    let mut fields = fields;
    fields.replace_object(key);
    let mut row = fields.into_field(key);
    row.set_text(c"page", page);
    row.set_text(c"label", label);
    row.set_number(c"type", f64::from(CHOICE));
    row.set_text(c"value", value);
    row.set_flag(c"tool", true);
    row.replace(c"items", json::Owned::empty_array());
    row.into_field(c"items")
}

fn tool_option(choices: &mut PlanEdit<'_>, key: &CStr, label: &CStr) {
    let mut item = choices.append_object();
    item.set_text(c"id", key);
    item.set_text(c"label", label);
}

fn in_cabinet_family(cmd: i32, kind: PlanRef<'_>, current: PlanRef<'_>) -> bool {
    let family = match cmd {
        CAB_BASE => c"base",
        CAB_WALL => c"wall",
        CAB_TALL => c"tall",
        CAB_VANITY => return kind.is(c"family", c"vanity") || kind.is(c"type", c"linen"),
        _ => return kind.same_node(current),
    };
    !kind.is(c"type", c"filler") && kind.is(c"family", family)
}

fn width_key(width: f64) -> CString {
    CString::new(significant_text(width, 12)).unwrap_or_default()
}

fn width_option(options: &mut PlanEdit<'_>, lengths: LengthFormat, width: f64) {
    let key = width_key(width);
    if options.view().find_id(&key).is_null() {
        let label = CString::new(lengths.text(width).as_bytes()).unwrap_or_default();
        tool_option(options, &key, &label);
    }
}

struct ToolPanel<'a> {
    tool: i32,
    variant: i32,
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    item: PlanRef<'a>,
    options: PlanRef<'a>,
    first: PlanRef<'a>,
    star: bool,
}

impl ToolPanel<'_> {
    fn active(&self) -> i32 {
        if self.variant == 0 {
            self.tool
        } else {
            self.variant
        }
    }

    fn choices(&self, page: &mut PropertyPage, fields: &mut json::Owned) {
        let library = self.library;
        let item = self.item;
        let placement = c"Placement";
        if self.tool == WIRE {
            let mut from = tool_choices(
                fields.edit(),
                placement,
                c"$from",
                c"Connect each device from",
                if self.star { c"star" } else { c"chain" },
            );
            tool_option(&mut from, c"chain", c"Previous device (daisy chain)");
            tool_option(&mut from, c"star", c"First device (home run)");
            if !self.first.is_null() {
                page.command(SELECT_TOOL, c"Finish Wiring");
            }
        }
        let system = run_kind(self.variant);
        if !system.is_empty() {
            let kinds = library.property(c"mep.kinds");
            let kind = kinds.find_id(system);
            let mut choices =
                tool_choices(fields.edit(), placement, c"$system", c"System", kind.id());
            for k in kinds
                .children()
                .filter(|k| k.is(c"family", kind.text(c"family")))
            {
                tool_option(&mut choices, k.id(), k.text(c"title"));
            }
        }
        if self.tool != PLACE || item.is_null() {
            return;
        }
        if self.variant == EL_OUTLET {
            page.command(EL_AUTO_OUTLET, c"Auto Place Outlets");
        }
        let mut size = ObjectDimensions::read(item);
        let kind = cabinet_spec(library, item);
        let structural = matches!(self.variant, STRUCT_COLUMN | STRUCT_SOFFIT);
        let lengths = LengthFormat::of(self.drawing);
        if !kind.is_null() {
            let mut choices = tool_choices(fields.edit(), placement, c"$item", c"Type", item.id());
            for style in library
                .property(c"cabinets.types")
                .children()
                .filter(|&s| in_cabinet_family(self.variant, s, kind))
            {
                tool_option(&mut choices, style.id(), style.text(c"name"));
            }
            size = ObjectDimensions::for_item(library, self.drawing, item).unwrap_or(size);
            let default = size.width;
            size.width = self.options.number(c"width", default);
            let mut widths = tool_choices(
                fields.edit(),
                placement,
                c"$width",
                c"Width",
                &width_key(size.width),
            );
            for n in kind
                .field(c"widths")
                .children()
                .map(PlanRef::scalar_number)
                .chain([default, size.width])
            {
                width_option(&mut widths, lengths, n);
            }
        } else if structural {
            let mut choices = tool_choices(fields.edit(), placement, c"$item", c"Style", item.id());
            for style in library
                .field(c"items")
                .children()
                .filter(|s| s.is(c"category", item.text(c"category")))
            {
                tool_option(&mut choices, style.id(), style.text(c"name"));
            }
        }
        let format = |n| CString::new(lengths.text(n).as_bytes()).unwrap_or_default();
        let (w, d) = (format(size.width), format(size.depth));
        let third = format(if structural {
            size.elevation
        } else {
            size.height
        });
        let label = if structural {
            bounded_label(&[&w, c" x ", &d], 223)
        } else {
            bounded_label(&[&w, c" x ", &d, c" x ", &third], 223)
        };
        page.info(c"size", c"Size", &label);
        if structural {
            let height = if self.variant == STRUCT_COLUMN {
                c"Floor to ceiling".to_owned()
            } else {
                bounded_label(&[c"Bottom at ", &third, c", up to the ceiling"], 223)
            };
            page.info(c"height", c"Height", &height);
        }
        page.action(
            ROTATE_ITEM,
            c"Rotate 90 degrees",
            Some(c"Rotate the next placement."),
        );
        page.command(SELECT_TOOL, c"Done");
        page.command(LIBRARY_PANEL, c"Open Library Browser");
    }

    fn defaults(&self) -> Option<CString> {
        let v = self.variant;
        let category = self.item.text(c"category").to_bytes();
        let key = match v {
            FRAME_JOIST..=FRAME_REF => c"framing",
            DORMER | FLOAT_DORMER => c"dormers",
            CAM_PLACE..=CAM_WALL => *[
                c"cameras.fullCamera",
                c"cameras.section",
                c"cameras.backClipped",
                c"cameras.wallElevation",
            ]
            .get((v - CAM_PLACE) as usize)?,
            _ if self.tool == WALK_PATH => c"cameras.walkPath",
            _ if self.tool == WIRE => c"electrical-connection",
            SITE_PROPERTY => c"location",
            SITE_BOUNDARY..=SITE_VALLEY | SITE_SPLINE..=SITE_CURB_CURVE => c"site",
            _ if (SITE_BOUNDARY..=SITE_VALLEY).contains(&self.tool) => c"site",
            TRIM_BOARD => c"corner-boards",
            TRIM_QUOIN => c"quoins",
            MOLD_LINE | MOLD_PATH => c"moldings",
            NOTE_RICH => c"rich-text",
            NOTE_CALLOUT => c"callouts",
            NOTE_MARK | NOTE_POINT | NOTE_FLAG | NOTE_CLOUD | NOTE_NORTH => c"markers",
            _ if self.tool == TEXT_TOOL => c"text",
            _ if self.tool == DIMENSION => c"dimensions",
            _ if self.tool == PLACE
                && !self.item.is_null()
                && ((EL_OUTLET..=EL_LIGHT).contains(&v) || self.item.has(c"electrical")) =>
            {
                c"electrical"
            }
            _ if self.tool == PLACE && category.starts_with(b"Plants/") => c"site-plants",
            _ if self.tool == PLACE && category.starts_with(b"Cabinets") => match v {
                CAB_WALL | CAB_WALL_FILLER => c"cabinets-wall",
                CAB_TALL | CAB_TALL_FILLER => c"cabinets-tall",
                _ => c"cabinets-base",
            },
            _ => {
                let kind = run_kind(self.active());
                return (!kind.is_empty()).then(|| bounded_label(&[c"mep-defaults-", kind], 63));
            }
        };
        Some(key.to_owned())
    }

    fn page(&self) -> Option<PropertyPage> {
        let defaults = self.defaults();
        if defaults.is_none() && (self.tool != PLACE || self.item.is_null()) {
            return None;
        }
        let mut page = PropertyPage::default();
        let title = if self.tool == PLACE {
            self.item.text(c"name")
        } else {
            action_label(self.library, self.active())
        };
        page.group(c"tool", title, true);
        let mut fields = json::Owned::empty_object();
        self.choices(&mut page, &mut fields);
        if let Some(section) = defaults {
            page.edit_defaults(&section, true);
            page.defaults = Some(section);
            if (FRAME_JOIST..=FRAME_REF).contains(&self.variant) {
                page.command(FRAME_LEVEL, c"Framing on This Floor...");
                page.command(FRAME_HEADERS, c"Header Sizes...");
            }
            if self.variant == SITE_PROPERTY {
                page.info(
                    c"parcel",
                    c"Draw",
                    c"Click each corner. Click the first corner again to close the parcel.",
                );
                page.command(SITE_BEARINGS, c"Enter Bearings and Distances...");
            }
            if self.tool == WIRE {
                let name = if self.first.is_null() {
                    c"Click a device"
                } else {
                    self.library
                        .field(c"items")
                        .field(self.first.text(c"catalogId"))
                        .text(c"name")
                };
                page.info(c"start", c"Started at", name);
            }
        }
        page.show_fields(Some(fields));
        Some(page)
    }
}

fn device_field(variant: i32, key: &CStr) -> bool {
    let Some(slot) = key.to_bytes().strip_prefix(b"electrical.library.") else {
        if variant == EL_LIGHT || key.to_bytes().starts_with(b"_") {
            return false;
        }
        if matches!(
            key.to_bytes(),
            b"electrical.useDefaultHeights" | b"electrical.cabinetSide"
        ) {
            return true;
        }
        return if variant == EL_SWITCH {
            matches!(
                key.to_bytes(),
                b"electrical.switchHeight" | b"electrical.autoSwitches"
            )
        } else {
            matches!(
                key.to_bytes(),
                b"electrical.outletHeight"
                    | b"electrical.aboveCabinet"
                    | b"electrical.garageHeight"
            )
        };
    };
    match variant {
        EL_OUTLET => slot.starts_with(b"outlet") && slot != b"outlet220",
        EL_GFCI => matches!(slot, b"outletGfci" | b"outletExterior"),
        EL_220 => slot == b"outlet220",
        EL_SWITCH => slot.starts_with(b"switch"),
        EL_LIGHT => slot.starts_with(b"light") && slot != b"lightSink",
        _ => false,
    }
}

fn tool_field(active: i32, variant: i32, key: &CStr) -> bool {
    let terrain = match active {
        SITE_HILL => Some(c"site.hillHeight"),
        SITE_VALLEY => Some(c"site.valleyDepth"),
        SITE_RAISED => Some(c"site.raisedHeight"),
        SITE_LOWERED => Some(c"site.loweredDepth"),
        SITE_WALL | SITE_WALL_CURVE | SITE_RETAIN | SITE_RETAIN_CURVE => {
            Some(c"site.terrainWallHeight")
        }
        SITE_CURB | SITE_CURB_CURVE => Some(c"site.curbHeight"),
        _ => None,
    };
    if let Some(wanted) = terrain {
        return key == wanted;
    }
    match variant {
        EL_OUTLET..=EL_LIGHT => device_field(variant, key),
        DIM_POINTS => key == c"p2pOrientation",
        NOTE_CLOUD => key == c"cloudArc",
        NOTE_NORTH => key.to_bytes().starts_with(b"north"),
        _ => true,
    }
}

#[test]
fn tool_defaults_match_only_the_current_electrical_or_site_options() {
    for (cmd, key, show) in [
        (EL_OUTLET, c"electrical.library.outlet110", true),
        (EL_OUTLET, c"electrical.library.outlet220", false),
        (EL_GFCI, c"electrical.library.outletExterior", true),
        (EL_LIGHT, c"electrical.library.lightSink", false),
        (EL_LIGHT, c"electrical.library.lightCeiling", true),
        (EL_SWITCH, c"electrical.switchHeight", true),
        (EL_LIGHT, c"electrical.cabinetSide", false),
        (SITE_VALLEY, c"site.valleyDepth", true),
        (SITE_VALLEY, c"site.hillHeight", false),
        (NOTE_NORTH, c"northLabel", true),
        (NOTE_NORTH, c"cloudArc", false),
        (DIM_POINTS, c"p2pOrientation", true),
    ] {
        assert_eq!(tool_field(cmd, cmd, key), show);
    }
}

#[test]
fn cabinet_placement_keeps_catalog_order_and_deduplicates_widths() {
    let library=json::Owned::from_bytes(br#"{"items":{"x":{"id":"x","category":"Cabinets/Base"}},"cabinets":{"types":{"x":{"id":"x","name":"Sink","family":"base","width":24,"widths":[18,24,18,42]},"y":{"id":"y","name":"Filler","family":"base","type":"filler"}}}}"#).unwrap();
    let options = json::Owned::from_bytes(br#"{"width":32.125}"#).unwrap();
    let model = ToolPanel {
        tool: PLACE,
        variant: CAB_BASE,
        library: library.view(),
        drawing: PlanRef::empty(),
        item: library.view().property(c"items.x"),
        options: options.view(),
        first: PlanRef::empty(),
        star: false,
    };
    let page = model.page().unwrap();
    assert_eq!(page.defaults.as_deref(), Some(c"cabinets-base"));
    let table = page.fields.unwrap();
    assert_eq!(table.view().property(c"$item.items").count(), 1);
    let ids = table
        .view()
        .property(c"$width.items")
        .children()
        .map(|r| r.id())
        .collect::<Vec<_>>();
    assert_eq!(ids, [c"18", c"24", c"42", c"32.125"]);
}

fn paint_layer_page(library: PlanRef<'_>, drawing: PlanRef<'_>, picked: &CStr) -> PropertyPage {
    let mut fields = json::Owned::empty_object();
    let mut choices = tool_choices(
        fields.edit(),
        c"Layer Painter",
        c"$paintLayer",
        c"Layer",
        picked,
    );
    tool_option(&mut choices, c"", c"Use default layer");
    append_layer_choices(choices, library, drawing, false);
    let mut page = PropertyPage::default();
    page.show_fields(Some(fields));
    page.command(NEW_LAYER, c"New Layer...");
    page.command(SELECT_TOOL, c"Finish Painting");
    page
}

/// # Safety
/// Run on the editor thread. The editor owns its current tool options,
/// which may be replaced here. Neither argument borrows those options.
unsafe fn apply_tool_choice(key: &CStr, value: &CStr) -> bool {
    let editor = app();
    match key.to_bytes() {
        b"$paintLayer" if editor.edit_mode.get() == LAYER_PAINT => {
            if value.to_bytes().len() >= editor.picked_layer.get().len() {
                return false;
            }
            editor.picked_layer.set(fixed_text(value));
        }
        b"$from" if editor.tool.get() == WIRE => editor.wire_star.set(value == c"star"),
        b"$system" => {
            let Some(cmd) = [
                COLD,
                HOT,
                DRAIN,
                PIPE_VENT,
                PIPE_GAS,
                DUCT,
                DUCT_RETURN,
                DUCT_FLEX,
            ]
            .into_iter()
            .rev()
            .find(|&cmd| run_kind(cmd) == value) else {
                return false;
            };
            if run_kind(editor.variant.get()).is_empty() {
                return false;
            }
            editor.variant.set(cmd);
            editor.tool.set(match cmd {
                DUCT_RETURN | DUCT_FLEX => DUCT,
                PIPE_VENT | PIPE_GAS => COLD,
                _ => cmd,
            });
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            editor.action.set(fixed_text(action_label(library, cmd)));
        }
        b"$item" if editor.tool.get() == PLACE => {
            let item = unsafe { PlanRef::from_raw(scene_library().data) }
                .field(c"items")
                .field(value);
            if item.is_null() {
                return false;
            }
            return unsafe { select_placement_item(item) };
        }
        b"$width" if editor.tool.get() == PLACE => {
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let item = library.field(c"items").resolve_child(editor.item.get());
            if item.is_null() || cabinet_spec(library, item).is_null() {
                return false;
            }
            let Some((width, _)) = numeric_prefix(value) else {
                return false;
            };
            if !(0.25..=600.).contains(&width) {
                return false;
            }
            let Some(size) =
                ObjectDimensions::for_item(library, unsafe { PlanRef::from_raw(plan()) }, item)
            else {
                return false;
            };
            // SAFETY: options belong exclusively to this tool and no
            // Windows messages are dispatched during the edit.
            if (size.width - width).abs() < 0.0001 {
                unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.unset(c"width");
            } else {
                if editor.tool_options.get().is_null() {
                    editor
                        .tool_options
                        .set(json::Owned::empty_object().into_raw());
                }
                unsafe { PlanEdit::from_raw(editor.tool_options.get()) }
                    .set_number(c"width", width);
            }
        }
        _ => return false,
    }
    true
}

#[test]
fn property_choices_reject_partial_or_oversized_windows_indices() {
    let mut options = json::Owned::from_bytes(br#"{"items":[{"id":"one"},{"id":"two"}]}"#).unwrap();
    options.edit().set_number(c"type", CHOICE as f64);
    assert_eq!(
        selected_option(options.view(), 1).unwrap().view().as_text(),
        c"two"
    );
    for index in [-1, 2, i64::MIN, 1_i64 << 32, (1_i64 << 32) + 1, i64::MAX] {
        assert!(selected_option(options.view(), index).is_none());
    }
    options.edit().set_number(c"type", CHECK_BOX as f64);
    assert!(selected_option(options.view(), 0).is_some());
    assert!(selected_option(options.view(), 1).is_some());
    assert!(selected_option(options.view(), 2).is_none());
}

#[test]
fn property_controls_expire_on_field_changes_and_reopening() {
    let owner = register_panel(P_PROPERTIES).unwrap();
    let state = owner.state.as_ptr();
    // SAFETY: the panel is private to this thread. No native calls
    // are made with the two stand-in control handles.
    unsafe {
        (*state).value = std::ptr::dangling_mut();
        (*state).option = std::ptr::dangling_mut();
    }
    let first = PropertyControls::capture(state, true).unwrap();
    let pending = PropertyControls::capture(state, false).unwrap();
    assert!(first.current() && pending.current());
    let next = PropertyControls::capture(state, true).unwrap();
    assert!(!first.current() && !pending.current() && next.current());
    let _update = PreviewUpdate::begin(state).unwrap();
    assert!(!next.current());
    let last = PropertyControls::capture(state, true).unwrap();
    unregister_panel(P_PROPERTIES, owner.ticket);
    let replacement = register_panel(P_PROPERTIES).unwrap();
    assert!(!last.current());
    unregister_panel(P_PROPERTIES, replacement.ticket);
}

enum PropertyInput {
    Value(json::Owned),
    Unchanged,
    Invalid,
}

fn selected_option(field: PlanRef<'_>, data: i64) -> Option<json::Owned> {
    let index = i32::try_from(data).ok()?;
    if field.num(c"type") as i32 == CHECK_BOX {
        return (0..=1)
            .contains(&index)
            .then(|| json::Owned::boolean(index == 1));
    }
    let item = field.field(c"items").at(index);
    (!item.is_null()).then(|| json::Owned::text(item.id()))
}

impl PropertyControls {
    /// # Safety
    /// The caller owns a private field and these Windows controls are
    /// registered on this thread. No live editor data is borrowed.
    unsafe fn read(&self, field: PlanRef<'_>, format: PropertyFormat) -> Option<PropertyInput> {
        if !self.current() {
            return None;
        }
        let kind = field.num(c"type") as i32;
        if matches!(kind, CHECK_BOX | CHOICE) {
            // SAFETY: both requests are scalar queries. Windows returns
            // signed pointer-sized data. Reject oversized or stale tags.
            let index = unsafe { SendMessageW(self.combo, 327, 0, 0) };
            if !self.current() {
                return None;
            }
            let tag = if kind == CHECK_BOX {
                index
            } else {
                let index = u32::try_from(i32::try_from(index).ok()?).ok()?;
                let data = unsafe { SendMessageW(self.combo, 336, u64::from(index), 0) };
                if !self.current() {
                    return None;
                }
                data
            };
            return selected_option(field, tag).map(PropertyInput::Value);
        }
        let mut text = [0; 1024];
        // SAFETY: the buffer includes room for the NUL. Read the length
        // again to catch a truncated or replaced value before parsing.
        let n = unsafe { GetWindowTextW(self.edit, text.as_mut_ptr(), text.len() as i32) };
        if !self.current() {
            return None;
        }
        let full = unsafe { GetWindowTextLengthW(self.edit) };
        if !self.current() {
            return None;
        }
        if n != full {
            return Some(PropertyInput::Invalid);
        }
        let text = text.get(..=usize::try_from(n).ok()?)?;
        if text.last() != Some(&0) || text[..text.len() - 1].contains(&0) {
            return Some(PropertyInput::Invalid);
        }
        if field.flag(c"mixed") && keep_mixed_value(text) {
            return Some(PropertyInput::Unchanged);
        }
        let parsed = windows_input(text).and_then(|value| {
            setting_value(
                &value,
                format.units(kind),
                format.unit,
                field.num(c"min"),
                field.num(c"max"),
            )
        });
        Some(parsed.map_or(PropertyInput::Invalid, PropertyInput::Value))
    }
}

#[derive(PartialEq, Eq)]
struct PropertyTool {
    tool: i32,
    variant: i32,
    mode: i32,
    stamp: u64,
}

impl PropertyTool {
    /// # Safety
    /// Read only the initialized editor's current tool, options and
    /// catalog selections. None of these lookups may dispatch messages.
    unsafe fn capture() -> Self {
        let editor = app();
        let tool = editor.tool.get();
        let variant = editor.variant.get();
        let mode = editor.edit_mode.get();
        let mut stamp = unsafe { PlanRef::from_raw(editor.tool_options.get()) }.stamp(0);
        if mode == LAYER_PAINT {
            stamp ^= LAYER_PAINT as u64;
            for &byte in fixed_cstr(&editor.picked_layer.get()).to_bytes() {
                stamp = stamp.wrapping_mul(31).wrapping_add(u64::from(byte));
            }
        }
        if tool == PLACE {
            stamp = unsafe { PlanRef::from_raw(scene_library().data) }
                .field(c"items")
                .resolve_child(editor.item.get())
                .field(c"id")
                .stamp(stamp);
        }
        if opening_tool() {
            stamp = unsafe { PlanRef::from_raw(scene_library().data) }
                .field(c"styles")
                .resolve_child(editor.style.get())
                .field(c"id")
                .stamp(stamp);
        }
        if tool == STAIR {
            stamp ^= editor
                .stair_kind
                .get()
                .wrapping_mul(2)
                .wrapping_add(i32::from(editor.stair_down.get())) as u64;
        }
        if tool == WIRE {
            stamp ^= editor.wire_first.get() as usize as u64 ^ u64::from(editor.wire_star.get());
        }
        if tool == PAINT_TOOL {
            stamp = unsafe { PlanRef::from_raw(editor.prefs.get()) }
                .field(c"materials")
                .stamp(stamp);
        }
        Self {
            tool,
            variant,
            mode,
            stamp,
        }
    }
}

/// # Safety
/// Run only on the editor thread with a registered, live panel. All
/// values are copied before asking a control or a tool to dispatch.
unsafe fn property_apply(b: *mut Browser) {
    let Some(ui) = PropertyControls::capture(b, false) else {
        return;
    };
    let owner = &ui.tree.owner;
    if owner.applying.get() || unsafe { (*b).filling } {
        return;
    }
    let _busy = TemporaryCell::new(&owner.applying, true);
    // SAFETY: take the identity of both the drawing and tool before any
    // of the window messages that can synchronously change them.
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let tool = unsafe { PropertyTool::capture() };
    if unsafe { IsWindowEnabled(ui.apply) } == 0 || !ui.current() {
        return;
    }
    let row = unsafe { current_row(b) };
    let Some(field) = ui.snapshot(row.view()) else {
        return;
    };
    let m = field.view();
    let Some(key) = m.key() else {
        return;
    };
    let (placement, defaults) =
        unsafe { ((*b).placement, fixed_cstr(&(*b).defaults_key).to_owned()) };
    let format = PropertyFormat::read(unsafe { PlanRef::from_raw(plan()) });
    let Some(input) = (unsafe { ui.read(m, format) }) else {
        return;
    };
    if !ui.current() || !unsafe { mark.current() } || unsafe { PropertyTool::capture() } != tool {
        return;
    }
    let value = match input {
        PropertyInput::Unchanged => {
            unsafe { ui.restore(m, format) };
            return;
        }
        PropertyInput::Invalid => {
            unsafe {
                SetWindowTextW(
                    ui.info,
                    wide_ptr!("Enter a valid value within the allowed range."),
                );
                ui.focus(false);
            }
            return;
        }
        PropertyInput::Value(value) => value,
    };
    let mut changes = json::Owned::empty_object();
    changes.edit().replace(key, value);
    let local = m.flag(c"tool");
    if placement == 0 && !local {
        let label = bounded_label(&[m.text(c"label")], 80);
        app()
            .action
            .set(fixed_text(&bounded_label(&[c"Change ", &label], 127)));
    }
    // SAFETY: use independent values and paths even if the first command
    // replaces the field table. No access to the original drawing remains.
    let ok = if !app().sel.get().is_null() && tool.tool != WIRE && !local {
        unsafe { apply_selected_changes(changes) }
    } else if local || placement != 0 {
        let ok = if local {
            unsafe { apply_tool_choice(key, changes.view().text(key)) }
        } else {
            unsafe {
                apply_property_source(PropertySource::Placement(placement), m, changes.view())
            }
        };
        if ok {
            unsafe {
                browser_refresh(P_PROPERTIES, true);
                update_ui();
                redraw();
            }
        }
        ok
    } else if !defaults.is_empty() {
        let ok = unsafe {
            apply_property_source(PropertySource::Defaults(&defaults), m, changes.view())
        };
        unsafe { changed(ok) };
        ok
    } else {
        let ok = apply_floor_settings(
            unsafe { PlanEdit::from_raw(plan()) },
            app().level.get(),
            changes.view(),
        );
        if ok {
            unsafe { changed(true) };
        }
        ok
    };
    if !ok && ui.current() {
        unsafe {
            SetWindowTextW(
                ui.info,
                wide_ptr!("This setting does not fit. Check the dimensions and try again."),
            );
            ui.focus(matches!(m.num(c"type") as i32, CHECK_BOX | CHOICE));
        }
    } else if ok
        && registered_panel(owner.ticket).is_some_and(|current| Rc::ptr_eq(&current, owner))
    {
        // The command may have deliberately refreshed this tree. Focus
        // only its original control, never a replacement panel.
        unsafe { SetFocus(ui.list) };
    }
}

/// # Safety
/// The property section is current and both arguments are private
/// snapshots, valid until control returns from the synchronous command.
unsafe fn apply_property_source(
    source: PropertySource<'_>,
    field: PlanRef<'_>,
    changes: PlanRef<'_>,
) -> bool {
    let Some(key) = field.key() else {
        return false;
    };
    let mut fields = json::Owned::empty_object();
    fields.edit().copy_value(key, field);
    unsafe { source.apply(fields.view(), changes) }
}

fn placement_command() -> i32 {
    if app().tool.get() == PAINT_TOOL {
        return MAT_OPTIONS;
    }
    if opening_tool() {
        return NEW_OPENING_OPTIONS;
    }
    if app().tool.get() == STAIR {
        return NEW_STAIR_OPTIONS;
    }
    if site_placement(app().variant.get()) {
        return NEW_SITE_OPTIONS;
    }
    if app().tool.get() == BEAM && app().variant.get() == 0 {
        return NEW_BEAM_OPTIONS;
    }
    if app().variant.get() == DECK
        || app().variant.get() == PATIO
        || app().variant.get() == DRAW_PORCH
    {
        return NEW_DECK_OPTIONS;
    }
    if roof_placement() && app().variant.get() != DORMER && app().variant.get() != FLOAT_DORMER {
        return NEW_ROOF_OPTIONS;
    }
    if WallTool::current().preset.is_some() {
        return NEW_WALL_OPTIONS;
    }
    return 0;
}

/// # Safety
/// The editor owns its initialized tool state. The property pass uses a
/// private draft. No drawing references may cross the pass or any UI call.
unsafe fn next_placement(cmd: i32) -> PropertyPage {
    let fields = unsafe { PropertySource::Placement(cmd).collect() };
    let editor = app();
    let variant = editor.variant.get();
    let tool = editor.tool.get();
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let heading = action_label(library, if variant != 0 { variant } else { tool });
    let mut page = PropertyPage {
        placement: cmd,
        ..PropertyPage::default()
    };
    page.group(
        c"placement",
        if heading.is_empty() {
            c"New placement"
        } else {
            heading
        },
        true,
    );
    match cmd {
        MAT_OPTIONS => {
            // SAFETY: the name is copied before another action can change the palette.
            let paint = unsafe { PlanRef::from_raw(paint_current()) };
            page.info(
                c"material",
                c"Material",
                if paint.is_null() {
                    c"Default"
                } else {
                    paint.text(c"name")
                },
            );
            page.command(cmd, c"Material Painter Settings...");
            page.command(MATERIAL_PANEL, c"Open Materials Library");
            page.command(PAINT_PICK, c"Pick a Material");
            page.command(MAT_RESTORE, c"Use Default Material");
        }
        NEW_WALL_OPTIONS => {
            let rail = variant == DRAW_RAILING;
            let foundation = tool == FOUNDATION || variant == SLAB_FOOTING;
            let preset = WallTool::current().preset;
            page.command(
                cmd,
                if rail {
                    c"New Railing Settings..."
                } else {
                    c"New Wall Settings..."
                },
            );
            if rail || preset.is_some_and(|p| p.width != 0. || p.height != 0. || p.kind != 0) {
                page.command(RESET_WALL_OPTIONS, c"Use Plan Defaults");
            }
            if foundation {
                page.command(FOUNDATION_DEFAULTS, c"Foundation Defaults...");
            } else if rail {
                page.command(STAIR_DEFAULTS, c"Stair and Ramp Defaults...");
            } else {
                page.command(WALL_DEFAULTS, c"Wall Defaults...");
            }
        }
        NEW_OPENING_OPTIONS => {
            if !fields
                .as_ref()
                .is_some_and(|table| table.view().has(c"style"))
            {
                // SAFETY: the preset is returned as an independent root.
                let opening = unsafe { json::Owned::take_root(opening_preset()) };
                let item = opening.as_ref().map_or_else(PlanRef::empty, |v| v.view());
                page.info(
                    c"style",
                    c"Style",
                    catalog_definition(library, item).text(c"label"),
                );
            }
            page.command(cmd, c"New Opening Settings...");
            let options = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
            if [c"width", c"height", c"sill"]
                .into_iter()
                .any(|key| options.has(key))
            {
                page.command(RESET_OPENING_OPTIONS, c"Use Plan Defaults");
            }
            page.command(OPENING_DEFAULTS, c"Door and Window Defaults...");
        }
        NEW_BEAM_OPTIONS => {
            let mut beam = json::Owned::empty_object();
            let at = editor.mouse.get();
            let preset = editor.beam_preset.get();
            apply_beam_preset(beam.edit(), preset, at, at);
            page.info(c"new-stock", c"Size", &beam_description(beam.view(), false));
            page.command(cmd, c"New Beam Settings...");
            if preset.plies != 0 {
                page.command(RESET_BEAM_OPTIONS, c"Restore Beam Defaults");
            }
        }
        NEW_DECK_OPTIONS => {
            page.command(cmd, c"New Platform Settings...");
            page.command(RESET_DECK_OPTIONS, c"Restore Defaults");
        }
        NEW_SITE_OPTIONS => {
            let fence = variant == SITE_FENCE;
            let drive = matches!(variant, DRIVE | SITE_DRIVE_CURVE | SITE_DRIVE_LINE);
            let walk = matches!(variant, SIDEWALK | SITE_WALK_CURVE | SITE_WALK_LINE);
            page.command(
                cmd,
                if fence {
                    c"New Fence Settings..."
                } else {
                    c"New Paving Settings..."
                },
            );
            if !drive && !walk {
                page.command(
                    RESET_SITE_OPTIONS,
                    if fence {
                        c"Use Plan Defaults"
                    } else {
                        c"Restore Default Material"
                    },
                );
            }
            let section = if fence {
                c"site-fencing"
            } else if drive {
                c"site-driveways"
            } else if walk || variant == SITE_PATH {
                c"site-sidewalks"
            } else {
                c"site"
            };
            page.edit_defaults(section, false);
        }
        NEW_ROOF_OPTIONS => {
            page.command(cmd, c"New Placement Settings...");
            page.command(
                RESET_ROOF_OPTIONS,
                if matches!(variant, ROOF_PLANE | CEILING_PLANE) {
                    c"Use Build Roof Defaults"
                } else {
                    c"Restore Defaults"
                },
            );
        }
        NEW_STAIR_OPTIONS => {
            let point = editor.mouse.get();
            if let Some(stair) = unsafe { editor_stair_draft(point, point, true, false) } {
                let drawing = unsafe { PlanRef::from_raw(plan()) };
                let label =
                    describe_stair(drawing, stair.view(), stair_profile(drawing, stair.view()));
                page.info(c"st-info", c"From this floor", &label);
            }
            let kind = editor.stair_kind.get();
            if matches!(kind, 1 | 2) {
                page.command(NEW_SHAPED_STAIR, c"New Shaped Staircase...");
            }
            page.command(cmd, c"New Placement Settings...");
            if matches!(kind, 0 | 6) && variant != STAIR_KIND {
                page.command(
                    STAIR_DOWN,
                    if editor.stair_down.get() {
                        c"Draw Up"
                    } else {
                        c"Draw Down"
                    },
                );
            }
            page.command(RESET_STAIR_OPTIONS, c"Use Plan Defaults");
            page.command(STAIR_DEFAULTS, c"Stair and Ramp Defaults...");
        }
        _ => {}
    }
    page.show_fields(fields);
    page
}

/// # Safety
/// The editor owns the active library, options, drawing and face graph.
/// Any lookup that can call a dialog receives only private page data.
unsafe fn tool_page() -> PropertyPage {
    let cmd = placement_command();
    if cmd != 0 {
        return unsafe { next_placement(cmd) };
    }
    let editor = app();
    let variant = editor.variant.get();
    let (active, mut page) = unsafe {
        let drawing = PlanRef::from_raw(plan());
        let library = PlanRef::from_raw(scene_library().data);
        let tool = ToolPanel {
            tool: editor.tool.get(),
            variant,
            drawing,
            library,
            item: library.field(c"items").resolve_child(editor.item.get()),
            options: PlanRef::from_raw(editor.tool_options.get()),
            first: drawing
                .field(c"objects")
                .resolve_child(editor.wire_first.get()),
            star: editor.wire_star.get(),
        };
        let Some(page) = tool.page() else {
            return PropertyPage::floor(FloorProperties::read(
                drawing,
                editor.level.get(),
                FaceView::from_raw(editor.faces.as_ptr()),
            ));
        };
        (tool.active(), page)
    };
    if let (Some(section), Some(fields)) = (&page.defaults, &mut page.fields) {
        // SAFETY: the section is an owned string. The command transfers
        // its complete field table to this page.
        if let Some(mut defaults) =
            unsafe { json::Owned::take_root(default_fields_for(section.as_ptr().cast_mut())) }
        {
            defaults
                .edit()
                .retain_fields(|key| tool_field(active, variant, key));
            fields.edit().merge(defaults);
        }
    }
    page
}

/// # Safety
/// The current thread owns the registered panel and editor. All native
/// insertions run after the page has released its drawing references.
unsafe fn property_rows(b: *mut Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let editor = app();
    let page = if editor.edit_mode.get() == LAYER_PAINT {
        unsafe {
            paint_layer_page(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                fixed_cstr(&editor.picked_layer.get()),
            )
        }
    } else if editor.sel.get().is_null() || editor.tool.get() == WIRE {
        let mut page = unsafe { tool_page() };
        page.lines.push(PanelLine::Root);
        page.command(DEFAULTS, c"Default Settings...");
        page.command(FLOOR_SPEC, c"Floor Defaults...");
        page.command(PLAN_INFO, c"Plan Information...");
        page
    } else {
        // SAFETY: collect editable fields on a trial drawing first, then
        // resolve the selection again from the restored drawing.
        let fields = unsafe { selected_fields() };
        if !tree.current() {
            return;
        }
        unsafe {
            let drawing = PlanRef::from_raw(plan());
            let Some(rows) = selected_items(drawing, &editor) else {
                return;
            };
            PropertyPage::selected(
                PlanRef::from_raw(scene_library().data),
                drawing,
                &rows,
                fields,
            )
        }
    };
    unsafe { tree.show(page) };
}

const B_PLAN_TOTAL: i32 = 78;
const B_FLOOR_TOTAL: i32 = 79;
unsafe fn panel_floor_scope() -> bool {
    return is(
        get(app().prefs.get(), c"estimatingList".as_ptr().cast_mut()),
        c"panelScope".as_ptr().cast_mut(),
        c"level".as_ptr().cast_mut(),
    );
}

unsafe fn cost_area(floor_only: bool) -> f64 {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                if (floor_only as i32) != 0 && i != app().level.get() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut rooms: Faces = if app().level.get() == i {
                    app().faces.get()
                } else {
                    detect(plan(), id(at(levels, i)))
                };
                {
                    let mut j: i32 = 0;
                    while j < rooms.n {
                        if strcmp(
                            room_kind(
                                scene_library(),
                                plan(),
                                (*rooms.room.offset(j as isize)).tag,
                            ),
                            c"interior".as_ptr().cast_mut(),
                        ) == 0
                        {
                            area += (*rooms.room.offset(j as isize)).area;
                        }
                        j += 1;
                    }
                }
                if app().level.get() != i {
                    free_faces(&raw mut rooms);
                }
            }
            i += 1;
        }
    }
    return area;
}

unsafe fn category_rows(b: *mut Browser, report: *mut Json) {
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let cats: *mut Json = node(ARRAY);
    let mut money: [*mut i8; 5] = [
        c"material".as_ptr().cast_mut(),
        c"markupAmount".as_ptr().cast_mut(),
        c"laborAmount".as_ptr().cast_mut(),
        c"equipmentAmount".as_ptr().cast_mut(),
        c"subtotal".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let row: *mut Json = at(rows, i);
                let mut category: *mut i8 = text(row, c"category".as_ptr().cast_mut());
                if (*category) == 0 {
                    category = c"General".as_ptr().cast_mut();
                }
                let mut group: *mut Json = find_id(cats, category);
                if group.is_null() {
                    group = push(cats, node(OBJECT));
                    setstr(group, c"id".as_ptr().cast_mut(), category);
                }
                setnum(
                    group,
                    c"items".as_ptr().cast_mut(),
                    num(group, c"items".as_ptr().cast_mut()) + 1.0f64,
                );
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                        setnum(
                            group,
                            money[k as usize],
                            num(group, money[k as usize]) + num(row, money[k as usize]),
                        );
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if count(cats) > 1 {
        PlanEdit::from_raw(cats).sort_rows(|x, y| {
            compare_measure(y.num(c"subtotal"), x.num(c"subtotal"))
                .then_with(|| compare_names(x.id(), y.id()))
        });
    }
    let max_cost: f64 = fmax(1.0f64, num(at(cats, 0), c"subtotal".as_ptr().cast_mut()));
    let folder: *mut Json = if count(cats) != 0 {
        group_row(
            b,
            null_mut::<Json>(),
            c"categories".as_ptr().cast_mut(),
            c"Cost by category".as_ptr().cast_mut(),
            true,
        )
    } else {
        null_mut::<Json>()
    };
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(cats) {
            {
                let c: *mut Json = at(cats, i);
                let cost: f64 = num(c, c"subtotal".as_ptr().cast_mut());
                let base: f64 = num(report, c"subtotal".as_ptr().cast_mut());
                let mut key: [i8; 1024] = [0; 1024];
                let mut title: [i8; 1024] = [0; 1024];
                let mut hint: [i8; 512] = [0; 512];
                snprintf(
                    &raw mut title as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s    $%.2f".as_ptr().cast_mut(),
                    id(c),
                    cost,
                );
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"category:%s".as_ptr().cast_mut(),
                    id(c),
                );
                snprintf(  &raw mut hint  as *mut i8 , size_of::<[i8; 512]>(), c"%d items, %.1f%% of subtotal. Materials $%.2f, markup $%.2f, labor $%.2f, equipment $%.2f.".as_ptr().cast_mut(),  num(c, c"items".as_ptr().cast_mut()) as i32 ,  if  base > 0.0f64  { ((100.0f64 * cost) / base) } else { 0.0f64 } , num(c, c"material".as_ptr().cast_mut()), num(c, c"markupAmount".as_ptr().cast_mut()), num(c, c"laborAmount".as_ptr().cast_mut()), num(c, c"equipmentAmount".as_ptr().cast_mut()));
                if !match_label(b, &raw mut title as *mut i8, &raw mut hint as *mut i8) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let item: *mut Json = new_row(
                    b,
                    folder,
                    NODE_COST,
                    &raw mut key as *mut i8,
                    &raw mut title as *mut i8,
                );
                if item.is_null() {
                    break 'cycle3;
                }
                setstr(item, c"category".as_ptr().cast_mut(), id(c));
                setstr(item, c"hint".as_ptr().cast_mut(), &raw mut hint as *mut i8);
                setnum(
                    item,
                    c"share".as_ptr().cast_mut(),
                    if cost > 0.0f64 {
                        clamp(cost / max_cost, 0.015f64, 1.0f64)
                    } else {
                        0.0f64
                    },
                );
            }
            i += 1;
        }
    }
    drop(cats);
}

unsafe fn estimate_rows(b: *mut Browser) {
    let floor_only: bool = panel_floor_scope();
    CheckDlgButton(
        (*b).host,
        B_PLAN_TOTAL,
        (if (floor_only as i32) != 0 { 0 } else { 1 }) as u32,
    );
    CheckDlgButton(
        (*b).host,
        B_FLOOR_TOTAL,
        (if (floor_only as i32) != 0 { 1 } else { 0 }) as u32,
    );
    let command: i32 = if (floor_only as i32) != 0 {
        COST_FLOOR
    } else {
        ESTIMATE
    };
    let Some(mut scope) = current_list(command) else {
        return;
    };
    let report = materials_list(plan(), scope.as_mut_ptr(), true);
    let mut label: [i8; 1024] = [0; 1024];
    let mut value: [i8; 180] = [0; 180];
    let total: f64 = num(report, c"total".as_ptr().cast_mut());
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s    $%.2f".as_ptr().cast_mut(),
        if (floor_only as i32) != 0 {
            text(floor_data(), c"name".as_ptr().cast_mut())
        } else {
            c"All floors".as_ptr().cast_mut()
        },
        total,
    );
    let g: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"summary".as_ptr().cast_mut(),
        &raw mut label as *mut i8,
        true,
    );
    if flag(report, c"limited".as_ptr().cast_mut()) {
        new_row(
            b,
            g,
            NODE_INFO,
            c"limited".as_ptr().cast_mut(),
            c"Incomplete estimate. Reduce the scope."
                .as_ptr()
                .cast_mut(),
        );
    }
    let area: f64 = cost_area(floor_only);
    if area > 0.0f64 {
        let mut size: [i8; 64] = [0; 64];
        format_area(&raw mut size as *mut i8, area, units(plan()));
        let metric: bool = units(plan()) >= MM;
        let rate: f64 = total
            / (area
                * (if (metric as i32) != 0 {
                    (0.0254f64 * 0.0254f64)
                } else {
                    (1.0f64 / 144.0f64)
                }));
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 180]>(),
            c"$%.2f per %s (%s)".as_ptr().cast_mut(),
            rate,
            if (metric as i32) != 0 {
                c"m\xc2\xb2".as_ptr().cast_mut()
            } else {
                c"sq ft".as_ptr().cast_mut()
            },
            &raw mut size as *mut i8,
        );
        info_row(
            b,
            g,
            c"rate".as_ptr().cast_mut(),
            c"Living area".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 180]>(),
        c"$%.2f".as_ptr().cast_mut(),
        num(report, c"material".as_ptr().cast_mut())
            + num(report, c"markupAmount".as_ptr().cast_mut())
            + num(report, c"tax".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"material".as_ptr().cast_mut(),
        c"Materials".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 180]>(),
        c"$%.2f".as_ptr().cast_mut(),
        num(report, c"laborAmount".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"labor".as_ptr().cast_mut(),
        c"Labor".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    if num(report, c"equipmentAmount".as_ptr().cast_mut()) != 0.0 {
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 180]>(),
            c"$%.2f".as_ptr().cast_mut(),
            num(report, c"equipmentAmount".as_ptr().cast_mut()),
        );
        info_row(
            b,
            g,
            c"equipment".as_ptr().cast_mut(),
            c"Equipment".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    if num(report, c"missing".as_ptr().cast_mut()) != 0.0 {
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 180]>(),
            c"%d".as_ptr().cast_mut(),
            num(report, c"missing".as_ptr().cast_mut()) as i32,
        );
        info_row(
            b,
            g,
            c"missing".as_ptr().cast_mut(),
            c"Items missing prices".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    category_rows(b, report);
    if count(get(report, c"rows".as_ptr().cast_mut())) == 0 {
        new_row(
            b,
            null_mut::<Json>(),
            NODE_INFO,
            c"empty".as_ptr().cast_mut(),
            c"Nothing to estimate yet.".as_ptr().cast_mut(),
        );
    }
    command_row(
        b,
        null_mut::<Json>(),
        command,
        c"Open Materials List".as_ptr().cast_mut(),
        c"Show the complete list for this scope."
            .as_ptr()
            .cast_mut(),
    );
    command_row(
        b,
        null_mut::<Json>(),
        COST_MASTER,
        c"Master Price List".as_ptr().cast_mut(),
        c"Prices shared by every plan.".as_ptr().cast_mut(),
    );
    if match_label(
        b,
        c"Estimate Settings".as_ptr().cast_mut(),
        c"tax markup labor".as_ptr().cast_mut(),
    ) {
        new_row(
            b,
            null_mut::<Json>(),
            NODE_COST,
            c"estimateSettings".as_ptr().cast_mut(),
            c"Estimate Settings...".as_ptr().cast_mut(),
        );
    }
    drop(report);
}

unsafe fn cost_action(row: *mut Json) {
    if strcmp(id(row), c"estimateSettings".as_ptr().cast_mut()) == 0 {
        estimate_defaults();
        return;
    }
    let mut category: [u16; 256] = [0; 256];
    write_wide(&mut category, PlanRef::from_raw(row).text(c"category"));
    dispatch_browser(if (panel_floor_scope() as i32) != 0 {
        COST_FLOOR
    } else {
        ESTIMATE
    });
    let editor: *mut c_void = workspace_find(ESTIMATE);
    if !editor.is_null() && (*(&raw mut category as *mut u16) as i32) != 0 {
        SetDlgItemTextW(editor, 22, &raw mut category as *mut u16);
    }
}

unsafe fn draw_cost(b: *mut Browser, draw: *mut tagNMTVCUSTOMDRAW) -> i64 {
    let d: *mut tagNMCUSTOMDRAWINFO = &raw mut (*draw).nmcd;
    if (*d).dwDrawStage == 1u32 {
        return 32i64;
    }
    let row = (*b).tagged_row((*d).lItemlParam);
    if row.field(c"share").is_null() {
        return 0;
    }
    let share = row.num(c"share");
    if (*d).dwDrawStage == ((65536 | 1) as u32) {
        return 16i64;
    }
    if (*d).dwDrawStage == ((65536 | 2) as u32) {
        let mut client = tagRECT::default();
        GetClientRect((*b).tree, &raw mut client);
        if let Some(mut line) = tree_item_rect((*b).tree, (*d).dwItemSpec as *mut c_void, true) {
            line.top = line.bottom - 3;
            line.right = client.right - 9;
            if line.right <= line.left {
                return 0i64;
            }
            theme_fill((*d).hdc, &raw mut line, ui_colors().border);
            line.right = line.left + (round(((line.right - line.left) as f64) * share) as i32);
            theme_fill((*d).hdc, &raw mut line, ui_colors().accent);
        }
    }
    return 0i64;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaletteContext {
    Drawing,
    Sheet,
    List,
}

impl PaletteContext {
    fn current() -> Self {
        let active = workspace_active();
        if active.is_null() {
            Self::Drawing
        } else if active == workspace_find(SHEETS) {
            Self::Sheet
        } else {
            Self::List
        }
    }
}

#[derive(Clone, Copy)]
struct Palette<'a> {
    library: PlanRef<'a>,
    prefs: PlanRef<'a>,
}

impl<'a> Palette<'a> {
    fn families(self) -> PlanRef<'a> {
        self.library.property(c"toolbars.families")
    }

    fn family(self, key: &CStr) -> PlanRef<'a> {
        self.families()
            .children()
            .find(|f| f.is(c"family", key))
            .unwrap_or_else(PlanRef::empty)
    }

    fn current(self, context: PaletteContext) -> PlanRef<'a> {
        match context {
            PaletteContext::Sheet => return self.family(c"family.layoutPage"),
            PaletteContext::List => return PlanRef::empty(),
            PaletteContext::Drawing => {}
        }
        let mut current = self.family(self.prefs.text(c"paletteFamily"));
        if current.is_null() {
            let key = bounded_label(
                &[c"family.", self.prefs.field(c"toolPalette").text(c"family")],
                127,
            );
            current = self.family(&key);
        }
        if current.is_null() || current.is(c"family", c"family.layoutPage") {
            self.family(c"family.wall")
        } else {
            current
        }
    }

    fn grid(self) -> bool {
        !self.prefs.field(c"toolPalette").is(c"view", c"list")
    }

    fn fit_width(self, context: PaletteContext) -> i32 {
        if !self.grid() {
            return 230;
        }
        let n = self.current(context).field(c"children").count() as f64;
        (12. + n.sqrt().ceil() * 34.).clamp(170., 260.) as i32
    }

    fn child(self, family: PlanRef<'a>, command: i32) -> Option<&'a CStr> {
        family
            .field(c"children")
            .children()
            .map(PlanRef::as_text)
            .find(|key| command_for(self.library, key.to_bytes()) == command)
    }

    // Prefer the current family, then the first toolbar in the active
    // configuration that contains the tool. Preserve the original order.
    fn for_command(self, command: i32) -> Option<(&'a CStr, &'a CStr)> {
        let current = self.family(self.prefs.text(c"paletteFamily"));
        if let Some(child) = self.child(current, command) {
            return Some((current.text(c"family"), child));
        }
        let config = self.prefs.text(c"toolbarConfig");
        let layout = bounded_label(
            &[
                if config.is_empty() {
                    c"default"
                } else {
                    config
                },
                c"-plan",
            ],
            95,
        );
        let rows = self.library.property(c"toolbars.layouts").field(&layout);
        let mut first = None;
        for family in self.families().children() {
            let Some(child) = self.child(family, command) else {
                continue;
            };
            let key = family.text(c"family");
            if rows.children().any(|row| {
                row.children().any(|bar| {
                    bar.field(c"items")
                        .children()
                        .any(|button| button.is(c"family", key))
                })
            }) {
                return Some((key, child));
            }
            first.get_or_insert((key, child));
        }
        first
    }
}

fn choose_palette_family(mut prefs: PlanEdit<'_>, name: &CStr) -> Option<bool> {
    if name == c"family.layoutPage" || prefs.view().is(c"paletteFamily", name) {
        return None;
    }
    let short = name
        .to_bytes_with_nul()
        .strip_prefix(b"family.")
        .and_then(|v| CStr::from_bytes_with_nul(v).ok())
        .unwrap_or(name);
    prefs.set_text(c"paletteFamily", name);
    let mut panel = prefs.ensure_object(c"toolPalette");
    panel.set_text(c"family", short);
    Some(!panel.view().option(c"keepWidth", true))
}

/// # Safety
/// The editor thread keeps preferences and the catalog readable for this
/// call. Do not dispatch or edit them from the reader.
unsafe fn read_palette<T>(read: impl for<'a> FnOnce(Palette<'a>) -> T) -> T {
    unsafe {
        read(Palette {
            library: PlanRef::from_raw(scene_library().data),
            prefs: PlanRef::from_raw(app().prefs.get()),
        })
    }
}

#[test]
fn palette_chooses_current_then_visible_then_first_family() {
    let library = json::Owned::from_bytes(
        br#"{"toolbars":{"families":[
        {"family":"family.wall","children":["panel.layers"]},
        {"family":"family.frame","children":["panel.layers"]},
        {"family":"family.layoutPage","children":[]}],
        "layouts":{"default-plan":[[{"items":[{"family":"family.frame"}]}]]}}}"#,
    )
    .unwrap();
    let mut prefs = json::Owned::empty_object();
    let palette = Palette {
        library: library.view(),
        prefs: prefs.view(),
    };
    let layers = DOCK_FIRST + P_LAYERS;
    assert_eq!(
        palette.for_command(layers),
        Some((c"family.frame" as &CStr, c"panel.layers" as &CStr))
    );
    assert_eq!(palette.for_command(-1), None);
    assert!(palette
        .current(PaletteContext::Drawing)
        .is(c"family", c"family.wall"));
    assert!(palette.current(PaletteContext::List).is_null());
    assert!(palette
        .current(PaletteContext::Sheet)
        .is(c"family", c"family.layoutPage"));
    assert_eq!(
        choose_palette_family(prefs.edit(), c"family.layoutPage"),
        None
    );
    assert_eq!(
        choose_palette_family(prefs.edit(), c"family.wall"),
        Some(false)
    );
    assert_eq!(choose_palette_family(prefs.edit(), c"family.wall"), None);
    assert_eq!(
        prefs.view().property(c"toolPalette.family").as_text(),
        c"wall"
    );
    let palette = Palette {
        library: library.view(),
        prefs: prefs.view(),
    };
    assert_eq!(palette.for_command(layers).unwrap().0, c"family.wall");
    prefs.edit().set_text(c"toolbarConfig", c"alternate");
    prefs.edit().set_text(c"paletteFamily", c"unknown");
    prefs
        .edit()
        .field(c"toolPalette")
        .set_text(c"family", c"frame");
    prefs
        .edit()
        .field(c"toolPalette")
        .set_text(c"view", c"list");
    let palette = Palette {
        library: library.view(),
        prefs: prefs.view(),
    };
    assert_eq!(palette.for_command(layers).unwrap().0, c"family.wall");
    assert!(palette
        .current(PaletteContext::Drawing)
        .is(c"family", c"family.frame"));
    assert_eq!(palette.fit_width(PaletteContext::Drawing), 230);
}

const B_CHILD_LIST: i32 = 74;
const FIT_TOOLS: i32 = 40;
const GRID_TOOLS: i32 = 41;
const LIST_TOOLS: i32 = 42;
const KEEP_TOOLS: i32 = 43;
const DEFAULT_TOOLS: i32 = 44;
unsafe fn palette_grid() -> bool {
    unsafe { read_palette(|p| p.grid()) }
}

unsafe fn palette_fit() {
    let width = unsafe { read_palette(|p| p.fit_width(PaletteContext::current())) };
    unsafe { panel_width(P_PALETTE, width) }
}

/// # Safety
/// On the UI thread, finish local preference changes before resizing
/// the panel, which may deliver a new command.
unsafe fn apply_palette_family(name: &CStr) {
    let Some(fit) = choose_palette_family(unsafe { PlanEdit::from_raw(app().prefs.get()) }, name)
    else {
        return;
    };
    if fit {
        unsafe { palette_fit() }
    }
    if !app().main.get().is_null() {
        unsafe { SetTimer(app().main.get(), 8, 300, None) };
    }
}

/// # Safety
/// A non-null pointer is a live family row for the duration of the read.
#[no_mangle]
pub unsafe extern "C" fn palette_family(f: *mut Json) {
    if !editor_available() || f.is_null() {
        return;
    }
    let name = unsafe { PlanRef::from_raw(f) }.text(c"family").to_owned();
    unsafe { apply_palette_family(&name) }
}

unsafe fn palette_init(b: *mut Browser) {
    (*b).child_list = part(
        b,
        wide_ptr!("SysListView32"),
        wide_ptr!("Child Tool Palette"),
        (((((((65536 | 8388608) | 256) | 16384) | 4) | 64) | 8) | 0) as u32,
        B_CHILD_LIST,
    );
    (SendMessageW(
        (*b).child_list,
        (4096 + 54) as u32,
        0u64,
        (((65536 | 32) | 16384) | 1024) as i64,
    ) as u32);
    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
        mask: (4 | 2) as u32,
        cx: 195,
        pszText: wide_ptr!("Tool"),
        ..Default::default()
    };
    (SendMessageW(
        (*b).child_list,
        (4096 + 97) as u32,
        0u64,
        &raw mut col as i64,
    ) as i32);
}

#[derive(Default)]
struct PalettePane {
    rows: RefCell<Option<Rc<PaletteRows>>>,
    images: RefCell<Option<BrowserImages>>,
    updating: Cell<bool>,
    pending: Cell<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PaletteStyle {
    family: Option<u64>,
    dpi: i32,
    tiles: bool,
    dark: bool,
}

struct PaletteTool {
    key: CString,
    command: i32,
    icon: i32,
    label: Vec<u16>,
}

struct PaletteRows {
    style: PaletteStyle,
    title: [u16; 256],
    name: CString,
    tools: Vec<PaletteTool>,
}

impl Palette<'_> {
    fn style(self, family: PlanRef<'_>) -> PaletteStyle {
        PaletteStyle {
            family: (!family.is_null()).then(|| family.stamp(0)),
            tiles: self.grid(),
            dpi: ui_dpi(),
            dark: ui_colors().dark,
        }
    }

    fn rows(self, family: PlanRef<'_>, keys: ShortcutMap<'_>) -> PaletteRows {
        let mut title = [0; 256];
        write_wide(
            &mut title,
            if family.is_null() {
                c"Materials List"
            } else {
                family.text(c"label")
            },
        );
        let tools = family
            .field(c"children")
            .children()
            .take(PANEL_ROWS)
            .map(|entry| {
                let key = entry.as_text();
                let label = full_label(keys, key, false);
                PaletteTool {
                    key: key.to_owned(),
                    command: toolbar_command(self.library, key),
                    icon: icon_number(self.library, key),
                    label: label[..=wide_content(&label).len().min(label.len() - 1)].to_vec(),
                }
            })
            .collect();
        PaletteRows {
            style: self.style(family),
            title,
            name: family.text(c"family").to_owned(),
            tools,
        }
    }

    fn command_defaults(self, key: Option<&CStr>) -> Option<FamilyDefaults> {
        let family = self.current(PaletteContext::current());
        (!family.is_null()).then(|| family_defaults(family, self.library, self.prefs, key))
    }
}

impl PaletteRows {
    fn tool(&self, index: i32) -> Option<&PaletteTool> {
        self.tools.get(usize::try_from(index).ok()?)
    }
    fn selected(&self, last: &CStr, states: &[(i32, bool)]) -> Option<usize> {
        let mut active = None;
        let mut fallback = None;
        for (i, (tool, &(cmd, checked))) in self.tools.iter().zip(states).enumerate() {
            if cmd == 0 {
                continue;
            }
            if checked {
                active = Some(i);
            }
            if tool.key.as_c_str() == last {
                fallback = Some(i);
            }
        }
        active.or(fallback)
    }
    fn tip(&self, keys: ShortcutMap<'_>, index: i32) -> [u16; 512] {
        self.tool(index)
            .map_or([0; 512], |tool| full_label(keys, &tool.key, true))
    }
    fn detail(&self, keys: ShortcutMap<'_>, index: i32) -> Vec<u16> {
        let tip = self.tip(keys, index);
        let mut hint = [0; 768];
        if let Some(tool) = self.tool(index) {
            write_wide(
                &mut hint,
                keys.library
                    .field(c"actions")
                    .find_id(&tool.key)
                    .text(c"hint"),
            );
        }
        wide_content(&tip)
            .iter()
            .copied()
            .chain([13, 10])
            .chain(wide_content(&hint).iter().copied())
            .chain([0])
            .collect()
    }
}

#[test]
fn palette_rows_own_keys_and_use_only_available_tools_for_fallback() {
    let rows = {
        let lib =
            json::Owned::from_bytes(br#"{"actions":[{"id":"panel.layers","toolbar":"Layers"}]}"#)
                .unwrap();
        let family = json::Owned::from_bytes(
            br#"{"family":"family.test","children":["missing","panel.layers","last"]}"#,
        )
        .unwrap();
        let palette = Palette {
            library: lib.view(),
            prefs: PlanRef::empty(),
        };
        palette.rows(
            family.view(),
            ShortcutMap::new(lib.view(), PlanRef::empty(), 0),
        )
    };
    assert_eq!(rows.name.as_c_str(), c"family.test");
    assert_eq!(rows.tool(1).unwrap().command, DOCK_FIRST + P_LAYERS);
    assert_eq!(
        wide_content(&rows.tool(1).unwrap().label),
        wide_content(wide_str!("Layers"))
    );
    assert!(rows.tool(-1).is_none() && rows.tool(3).is_none());
    assert_eq!(
        rows.selected(c"last", &[(0, true), (3, false), (7, false)]),
        Some(2)
    );
    assert_eq!(
        rows.selected(c"last", &[(0, true), (3, true), (7, false)]),
        Some(1)
    );
    assert_eq!(rows.selected(c"last", &[(0, true)]), None);
}

struct PaletteList {
    owner: Rc<Panel>,
    list: *mut c_void,
}

impl PaletteList {
    fn capture(b: *mut Browser) -> Option<Self> {
        let owner = browser_owner(b)?;
        // SAFETY: read only the scalar in the pinned, registered panel.
        let list = unsafe { (*owner.state.as_ptr()).child_list };
        (!list.is_null()).then_some(Self { owner, list })
    }

    fn live(&self) -> bool {
        if registered_panel(self.owner.ticket).is_none() {
            return false;
        }
        let b = self.owner.state.as_ptr();
        // SAFETY: the registration still owns this control. The ID and
        // current parent must match, including after nested destruction.
        unsafe {
            (*b).child_list == self.list
                && !(*b).host.is_null()
                && GetDlgItem((*b).host, B_CHILD_LIST) == self.list
        }
    }

    fn rows(&self) -> Option<Rc<PaletteRows>> {
        self.owner.palette.rows.borrow().clone()
    }

    fn same(&self, rows: &Rc<PaletteRows>) -> bool {
        self.live()
            && self
                .rows()
                .is_some_and(|current| Rc::ptr_eq(&current, rows))
    }

    fn width(&self) {
        let mut rect = tagRECT::default();
        // SAFETY: the list gets a bounded column width and retains no address.
        if self.live() && unsafe { GetClientRect(self.list, &raw mut rect) } != 0 && self.live() {
            unsafe {
                SendMessageW(
                    self.list,
                    4096 + 30,
                    0,
                    i64::from(rect.right.clamp(1, 65535)),
                );
            }
        }
    }

    fn selection(&self, focused: bool) -> i32 {
        if !self.live() {
            return -1;
        }
        // SAFETY: request the first focused or selected list row by number.
        unsafe { SendMessageW(self.list, 4096 + 12, u64::MAX, if focused { 1 } else { 2 }) as i32 }
    }

    fn set_state(&self, index: Option<usize>, mask: u32, state: u32) {
        if !self.live() {
            return;
        }
        let mut item = tagLVITEMW {
            stateMask: mask,
            state,
            ..Default::default()
        };
        // SAFETY: the native list reads this local state synchronously.
        unsafe {
            SendMessageW(
                self.list,
                4096 + 43,
                index.map_or(u64::MAX, |i| i as u64),
                &raw mut item as i64,
            );
        }
    }

    /// # Safety
    /// The UI thread owns shortcuts and the registered list. Finish the
    /// catalog read before posting the text to its companion control.
    unsafe fn detail(&self, rows: &Rc<PaletteRows>, index: i32) {
        if !self.same(rows) {
            return;
        }
        let mut detail = unsafe {
            read_palette(|p| {
                rows.detail(
                    ShortcutMap::new(p.library, p.prefs, shortcut_context()),
                    index,
                )
            })
        };
        if self.same(rows) {
            unsafe {
                SetWindowTextW((*self.owner.state.as_ptr()).info, detail.as_mut_ptr());
            }
        }
    }
}

unsafe fn palette_width(b: *mut Browser) {
    if !unsafe { palette_grid() } {
        if let Some(list) = PaletteList::capture(b) {
            list.width()
        }
    }
}

impl PaletteList {
    /// # Safety
    /// Rebuild the registered UI-thread list from owned rows. The list
    /// uses LVS_SHAREIMAGELISTS. Detach both image sizes before dropping
    /// the previous owner, and retain the new one before installation.
    unsafe fn rebuild(&self, rows: &PaletteRows) {
        if !self.live() {
            return;
        }
        let list = self.list;
        unsafe {
            SendMessageW(list, 11, 0, 0);
        }
        if !self.live() {
            return;
        }
        unsafe {
            SendMessageW(list, 4096 + 9, 0, 0);
        }
        for size in [0, 1] {
            if !self.live() {
                return;
            }
            unsafe {
                SendMessageW(list, 4096 + 3, size, 0);
            }
        }
        if !self.live() {
            return;
        }
        std::mem::drop(self.owner.palette.images.take());
        let tiles = rows.style.tiles;
        let old = unsafe { GetWindowLongPtrW(list, -16) };
        unsafe {
            SetWindowLongPtrW(list, -16, (old & !3) | i64::from(!tiles));
        }
        if rows.style.family.is_some() {
            let px = MulDiv(if tiles { 24 } else { 18 }, rows.style.dpi, 96).min(96);
            let icons = BrowserImages::new(px, rows.tools.len() as i32, 1);
            let mut images = Vec::with_capacity(rows.tools.len());
            for tool in &rows.tools {
                let img = icons
                    .as_ref()
                    .and_then(|icons| {
                        // SAFETY: the active catalog is available during icon
                        // extraction. The image list copies a finished bitmap.
                        let bitmap =
                            unsafe { action_surface(tool.icon, px, rows.style.dark) }?.finish();
                        icons.add(&bitmap).map(|i| i as i32)
                    })
                    .unwrap_or(-1);
                images.push(img);
            }
            if !self.live() {
                return;
            }
            let handle = icons.as_ref().map_or(0, |images| images.handle() as i64);
            self.owner.palette.images.replace(icons);
            unsafe {
                SendMessageW(list, 4096 + 3, u64::from(!tiles), handle);
            }
            if tiles && self.live() {
                let dimension = |n| i64::from(MulDiv(n, rows.style.dpi, 96));
                unsafe {
                    SendMessageW(list, 4096 + 53, 0, dimension(34) | (dimension(36) << 16));
                }
            }
            for (i, (tool, img)) in rows.tools.iter().zip(images).enumerate() {
                if !self.live() {
                    return;
                }
                let mut item = tagLVITEMW {
                    mask: 1 | 2,
                    iItem: i as i32,
                    iImage: img,
                    pszText: if tiles && img >= 0 {
                        wide_ptr!("")
                    } else {
                        tool.label.as_ptr().cast_mut()
                    },
                    ..Default::default()
                };
                // SAFETY: LVM_INSERTITEMW copies the label before returning.
                unsafe {
                    SendMessageW(list, 4096 + 77, 0, &raw mut item as i64);
                }
            }
        }
        if self.live() {
            unsafe {
                SendMessageW(list, 11, 1, 0);
            }
        }
        if self.live() {
            unsafe {
                InvalidateRect(list, null_mut(), 1);
            }
        }
        if !tiles {
            self.width()
        }
    }

    /// # Safety
    /// An update pass has exclusive use of the list's image binding.
    /// Refreshes requested by nested messages wait for the pass to end.
    unsafe fn update(&self) {
        let previous = self.rows();
        let (rows, last) = unsafe {
            read_palette(|p| {
                let family = p.current(PaletteContext::current());
                let style = p.style(family);
                let rows = previous
                    .as_ref()
                    .filter(|r| r.style == style)
                    .cloned()
                    .unwrap_or_else(|| {
                        Rc::new(p.rows(
                            family,
                            ShortcutMap::new(p.library, p.prefs, shortcut_context()),
                        ))
                    });
                let last = p.prefs.field(c"lastChildTools").text(&rows.name).to_owned();
                (rows, last)
            })
        };
        if !self.live() {
            return;
        }
        let rebuild = previous.is_none_or(|old| !Rc::ptr_eq(&old, &rows))
            || unsafe { SendMessageW(self.list, 4096 + 4, 0, 0) } != rows.tools.len() as i64;
        if rebuild {
            self.owner.palette.rows.replace(Some(rows.clone()));
            unsafe { self.rebuild(&rows) }
        }
        if !self.same(&rows) {
            return;
        }
        let b = self.owner.state.as_ptr();
        unsafe {
            SetWindowTextW((*b).status, rows.title.as_ptr().cast_mut());
        }
        if !self.same(&rows) {
            return;
        }
        if rows.style.family.is_none() {
            unsafe {
                SetWindowTextW((*b).info,wide_ptr!("The Materials List has no child tools. Use the Materials List toolbar for its commands."));
            }
            return;
        }
        let states: Vec<_> = rows
            .tools
            .iter()
            .map(|item| child_status(item.command))
            .collect();
        let selected = rows.selected(&last, &states);
        for (i, &(cmd, _)) in states.iter().enumerate() {
            if !self.live() {
                return;
            }
            let state = if cmd == 0 { 4 } else { 0 };
            if unsafe { SendMessageW(self.list, 4096 + 44, i as u64, 4) } as u32 != state {
                self.set_state(Some(i), 4, state)
            }
        }
        if (rebuild || unsafe { GetFocus() } != self.list)
            && usize::try_from(self.selection(false)).ok() != selected
        {
            self.set_state(None, 3, 0);
            if let Some(i) = selected {
                self.set_state(selected, 3, 3);
                if self.live() {
                    unsafe {
                        SendMessageW(self.list, 4096 + 19, i as u64, 0);
                    }
                }
            }
        }
        unsafe { self.detail(&rows, self.selection(false).max(0)) }
    }

    /// # Safety
    /// This editor command may open a modal dialog. Recheck the active
    /// family after querying the list and before remembering any choice.
    unsafe fn activate(&self, index: Option<i32>, defaults: bool) {
        if self.owner.palette.updating.get() {
            return;
        }
        let Some(rows) = self.rows() else { return };
        let index = index.unwrap_or_else(|| self.selection(true));
        let Some(tool) = rows.tool(index) else { return };
        if !self.same(&rows)
            || !unsafe {
                read_palette(|p| p.style(p.current(PaletteContext::current())) == rows.style)
            }
        {
            return;
        }
        let (cmd, _) = child_status(tool.command);
        if cmd == 0 {
            return;
        }
        if defaults {
            let action = unsafe { read_palette(|p| p.command_defaults(Some(&tool.key))) };
            if let Some(action) = action {
                unsafe { action.run() }
            }
            return;
        }
        unsafe { PlanEdit::from_raw(app().prefs.get()) }
            .ensure_object(c"lastChildTools")
            .set_text(&rows.name, &tool.key);
        let host = app().main.get();
        if !host.is_null() {
            unsafe {
                SetTimer(host, 8, 300, None);
                PostMessageW(host, 273, cmd as u64, 0);
            }
        }
    }

    /// # Safety
    /// The sender lends the structure for the stated notification code
    /// and a writable tooltip buffer of cchTextMax units when present.
    unsafe fn notify(&self, hdr: tagNMHDR, lp: i64) {
        if hdr.hwndFrom != self.list || self.owner.palette.updating.get() {
            return;
        }
        let Some(rows) = self.rows() else { return };
        match hdr.code as i32 {
            -158 => {
                let tip = unsafe { (lp as *const tagNMLVGETINFOTIPW).read_unaligned() };
                if tip.pszText.is_null() || tip.cchTextMax <= 0 {
                    return;
                }
                let name = unsafe {
                    read_palette(|p| {
                        rows.tip(
                            ShortcutMap::new(p.library, p.prefs, shortcut_context()),
                            tip.iItem,
                        )
                    })
                };
                let cap = tip.cchTextMax as usize;
                let n = wide_content(&name).len().min(cap - 1);
                unsafe {
                    put_wide(tip.pszText, cap, &name[..n]);
                }
            }
            -101 => {
                let item = unsafe { (lp as *const tagNMLISTVIEW).read_unaligned() };
                if item.iItem >= 0 && item.uNewState & 2 != 0 {
                    unsafe { self.detail(&rows, item.iItem) }
                }
            }
            -2 | -3 => {
                let action = unsafe { (lp as *const tagNMITEMACTIVATE).read_unaligned() };
                unsafe { self.activate(Some(action.iItem), hdr.code as i32 == -3) }
            }
            -4 => unsafe { self.activate(None, false) },
            _ => {}
        }
    }
}

/// # Safety
/// Called by the editor thread. A nested refresh gets one final pass
/// using the latest data, without swapping an image list in mid-use.
unsafe fn palette_update(b: *mut Browser) {
    let Some(list) = PaletteList::capture(b) else {
        return;
    };
    let pane = &list.owner.palette;
    if pane.updating.get() {
        pane.pending.set(true);
        return;
    }
    let _guard = TemporaryCell::new(&pane.updating, true);
    pane.pending.set(false);
    unsafe { list.update() }
    if pane.pending.replace(false) && list.live() {
        unsafe { list.update() }
    }
}

#[no_mangle]
pub unsafe extern "C" fn panel_toolbar(command: i32) {
    if !editor_available() || app().prefs.get().is_null() || command == SELECT_TOOL {
        return;
    }
    // Own both keys before editing preferences or notifying a panel.
    let Some((key, value)) = (unsafe {
        read_palette(|p| {
            p.for_command(command)
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
        })
    }) else {
        return;
    };
    unsafe { PlanEdit::from_raw(app().prefs.get()) }
        .ensure_object(c"lastChildTools")
        .set_text(&key, &value);
    unsafe { apply_palette_family(&key) }
    if !app().main.get().is_null() {
        unsafe { SetTimer(app().main.get(), 8, 300, None) };
    }
    if unsafe { panel_visible(P_PALETTE) } {
        unsafe { browser_refresh(P_PALETTE, true) }
    }
}

impl PanelRows {
    fn palette(&mut self, palette: Palette<'_>, context: PaletteContext) {
        let key = palette.current(context).text(c"family");
        let actions = palette.library.field(c"actions");
        let last = palette.prefs.field(c"lastChildTools");
        for family in palette.families().children() {
            if self.query[0] == 0 && !family.is(c"family", key) {
                continue;
            }
            let mut parent = None;
            let name = family.text(c"family");
            for tool in family.field(c"children").children() {
                if self.parent.len() >= PANEL_ROWS {
                    return;
                }
                let child = tool.as_text();
                let a = actions.find_id(child);
                if a.is_null() {
                    continue;
                }
                let label = if a.text(c"toolbar").is_empty() {
                    a.text(c"label")
                } else {
                    a.text(c"toolbar")
                };
                let hint = a.text(c"hint");
                if !self.matches(label, hint) {
                    continue;
                }
                if parent.is_none() {
                    parent = self.group(None, name, family.text(c"label"), true)
                }
                let cmd = command_for(palette.library, child.to_bytes());
                let label = if label.is_empty() {
                    action_label(palette.library, cmd)
                } else {
                    label
                };
                if let Some(row) = self.command(parent, cmd, label, Some(hint)) {
                    self.edit(row).set_text(c"childKey", child);
                    if last.is(name, child) {
                        self.select(row);
                    }
                }
            }
        }
    }
}

/// # Safety
/// The toolbar library and preferences belong to the editor thread.
/// Publish only the finished rows after ending both reads.
unsafe fn palette_rows(b: *mut Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let mut rows = PanelRows::new(unsafe { (*b).query });
    unsafe { read_palette(|p| rows.palette(p, PaletteContext::current())) };
    unsafe { rows.publish(&tree) }
}

/// The host may be destroyed or repopulated by any control message.
/// Keep the playback and the frame being painted alive independently.
struct PanelWalk {
    ticket: u64,
    host: *mut c_void,
    slider: *mut c_void,
    combo: *mut c_void,
    info: *mut c_void,
    preview: *mut c_void,
    timeline: bool,
    path: json::Owned,
    play: Playback,
    frame: RefCell<Option<Rc<json::Owned>>>,
    busy: Cell<bool>,
    elapsed: Cell<f64>,
    timer: Cell<Option<PanelTimer>>,
}

struct PanelTimer {
    host: *mut c_void,
    start: u64,
    offset: f64,
}

impl Drop for PanelTimer {
    fn drop(&mut self) {
        // SAFETY: the timer belongs to this host and is taken before
        // another route can register timer 2 or close the panel.
        unsafe {
            KillTimer(self.host, 2);
        }
    }
}

fn browser_owner(b: *mut Browser) -> Option<Rc<Panel>> {
    PANELS.with_borrow(|panels| {
        panels
            .iter()
            .flatten()
            .find(|p| p.state.as_ptr() == b)
            .cloned()
    })
}
fn panel_route(b: *mut Browser) -> Option<Rc<PanelWalk>> {
    browser_owner(b)?.route.borrow().clone()
}

impl PanelWalk {
    fn current(&self) -> bool {
        registered_panel(self.ticket).is_some_and(|p| {
            p.route
                .borrow()
                .as_deref()
                .is_some_and(|active| std::ptr::eq(self, active))
        })
    }

    fn stop(&self) -> bool {
        let active = self.timer.take().is_some();
        if active && self.current() {
            // SAFETY: the registration still owns the host. The button
            // copies its static caption before returning.
            unsafe {
                SetDlgItemTextW(self.host, B_PLAY, wide_ptr!("Play"));
            }
        }
        active
    }

    fn start(&self) {
        if !self.current() {
            return;
        }
        self.timer.take();
        // SAFETY: the registered host receives WM_TIMER, without a
        // retained callback pointer. The timer is owned on success.
        if unsafe { SetTimer(self.host, 2, 33, None) } != 0 {
            self.timer.set(Some(PanelTimer {
                host: self.host,
                offset: self.elapsed.get(),
                start: unsafe { GetTickCount64() },
            }));
            unsafe {
                SetDlgItemTextW(self.host, B_PLAY, wide_ptr!("Pause"));
            }
        }
    }

    fn active_time(&self, now: u64) -> Option<f64> {
        let timer = self.timer.take()?;
        let time = timer.offset + now.saturating_sub(timer.start) as f64 / 1000.;
        self.timer.set(Some(timer));
        Some(time)
    }

    fn frame(&self) -> Option<Rc<json::Owned>> {
        self.frame.borrow().clone()
    }

    fn mark(&self, position: i32) {
        if self.current() {
            // SAFETY: this panel's trackbar accepts scalar tick positions.
            unsafe {
                SendMessageW(self.slider, 1024 + 4, 0, i64::from(position));
            }
        }
    }

    fn key_index(&self) -> Option<i32> {
        if !self.current() || self.combo.is_null() {
            return None;
        }
        // SAFETY: the combo box returns an index or CB_ERR.
        let index = unsafe { SendMessageW(self.combo, 327, 0, 0) } as i32;
        self.play.track().control(index)?;
        self.current().then_some(index)
    }

    fn configure(&self, editable: bool) {
        if !self.current() {
            return;
        }
        let track = self.play.track();
        // SAFETY: created for the panel's standard trackbar and combo
        // box. Recheck registration between synchronous control sends.
        unsafe {
            SendMessageW(self.slider, 1024 + 8, 0, i64::from(track.ticks()));
        }
        if self.combo.is_null() {
            return;
        }
        for id in [B_DEFINE, B_EDIT_KEY] {
            if !self.current() {
                return;
            }
            unsafe {
                EnableWindow(GetDlgItem(self.host, id), i32::from(editable));
            }
        }
        if !self.current() {
            return;
        }
        unsafe {
            SendMessageW(self.combo, 331, 0, 0);
        }
        if !self.current() {
            return;
        }
        unsafe {
            SendMessageW(self.slider, 1024 + 9, 0, 0);
        }
        for (i, time, key) in track.markers(self.path.view()) {
            if !self.current() {
                return;
            }
            let label = terminated(&format!(
                "{}{}  {:.2} s",
                i + 1,
                if key { " *" } else { "" },
                time
            ));
            // SAFETY: CB_ADDSTRING copies this terminated UTF-16 label.
            unsafe {
                SendMessageW(self.combo, 323, 0, label.as_ptr() as i64);
            }
            if key {
                self.mark(track.tick_at(time));
            }
        }
    }

    /// # Safety
    /// The active drawing must be readable on the editor thread while
    /// preparing the frame. Only the snapshot is used while drawing.
    unsafe fn seek(&self, time: f64) {
        if !self.current() {
            return;
        }
        let track = self.play.track();
        let time = clamp(time, 0., track.duration());
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let frame = self.play.frame(drawing, self.path.view(), time);
        let text = terminated(&format!(
            "{:.1} s of {:.1} s     {}",
            time,
            track.duration(),
            plan_length_text(drawing, track.length())
        ));
        self.frame.replace(Some(Rc::new(frame)));
        self.elapsed.set(time);
        unsafe {
            SendMessageW(self.slider, 1024 + 5, 1, i64::from(track.tick_at(time)));
        }
        if self.timeline && self.current() {
            let closest = track.nearest_key(time);
            if self.key_index() != Some(closest) && self.current() && !self.combo.is_null() {
                unsafe {
                    SendMessageW(self.combo, 334, closest as u64, 0);
                }
            }
            if !self.current() {
                return;
            }
            let selected = unsafe { PlanRef::from_raw(plan()) }
                .field(c"walkPaths")
                .resolve_child(app().sel.get());
            if !selected.is_null() && selected.id() == self.path.view().id() {
                app().picked_frame.set(track.control(closest).unwrap_or(-1));
            }
            let canvas = app().canvas.get();
            if !canvas.is_null() {
                unsafe {
                    InvalidateRect(canvas, null_mut(), 0);
                }
            }
        }
        if self.current() && !self.info.is_null() {
            unsafe {
                SetWindowTextW(self.info, text.as_ptr().cast_mut());
            }
        }
        if self.current() && !self.preview.is_null() {
            unsafe {
                InvalidateRect(self.preview, null_mut(), 0);
            }
        }
    }

    /// # Safety
    /// Called while dispatching WM_TIMER or WM_HSCROLL for this panel.
    unsafe fn advance(&self, timer: bool) {
        if self.busy.get() || !self.current() {
            return;
        }
        let _active = TemporaryCell::new(&self.busy, true);
        let time = if timer {
            let Some(now) = self.active_time(unsafe { GetTickCount64() }) else {
                return;
            };
            if now >= self.play.duration() {
                self.stop();
            }
            now
        } else {
            self.stop();
            if !self.current() {
                return;
            }
            let position = unsafe { SendMessageW(self.slider, 1024, 0, 0) };
            (position as f64 / f64::from(self.play.track().ticks())) * self.play.duration()
        };
        unsafe {
            self.seek(time);
        }
    }
}

fn stop_route(b: *mut Browser) {
    if let Some(route) = panel_route(b) {
        route.stop();
    }
}

/// # Safety
/// The caller borrows the path only until the next drawing edit.
#[no_mangle]
pub unsafe extern "C" fn walk_panel_path() -> *mut Json {
    let Some(owner) = panel(P_WALK) else {
        return null_mut();
    };
    if !unsafe { (*owner.state.as_ptr()).visible } || !panel_visible(P_WALK) {
        return null_mut();
    }
    let Some(active) = owner.route.borrow().clone() else {
        return null_mut();
    };
    unsafe { PlanRef::from_raw(plan()) }
        .field(c"walkPaths")
        .find_id(active.path.view().id())
        .as_ptr()
        .cast_mut()
}

/// # Safety
/// On the editor thread with live panel registrations. The retained
/// frame survives selection changes triggered during painting.
pub(crate) unsafe fn panel_camera_frame() -> Option<Rc<json::Owned>> {
    let owner = panel(P_WALK)?;
    if !unsafe { (*owner.state.as_ptr()).preview_shown } || unsafe { walk_panel_path() }.is_null() {
        return None;
    }
    let route = owner.route.borrow().clone()?;
    route.frame()
}

/// # Safety
/// The ABI result is read-only and expires at the next panel message.
#[no_mangle]
pub unsafe extern "C" fn walk_panel_camera() -> *mut Json {
    unsafe { panel_camera_frame() }.map_or(null_mut(), |frame| frame.as_ptr().cast_mut())
}

/// # Safety
/// The editor lends a visible browser with its own standard controls
/// and a readable path. Neither is borrowed through a control message.
unsafe fn show_route(b: *mut Browser, walk: *mut Json) -> bool {
    let Some(owner) = browser_owner(b) else {
        return false;
    };
    let Some(path) = unsafe { PlanRef::from_raw(walk) }.duplicate() else {
        return false;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(play) = (unsafe { Playback::prepare(drawing, path.view(), 1., false) }) else {
        return false;
    };
    let editable = !group_locked(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        c"walkPaths",
        path.view(),
    );
    let time = owner
        .resume
        .take()
        .filter(|(id, _)| id.as_c_str() == path.view().id())
        .map_or(0., |(_, time)| time);
    let (host, slider, combo, info, preview, timeline) = unsafe {
        (
            (*b).host,
            (*b).slider,
            (*b).key_list,
            (*b).info,
            (*b).preview,
            (*b).index == P_WALK,
        )
    };
    if slider.is_null() || host.is_null() {
        return false;
    }
    let active = Rc::new(PanelWalk {
        ticket: owner.ticket,
        host,
        slider,
        combo,
        info,
        preview,
        timeline,
        path,
        play,
        frame: RefCell::default(),
        busy: Cell::new(true),
        elapsed: Cell::new(time),
        timer: Cell::default(),
    });
    if let Some(old) = owner.route.replace(Some(active.clone())) {
        old.timer.take();
    }
    active.configure(editable);
    unsafe {
        active.seek(time);
    }
    active.busy.set(false);
    active.current()
}

/// # Safety
/// Called on the editor thread for the current panel. A nested frame
/// inspector can replace the document, the row or the preview itself.
unsafe fn route_button(b: *mut Browser, cmd: i32) {
    let Some(route) = panel_route(b) else { return };
    if route.busy.get() {
        return;
    }
    let _active = TemporaryCell::new(&route.busy, true);
    let walk = unsafe { walk_panel_path() };
    let Some(row) = DrawingRow::capture(unsafe { PlanRef::from_raw(plan()) }, c"walkPaths", walk)
    else {
        return;
    };
    let playing = route.stop();
    if !route.current() || row.locate(unsafe { PlanRef::from_raw(plan()) }).is_none() {
        return;
    }
    let time = route.elapsed.get();
    let track = route.play.track();
    match cmd {
        B_RESTART | B_PLAY => {
            if cmd == B_PLAY && playing {
                return;
            }
            if cmd == B_RESTART || time >= track.duration() {
                unsafe {
                    route.seek(0.);
                }
            }
            route.start();
        }
        B_BACK | B_AHEAD => unsafe {
            route.seek(time + (if cmd == B_BACK { -1. } else { 1. }) / 30.)
        },
        B_PREV_KEY | B_NEXT_KEY => unsafe {
            route.seek(track.adjacent(route.path.view(), time, cmd == B_PREV_KEY))
        },
        B_KEY_LIST | B_EDIT_KEY => {
            let Some(index) = route.key_index() else {
                return;
            };
            let Some(sample) = track.key(index) else {
                return;
            };
            unsafe {
                route.seek(sample.arrival);
            }
            if cmd != B_EDIT_KEY || !route.current() {
                return;
            }
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let Some(i) = row.locate(drawing) else { return };
            let current = drawing.field(c"walkPaths").at(i);
            if group_locked(
                unsafe { PlanRef::from_raw(scene_library().data) },
                drawing,
                c"walkPaths",
                current,
            ) {
                return;
            }
            let Some(mut draft) = current.duplicate() else {
                return;
            };
            let Some(track) = WalkTrack::build(draft.view()) else {
                return;
            };
            let view = ViewMark::capture();
            if !unsafe { edit_walk_frame(app().main.get(), &mut draft, &track, index) }
                || !view.current()
                || !route.current()
            {
                return;
            }
            let Some(i) = row.locate(unsafe { PlanRef::from_raw(plan()) }) else {
                return;
            };
            unsafe { PlanEdit::from_raw(plan()) }
                .into_field(c"walkPaths")
                .into_at(i)
                .copy_field(draft.view(), c"points");
            unsafe {
                changed(true);
            }
        }
        B_CAMERA => {
            if let Some(frame) = route.frame() {
                if !unsafe { save_walk_camera(frame.as_ptr().cast_mut()) } {
                    unsafe {
                        notice(wide_ptr!(
                            "Could not open a camera at this frame. Check the position and target."
                        ));
                    }
                }
            }
        }
        B_DEFINE => unsafe {
            walk_specification(walk);
        },
        B_RECORD => unsafe {
            select_one(walk);
            dispatch_browser(WALK_FILE);
        },
        _ => {}
    }
}

/// The most recent selection owns the preview slot. Window messages can
/// select another row or close and reopen a panel during preparation.
struct PreviewUpdate {
    owner: Rc<Panel>,
    epoch: u64,
}

impl PreviewUpdate {
    fn begin(b: *mut Browser) -> Option<Self> {
        let owner = browser_owner(b)?;
        let epoch = owner.preview_epoch.get().wrapping_add(1);
        owner.preview_epoch.set(epoch);
        Some(Self { owner, epoch })
    }
    fn current(&self) -> bool {
        self.owner.preview_epoch.get() == self.epoch
            && registered_panel(self.owner.ticket)
                .is_some_and(|active| Rc::ptr_eq(&active, &self.owner))
    }

    /// # Safety
    /// Run only on the panel's editor thread with no borrowed browser
    /// fields. A retiring route may notify its controls synchronously.
    unsafe fn clear(&self) {
        let owner = &self.owner;
        if let Some(route) = owner.route.take() {
            let playing = route.timer.take().is_some();
            owner.resume.replace(Some((
                route.path.view().id().to_owned(),
                route.elapsed.get(),
            )));
            if route.timeline && !app().canvas.get().is_null() {
                unsafe {
                    InvalidateRect(app().canvas.get(), null_mut(), 0);
                }
            }
            if playing && self.current() {
                unsafe {
                    SetDlgItemTextW(route.host, B_PLAY, wide_ptr!("Play"));
                }
            }
            if !self.current() || owner.route.borrow().is_some() {
                return;
            }
        }
        let b = owner.state.as_ptr();
        unsafe {
            (*b).map = None;
            (*b).model = ModelPreview::default();
            (*b).preview_mode = 0;
        }
    }
}

unsafe fn free_preview(b: *mut Browser) {
    if let Some(update) = PreviewUpdate::begin(b) {
        unsafe {
            update.clear();
        }
    }
}

/* The main Library Browser keeps the folder tree in place while the
result list changes. Only small identifiers and presentation state
are retained here. The catalog and the plan still own the objects. */

unsafe fn catalog_prefs() -> *mut Json {
    let prefs: *mut Json = ensure(
        app().prefs.get(),
        c"libraryBrowser".as_ptr().cast_mut(),
        OBJECT,
    );
    return if !prefs.is_null() {
        prefs
    } else {
        put(
            app().prefs.get(),
            c"libraryBrowser".as_ptr().cast_mut(),
            node(OBJECT),
        )
    };
}

fn catalog_settings(panel: &mut Browser, prefs: PlanRef<'_>) -> CatalogPane {
    let panels = prefs.field(c"panels");
    let sizes = prefs.field(c"sizes");
    panel.deep = prefs.option(c"subfolders", panel.deep);
    panel.show_preview = panels.option(c"preview", panel.show_preview);
    panel.show_details = panels.option(c"details", panel.show_details);
    panel.filter_path = fixed_text(prefs.text(c"folder"));
    let folders = panels.option(c"folders", true);
    let results = (!panel.show_preview && !folders) || panels.option(c"results", true);
    let size = std::array::from_fn(|i| {
        let value = sizes.at(i as i32).as_number(0.);
        if value > 0.05 && value < 100. {
            value
        } else {
            [1., 1.6, 0.9][i]
        }
    });
    CatalogPane {
        folders: Cell::new(folders),
        results: Cell::new(results),
        tiles: Cell::new(!prefs.is(c"mode", c"list")),
        size: Cell::new(size),
        ..CatalogPane::default()
    }
}

fn save_settings(panel: &Browser, mut prefs: PlanEdit<'_>) {
    let Some(c) = &panel.catalog else {
        return;
    };
    prefs.replace_object(c"panels");
    prefs.set_text(c"mode", if c.tiles.get() { c"tiles" } else { c"list" });
    prefs.set_flag(c"subfolders", panel.deep);
    prefs.set_text(c"folder", fixed_cstr(&panel.filter_path));
    let mut panes = prefs.field(c"panels");
    panes.set_flag(c"folders", c.folders.get());
    panes.set_flag(c"results", c.results.get());
    panes.set_flag(c"preview", panel.show_preview);
    panes.set_flag(c"details", panel.show_details);
    prefs.set_numbers(c"sizes", &c.size.get());
}

unsafe fn catalog_save_view(b: *mut Browser) {
    // SAFETY: the editor owns the preferences. Borrow them only during
    // the synchronous update and end that borrow before scheduling a save.
    unsafe {
        save_settings(&*b, PlanEdit::from_raw(catalog_prefs()));
        SetTimer(app().main.get(), 8, 300, None);
    }
}

struct PaneLayout {
    offsets: [i32; 3],
    sizes: [i32; 3],
    splitters: [Option<i32>; 2],
}

impl PaneLayout {
    const GAP: i32 = 5;

    fn calculate(mut top: i32, bottom: i32, mut enabled: [bool; 3], weights: [f64; 3]) -> Self {
        let space = (bottom - top).max(1);
        let mut n = enabled.iter().filter(|&&on| on).count() as i32;
        if space < n * 72 && enabled[2] && n > 1 {
            enabled[2] = false;
            n -= 1;
        }
        if space < n * 65 && enabled[0] && n > 1 {
            enabled[0] = false;
            n -= 1;
        }
        if n == 0 {
            enabled[1] = true;
            n = 1;
        }
        let mut remaining = space - (n - 1) * Self::GAP;
        let mut total: f64 = weights
            .iter()
            .zip(enabled)
            .filter_map(|(&weight, enabled)| enabled.then_some(weight))
            .sum();
        let mut layout = Self {
            offsets: [0; 3],
            sizes: [0; 3],
            splitters: [None; 2],
        };
        let mut parts = n;
        for (i, on) in enabled.into_iter().enumerate() {
            if !on {
                continue;
            }
            if parts != n {
                layout.splitters[(n - parts - 1) as usize] = Some(top);
                top += Self::GAP;
            }
            let size = if parts == 1 {
                remaining
            } else {
                let target = (f64::from(remaining) * weights[i] / total).round() as i32;
                target.max(60).min(remaining - 60 * (parts - 1))
            };
            layout.offsets[i] = top;
            layout.sizes[i] = size;
            remaining -= size;
            parts -= 1;
            total -= weights[i];
            top += size;
        }
        layout
    }
}

unsafe fn catalog_save_expansion(b: *mut Browser) {
    // SAFETY: copy the keys and handles before asking the control for its
    // state. Do not retain a preferences pointer across a callback.
    let (tree, generation, folders) = unsafe {
        let panel = &*b;
        let folders: Vec<_> = panel
            .rows_view()
            .children()
            .enumerate()
            .map(|(i, row)| (panel.handle(i as i32), row.id().to_owned()))
            .collect();
        (panel.tree, panel.tree_generation, folders)
    };
    let mut open = Vec::new();
    for (handle, key) in folders {
        // SAFETY: TVM_GETITEMSTATE consumes only scalar values.
        if unsafe { SendMessageW(tree, 4352 + 39, handle as u64, 32) } & 32 != 0 {
            open.push(key);
            if open.len() == 256 {
                break;
            }
        }
    }
    // SAFETY: revalidate the table before committing the independent keys.
    unsafe {
        if (*b).tree_generation != generation {
            return;
        }
        let expanded = put(
            catalog_prefs(),
            c"expanded".as_ptr().cast_mut(),
            node(ARRAY),
        );
        for key in open {
            push(expanded, string_value(key.as_ptr().cast_mut()));
        }
        SetTimer(app().main.get(), 8, 300, None);
    }
}

unsafe fn catalog_remember(b: *mut Browser) {
    // SAFETY: the short borrow ends before the next control update.
    let panel = unsafe { &*b };
    if let Some(c) = &panel.catalog {
        c.navigation
            .borrow_mut()
            .remember(fixed_cstr(&panel.filter_path), panel.favorites);
    }
}

unsafe fn catalog_navigate(b: *mut Browser) {
    unsafe {
        catalog_remember(b);
        catalog_save_view(b);
        catalog_results(b);
    }
}

unsafe fn catalog_go(b: *mut Browser, delta: i32) {
    // SAFETY: the callback owns a live panel. No navigation borrow spans
    // the update of the tree or the result list.
    unsafe {
        let Some(c) = (*b).catalog.clone() else {
            return;
        };
        let Some((folder, favorites)) = c.navigation.borrow_mut().go(delta) else {
            return;
        };
        c.forced.set(false);
        (*b).filter_path = fixed_text(&folder);
        (*b).favorites = favorites;
        (*b).selected[0] = 0;
        catalog_save_view(b);
        catalog_results(b);
    }
}

fn catalog_order(a: &AssetEntry, b: &AssetEntry) -> std::cmp::Ordering {
    let mut x = [0u16; 1024];
    let mut y = [0u16; 1024];
    write_wide(&mut x, &a.title);
    write_wide(&mut y, &b.title);
    // SAFETY: CompareStringEx borrows both terminated labels for this call.
    let n = unsafe {
        CompareStringEx(
            null_mut(),
            1,
            x.as_mut_ptr(),
            -1,
            y.as_mut_ptr(),
            -1,
            null_mut(),
            null_mut(),
            0,
        )
    };
    match n {
        0 | 2 => a.key.cmp(&b.key),
        _ => n.cmp(&2),
    }
}

fn asset_size(plan: PlanRef<'_>, item: PlanRef<'_>, source: AssetSource) -> CString {
    let dimensions = match source {
        AssetSource::Style => item.field(c"defaults"),
        AssetSource::Object => item,
        _ => {
            let texture = item.text(c"texture");
            return bounded_label(
                &[if texture.is_empty() {
                    item.text(c"color")
                } else {
                    texture
                }],
                255,
            );
        }
    };
    let width = plan_length_text(plan, dimensions.num(c"width"));
    let height = plan_length_text(plan, dimensions.num(c"height"));
    let size = if source == AssetSource::Object {
        let depth = plan_length_text(plan, dimensions.num(c"depth"));
        format!("{width} x {depth} x {height}")
    } else {
        format!("{width} x {height}")
    };
    CString::new(size).unwrap_or_default()
}

fn catalog_result_details(
    plan: PlanRef<'_>,
    row: PlanRef<'_>,
    item: PlanRef<'_>,
    replace: bool,
) -> CString {
    let Some(source) = AssetSource::from_id(row.num(c"source") as i32) else {
        return CString::default();
    };
    let size = bounded_label(&[&asset_size(plan, item, source)], 236);
    let kind = match source {
        AssetSource::Object => c"Library Object",
        AssetSource::Style if item.is(c"kind", c"door") => c"Door",
        AssetSource::Style if item.is(c"kind", c"window") => c"Window",
        AssetSource::Style => c"Doorway",
        _ => c"Material",
    };
    let info = match source {
        AssetSource::Object => {
            let mount = match item.text(c"mount").to_bytes() {
                b"wall" => "Wall mounted",
                b"ceiling" => "Ceiling mounted",
                _ => "On the floor",
            };
            let height = item.num(c"elevation");
            if height == 0. {
                CString::new(mount)
            } else {
                CString::new(format!(
                    "{mount}    Elevation {}",
                    plan_length_text(plan, height)
                ))
            }
            .unwrap_or_default()
        }
        AssetSource::Style => {
            let sill = item.field(c"defaults").num(c"sill");
            let note = item.text(c"note");
            let height = if sill != 0. {
                CString::new(format!("Floor to bottom {}", plan_length_text(plan, sill)))
                    .unwrap_or_default()
            } else {
                CString::default()
            };
            bounded_label(
                &[
                    &height,
                    if sill != 0. && !note.is_empty() {
                        c"    "
                    } else {
                        c""
                    },
                    note,
                ],
                319,
            )
        }
        _ => bounded_label(&[item.text(c"color")], 319),
    };
    let path = row.text(c"path").to_bytes();
    let root = ROOT_NAMES[usize::from(path.starts_with(b"user"))];
    let suffix = path.splitn(2, |&c| c == b'/').nth(1);
    let tail = CString::new(suffix.unwrap_or_default()).unwrap_or_default();
    bounded_label(
        &[
            asset_name(item, source as i32),
            if replace {
                c"    Replace selection"
            } else {
                c""
            },
            c"\r\n",
            kind,
            c"    ",
            &size,
            if info.is_empty() { c"" } else { c"    " },
            &info,
            c"\r\n",
            root,
            if suffix.is_some() { c" / " } else { c"" },
            &tail,
        ],
        2047,
    )
}

fn terminated(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

unsafe fn catalog_width(b: *mut Browser) {
    // SAFETY: the callback retains this pane even during nested resizes.
    unsafe {
        let Some(c) = (*b).catalog.clone() else {
            return;
        };
        if c.tiles.get() {
            return;
        }
        let mut bounds = tagRECT::default();
        GetClientRect(c.list, &raw mut bounds);
        let each = if bounds.right > ui_px(345) {
            ui_px(145)
        } else {
            0
        };
        let name = bounds
            .right
            .saturating_sub(each)
            .saturating_sub(ui_px(2))
            .max(ui_px(52));
        SendMessageW(c.list, 4096 + 30, 0, i64::from(name as u16));
        SendMessageW(c.list, 4096 + 30, 1, i64::from(each as u16));
    }
}

unsafe fn catalog_buttons(b: *mut Browser, count: i32) {
    // SAFETY: all dynamic button text is independent of editor data and
    // of the navigation borrow by the time Windows can send a notification.
    let (c, favorites, deep, status, mut parameter, mut filters, mut summary) = unsafe {
        let panel = &*b;
        let Some(c) = panel.catalog.clone() else {
            return;
        };
        let path = fixed_cstr(&panel.filter_path);
        let chip = c
            .navigation
            .borrow()
            .terms
            .last()
            .cloned()
            .unwrap_or_else(|| panel.rows_view().find_id(path).text(c"label").to_owned());
        let mut parameter: Vec<_> = windows_units(&chip).take(128).collect();
        parameter.extend(terminated("  \u{00d7}"));
        let n = c.term_count() + i32::from(!path.is_empty()) + i32::from(panel.favorites);
        let replace = replaceable(-1);
        let text = if count == 0 {
            if panel.favorites {
                "No favorites here".into()
            } else {
                "No items match".into()
            }
        } else if replace != 0 {
            format!("{replace} selected for replacement")
        } else if matches!(app().tool.get(), PLACE | PAINT_TOOL | DOOR | WINDOW_TOOL) {
            "Esc ends placing".into()
        } else {
            let suffix = if c.count() >= PANEL_ROWS {
                " (limit reached)"
            } else {
                ""
            };
            format!("{count} items{suffix}")
        };
        (
            c,
            panel.favorites,
            panel.deep,
            panel.status,
            parameter,
            terminated(&format!("Filters ({n})")),
            terminated(&text),
        )
    };
    let mut title = terminated(&format!("Filter Results ({count})"));
    // SAFETY: the controls copy the terminated labels synchronously.
    unsafe {
        EnableWindow(c.previous, i32::from(c.can_go(-1)));
        EnableWindow(c.forward, i32::from(c.can_go(1)));
        SendMessageW(c.starred, 241, u64::from(favorites), 0);
        SendMessageW(c.subfolders, 241, u64::from(deep), 0);
        SetWindowTextW(
            c.mode,
            if c.tiles.get() {
                wide_ptr!("List")
            } else {
                wide_ptr!("Tiles")
            },
        );
        SetWindowTextW(
            c.starred,
            if favorites {
                wide_ptr!("★")
            } else {
                wide_ptr!("☆")
            },
        );
        SetWindowTextW(c.results_title, title.as_mut_ptr());
        SetWindowTextW(c.parameter, parameter.as_mut_ptr());
        SetWindowTextW(c.terms, filters.as_mut_ptr());
        SetWindowTextW(status, summary.as_mut_ptr());
    }
}

struct ResultItem {
    tag: i64,
    title: Vec<u16>,
    size: Option<Vec<u16>>,
    selected: bool,
}

impl CatalogPane {
    fn invalidate(&self) -> u32 {
        let next = self.generation.get().wrapping_add(1);
        self.generation.set(next);
        next
    }

    fn results_for(
        &self,
        panel: &Browser,
        catalogs: Catalogs<'_>,
        entries: &[AssetEntry],
    ) -> Vec<ResultItem> {
        let terms = self.navigation.borrow().searches();
        let folder = fixed_cstr(&panel.filter_path);
        let query = wide_content(&panel.query);
        let searching = !terms.is_empty() || !query.is_empty();
        let deep = panel.deep || self.forced.get() || searching;
        let selected = fixed_cstr(&panel.selected);
        let unit = plan_units(catalogs.plan);
        let mut label = [0; 1024];
        entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                if !in_folder(&entry.path, folder, deep) {
                    return None;
                }
                let favorite = includes_key(catalogs.favorites, &entry.key);
                if panel.favorites && !favorite {
                    return None;
                }
                let item = catalogs.lookup(entry.source, Some(entry.index as i32), &entry.id);
                if item.is_null() {
                    return None;
                }
                if searching {
                    let search = CatalogSearch::new(item, entry.source, &entry.path, unit);
                    if !search.matches(query) || !terms.iter().all(|term| search.matches(term)) {
                        return None;
                    }
                }
                write_wide(&mut label, &entry.title);
                let mut title = Vec::new();
                if favorite {
                    title.extend("★ ".encode_utf16());
                }
                title.extend_from_slice(wide_content(&label));
                title.push(0);
                let size = (!self.tiles.get()).then(|| {
                    let text = asset_size(catalogs.plan, item, entry.source);
                    windows_units(&text).chain([0]).collect()
                });
                Some(ResultItem {
                    tag: row_tag(self.generation.get(), index)?,
                    title,
                    size,
                    selected: entry.key.as_c_str() == selected,
                })
            })
            .collect()
    }

    fn snapshot(&self, tag: i64) -> RowSnapshot {
        let entries = self.items.borrow();
        let Some(rows) = &*entries else {
            return RowSnapshot::default();
        };
        let Some(i) = row_index(tag, self.generation.get(), rows.len()) else {
            return RowSnapshot::default();
        };
        RowSnapshot(Some(rows[i].record()))
    }
}

unsafe fn catalog_results(b: *mut Browser) {
    // SAFETY: a browser callback holds this panel alive. The filling flag
    // prevents a second population during synchronous notifications.
    let Some(c) = (unsafe { (*b).catalog.clone() }) else {
        return;
    };
    if unsafe { (*b).filling } {
        return;
    }
    let Some(entries) = c.items.borrow().clone() else {
        return;
    };
    let generation = c.invalidate();
    let list = c.list;
    let mut query = [0; 512];
    // SAFETY: read into a local buffer and resolve the tree item before
    // the selection message. A tree borrow never spans a notification.
    let results = unsafe {
        (*b).filling = true;
        (*b).generation = (*b).generation.wrapping_add(1);
        KillTimer((*b).host, 1);
        KillTimer((*b).host, 3);
        (*b).pictures.pending.clear();
        GetWindowTextW((*b).search, query.as_mut_ptr(), query.len() as i32);
        (*b).query = query;
        let folder = (*b).rows_view().find_id(fixed_cstr(&(*b).filter_path));
        let handle = if folder.is_null() {
            (*b).filter_path[0] = 0;
            null_mut()
        } else {
            (*b).handle(folder.num(c"index") as i32)
        };
        SendMessageW((*b).tree, 4352 + 11, 9, handle as i64);
        if !handle.is_null() {
            SendMessageW((*b).tree, 4352 + 20, 0, handle as i64);
        }
        SendMessageW(list, 11, 0, 0);
        SendMessageW(list, 4096 + 9, 0, 0);
        read_catalogs(|data| c.results_for(&*b, data, &entries))
    };
    let mut n = 0;
    let mut chosen = None;
    for mut result in results {
        if generation != c.generation.get() {
            break;
        }
        let mut entry = tagLVITEMW {
            mask: 1 | 4 | 2,
            iItem: n,
            pszText: result.title.as_mut_ptr(),
            iImage: -1,
            lParam: result.tag,
            ..Default::default()
        };
        // SAFETY: the list copies the strings before returning. Its only
        // retained application data is a generation and a checked index.
        let index = unsafe { SendMessageW(list, 4096 + 77, 0, &raw mut entry as i64) as i32 };
        if index < 0 {
            break;
        }
        if let Some(mut size) = result.size {
            let mut column = tagLVITEMW {
                iSubItem: 1,
                pszText: size.as_mut_ptr(),
                ..Default::default()
            };
            unsafe {
                SendMessageW(list, 4096 + 116, index as u64, &raw mut column as i64);
            }
        }
        if result.selected {
            chosen = Some(index as u64);
        }
        n += 1;
    }
    // SAFETY: restore the selected item by its new list position, then
    // re-enable painting even if an insertion failed.
    unsafe {
        catalog_buttons(b, n);
        if let Some(i) = chosen.filter(|_| c.generation.get() == generation) {
            let mut state = tagLVITEMW {
                stateMask: 3,
                state: 3,
                ..Default::default()
            };
            SendMessageW(list, 4096 + 43, i, &raw mut state as i64);
            SendMessageW(list, 4096 + 19, i, 0);
        } else {
            (*b).selected[0] = 0;
        }
        (*b).filling = false;
        SendMessageW(list, 11, 1, 0);
        size_browser(b);
        InvalidateRect(list, null_mut(), 1);
        preview_selection(b);
    }
}

#[derive(Default)]
pub(crate) struct CatalogPreview(ModelPreview);

impl CatalogPreview {
    /// # Safety
    /// The catalog and object are readable for synchronous preparation.
    pub(crate) unsafe fn load_object(&mut self, item: PlanRef) {
        self.0 = unsafe { catalog_model(item, AssetSource::Object, false, false) };
    }

    /// # Safety
    /// Forward the original WM_DRAWITEM on the editor thread. The control
    /// and its drawing context are lent for the duration of this dispatch.
    pub(crate) unsafe fn draw_control(
        &mut self,
        window: DialogWindow<'_>,
        id: i32,
        lp: i64,
    ) -> bool {
        let Ok(id) = u64::try_from(id) else {
            return false;
        };
        let Some(mut info) = (unsafe { window.draw_item(id, lp) }) else {
            return false;
        };
        let frame = self.0.clone();
        if !unsafe { frame.paint(info.hDC, info.rcItem) } && window.is_live() {
            unsafe {
                FillRect(info.hDC, &mut info.rcItem, GetSysColorBrush(5));
            }
        }
        true
    }
}

fn opaque_thumbnail(mut surface: MemorySurface) -> Option<OwnedBitmap> {
    // SAFETY: the surface is now owned exclusively here. Its only drawing
    // calls are synchronous and pixels_mut flushes GDI before access.
    for color in unsafe { surface.pixels_mut()? } {
        *color |= 0xff000000;
    }
    Some(surface.finish())
}

fn reduced_thumbnail(large: &OwnedBitmap, size: i32) -> Option<OwnedBitmap> {
    if !(1..=112).contains(&size) {
        return None;
    }
    let surface = MemorySurface::dib(size, -size)?;
    let source = large.source()?;
    let mut image = tagBITMAP::default();
    // SAFETY: source retains the selected bitmap. Both private DCs and the
    // output descriptor live until the last synchronous operation finishes.
    unsafe {
        let dc = surface.dc();
        SetStretchBltMode(dc, 4);
        SetBrushOrgEx(dc, 0, 0, null_mut());
        if GetObjectW(
            large.handle(),
            size_of::<tagBITMAP>() as i32,
            (&raw mut image).cast(),
        ) == 0
            || StretchBlt(
                dc,
                0,
                0,
                size,
                size,
                source.dc(),
                0,
                0,
                image.bmWidth,
                image.bmHeight,
                13369376,
            ) == 0
        {
            return None;
        }
    }
    opaque_thumbnail(surface)
}

unsafe fn catalog_picture(item: *mut Json, source: AssetSource, size: i32) -> Option<OwnedBitmap> {
    if item.is_null() || !(1..=112).contains(&size) {
        return None;
    }
    if !matches!(source, AssetSource::Object | AssetSource::Style) {
        return unsafe { swatch_bitmap(item, size) };
    }
    let surface = MemorySurface::dib(size, -size)?;
    let mut rect = tagRECT {
        left: 0,
        top: 0,
        right: size,
        bottom: size,
    };
    // SAFETY: only the independent scene is used for drawing. The item
    // belongs to the current library during model preparation.
    unsafe {
        FillRect(surface.dc(), &raw mut rect, GetStockObject(0));
        let preview = catalog_model(
            PlanRef::from_raw(item),
            source,
            source == AssetSource::Style,
            false,
        );
        if preview.ready() {
            preview.paint(surface.dc(), rect);
        }
    }
    opaque_thumbnail(surface)
}

unsafe fn catalog_row(c: &CatalogPane, index: i32) -> RowSnapshot {
    // SAFETY: the pane owns the list. Resolve the result only after the
    // synchronous message returns and its generation can be checked.
    unsafe { list_item_tag(c.list, index) }.map_or_else(RowSnapshot::default, |tag| c.snapshot(tag))
}

unsafe fn catalog_image(b: *mut Browser, index: i32, render: bool) -> i32 {
    // SAFETY: the callback retains the browser, and the returned row and
    // cache have independent owners in case the control is rebuilt.
    let (generation, cache, snapshot) = unsafe {
        let generation = (*b).generation;
        let Some(cache) = (*b).pictures.cache.clone() else {
            return -2;
        };
        let snapshot = if let Some(pane) = (*b).catalog.clone() {
            catalog_row(&pane, index)
        } else {
            RowSnapshot::copy((*b).rows_view().at(index))
        };
        (generation, cache, snapshot)
    };
    let Some(record) = snapshot.0 else {
        return -2;
    };
    let row = record.view();
    if row.num(c"type") != f64::from(NODE_ASSET) {
        return -2;
    }
    let Some(source) = AssetSource::from_id(row.num(c"source") as i32) else {
        return -2;
    };
    let current = |panel: &Browser| {
        panel.generation == generation
            && panel
                .pictures
                .cache
                .as_ref()
                .is_some_and(|active| Rc::ptr_eq(&cache, active))
    };
    // SAFETY: resolve the item after all list queries. The key belongs to
    // the owning row snapshot and the catalog is read only in this scope.
    let (stamp, item) = unsafe {
        if !current(&*b) {
            return -2;
        }
        let mut stamp = json_stamp(0, row.field(c"id").as_ptr().cast_mut());
        let item = read_catalogs(|catalogs| catalogs.resolve(row).as_ptr().cast_mut());
        if matches!(source, AssetSource::Custom | AssetSource::User) {
            stamp = json_stamp(stamp, item);
        }
        (stamp, item)
    };
    if let Some(i) = cache.slots.borrow().lookup(stamp) {
        return i as i32;
    }
    if !render {
        let request = ThumbnailRequest {
            generation,
            row: index,
        };
        // SAFETY: queuing retains no editor or Windows pointers.
        unsafe {
            if (*b).pictures.enqueue(request) && SetTimer((*b).host, 3, 10, None) == 0 {
                (*b).pictures.pending.clear();
            }
        }
        return -2;
    }
    let side = thumbnail_px(if cache.small.is_some() {
        CATALOG_TILE
    } else {
        CATALOG_TREE
    });
    // SAFETY: the item is used to create independent drawing data. No
    // source pointers are used after rendering or a nested callback.
    let Some(large) = (unsafe { catalog_picture(item, source, side) }) else {
        return -2;
    };
    let small = cache
        .small
        .as_ref()
        .and_then(|_| reduced_thumbnail(&large, thumbnail_px(CATALOG_SMALL)));
    if !current(unsafe { &*b }) {
        return -2;
    }
    cache.insert(stamp, &large, small.as_ref()).unwrap_or(-2)
}

// TVM_GETITEMRECT takes a pointer-sized tree handle as input and writes a
// RECT in its place. A RECT by itself need not have pointer alignment.
#[repr(C)]
union TreeItemRect {
    handle: *mut c_void,
    rect: tagRECT,
}

/// # Safety
/// Supply the tree owned by this panel and a handle from that tree.
unsafe fn tree_item_rect(
    tree: *mut c_void,
    handle: *mut c_void,
    text_only: bool,
) -> Option<tagRECT> {
    if tree.is_null() || handle.is_null() {
        return None;
    }
    let mut item = TreeItemRect {
        rect: tagRECT::default(),
    };
    item.handle = handle;
    // SAFETY: the union has both the required alignment and size. Read the
    // output member only if the synchronous control query succeeded.
    unsafe {
        if SendMessageW(tree, 4352 + 4, u64::from(text_only), &raw mut item as i64) == 0 {
            return None;
        }
        Some(item.rect)
    }
}

// Render at most one visible thumbnail per timer tick.
unsafe fn catalog_load_visible(b: *mut Browser) {
    // SAFETY: this timer runs on the panel thread. Keep only handles,
    // checked positions and rectangles across control callbacks.
    unsafe {
        let pane = (*b).catalog.clone();
        let control = pane.as_ref().map_or((*b).tree, |c| c.list);
        let mut client = tagRECT::default();
        GetClientRect(control, &raw mut client);
        while let Some(request) = (*b).pictures.pending.pop_front() {
            if !(*b).visible || (*b).generation != request.generation {
                continue;
            }
            let index = request.row;
            let mut item = if let Some(c) = &pane {
                if !c.results.get() {
                    continue;
                }
                let mut rect = tagRECT::default();
                if SendMessageW(control, 4096 + 14, index as u64, &raw mut rect as i64) == 0 {
                    continue;
                }
                rect
            } else {
                let Some(rect) = tree_item_rect(control, (*b).handle(index), false) else {
                    continue;
                };
                rect
            };
            let mut clip = tagRECT::default();
            if (*b).generation != request.generation
                || IntersectRect(&raw mut clip, &raw mut client, &raw mut item) == 0
            {
                continue;
            }
            if catalog_image(b, index, true) >= 0 {
                InvalidateRect(control, &raw mut clip, 0);
            }
            break;
        }
        if (*b).pictures.pending.is_empty() {
            KillTimer((*b).host, 3);
        }
    }
}

unsafe fn catalog_mode(b: *mut Browser, tiles: bool) {
    let Some(c) = (*b).catalog.clone() else {
        return;
    };
    if (tiles as i32) == (c.tiles.get() as i32) {
        return;
    }
    c.tiles.set(tiles);
    let style: i64 = GetWindowLongPtrW(c.list, -16i32);
    SetWindowLongPtrW(
        c.list,
        -16i32,
        (style & (!3i64)) | ((if (tiles as i32) != 0 { 0 } else { 1 }) as i64),
    );
    SetWindowPos(
        c.list,
        null_mut::<c_void>(),
        0,
        0,
        0,
        0,
        ((((32 | 2) | 1) | 4) | 16) as u32,
    );
    if tiles {
        (SendMessageW(
            c.list,
            (4096 + 53) as u32,
            0u64,
            (((((((ui_px(90) as u64) & 65535u64) as u16) as u32)
                | (((((ui_px(97) as u64) & 65535u64) as u16) as u32) << 16)) as i32)
                as i64),
        ) as u32);
    }
    catalog_save_view(b);
    catalog_results(b);
}

unsafe extern "C" fn results_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    sid;
    let Some(owner) = registered_panel(data) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let b = owner.state.as_ptr();
    if msg == 522u32 && ((((wp & 65535u64) as u16) as i32) & 8) != 0 {
        catalog_mode(b, (((((wp >> 16) & 65535u64) as u16) as i16) as i32) > 0);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

#[derive(Default)]
struct TreePosition {
    first: usize,
    expanded: std::collections::HashMap<CString, bool>,
}

struct TreeRestore {
    expand: Vec<*mut c_void>,
    top: Option<*mut c_void>,
    selected: Option<*mut c_void>,
    status: Vec<u16>,
}

impl Browser {
    fn tree_restore(&self, saved: &TreePosition) -> TreeRestore {
        let rows = self.rows_view();
        let filter = self.query[0] != 0;
        let open_all = self.catalog.is_none() && (filter || self.favorites);
        let mut results = 0;
        let mut expand = Vec::new();
        let mut first_path = None;
        let mut selected = None;
        let key = fixed_cstr(&self.selected);
        for (i, row) in rows.children().enumerate() {
            let kind = row.num(c"type") as i32;
            let handle = self.handle(i as i32);
            if kind == NODE_FOLDER {
                if open_all
                    || saved
                        .expanded
                        .get(row.id())
                        .copied()
                        .unwrap_or_else(|| row.flag(c"expanded"))
                {
                    expand.push(handle)
                }
            } else {
                results += 1;
                if kind == NODE_PATH && first_path.is_none() {
                    first_path = Some(handle);
                }
            }
            if selected.is_none() && row.id() == key {
                selected = Some(handle);
            }
        }
        if selected.is_none() && self.index == P_WALK && !filter {
            selected = first_path
        }
        let top = (!filter && saved.first > 0)
            .then(|| self.handles.get(saved.first).copied())
            .flatten();
        let name = if results == 1 { "item" } else { "items" };
        let favorite = if self.favorites { "   Favorites" } else { "" };
        let limit = if rows.count() >= PANEL_ROWS as i32 {
            "   Refine search to see more"
        } else {
            ""
        };
        let status = format!("{results} {name}{favorite}{limit}")
            .encode_utf16()
            .chain([0])
            .collect();
        TreeRestore {
            expand,
            top,
            selected,
            status,
        }
    }
}

#[test]
fn tree_state_keeps_expansion_and_selection_without_borrowing_live_rows() {
    let mut b = Browser::default();
    b.index = P_WALK;
    b.start_rows();
    let handles = [1, 2, 3].map(std::ptr::without_provenance_mut::<c_void>);
    for (i, (kind, key)) in [
        (NODE_FOLDER, c"a"),
        (NODE_PATH, c"walk"),
        (NODE_FOLDER, c"b"),
    ]
    .into_iter()
    .enumerate()
    {
        b.append_row(kind, key, key).unwrap();
        b.store_handle(i, handles[i]);
    }
    let saved = TreePosition {
        first: 1,
        expanded: [(c"a".to_owned(), true)].into(),
    };
    let state = b.tree_restore(&saved);
    assert_eq!(state.expand, [handles[0]]);
    assert_eq!(state.top, Some(handles[1]));
    assert_eq!(state.selected, Some(handles[1]));
    assert_eq!(
        wide_content(&state.status),
        wide_content(wide_str!("1 item"))
    );
    b.query[0] = 32;
    let state = b.tree_restore(&saved);
    assert_eq!(state.expand, [handles[0], handles[2]]);
    assert!(state.top.is_none() && state.selected.is_none());
    b.selected = fixed_text(c"b");
    b.favorites = true;
    let state = b.tree_restore(&saved);
    b.start_rows();
    assert_eq!(state.selected, Some(handles[2]));
    assert_eq!(
        wide_content(&state.status),
        wide_content(wide_str!("1 item   Favorites"))
    );
}

// Only the owning pass may restore redraw or finish filling a panel.
// Nested callbacks can retire a panel, or replace just the tree contents.
struct TreeFill {
    tree: PanelTree,
    handle: *mut c_void,
    generation: u32,
    frozen: bool,
}

impl TreeFill {
    /// # Safety
    /// The UI thread is ready to mutate this panel. Never borrow the
    /// browser or one of its rows across a control message.
    unsafe fn begin(b: *mut Browser) -> Option<Self> {
        let tree = PanelTree::capture(b)?;
        let panel = unsafe { &mut *b };
        if panel.filling || panel.tree.is_null() || plan().is_null() {
            return None;
        }
        panel.filling = true;
        panel.generation = panel.generation.wrapping_add(1);
        panel.pictures.pending.clear();
        Some(Self {
            tree,
            handle: panel.tree,
            generation: panel.generation,
            frozen: false,
        })
    }

    fn current(&self) -> bool {
        if !self.tree.current() {
            return false;
        }
        let b = self.tree.owner.state.as_ptr();
        // SAFETY: registration pins the state for these scalar reads.
        unsafe { (*b).generation == self.generation && (*b).tree == self.handle }
    }

    fn position(&self) -> Option<TreePosition> {
        if !self.current() {
            return None;
        }
        let b = self.tree.owner.state.as_ptr();
        // SAFETY: copy only the top handle and the keys of folders. The
        // control receives no addresses into the panel or its JSON table.
        let top = unsafe { SendMessageW(self.handle, 4352 + 10, 5, 0) as *mut c_void };
        if !self.current() {
            return None;
        }
        let (first, folders) = unsafe {
            let panel = &*b;
            let first = panel.handles.iter().rposition(|&h| h == top).unwrap_or(0);
            let folders: Vec<_> = panel
                .rows_view()
                .children()
                .enumerate()
                .filter(|(_, r)| r.num(c"type") == NODE_FOLDER as f64)
                .map(|(i, r)| (panel.handle(i as i32), r.id().to_owned()))
                .collect();
            (first, folders)
        };
        let mut expanded = std::collections::HashMap::new();
        for (handle, key) in folders {
            let open = unsafe { SendMessageW(self.handle, 4352 + 39, handle as u64, 32) } & 32 != 0;
            if !self.current() {
                return None;
            }
            expanded.insert(key, open);
        }
        Some(TreePosition { first, expanded })
    }

    /// # Safety
    /// This pass owns the registered tree. The preview may close its
    /// controls and dispatch notifications while the old rows retire.
    unsafe fn clear(&mut self) -> bool {
        let b = self.tree.owner.state.as_ptr();
        let mut query = [0; 512];
        unsafe {
            GetWindowTextW((*b).search, query.as_mut_ptr(), query.len() as i32);
        }
        if !self.current() {
            return false;
        }
        unsafe { (*b).query = query };
        self.frozen = true;
        unsafe {
            SendMessageW(self.handle, 11, 0, 0);
        }
        if !self.current() {
            return false;
        }
        unsafe {
            SendMessageW(self.handle, 4352 + 1, 0, -65536);
        }
        if !self.current() {
            return false;
        }
        unsafe { free_preview(b) }
        if !self.current() {
            return false;
        }
        unsafe {
            (*b).start_rows();
            self.tree.generation = (*b).tree_generation;
        }
        true
    }

    fn redraw(&mut self) {
        if std::mem::take(&mut self.frozen) && self.current() {
            // SAFETY: only the same registered tree receives these scalar
            // requests, including if a notification interrupted filling.
            unsafe {
                SendMessageW(self.handle, 11, 1, 0);
            }
            if self.current() {
                unsafe {
                    InvalidateRect(self.handle, null_mut(), 1);
                }
            }
        }
    }

    fn restore(&mut self, mut state: TreeRestore, catalog: bool) {
        for handle in state.expand {
            if !self.current() {
                return;
            }
            // SAFETY: the row still belongs to this tree generation.
            unsafe {
                SendMessageW(self.handle, 4352 + 2, 2, handle as i64);
            }
        }
        if !catalog {
            for (which, handle) in [(5, state.top), (9, state.selected)] {
                if !self.current() {
                    return;
                }
                if let Some(handle) = handle {
                    unsafe {
                        SendMessageW(self.handle, 4352 + 11, which, handle as i64);
                    }
                }
            }
        }
        self.redraw();
        if !catalog && self.current() {
            let b = self.tree.owner.state.as_ptr();
            // SAFETY: the owned, terminated label is copied synchronously.
            unsafe {
                SetWindowTextW((*b).status, state.status.as_mut_ptr());
            }
        }
    }
}

impl Drop for TreeFill {
    fn drop(&mut self) {
        self.redraw();
        if self.current() {
            // SAFETY: release only the fill flag this pass acquired.
            unsafe {
                (*self.tree.owner.state.as_ptr()).filling = false;
            }
        }
    }
}

/// # Safety
/// The editor thread owns the browser and its child controls. Each
/// generator must end its document reads before dispatching messages.
unsafe fn populate(b: *mut Browser) {
    let Some(mut fill) = (unsafe { TreeFill::begin(b) }) else {
        return;
    };
    unsafe {
        KillTimer((*b).host, 3);
    }
    if unsafe { (*b).strip.is_some() } {
        unsafe { update_strip(b, true) }
    }
    let Some(saved) = fill.position() else { return };
    if !unsafe { fill.clear() } {
        return;
    }
    // SAFETY: these routines receive the registered panel pinned by fill.
    unsafe {
        match (*b).index {
            p if asset_panel(p) => catalog_rows(b),
            p if doc_panel(p) => project_rows(b),
            P_LAYERS => layer_rows(b),
            P_HISTORY => history_rows(b),
            P_PALETTE => palette_rows(b),
            P_PROPERTIES => property_rows(b),
            P_ESTIMATE => estimate_rows(b),
            _ => {}
        }
    }
    if !fill.current() {
        return;
    }
    let (state, catalog) = unsafe { ((*b).tree_restore(&saved), (*b).catalog.is_some()) };
    fill.restore(state, catalog);
    if !fill.current() {
        return;
    }
    let tree = PanelTree::capture(b);
    std::mem::drop(fill);
    let Some(tree) = tree else { return };
    if !tree.current() {
        return;
    }
    if catalog {
        return unsafe { catalog_results(b) };
    }
    unsafe { preview_selection(b) }
    if tree.current() && !unsafe { (*b).child_list.is_null() } {
        unsafe { size_browser(b) }
        if tree.current() && unsafe { (*b).query[0] == 0 } {
            unsafe { palette_update(b) }
        }
    }
}

unsafe fn dispatch_browser(cmd: i32) {
    if cmd > 0 {
        SendMessageW(app().main.get(), 273u32, cmd as u64, 0i64);
    }
}

unsafe fn activate_asset(r: *mut Json, place: bool) {
    let item: *mut Json = asset_of(r);
    if item.is_null() {
        return;
    }
    let source: i32 = num(r, c"source".as_ptr().cast_mut()) as i32;
    if source >= LIB_MATERIAL {
        paint_activate(item);
        return;
    }
    if !place && replaceable(source) != 0 {
        let Some(kind) = AssetSource::from_id(source) else {
            return;
        };
        if replace_selected(PlanRef::from_raw(item), kind) != 0 {
            app().action.set(fixed_text(c"Replace from library"));
            changed(true);
        }
        return;
    }
    if source == LIB_OBJECT {
        app().item.set(item);
        set_tool(PLACE);
    } else {
        let styles: *mut Json = asset_collection(LIB_STYLE);
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(styles) {
                if at(styles, i) == item {
                    dispatch_browser(STYLES + i);
                    if app().style.get() == item {
                        if app().tool_options.get().is_null() {
                            app().tool_options.set(node(OBJECT));
                        }
                        setnum(
                            app().tool_options.get(),
                            c"library".as_ptr().cast_mut(),
                            1.0f64,
                        );
                        update_ui();
                    }
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
}

unsafe fn activate(b: *mut Browser, r: *mut Json) {
    if r.is_null() || ((*b).filling as i32) != 0 {
        return;
    }
    let ref_: *mut i8 = text(r, c"ref".as_ptr().cast_mut());
    'cases1: {
        match num(r, c"type".as_ptr().cast_mut()) as i32 {
            NODE_FOLDER => {
                (SendMessageW((*b).tree, (4352 + 2) as u32, 3u64, handle_of(b, r) as i64) as i32);
            }
            NODE_COMMAND => {
                if (*b).index == P_PROPERTIES
                    && app().tool.get() == PLACE
                    && app().sel.get().is_null()
                    && (num(r, c"command".as_ptr().cast_mut()) as i32) == ROTATE_ITEM
                {
                    rotate_placement(false);
                    break 'cases1;
                }
                if (*text(r, c"section".as_ptr().cast_mut())) != 0 {
                    let mut section: [i8; 64] = [0; 64];
                    snprintf(
                        &raw mut section as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"%s".as_ptr().cast_mut(),
                        text(r, c"section".as_ptr().cast_mut()),
                    );
                    default_editor(&raw mut section as *mut i8);
                    break 'cases1;
                }
                dispatch_browser(
                    (if !(*b).child_list.is_null() {
                        toolbar_child_info(
                            text(r, c"childKey".as_ptr().cast_mut()),
                            null_mut::<u16>(),
                            false,
                            null_mut::<bool>(),
                        )
                    } else {
                        (num(r, c"command".as_ptr().cast_mut()) as i32)
                    }),
                );
            }
            NODE_FLOOR => {
                show_project_floor(CStr::from_ptr(ref_));
            }
            NODE_ASSET => {
                activate_asset(r, false);
            }
            NODE_CAMERA => {
                let cam: *mut Json = find_id(get(plan(), c"cameras".as_ptr().cast_mut()), ref_);
                if !cam.is_null() && !open_camera(cam) {
                    notice(wide_ptr!("This camera's position is invalid."));
                }
                break 'cases1;
            }
            NODE_PATH => {
                let path: *mut Json = find_id(get(plan(), c"walkPaths".as_ptr().cast_mut()), ref_);
                if !path.is_null() {
                    select_one(path);
                    if (*b).index == P_WALK {
                        walk_play(path, false, 1.0f64);
                    } else {
                        panel_reveal(P_WALK, id(r));
                    }
                }
                break 'cases1;
            }
            NODE_LAYER => {
                let dim: bool = app().view.get() != PLAN_VIEW;
                let key: *mut i8 = id(r);
                let value: bool = !visible(plan(), key, dim);
                setbool(visibility(plan(), dim), key, value);
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"Change layer visibility".as_ptr().cast_mut(),
                );
                changed(true);
                break 'cases1;
            }
            NODE_STEP => {
                let step = PlanRef::from_raw(r);
                let position = step.number(c"step", -1.);
                if let Some(history) = (*b).history {
                    if position.fract() == 0. && (0.0..=f64::from(history.last)).contains(&position)
                    {
                        go_to_history(history, position as i32);
                    }
                }
                break 'cases1;
            }
            NODE_SHEET => {
                show_layout_page(ref_);
            }
            NODE_SCHEDULE => {
                open_schedule_key(ref_);
            }
            NODE_LIST => {
                show_materials_list(ref_);
            }
            NODE_LAYER_SET => {
                let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(sets) {
                        if (i < 1000
                            && (is(at(sets, i), c"id".as_ptr().cast_mut(), ref_) as i32) != 0)
                        {
                            show_view(PLAN_VIEW);
                            dispatch_browser(LAYER_SETS + i);
                            break 'cycle3;
                        }
                        i += 1;
                    }
                }
                break 'cases1;
            }
            NODE_COST => {
                cost_action(r);
            }
            NODE_FIELD => {
                if let Some(ui) = PropertyControls::capture(b, false) {
                    let choice = (*b).input_for(PlanRef::from_raw(r)) == ui.combo;
                    ui.focus(choice);
                }
            }
            NODE_INFO => {
                if (*b).index == P_ESTIMATE {
                    cost_action(r);
                } else if (*b).index == P_PROPERTIES {
                    if (*(&raw mut (*b).defaults_key as *mut i8)) != 0 {
                        let mut section: [i8; 64] = [0; 64];
                        snprintf(
                            &raw mut section as *mut i8,
                            size_of::<[i8; 64]>(),
                            c"%s".as_ptr().cast_mut(),
                            &raw mut (*b).defaults_key as *mut i8,
                        );
                        default_editor(&raw mut section as *mut i8);
                    } else {
                        dispatch_browser(if !app().sel.get().is_null() {
                            SPEC
                        } else {
                            (if (*b).placement != 0 {
                                (*b).placement
                            } else {
                                (if app().tool.get() == PLACE {
                                    LIBRARY_PANEL
                                } else {
                                    FLOOR_SPEC
                                })
                            })
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

const SHOW_EMPTY: i32 = 0;
const SHOW_MODEL: i32 = 1;
const SHOW_TEXTURE: i32 = 2;
const SHOW_VIEW: i32 = 3;
const SHOW_PAGE: i32 = 4;
const SHOW_ROUTE: i32 = 5;
fn preview_details(row: PlanRef, rooms: Option<(usize, bool)>) -> CString {
    let hint = row.text(c"hint");
    let extra = rooms.map(|(count, limited)| {
        CString::new(format!(
            "\r\nRooms  {count}{}",
            if limited { "+" } else { "" }
        ))
        .unwrap_or_default()
    });
    bounded_label(
        &[
            row.text(c"label"),
            if hint.is_empty() { c"" } else { c"\r\n" },
            hint,
            extra.as_deref().unwrap_or(c""),
        ],
        2047,
    )
}

fn asset_details(
    plan: PlanRef,
    row: PlanRef,
    item: PlanRef,
    source: AssetSource,
    catalog: bool,
    replace: bool,
) -> CString {
    if catalog {
        return catalog_result_details(plan, row, item, replace);
    }
    let name = asset_name(item, source as i32);
    if source.replacement_group().is_some() {
        bounded_label(
            &[
                name,
                c"\r\n",
                &asset_size(plan, item, source),
                if replace {
                    c"    Replace selection"
                } else {
                    c""
                },
            ],
            2047,
        )
    } else {
        bounded_label(
            &[
                name,
                c"   ",
                item.text(c"color"),
                c"\r\n",
                row.text(c"path"),
            ],
            2047,
        )
    }
}

/// # Safety
/// The callback runs on the registered panel's thread. Pin its owner and
/// copy the list row before notifying controls. After every call that can
/// change the selection, let the newest request finish the update.
unsafe fn preview_selection(b: *mut Browser) {
    let Some(update) = PreviewUpdate::begin(b) else {
        return;
    };
    if (*b).filling {
        return;
    }
    let selected = current_row(b);
    if !update.current() {
        return;
    }
    let mut row = selected.view();
    let catalog = (*b).catalog.is_some();
    if catalog {
        let count = SendMessageW((*b).catalog_list(), 4096 + 4, 0, 0) as i32;
        if !update.current() {
            return;
        }
        catalog_buttons(b, count);
        if !update.current() {
            return;
        }
        if row.num(c"type") != f64::from(NODE_ASSET) {
            row = PlanRef::empty();
        }
    }
    let kind = if !row.is_null() {
        (*b).selected = fixed_text(row.id());
        row.num(c"type") as i32
    } else {
        -1
    };
    if (*b).index != P_PROPERTIES || !(*b).show_preview {
        update.clear();
        if !update.current() {
            return;
        }
    }
    let rooms = if kind == NODE_FLOOR && (*b).show_details {
        let level = row.text(c"ref");
        let drawing = PlanRef::from_raw(plan());
        if drawing.field(c"levels").at(app().level.get()).id() == level {
            let graph = app().faces.get();
            Some((graph.n.max(0) as usize, graph.limited))
        } else {
            let graph = DetectedFaces::new(drawing, level);
            Some((graph.rooms().len(), graph.limited()))
        }
    } else {
        None
    };
    let mut detail = preview_details(row, rooms);
    EnableWindow((*b).use_, i32::from(!row.is_null()));
    if !update.current() {
        return;
    }
    SetWindowTextW(
        (*b).use_,
        match kind {
            NODE_FOLDER => wide_ptr!("Expand"),
            NODE_ASSET => wide_ptr!("Place"),
            NODE_LAYER => wide_ptr!("Toggle"),
            NODE_STEP => wide_ptr!("Go to Step"),
            NODE_FIELD => wide_ptr!("Apply"),
            _ => wide_ptr!("Open"),
        },
    );
    if !update.current() {
        return;
    }
    if asset_panel((*b).index) {
        let favorite = member(fav_items(), row.id().as_ptr().cast_mut());
        SetWindowTextW(
            (*b).favorite,
            if favorite {
                wide_ptr!("★")
            } else {
                wide_ptr!("☆")
            },
        );
        if !update.current() {
            return;
        }
        EnableWindow((*b).favorite, i32::from(kind == NODE_ASSET));
        if !update.current() {
            return;
        }
    }

    if kind == NODE_ASSET {
        let Some(source) = AssetSource::from_id(row.num(c"source") as i32) else {
            return;
        };
        let material = source.replacement_group().is_none();
        let replace = !material && replaceable(source as i32) != 0;
        if material || replace {
            SetWindowTextW(
                (*b).use_,
                if material {
                    wide_ptr!("Paint")
                } else {
                    wide_ptr!("Replace")
                },
            );
            if !update.current() {
                return;
            }
        }
        // The row is a snapshot. Resolve its source again after the
        // control messages and keep the definition through preparation.
        let asset = read_catalogs(|data| data.resolve(row).duplicate());
        let item = asset.as_ref().map_or(PlanRef::empty(), json::Owned::view);
        detail = asset_details(
            PlanRef::from_raw(plan()),
            row,
            item,
            source,
            catalog,
            replace,
        );
        if !item.is_null() && (*b).show_preview {
            if material {
                let root = if source == AssetSource::User {
                    app().catalog.get()
                } else {
                    plan()
                };
                let sample = Rc::new(BrowserMaterial::prepare(
                    root,
                    item.as_ptr().cast_mut(),
                    192,
                ));
                if !update.current() {
                    return;
                }
                (*b).map = Some(sample);
                (*b).preview_mode = SHOW_TEXTURE;
            } else {
                let model = catalog_model(item, source, false, false);
                if !update.current() {
                    return;
                }
                if model.ready() {
                    (*b).preview_mode = SHOW_MODEL;
                }
                (*b).model = model;
            }
        }
    } else if (*b).index == P_PROPERTIES
        && (*b).show_preview
        && (!app().sel.get().is_null()
            || (app().tool.get() == PLACE && !app().item.get().is_null())
            || (opening_tool() && !app().style.get().is_null()))
    {
        if !(*b).model.ready() {
            let model = if !app().sel.get().is_null() {
                let Some(trial) = PlanRef::from_raw(plan()).duplicate() else {
                    return;
                };
                ModelPreview::selected(trial, SpecPreview::default())
            } else {
                let (source, key) = if app().tool.get() == PLACE {
                    (AssetSource::Object, app().item.get())
                } else {
                    (AssetSource::Style, app().style.get())
                };
                let item =
                    read_catalogs(|data| data.collection(source).resolve_child(key).duplicate());
                let Some(item) = item else {
                    return;
                };
                catalog_model(item.view(), source, false, true)
            };
            if !update.current() {
                return;
            }
            (*b).model = model;
        }
        if (*b).model.ready() {
            (*b).preview_mode = SHOW_MODEL;
        }
    } else if (*b).show_preview {
        match kind {
            NODE_CAMERA => (*b).preview_mode = SHOW_VIEW,
            NODE_FLOOR | NODE_SHEET | NODE_LAYER_SET => (*b).preview_mode = SHOW_PAGE,
            NODE_PATH => {
                let walk = PlanRef::from_raw(plan())
                    .field(c"walkPaths")
                    .find_id(row.text(c"ref"));
                let shown = show_route(b, walk.as_ptr().cast_mut());
                if !update.current() {
                    return;
                }
                if shown {
                    (*b).preview_mode = SHOW_ROUTE;
                }
            }
            _ => {}
        }
    }
    if panel_route(b).is_none() {
        let mut label = [0u16; 2048];
        write_wide(&mut label, &detail);
        SetWindowTextW((*b).info, label.as_mut_ptr());
        if !update.current() {
            return;
        }
    }
    if !(*b).value.is_null() {
        property_load(b, row);
        if !update.current() {
            return;
        }
    }
    if !(*b).slider.is_null() || !(*b).value.is_null() {
        size_browser(b);
        if !update.current() {
            return;
        }
    }
    if !(*b).preview.is_null() {
        InvalidateRect((*b).preview, null_mut(), 0);
    }
}

unsafe fn draw_page_thumb(dc: *mut c_void, r: tagRECT, row: *mut Json) -> bool {
    let type_: i32 = num(row, c"type".as_ptr().cast_mut()) as i32;
    let mut page: *mut Json = null_mut::<Json>();
    let mut layout: *mut Json = null_mut::<Json>();
    if type_ == NODE_SHEET {
        layout = get(plan(), c"layout".as_ptr().cast_mut());
        page = find_id(
            get(layout, c"sheets".as_ptr().cast_mut()),
            text(row, c"ref".as_ptr().cast_mut()),
        );
    } else {
        let setup: *mut Json = drawing_setup(plan());
        setstr(
            setup,
            if type_ == NODE_FLOOR {
                c"levelId".as_ptr().cast_mut()
            } else {
                c"layerSetId".as_ptr().cast_mut()
            },
            text(row, c"ref".as_ptr().cast_mut()),
        );
        layout = quick_page(plan(), setup, true);
        drop(setup);
        page = at(get(layout, c"sheets".as_ptr().cast_mut()), 0);
    }
    if !page.is_null() {
        let frame0: PaperFrame = sheet_frame(layout, page);
        let factor: f64 = fmin(
            ((r.right - r.left) as f64) / frame0.w,
            ((r.bottom - r.top) as f64) / frame0.h,
        );
        let w: i32 = round(frame0.w * factor) as i32;
        let h: i32 = round(frame0.h * factor) as i32;
        let x: i32 = ((r.left + r.right) - w) / 2;
        let y: i32 = ((r.top + r.bottom) - h) / 2;
        draw_layout_page(
            dc,
            layout,
            page,
            tagRECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
        );
    }
    if type_ != NODE_SHEET {
        drop(layout);
    }
    return (page != (null_mut::<c_void>() as *mut Json));
}

unsafe fn draw_browser_preview(b: *mut Browser, dc: *mut c_void, mut r: tagRECT) {
    let Some(mut saved) = SavedDc::save(dc) else {
        return;
    };
    saved.fill(r, ui_colors().field);
    let selected_row = current_row(b);
    let row = selected_row.raw();
    let mut painted: bool = false;
    if !(*b).filling && r.positive_extent().is_some_and(|(w, h)| w > 5 && h > 5) {
        'cases1: {
            match (*b).preview_mode {
                SHOW_MODEL => {
                    let frame = (*b).model.clone();
                    painted = frame.paint(dc, r);
                }
                SHOW_TEXTURE => {
                    if let Some(material) = (*b).map.clone() {
                        painted = material.paint(&mut saved, r);
                    }
                }
                SHOW_VIEW => {
                    let camera = PlanRef::from_raw(plan())
                        .field(c"cameras")
                        .find_id(selected_row.view().text(c"ref"));
                    painted = !camera.is_null() && paint_camera(dc, r, camera);
                }
                SHOW_PAGE => {
                    painted = draw_page_thumb(dc, r, row);
                }
                SHOW_ROUTE => {
                    if let Some(frame) = panel_route(b).and_then(|p| p.frame()) {
                        painted = paint_camera(dc, r, frame.view());
                    }
                }
                _ => {}
            }
        }
    }
    if !painted {
        SetBkMode(dc, 1);
        SetTextColor(dc, ui_colors().muted);
        SelectObject(dc, app().font.get());
        DrawTextW(
            dc,
            if (*b).preview_mode != 0 {
                wide_ptr!("Preview unavailable")
            } else {
                wide_ptr!("Preview")
            },
            -1i32,
            &raw mut r,
            (((1 | 4) | 32) | 32768) as u32,
        );
    }
}

unsafe extern "C" fn preview_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    sid;
    let Some(owner) = registered_panel(data) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let b = owner.state.as_ptr();
    let q: tagPOINT = tagPOINT {
        x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
        y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
    };
    if msg == 20u32 {
        return 1i64;
    }
    if msg == 515u32 {
        if (*b).preview_mode == SHOW_MODEL {
            (*b).model.reset();
            InvalidateRect(h, null_mut::<tagRECT>(), 0);
        } else {
            PostMessageW((*b).host, (32768 + 67) as u32, (*b).generation as u64, 0i64);
        }
        return 0i64;
    }
    if (*b).preview_mode == SHOW_MODEL {
        if msg == 513u32 {
            (*b).tracking = true;
            (*b).previous = q;
            SetCapture(h);
            return 0i64;
        }
        if msg == 512u32 && ((*b).tracking as i32) != 0 && GetCapture() == h {
            (*b).model.view.yaw -= ((q.x - (*b).previous.x) as f64) * 0.014f64;
            (*b).model.view.pitch = clamp(
                (*b).model.view.pitch + ((q.y - (*b).previous.y) as f64) * 0.014f64,
                -1.5f64,
                1.5f64,
            );
            (*b).previous = q;
            InvalidateRect(h, null_mut::<tagRECT>(), 0);
            return 0i64;
        }
        if msg == 522u32 {
            (*b).model.view.scale = clamp(
                (*b).model.view.scale
                    * pow(
                        1.15f64,
                        ((((((wp >> 16) & 65535u64) as u16) as i16) as i32) as f64) / 120.0f64,
                    ),
                0.1f64,
                20.0f64,
            );
            InvalidateRect(h, null_mut::<tagRECT>(), 0);
            return 0i64;
        }
    }
    if msg == 514u32 || msg == 533u32 || msg == 31u32 {
        (*b).tracking = false;
        if GetCapture() == h {
            ReleaseCapture();
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

const PB_RENAME: i32 = 33;
const PB_DELETE: i32 = 34;
const PB_FIND: i32 = 35;
const PB_CLOSE: i32 = 36;
impl Catalogs<'_> {
    fn project_can_delete(self, row: PlanRef<'_>) -> bool {
        let key = row.text(c"ref");
        match row.num(c"type") as i32 {
            NODE_CAMERA => {
                let camera = self.plan.field(c"cameras").find_id(key);
                !camera.is_null() && !group_locked(self.library, self.plan, c"cameras", camera)
            }
            NODE_LAYER_SET => self.plan.field(c"layerSets").count() > 1,
            NODE_FLOOR => {
                let levels = self.plan.field(c"levels");
                levels
                    .id_index(key)
                    .is_some_and(|i| removable_level(levels, i))
            }
            NODE_SHEET => !self.plan.property(c"layout.sheets").find_id(key).is_null(),
            _ => false,
        }
    }

    fn editable_camera(self, target: DrawingRow) -> Option<i32> {
        let index = target.locate(self.plan)?;
        let camera = self.plan.field(c"cameras").at(index);
        (!group_locked(self.library, self.plan, c"cameras", camera)).then_some(index)
    }

    fn camera_target(self, key: &CStr) -> Option<(DrawingRow, CString)> {
        let camera = self.plan.field(c"cameras").find_id(key);
        let target = DrawingRow::capture(self.plan, c"cameras", camera.as_ptr().cast_mut())?;
        self.editable_camera(target)?;
        Some((target, camera.text(c"name").to_owned()))
    }
}

fn project_options(m: &ToolMenu, row: PlanRef<'_>, data: Catalogs<'_>, lens: PlanRef<'_>) {
    let kind = row.num(c"type") as i32;
    let ws = row.num(c"command") as i32;
    let key = row.text(c"ref");
    let camera = kind == NODE_CAMERA;
    let saved = kind == NODE_LAYER_SET;
    let floor = kind == NODE_FLOOR;
    let close = matches!(kind, NODE_SHEET | NODE_LIST)
        || (kind == NODE_COMMAND && matches!(ws, SHEETS | ESTIMATE));
    let editable = !camera || data.project_can_delete(row);
    if camera {
        m.command(5, wide_str!("Edit View..."), editable);
    }
    if close || camera {
        let open = if camera {
            saved_camera_index(key, lens) > 0
        } else {
            !workspace_find(if kind == NODE_LIST || ws == ESTIMATE {
                ESTIMATE
            } else {
                SHEETS
            })
            .is_null()
        };
        m.command(PB_CLOSE, wide_str!("Close View"), open);
    }
    if camera || saved || floor || kind == NODE_SHEET {
        m.separator();
        if camera || saved {
            m.command(PB_RENAME, wide_str!("Rename..."), editable);
        }
        if floor {
            m.command(5, wide_str!("Floor Defaults..."), true);
        }
        m.command(
            PB_DELETE,
            if floor {
                wide_str!("Delete Floor")
            } else {
                wide_str!("Delete")
            },
            data.project_can_delete(row),
        );
        if camera {
            m.command(PB_FIND, wide_str!("Find in Plan"), editable);
        }
        m.separator();
    }
}

/// # Safety
/// Called on the editor thread. Each view, floor or tool change may
/// dispatch messages. Resolve the camera again from the current drawing.
unsafe fn find_camera_in_plan(target: DrawingRow) {
    unsafe { show_view(PLAN_VIEW) }
    let target = target.on_floor(app().level.get());
    if app().view.get() != PLAN_VIEW
        || unsafe { read_catalogs(|data| data.editable_camera(target)) }.is_none()
    {
        return;
    }
    unsafe { set_tool(SELECT_TOOL) }
    let Some(level) = (unsafe {
        read_catalogs(|data| {
            let index = data.editable_camera(target)?;
            let camera = data.plan.field(c"cameras").at(index);
            Some(
                data.plan
                    .field(c"levels")
                    .id_index(camera.text(c"levelId"))
                    .unwrap_or(app().level.get()),
            )
        })
    }) else {
        return;
    };
    if level != app().level.get() {
        unsafe { change_floor(level) }
    }
    if app().tool.get() != SELECT_TOOL || app().view.get() != PLAN_VIEW {
        return;
    }
    let Some(camera) = (unsafe {
        read_catalogs(|data| {
            let index = data.editable_camera(target.on_floor(level))?;
            Some(data.plan.field(c"cameras").at(index).as_ptr().cast_mut())
        })
    }) else {
        return;
    };
    // SAFETY: the identity has just been resolved without dispatch.
    unsafe {
        select_one(camera);
        update_ui();
        redraw()
    }
}

/// # Safety
/// A browser command owns the editor thread. Only the copied name and
/// opaque identities survive a prompt. A replaced or newly locked target
/// never receives changes intended for the original camera.
unsafe fn camera_action(key: &CStr, cmd: i32) {
    let Some((target, name)) = (unsafe { read_catalogs(|data| data.camera_target(key)) }) else {
        return;
    };
    let view = ViewMark::capture();
    if cmd == PB_FIND {
        return unsafe { find_camera_in_plan(target) };
    }
    let replacement = match cmd {
        PB_RENAME => {
            let mut draft = json::Owned::empty_object();
            draft.edit().set_text(c"name", &name);
            let mut fields = InspectorFields::default();
            fields.add(wide_str!("View"), c"name", wide_str!("View name"), LABEL);
            if !unsafe { fields.edit(wide_str!("Rename View"), &mut draft) } {
                return;
            }
            let updated = draft.view().text(c"name");
            if updated.is_empty() || updated == name.as_c_str() {
                return;
            }
            Some(updated.to_owned())
        }
        PB_DELETE => {
            let mut label = [0; 320];
            write_wide(&mut label, &name);
            let mut question = utf16::<512>("Delete the saved view \"");
            let pos = wide_content(&question).len();
            if !write_units(&mut question[pos..], &label) || !append_wide(&mut question, "\"?") {
                return;
            }
            let answer = unsafe {
                native_prompt(
                    app().main.get(),
                    question.as_mut_ptr(),
                    wide_ptr!("Delete View"),
                    4 | 32 | 256,
                )
            };
            if answer != 6 {
                return;
            }
            None
        }
        _ => return,
    };
    if !view.current() {
        return;
    }
    let Some(index) = (unsafe { read_catalogs(|data| data.editable_camera(target)) }) else {
        return;
    };
    // SAFETY: these local edits do not send messages. Finish them before
    // notifying other controls or looking up the saved tab again.
    let Some(document) = DrawingMark::capture() else {
        return;
    };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let closing = if let Some(new_name) = replacement {
        drawing
            .field(c"cameras")
            .at(index)
            .set_text(c"name", &new_name);
        app().action.set(fixed_text(c"Rename saved camera"));
        None
    } else {
        let camera = drawing
            .view()
            .field(c"cameras")
            .at(index)
            .as_ptr()
            .cast_mut();
        if selected(camera) {
            unsafe { toggle_selection(camera) };
        }
        if !erase_row(PlanRef::empty(), &mut drawing, c"cameras", index) {
            return;
        }
        app().action.set(fixed_text(c"Delete saved camera"));
        unsafe { SavedCameraTab::capture(key, PlanRef::from_raw(app().lens.get())) }
    };
    unsafe { changed(true) }
    if let Some(tab) = closing {
        if document.same_drawing()
            && unsafe { PlanRef::from_raw(plan()) }
                .field(c"cameras")
                .find_id(key)
                .is_null()
        {
            unsafe { tab.close(key) }
        }
    }
}

/// # Safety
/// The browser registration pins the panel during dispatch. The row
/// snapshot is owned independently of the tree and its replacements.
unsafe fn project_action(b: *mut Browser, snapshot: &RowSnapshot, cmd: i32) {
    let row = snapshot.view();
    if row.is_null()
        || (cmd == PB_DELETE && !unsafe { read_catalogs(|data| data.project_can_delete(row)) })
    {
        return;
    }
    let kind = row.num(c"type") as i32;
    let key = row.text(c"ref");
    if cmd == PB_CLOSE {
        if kind == NODE_CAMERA {
            if let Some(tab) =
                SavedCameraTab::capture(key, unsafe { PlanRef::from_raw(app().lens.get()) })
            {
                unsafe { tab.close(key) }
            }
        } else {
            let kind = if kind == NODE_LIST || row.num(c"command") == ESTIMATE as f64 {
                ESTIMATE
            } else {
                SHEETS
            };
            unsafe { workspace_close(workspace_find(kind)) }
        }
    } else if kind == NODE_LAYER_SET && matches!(cmd, PB_RENAME | PB_DELETE) {
        unsafe { edit_saved_plan_view(key.as_ptr().cast_mut(), cmd == PB_DELETE) }
    } else if kind == NODE_FLOOR && cmd == PB_DELETE {
        if !unsafe { (*b).filling } && unsafe { show_project_floor(key) } {
            unsafe { dispatch_browser(REMOVE_LEVEL) }
        }
    } else if kind == NODE_SHEET && cmd == PB_DELETE {
        if unsafe { show_layout_page(key.as_ptr().cast_mut()) } {
            unsafe { dispatch_browser(LY_DELETE) }
        }
    } else if kind == NODE_CAMERA {
        unsafe { camera_action(key, cmd) }
    }
}

/// # Safety
/// The editor may change views. Recheck the current floor's ID after
/// switching, including when the new view moved to another floor.
unsafe fn show_project_floor(key: &CStr) -> bool {
    let Some(target) = (unsafe {
        read_catalogs(|data| {
            let level = data.plan.field(c"levels").find_id(key);
            DrawingRow::capture(data.plan, c"levels", level.as_ptr().cast_mut())
        })
    }) else {
        return false;
    };
    unsafe { show_view(PLAN_VIEW) }
    let Some(index) = target
        .on_floor(app().level.get())
        .locate(unsafe { PlanRef::from_raw(plan()) })
    else {
        return false;
    };
    if app().view.get() != PLAN_VIEW {
        return false;
    }
    unsafe { change_floor(index) }
    app().view.get() == PLAN_VIEW
        && target
            .on_floor(index)
            .locate(unsafe { PlanRef::from_raw(plan()) })
            == Some(index)
}

const OBJECT_CREDITS: i32 = 37;
fn object_credits(library: PlanRef<'_>, item: PlanRef<'_>) -> Option<[u16; 2048]> {
    let pack = item.text(c"collection");
    let url = item.text(c"origin");
    let source = library.field(c"collections").field(pack);
    if source.is_null() {
        return None;
    }
    let info=bounded_label(&[item.text(c"name"),c"\n",item.text(c"original"),c" by ",item.text(c"creator"),
        if url.is_empty(){c""}else{c"\n"},url,c"\n\nSweet Home 3D / ",pack,c" 1.9.3\n",
        source.text(c"credit"),c"\n",source.text(c"url"),c"\n",source.text(c"license"),c"\n\n",
        source.text(c"terms"),c"\n\nOpen Architect contributors adapted the geometry, finishes and plan symbol. The model keeps its original license."],2047);
    let mut message = [0; 2048];
    write_wide(&mut message, &info);
    Some(message)
}

#[test]
fn object_credits_keep_original_source_license_and_attribution() {
    let lib=json::Owned::from_bytes(br#"{"collections":{"Example":{"credit":"credit","url":"url","license":"license","terms":"terms"}}}"#).unwrap();
    let mut item = json::Owned::from_bytes(
        br#"{"collection":"Example","name":"Label","original":"Original","creator":"Person"}"#,
    )
    .unwrap();
    for origin in [c"", c"source"] {
        item.edit().set_text(c"origin", origin);
        let message = object_credits(lib.view(), item.view()).unwrap();
        let extra = if origin.is_empty() { "" } else { "\nsource" };
        assert_eq!(String::from_utf16(wide_content(&message)).unwrap(),
        format!("Label\nOriginal by Person{extra}\n\nSweet Home 3D / Example 1.9.3\ncredit\nurl\nlicense\n\nterms\n\nOpen Architect contributors adapted the geometry, finishes and plan symbol. The model keeps its original license."));
    }
    assert!(object_credits(PlanRef::empty(), item.view()).is_none());
}

fn browser_item_commands(
    m: &ToolMenu,
    index: i32,
    row: PlanRef<'_>,
    data: Catalogs<'_>,
    lens: PlanRef<'_>,
) {
    let kind = row.num(c"type") as i32;
    let source = row.num(c"source") as i32;
    let project = doc_panel(index) || kind == NODE_LAYER_SET;
    let replacing = kind == NODE_ASSET && can_replace(data.plan, source) > 0;
    let label: &[u16] = match kind {
        NODE_ASSET if source >= LIB_MATERIAL => wide_str!("Paint With This Material"),
        NODE_ASSET if replacing => wide_str!("Replace Selected With This"),
        NODE_ASSET => wide_str!("Place in Plan"),
        NODE_LAYER => wide_str!("Toggle Visibility"),
        NODE_FOLDER => wide_str!("Expand or Collapse"),
        NODE_SHEET => wide_str!("Show Page"),
        _ if project && kind != NODE_PATH => wide_str!("Open View"),
        _ => wide_str!("Open"),
    };
    m.command(1, label, true);
    if project {
        project_options(m, row, data, lens)
    }
    if kind == NODE_ASSET {
        if replacing {
            m.command(2, wide_str!("Place a New Object"), true)
        }
        m.command(
            3,
            if includes_key(data.favorites, row.id()) {
                wide_str!("Remove from Favorites")
            } else {
                wide_str!("Add to Favorites")
            },
            true,
        );
        m.command(4, wide_str!("Show in Folder"), true);
        if source == LIB_OBJECT && data.resolve(row).has(c"collection") {
            m.command(OBJECT_CREDITS, wide_str!("Object Credits..."), true)
        }
        if source >= LIB_MATERIAL
            && !data
                .collection(AssetSource::User)
                .find_id(row.text(c"ref"))
                .is_null()
        {
            m.command(31, wide_str!("Open Object..."), true);
            m.command(32, wide_str!("Delete from User Catalog..."), true);
        }
    }
    if kind == NODE_FOLDER && asset_panel(index) {
        m.command(4, wide_str!("Search This Folder"), true)
    }
    if matches!(kind, NODE_PATH | NODE_LAYER) {
        m.command(5, wide_str!("Properties..."), true)
    }
    if kind == NODE_LAYER {
        let key = row.id();
        let locked = !key.is_empty() && data.plan.field(c"layerLocks").flag(key);
        m.checked_command(
            18,
            wide_str!("Display in Plan"),
            true,
            layer_visible(data.plan, key, false),
        );
        m.checked_command(
            19,
            wide_str!("Display in 3D"),
            true,
            layer_visible(data.plan, key, true),
        );
        m.checked_command(20, wide_str!("Lock Layer"), true, locked);
        m.command(21, wide_str!("Find Objects on This Layer"), !locked);
        if selection_count() != 0 {
            m.command(6, wide_str!("Move Selection to This Layer"), true);
        }
    }
    m.command(7, wide_str!("Copy Item Name"), true);
    m.separator();
}

fn palette_commands(m: &ToolMenu, p: Palette<'_>) {
    let context = PaletteContext::current();
    let current = p.current(context);
    m.command(FIT_TOOLS, wide_str!("Fit Palette"), true);
    m.checked_command(GRID_TOOLS, wide_str!("Grid View"), true, p.grid());
    m.checked_command(LIST_TOOLS, wide_str!("List View"), true, !p.grid());
    m.checked_command(
        KEEP_TOOLS,
        wide_str!("Maintain Width"),
        true,
        p.prefs.field(c"toolPalette").option(c"keepWidth", true),
    );
    m.command(
        DEFAULT_TOOLS,
        wide_str!("Default Settings..."),
        !current.is_null(),
    );
    m.separator();
    if let Some(families) = ToolMenu::new() {
        for (i, family) in p.families().children().enumerate() {
            if family.is(c"family", c"family.layoutPage") {
                continue;
            }
            let Some(id) = i32::try_from(i).ok().and_then(|n| n.checked_add(100)) else {
                break;
            };
            let mut label = [0; 256];
            write_wide(&mut label, family.text(c"label"));
            families.checked_command(id, &label, true, current.same_node(family));
        }
        m.checked_submenu(
            families,
            wide_str!("Tool Family"),
            context == PaletteContext::Drawing,
            false,
        );
    }
    m.separator();
}

impl Browser {
    fn display_commands(&self, m: &ToolMenu, palette: Palette<'_>) {
        if asset_panel(self.index) {
            m.checked_command(10, wide_str!("Favorites Only"), true, self.favorites);
            m.checked_command(11, wide_str!("Include Subfolders"), true, self.deep);
            m.command(12, wide_str!("Show All Folders"), true);
            if let Some(c) = &self.catalog {
                m.checked_command(26, wide_str!("Show Folders"), true, c.folders.get());
                m.checked_command(27, wide_str!("Show Filter Results"), true, c.results.get());
                m.checked_command(28, wide_str!("List Mode"), true, !c.tiles.get());
                m.checked_command(29, wide_str!("Tile Mode"), true, c.tiles.get());
                m.command(30, wide_str!("Plant Chooser..."), true);
            }
            m.separator();
        }
        if self.index == P_PALETTE {
            palette_commands(m, palette)
        }
        if self.index == P_LAYERS {
            m.checked_command(
                22,
                wide_str!("Only Layers in Use"),
                true,
                palette.prefs.flag(c"layersUsedOnly"),
            );
            m.checked_command(
                23,
                wide_str!("Follow Selection"),
                true,
                palette.prefs.flag(c"layersSelectedOnly"),
            );
            m.command(24, wide_str!("Manage Layer Sets..."), true);
            if !self.layer_grid.is_null() {
                m.command(25, wide_str!("Show Layer Table"), true);
            }
            m.separator();
        }
        if has_preview(self.index) {
            m.checked_command(13, wide_str!("Show Preview"), true, self.show_preview);
        }
        m.checked_command(14, wide_str!("Show Details"), true, self.show_details);
        if self.child_list.is_null() || self.query[0] != 0 {
            m.command(15, wide_str!("Expand All"), true);
            m.command(16, wide_str!("Collapse All"), true);
        }
        m.command(17, wide_str!("Refresh"), true);
    }
}

/// A new result list can be installed without rebuilding the folder tree.
struct BrowserPopup {
    tree: PanelTree,
    generation: u32,
    catalog: Option<(Rc<CatalogPane>, u32)>,
    target: PropertyMark,
}

impl BrowserPopup {
    /// # Safety
    /// The registered editor and panel are live on the UI thread. No
    /// tree rows, catalog items or editor views escape the snapshot.
    unsafe fn capture(b: *mut Browser) -> Option<Self> {
        let tree = PanelTree::capture(b)?;
        let owner = unsafe { &*tree.owner.state.as_ptr() };
        let generation = owner.generation;
        let catalog = owner
            .catalog
            .as_ref()
            .map(|c| (c.clone(), c.generation.get()));
        Some(Self {
            tree,
            generation,
            catalog,
            target: unsafe { PropertyMark::capture() }?,
        })
    }

    fn same_panel(&self) -> bool {
        if !self.tree.current() {
            return false;
        }
        // SAFETY: this registration pins the panel on this thread.
        // Only compare local values, with no messages during the read.
        let b = unsafe { &*self.tree.owner.state.as_ptr() };
        !b.host.is_null()
            && b.generation == self.generation
            && match (&self.catalog, &b.catalog) {
                (Some((previous, generation)), Some(now)) => {
                    Rc::ptr_eq(previous, now) && now.generation.get() == *generation
                }
                (None, None) => true,
                _ => false,
            }
    }
}

/// Record the identity only. The original allocation may already be gone
/// when the popup returns, even if the new row has the same ID and text.
fn popup_item(data: Catalogs<'_>, row: PlanRef<'_>) -> (*const Json, u64) {
    let key = row.text(c"ref");
    let item = match row.num(c"type") as i32 {
        NODE_CAMERA => data.plan.field(c"cameras").find_id(key),
        NODE_LAYER_SET => data.plan.field(c"layerSets").find_id(key),
        NODE_FLOOR => data.plan.field(c"levels").find_id(key),
        NODE_SHEET => data.plan.property(c"layout.sheets").find_id(key),
        NODE_PATH => data.plan.field(c"walkPaths").find_id(key),
        NODE_ASSET => data.resolve(row),
        _ => PlanRef::empty(),
    };
    (item.as_ptr(), item.stamp(0))
}

/// # Safety
/// The owner window belongs to the editor thread. A popup can close or
/// repopulate this panel, select another item, or change the drawing.
unsafe fn menu(b: *mut Browser, pt: tagPOINT, context: bool) {
    let Some(session) = (unsafe { BrowserPopup::capture(b) }) else {
        return;
    };
    let selected_row = unsafe { current_row(b) };
    if !session.same_panel() || !unsafe { session.target.current() } {
        return;
    }
    let row = selected_row.view();
    let Some(m) = ToolMenu::new() else { return };
    // SAFETY: populate a detached text menu. It has no owner-draw data,
    // and Windows copies labels without calling the application.
    let source = unsafe {
        read_catalogs(|data| {
            if context && !row.is_null() {
                browser_item_commands(
                    &m,
                    (*b).index,
                    row,
                    data,
                    PlanRef::from_raw(app().lens.get()),
                )
            }
            (*b).display_commands(
                &m,
                Palette {
                    library: data.library,
                    prefs: PlanRef::from_raw(app().prefs.get()),
                },
            );
            popup_item(data, row)
        })
    };
    let cmd = unsafe { m.choose(app().main.get(), pt) };
    if cmd == 0 || !session.same_panel() {
        return;
    }
    let now = unsafe { current_row(b) };
    if !session.same_panel()
        || !now.view().same_value(row)
        || !unsafe { session.target.current() }
        || unsafe { read_catalogs(|data| popup_item(data, row)) } != source
    {
        return;
    }
    unsafe { browser_choice(&session, b, &selected_row, cmd) }
}

/// # Safety
/// The menu target has just been validated. The caller retains the
/// browser registration and an owned row until dispatch is complete.
unsafe fn browser_choice(
    session: &BrowserPopup,
    b: *mut Browser,
    selected_row: &RowSnapshot,
    cmd: i32,
) {
    let r = selected_row.raw();
    let row = selected_row.view();
    let t = row.num(c"type") as i32;
    if (PB_RENAME..=PB_CLOSE).contains(&cmd) {
        return unsafe { project_action(b, selected_row, cmd) };
    }
    if cmd >= 100 {
        let name = unsafe {
            read_palette(|p| {
                let family = p.families().at(cmd - 100);
                (!family.is_null()).then(|| family.text(c"family").to_owned())
            })
        };
        if let Some(name) = name.filter(|_| workspace_active().is_null()) {
            unsafe { apply_palette_family(&name) }
        }
        if !session.same_panel() {
            return;
        }
        unsafe {
            SetTimer(app().main.get(), 8, 300, None);
            SetWindowTextW((*b).search, wide_ptr!(""));
        }
        if session.same_panel() {
            unsafe {
                KillTimer((*b).host, 1);
                populate(b)
            }
        }
        return;
    }
    match cmd {
        OBJECT_CREDITS => {
            if let Some(mut text) =
                unsafe { read_catalogs(|data| object_credits(data.library, data.resolve(row))) }
            {
                unsafe {
                    native_prompt(
                        app().main.get(),
                        text.as_mut_ptr(),
                        wide_ptr!("Object Credits"),
                        64,
                    );
                }
            }
            return;
        }
        FIT_TOOLS => return unsafe { palette_fit() },
        DEFAULT_TOOLS => {
            let request = unsafe { read_palette(|p| p.command_defaults(None)) };
            if let Some(request) = request {
                unsafe { request.run() }
            }
            return;
        }
        LIST_TOOLS | GRID_TOOLS | KEEP_TOOLS => {
            let fit = palette_display(unsafe { PlanEdit::from_raw(app().prefs.get()) }, cmd);
            if fit {
                unsafe { palette_fit() }
            }
            if session.same_panel() {
                unsafe {
                    SetTimer(app().main.get(), 8, 300, None);
                    populate(b)
                }
            }
            return;
        }
        31 | 32 => {
            return unsafe { catalog_item_action(row.text(c"ref").as_ptr().cast_mut(), cmd == 32) }
        }
        1 => return unsafe { activate(b, r) },
        2 => return unsafe { activate_asset(r, true) },
        3 => return unsafe { favorite(b, r) },
        4 => {
            let path = if t == NODE_ASSET {
                row.text(c"path")
            } else {
                row.id()
            };
            return unsafe { browser_reveal((*b).index, path.as_ptr().cast_mut()) };
        }
        5 => {
            let key = row.text(c"ref");
            match t {
                NODE_CAMERA | NODE_PATH => {
                    let group = if t == NODE_CAMERA {
                        c"cameras"
                    } else {
                        c"walkPaths"
                    };
                    let target = unsafe { PlanRef::from_raw(plan()) }
                        .field(group)
                        .find_id(key)
                        .as_ptr()
                        .cast_mut();
                    if target.is_null() {
                        return;
                    }
                    // SAFETY: no message between lookup and taking the action.
                    if t == NODE_CAMERA {
                        unsafe { camera_specification(target) };
                    } else {
                        unsafe { walk_specification(target) };
                    }
                }
                NODE_FLOOR => {
                    if unsafe { show_project_floor(key) } {
                        unsafe { dispatch_browser(FLOOR_SPEC) }
                    }
                }
                NODE_LAYER => unsafe { layer_properties(row.id().as_ptr().cast_mut()) },
                _ => {}
            }
            return;
        }
        6 => {
            if selection_count() > 0 {
                for i in 0..selection_count() {
                    unsafe { assign_layer(selected_at(i), row.id().as_ptr().cast_mut()) }
                }
                app().action.set(fixed_text(c"Assign layer"));
                unsafe { changed(true) }
            }
            return;
        }
        7 => {
            let block = unsafe {
                read_catalogs(|data| {
                    let name = if t == NODE_ASSET {
                        asset_name(data.resolve(row), row.num(c"source") as i32)
                    } else {
                        row.text(c"label")
                    };
                    ClipboardBlock::text(name)
                })
            };
            if let Some(block) = block {
                unsafe { block.give_to((*b).host) };
            }
            return;
        }
        18 | 19 => {
            let three = cmd == 19;
            let drawing = unsafe { PlanEdit::from_raw(plan()) };
            let visible = layer_visible(drawing.view(), row.id(), three);
            set_layer_visibility(drawing, row.id(), three, !visible);
            app().action.set(fixed_text(c"Change layer visibility"));
            return unsafe { changed(true) };
        }
        20 => {
            let locked = !row.id().is_empty()
                && unsafe { PlanRef::from_raw(plan()) }
                    .field(c"layerLocks")
                    .flag(row.id());
            unsafe { set_layer_locked(row.id().as_ptr().cast_mut(), !locked) }
            app().action.set(fixed_text(c"Change layer lock"));
            return unsafe { changed(true) };
        }
        21 => {
            let n = unsafe { find_layer_objects(row.id().as_ptr().cast_mut()) };
            if n <= 0 {
                unsafe {
                    notice(if n != 0 {
                        wide_ptr!("More than 4,096 objects are on that layer.")
                    } else {
                        wide_ptr!("No objects are on that layer.")
                    })
                }
            }
            return;
        }
        22 | 23 => {
            let name = if cmd == 22 {
                c"layersUsedOnly"
            } else {
                c"layersSelectedOnly"
            };
            let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
            prefs.set_flag(name, !prefs.view().flag(name));
            unsafe {
                SetTimer(app().main.get(), 8, 300, None);
            }
        }
        25 => {
            unsafe {
                SendMessageW((*b).host, 32768 + 55, 0, 0);
            }
            return;
        }
        24 => return unsafe { dispatch_browser(LAYER_PRESETS) },
        10 => {
            unsafe { (*b).favorites = !(*b).favorites }
            if session.catalog.is_some() {
                return unsafe { catalog_navigate(b) };
            }
        }
        26 | 27 => {
            if let Some((c, _)) = &session.catalog {
                let field = if cmd == 26 { &c.folders } else { &c.results };
                field.set(!field.get())
            }
        }
        28 | 29 => return unsafe { catalog_mode(b, cmd == 29) },
        30 => return unsafe { dispatch_browser(PLANT_CHOOSE) },
        11 => unsafe { (*b).deep = !(*b).deep },
        12 => return unsafe { browser_reveal((*b).index, c"".as_ptr().cast_mut()) },
        13 => unsafe { (*b).show_preview = !(*b).show_preview },
        14 => unsafe { (*b).show_details = !(*b).show_details },
        15 | 16 => return unsafe { session.expand_folders(cmd == 15) },
        17 => {}
        _ => return,
    }
    if let Some((c, _)) = session.catalog.as_ref().filter(|_| cmd != 17) {
        if !c.folders.get() && !c.results.get() && !unsafe { (*b).show_preview } {
            c.results.set(true)
        }
        unsafe { catalog_save_view(b) }
        if session.same_panel() {
            unsafe { catalog_results(b) }
        }
        return;
    }
    if matches!(cmd, 11 | 13 | 14) {
        // SAFETY: the browser fields are read without dispatch and are
        // independent of the preference object being updated.
        unsafe {
            (*b).save_display(PlanEdit::from_raw(app().prefs.get()));
            SetTimer(app().main.get(), 8, 300, None);
        }
    }
    unsafe { size_browser(b) }
    if session.same_panel() {
        unsafe { populate(b) }
    }
}

fn palette_display(mut prefs: PlanEdit<'_>, cmd: i32) -> bool {
    let mut panel = prefs.ensure_object(c"toolPalette");
    if cmd == KEEP_TOOLS {
        panel.set_flag(c"keepWidth", !panel.view().option(c"keepWidth", true));
    } else {
        panel.set_text(c"view", if cmd == LIST_TOOLS { c"list" } else { c"grid" });
    }
    !panel.view().option(c"keepWidth", true)
}

impl Browser {
    fn save_display(&self, mut prefs: PlanEdit<'_>) {
        let mut panels = prefs.ensure_object(c"panelDisplay");
        let mut pane = panels.ensure_object(panel_key(self.index));
        pane.set_flag(c"details", self.show_details);
        pane.set_flag(c"preview", self.show_preview);
        pane.set_flag(c"subfolders", self.deep);
    }

    fn folder_handles(&self) -> Vec<*mut c_void> {
        self.rows_view()
            .children()
            .enumerate()
            .filter(|(_, row)| row.num(c"type") == NODE_FOLDER as f64)
            .filter_map(|(i, _)| self.handles.get(i).copied().filter(|h| !h.is_null()))
            .collect()
    }
}

impl BrowserPopup {
    /// # Safety
    /// This is the active popup. The panel is pinned for the duration.
    /// Do not reuse a handle after a notification has replaced the tree.
    unsafe fn expand_folders(&self, expand: bool) {
        let b = self.tree.owner.state.as_ptr();
        let (folders, tree, previous) = unsafe { ((*b).folder_handles(), (*b).tree, (*b).filling) };
        unsafe { (*b).filling = true };
        for handle in folders {
            if !self.same_panel() {
                break;
            }
            unsafe {
                SendMessageW(tree, 4352 + 2, if expand { 2 } else { 1 }, handle as i64);
            }
        }
        if self.tree.current() {
            unsafe { (*b).filling = previous }
        }
        if self.same_panel() && self.catalog.is_some() {
            unsafe { catalog_save_expansion(b) }
        }
    }
}

unsafe fn place_pixels(h: *mut c_void, x: i32, y: i32, w: i32, cy: i32, show: bool) {
    if h.is_null() {
        return;
    }
    if show {
        MoveWindow(
            h,
            x,
            y,
            fmax(1.0f64, w as f64) as i32,
            fmax(1.0f64, cy as f64) as i32,
            1,
        );
    }
    ShowWindow(h, if (show as i32) != 0 { 8 } else { 0 });
}

unsafe fn place_control(h: *mut c_void, x: i32, y: i32, w: i32, cy: i32, show: bool) {
    if h.is_null() {
        return;
    }
    let left: i32 = ui_px(x);
    let top: i32 = ui_px(y);
    place_pixels(h, left, top, ui_px(x + w) - left, ui_px(y + cy) - top, show);
}

unsafe fn init_strip(b: *mut Browser) {
    let mut f = FinishStrip::default();
    f.active = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((12 | 512) | 128) | 16384) as u32,
        B_ACTIVE,
    );
    f.paint = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Paint"),
        (0 | 65536) as u32,
        B_PAINT,
    );
    f.pick = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Pick"),
        (0 | 65536) as u32,
        B_PICK,
    );
    f.edit = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Copy..."),
        (0 | 65536) as u32,
        B_COPY,
    );
    f.restore = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Default"),
        (0 | 65536) as u32,
        B_DEFAULT,
    );
    f.scope = part(
        b,
        wide_ptr!("COMBOBOX"),
        wide_ptr!(""),
        ((3 | 2097152) | 65536) as u32,
        B_SCOPE,
    );
    let mut scopes: [*mut u16; 5] = [
        wide_ptr!("Component"),
        wide_ptr!("Object"),
        wide_ptr!("Room"),
        wide_ptr!("Floor"),
        wide_ptr!("Plan"),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32)) {
            SendMessageW(f.scope, 323u32, 0u64, scopes[k as usize] as i64);
            k += 1;
        }
    }
    f.only = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("In plan"),
        (3 | 65536) as u32,
        B_ONLY,
    );
    f.match_ = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Match only"),
        (3 | 65536) as u32,
        B_MATCH,
    );
    f.blend = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Blend"),
        (3 | 65536) as u32,
        B_BLEND,
    );
    {
        let mut i: i32 = 0;
        while i < RECENT_SWATCHES {
            f.recent[i as usize] = part(
                b,
                wide_ptr!("BUTTON"),
                wide_ptr!(""),
                (11 | 65536) as u32,
                B_RECENT + i,
            );
            i += 1;
        }
    }
    f.make = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("New..."),
        (0 | 65536) as u32,
        B_NEW,
    );
    f.load = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Import..."),
        (0 | 65536) as u32,
        B_IMPORT,
    );
    f.plan0 = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Plan..."),
        (0 | 65536) as u32,
        B_PLAN,
    );
    (*b).strip = Some(Rc::new(f));
    update_strip(b, true);
}

unsafe fn size_strip(f: &FinishStrip, w: i32, top: &mut i32, bottom: &mut i32) {
    let h: i32 = (*bottom) - (*top);
    let room: bool = h >= 235 && w >= 160;
    let active: bool = (room as i32) != 0 && h >= 270;
    let wide0: bool = w >= 240;
    let mut y: i32 = *top;
    let j: i32 = (w - 6) / 3;
    place_control(f.active, 4, y, w - 71, 23, active);
    place_control(f.restore, w - 64, y, 68, 23, active);
    if active {
        y += 26;
    }
    place_control(f.paint, 4, y, j, 25, room);
    place_control(f.pick, 7 + j, y, j, 25, room);
    place_control(f.edit, 10 + j * 2, y, w - 2 * j - 6, 25, room);
    if room {
        y += 28;
    }
    place_control(f.scope, 4, y, w - 72, 174, room);
    place_control(f.only, w - 64, y, 68, 24, room);
    if room {
        y += 27;
    }
    place_control(f.match_, 4, y, w - 72, 23, room);
    place_control(f.blend, w - 64, y, 68, 23, room);
    if room {
        y += 26;
    }
    let n: i32 = if (active as i32) != 0 && h >= 325 {
        (fmin(f.count.get() as f64, (w / 30) as f64) as i32)
    } else {
        0
    };
    {
        let mut i: i32 = 0;
        while i < RECENT_SWATCHES {
            place_control(f.recent[i as usize], 4 + 30 * i, y, 29, 29, i < n);
            i += 1;
        }
    }
    if n != 0 {
        y += 32;
    }
    (*top) = y;
    let foot: bool = h >= 185 && w >= 160;
    if foot {
        *bottom -= 28;
    }
    place_control(f.make, 4, *bottom, j, 25, foot);
    place_control(f.load, 7 + j, *bottom, j, 25, foot);
    place_control(f.plan0, 10 + j * 2, *bottom, w - 2 * j - 6, 25, foot);
    if room {
        SetWindowTextW(
            f.pick,
            if app().variant.get() == PAINT_PICK && app().tool.get() == PAINT_TOOL {
                wide_ptr!("Picking")
            } else {
                (if (wide0 as i32) != 0 {
                    wide_ptr!("Pick up")
                } else {
                    wide_ptr!("Pick")
                })
            },
        );
        SetWindowTextW(
            f.match_,
            if (wide0 as i32) != 0 {
                wide_ptr!("Match clicked material")
            } else {
                wide_ptr!("Match only")
            },
        );
    }
}

unsafe fn strip_command(b: *mut Browser, wp: u64) -> bool {
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd < B_PAINT || cmd >= B_RECENT + RECENT_SWATCHES {
        return false;
    }
    if cmd == B_SCOPE && ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
        return true;
    }
    if cmd != B_SCOPE && ((((wp >> 16) & 65535u64) as u16) as i32) != 0 {
        return true;
    }
    let Some(f) = (*b).strip.clone() else {
        return false;
    };
    'cases1: {
        match cmd {
            B_SCOPE => {
                let i: i32 = SendMessageW(f.scope, 327u32, 0u64, 0i64) as i32;
                if i >= 0 && i < 5 {
                    painter_command(MAT_COMPONENT + i);
                }
                break 'cases1;
            }
            B_ONLY => {
                f.used.set(IsDlgButtonChecked((*b).host, B_ONLY) == 1);
                populate(b);
            }
            B_MATCH => {
                painter_command(MAT_MATCH);
            }
            B_BLEND => {
                painter_command(MAT_BLEND);
            }
            B_PICK => {
                painter_command(PAINT_PICK);
            }
            B_DEFAULT => {
                painter_command(MAT_RESTORE);
            }
            B_PAINT => {
                set_tool(
                    if app().tool.get() == PAINT_TOOL && app().variant.get() == 0 {
                        SELECT_TOOL
                    } else {
                        PAINT_TOOL
                    },
                );
            }
            B_COPY => {
                edit_paint_material();
            }
            B_NEW => {
                dispatch_browser(MAT_NEW);
            }
            B_IMPORT => {
                dispatch_browser(MAT_IMPORT);
            }
            B_PLAN => {
                dispatch_browser(MAT_PLAN);
            }
            _ => {
                let m: *mut Json = recent_finish(cmd - B_RECENT);
                if !m.is_null() {
                    paint_activate(m);
                }
                break 'cases1;
            }
        }
    }
    update_strip(b, true);
    return true;
}

unsafe fn draw_swatch(b: *mut Browser, di: *mut tagDRAWITEMSTRUCT, i: i32) {
    let mut rect: tagRECT = (*di).rcItem;
    let images = (*b).strip.as_ref().and_then(|f| f.icons.borrow().clone());
    if let Some(images) = images {
        if let Some(index) = swatch_index(&images, recent_finish(i)) {
            ImageList_Draw(
                images.list.handle(),
                index,
                (*di).hDC,
                rect.left + ui_px(1),
                rect.top + ui_px(1),
                0,
            );
        }
    }
    SetDCBrushColor(
        (*di).hDC,
        if ((*di).itemState & 1u32) != 0 {
            ui_colors().accent
        } else {
            ui_colors().border
        },
    );
    FrameRect((*di).hDC, &raw mut rect, GetStockObject(18));
    if ((*di).itemState & 16u32) != 0 {
        DrawFocusRect((*di).hDC, &raw mut rect);
    }
}

unsafe fn catalog_position(b: *mut Browser, w: i32, h: i32) {
    let Some(c) = (*b).catalog.clone() else {
        return;
    };
    let search: bool = h >= 88;
    let nav: bool = (search as i32) != 0 && w >= 164;
    let full: bool = (search as i32) != 0 && w >= 211;
    let bar: bool = h >= 157;
    let mut top: i32 = if (search as i32) != 0 { 33 } else { 2 };
    let mut bottom: i32 = h - 4;
    place_control(c.previous, 4, 4, 25, 25, nav);
    place_control(c.forward, 31, 4, 25, 25, nav);
    place_control((*b).home, 58, 4, 25, 25, full);
    let mut left: i32 = if (full as i32) != 0 {
        85
    } else {
        (if (nav as i32) != 0 { 58 } else { 4 })
    };
    place_control(
        (*b).search,
        left,
        4,
        (w + 4) - left - (if (full as i32) != 0 { 54 } else { 27 }),
        25,
        search,
    );
    place_control(c.starred, w - 48, 4, 25, 25, full);
    place_control((*b).more, w - 21, 4, 25, 25, search);
    let filters: bool = (bar as i32) != 0
        && (c.term_count() != 0
            || (*(&raw mut (*b).filter_path as *mut i8) as i32) != 0
            || ((*b).favorites as i32) != 0);
    let term: bool = (filters as i32) != 0
        && (c.term_count() != 0 || (*(&raw mut (*b).filter_path as *mut i8) as i32) != 0)
        && w > 168;
    place_control(c.parameter, 4, top, w - 88, 24, term);
    place_control(
        c.terms,
        if (term as i32) != 0 { (w - 81) } else { 4 },
        top,
        if (term as i32) != 0 { 85 } else { w },
        24,
        filters,
    );
    if filters {
        top += 28;
    }
    if bar {
        bottom -= 26;
    }
    let trees: bool = (bar as i32) != 0 && w >= 232;
    place_control(c.plants, 4, bottom, 52, 25, trees);
    left = if (trees as i32) != 0 { 59 } else { 4 };
    place_control(
        (*b).status,
        left,
        bottom,
        w - left - 94,
        25,
        (bar as i32) != 0 && w > left + 100,
    );
    place_control((*b).favorite, w - 93, bottom, 27, 25, bar);
    place_control((*b).use_, w - 63, bottom, 67, 25, bar);
    if bar {
        bottom -= 4;
    }
    let layout = PaneLayout::calculate(
        top,
        bottom,
        [c.folders.get(), c.results.get(), (*b).show_preview],
        c.size.get(),
    );
    let sizes = layout.sizes;
    let offset = layout.offsets;
    let enabled = sizes.map(|n| n > 0);
    c.sizes.set(sizes);
    for (splitter, y) in c.split.into_iter().zip(layout.splitters) {
        if let Some(y) = y {
            place_control(splitter, 4, y, w, PaneLayout::GAP, true);
        } else {
            ShowWindow(splitter, 0);
        }
    }
    let mut title: i32 = if sizes[0] >= 92 { 22 } else { 0 };
    place_control(c.folders_title, 4, offset[0], w, title, title > 0);
    place_control(
        (*b).tree,
        4,
        offset[0] + title,
        w,
        sizes[0] - title,
        enabled[0],
    );
    title = if sizes[1] >= 75 { 27 } else { 0 };
    let buttons: i32 = if w > 256 { 140 } else { 54 };
    place_control(c.results_title, 4, offset[1], w - buttons, title, title > 0);
    place_control(
        c.subfolders,
        w - 134,
        offset[1],
        83,
        24,
        title > 0 && w > 256,
    );
    place_control(c.mode, w - 48, offset[1], 52, 24, title > 0);
    place_control(
        c.list,
        4,
        offset[1] + title,
        w,
        sizes[1] - title,
        enabled[1],
    );
    if enabled[1] {
        catalog_width(b);
    }
    let preview: i32 = sizes[2];
    let side: bool = w >= 335 && preview >= 85;
    let info: i32 = if ((*b).show_details as i32) != 0 && preview >= 100 {
        (clamp((preview as f64) * 0.39f64, 45.0f64, 72.0f64) as i32)
    } else {
        0
    };
    if (side as i32) != 0 && ((*b).show_details as i32) != 0 {
        let image: i32 = fmin(preview as f64, (w as f64) * 0.48f64) as i32;
        place_control((*b).preview, 4, offset[2], image, preview, true);
        place_control(
            (*b).info,
            8 + image,
            offset[2],
            w - image - 4,
            preview,
            true,
        );
    } else {
        place_control((*b).preview, 4, offset[2], w, preview - info, enabled[2]);
        place_control(
            (*b).info,
            4,
            ((offset[2] + preview) - info) + 1,
            w,
            info - 1,
            info > 0,
        );
    }
    (*b).preview_shown = enabled[2];
}

unsafe extern "C" fn catalog_sash(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let Some(owner) = registered_panel(data) else {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    let b = owner.state.as_ptr();
    // SAFETY: the ticket pins the panel, and the separate reference
    // keeps its controls alive through synchronous capture changes.
    let Some(c) = (unsafe { (*b).catalog.clone() }) else {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    // SAFETY: the subclass receives a live window and the packed mouse
    // coordinates. MapWindowPoints writes just the one local point.
    unsafe {
        match msg {
            513 | 512 if msg == 513 || GetCapture() == h => {
                let mut point = tagPOINT {
                    x: 0,
                    y: (lp >> 16) as i16 as i32,
                };
                MapWindowPoints(h, (*b).host, &raw mut point, 1);
                if msg == 513 {
                    if let Some(drag) =
                        CatalogDrag::begin(sid, point.y, c.size.get(), c.sizes.get())
                    {
                        c.drag.set(Some(drag));
                        SetCapture(h);
                        if GetCapture() != h {
                            c.drag.set(None);
                        }
                    }
                } else if let Some(drag) = c.drag.get() {
                    c.size
                        .set(drag.move_by(ui_units(point.y.saturating_sub(drag.y))));
                    size_browser(b);
                }
                return 0;
            }
            31 if GetCapture() == h => {
                if let Some(drag) = c.drag.take() {
                    c.size.set(drag.start);
                    size_browser(b);
                }
                if GetCapture() == h {
                    ReleaseCapture();
                }
                return 0;
            }
            514 if GetCapture() == h => {
                ReleaseCapture();
                return 0;
            }
            533 => {
                c.drag.set(None);
                catalog_save_view(b);
            }
            _ => {}
        }
        sash_default(h, msg, wp, lp, false)
    }
}

unsafe fn browser_scale(b: *mut Browser) {
    // SAFETY: the browser is pinned by the caller. During replacement,
    // retain the previous lists until the controls have detached them.
    unsafe {
        let dpi = ui_dpi();
        let tree = (*b).tree;
        if tree.is_null() || (*b).dpi == dpi {
            return;
        }
        (*b).dpi = dpi;
        let mut height = if (*b).index == P_ESTIMATE { 26 } else { 22 };
        if let Some(f) = (*b).strip.clone() {
            let icons = FinishImages::new(thumbnail_px(SWATCH_PIXELS));
            let previous = f.icons.replace(icons.clone());
            SendMessageW(
                tree,
                4352 + 9,
                0,
                icons.as_ref().map_or(0, |icons| icons.list.handle() as i64),
            );
            std::mem::drop(previous);
            height = SWATCH_PIXELS + 4;
        }
        let pane = (*b).catalog.clone();
        if pane.is_some() || matches!((*b).index, P_LIBRARY | P_OPENINGS) {
            let cache = Thumbnails::new(pane.is_some());
            (*b).pictures.pending.clear();
            let previous = std::mem::replace(&mut (*b).pictures.cache, cache.clone());
            let big = cache.as_ref().map_or(0, |c| c.large.handle() as i64);
            if let Some(c) = pane {
                let small = cache
                    .as_ref()
                    .and_then(|c| c.small.as_ref())
                    .map_or(0, |list| list.handle() as i64);
                SendMessageW(c.list, 4096 + 3, 0, big);
                let current = match (&(*b).pictures.cache, &cache) {
                    (Some(active), Some(local)) => Rc::ptr_eq(active, local),
                    (None, None) => true,
                    _ => false,
                };
                if !current || (*b).dpi != dpi {
                    return;
                }
                SendMessageW(c.list, 4096 + 3, 1, small);
                let spacing = u32::from(ui_px(90) as u16) | (u32::from(ui_px(97) as u16) << 16);
                SendMessageW(c.list, 4096 + 53, 0, i64::from(spacing));
            } else {
                SendMessageW(tree, 4352 + 9, 0, big);
                height = CATALOG_TREE + 4;
                SendMessageW(tree, 4352 + 7, ui_px(12) as u64, 0);
            }
            std::mem::drop(previous);
        }
        if (*b).dpi == dpi {
            SendMessageW(tree, 4352 + 27, ui_px(height) as u64, 0);
        }
    }
}

unsafe fn catalog_init(b: *mut Browser) {
    let pref = PlanRef::from_raw(catalog_prefs());
    let mut c = catalog_settings(&mut *b, pref);
    c.list = part(
        b,
        wide_ptr!("SysListView32"),
        wide_ptr!(""),
        (((((((8388608 | 65536) | 256) | 64) | 4) | 8) | 16384)
            | (if (c.tiles.get() as i32) != 0 { 0 } else { 1 })) as u32,
        B_RESULTS,
    );
    SetWindowSubclass(c.list, results_proc, 1u64, (*b).ticket);
    (SendMessageW(
        c.list,
        (4096 + 54) as u32,
        0u64,
        (((65536 | 32) | 16384) | 1024) as i64,
    ) as u32);
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                    mask: (4 | 2) as u32,
                    cx: if i != 0 { 0 } else { 200 },
                    pszText: if i != 0 {
                        wide_ptr!("Size")
                    } else {
                        wide_ptr!("Name")
                    },
                    ..Default::default()
                };
                (SendMessageW(c.list, (4096 + 97) as u32, i as u64, &raw mut col as i64) as i32);
                c.split[i as usize] =
                    part(b, wide_ptr!("STATIC"), wide_ptr!(""), 256u32, B_SPLIT0 + i);
                SetWindowSubclass(c.split[i as usize], catalog_sash, i as u64, (*b).ticket);
            }
            i += 1;
        }
    }
    let pushstyle: u32 = (0 | 65536) as u32;
    let checkstyle: u32 = ((2 | 4096) | 65536) as u32;
    c.previous = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("←"),
        pushstyle,
        B_PREVIOUS,
    );
    c.forward = part(b, wide_ptr!("BUTTON"), wide_ptr!("→"), pushstyle, B_FORWARD);
    c.starred = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("☆"),
        checkstyle,
        B_STARRED,
    );
    c.mode = part(b, wide_ptr!("BUTTON"), wide_ptr!("List"), pushstyle, B_MODE);
    c.subfolders = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Subfolders"),
        checkstyle,
        B_SUBFOLDERS,
    );
    c.plants = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Plants"),
        pushstyle,
        B_PLANTS,
    );
    c.parameter = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!(""),
        pushstyle,
        B_PARAMETER,
    );
    c.terms = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Filters"),
        pushstyle,
        B_TERMS,
    );
    c.folders_title = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!("Folders"),
        (12 | 512) as u32,
        B_FOLDERS_TITLE,
    );
    c.results_title = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!("Filter Results"),
        ((12 | 512) | 16384) as u32,
        B_RESULTS_TITLE,
    );
    let tips: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("tooltips_class32"),
        null_mut::<u16>(),
        (2147483648u32 | 1u32) | 2u32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        (*b).host,
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    );
    control_tip(tips, (*b).host, c.previous, wide_ptr!("Back"));
    control_tip(tips, (*b).host, c.forward, wide_ptr!("Forward"));
    control_tip(
        tips,
        (*b).host,
        (*b).home,
        wide_ptr!("Show all folders and clear filters"),
    );
    control_tip(tips, (*b).host, c.starred, wide_ptr!("Show favorites only"));
    control_tip(
        tips,
        (*b).host,
        (*b).favorite,
        wide_ptr!("Add or remove the selected favorite"),
    );
    control_tip(tips, (*b).host, c.terms, wide_ptr!("Remove search filters"));
    control_tip(
        tips,
        (*b).host,
        c.subfolders,
        wide_ptr!("Search subfolders"),
    );
    control_tip(tips, (*b).host, c.plants, wide_ptr!("Plant Chooser"));
    control_tip(
        tips,
        (*b).host,
        (*b).more,
        wide_ptr!("Library Browser settings"),
    );
    (*b).catalog = Some(Rc::new(c));
}

unsafe fn size_browser(b: *mut Browser) {
    if (*b).tree.is_null() {
        return;
    }
    let mut r: tagRECT = tagRECT::default();
    GetClientRect((*b).host, &raw mut r);
    let w: i32 = fmax(1.0f64, (ui_units(r.right) - 8) as f64) as i32;
    let h: i32 = ui_units(r.bottom);
    if (*b).catalog.is_some() {
        catalog_position(b, w, h);
        return;
    }
    if !(*b).layer_grid.is_null() {
        let table: bool = !flag(app().prefs.get(), c"layersTree".as_ptr().cast_mut());
        place_pixels((*b).layer_grid, 0, 0, r.right, r.bottom, table);
        if table {
            let mut controls: [*mut c_void; 6] = [
                (*b).tree,
                (*b).search,
                (*b).more,
                (*b).use_,
                (*b).status,
                (*b).info,
            ];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut c_void; 6]>() / size_of::<*mut c_void>()) as i32)) {
                    ShowWindow(controls[i as usize], 0);
                    i += 1;
                }
            }
            return;
        }
    }
    let mut bottom: i32 = h - 4;
    let asset: bool = asset_panel((*b).index);
    let search: bool = h >= (if !(*b).value.is_null() { 98 } else { 88 });
    let mut top: i32 = if (search as i32) != 0 { 33 } else { 2 };
    place_control(
        (*b).home,
        4,
        4,
        25,
        25,
        (search as i32) != 0 && (asset as i32) != 0,
    );
    place_control(
        (*b).search,
        if (asset as i32) != 0 { 32 } else { 4 },
        4,
        w - (if (asset as i32) != 0 { 57 } else { 29 }),
        25,
        search,
    );
    place_control((*b).more, w - 21, 4, 25, 25, search);
    if !(*b).child_list.is_null() {
        let tools: bool = (*(&raw mut (*b).query as *mut u16)) == 0;
        if tools {
            ShowWindow((*b).tree, 0);
            ShowWindow((*b).use_, 0);
            let family = read_palette(|p| !p.current(PaletteContext::current()).is_null());
            let title: i32 = if h > 115 { 24 } else { 0 };
            place_control((*b).status, 4, top, w, title, title != 0);
            top += title;
            let info: i32 = if (family as i32) != 0 {
                (if ((*b).show_details as i32) != 0 && h - top > 145 {
                    64
                } else {
                    0
                })
            } else {
                (bottom - top)
            };
            place_control((*b).info, 4, bottom - info, w, info, info > 0);
            place_control((*b).child_list, 4, top, w, bottom - top - info - 3, family);
            palette_width(b);
            return;
        }
        ShowWindow((*b).child_list, 0);
    }
    let input = if !(*b).value.is_null() {
        let selected = current_row(b);
        (*b).input_for(selected.view())
    } else {
        null_mut()
    };
    if (*b).index == P_ESTIMATE {
        let scope: bool = h >= 115;
        let half: i32 = (w - 3) / 2;
        place_control(GetDlgItem((*b).host, B_PLAN_TOTAL), 4, top, half, 25, scope);
        place_control(
            GetDlgItem((*b).host, B_FLOOR_TOTAL),
            7 + half,
            top,
            w - half - 3,
            25,
            scope,
        );
        if scope {
            top += 29;
        }
    }
    if h >= 136 || (!input.is_null() && h >= 42) {
        bottom -= 27;
        let controls: i32 = if (asset as i32) != 0 { 96 } else { 70 };
        place_control((*b).status, 4, bottom, w - controls, 25, input.is_null());
        if !(*b).value.is_null() {
            place_control((*b).value, 4, bottom, w - controls, 25, input == (*b).value);
            place_control(
                (*b).option,
                4,
                bottom,
                w - controls,
                240,
                input == (*b).option,
            );
        }
        place_control((*b).use_, w - 60, bottom, 64, 25, true);
        place_control((*b).favorite, w - 89, bottom, 26, 25, asset);
        bottom -= 4;
    } else {
        ShowWindow((*b).use_, 0);
        ShowWindow((*b).status, 0);
        if !(*b).value.is_null() {
            ShowWindow((*b).value, 0);
            ShowWindow((*b).option, 0);
        }
        if !(*b).favorite.is_null() {
            ShowWindow((*b).favorite, 0);
        }
    }
    if (*b).index == P_HISTORY && h >= 112 {
        let half: i32 = (w - 3) / 2;
        place_control((*b).home, 4, top, half, 25, true);
        place_control((*b).favorite, 7 + half, top, w - half - 3, 25, true);
        top += 29;
    }
    if let Some(f) = (*b).strip.clone() {
        size_strip(&f, w, &mut top, &mut bottom);
    }
    let route: bool = panel_route(b).is_some() && (*b).preview_mode == SHOW_ROUTE;
    let controls: bool = (route as i32) != 0 && (*b).index == P_WALK;
    let available: i32 = bottom - top;
    let info: i32 = if ((*b).show_details as i32) != 0 && available > 118 {
        (if (route as i32) != 0 { 23 } else { 46 })
    } else {
        0
    };
    let show: bool = ((*b).show_preview as i32) != 0
        && ((*b).index != P_PROPERTIES || (*b).preview_mode == SHOW_MODEL)
        && available - info > (if (controls as i32) != 0 { 172 } else { 195 });
    let rows: i32 = if (show as i32) != 0 && (controls as i32) != 0 {
        (if available - info > 234 { 3 } else { 1 })
    } else {
        0
    };
    let slider: i32 = if (show as i32) != 0 && (route as i32) != 0 {
        (if (controls as i32) != 0 { 30 } else { 24 })
    } else {
        0
    };
    let space: i32 = available - info - rows * 29 - slider;
    let preview: i32 = if (show as i32) != 0 {
        ((if (controls as i32) != 0 {
            fmin((space - 50) as f64, fmax((space as f64) * 0.72f64, 60.0f64))
        } else {
            fmin(245.0f64, (space as f64) * 0.37f64)
        }) as i32)
    } else {
        0
    };
    if ((*b).preview_shown as i32) != ((preview > 0) as i32) {
        (*b).preview_shown = preview > 0;
        if !(*b).preview_shown {
            stop_route(b);
        }
        if (*b).index == P_WALK && !app().canvas.get().is_null() {
            InvalidateRect(app().canvas.get(), null_mut::<tagRECT>(), 0);
        }
    }
    bottom -= info;
    place_control((*b).info, 4, bottom, w, info, info > 0);
    if !(*b).key_list.is_null() {
        let full: bool = rows == 3;
        if full {
            bottom -= 29;
        }
        let button: i32 = fmin(77.0f64, (w as f64) * 0.35f64) as i32;
        place_control((*b).key_list, 4, bottom, w - button - 3, 200, full);
        place_control(
            GetDlgItem((*b).host, B_EDIT_KEY),
            (4 + w) - button,
            bottom,
            button,
            25,
            full,
        );
        if full {
            bottom -= 29;
        }
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    let x: i32 = (w * i) / 3;
                    place_control(
                        GetDlgItem((*b).host, B_DEFINE + i),
                        4 + x,
                        bottom,
                        (w * (i + 1)) / 3 - x - 2,
                        25,
                        full,
                    );
                }
                i += 1;
            }
        }
        if rows != 0 {
            bottom -= 29;
        }
        let small: i32 = fmax(16.0f64, fmin(44.0f64, ((w - 58) as f64) / 5.0f64)) as i32;
        {
            let mut i: i32 = 0;
            while i < 6 {
                place_control(
                    GetDlgItem((*b).host, B_PREV_KEY + i),
                    4 + i * small,
                    bottom,
                    if i == 5 { (w - small * 5) } else { (small - 1) },
                    25,
                    rows > 0,
                );
                i += 1;
            }
        }
    }
    bottom -= slider;
    place_control((*b).slider, 4, bottom, w, slider, slider > 0);
    bottom -= preview;
    place_control((*b).preview, 4, bottom, w, preview, preview > 0);
    place_control((*b).tree, 4, top, w, bottom - top - 3, true);
}

unsafe fn catalog_pop(b: *mut Browser, index: i32) {
    // SAFETY: the command pins the panel. Navigation can send messages,
    // so release the terms borrow before updating controls.
    unsafe {
        let Some(c) = (*b).catalog.clone() else {
            return;
        };
        if index >= 0 {
            c.navigation.borrow_mut().remove(index);
        } else {
            (*b).filter_path[0] = 0;
        }
        c.forced.set(false);
        catalog_navigate(b);
    }
}

/// # Safety
/// The catalog and its controls belong to the editor thread. Keep only
/// copied search terms and the pane registration while the menu is open.
unsafe fn catalog_filters(b: *mut Browser) {
    let Some(session) = (unsafe { BrowserPopup::capture(b) }) else {
        return;
    };
    let Some((pane, _)) = &session.catalog else {
        return;
    };
    let terms = pane.navigation.borrow().searches();
    let Some(menu) = ToolMenu::new() else { return };
    if unsafe { (*b).filter_path[0] } != 0 {
        menu.command(50, wide_str!("Remove folder filter"), true)
    }
    if unsafe { (*b).favorites } {
        menu.command(51, wide_str!("Remove favorites filter"), true)
    }
    for (i, term) in terms.iter().enumerate() {
        let label: Vec<u16> = "Remove "
            .encode_utf16()
            .chain(term.iter().copied())
            .chain([0])
            .collect();
        menu.command(i as i32 + 1, &label, true);
    }
    menu.separator();
    menu.command(52, wide_str!("Clear All Filters"), true);
    let mut rect = tagRECT::default();
    if unsafe { GetWindowRect(pane.terms, &raw mut rect) } == 0 || !session.same_panel() {
        return;
    }
    let cmd = unsafe {
        menu.choose(
            app().main.get(),
            tagPOINT {
                x: rect.left,
                y: rect.bottom,
            },
        )
    };
    if cmd == 0
        || !session.same_panel()
        || !unsafe { session.target.current() }
        || pane.navigation.borrow().searches() != terms
    {
        return;
    }
    // SAFETY: the same result list and filter terms are still active.
    unsafe {
        match cmd {
            50 => catalog_pop(b, -1),
            51 => {
                (*b).favorites = false;
                catalog_navigate(b);
            }
            52 => browser_reveal((*b).index, c"".as_ptr().cast_mut()),
            n if n > 0 && n as usize <= terms.len() => catalog_pop(b, n - 1),
            _ => {}
        }
    }
}

unsafe fn catalog_widen(b: *mut Browser) {
    let panel = unsafe { &mut *b };
    if panel
        .catalog
        .as_ref()
        .is_some_and(|c| c.forced.replace(false))
    {
        panel.filter_path[0] = 0;
    }
}

unsafe fn catalog_commit(b: *mut Browser) {
    let mut query = [0; 512];
    // SAFETY: the search control fills a local buffer. Its notifications
    // cannot invalidate the query or borrow the terms while they change.
    unsafe {
        let Some(c) = (*b).catalog.clone() else {
            return;
        };
        GetWindowTextW((*b).search, query.as_mut_ptr(), query.len() as i32);
        if after_spaces(wide_content(&query)).is_empty() {
            return;
        }
        if c.term_count() >= CATALOG_TERMS as i32 {
            SetWindowTextW((*b).status, wide_ptr!("Remove a filter first"));
            return;
        }
        catalog_widen(b);
        if !c.navigation.borrow_mut().push(&query) {
            return;
        }
        SetWindowTextW((*b).search, wide_ptr!(""));
        catalog_navigate(b);
    }
}

unsafe fn catalog_key(b: *mut Browser, m: *mut tagMSG, ctrl: bool, shift: bool) -> bool {
    let Some(c) = (*b).catalog.clone() else {
        return false;
    };
    let key: i32 = (*m).wParam as i32;
    if (*m).hwnd == (*b).search {
        if key == 13 {
            if shift {
                SetFocus(if (c.results.get() as i32) != 0 {
                    c.list
                } else {
                    (*b).tree
                });
            } else {
                catalog_commit(b);
            }
            return true;
        }
        if key == 8 && GetWindowTextLengthW((*b).search) == 0 && c.term_count() != 0 {
            catalog_pop(b, c.term_count() - 1);
            return true;
        }
        if key == 40
            && (c.results.get() as i32) != 0
            && (SendMessageW(c.list, (4096 + 4) as u32, 0u64, 0i64) as i32) != 0
        {
            SetFocus(c.list);
            if ((SendMessageW(
                c.list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32)
                < 0)
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = (2 | 1) as u32;
                _macro_lvi.state = (2 | 1) as u32;
                SendMessageW(c.list, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
            }
            return true;
        }
    }
    if (*m).hwnd == c.list {
        if key == 13 {
            let selected_row = current_row(b);
            let row = selected_row.raw();
            if num(row, c"type".as_ptr().cast_mut()) == (NODE_ASSET as f64) {
                activate(b, row);
            }
            return true;
        }
        if (ctrl as i32) != 0 && key == 68 {
            favorite(b, current_row(b).raw());
            return true;
        }
        if key == 8 {
            catalog_go(b, -1i32);
            return true;
        }
    }
    if (ctrl as i32) != 0 && (key == 219 || key == 221) {
        catalog_go(b, if key == 219 { (-1i32) } else { 1 });
        return true;
    }
    if key == 13 && (*m).hwnd != (*b).tree && (*m).hwnd != (*b).info {
        SendMessageW((*m).hwnd, 245u32, 0u64, 0i64);
        return true;
    }
    return false;
}

unsafe fn catalog_popup(b: *mut Browser, mut p: tagPOINT) {
    let list: *mut c_void = (*b).catalog_list();
    if p.x == (-1i32) && p.y == (-1i32) {
        let index: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        let mut box_: tagRECT = tagRECT::default();
        p = (if (index >= 0
            && (SendMessageW(
                list,
                (4096 + 14) as u32,
                index as u64,
                (if !(&raw mut box_).is_null() {
                    {
                        (*(&raw mut box_)).left = 0;
                        (&raw mut box_ as i64)
                    }
                } else {
                    ((null_mut::<c_void>() as *mut tagRECT) as i64)
                }),
            ) as i32)
                != 0)
        {
            tagPOINT {
                x: box_.left,
                y: box_.bottom,
            }
        } else {
            tagPOINT { x: 4, y: 4 }
        });
        ClientToScreen(list, &raw mut p);
    } else {
        let mut hit: tagLVHITTESTINFO = tagLVHITTESTINFO {
            pt: p,
            ..Default::default()
        };
        ScreenToClient(list, &raw mut hit.pt);
        let index: i32 = SendMessageW(list, (4096 + 18) as u32, 0u64, &raw mut hit as i64) as i32;
        if index >= 0 {
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = (2 | 1) as u32;
                _macro_lvi.state = (2 | 1) as u32;
                SendMessageW(
                    list,
                    (4096 + 43) as u32,
                    index as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
        } else {
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = 2u32;
                _macro_lvi.state = 0u32;
                SendMessageW(
                    list,
                    (4096 + 43) as u32,
                    -1i32 as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
        }
    }
    menu(
        b,
        p,
        (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) > 0u32,
    );
}

unsafe fn catalog_message(b: *mut Browser, msg: u32, wp: u64, lp: i64, reply: *mut i64) -> bool {
    let Some(c) = (*b).catalog.clone() else {
        return false;
    };
    if msg == ((32768 + 68) as u32) {
        let index: i32 = lp as i32;
        if (wp == ((*b).generation as u64)
            && index
                == (SendMessageW(
                    c.list,
                    (4096 + 12) as u32,
                    -1i32 as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32))
        {
            activate(b, catalog_row(&c, index).raw());
        }
        return true;
    }
    if msg == 275u32 {
        if wp == 1u64 {
            if GetWindowTextLengthW((*b).search) != 0 {
                catalog_widen(b);
            }
            catalog_results(b);
            return true;
        }
    }
    if msg == 123u32 {
        if (wp as *mut c_void) == c.list {
            catalog_popup(
                b,
                tagPOINT {
                    x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                    y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
                },
            );
            return true;
        }
        if (wp as *mut c_void) == (*b).tree {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = 0u32;
            SendMessageW(
                c.list,
                (4096 + 43) as u32,
                -1i32 as u64,
                &raw mut _macro_lvi as i64,
            );
        }
    }
    if msg == 524u32 {
        catalog_go(
            b,
            if ((((wp >> 16) & 65535u64) as u16) as i32) == 1 {
                (-1i32)
            } else {
                1
            },
        );
        (*reply) = 1i64;
        return true;
    }
    if msg == 273u32 && ((((wp >> 16) & 65535u64) as u16) as i32) == 0 {
        'cases1: {
            match ((wp & 65535u64) as u16) as i32 {
                B_PREVIOUS => {
                    catalog_go(b, -1i32);
                    return true;
                }
                B_FORWARD => {
                    catalog_go(b, 1);
                    return true;
                }
                B_STARRED => {
                    (*b).favorites = !(*b).favorites;
                    catalog_navigate(b);
                    return true;
                }
                B_MODE => {
                    catalog_mode(b, !c.tiles.get());
                    return true;
                }
                B_SUBFOLDERS => {
                    c.forced.set(false);
                    (*b).deep = !(*b).deep;
                    catalog_save_view(b);
                    catalog_results(b);
                    return true;
                }
                B_PLANTS => {
                    dispatch_browser(PLANT_CHOOSE);
                    return true;
                }
                B_PARAMETER => {
                    catalog_pop(b, c.term_count() - 1);
                    return true;
                }
                B_TERMS => {
                    catalog_filters(b);
                    return true;
                }
                _ => {}
            }
        }
    }
    if msg != 78u32 {
        return false;
    }
    let n: *mut tagNMHDR = lp as *mut tagNMHDR;
    if (*n).hwndFrom == (*b).tree {
        if (*n).code == (-451i32 as u32) {
            let folder: *mut Json = row_of(
                b,
                (SendMessageW(
                    (*b).tree,
                    (4352 + 10) as u32,
                    9u64,
                    (null_mut::<c_void>() as i64),
                ) as *mut c_void),
            );
            c.forced.set(false);
            if !folder.is_null() && !(strcmp(id(folder), &raw mut (*b).filter_path as *mut i8) == 0)
            {
                snprintf(
                    &raw mut (*b).filter_path as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s".as_ptr().cast_mut(),
                    id(folder),
                );
                (*b).selected[0] = 0 as i8;
                catalog_navigate(b);
            }
            return true;
        }
        if (*n).code == (-455i32 as u32) {
            catalog_save_expansion(b);
            return true;
        }
        return false;
    }
    if (*n).hwndFrom != c.list {
        return false;
    }
    if (*n).code == (-177i32 as u32) {
        let item: *mut tagLVITEMW = &raw mut (*(lp as *mut tagLVDISPINFOW)).item;
        if ((*item).mask & 2u32) != 0 {
            (*item).iImage = catalog_image(b, (*item).iItem, false);
        }
        return true;
    }
    if (*n).code == (-158i32 as u32) {
        let tip: *mut tagNMLVGETINFOTIPW = lp as *mut tagNMLVGETINFOTIPW;
        let snapshot = catalog_row(&c, (*tip).iItem);
        let r = snapshot.raw();
        if !r.is_null() {
            let mut details = fixed_text::<2048>(&catalog_result_details(
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(r),
                PlanRef::from_raw(asset_of(r)),
                false,
            ));
            wide(
                (*tip).pszText,
                (*tip).cchTextMax,
                &raw mut details as *mut i8,
            );
        }
        return true;
    }
    if (*n).code == (-101i32 as u32) {
        let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
        if ((*lv).uChanged & 8u32) != 0 && (((*lv).uNewState ^ (*lv).uOldState) & 2u32) != 0 {
            if (SendMessageW(c.list, (4096 + 50) as u32, 0u64, 0i64) as u32) == 0 {
                (*b).selected[0] = 0 as i8;
            }
            preview_selection(b);
        }
        return true;
    }
    if (*n).code == (-2i32 as u32) || (*n).code == (-4i32 as u32) {
        let i: i32 = (if (*n).code == (-4i32 as u32) {
            (SendMessageW(
                c.list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32)
        } else {
            (*(lp as *mut tagNMITEMACTIVATE)).iItem
        });
        if i >= 0 {
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = (2 | 1) as u32;
                _macro_lvi.state = (2 | 1) as u32;
                SendMessageW(
                    c.list,
                    (4096 + 43) as u32,
                    i as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
            PostMessageW(
                (*b).host,
                (32768 + 68) as u32,
                (*b).generation as u64,
                i as i64,
            );
        }
        return true;
    }
    return false;
}

unsafe fn tree_menu(b: *mut Browser, mut point0: tagPOINT) {
    if point0.x == (-1i32) && point0.y == (-1i32) {
        let handle = SendMessageW((*b).tree, 4352 + 10, 9, 0) as *mut c_void;
        if let Some(r) = tree_item_rect((*b).tree, handle, true) {
            point0 = tagPOINT {
                x: r.left,
                y: r.bottom,
            };
            ClientToScreen((*b).tree, &raw mut point0);
        } else {
            GetCursorPos(&raw mut point0);
        }
    } else {
        let mut hit: tagTVHITTESTINFO = tagTVHITTESTINFO {
            pt: point0,
            ..Default::default()
        };
        ScreenToClient((*b).tree, &raw mut hit.pt);
        let item: *mut c_void =
            SendMessageW((*b).tree, (4352 + 17) as u32, 0u64, &raw mut hit as i64) as *mut c_void;
        if item.is_null() || (hit.flags & ((((2 | 4) | 64) | 32) as u32)) == 0 {
            menu(b, point0, false);
            return;
        }
        (SendMessageW((*b).tree, (4352 + 11) as u32, 9u64, item as i64) as i32);
    }
    menu(b, point0, true);
}

unsafe extern "C" fn browser_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    sid;
    let Some(owner) = registered_panel(data) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let b = owner.state.as_ptr();
    if msg == ((32768 + 55) as u32) && !(*b).layer_grid.is_null() {
        setbool(
            app().prefs.get(),
            c"layersTree".as_ptr().cast_mut(),
            wp != 0u64,
        );
        preferences_save();
        KillTimer(h, 1u64);
        size_browser(b);
        browser_refresh(P_LAYERS, true);
        SetFocus(if wp != 0 {
            (*b).tree
        } else {
            GetDlgItem((*b).layer_grid, 10)
        });
        return 0i64;
    }
    if msg == 5u32 {
        size_browser(b);
        return 0i64;
    }
    if (msg == 43u32
        && (*b).strip.is_some()
        && wp >= (B_RECENT as u64)
        && wp < ((B_RECENT + RECENT_SWATCHES) as u64))
    {
        draw_swatch(b, lp as *mut tagDRAWITEMSTRUCT, (wp as i32) - B_RECENT);
        return 1i64;
    }
    if msg == 43u32 && wp == (B_PREVIEW as u64) {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        draw_browser_preview(b, (*di).hDC, (*di).rcItem);
        return 1i64;
    }
    if msg == 275u32 && wp == 3u64 {
        catalog_load_visible(b);
        return 0i64;
    }
    if (msg == 275 && wp == 2)
        || (msg == 276 && !(*b).slider.is_null() && lp as *mut c_void == (*b).slider)
    {
        if let Some(route) = panel_route(b) {
            route.advance(msg == 275);
            return 0;
        }
    }
    if (*b).filling {
        return DefSubclassProc(h, msg, wp, lp);
    }
    if !(*b).child_list.is_null() && msg == 123u32 && (wp as *mut c_void) == (*b).child_list {
        let mut pt: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        if pt.x == (-1i32) && pt.y == (-1i32) {
            pt = tagPOINT { x: 12, y: 12 };
            ClientToScreen((*b).child_list, &raw mut pt);
        }
        menu(b, pt, false);
        return 0i64;
    }
    if !(*b).child_list.is_null() && msg == 78 && lp != 0 {
        // SAFETY: WM_NOTIFY lends a header. Check the sending list
        // before interpreting any notification-specific fields.
        let header = unsafe { (lp as *const tagNMHDR).read_unaligned() };
        if header.hwndFrom == (*b).child_list {
            if let Some(list) = PaletteList::capture(b) {
                unsafe { list.notify(header, lp) }
            }
            return 0;
        }
    }
    if (*b).catalog.is_some() {
        let mut reply: i64 = 0i64;
        if catalog_message(b, msg, wp, lp, &raw mut reply) {
            return reply;
        }
    }
    if msg == ((32768 + 67) as u32) {
        if wp == ((*b).generation as u64) {
            let selected_row = current_row(b);
            let row = selected_row.raw();
            if lp == 0 || lp == (handle_of(b, row) as i64) {
                activate(b, row);
            }
        }
        return 0i64;
    }
    if msg == 273u32 {
        if ((*b).index == P_WALK
            && (((wp & 65535u64) as u16) as i32) >= B_PREV_KEY
            && (((wp & 65535u64) as u16) as i32) <= B_KEY_LIST)
        {
            if ((((wp >> 16) & 65535u64) as u16) as i32)
                == (if (((wp & 65535u64) as u16) as i32) == B_KEY_LIST {
                    1
                } else {
                    0
                })
            {
                route_button(b, ((wp & 65535u64) as u16) as i32);
            }
            return 0i64;
        }
        if (*b).strip.is_some() && (strip_command(b, wp) as i32) != 0 {
            return 0i64;
        }
        'cases1: {
            match ((wp & 65535u64) as u16) as i32 {
                B_SEARCH => {
                    if ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
                        SetTimer(h, 1u64, 135u32, None);
                    }
                    return 0i64;
                }
                B_PLAN_TOTAL | B_FLOOR_TOTAL => {
                    if (*b).index == P_ESTIMATE && ((((wp >> 16) & 65535u64) as u16) as i32) == 0 {
                        setstr(
                            ensure(
                                app().prefs.get(),
                                c"estimatingList".as_ptr().cast_mut(),
                                OBJECT,
                            ),
                            c"panelScope".as_ptr().cast_mut(),
                            if (((wp & 65535u64) as u16) as i32) == B_PLAN_TOTAL {
                                c"all".as_ptr().cast_mut()
                            } else {
                                c"level".as_ptr().cast_mut()
                            },
                        );
                        populate(b);
                        SetTimer(app().main.get(), 8u64, 300u32, None);
                    }
                    return 0i64;
                }
                B_VALUE | B_OPTION => {
                    if ((((wp & 65535u64) as u16) as i32) == B_VALUE
                        && ((((wp >> 16) & 65535u64) as u16) as i32) == 768)
                        || ((((wp & 65535u64) as u16) as i32) == B_OPTION
                            && ((((wp >> 16) & 65535u64) as u16) as i32) == 1)
                    {
                        EnableWindow((*b).use_, 1);
                    }
                    return 0i64;
                }
                B_USE => {
                    let ui = PropertyControls::capture(b, false);
                    let row = current_row(b);
                    if ui.as_ref().is_some_and(|ui| !ui.current()) {
                        return 0;
                    }
                    if ui.is_some() && !(*b).property(row.view()).is_null() {
                        property_apply(b);
                    } else {
                        activate(b, row.raw());
                    }
                    return 0i64;
                }
                B_FAV => {
                    if (*b).index == P_HISTORY {
                        dispatch_browser(REDO);
                    } else {
                        favorite(b, current_row(b).raw());
                    }
                    return 0i64;
                }
                B_HOME => {
                    if (*b).index == P_HISTORY {
                        dispatch_browser(UNDO);
                    } else {
                        browser_reveal((*b).index, c"".as_ptr().cast_mut());
                    }
                    return 0i64;
                }
                B_MORE => {
                    let mut r: tagRECT = tagRECT::default();
                    GetWindowRect((*b).more, &raw mut r);
                    menu(
                        b,
                        tagPOINT {
                            x: r.left,
                            y: r.bottom,
                        },
                        false,
                    );
                    return 0i64;
                }
                _ => {}
            }
        }
    }
    if msg == 275u32 && wp == 1u64 {
        KillTimer(h, 1u64);
        populate(b);
        return 0i64;
    }
    if msg == 123u32 && (wp as *mut c_void) == (*b).tree {
        tree_menu(
            b,
            tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
        );
        return 0i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).hwndFrom != (*b).tree {
            return DefSubclassProc(h, msg, wp, lp);
        }
        if (*b).index == P_ESTIMATE && (*n).code == (-12i32 as u32) {
            return draw_cost(b, lp as *mut tagNMTVCUSTOMDRAW);
        }
        if (*n).code == (-414i32 as u32) {
            let tip: *mut tagNMTVGETINFOTIPW = lp as *mut tagNMTVGETINFOTIPW;
            let row: *mut Json = row_of(b, (*tip).hItem);
            if (*text(row, c"hint".as_ptr().cast_mut())) != 0 {
                wide(
                    (*tip).pszText,
                    (*tip).cchTextMax,
                    text(row, c"hint".as_ptr().cast_mut()),
                );
            }
            return 0i64;
        }
        if ((*b).strip.is_some() || ((*b).catalog.is_none() && (*b).pictures.cache.is_some()))
            && (*n).code == (-452i32 as u32)
        {
            let item: *mut tagTVITEMW = &raw mut (*(lp as *mut tagTVDISPINFOW)).item;
            let Some(index) = (*b).tagged_index((*item).lParam) else {
                return 0;
            };
            let row = (*b).rows_view().at(index as i32).as_ptr().cast_mut();
            let i: i32 = if let Some(f) = (*b).strip.clone() {
                let icons = f.icons.borrow().clone();
                icons
                    .and_then(|icons| swatch_index(&icons, asset_of(row)))
                    .unwrap_or(-2)
            } else {
                catalog_image(b, index as i32, false)
            };
            if ((*item).mask & 2u32) != 0 {
                (*item).iImage = i;
            }
            if ((*item).mask & 32u32) != 0 {
                (*item).iSelectedImage = i;
            }
            return 0i64;
        }
        if (*n).code == (-451i32 as u32) {
            preview_selection(b);
            return 0i64;
        }
        if (*n).code == (-4i32 as u32) {
            PostMessageW(h, (32768 + 67) as u32, (*b).generation as u64, 0i64);
            return 0i64;
        }
        if (*n).code == (-2i32 as u32) || (*n).code == (-3i32 as u32) {
            let mut hit: tagTVHITTESTINFO = tagTVHITTESTINFO::default();
            GetCursorPos(&raw mut hit.pt);
            ScreenToClient((*b).tree, &raw mut hit.pt);
            let item: *mut c_void =
                SendMessageW((*b).tree, (4352 + 17) as u32, 0u64, &raw mut hit as i64)
                    as *mut c_void;
            if item.is_null() || (hit.flags & (((2 | 4) | 64) as u32)) == 0 {
                return 0i64;
            }
            (SendMessageW((*b).tree, (4352 + 11) as u32, 9u64, item as i64) as i32);
            let r: *mut Json = row_of(b, item);
            let type_: i32 = num(r, c"type".as_ptr().cast_mut()) as i32;
            let single: bool = type_ == NODE_COST
                || type_ == NODE_ASSET
                || type_ == NODE_LAYER
                || type_ == NODE_STEP
                || type_ == NODE_COMMAND;
            if type_ != NODE_FOLDER && (single as i32) == (((*n).code == (-2i32 as u32)) as i32) {
                PostMessageW(h, (32768 + 67) as u32, (*b).generation as u64, item as i64);
                return 1i64;
            }
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn part(
    b: *mut Browser,
    cls: *mut u16,
    label: *mut u16,
    style: u32,
    control: i32,
) -> *mut c_void {
    let h: *mut c_void = CreateWindowExW(
        0u32,
        cls,
        label,
        ((1073741824 | 67108864) as u32) | style,
        0,
        0,
        1,
        1,
        (*b).host,
        (control as i64) as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    SendMessageW(h, 48u32, app().font.get() as u64, 0i64);
    return h;
}

#[no_mangle]
pub unsafe extern "C" fn browser_init(index: i32, parent: *mut c_void) {
    let Some(owner) = register_panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    let prefs: *mut Json = get(
        get(app().prefs.get(), c"panelDisplay".as_ptr().cast_mut()),
        panel_id(index),
    );
    (*b).show_preview = (has_preview(index) as i32) != 0
        && (option(prefs, c"preview".as_ptr().cast_mut(), true) as i32) != 0;
    (*b).show_details = option(prefs, c"details".as_ptr().cast_mut(), true);
    (*b).deep = option(prefs, c"subfolders".as_ptr().cast_mut(), true);
    (*b).host = CreateWindowExW(
        65536u32,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((1073741824 | 67108864) | 33554432) | 256) as u32,
        0,
        0,
        1,
        1,
        parent,
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if (*b).host.is_null() {
        unregister_panel(index, owner.ticket);
        return;
    }
    if SetWindowSubclass((*b).host, browser_proc, 1, owner.ticket) == 0 {
        unregister_panel(index, owner.ticket);
        DestroyWindow((*b).host);
        return;
    }
    (*b).search = part(
        b,
        wide_ptr!("EDIT"),
        wide_ptr!(""),
        ((128 | 8388608) | 65536) as u32,
        B_SEARCH,
    );
    SendMessageW((*b).search, 197u32, (512 - 1) as u64, 0i64);
    SendMessageW(
        (*b).search,
        (5376 + 1) as u32,
        1u64,
        (if (asset_panel(index) as i32) != 0 {
            wide_ptr!("Search items or path:")
        } else {
            wide_ptr!("Search")
        }) as i64,
    );
    (*b).more = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("..."),
        (0 | 65536) as u32,
        B_MORE,
    );
    if index == P_HISTORY {
        (*b).home = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("Undo"),
            (0 | 65536) as u32,
            B_HOME,
        );
        (*b).favorite = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("Redo"),
            (0 | 65536) as u32,
            B_FAV,
        );
    }
    if asset_panel(index) {
        (*b).home = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("↑"),
            (0 | 65536) as u32,
            B_HOME,
        );
        (*b).favorite = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("☆"),
            (0 | 65536) as u32,
            B_FAV,
        );
    }
    (*b).tree = part(
        b,
        wide_ptr!("SysTreeView32"),
        wide_ptr!(""),
        ((((((1 | 4) | 2) | 32) | 2048) | 8388608) | 65536) as u32,
        B_TREE,
    );
    if has_preview(index) {
        (*b).preview = part(
            b,
            wide_ptr!("STATIC"),
            wide_ptr!(""),
            ((13 | 256) | 8388608) as u32,
            B_PREVIEW,
        );
        SetWindowSubclass((*b).preview, preview_proc, 1u64, (*b).ticket);
    }
    if doc_panel(index) {
        (*b).slider = part(
            b,
            wide_ptr!("msctls_trackbar32"),
            wide_ptr!(""),
            ((0 | (if index == P_WALK { 0 } else { 16 })) | 65536) as u32,
            B_SLIDER,
        );
        SendMessageW(
            (*b).slider,
            (1024 + 6) as u32,
            1u64,
            (((((((0u64 & 65535u64) as u16) as u32)
                | ((((1000u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                as i64),
        );
    }
    if index == P_WALK {
        const LABELS: [*mut u16; 10] = [
            wide_ptr!("|<"),
            wide_ptr!("<"),
            wide_ptr!(">"),
            wide_ptr!(">|"),
            wide_ptr!("|▶"),
            wide_ptr!("Play"),
            wide_ptr!("Define..."),
            wide_ptr!("Camera"),
            wide_ptr!("Record..."),
            wide_ptr!("Edit key..."),
        ];
        const HINTS: [*mut u16; 10] = [
            wide_ptr!("Previous key frame"),
            wide_ptr!("Previous frame"),
            wide_ptr!("Next frame"),
            wide_ptr!("Next key frame"),
            wide_ptr!("Play from the beginning"),
            wide_ptr!("Play or pause the preview"),
            wide_ptr!("Walkthrough Path Specification"),
            wide_ptr!("Create Camera View from this frame"),
            wide_ptr!("Record a walkthrough along this path"),
            wide_ptr!("Edit or clear this key frame"),
        ];
        let tips: *mut c_void = CreateWindowExW(
            0u32,
            wide_ptr!("tooltips_class32"),
            null_mut::<u16>(),
            (2147483648u32 | 1u32) | 2u32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            (*b).host,
            null_mut::<c_void>(),
            app().instance.get(),
            null_mut::<c_void>(),
        );
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut u16; 10]>() / size_of::<*mut u16>()) as i32)) {
                {
                    let button: *mut c_void = part(
                        b,
                        wide_ptr!("BUTTON"),
                        LABELS[k as usize],
                        (0 | 65536) as u32,
                        B_PREV_KEY + k,
                    );
                    control_tip(tips, (*b).host, button, HINTS[k as usize]);
                }
                k += 1;
            }
        }
        (*b).key_list = part(
            b,
            wide_ptr!("COMBOBOX"),
            wide_ptr!(""),
            ((3 | 2097152) | 65536) as u32,
            B_KEY_LIST,
        );
    }
    (*b).info = if index == P_BROWSER || (doc_panel(index) as i32) != 0 {
        part(
            b,
            wide_ptr!("EDIT"),
            wide_ptr!(""),
            (((4 | 2048) | 64) | 2097152) as u32,
            B_INFO,
        )
    } else {
        part(
            b,
            wide_ptr!("STATIC"),
            wide_ptr!(""),
            ((0 | 128) | 16384) as u32,
            B_INFO,
        )
    };
    (*b).status = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((12 | 512) | 128) | 16384) as u32,
        B_STATUS,
    );
    (*b).use_ = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Open"),
        (0 | 65536) as u32,
        B_USE,
    );
    if index == P_ESTIMATE {
        part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("All floors"),
            (((4 | 4096) | 65536) | 131072) as u32,
            B_PLAN_TOTAL,
        );
        part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("This floor"),
            ((4 | 4096) | 65536) as u32,
            B_FLOOR_TOTAL,
        );
    }
    if index == P_PROPERTIES {
        (*b).value = part(
            b,
            wide_ptr!("EDIT"),
            wide_ptr!(""),
            ((65536 | 8388608) | 128) as u32,
            B_VALUE,
        );
        SendMessageW((*b).value, 197u32, 1023u64, 0i64);
        (*b).option = part(
            b,
            wide_ptr!("COMBOBOX"),
            wide_ptr!(""),
            ((3 | 2097152) | 65536) as u32,
            B_OPTION,
        );
    }
    if index == P_MATERIALS {
        init_strip(b);
    }
    if index == P_BROWSER {
        catalog_init(b);
    }
    if index == P_PALETTE {
        palette_init(b);
    }
    if index == P_LAYERS {
        (*b).layer_grid = create_layer_panel((*b).host);
    }
    browser_scale(b);
    theme_apply((*b).host);
    (*b).filling = false;
}

#[no_mangle]
pub unsafe extern "C" fn browser_control(index: i32, id0: i32) -> *mut c_void {
    if index < 0 || index >= PANEL_COUNT {
        return null_mut::<c_void>();
    }
    let Some(owner) = panel(index) else {
        return null_mut();
    };
    let b = owner.state.as_ptr();
    return if id0 != 0 {
        GetDlgItem((*b).host, id0)
    } else {
        (*b).host
    };
}

#[no_mangle]
pub unsafe extern "C" fn browser_position(index: i32, r: tagRECT, show: bool) {
    if index < 0 || index >= PANEL_COUNT {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    (*b).visible = show;
    let rescale: bool = (show as i32) != 0 && (*b).dpi != ui_dpi();
    if rescale {
        browser_scale(b);
    }
    place_pixels(
        (*b).host,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        show,
    );
    if rescale {
        size_browser(b);
    }
    if !show {
        free_preview(b);
    }
}

#[no_mangle]
pub unsafe extern "C" fn browser_refresh(index: i32, model: bool) {
    if index < 0 || index >= PANEL_COUNT {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    if !(*b).visible || (*b).host.is_null() || ((*b).filling as i32) != 0 {
        return;
    }
    let rev: u64 = app().current_revision().unwrap_or(0);
    let view: i32 = view_active();
    let mut changed0: bool =
        (*b).revision != rev || (*b).level != app().level.get() || (*b).view != view;
    if index == P_PROJECT || index == P_CAMERAS {
        let stamp = wide_content(&app().path.get())
            .iter()
            .fold(0u32, |hash, &unit| {
                hash.wrapping_mul(31).wrapping_add(u32::from(unit))
            });
        let page = open_page();
        let n = view_count();
        changed0 |= (*b).open_views != n || (*b).open_page != page || (*b).file_stamp != stamp;
        (*b).open_views = n;
        (*b).open_page = page;
        (*b).file_stamp = stamp;
    }
    let selection = if matches!(index, P_LAYERS | P_PROPERTIES) || asset_panel(index) {
        // SAFETY: no panel or control calls until both the ID and stamp
        // have been copied from their current owners.
        let editor = app();
        let rows = unsafe { selected_items(PlanRef::from_raw(plan()), &editor) };
        let active = rows
            .as_ref()
            .and_then(|rows| rows.first())
            .map_or(c"", |item| item.row.id());
        let mut stamp = 0;
        for item in rows.as_deref().unwrap_or_default() {
            stamp = item.row.field(c"id").stamp(stamp);
            if item.row.id().is_empty() {
                stamp ^= item.row.as_ptr() as usize as u64;
            }
        }
        let changed = rows.is_none()
            || fixed_cstr(&(*b).active_item) != active
            || stamp != (*b).selection_stamp;
        (*b).active_item = fixed_text(active);
        (*b).selection_stamp = stamp;
        changed
    } else {
        false
    };
    let mut tools: bool = app().tool.get() != (*b).tool || app().variant.get() != (*b).variant;
    if index == P_PROPERTIES {
        let stamp = PropertyTool::capture().stamp;
        tools |= stamp != (*b).tool_stamp;
        (*b).tool_stamp = stamp;
    }
    (*b).revision = rev;
    (*b).level = app().level.get();
    (*b).view = view;
    (*b).tool = app().tool.get();
    (*b).variant = app().variant.get();
    if !(*b).child_list.is_null()
        && (*(&raw mut (*b).query as *mut u16)) == 0
        && !model
        && (*b).rows.is_some()
        && !changed0
        && !tools
        && owner.palette.rows.borrow().as_ref().is_some_and(|rows| {
            read_palette(|p| p.style(p.current(PaletteContext::current())) == rows.style)
        })
    {
        palette_update(b);
        return;
    }
    if let Some(f) = (*b).strip.clone() {
        if model {
            if let Some(icons) = f.icons.borrow().clone() {
                icons.clear();
            }
            f.uses.take();
        }
        update_strip(
            b,
            (model as i32) != 0 || (changed0 as i32) != 0 || (tools as i32) != 0,
        );
        if f.used.get() && (model || changed0) {
            populate(b);
            return;
        }
        if model {
            InvalidateRect((*b).tree, null_mut::<tagRECT>(), 0);
        }
    }
    if !model
        && !changed0
        && !selection
        && !((tools as i32) != 0
            && (index == P_PALETTE || index == P_PROPERTIES || index == P_BROWSER))
    {
        return;
    }
    if !(*b).layer_grid.is_null() && !flag(app().prefs.get(), c"layersTree".as_ptr().cast_mut()) {
        refresh_layer_panel((*b).layer_grid);
        return;
    }
    if (asset_panel(index) as i32) != 0
        && (*b).rows.is_some()
        && catalog_stamp(b) == (*b).catalog_stamp
    {
        if (selection as i32) != 0 || (changed0 as i32) != 0 || (model as i32) != 0 {
            preview_selection(b);
        } else if (*b).catalog.is_some() && (tools as i32) != 0 {
            catalog_buttons(
                b,
                SendMessageW((*b).catalog_list(), (4096 + 4) as u32, 0u64, 0i64) as i32,
            );
        }
        return;
    }
    populate(b);
}

#[no_mangle]
pub unsafe extern "C" fn browser_reveal(index: i32, key: *mut i8) {
    if index < 0 || index >= PANEL_COUNT {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    if (*b).host.is_null() {
        return;
    }
    let mut path: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut path as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        if !key.is_null() {
            key
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    (*b).filling = true;
    KillTimer((*b).host, 1u64);
    SetWindowTextW((*b).search, wide_ptr!(""));
    (*b).favorites = false;
    if index == P_WALK {
        (*b).show_preview = true;
    }
    if asset_panel(index) {
        snprintf(
            &raw mut (*b).filter_path as *mut i8,
            size_of::<[i8; 1024]>(),
            c"%s".as_ptr().cast_mut(),
            &raw mut path as *mut i8,
        );
    }
    if let Some(c) = (*b).catalog.clone() {
        c.navigation.borrow_mut().terms.clear();
        c.forced.set(path[0] != 0);
        c.results.set(true);
        (*b).selected[0] = 0 as i8;
        (*b).filling = false;
        if c.items.borrow().is_none() {
            populate(b);
        } else {
            catalog_navigate(b);
        }
        catalog_save_expansion(b);
        return;
    }
    snprintf(
        &raw mut (*b).selected as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        &raw mut path as *mut i8,
    );
    (*b).filling = false;
    populate(b);
    if (*(&raw mut path as *mut i8)) != 0 {
        let r: *mut Json = (*b)
            .rows_view()
            .find_id(fixed_cstr(&path))
            .as_ptr()
            .cast_mut();
        if !r.is_null() {
            let h: *mut c_void = handle_of(b, r);
            (SendMessageW((*b).tree, (4352 + 2) as u32, 2u64, h as i64) as i32);
            (SendMessageW((*b).tree, (4352 + 20) as u32, 0u64, h as i64) as i32);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn browser_input(m: *mut tagMSG) -> bool {
    if (*m).hwnd.is_null() || (*m).message != 256u32 {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < PANEL_COUNT {
            {
                let Some(owner) = panel(i) else {
                    i += 1;
                    continue 'cycle1;
                };
                let b = owner.state.as_ptr();
                if (*b).host.is_null() || !(*b).visible || IsChild((*b).host, (*m).hwnd) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ctrl: bool = ((GetKeyState(17) as i32) < 0);
                let shift: bool = ((GetKeyState(16) as i32) < 0);
                if view_shortcut(
                    (*m).wParam as i32,
                    ctrl,
                    shift,
                    ((GetKeyState(18) as i32) < 0),
                ) {
                    return true;
                }
                if !(*b).value.is_null() && ((*m).hwnd == (*b).value || (*m).hwnd == (*b).option) {
                    if (*m).hwnd == (*b).option
                        && ((SendMessageW((*b).option, 343u32, 0u64, 0i64) as u32) as i32) != 0
                    {
                        TranslateMessage(m);
                        DispatchMessageW(m);
                        return true;
                    }
                    if (*m).wParam == 27u64 {
                        if let Some(ui) = PropertyControls::capture(b, true) {
                            let row = current_row(b);
                            if let Some(field) = ui.snapshot(row.view()) {
                                ui.restore(
                                    field.view(),
                                    PropertyFormat::read(PlanRef::from_raw(plan())),
                                );
                            }
                        }
                        return true;
                    }
                    if (*m).wParam == 13u64 {
                        property_apply(b);
                        return true;
                    }
                    if (*m).hwnd == (*b).value && (ctrl as i32) != 0 && (*m).wParam == 65u64 {
                        SendMessageW((*m).hwnd, 177u32, 0u64, -1i32 as i64);
                        return true;
                    }
                }
                if !(*b).layer_grid.is_null() && (layer_panel_key((*b).layer_grid, m) as i32) != 0 {
                    return true;
                }
                if i == P_HISTORY
                    && (*m).hwnd == (*b).tree
                    && ((*m).wParam == 38u64 || (*m).wParam == 40u64)
                {
                    dispatch_browser(if (*m).wParam == 38u64 { UNDO } else { REDO });
                    return true;
                }
                if (*b).catalog.is_some() && (catalog_key(b, m, ctrl, shift) as i32) != 0 {
                    return true;
                }
                if !(*b).child_list.is_null()
                    && (*m).hwnd == (*b).child_list
                    && ((*m).wParam == 13u64 || (*m).wParam == 32u64)
                {
                    if (((*m).lParam & ((1 << 30) as i64)) == 0) {
                        if let Some(list) = PaletteList::capture(b) {
                            list.activate(None, ctrl || shift)
                        }
                    }
                    return true;
                }
                if (*m).wParam == 27u64 {
                    if (*m).hwnd == (*b).search && GetWindowTextLengthW((*b).search) != 0 {
                        SetWindowTextW((*b).search, wide_ptr!(""));
                    } else {
                        SetFocus(if !workspace_active().is_null() {
                            workspace_active()
                        } else {
                            (if app().view.get() == PLAN_VIEW {
                                app().canvas.get()
                            } else {
                                app().gl.get()
                            })
                        });
                    }
                    return true;
                }
                if (*m).wParam == 13u64 && (*m).hwnd == (*b).search {
                    KillTimer((*b).host, 1u64);
                    if ((asset_panel(i) as i32) != 0
                        && GetWindowTextLengthW((*b).search) < 512 - 3
                        && !shift)
                    {
                        SendMessageW((*b).search, 177u32, -1i32 as u64, -1i32 as i64);
                        SendMessageW((*b).search, 194u32, 1u64, wide_ptr!("; ") as i64);
                    } else {
                        SetFocus(
                            if !(*b).child_list.is_null() && GetWindowTextLengthW((*b).search) == 0
                            {
                                (*b).child_list
                            } else {
                                (*b).tree
                            },
                        );
                    }
                    populate(b);
                    return true;
                }
                if (*m).wParam == 9u64 && !ctrl {
                    SetFocus(GetNextDlgTabItem((*b).host, (*m).hwnd, shift as i32));
                    return true;
                }
                if (*m).wParam == 116u64 {
                    populate(b);
                    return true;
                }
                if (ctrl as i32) != 0 && (*m).wParam == 70u64 {
                    SetFocus((*b).search);
                    SendMessageW((*b).search, 177u32, 0u64, -1i32 as i64);
                    return true;
                }
                if (ctrl as i32) != 0 && (*m).wParam == 83u64 {
                    dispatch_browser(if (shift as i32) != 0 {
                        SAVE_AS
                    } else {
                        SAVE_PLAN
                    });
                    return true;
                }
                if (*m).hwnd == (*b).tree && (*m).wParam == 13u64 {
                    activate(
                        b,
                        row_of(
                            b,
                            (SendMessageW(
                                (*b).tree,
                                (4352 + 10) as u32,
                                9u64,
                                (null_mut::<c_void>() as i64),
                            ) as *mut c_void),
                        ),
                    );
                    return true;
                }
                if (*m).hwnd == (*b).tree
                    && !ctrl
                    && !shift
                    && (i == P_PROJECT || i == P_CAMERAS)
                    && ((*m).wParam == 113u64 || (*m).wParam == 46u64)
                {
                    project_action(
                        b,
                        &current_row(b),
                        if (*m).wParam == 113u64 {
                            PB_RENAME
                        } else {
                            PB_DELETE
                        },
                    );
                    return true;
                }
                if (*m).hwnd == (*b).search && (ctrl as i32) != 0 && (*m).wParam == 65u64 {
                    SendMessageW((*b).search, 177u32, 0u64, -1i32 as i64);
                    return true;
                }
                TranslateMessage(m);
                DispatchMessageW(m);
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn browser_dispose() {
    if CLOSING_PANELS.get() {
        return;
    }
    scoped_value(&CLOSING_PANELS, true, || {
        // Remove every callback registration before DestroyWindow can
        // reenter another panel. Outstanding callbacks retain their Rc.
        let panels = PANELS.take();
        for owner in panels.into_iter().flatten() {
            let b = owner.state.as_ptr();
            (*b).filling = true;
            (*b).visible = false;
            let host = (*b).host;
            if !host.is_null() {
                KillTimer(host, 1);
                if let Some(route) = owner.route.take() {
                    route.timer.take();
                }
                DestroyWindow(host);
                (*b).host = null_mut();
            }
        }
    });
}

#[cfg(test)]
mod catalog_tests {
    use super::*;

    fn data(bytes: &[u8]) -> json::Owned {
        json::Owned::from_bytes(bytes).unwrap()
    }

    fn catalogs(root: PlanRef<'_>) -> Catalogs<'_> {
        Catalogs {
            library: root,
            plan: root.field(c"plan"),
            user: root.field(c"user"),
            favorites: root.field(c"favorites"),
        }
    }

    #[test]
    fn replacement_checks_group_and_keeps_the_wall_face_and_ceiling_mount() {
        let mut plan = data(
            br#"{
            "levels":[{"id":"L","height":96}],
            "walls":[{"levelId":"L","a":{"x":0,"y":0},"b":{"x":120,"y":0},"thickness":6}],
            "objects":[{"id":"o","levelId":"L","x":24,"y":11,"depth":16,"label":"Old"}],
            "openings":[{"id":"d"}]
        }"#,
        );
        let asset=data(br#"{"id":"light","height":10,"depth":8,"mount":"ceiling","defaultProps":{"quantity":2}}"#);
        let keys = [
            std::ptr::dangling_mut(),
            plan.view().field(c"objects").at(0).as_ptr().cast_mut(),
            plan.view().field(c"openings").at(0).as_ptr().cast_mut(),
        ];
        assert_eq!(
            replace_rows(plan.edit(), asset.view(), AssetSource::User, &keys),
            0
        );
        assert_eq!(
            replace_rows(plan.edit(), asset.view(), AssetSource::Object, &keys),
            1
        );
        std::mem::drop(asset);
        let row = plan.view().field(c"objects").at(0);
        assert_eq!(row.xy().y, 7.);
        assert_eq!(row.num(c"elevation"), 86.);
        assert_eq!(row.field(c"props").num(c"quantity"), 2.);
        assert!(!row.has(c"label"));
        assert!(!plan.view().field(c"openings").at(0).has(c"catalogId"));
    }

    #[test]
    fn catalog_search_preserves_paths_phrases_credits_and_aliases() {
        let book = data(br#"{"id":"123","name":"Blue book","category":" / Furniture /  Tables // ","creator":"A. Smith","collection":"My Home","keywords":["open","paper"]}"#);
        let path = AssetSource::Object.path(book.view()).unwrap();
        assert_eq!(path.as_c_str(), c"core/Interiors/Furniture/Tables");
        let search = CatalogSearch::new(book.view(), AssetSource::Object, &path, 0);
        for query in [
            "",
            " ; ; ",
            "\"blue book\";object 123",
            "PaTH : Core Catalogs / Interiors / Furniture; smith",
            "open paper \"my home\"",
            "path:\"Furniture / Tables\"",
        ] {
            assert!(search.matches(&terminated(query)), "{query}");
        }
        for query in [
            "\"blue paper\"",
            "path: User Catalog",
            "path:paper",
            "open maple",
        ] {
            assert!(!search.matches(&terminated(query)), "{query}");
        }
        assert!(!search.matches(&[65; 512]));
        assert!(search.matches(&[66, 0, 0xd800]));
        assert!(in_folder(c"core/foo/bar", c"core/foo", true));
        assert!(!in_folder(c"core/foos", c"core/foo", true));
        assert!(!in_folder(c"core/foo/bar", c"core/foo", false));
        assert!(in_folder(c"core/foo", c"core/foo", false));
    }

    #[test]
    fn thumbnail_queue_is_bounded_and_ignores_duplicate_or_bad_rows() {
        let mut images = CatalogImages::default();
        let request = |row| ThumbnailRequest { generation: 8, row };
        assert!(!images.enqueue(request(-1)));
        assert!(!images.enqueue(request(PANEL_ROWS as i32)));
        assert!(images.enqueue(request(0)));
        assert!(!images.enqueue(request(0)));
        for i in 1..=CATALOG_ICONS {
            assert!(!images.enqueue(request(i)));
        }
        assert_eq!(images.pending.len(), CATALOG_ICONS as usize);
        for i in 0..CATALOG_ICONS {
            assert_eq!(images.pending.pop_front(), Some(request(i)));
        }
        assert!(images.enqueue(request(0)));
        let mut slots = ThumbnailSlots::default();
        assert_eq!(slots.lookup(0), None);
        for i in 0..CATALOG_ICONS as usize * 6 {
            let slot = slots.reserve();
            assert_eq!(slot, i % CATALOG_ICONS as usize);
            assert_eq!(slots.hashes[slot], None);
            slots.hashes[slot] = Some(i as u64);
        }
        assert_eq!(slots.lookup(0), None);
        assert_eq!(slots.lookup(CATALOG_ICONS as u64 * 5), Some(0));
    }

    #[test]
    fn swatches_check_the_entire_output_and_preserve_the_checkerboard() {
        let material = BrowserMaterial(MaterialMap {
            color: 0x123456,
            opacity: 0.,
            ..Default::default()
        });
        let sample = material.sample();
        let mut pixels = [0; 100];
        assert!(!swatch_pixels(&sample, 0, &mut []));
        assert!(!swatch_pixels(&sample, usize::MAX, &mut pixels));
        assert!(!swatch_pixels(&sample, 10, &mut pixels[..99]));
        assert_eq!(pixels, [0; 100]);
        assert!(swatch_pixels(&sample, 10, &mut pixels));
        assert_eq!(pixels[0], 0xfff4f4f4);
        assert_eq!(pixels[5], 0xffc0c0c0);
        assert_eq!(pixels[50], pixels[5]);
        assert_eq!(pixels[99], pixels[0]);
    }

    #[test]
    fn thumbnail_replacement_requires_both_bitmaps_and_releases_the_retired_cache() {
        let mut surface = MemorySurface::dib(12, -12).unwrap();
        // SAFETY: this private surface has never been selected for drawing elsewhere.
        unsafe { surface.pixels_mut().unwrap() }.fill(0x204080);
        let mut big = opaque_thumbnail(surface).unwrap();
        let mut small = reduced_thumbnail(&big, 6).unwrap();
        // SAFETY: the conversion finished and both bitmaps are unselected.
        assert!(unsafe { small.pixels_mut().unwrap() }
            .iter()
            .all(|&pixel| pixel == 0xff204080));
        assert!(unsafe { big.pixels_mut().unwrap() }
            .iter()
            .all(|&pixel| pixel == 0xff204080));
        let list = Rc::new(Thumbnails {
            large: BrowserImages::fixed(12).unwrap(),
            small: Some(BrowserImages::fixed(6).unwrap()),
            slots: RefCell::default(),
        });
        let weak = Rc::downgrade(&list);
        let mut state = CatalogImages {
            cache: Some(list.clone()),
            ..Default::default()
        };
        assert!(list.insert(33, &big, None).is_none());
        assert_eq!(list.slots.borrow().lookup(33), None);
        let index = list.insert(33, &big, Some(&small)).unwrap();
        assert_eq!(list.slots.borrow().lookup(33), Some(index as usize));
        state.cache = None;
        assert!(weak.upgrade().is_some());
        std::mem::drop(list);
        assert!(weak.upgrade().is_none());
        assert!(reduced_thumbnail(&big, -1).is_none());
        assert!(reduced_thumbnail(&big, 113).is_none());
        assert!(BrowserImages::fixed(0).is_none());
    }

    #[test]
    fn catalog_paths_preserve_preference_keys_and_byte_limits() {
        for (source, category, expect) in [
            (AssetSource::Object, c"", c"core/Other/Other"),
            (
                AssetSource::Object,
                c"Plumbing / Taps",
                c"core/Interiors/Bath and Kitchen Fixtures/Taps",
            ),
            (AssetSource::Object, c"Shapes", c"core/Shapes"),
            (
                AssetSource::Style,
                c"Openings/Hinged",
                c"core/Architectural/Doorways/Hinged",
            ),
            (
                AssetSource::Style,
                c"Windows/Fixed",
                c"core/Architectural/Windows/Fixed",
            ),
            (
                AssetSource::Material,
                c"My Materials / Wood",
                c"user/Materials/Wood",
            ),
            (AssetSource::Custom, c"", c"user/Materials"),
            (AssetSource::Material, c"", c"core/Materials/Other"),
        ] {
            let mut item = json::Owned::empty_object();
            item.edit().set_text(c"category", category);
            assert_eq!(source.path(item.view()).unwrap().as_c_str(), expect);
        }
        let raw = CString::new(vec![b'x'; 2048]).unwrap();
        assert_eq!(clean_category(&raw).len(), 766);
        assert!(AssetSource::Object.path(PlanRef::empty()).is_none());
        assert_eq!(AssetSource::from_id(-1), None);
        assert_eq!(AssetSource::from_id(LIB_USER + 1), None);
    }

    #[test]
    fn catalog_index_is_a_hint_and_custom_materials_win() {
        let root = data(
            br#"{
            "items":[{"id":"a","name":"A"},{"id":"b","name":"B"}],
            "materials":[{"id":"x","name":"Factory"}],
            "user":{"customMaterials":[{"id":"x","name":"User"}]},
            "plan":{"customMaterials":[{"id":"x","name":"Drawing"}]},
            "favorites":["mat:x"]
        }"#,
        );
        let catalogs = catalogs(root.view());
        let entries = catalogs.rows(None);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[2].title.as_c_str(), c"Drawing");
        assert_eq!(
            catalogs
                .lookup(AssetSource::Object, Some(1), c"a")
                .text(c"name"),
            c"A"
        );
        assert!(catalogs
            .lookup(AssetSource::Object, Some(-1), c"gone")
            .is_null());
        let filtered = catalogs.rows(Some(AssetFilter {
            panel: P_MATERIALS,
            folder: c"",
            deep: true,
            query: &[],
            favorites: true,
            uses: None,
        }));
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title.as_c_str(), c"* Drawing");
    }

    #[test]
    fn catalog_tree_counts_descendants_and_honors_collapsed_roots() {
        let root = data(br#"{"items":[{"id":"a","category":"Furniture/Tables"},{"id":"b","category":"Furniture/Seats"}],"expanded":["core/Interiors/Furniture"]}"#);
        let mut rows = catalogs(root.view()).rows(None);
        let tree = CatalogTree::build(
            &mut rows,
            TreeOptions {
                panel: P_BROWSER,
                folder: c"",
                query: false,
                favorites: false,
                saved: Some(root.view().field(c"expanded")),
            },
        );
        for (name, count, expanded) in [
            (c"core", 2, false),
            (c"user", 0, false),
            (c"core/Interiors/Furniture", 2, true),
            (c"core/Interiors/Furniture/Seats", 1, false),
        ] {
            let index = tree.positions[name];
            let CatalogNode::Folder(folder) = &tree.nodes[index].1 else {
                panic!("expected a folder");
            };
            assert_eq!((folder.count, folder.expanded), (count, expanded));
        }
        let compact = CatalogTree::build(
            &mut rows,
            TreeOptions {
                panel: P_LIBRARY,
                folder: c"",
                query: true,
                favorites: false,
                saved: None,
            },
        );
        assert_eq!(compact.nodes.len(), 2);
        assert!(compact
            .nodes
            .iter()
            .all(|(parent, node)| parent.is_none() && matches!(node, CatalogNode::Asset(_))));
    }

    #[test]
    fn catalog_history_owns_terms_and_bounds_both_directions() {
        let mut nav = CatalogNavigation::default();
        assert_eq!(nav.position(0), None);
        assert!(!nav.push(&terminated("    ")));
        assert!(!nav.push(&[65; 512]));
        assert!(nav.push(&terminated("  Chair \t")));
        assert!(nav.push(&terminated("Chair")));
        assert_eq!(nav.terms.len(), 1);
        nav.remember(c"core", false);
        nav.remove(0);
        nav.remember(c"user", true);
        assert_eq!(nav.go(-1), Some((c"core".into(), false)));
        assert_eq!(nav.terms[0].as_c_str(), c"Chair");
        assert_eq!(nav.go(i32::MIN), None);
        assert_eq!(nav.go(i32::MAX), None);
        nav.remember(c"core/Shapes", false);
        assert_eq!(nav.go(1), None);
        for i in 1..CATALOG_TERMS {
            assert!(nav.push(&terminated(&i.to_string())));
        }
        assert!(!nav.push(&terminated("last")));
        for i in 0..60 {
            nav.remember(&CString::new(i.to_string()).unwrap(), false);
        }
        assert_eq!(nav.visits.len(), 50);
        assert_eq!(nav.go(-49), Some((c"10".into(), false)));
        assert_eq!(nav.go(-1), None);
        assert_eq!(nav.go(49), Some((c"59".into(), false)));
    }

    #[test]
    fn catalog_notifications_cannot_reuse_a_replaced_row() {
        let root = data(br#"{"items":[{"id":"first","name":"First"}]}"#);
        let pane = CatalogPane::default();
        pane.items
            .replace(Some(catalogs(root.view()).rows(None).into()));
        let tag = row_tag(pane.invalidate(), 0).unwrap();
        let selection = pane.snapshot(tag);
        let record = selection.0.as_ref().unwrap();
        assert_eq!(record.view().id(), c"obj:first");
        assert!(pane.snapshot(0).0.is_none());
        assert!(pane.snapshot(-1).0.is_none());
        assert!(pane.snapshot(tag + 1).0.is_none());
        pane.invalidate();
        assert!(pane.snapshot(tag).0.is_none());
        pane.items.take();
        assert_eq!(record.view().text(c"label"), c"First");
        assert!(row_tag(0, PANEL_ROWS).is_none());
        assert_eq!(
            row_index(row_tag(u32::MAX, 0).unwrap(), u32::MAX, 1),
            Some(0)
        );

        let mut panel = Browser::default();
        panel.start_rows();
        let (_, old) = panel.append_row(NODE_FOLDER, c"old", c"Old").unwrap();
        let original = RowSnapshot::copy(panel.tagged_row(old));
        panel.start_rows();
        let (_, new) = panel.append_row(NODE_FOLDER, c"new", c"New").unwrap();
        assert!(panel.tagged_row(old).is_null());
        assert_eq!(panel.tagged_row(new).id(), c"new");
        assert_eq!(original.0.unwrap().view().id(), c"old");
    }

    #[test]
    fn catalog_drag_only_uses_adjacent_visible_panes() {
        let weights = [1., 1.6, 0.9];
        let sizes = [160, 0, 100];
        let drag = CatalogDrag::begin(0, 4, weights, sizes).unwrap();
        assert!(CatalogDrag::begin(1, 0, weights, sizes).is_none());
        assert!(CatalogDrag::begin(u64::MAX, 0, weights, sizes).is_none());
        for delta in [i32::MIN, -23, 0, 29, i32::MAX] {
            let next = drag.move_by(delta);
            assert_eq!(next[1], weights[1]);
            assert!((next[0] + next[2] - 1.9).abs() < 1e-9);
            assert!(next[0] > 0. && next[2] > 0.);
        }
        for height in 1..=450 {
            for mask in 0..8 {
                let enabled = std::array::from_fn(|i| mask & (1 << i) != 0);
                let layout = PaneLayout::calculate(0, height, enabled, weights);
                let n = layout.sizes.iter().filter(|&&h| h > 0).count();
                assert!(n > 0);
                assert!(layout
                    .sizes
                    .iter()
                    .all(|&s| s >= 0 && (n == 1 || s == 0 || s >= 60)));
                assert_eq!(layout.splitters.iter().flatten().count(), n - 1);
                assert_eq!(
                    layout.sizes.iter().sum::<i32>() + PaneLayout::GAP * (n as i32 - 1),
                    height
                );
            }
        }
    }

    #[test]
    fn invalid_saved_sizes_and_hidden_panes_have_a_visible_fallback() {
        let mut panel = Browser::default();
        let mut prefs = data(br#"{"mode":"list","folder":"user/Materials","panels":{"preview":false,"results":false,"folders":false},"sizes":[0,"18",1023]}"#);
        let c = catalog_settings(&mut panel, prefs.view());
        assert_eq!(c.size.get(), [1., 1.6, 0.9]);
        assert!(!c.tiles.get() && !c.folders.get() && c.results.get());
        c.size.set([1.41, 2.3, 3.7]);
        panel.catalog = Some(Rc::new(c));
        save_settings(&panel, prefs.edit());
        let loaded = catalog_settings(&mut panel, prefs.view());
        assert_eq!(loaded.size.get(), [1.41, 2.3, 3.7]);
        assert_eq!(fixed_cstr(&panel.filter_path), c"user/Materials");
    }
}

#[test]
fn selected_property_page_copies_labels_and_keeps_summary_order() {
    let (single, multiple) = {
        let source=json::Owned::from_bytes(br#"{"walls":[{"id":"w","name":"North","a":{"x":1},"b":{"x":30},"rotation":0.25}],"decks":[{"id":"d"}]}"#).unwrap();
        let drawing = source.view();
        let resolve = |name| {
            SelectedRow::resolve(
                drawing,
                PlanRef::empty(),
                PlanRef::empty(),
                drawing.field(name).at(0).as_ptr().cast_mut(),
            )
            .unwrap()
        };
        let w = resolve(c"walls");
        let d = resolve(c"decks");
        let page = |rows: &[SelectedRow<'_>]| {
            PropertyPage::selected(PlanRef::empty(), drawing, rows, json::Owned::empty_object())
        };
        (page(&[w]), page(&[d, w, d]))
    };
    let labels = |page: PropertyPage| {
        page.lines
            .into_iter()
            .filter_map(|line| match line {
                PanelLine::Info(_, label) => Some(label),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let detail = labels(single);
    assert!(detail.iter().any(|s| s.as_c_str() == c"Name   North"));
    assert!(detail
        .iter()
        .any(|s| s.as_c_str() == c"Rotation   14.32 degrees"));
    assert!(detail
        .iter()
        .any(|s| s.as_bytes().starts_with(b"Length   ")));
    assert_eq!(
        labels(multiple),
        [c"2 decks".to_owned(), c"1 walls".to_owned()]
    );
}

#[test]
fn property_lines_survive_their_table_and_expire_with_its_tree() {
    let owner = register_panel(P_PROPERTIES).unwrap();
    let ptr = owner.state.as_ptr();
    let tree = PanelTree::capture(ptr).unwrap();
    let mut table =
        json::Owned::from_bytes(br#"{"x":{"page":"Shape","label":"Radius","value":12}}"#).unwrap();
    table
        .edit()
        .field(c"x")
        .set_number(c"type", REAL_VALUE as f64);
    let line = PropertyFormat::read(PlanRef::empty())
        .line(table.view().field(c"x"), &[])
        .unwrap();
    std::mem::drop(table);
    assert_eq!(line.label.as_c_str(), c"Radius   12");
    assert_eq!(line.page.as_c_str(), c"page:Shape");
    assert_eq!(line.key.as_c_str(), c"prop:x");
    assert!(tree.current());
    // SAFETY: this test owns the panel on the current thread.
    unsafe {
        (*ptr).start_rows();
    }
    assert!(!tree.current());
    let second = PanelTree::capture(ptr).unwrap();
    unregister_panel(P_PROPERTIES, owner.ticket);
    let next = register_panel(P_PROPERTIES).unwrap();
    assert!(!second.current());
    unregister_panel(P_PROPERTIES, next.ticket);
}

#[test]
fn property_lines_bound_text_before_combining_it_with_the_label() {
    let mut table = json::Owned::from_bytes(br#"{"key":{"page":"Floor","label":"Name"}}"#).unwrap();
    let mut fields = table.edit();
    let mut row = fields.field(c"key");
    row.set_number(c"type", f64::from(LABEL));
    row.set_text(c"value", &CString::new("a".repeat(5000)).unwrap());
    let format = PropertyFormat::read(PlanRef::empty());
    assert_eq!(format.value(row.view()).count_bytes(), 4095);
    assert_eq!(
        format.line(row.view(), &[]).unwrap().label.count_bytes(),
        807
    );
    row.set_flag(c"mixed", true);
    let line = format.line(row.view(), wide_str!("floor")).unwrap();
    assert_eq!(line.label.as_c_str(), c"Name   Multiple values");
    assert!(format.line(row.view(), wide_str!("chimney")).is_none());
}
