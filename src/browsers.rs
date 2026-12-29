use crate::*;
use std::ffi::{CStr, CString};

#[path = "catalog_editor.rs"]
mod catalog_editor;
pub(crate) use catalog_editor::{apply_library_size, personal_library};
use catalog_editor::edit_asset;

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
                | b"Stairs" | b"Cabinet Parts" | b"Hardware" | b"Roof" | b"Building Materials" => {
                    (b"Architectural", &category)
                }
                b"Appliances" | b"Furniture" | b"Lighting" | b"Decor" | b"Kitchen"
                | b"Wall Shelves" | b"Closet" | b"Electronics" => (b"Interiors", &category),
                b"Plumbing" => (b"Interiors/Bath and Kitchen Fixtures", tail),
                b"Exterior" => (b"Exteriors", tail),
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
            // A catalog preview is an isolated model. Show the object's
            // own layer even when the floor template hides building services.
            let layer = item.text(c"layer");
            if !layer.is_empty() {
                plan.ensure_object(c"layers3d").set_flag(layer, true);
            }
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
                    size.apply(row.reborrow());
                }
                apply_library_size(row, options, item.id());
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
        unsafe { current_opening_preset() }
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
    update: Cell<u64>,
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
/// Catalog panels list every library entry. This leaves room for the
/// built-in library and full drawing and user material lists, while
/// keeping the copied labels to a few megabytes. Pictures stay lazy.
const CATALOG_ROWS: usize = 16_384;

fn row_limit(panel: i32) -> usize {
    if asset_panel(panel) {
        CATALOG_ROWS
    } else {
        PANEL_ROWS
    }
}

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
    if index >= CATALOG_ROWS {
        return None;
    }
    control_tag(generation, index)
}

fn row_index(tag: i64, generation: u32, len: usize) -> Option<usize> {
    control_index(tag, generation, len.min(CATALOG_ROWS))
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
    large: Rc<ControlImages>,
    small: Option<Rc<ControlImages>>,
    slots: RefCell<ThumbnailSlots>,
}

impl Thumbnails {
    fn new(list: bool) -> Option<Rc<Self>> {
        let large = ControlImages::slots(
            thumbnail_px(if list { CATALOG_TILE } else { CATALOG_TREE }),
            CATALOG_ICONS,
        )?;
        let small = if list {
            Some(ControlImages::slots(
                thumbnail_px(CATALOG_SMALL),
                CATALOG_ICONS,
            )?)
        } else {
            None
        };
        Some(Rc::new(Self {
            large: Rc::new(large),
            small: small.map(Rc::new),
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
    cache: RefCell<Option<Rc<Thumbnails>>>,
    pending: RefCell<std::collections::VecDeque<ThumbnailRequest>>,
}
impl CatalogImages {
    /// Return true only for the transition that needs to start the timer.
    fn enqueue(&self, request: ThumbnailRequest) -> bool {
        let mut pending = self.pending.borrow_mut();
        if !(0..CATALOG_ROWS as i32).contains(&request.row)
            || pending.len() >= CATALOG_ICONS as usize
            || pending.contains(&request)
        {
            return false;
        }
        pending.push_back(request);
        pending.len() == 1
    }
    fn pop(&self) -> Option<ThumbnailRequest> {
        self.pending.borrow_mut().pop_front()
    }
    fn clear(&self) {
        self.pending.borrow_mut().clear();
    }
    fn current(&self, cache: &Rc<Thumbnails>) -> bool {
        self.cache
            .borrow()
            .as_ref()
            .is_some_and(|live| Rc::ptr_eq(live, cache))
    }
    fn images(&self) -> Option<Rc<Thumbnails>> {
        self.cache.borrow().clone()
    }
}

struct FinishImages {
    list: Rc<ControlImages>,
    slots: RefCell<ThumbnailSlots>,
}

impl FinishImages {
    fn new(side: i32) -> Option<Rc<Self>> {
        Some(Rc::new(Self {
            list: Rc::new(ControlImages::new(side, 16, 16)?),
            slots: RefCell::default(),
        }))
    }

    fn clear(&self) {
        self.list.clear();
        self.slots.replace(ThumbnailSlots::default());
    }

    fn insert(&self, stamp: u64, bitmap: &OwnedBitmap) -> Option<i32> {
        let count = self.list.len()?;
        if count > CATALOG_ICONS as usize {
            return None;
        }
        let slot = if count < CATALOG_ICONS as usize {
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

// The registration owns this state until the last synchronous callback
// returns. Copy scalar values out of their cells before dispatching.
// Row tables and preview images have independent owners.
struct Browser {
    host: Cell<*mut c_void>,
    search: Cell<*mut c_void>,
    tree: Cell<*mut c_void>,
    preview: Cell<*mut c_void>,
    info: Cell<*mut c_void>,
    home: Cell<*mut c_void>,
    filter: Cell<*mut c_void>,
    use_: Cell<*mut c_void>,
    more: Cell<*mut c_void>,
    favorite: Cell<*mut c_void>,
    status: Cell<*mut c_void>,
    slider: Cell<*mut c_void>,
    layer_grid: Cell<*mut c_void>,
    dpi: Cell<i32>,
    index: i32,
    level: Cell<i32>,
    view: Cell<i32>,
    tool: Cell<i32>,
    variant: Cell<i32>,
    open_views: Cell<i32>,
    open_page: Cell<i32>,
    file_stamp: Cell<u32>,
    revision: Cell<u64>,
    catalog_stamp: Cell<u64>,
    selection_stamp: Cell<u64>,
    generation: Cell<u32>,
    filling: Cell<bool>,
    visible: Cell<bool>,
    favorites: Cell<bool>,
    deep: Cell<bool>,
    show_preview: Cell<bool>,
    show_details: Cell<bool>,
    selected: Cell<[i8; 1024]>,
    filter_path: Cell<[i8; 1024]>,
    active_item: Cell<[i8; 512]>,
    query: Cell<[u16; 512]>,
    rows: PanelTable,
    tree_generation: Cell<u32>,
    layout_revision: Cell<u64>,
    history: Cell<Option<HistoryPosition>>,
    handles: RefCell<Vec<*mut c_void>>,
    ticket: u64,
    model: RefCell<ModelPreview>,
    map: RefCell<Option<Rc<BrowserMaterial>>>,
    strip: std::cell::OnceCell<Rc<FinishStrip>>,
    catalog: std::cell::OnceCell<Rc<CatalogPane>>,
    pictures: CatalogImages,
    attached_images: [RefCell<Option<Rc<ControlImages>>>; 2],
    child_list: Cell<*mut c_void>,
    value: Cell<*mut c_void>,
    option: Cell<*mut c_void>,
    placement: Cell<i32>,
    defaults_key: Cell<[i8; 64]>,
    tool_stamp: Cell<u64>,
    fields: PanelTable,
    key_list: Cell<*mut c_void>,
    preview_shown: Cell<bool>,
    preview_mode: Cell<i32>,
    moved: Cell<bool>,
    tracking: Cell<bool>,
    previous: Cell<tagPOINT>,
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
            selected: Cell::new([0; 1024]),
            filter_path: Cell::new([0; 1024]),
            active_item: Cell::new([0; 512]),
            query: Cell::new([0; 512]),
            rows: Default::default(),
            tree_generation: Cell::new(0),
            layout_revision: Cell::new(0),
            history: Cell::new(None),
            handles: Default::default(),
            ticket: Default::default(),
            model: Default::default(),
            map: Default::default(),
            strip: Default::default(),
            catalog: Default::default(),
            pictures: Default::default(),
            attached_images: Default::default(),
            child_list: Default::default(),
            value: Default::default(),
            option: Default::default(),
            placement: Default::default(),
            defaults_key: Cell::new([0; 64]),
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
            .borrow()
            .get(index as usize)
            .copied()
            .unwrap_or(null_mut())
    }
    /// Remember the tree item that shows a row. Safe code sends the
    /// entries of this table back to the tree, so each one must be real.
    ///
    /// # Safety
    /// `handle` is null or an item this panel's tree returned for the
    /// rows it shows now. The table is emptied before they are deleted.
    unsafe fn store_handle(&self, index: usize, handle: *mut c_void) {
        if index >= row_limit(self.index) {
            return;
        }
        let mut entries = self.handles.borrow_mut();
        if index == 0 {
            entries.clear();
        }
        if index >= entries.len() {
            entries.resize(index + 1, null_mut());
        }
        entries[index] = handle;
    }
    fn material_preview(&self) -> Option<Rc<BrowserMaterial>> {
        self.map.borrow().clone()
    }
}

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
struct Panel {
    ticket: u64,
    state: Browser,
    reveal: RevealState,
    opening: Cell<bool>,
    positioning: Cell<bool>,
    pending_position: Cell<Option<PanelPlacement>>,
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
        let browser = Browser {
            ticket,
            index,
            ..Default::default()
        };
        browser.filling.set(true);
        let owner = Rc::new(Panel {
            ticket,
            state: browser,
            reveal: RevealState::default(),
            opening: Cell::new(true),
            positioning: Cell::new(false),
            pending_position: Cell::new(None),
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
    let first = PreviewUpdate::begin(&owner.state).unwrap();
    let second = PreviewUpdate::begin(&owner.state).unwrap();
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
    for (index, limit) in [(P_LAYERS, PANEL_ROWS), (P_BROWSER, CATALOG_ROWS)] {
        let browser = Browser {
            index,
            ..Default::default()
        };
        let last = limit as i32 - 1;
        let marker = std::ptr::dangling_mut();
        // SAFETY: this panel has no tree window, so no entry is ever sent.
        unsafe {
            browser.store_handle(limit - 1, marker);
            browser.store_handle(limit, marker);
        }
        assert!(browser.handle(-1).is_null());
        assert_eq!(browser.handle(last), marker);
        assert!(browser.handle(last + 1).is_null());
        // SAFETY: as above.
        unsafe { browser.store_handle(0, marker) };
        assert!(browser.handle(last).is_null());
    }
}

fn asset_panel(p: i32) -> bool {
    matches!(p, P_BROWSER | P_MATERIALS | P_LIBRARY | P_OPENINGS)
}

fn doc_panel(p: i32) -> bool {
    matches!(p, P_PROJECT | P_WALK | P_CAMERAS)
}

fn has_preview(p: i32) -> bool {
    asset_panel(p) || doc_panel(p) || p == P_PROPERTIES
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
        if let Some(index) = index {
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
        // Index the lists once. Scanning them for every entry is too slow
        // for a library of several thousand items.
        let custom: std::collections::HashSet<_> = self
            .collection(AssetSource::Custom)
            .children()
            .map(|item| item.id())
            .collect();
        let favorites = key_set(self.favorites);
        let mut used = std::collections::HashMap::new();
        if let Some(uses) = filter.as_ref().and_then(|f| f.uses) {
            for entry in uses.children() {
                used.entry(entry.id()).or_insert_with(|| {
                    entry.num(c"uses") != 0. || entry.flag(c"assigned") || entry.flag(c"linked")
                });
            }
        }
        let unit = plan_units(self.plan);
        for source in AssetSource::ALL {
            if filter.as_ref().is_some_and(|f| !f.includes(source)) {
                continue;
            }
            for (index, item) in self.collection(source).children().enumerate() {
                if result.len() >= CATALOG_ROWS {
                    return result;
                }
                let id = item.id();
                if id.is_empty()
                    || (matches!(source, AssetSource::Material | AssetSource::User)
                        && custom.contains(id))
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
                    starred = favorites.contains(key.as_c_str());
                    if f.favorites && !starred {
                        continue;
                    }
                    if f.uses.is_some() && used.get(id) != Some(&true) {
                        continue;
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

fn key_set(list: PlanRef<'_>) -> std::collections::HashSet<&CStr> {
    list.children().map(|item| item.as_text()).collect()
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

/// The recent list excludes the active material and entries that no
/// longer resolve in this drawing, library or user catalog.
fn recent_finishes<'a>(
    sources: FinishSources<'a>,
    settings: PlanRef<'a>,
) -> impl Iterator<Item = PlanRef<'a>> {
    let active = current_paint(sources, settings);
    settings
        .field(c"recent")
        .children()
        .map(move |id| sources.material(id.as_text()))
        .filter(move |material| !material.is_null() && !material.same_node(active))
        .take(RECENT_SWATCHES as usize)
}

/// # Safety
/// The editor's material settings and finish sources are stable until
/// the operation returns its owned result. No window messages during it.
unsafe fn read_recent<T>(
    index: i32,
    read: impl for<'a> FnOnce(FinishSources<'a>, PlanRef<'a>) -> T,
) -> Option<T> {
    let i = usize::try_from(index)
        .ok()
        .filter(|&i| i < RECENT_SWATCHES as usize)?;
    unsafe {
        with_finish_sources(|sources| {
            let settings = PlanRef::from_raw(app().prefs.get()).field(c"materials");
            let item = recent_finishes(sources, settings).nth(i)?;
            Some(read(sources, item))
        })
    }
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
    fn prepare(
        library: PlanRef<'_>,
        definition: PlanRef<'_>,
        drawing: PlanRef<'_>,
        pixels: i32,
    ) -> Self {
        let mut value = Self(surface_map(library, definition));
        prepare_texture(&mut value.0, library, definition, drawing, pixels, false);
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

impl BrowserMaterial {
    fn bitmap(&self, size: i32) -> Option<OwnedBitmap> {
        if !(1..=112).contains(&size) {
            return None;
        }
        let mut surface = MemorySurface::dib(size, -size)?;
        // SAFETY: the private surface has never been selected by another
        // drawing operation. The slice ends before ownership is transferred.
        let pixels = unsafe { surface.pixels_mut()? };
        if !swatch_pixels(&self.sample(), size as usize, pixels) {
            return None;
        }
        Some(surface.finish())
    }
}

enum FinishPreview {
    Cached(i32),
    Sample {
        stamp: u64,
        material: BrowserMaterial,
        size: i32,
    },
}

impl FinishPreview {
    fn prepare(
        images: &FinishImages,
        sources: FinishSources<'_>,
        item: PlanRef<'_>,
        size: i32,
    ) -> Option<Self> {
        if item.is_null() || !(1..=112).contains(&size) {
            return None;
        }
        let stamp = item.stamp(0);
        if let Some(index) = images.slots.borrow().lookup(stamp) {
            return Some(Self::Cached(index as i32));
        }
        let user = sources.catalog.field(c"customMaterials").find_id(item.id());
        let owner = if user.same_node(item) {
            sources.catalog
        } else {
            sources.drawing
        };
        let material = BrowserMaterial::prepare(sources.library, item, owner, size);
        Some(Self::Sample {
            stamp,
            material,
            size,
        })
    }
    fn insert(self, images: &FinishImages) -> Option<i32> {
        match self {
            Self::Cached(index) => Some(index),
            Self::Sample {
                stamp,
                material,
                size,
            } => {
                let bitmap = material.bitmap(size)?;
                images.insert(stamp, &bitmap)
            }
        }
    }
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
    /// Read the active editor's materials without processing messages.
    fn snapshot(sources: FinishSources<'_>, prefs: PlanRef<'_>, paint: bool, variant: i32) -> Self {
        let material = current_paint(sources, prefs);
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
        for item in recent_finishes(sources, prefs) {
            let mut text = [0; 512];
            write_wide(&mut text, item.text(c"name"));
            recent.push(text);
        }
        let custom = sources.drawing.field(c"customMaterials");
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

/// # Safety
/// The owner thread holds the registered browser controls. Copy every
/// label and preference before sending any notification. A nested update
/// may replace the entire panel or choose a different current finish.
unsafe fn update_strip(b: &Browser, force: bool) {
    let Some(owner) = browser_owner(b) else {
        return;
    };
    let Some(f) = b.strip.get().cloned() else {
        return;
    };
    if app().prefs.get().is_null() {
        return;
    }
    let host = b.host.get();
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) }.field(c"materials");
    let stamp = prefs.stamp(0);
    if !force && stamp == f.stamp.get() {
        return;
    }
    let mut state = unsafe {
        with_finish_sources(|sources| {
            StripSettings::snapshot(
                sources,
                prefs,
                app().tool.get() == PAINT_TOOL,
                app().variant.get(),
            )
        })
    };
    f.stamp.set(stamp);
    let epoch = f.update.get().wrapping_add(1);
    f.update.set(epoch);
    let current = || {
        f.update.get() == epoch
            && registered_panel(owner.ticket).is_some_and(|live| Rc::ptr_eq(&live, &owner))
            && {
                b.host.get() == host && b.strip.get().is_some_and(|active| Rc::ptr_eq(active, &f))
            }
    };
    unsafe { SetWindowTextW(f.active, state.name.as_mut_ptr()) };
    let labels: [(*mut c_void, &[u16]); 3] = [
        (
            f.paint,
            if state.paint {
                wide_str!("Stop")
            } else {
                wide_str!("Paint")
            },
        ),
        (
            f.pick,
            if state.pick {
                wide_str!("Picking")
            } else {
                wide_str!("Pick")
            },
        ),
        (
            f.edit,
            if state.copy {
                wide_str!("Copy...")
            } else {
                wide_str!("Edit...")
            },
        ),
    ];
    for (control, label) in labels {
        if !current() {
            return;
        }
        unsafe { SetWindowTextW(control, label.as_ptr().cast_mut()) };
    }
    if !current() {
        return;
    }
    unsafe { EnableWindow(f.edit, i32::from(state.selected)) };
    if !current() {
        return;
    }
    unsafe {
        SetWindowTextW(
            f.restore,
            if state.selected {
                wide_ptr!("Default")
            } else {
                wide_ptr!("Previous")
            },
        )
    };
    if !current() {
        return;
    }
    unsafe { SendMessageW(f.scope, 334, state.scope as u64, 0) };
    for (id, checked) in [
        (B_MATCH, state.matching),
        (B_BLEND, state.blend),
        (B_ONLY, f.used.get()),
    ] {
        if !current() {
            return;
        }
        unsafe { CheckDlgButton(host, id, u32::from(checked)) };
    }
    for (control, enabled) in [
        (f.match_, !state.edit && matches!(state.scope, 1 | 2)),
        (f.blend, state.can_blend),
    ] {
        if !current() {
            return;
        }
        unsafe { EnableWindow(control, i32::from(enabled)) };
    }
    for (&control, label) in f.recent.iter().zip(&mut state.recent) {
        if !current() {
            return;
        }
        unsafe { SetWindowTextW(control, label.as_mut_ptr()) };
        if !current() {
            return;
        }
        unsafe { InvalidateRect(control, null_mut(), 1) };
    }
    if current() && f.count.replace(state.recent.len() as i32) != state.recent.len() as i32 {
        unsafe { size_browser(b) };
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
}

/// Readers pin a complete immutable table without holding a dynamic
/// borrow. Insertion normally has a single owner. If a callback kept
/// an earlier snapshot, the edit first makes an independent copy.
#[derive(Default)]
struct PanelTable(RefCell<Option<Rc<json::Owned>>>);

impl PanelTable {
    fn replace(&self, rows: Option<json::Owned>) {
        self.0.replace(rows.map(Rc::new));
    }

    fn snapshot(&self) -> RowSnapshot {
        RowSnapshot(self.0.borrow().clone())
    }

    fn is_some(&self) -> bool {
        self.0.borrow().is_some()
    }

    fn edit<T>(&self, change: impl FnOnce(&mut json::Owned) -> Option<T>) -> Option<T> {
        let mut storage = self.0.try_borrow_mut().ok()?;
        let table = storage.as_mut()?;
        if Rc::get_mut(table).is_none() {
            *table = Rc::new(table.view().duplicate()?);
        }
        change(Rc::get_mut(table)?)
    }
}

struct TreeSnapshot {
    records: RowSnapshot,
    generation: u32,
}

impl TreeSnapshot {
    fn view(&self) -> PlanRef<'_> {
        self.records.view()
    }
    fn tagged_index(&self, tag: i64) -> Option<usize> {
        row_index(tag, self.generation, self.view().count() as usize)
    }
    fn tagged_row(&self, tag: i64) -> PlanRef<'_> {
        self.tagged_index(tag)
            .map_or(PlanRef::empty(), |i| self.view().at(i as i32))
    }
}

impl Browser {
    fn snapshot(&self) -> TreeSnapshot {
        TreeSnapshot {
            records: self.rows.snapshot(),
            generation: self.tree_generation.get(),
        }
    }

    fn tagged_index(&self, tag: i64) -> Option<usize> {
        self.snapshot().tagged_index(tag)
    }

    fn catalog_list(&self) -> *mut c_void {
        self.catalog.get().map_or(null_mut(), |c| c.list)
    }

    fn start_rows(&self) {
        self.tree_generation
            .set(self.tree_generation.get().wrapping_add(1));
        self.history.set(None);
        self.rows.replace(Some(json::Owned::empty_array()));
        self.handles.borrow_mut().clear();
    }

    fn append_row(&self, kind: i32, key: &CStr, label: &CStr) -> Option<(usize, i64)> {
        let limit = row_limit(self.index);
        let index = self
            .rows
            .edit(|rows| append_panel_row(rows, limit, kind, key, label))?;
        Some((index, row_tag(self.tree_generation.get(), index)?))
    }
}

fn append_panel_row(
    rows: &mut json::Owned,
    limit: usize,
    kind: i32,
    key: &CStr,
    label: &CStr,
) -> Option<usize> {
    let index = usize::try_from(rows.view().count()).ok()?;
    if index >= limit {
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
        let i = append_panel_row(&mut self.rows, PANEL_ROWS, kind, key, label)?;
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
        let b = &tree.owner.state;
        {
            b.rows.replace(Some(self.rows));
            if let Some(key) = self.selected {
                b.selected.set(key)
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
            let (kind, open, parent) = {
                let panel = b;
                let table = panel.snapshot();
                let row = table.view().at(index as i32);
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
                    SendMessageW(b.tree.get(), 4352 + 63, 0, &raw mut item as i64);
                }
            }
        }
        for index in self.sort {
            if !tree.current() {
                return;
            }
            unsafe {
                SendMessageW(b.tree.get(), 4352 + 19, 0, b.handle(index as i32) as i64);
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

/// Copy the row a tree item stands for. The item is looked up in the
/// panel's own table before the tree is asked about it, and its tag is
/// resolved only after that message has returned.
fn row_of(b: &Browser, item: *mut c_void) -> RowSnapshot {
    let Some(tree) = PanelTree::capture(b) else {
        return RowSnapshot::default();
    };
    let Some(index) = tree.item_tag(item).and_then(|tag| b.tagged_index(tag)) else {
        return RowSnapshot::default();
    };
    if b.handle(index as i32) != item {
        return RowSnapshot::default();
    }
    RowSnapshot::copy(b.snapshot().view().at(index as i32))
}

/// The row that has the caret in the panel's tree.
fn selected_tree_row(b: &Browser) -> RowSnapshot {
    let Some(tree) = PanelTree::capture(b) else {
        return RowSnapshot::default();
    };
    let caret = tree.caret();
    if !tree.current() {
        return RowSnapshot::default();
    }
    row_of(b, caret)
}

/// The selected catalog result, or else the row with the caret in the
/// tree. A selection that changes the rows while it is read yields none.
fn current_row(b: &Browser) -> RowSnapshot {
    if let Some(c) = b.catalog.get().cloned() {
        let Some(tree) = PanelTree::capture(b) else {
            return RowSnapshot::default();
        };
        let generation = c.generation.get();
        let selected = ResultList::of(b).and_then(|list| list.selected());
        if !tree.current() || c.generation.get() != generation {
            return RowSnapshot::default();
        }
        if let Some(row) = selected {
            return catalog_row(b, row);
        }
    }
    selected_tree_row(b)
}

impl Browser {
    fn row_handle(&self, row: PlanRef<'_>) -> *mut c_void {
        let index = row.number(c"index", -1.) as i32;
        let table = self.snapshot();
        let current = table.view().at(index);
        if row.is_null()
            || current.is_null()
            || current.id() != row.id()
            || current.num(c"type") != row.num(c"type")
        {
            return null_mut();
        }
        self.handle(index)
    }
}

impl PanelTree {
    /// # Safety
    /// The registered tree copies its title synchronously. The panel can
    /// be retired before insertion returns. Reacquire by tag and index
    /// before updating any metadata. The edit cannot dispatch messages.
    unsafe fn insert_row(
        &self,
        parent: *mut c_void,
        kind: i32,
        key: &CStr,
        label: &CStr,
        edit: impl FnOnce(PlanEdit<'_>),
    ) -> Option<*mut c_void> {
        if !self.current() {
            return None;
        }
        let b = &self.owner.state;
        let (index, tag) = b.append_row(kind, key, label)?;
        let mut title = [0; 1024];
        write_wide(&mut title, label);
        let handle = unsafe { self.insert_handle(index, tag, parent, kind, &mut title) }?;
        if !self.current() {
            return None;
        }
        let panel = b;
        if panel.tagged_index(tag) != Some(index) || panel.handle(index as i32) != handle {
            return None;
        }
        panel.rows.edit(|rows| {
            let row = rows.edit().into_at(index as i32);
            if row.view().id() != key {
                return None;
            }
            edit(row);
            Some(())
        })?;
        Some(handle)
    }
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
        let b = &self.owner.state;
        // SAFETY: zero is valid for this Windows union. Only fields selected
        // by the item mask are read, and the text is copied by the control.
        let handle = unsafe {
            let mut t = zeroed::<tagTVINSERTSTRUCTW>();
            t.hParent = parent;
            t.hInsertAfter = -65534isize as *mut c_void;
            let item = &mut t.anon.item;
            item.mask = 1 | 4;
            if b.strip.get().is_some()
                || (b.catalog.get().is_none() && b.pictures.cache.borrow().is_some())
            {
                item.mask |= 2 | 32;
                item.iImage = if kind == NODE_ASSET { -1 } else { -2 };
                item.iSelectedImage = item.iImage;
            }
            item.pszText = title.as_mut_ptr();
            item.lParam = tag;
            SendMessageW(b.tree.get(), 4352 + 50, 0, &raw mut t as i64) as *mut c_void
        };
        if handle.is_null() || !self.current() || b.tagged_index(tag) != Some(index) {
            return None;
        }
        // SAFETY: the tree just returned this item for a row of the
        // generation that is still current.
        unsafe { b.store_handle(index, handle) };
        Some(handle)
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

fn toggle_favorite(mut settings: PlanEdit<'_>, key: &CStr) -> bool {
    let mut browser = settings.ensure_object(c"libraryBrowser");
    let mut items = browser.ensure_array(c"favorites");
    if items.view().kind() != ARRAY {
        return false;
    }
    if includes_key(items.view(), key) {
        items.retain_rows(|row| row.as_text() != key);
    } else {
        let n = items.view().count();
        if n >= 512 {
            items.retain_indices(n - 511..n);
        }
        items.append_owned(json::Owned::text(key));
    }
    true
}

/// # Safety
/// The registered editor owns its preference tree and panel controls.
/// The selection remains independent while the tree is repopulated.
unsafe fn favorite(b: &Browser, selection: &RowSnapshot) {
    let row = selection.view();
    if row.num(c"type") != f64::from(NODE_ASSET) || browser_owner(b).is_none() {
        return;
    }
    if !toggle_favorite(unsafe { PlanEdit::from_raw(app().prefs.get()) }, row.id()) {
        return;
    }
    save_settings_soon();
    unsafe { populate(b) };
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
            if self.nodes.len() >= CATALOG_ROWS {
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
                if tree.nodes.len() >= CATALOG_ROWS {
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
        let panel = &owner.state;
        let table = panel.snapshot();
        let (a, b) = (table.tagged_row(left), table.tagged_row(right));
        if a.is_null() || b.is_null() {
            return 0;
        }
        read_catalogs(|catalogs| compare_tree_rows(panel.index, a, b, catalogs)) as i32
    }
}

unsafe fn publish_tree(
    b: &Browser,
    tree: CatalogTree,
    entries: &[AssetEntry],
    separate_list: bool,
) {
    let Some(batch) = PanelTree::capture(b) else {
        return;
    };
    let compact = matches!(b.index, P_LIBRARY | P_OPENINGS);
    let mut sort = Vec::new();
    if compact {
        sort.push(-65536isize as *mut c_void);
    }
    for (parent, node) in tree.nodes {
        // the parent always precedes the child. Only a handle, not
        // a reference to the table, is passed across control callbacks.
        let parent = parent.map_or(-65536isize as *mut c_void, |i| b.handle(i as i32));
        match node {
            CatalogNode::Folder(folder) => {
                let title = if separate_list {
                    let count = CString::new(format!(" ({})", folder.count)).unwrap_or_default();
                    bounded_label(&[&folder.label, &count], 1099)
                } else {
                    folder.label.clone()
                };
                let handle = unsafe {
                    batch.insert_row(parent, NODE_FOLDER, &folder.key, &title, |mut row| {
                        row.set_flag(c"expanded", folder.expanded);
                        if separate_list {
                            row.set_text(c"label", &folder.label);
                            row.set_number(c"count", folder.count as f64);
                        }
                    })
                };
                let Some(handle) = handle else {
                    return;
                };
                if compact || separate_list {
                    sort.push(handle);
                }
            }
            CatalogNode::Asset(i) => {
                let Some(entry) = entries.get(i) else {
                    return;
                };
                if unsafe {
                    batch.insert_row(parent, NODE_ASSET, &entry.key, &entry.title, |row| {
                        entry.annotate(row)
                    })
                }
                .is_none()
                {
                    return;
                }
            }
        }
    }
    for parent in sort {
        // SAFETY: TVM_SORTCHILDRENCB only borrows the sort descriptor
        // during the synchronous call. The callback uses an opaque ticket.
        unsafe {
            if !batch.current() {
                return;
            }
            let mut request = tagTVSORTCB {
                hParent: parent,
                lpfnCompare: Some(compare_assets),
                lParam: b.ticket as i64,
            };
            SendMessageW(b.tree.get(), 4352 + 21, 0, &raw mut request as i64);
        }
    }
}

/// # Safety
/// Read the current catalog and preference roots on the editor thread.
unsafe fn catalog_stamp(b: &Browser) -> u64 {
    let include_custom = matches!(b.index, P_BROWSER | P_MATERIALS);
    unsafe {
        read_catalogs(|data| {
            let mut stamp = data.favorites.stamp(0);
            if include_custom {
                stamp = data.collection(AssetSource::Custom).stamp(stamp);
                stamp = data.collection(AssetSource::User).stamp(stamp);
            }
            stamp
        })
    }
}

unsafe fn catalog_rows(b: &Browser) {
    // SAFETY: populate marks this panel as filling. No control messages are
    // sent until all source data and active filters have been copied.
    let (mut entries, tree, pane) = unsafe {
        b.catalog_stamp.set(catalog_stamp(b));
        let pane = b.catalog.get().cloned();
        if let Some(c) = &pane {
            b.pictures.clear();
            KillTimer(b.host.get(), 3);
            c.invalidate();
            c.items.take();
            SendMessageW(c.list, 4096 + 9, 0, 0);
        }
        let strip = b.strip.get().cloned();
        let assignments = if let Some(strip) = strip.as_ref().filter(|s| s.used.get()) {
            if strip.uses.borrow().is_none() || strip.revision.get() != b.revision.get() {
                let current = Some(Rc::new(material_inventory(plan())));
                strip.uses.replace(current);
                strip.revision.set(b.revision.get());
            }
            strip.uses.borrow().clone()
        } else {
            None
        };
        let uses = assignments.as_ref().map(|rows| rows.view());
        let saved = pane.as_ref().map(|_| {
            PlanRef::from_raw(app().prefs.get())
                .field(c"libraryBrowser")
                .field(c"expanded")
        });
        let panel = b;
        let folder_text = panel.filter_path.get();
        let folder = fixed_cstr(&folder_text);
        let query_text = panel.query.get();
        let query = wide_content(&query_text);
        let filter = pane.is_none().then_some(AssetFilter {
            panel: panel.index,
            folder,
            deep: panel.deep.get(),
            query,
            favorites: panel.favorites.get(),
            uses,
        });
        let mut entries = read_catalogs(|catalogs| catalogs.rows(filter));
        let tree = CatalogTree::build(
            &mut entries,
            TreeOptions {
                panel: panel.index,
                folder,
                query: !query.is_empty(),
                favorites: panel.favorites.get(),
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
        sort_catalog(&mut entries);
        c.items.replace(Some(entries.into()));
        // SAFETY: only the selected folder is accessed after publication.
        unsafe {
            if b.snapshot()
                .view()
                .find_id(fixed_cstr(&b.filter_path.get()))
                .is_null()
            {
                b.filter_path.set([0; 1024]);
                c.forced.set(false);
            }
            if c.navigation.borrow().visits.is_empty() {
                catalog_remember(b);
            }
        }
    }
}

struct ProjectViews<'a> {
    drawing: PlanRef<'a>,
    library: PlanRef<'a>,
    lens: PlanRef<'a>,
    path: &'a [u16],
    floor: i32,
    materials: bool,
    page: i32,
}

fn project_names(path: &[u16]) -> (CString, CString) {
    let path = wide_content(path);
    if path.is_empty() {
        return (
            c"Untitled".to_owned(),
            c"Not saved to a file yet".to_owned(),
        );
    }
    let leaf = path.rsplit(|&n| n == 92).next().unwrap_or_default();
    let name = String::from_utf16_lossy(leaf);
    let name = if name.len() < 1024 {
        CString::new(name).unwrap_or_default()
    } else {
        c"Current plan".to_owned()
    };
    let full = String::from_utf16_lossy(path);
    let full = if full.len() < 1280 {
        CString::new(full).unwrap_or_default()
    } else {
        name.clone()
    };
    (name, full)
}

impl PanelRows {
    fn views(&mut self, panel: i32, views: ProjectViews<'_>) {
        let (document, path) = project_names(views.path);
        let levels = views.drawing.field(c"levels");
        let doc = if panel == P_PROJECT {
            let label = bounded_label(&[&document, c" (plan)"], 1279);
            let row = self.group(None, c"doc", &label, true);
            self.mark_open(row, true);
            if let Some(i) = row {
                let floors =
                    CString::new(format!("Floors  {}\r\n", levels.count())).unwrap_or_default();
                self.edit(i)
                    .set_text(c"hint", &bounded_label(&[&floors, &path], 1535));
            }
            row
        } else {
            None
        };
        if panel != P_WALK {
            self.camera_rows(doc, views.drawing, views.lens);
            if panel == P_CAMERAS {
                for (cmd, label) in [
                    (CAM_PLACE, c"Place a camera"),
                    (CAM_SECTION, c"Draw a cross section"),
                    (CAM_SAVE, c"Save the current view"),
                ] {
                    self.command(None, cmd, label, None);
                }
            }
        }
        let walks = views.drawing.field(c"walkPaths");
        if walks.count() != 0 || panel != P_PROJECT {
            let paths = self.group(doc, c"doc/walks", c"Walkthroughs", true);
            for path in walks.children() {
                let name = path.text(c"name");
                self.project(
                    paths,
                    path,
                    NODE_PATH,
                    if name.is_empty() {
                        c"Walkthrough"
                    } else {
                        name
                    },
                    Some(c"Open this path and preview the walkthrough."),
                );
            }
            if panel == P_WALK {
                for (cmd, label) in [
                    (WALK_PATH, c"Draw a walkthrough path"),
                    (CAM_PATH, c"Create an orbital path"),
                    (WALK_PLAY, c"Play"),
                    (WALK_STOP, c"Stop"),
                    (WALK_KEY_ADD, c"Add a key frame"),
                    (WALK_KEY_DELETE, c"Remove a key frame"),
                    (WALK_FILE, c"Export movie..."),
                ] {
                    self.command(None, cmd, label, None);
                }
            }
        }
        if panel != P_PROJECT {
            return;
        }
        let floors = self.group(doc, c"doc/floors", c"Floor Levels", true);
        let first = levels
            .children()
            .position(|l| l.is(c"kind", c"floor"))
            .unwrap_or(0) as i32;
        let lengths = LengthFormat::of(views.drawing);
        for (i, level) in levels.children().enumerate() {
            let selected = i as i32 == views.floor;
            let label = bounded_label(
                &[
                    level.text(c"name"),
                    if selected { c" (current)" } else { c"" },
                ],
                1279,
            );
            let hint = CString::new(format!(
                "Floor {}\r\nElevation {}, wall height {}",
                i as i32 - first + 1,
                lengths.text(level.num(c"elevation")),
                lengths.text(level.num(c"height"))
            ))
            .unwrap_or_default();
            let row = self.project(floors, level, NODE_FLOOR, &label, Some(&hint));
            self.mark_open(row, selected);
        }
        let lists = self.group(doc, c"doc/mlists", c"Materials Lists", false);
        let row = self.command(
            lists,
            ESTIMATE,
            c"Materials List",
            Some(c"Calculate the materials for this plan."),
        );
        self.mark_open(row, views.materials);
        for list in views.drawing.field(c"materialsLists").children() {
            let hint = if list.is(c"kind", c"report") {
                c"Saved report"
            } else {
                c"Live list"
            };
            self.project(lists, list, NODE_LIST, list.text(c"name"), Some(hint));
        }
        let plans = self.group(doc, c"doc/planviews", c"Plan Views", false);
        for set in views.drawing.field(c"layerSets").children() {
            let selected = views.drawing.is(c"activeLayerSet", set.id());
            let name = set.text(c"name");
            let label = bounded_label(
                &[name, c" View", if selected { c" (current)" } else { c"" }],
                1279,
            );
            let hint = bounded_label(&[c"Saved Plan View\r\nLayer set  ", name], 1535);
            let row = self.project(plans, set, NODE_LAYER_SET, &label, Some(&hint));
            self.mark_open(row, selected)
        }
        let schedules = self.group(doc, c"doc/schedules", c"Schedules", false);
        for definition in views.library.field(c"schedules").children() {
            let mut hint = b"Schedule\r\n".to_vec();
            for (i, col) in definition.field(c"columns").children().enumerate() {
                if hint.len() == 1535 {
                    break;
                }
                let sep = if i == 0 { c"" } else { c", " };
                hint.extend_from_slice(
                    bounded_label(&[sep, col.text(c"label")], 1535 - hint.len()).to_bytes(),
                );
            }
            let hint = CString::new(hint).unwrap_or_default();
            self.project(
                schedules,
                definition,
                NODE_SCHEDULE,
                definition.text(c"title"),
                Some(&hint),
            );
        }
        self.sort.extend(schedules);
        self.sheet_rows(
            &document,
            views.drawing.property(c"layout.sheets"),
            views.page,
        );
    }

    fn camera_rows(&mut self, doc: Option<usize>, drawing: PlanRef<'_>, lens: PlanRef<'_>) {
        let cameras = self.group(doc, c"doc/cameras", c"Cameras", true);
        let sections = self.group(doc, c"doc/sections", c"Cross Sections", true);
        let floors = drawing.field(c"levels");
        for camera in drawing.field(c"cameras").children() {
            if self.parent.len() >= PANEL_ROWS {
                break;
            }
            let floor = floors.find_id(camera.text(c"levelId"));
            let projection = if camera.is(c"kind", c"orthographic") {
                c"Orthographic".to_owned()
            } else {
                let fov = camera.number(c"fov", 60.);
                let value = CString::new(format!("Perspective, {fov:.0}° field of view"))
                    .unwrap_or_default();
                bounded_label(&[&value], 127)
            };
            let hint = bounded_label(
                &[
                    camera_name(camera),
                    c"  ",
                    camera.text(c"label"),
                    if floor.is_null() { c"" } else { c"\r\n" },
                    floor.text(c"name"),
                    c"\r\n",
                    &projection,
                ],
                1535,
            );
            let name = camera.text(c"name");
            let parent = if camera.has(c"section") {
                sections
            } else {
                cameras
            };
            let row = self.project(
                parent,
                camera,
                NODE_CAMERA,
                if name.is_empty() { c"Camera" } else { name },
                Some(&hint),
            );
            self.mark_open(row, saved_camera_index(camera.id(), lens) > 0);
        }
        self.sort.extend(cameras);
        self.sort.extend(sections);
    }

    fn sheet_rows(&mut self, doc: &CStr, sheets: PlanRef<'_>, current: i32) {
        let label = bounded_label(&[doc, c" (layout)"], 1279);
        let layout = self.group(None, c"layout", &label, true);
        let pages = self.group(layout, c"layout/pages", c"Pages", true);
        self.mark_open(layout, current >= -1);
        let row = self.command(pages, SHEETS, c"Open Layout", None);
        self.mark_open(row, current >= -1);
        if let Some(i) = layout {
            let hint = CString::new(format!("Pages  {}", sheets.count())).unwrap_or_default();
            self.edit(i).set_text(c"hint", &hint);
        }
        for (i, sheet) in sheets.children().enumerate() {
            let label = bounded_label(&[sheet.text(c"number"), c"   ", sheet.text(c"name")], 1279);
            let count = sheet.field(c"items").count();
            let items = CString::new(format!("\r\nItems  {count}")).unwrap_or_default();
            let description = sheet.text(c"description");
            let hint = bounded_label(
                &[
                    if count == 0 { c"Blank" } else { c"Used" },
                    c" page    ",
                    sheet.text(c"paper"),
                    c" ",
                    sheet.text(c"orientation"),
                    &items,
                    if description.is_empty() { c"" } else { c"\r\n" },
                    description,
                ],
                1535,
            );
            let row = self.project(pages, sheet, NODE_SHEET, &label, Some(&hint));
            self.mark_open(row, current == i as i32);
        }
    }
}

#[test]
fn project_path_and_sheet_rows_preserve_labels_when_sources_are_gone() {
    let empty = project_names(&[0, 1]);
    assert_eq!(empty.0.as_c_str(), c"Untitled");
    let path: Vec<u16> = format!("C:\\{}\\家.plan", "a".repeat(1300))
        .encode_utf16()
        .collect();
    let (name, full) = project_names(&path);
    assert_eq!(name.as_c_str(), c"家.plan");
    assert_eq!(full, name);
    let mut table = PanelRows::new([0; 512]);
    let pages=json::Owned::from_bytes(br#"[{"id":"p","number":"S1","name":"Details","paper":"A4","orientation":"portrait","description":"Sample","items":[{}]}]"#).unwrap();
    table.sheet_rows(&name, pages.view(), 0);
    std::mem::drop(pages);
    let row = table.rows.view().find_id(c"layout/pages/p");
    assert!(row.is(c"label", c"S1   Details") && row.flag(c"open"));
    assert!(row.is(c"hint", c"Used page    A4 portrait\r\nItems  1\r\nSample"));
}

/// # Safety
/// Query only the UI thread's registered layout control. Do not retain
/// any drawing or tab borrow across the synchronous list message.
unsafe fn open_page() -> i32 {
    let h = workspace_find(SHEETS);
    if h.is_null() {
        return -2;
    }
    let list = unsafe { GetDlgItem(h, 10) };
    if list.is_null() {
        return -2;
    }
    (unsafe { SendMessageW(list, 392, 0, 0) } as i32).saturating_sub(1)
}

/// # Safety
/// The registered panel belongs to the UI thread. Query the open page
/// first. Its message can replace both the document and the panel.
unsafe fn project_rows(b: &Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let panel = b.index;
    let page = if panel == P_PROJECT {
        unsafe { open_page() }
    } else {
        -2
    };
    if !tree.current() {
        return;
    }
    let mut rows = PanelRows::new(b.query.get());
    let editor = app();
    rows.views(
        panel,
        ProjectViews {
            drawing: unsafe { PlanRef::from_raw(plan()) },
            library: unsafe { PlanRef::from_raw(scene_library().data) },
            lens: unsafe { PlanRef::from_raw(editor.lens.get()) },
            path: &editor.path.get(),
            floor: editor.level.get(),
            page,
            materials: !workspace_find(ESTIMATE).is_null(),
        },
    );
    unsafe { rows.publish(&tree) }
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
unsafe fn layer_rows(b: &Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let mut table = PanelRows::new(b.query.get());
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
unsafe fn history_rows(b: &Browser) {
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
    unsafe { EnableWindow(b.home.get(), i32::from(position.current > 0)) };
    if !current() {
        return;
    }
    unsafe {
        EnableWindow(
            b.favorite.get(),
            i32::from(position.current < position.last),
        )
    };
    if !current() {
        return;
    }
    let mut rows = PanelRows::new(b.query.get());
    if position.limit == 0 {
        rows.command(
            None,
            PREFERENCES,
            c"Undo is turned off",
            Some(c"Open Preferences and choose General to enable Undo."),
        );
    } else {
        b.history.set(Some(position));
        for entry in list.entries {
            if !rows.matches(&entry.label, c"") {
                continue;
            }
            let index = entry.index;
            let key = CString::new(format!("step:{index}")).unwrap_or_default();
            let Some(i) = rows.push(None, NODE_STEP, &key, &entry.label) else {
                break;
            };
            let hint = if index <= position.current {
                c"Return to this step. You can redo later steps until the next edit."
            } else {
                c"Redo through this step."
            };
            let mut step = rows.edit(i);
            step.set_number(c"step", index as f64);
            step.set_text(c"hint", hint);
            if index == position.current {
                rows.select(i);
                rows.mark_open(Some(i), true);
            }
        }
    }
    unsafe { rows.publish(&tree) }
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
    fn capture(b: &Browser) -> Option<Self> {
        let owner = browser_owner(b)?;

        let generation = owner.state.tree_generation.get();
        Some(Self { owner, generation })
    }

    fn current(&self) -> bool {
        registered_panel(self.owner.ticket).is_some_and(|p| Rc::ptr_eq(&self.owner, &p))
            && (self.owner.state.tree_generation.get() == self.generation)
    }

    /// # Safety
    /// The registered tree is live on its editor thread. Windows takes
    /// a copy of the strings during insertion. A notification can rebuild
    /// or close the panel, so only the current generation can continue.
    unsafe fn group(&self, key: &CStr, label: &CStr, expanded: bool) -> Option<*mut c_void> {
        if !self.current() {
            return None;
        }
        let b = &self.owner.state;

        {
            let table = b.snapshot();
            let existing = table.view().find_id(key);
            if !existing.is_null() {
                return Some(b.handle(existing.number(c"index", -1.) as i32));
            }
        }
        let root = -65536isize as *mut c_void;
        unsafe {
            self.insert_row(root, NODE_FOLDER, key, label, |mut row| {
                row.set_flag(c"expanded", expanded)
            })
        }
    }

    /// # Safety
    /// The caller owns the live panel's controls on the editor thread.
    unsafe fn insert(&self, line: PropertyLine) -> bool {
        let Some(handle) = (unsafe { self.group(&line.page, &line.section, true) }) else {
            return false;
        };
        unsafe {
            self.insert_row(handle, NODE_FIELD, &line.key, &line.label, |mut row| {
                row.set_text(c"field", &line.name)
            })
        }
        .is_some()
    }

    /// # Safety
    /// Run on the current panel's thread. The supplied page is private.
    unsafe fn show(&self, page: PropertyPage) {
        if !self.current() {
            return;
        }
        let b = &self.owner.state;
        // publish all field descriptors in one step, then release
        // the panel borrow before any nested notification can use it.
        let query = {
            b.fields.replace(page.fields);
            b.placement.set(page.placement);
            b.defaults_key
                .set(fixed_text(page.defaults.as_deref().unwrap_or(c"")));
            b.query.get()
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
                        unsafe { self.insert_row(parent, NODE_INFO, &key, &label, |_| {}) };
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
                    let inserted = unsafe {
                        self.insert_row(parent, NODE_COMMAND, &key, caption, |mut row| {
                            row.set_number(c"command", f64::from(cmd));
                            if let Some(hint) = hint {
                                row.set_text(c"hint", hint);
                            }
                            if let Some(section) = section {
                                row.set_text(c"section", &section);
                            }
                        })
                    };
                    if inserted.is_none() {
                        return;
                    }
                }
            }
        }
    }
}

/// # Safety
/// The panel is registered on the editor thread and owns its controls.
unsafe fn property_field_rows(b: &Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    // SAFETY: snapshot all labels and IDs before inserting any of them.
    let lines: Vec<_> = unsafe {
        let format = PropertyFormat::read(PlanRef::from_raw(plan()));
        let state = b;
        state
            .fields
            .snapshot()
            .view()
            .children()
            .filter_map(|row| format.line(row, &state.query.get()))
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
    fn property(&self, row: PlanRef<'_>) -> Option<json::Owned> {
        if row.num(c"type") as i32 != NODE_FIELD {
            return None;
        }
        self.fields
            .snapshot()
            .view()
            .field(row.text(c"field"))
            .duplicate()
    }

    fn input_id(&self, row: PlanRef<'_>) -> Option<i32> {
        if row.num(c"type") as i32 != NODE_FIELD {
            return None;
        }
        let fields = self.fields.snapshot();
        let field = fields.view().field(row.text(c"field"));
        if field.is_null() {
            None
        } else if matches!(field.num(c"type") as i32, CHECK_BOX | CHOICE) {
            Some(B_OPTION)
        } else {
            Some(B_VALUE)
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
    fn capture(b: &Browser, loading: bool) -> Option<Self> {
        let tree = PanelTree::capture(b)?;
        let owner = &tree.owner;
        if loading {
            owner
                .property_epoch
                .set(owner.property_epoch.get().wrapping_add(1));
        }
        // registration pins the current controls. No window
        // messages occur during these short scalar reads from the Cell.
        let state = &owner.state;
        if state.value.get().is_null() || state.option.get().is_null() {
            return None;
        }
        Some(Self {
            selection: owner.preview_epoch.get(),
            field: owner.property_epoch.get(),
            edit: state.value.get(),
            combo: state.option.get(),
            apply: state.use_.get(),
            info: state.info.get(),
            list: state.tree.get(),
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
        // the caller holds this panel on the editor thread. No
        // borrow of its table survives the copy.
        self.tree.owner.state.property(row)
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
unsafe fn property_load(b: &Browser, row: PlanRef<'_>) {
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
    let state = &owner.state;
    // the panel is private to this thread. No native calls
    // are made with the two stand-in control handles.
    {
        state.value.set(std::ptr::dangling_mut());
        state.option.set(std::ptr::dangling_mut());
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
unsafe fn property_apply(b: &Browser) {
    let Some(ui) = PropertyControls::capture(b, false) else {
        return;
    };
    let owner = &ui.tree.owner;
    if owner.applying.get() || b.filling.get() {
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
    let row = current_row(b);
    let Some(field) = ui.snapshot(row.view()) else {
        return;
    };
    let m = field.view();
    let Some(key) = m.key() else {
        return;
    };
    let (placement, defaults) = {
        (
            b.placement.get(),
            fixed_cstr(&b.defaults_key.get()).to_owned(),
        )
    };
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

/// The editor state that the page for the next placement describes.
/// Every label is an owned copy, so building the page borrows nothing
/// that a later command could change.
#[derive(Default)]
struct PlacementFacts {
    tool: i32,
    variant: i32,
    /// The name of the active tool, or empty.
    heading: CString,
    /// The painter's material, unless it is the default one.
    paint: Option<CString>,
    /// The wall tool has a size or type of its own.
    wall_overrides: bool,
    /// The opening style, when no field of the page shows it.
    opening_style: Option<CString>,
    opening_overrides: bool,
    beam_size: CString,
    beam_overrides: bool,
    /// What a new staircase would connect, when one fits at the cursor.
    stair: Option<CString>,
    stair_kind: i32,
    stair_down: bool,
}

impl PlacementFacts {
    /// Copy what the page for `cmd` needs. `style_shown` says that the
    /// page's own fields already name the opening style.
    ///
    /// # Safety
    /// No edit of the drawing, the library or the tool options is in
    /// progress on the editor thread. Every read ends inside this call.
    unsafe fn read(cmd: i32, style_shown: bool) -> Self {
        let editor = app();
        let (tool, variant) = (editor.tool.get(), editor.variant.get());
        // SAFETY: the library is read only until this function returns.
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let mut facts = Self {
            tool,
            variant,
            heading: action_label(library, if variant != 0 { variant } else { tool }).to_owned(),
            ..Self::default()
        };
        match cmd {
            MAT_OPTIONS => {
                // SAFETY: the name is copied before another action can
                // change the palette.
                let paint = unsafe { PlanRef::from_raw(paint_current()) };
                facts.paint = (!paint.is_null()).then(|| paint.text(c"name").to_owned());
            }
            NEW_WALL_OPTIONS => {
                facts.wall_overrides = WallTool::current()
                    .preset
                    .is_some_and(|p| p.width != 0. || p.height != 0. || p.kind != 0);
            }
            NEW_OPENING_OPTIONS => {
                if !style_shown {
                    // SAFETY: the preset is an owned copy of the tool state.
                    let opening = unsafe { current_opening_preset() };
                    let item = opening.as_ref().map_or_else(PlanRef::empty, |v| v.view());
                    let label = catalog_definition(library, item).text(c"label");
                    facts.opening_style = Some(label.to_owned());
                }
                // SAFETY: the options are read only for these three tests.
                let options = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
                facts.opening_overrides = [c"width", c"height", c"sill"]
                    .into_iter()
                    .any(|key| options.has(key));
            }
            NEW_BEAM_OPTIONS => {
                let mut beam = json::Owned::empty_object();
                let at = editor.mouse.get();
                let preset = editor.beam_preset.get();
                apply_beam_preset(beam.edit(), preset, at, at);
                facts.beam_size = beam_description(beam.view(), false);
                facts.beam_overrides = preset.plies != 0;
            }
            NEW_STAIR_OPTIONS => {
                let point = editor.mouse.get();
                // SAFETY: the draft is an owned staircase. The drawing is
                // read only while its description is composed.
                if let Some(stair) = unsafe { editor_stair_draft(point, point, true, false) } {
                    let drawing = unsafe { PlanRef::from_raw(plan()) };
                    let layout = stair_profile(drawing, stair.view());
                    facts.stair = Some(describe_stair(drawing, stair.view(), layout));
                }
                facts.stair_kind = editor.stair_kind.get();
                facts.stair_down = editor.stair_down.get();
            }
            _ => {}
        }
        facts
    }
}

/// Lay out the page for the next placement. It reads nothing from the
/// editor: the facts and the field table are all it shows.
fn placement_page(cmd: i32, facts: &PlacementFacts, fields: Option<json::Owned>) -> PropertyPage {
    let (tool, variant) = (facts.tool, facts.variant);
    let mut page = PropertyPage {
        placement: cmd,
        ..PropertyPage::default()
    };
    page.group(
        c"placement",
        if facts.heading.is_empty() {
            c"New placement"
        } else {
            &facts.heading
        },
        true,
    );
    match cmd {
        MAT_OPTIONS => {
            page.info(
                c"material",
                c"Material",
                facts.paint.as_deref().unwrap_or(c"Default"),
            );
            page.command(cmd, c"Material Painter Settings...");
            page.command(MATERIAL_PANEL, c"Open Materials Library");
            page.command(PAINT_PICK, c"Pick a Material");
            page.command(MAT_RESTORE, c"Use Default Material");
        }
        NEW_WALL_OPTIONS => {
            let rail = variant == DRAW_RAILING;
            let foundation = tool == FOUNDATION || variant == SLAB_FOOTING;
            page.command(
                cmd,
                if rail {
                    c"New Railing Settings..."
                } else {
                    c"New Wall Settings..."
                },
            );
            if rail || facts.wall_overrides {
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
            if let Some(style) = &facts.opening_style {
                page.info(c"style", c"Style", style);
            }
            page.command(cmd, c"New Opening Settings...");
            if facts.opening_overrides {
                page.command(RESET_OPENING_OPTIONS, c"Use Plan Defaults");
            }
            page.command(OPENING_DEFAULTS, c"Door and Window Defaults...");
        }
        NEW_BEAM_OPTIONS => {
            page.info(c"new-stock", c"Size", &facts.beam_size);
            page.command(cmd, c"New Beam Settings...");
            if facts.beam_overrides {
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
            if let Some(label) = &facts.stair {
                page.info(c"st-info", c"From this floor", label);
            }
            let kind = facts.stair_kind;
            if matches!(kind, 1 | 2) {
                page.command(NEW_SHAPED_STAIR, c"New Shaped Staircase...");
            }
            page.command(cmd, c"New Placement Settings...");
            if matches!(kind, 0 | 6) && variant != STAIR_KIND {
                page.command(
                    STAIR_DOWN,
                    if facts.stair_down {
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

#[test]
fn placement_pages_are_laid_out_from_owned_facts_alone() {
    // The commands, the facts shown and the section of the defaults.
    fn outline(page: &PropertyPage) -> (Vec<(i32, &CStr)>, Vec<&CStr>, Option<&CStr>) {
        let (mut commands, mut facts, mut section) = (Vec::new(), Vec::new(), None);
        for line in &page.lines {
            match line {
                PanelLine::Command {
                    cmd,
                    caption,
                    section: defaults,
                    ..
                } => {
                    commands.push((*cmd, *caption));
                    section = section.or(defaults.as_deref());
                }
                PanelLine::Info(_, text) => facts.push(text.as_c_str()),
                _ => {}
            }
        }
        (commands, facts, section)
    }
    let heading = |page: &PropertyPage| match page.lines.first() {
        Some(PanelLine::Group(key, caption, true)) => Some((*key, caption.clone())),
        _ => None,
    };

    let railing = PlacementFacts {
        variant: DRAW_RAILING,
        heading: c"Railing".to_owned(),
        ..Default::default()
    };
    let page = placement_page(NEW_WALL_OPTIONS, &railing, None);
    assert_eq!(page.placement, NEW_WALL_OPTIONS);
    assert_eq!(heading(&page), Some((c"placement", c"Railing".to_owned())));
    assert_eq!(
        outline(&page).0,
        [
            (NEW_WALL_OPTIONS, c"New Railing Settings..."),
            (RESET_WALL_OPTIONS, c"Use Plan Defaults"),
            (STAIR_DEFAULTS, c"Stair and Ramp Defaults..."),
        ]
    );
    assert!(matches!(page.lines.last(), Some(PanelLine::Fields)));

    let footing = PlacementFacts {
        tool: FOUNDATION,
        ..Default::default()
    };
    let page = placement_page(NEW_WALL_OPTIONS, &footing, None);
    assert_eq!(
        heading(&page),
        Some((c"placement", c"New placement".to_owned()))
    );
    assert_eq!(
        outline(&page).0,
        [
            (NEW_WALL_OPTIONS, c"New Wall Settings..."),
            (FOUNDATION_DEFAULTS, c"Foundation Defaults..."),
        ]
    );
    let sized = PlacementFacts {
        wall_overrides: true,
        ..Default::default()
    };
    assert_eq!(
        outline(&placement_page(NEW_WALL_OPTIONS, &sized, None)).0,
        [
            (NEW_WALL_OPTIONS, c"New Wall Settings..."),
            (RESET_WALL_OPTIONS, c"Use Plan Defaults"),
            (WALL_DEFAULTS, c"Wall Defaults..."),
        ]
    );

    // The painter names its material, or says that it is the default.
    let page = placement_page(MAT_OPTIONS, &PlacementFacts::default(), None);
    assert_eq!(outline(&page).1, [c"Material   Default"]);
    assert_eq!(outline(&page).0.len(), 4);
    let oak = PlacementFacts {
        paint: Some(c"Oak".to_owned()),
        ..Default::default()
    };
    assert_eq!(
        outline(&placement_page(MAT_OPTIONS, &oak, None)).1,
        [c"Material   Oak"]
    );

    // A style is named only when the caller found no field that shows it.
    let door = PlacementFacts {
        opening_style: Some(c"Panel Door".to_owned()),
        opening_overrides: true,
        ..Default::default()
    };
    let page = placement_page(NEW_OPENING_OPTIONS, &door, None);
    let (commands, facts, _) = outline(&page);
    assert_eq!(facts, [c"Style   Panel Door"]);
    assert_eq!(
        commands.iter().map(|&(cmd, _)| cmd).collect::<Vec<_>>(),
        [NEW_OPENING_OPTIONS, RESET_OPENING_OPTIONS, OPENING_DEFAULTS]
    );
    let plain = placement_page(NEW_OPENING_OPTIONS, &PlacementFacts::default(), None);
    assert!(outline(&plain).1.is_empty());
    assert_eq!(outline(&plain).0.len(), 2);

    let driveway = PlacementFacts {
        variant: DRIVE,
        ..Default::default()
    };
    let page = placement_page(NEW_SITE_OPTIONS, &driveway, None);
    let (commands, _, section) = outline(&page);
    assert_eq!(commands[0], (NEW_SITE_OPTIONS, c"New Paving Settings..."));
    assert!(!commands.iter().any(|&(cmd, _)| cmd == RESET_SITE_OPTIONS));
    assert_eq!(section, Some(c"site-driveways"));
    let fence = PlacementFacts {
        variant: SITE_FENCE,
        ..Default::default()
    };
    let page = placement_page(NEW_SITE_OPTIONS, &fence, None);
    let (commands, _, section) = outline(&page);
    assert_eq!(
        commands[..2],
        [
            (NEW_SITE_OPTIONS, c"New Fence Settings..."),
            (RESET_SITE_OPTIONS, c"Use Plan Defaults"),
        ]
    );
    assert_eq!(section, Some(c"site-fencing"));

    let stair = PlacementFacts {
        stair: Some(c"Floor 1 to Floor 2".to_owned()),
        stair_kind: 0,
        stair_down: true,
        ..Default::default()
    };
    let page = placement_page(NEW_STAIR_OPTIONS, &stair, None);
    let (commands, facts, _) = outline(&page);
    assert_eq!(facts, [c"From this floor   Floor 1 to Floor 2"]);
    assert_eq!(
        commands,
        [
            (NEW_STAIR_OPTIONS, c"New Placement Settings..."),
            (STAIR_DOWN, c"Draw Up"),
            (RESET_STAIR_OPTIONS, c"Use Plan Defaults"),
            (STAIR_DEFAULTS, c"Stair and Ramp Defaults..."),
        ]
    );
    let shaped = PlacementFacts {
        stair_kind: 2,
        ..Default::default()
    };
    let page = placement_page(NEW_STAIR_OPTIONS, &shaped, None);
    let (commands, facts, _) = outline(&page);
    assert!(facts.is_empty());
    assert_eq!(commands[0].0, NEW_SHAPED_STAIR);
    assert!(!commands.iter().any(|&(cmd, _)| cmd == STAIR_DOWN));

    // The field table is handed to the page as it is.
    let fields = json::Owned::from_bytes(br#"{"width":{"value":3}}"#).unwrap();
    let page = placement_page(NEW_DECK_OPTIONS, &PlacementFacts::default(), Some(fields));
    assert!(page.fields.is_some_and(|table| table.view().has(c"width")));
}

/// # Safety
/// The editor owns its initialized tool state. The property pass uses a
/// private draft. No drawing references may cross the pass or any UI call.
unsafe fn next_placement(cmd: i32) -> PropertyPage {
    // SAFETY: the collected fields are an owned table.
    let fields = unsafe { PropertySource::Placement(cmd).collect() };
    let style_shown = fields
        .as_ref()
        .is_some_and(|table| table.view().has(c"style"));
    // SAFETY: the caller vouches that the editor's documents are readable.
    let facts = unsafe { PlacementFacts::read(cmd, style_shown) };
    placement_page(cmd, &facts, fields)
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
        if let Some(mut defaults) = unsafe { default_field_list(section) } {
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
unsafe fn property_rows(b: &Browser) {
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
fn panel_floor_scope(prefs: PlanRef<'_>) -> bool {
    prefs.field(c"estimatingList").is(c"panelScope", c"level")
}

fn cost_area(
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
    current: i32,
    active: FaceView<'_>,
    floor_only: bool,
) -> f64 {
    let profiles = RoomProfiles::new(library, library, drawing);
    let tags = drawing.field(c"roomTags");
    let mut area = 0.;
    for (i, level) in drawing.field(c"levels").children().enumerate() {
        let graph;
        let faces = if current == i as i32 {
            active
        } else if floor_only {
            continue;
        } else {
            graph = DetectedFaces::new(drawing, level.id());
            FaceView::detected(&graph)
        };
        for room in faces.rooms() {
            if profiles.kind(tags.resolve_child(room.tag)) == c"interior" {
                area += room.area
            }
        }
    }
    area
}

#[derive(Default)]
struct CategoryTotals {
    items: usize,
    material: f64,
    markup: f64,
    labor: f64,
    equipment: f64,
    subtotal: f64,
}

fn cost_categories(rows: PlanRef<'_>) -> Vec<(&CStr, CategoryTotals)> {
    let mut categories: Vec<(&CStr, CategoryTotals)> = Vec::new();
    let mut positions = std::collections::HashMap::new();
    for row in rows.children() {
        let name = row.text(c"category");
        let name = if name.is_empty() { c"General" } else { name };
        let index = *positions.entry(name).or_insert_with(|| {
            categories.push((name, CategoryTotals::default()));
            categories.len() - 1
        });
        let group = &mut categories[index].1;
        group.items += 1;
        group.material += row.num(c"material");
        group.markup += row.num(c"markupAmount");
        group.labor += row.num(c"laborAmount");
        group.equipment += row.num(c"equipmentAmount");
        group.subtotal += row.num(c"subtotal");
    }
    categories.sort_by(|(a, x), (b, y)| {
        compare_measure(y.subtotal, x.subtotal).then_with(|| compare_names(a, b))
    });
    categories
}

fn total_title(name: &CStr, amount: f64) -> CString {
    let money = CString::new(format!("    ${amount:.2}")).unwrap_or_default();
    bounded_label(&[name, &money], 1023)
}

impl PanelRows {
    fn categories(&mut self, report: PlanRef<'_>) {
        let categories = cost_categories(report.field(c"rows"));
        let Some((_, top)) = categories.first() else {
            return;
        };
        let max_cost = top.subtotal.max(1.);
        let base = report.num(c"subtotal");
        let parent = self.group(None, c"categories", c"Cost by category", true);
        for (name, group) in categories {
            let cost = group.subtotal;
            let percent = if base > 0. { 100. * cost / base } else { 0. };
            let title = total_title(name, cost);
            let text=CString::new(format!("{} items, {percent:.1}% of subtotal. Materials ${:.2}, markup ${:.2}, labor ${:.2}, equipment ${:.2}.",group.items,group.material,group.markup,group.labor,group.equipment)).unwrap_or_default();
            let hint = bounded_label(&[&text], 511);
            if !self.matches(&title, &hint) {
                continue;
            }
            let key = bounded_label(&[c"category:", name], 1023);
            let Some(i) = self.push(parent, NODE_COST, &key, &title) else {
                break;
            };
            let mut row = self.edit(i);
            row.set_text(c"category", name);
            row.set_text(c"hint", &hint);
            row.set_number(
                c"share",
                if cost > 0. {
                    (cost / max_cost).clamp(0.015, 1.)
                } else {
                    0.
                },
            );
        }
    }

    fn summary_line(&mut self, parent: Option<usize>, key: &CStr, label: &CStr, value: String) {
        let value = CString::new(value).unwrap_or_default();
        if value.is_empty() {
            return;
        }
        let text = bounded_label(&[label, c"   ", &bounded_label(&[&value], 179)], 1023);
        if self.matches(&text, c"") {
            self.push(parent, NODE_INFO, key, &text);
        }
    }

    fn estimate(&mut self, report: PlanRef<'_>, floor: Option<&CStr>, area: f64, metric: bool) {
        let total = report.num(c"total");
        let title = total_title(floor.unwrap_or(c"All floors"), total);
        let group = self.group(None, c"summary", &title, true);
        if report.flag(c"limited") {
            self.push(
                group,
                NODE_INFO,
                c"limited",
                c"Incomplete estimate. Reduce the scope.",
            );
        }
        if area > 0. {
            let rate = total / (area * if metric { 0.0254 * 0.0254 } else { 1. / 144. });
            let unit = if metric { "m²" } else { "sq ft" };
            self.summary_line(
                group,
                c"rate",
                c"Living area",
                format!("${rate:.2} per {unit} ({})", area_text(area, metric)),
            );
        }
        let items = report.num(c"material") + report.num(c"markupAmount") + report.num(c"tax");
        self.summary_line(group, c"material", c"Materials", format!("${items:.2}"));
        self.summary_line(
            group,
            c"labor",
            c"Labor",
            format!("${:.2}", report.num(c"laborAmount")),
        );
        let equipment = report.num(c"equipmentAmount");
        if equipment != 0. {
            self.summary_line(
                group,
                c"equipment",
                c"Equipment",
                format!("${equipment:.2}"),
            );
        }
        let missing = report.num(c"missing");
        if missing != 0. {
            self.summary_line(
                group,
                c"missing",
                c"Items missing prices",
                (missing as i32).to_string(),
            );
        }
        self.categories(report);
        if report.field(c"rows").count() == 0 {
            self.push(None, NODE_INFO, c"empty", c"Nothing to estimate yet.");
        }
        self.command(
            None,
            if floor.is_some() {
                COST_FLOOR
            } else {
                ESTIMATE
            },
            c"Open Materials List",
            Some(c"Show the complete list for this scope."),
        );
        self.command(
            None,
            COST_MASTER,
            c"Master Price List",
            Some(c"Prices shared by every plan."),
        );
        if self.matches(c"Estimate Settings", c"tax markup labor") {
            self.push(
                None,
                NODE_COST,
                c"estimateSettings",
                c"Estimate Settings...",
            );
        }
    }
}

#[test]
fn estimate_groups_keep_cost_order_bars_and_scope_labels() {
    let report=json::Owned::from_bytes(br#"{"subtotal":100,"total":110,"tax":10,"material":59,"markupAmount":1,"laborAmount":30,"equipmentAmount":10,"missing":2,
    "rows":[{"category":"Labor","subtotal":35},{"category":"Labor","subtotal":20},{"category":"","subtotal":44.9},{"category":"Other","subtotal":0.1}]}"#).unwrap();
    let mut rows = PanelRows::new([0; 512]);
    rows.estimate(report.view(), Some(c"Ground"), 144., false);
    let table = rows.rows.view();
    assert!(table.at(0).is(c"label", c"Ground    $110.00"));
    assert!(table
        .find_id(c"rate")
        .is(c"label", c"Living area   $110.00 per sq ft (1 sq ft)"));
    assert!(table
        .find_id(c"material")
        .is(c"label", c"Materials   $70.00"));
    let category = table.find_id(c"category:Labor");
    assert!(category.is(c"label", c"Labor    $55.00"));
    assert_eq!(category.num(c"share"), 1.);
    assert!(category.num(c"index") < table.find_id(c"category:General").num(c"index"));
    assert_eq!(table.find_id(c"category:Other").num(c"share"), 0.015);
    assert!(category
        .text(c"hint")
        .to_bytes()
        .starts_with(b"2 items, 55.0% of subtotal."));
}

/// # Safety
/// Called while the UI thread owns the browser panel. Check the scope
/// again after the checkbox notifications, before reading the drawing.
unsafe fn estimate_rows(b: &Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let Some(drawing) = DrawingMark::capture() else {
        return;
    };
    let floor_only = panel_floor_scope(unsafe { PlanRef::from_raw(app().prefs.get()) });
    for (id, checked) in [(B_PLAN_TOTAL, !floor_only), (B_FLOOR_TOTAL, floor_only)] {
        unsafe {
            CheckDlgButton(b.host.get(), id, u32::from(checked));
        }
        if !tree.current() || !drawing.current() {
            return;
        }
    }
    if floor_only != panel_floor_scope(unsafe { PlanRef::from_raw(app().prefs.get()) }) {
        return;
    }
    let command = if floor_only { COST_FLOOR } else { ESTIMATE };
    let Some(scope) = (unsafe { current_list(command) }) else {
        return;
    };
    let Some(report) = (unsafe { estimate_list(PlanRef::from_raw(plan()), scope.view(), true) })
    else {
        return;
    };
    if !tree.current() || !drawing.current() {
        return;
    }
    let mut table = PanelRows::new(b.query.get());
    {
        let plan = unsafe { PlanRef::from_raw(plan()) };
        let current = app().level.get();
        let floor = floor_only.then(|| plan.field(c"levels").at(current).text(c"name"));
        let area = cost_area(
            plan,
            unsafe { PlanRef::from_raw(scene_library().data) },
            current,
            unsafe { FaceView::from_raw(app().faces.as_ptr()) },
            floor_only,
        );
        table.estimate(report.view(), floor, area, plan_units(plan) >= MM);
    }
    unsafe { table.publish(&tree) }
}

/// # Safety
/// The caller owns a live row snapshot. Opening the workspace can
/// dispatch commands, so retain just the category text across it.
unsafe fn cost_action(row: PlanRef<'_>) {
    if row.id() == c"estimateSettings" {
        return unsafe { estimate_defaults() };
    }
    let mut category = [0; 256];
    write_wide(&mut category, row.text(c"category"));
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let floor = panel_floor_scope(unsafe { PlanRef::from_raw(app().prefs.get()) });
    unsafe { dispatch_browser(if floor { COST_FLOOR } else { ESTIMATE }) }
    let editor = workspace_find(ESTIMATE);
    if mark.current() && !editor.is_null() && category[0] != 0 {
        unsafe {
            SetDlgItemTextW(editor, 22, category.as_mut_ptr());
        }
    }
}

/// What the estimate tree should do at one stage of custom drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum CostDraw {
    /// Return this value to the tree.
    Result(i64),
    /// Paint a bar for this share of the total under the row's label.
    Bar(f64),
}

impl CostDraw {
    fn for_stage(stage: u32, share: Option<f64>) -> Self {
        // Ask for item notifications before any row is painted.
        if stage == 1 {
            return Self::Result(32);
        }
        let Some(share) = share else {
            return Self::Result(0);
        };
        match stage {
            // Before an item: ask to be called again after it is painted.
            65537 => Self::Result(16),
            65538 => Self::Bar(share),
            _ => Self::Result(0),
        }
    }

    /// The track under a label, and the part of it that is filled.
    fn bar(label: tagRECT, client_right: i32, share: f64) -> Option<(tagRECT, tagRECT)> {
        let track = tagRECT {
            top: label.bottom - 3,
            right: client_right - 9,
            ..label
        };
        if track.right <= track.left {
            return None;
        }
        let filled = tagRECT {
            right: track.left + round(f64::from(track.right - track.left) * share) as i32,
            ..track
        };
        Some((track, filled))
    }
}

#[test]
fn estimate_bars_follow_the_draw_stages_and_stay_inside_the_row() {
    assert_eq!(CostDraw::for_stage(1, None), CostDraw::Result(32));
    assert_eq!(CostDraw::for_stage(1, Some(0.5)), CostDraw::Result(32));
    assert_eq!(CostDraw::for_stage(65537, None), CostDraw::Result(0));
    assert_eq!(CostDraw::for_stage(65537, Some(0.5)), CostDraw::Result(16));
    assert_eq!(CostDraw::for_stage(65538, Some(0.25)), CostDraw::Bar(0.25));
    assert_eq!(CostDraw::for_stage(65539, Some(0.25)), CostDraw::Result(0));
    let label = tagRECT {
        left: 20,
        top: 40,
        right: 90,
        bottom: 58,
    };
    let (track, filled) = CostDraw::bar(label, 229, 0.25).unwrap();
    assert_eq!(
        [track.left, track.top, track.right, track.bottom],
        [20, 55, 220, 58]
    );
    assert_eq!(
        [filled.left, filled.top, filled.right, filled.bottom],
        [20, 55, 70, 58]
    );
    assert!(CostDraw::bar(label, 29, 0.25).is_none());
}

/// Answer one stage of the estimate tree's custom drawing.
///
/// # Safety
/// `painted` comes from a custom draw notification that the panel's tree
/// has not returned from, so the context in it is still lent.
unsafe fn draw_cost(b: &Browser, stage: u32, painted: Option<PaintRow>) -> i64 {
    let share = painted.and_then(|painted| {
        let rows = b.snapshot();
        let row = rows.tagged_row(painted.tag);
        (!row.field(c"share").is_null()).then(|| row.num(c"share"))
    });
    let share = match CostDraw::for_stage(stage, share) {
        CostDraw::Result(result) => return result,
        CostDraw::Bar(share) => share,
    };
    let Some(PaintRow { dc, item, .. }) = painted else {
        return 0;
    };
    let Some(tree) = PanelTree::capture(b) else {
        return 0;
    };
    let Some(window) = tree.window() else {
        return 0;
    };
    let mut client = tagRECT::default();
    // SAFETY: the system writes one rectangle on this stack frame.
    unsafe { GetClientRect(window, &raw mut client) };
    let Some(label) = tree.item_rect(item, true) else {
        return 0;
    };
    let Some((track, filled)) = CostDraw::bar(label, client.right, share) else {
        return 0;
    };
    // SAFETY: the tree lends the context until this notification returns.
    if let Some(mut canvas) = unsafe { SavedDc::save(dc) } {
        canvas.fill(track, ui_colors().border);
        canvas.fill(filled, ui_colors().accent);
    }
    0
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
    save_settings_soon();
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

#[derive(Default)]
struct PalettePane {
    rows: RefCell<Option<Rc<PaletteRows>>>,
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
    fn capture(b: &Browser) -> Option<Self> {
        let owner = browser_owner(b)?;

        let list = owner.state.child_list.get();
        (!list.is_null()).then_some(Self { owner, list })
    }

    fn live(&self) -> bool {
        if registered_panel(self.owner.ticket).is_none() {
            return false;
        }
        let b = &self.owner.state;
        // SAFETY: the registration still owns this control. The ID and
        // current parent must match, including after nested destruction.
        unsafe {
            b.child_list.get() == self.list
                && !b.host.get().is_null()
                && GetDlgItem(b.host.get(), B_CHILD_LIST) == self.list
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
                SetWindowTextW(self.owner.state.info.get(), detail.as_mut_ptr());
            }
        }
    }
}

unsafe fn palette_width(b: &Browser) {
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
        let b = &self.owner.state;
        for size in [PanelImageSlot::Large, PanelImageSlot::Small] {
            if !self.live() {
                return;
            }
            // The old list is retained if the control declines to detach.
            unsafe { b.bind_images(size, None) };
        }
        if !self.live() {
            return;
        }
        let tiles = rows.style.tiles;
        let old = unsafe { GetWindowLongPtrW(list, -16) };
        unsafe {
            SetWindowLongPtrW(list, -16, (old & !3) | i64::from(!tiles));
        }
        if rows.style.family.is_some() {
            let px = MulDiv(if tiles { 24 } else { 18 }, rows.style.dpi, 96).min(96);
            let icons = ControlImages::new(px, rows.tools.len() as i32, 1);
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
            let kind = if tiles {
                PanelImageSlot::Large
            } else {
                PanelImageSlot::Small
            };
            if !unsafe { b.bind_images(kind, icons.map(Rc::new)) } {
                images.fill(-1);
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
        let b = &self.owner.state;
        unsafe {
            SetWindowTextW(b.status.get(), rows.title.as_ptr().cast_mut());
        }
        if !self.same(&rows) {
            return;
        }
        if rows.style.family.is_none() {
            unsafe {
                SetWindowTextW(b.info.get(),wide_ptr!("The Materials List has no child tools. Use the Materials List toolbar for its commands."));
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

    /// Handle a notification the palette's own list sent to the host.
    ///
    /// # Safety
    /// Run on the editor thread while no borrow of the toolbar library or
    /// the preferences is held. An activated tool may open a dialog.
    unsafe fn notify(&self, notice: ListNotice) -> Reply {
        if self.owner.palette.updating.get() {
            return Reply::Done(0);
        }
        let Some(rows) = self.rows() else {
            return Reply::Done(0);
        };
        match notice {
            ListNotice::Tip { row } => {
                // SAFETY: only the owned label leaves the palette read.
                let name = unsafe {
                    read_palette(|p| {
                        rows.tip(
                            ShortcutMap::new(p.library, p.prefs, shortcut_context()),
                            row,
                        )
                    })
                };
                return Reply::ShortTip(wide_content(&name).to_vec());
            }
            ListNotice::Changed { row, state } => {
                if row >= 0 && state.is_some_and(|(_, new)| new & 2 != 0) {
                    unsafe { self.detail(&rows, row) }
                }
            }
            ListNotice::Click { row, double } => unsafe { self.activate(Some(row), double) },
            ListNotice::Return => unsafe { self.activate(None, false) },
            _ => {}
        }
        Reply::Done(0)
    }
}

/// # Safety
/// Called by the editor thread. A nested refresh gets one final pass
/// using the latest data, without swapping an image list in mid-use.
unsafe fn palette_update(b: &Browser) {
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
    save_settings_soon();
    if panel_visible(P_PALETTE) {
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
unsafe fn palette_rows(b: &Browser) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let mut rows = PanelRows::new(b.query.get());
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

fn browser_owner(b: &Browser) -> Option<Rc<Panel>> {
    registered_panel(b.ticket).filter(|owner| std::ptr::eq(&owner.state, b))
}

fn panel_route(b: &Browser) -> Option<Rc<PanelWalk>> {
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
                start: GetTickCount64(),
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
            let Some(now) = self.active_time(GetTickCount64()) else {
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

fn stop_route(b: &Browser) {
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
    if !owner.state.visible.get() || !panel_visible(P_WALK) {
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
    if !owner.state.preview_shown.get() || unsafe { walk_panel_path() }.is_null() {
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
unsafe fn show_route(b: &Browser, walk: *mut Json) -> bool {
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
    let (host, slider, combo, info, preview, timeline) = {
        (
            b.host.get(),
            b.slider.get(),
            b.key_list.get(),
            b.info.get(),
            b.preview.get(),
            b.index == P_WALK,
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
unsafe fn route_button(b: &Browser, cmd: i32) {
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
    fn begin(b: &Browser) -> Option<Self> {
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
        let b = &owner.state;
        {
            b.map.take();
            b.model.take();
            b.preview_mode.set(0);
        }
    }
}

unsafe fn free_preview(b: &Browser) {
    if let Some(update) = PreviewUpdate::begin(b) {
        unsafe {
            update.clear();
        }
    }
}

/* The main Library Browser keeps the folder tree in place while the
result list changes. Only small identifiers and presentation state
are retained here. The catalog and the plan still own the objects. */

/// # Safety
/// The editor grants exclusive access to the settings tree. The
/// operation must finish before dispatching any messages.
unsafe fn edit_catalog_settings<T>(edit: impl for<'a> FnOnce(PlanEdit<'a>) -> T) -> T {
    let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
    let key = c"libraryBrowser";
    if prefs.view().field(key).kind() != OBJECT {
        prefs.replace_object(key);
    }
    edit(prefs.field(key))
}

fn catalog_settings(panel: &Browser, prefs: PlanRef<'_>) -> CatalogPane {
    let panels = prefs.field(c"panels");
    let sizes = prefs.field(c"sizes");
    panel
        .deep
        .set(prefs.option(c"subfolders", panel.deep.get()));
    panel
        .show_preview
        .set(panels.option(c"preview", panel.show_preview.get()));
    panel
        .show_details
        .set(panels.option(c"details", panel.show_details.get()));
    panel.filter_path.set(fixed_text(prefs.text(c"folder")));
    let folders = panels.option(c"folders", true);
    let results = (!panel.show_preview.get() && !folders) || panels.option(c"results", true);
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
    let Some(c) = panel.catalog.get() else {
        return;
    };
    prefs.replace_object(c"panels");
    prefs.set_text(c"mode", if c.tiles.get() { c"tiles" } else { c"list" });
    prefs.set_flag(c"subfolders", panel.deep.get());
    prefs.set_text(c"folder", fixed_cstr(&panel.filter_path.get()));
    let mut panes = prefs.field(c"panels");
    panes.set_flag(c"folders", c.folders.get());
    panes.set_flag(c"results", c.results.get());
    panes.set_flag(c"preview", panel.show_preview.get());
    panes.set_flag(c"details", panel.show_details.get());
    prefs.set_numbers(c"sizes", &c.size.get());
}

unsafe fn catalog_save_view(b: &Browser) {
    // SAFETY: the editor owns the preferences. Borrow them only during
    // the synchronous update and end that borrow before scheduling a save.
    unsafe { edit_catalog_settings(|prefs| save_settings(b, prefs)) };
    save_settings_soon();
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

unsafe fn catalog_save_expansion(b: &Browser) {
    let tree = b.tree.get();
    let generation = b.tree_generation.get();
    let current = || b.attached() && b.tree.get() == tree && b.tree_generation.get() == generation;
    let rows = b.snapshot();
    let mut expanded = json::Owned::empty_array();
    for (i, row) in rows.view().children().enumerate() {
        if !current() {
            return;
        }
        let item = b.handle(i as i32);
        // SAFETY: query only the expanded bit of an item from this tree.
        if unsafe { SendMessageW(tree, 4352 + 39, item as u64, 32) } & 32 != 0 {
            expanded.edit().append_owned(json::Owned::text(row.id()));
            if expanded.view().count() == 256 {
                break;
            }
        }
    }
    if !current() {
        return;
    }
    // SAFETY: no control callbacks until ownership has transferred.
    unsafe { edit_catalog_settings(|mut fields| fields.replace(c"expanded", expanded)) };
    save_settings_soon();
}

unsafe fn catalog_remember(b: &Browser) {
    // SAFETY: the short borrow ends before the next control update.
    let panel = b;
    if let Some(c) = panel.catalog.get() {
        c.navigation
            .borrow_mut()
            .remember(fixed_cstr(&panel.filter_path.get()), panel.favorites.get());
    }
}

unsafe fn catalog_navigate(b: &Browser) {
    unsafe {
        catalog_remember(b);
        catalog_save_view(b);
        catalog_results(b);
    }
}

unsafe fn catalog_go(b: &Browser, delta: i32) {
    // SAFETY: the callback owns a live panel. No navigation borrow spans
    // the update of the tree or the result list.
    unsafe {
        let Some(c) = b.catalog.get().cloned() else {
            return;
        };
        let Some((folder, favorites)) = c.navigation.borrow_mut().go(delta) else {
            return;
        };
        c.forced.set(false);
        b.filter_path.set(fixed_text(&folder));
        b.favorites.set(favorites);
        b.selected.set([0; 1024]);
        catalog_save_view(b);
        catalog_results(b);
    }
}

/// Sort by title in the user's language. Each title is converted once
/// rather than for every comparison.
fn sort_catalog(entries: &mut Vec<AssetEntry>) {
    let mut label = [0u16; 1024];
    let mut rows: Vec<_> = entries
        .drain(..)
        .map(|entry| {
            write_wide(&mut label, &entry.title);
            let mut title = wide_content(&label).to_vec();
            title.push(0);
            (title, entry)
        })
        .collect();
    rows.sort_by(|(x, a), (y, b)| title_order(x, y).then_with(|| a.key.cmp(&b.key)));
    entries.extend(rows.into_iter().map(|(_, entry)| entry));
}

fn title_order(x: &[u16], y: &[u16]) -> std::cmp::Ordering {
    if x.last() != Some(&0) || y.last() != Some(&0) {
        return x.cmp(y);
    }
    // SAFETY: CompareStringEx borrows both terminated labels for this call.
    let n = unsafe {
        CompareStringEx(
            null_mut(),
            1,
            x.as_ptr().cast_mut(),
            -1,
            y.as_ptr().cast_mut(),
            -1,
            null_mut(),
            null_mut(),
            0,
        )
    };
    match n {
        0 | 2 => std::cmp::Ordering::Equal,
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
                c"    Press Enter to replace selection"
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

unsafe fn catalog_buttons(b: &Browser, count: i32) {
    // SAFETY: all dynamic button text is independent of editor data and
    // of the navigation borrow by the time Windows can send a notification.
    let (c, favorites, deep, status, mut parameter, mut filters, mut summary) = unsafe {
        let panel = b;
        let Some(c) = panel.catalog.get().cloned() else {
            return;
        };
        let path_text = panel.filter_path.get();
        let path = fixed_cstr(&path_text);
        let chip = c
            .navigation
            .borrow()
            .terms
            .last()
            .cloned()
            .unwrap_or_else(|| {
                panel
                    .snapshot()
                    .view()
                    .find_id(path)
                    .text(c"label")
                    .to_owned()
            });
        let mut parameter: Vec<_> = windows_units(&chip).take(128).collect();
        parameter.extend(terminated("  \u{00d7}"));
        let n = c.term_count() + i32::from(!path.is_empty()) + i32::from(panel.favorites.get());
        let replace = replaceable(-1);
        let text = if count == 0 {
            if panel.favorites.get() {
                "No favorites here".into()
            } else {
                "No items match".into()
            }
        } else if replace != 0 {
            format!("{replace} selected for replacement")
        } else if matches!(app().tool.get(), PLACE | PAINT_TOOL | DOOR | WINDOW_TOOL) {
            "Esc ends placing".into()
        } else {
            let suffix = if c.count() >= CATALOG_ROWS {
                " (limit reached)"
            } else {
                ""
            };
            format!("{count} items{suffix}")
        };
        (
            c,
            panel.favorites.get(),
            panel.deep.get(),
            panel.status.get(),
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
        let folder_text = panel.filter_path.get();
        let folder = fixed_cstr(&folder_text);
        let query_text = panel.query.get();
        let query = wide_content(&query_text);
        let searching = !terms.is_empty() || !query.is_empty();
        let deep = panel.deep.get() || self.forced.get() || searching;
        let selected_text = panel.selected.get();
        let selected = fixed_cstr(&selected_text);
        let unit = plan_units(catalogs.plan);
        let favorites = key_set(catalogs.favorites);
        let mut label = [0; 1024];
        entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                if !in_folder(&entry.path, folder, deep) {
                    return None;
                }
                let favorite = favorites.contains(entry.key.as_c_str());
                if panel.favorites.get() && !favorite {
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

unsafe fn catalog_results(b: &Browser) {
    // a browser callback holds this panel alive. The filling flag
    // prevents a second population during synchronous notifications.
    let Some(c) = b.catalog.get().cloned() else {
        return;
    };
    if b.filling.get() {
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
        b.filling.set(true);
        b.generation.set(b.generation.get().wrapping_add(1));
        KillTimer(b.host.get(), 1);
        KillTimer(b.host.get(), 3);
        b.pictures.clear();
        GetWindowTextW(b.search.get(), query.as_mut_ptr(), query.len() as i32);
        b.query.set(query);
        let table = b.snapshot();
        let folder = table.view().find_id(fixed_cstr(&b.filter_path.get()));
        let handle = if folder.is_null() {
            b.filter_path.set([0; 1024]);
            null_mut()
        } else {
            b.handle(folder.num(c"index") as i32)
        };
        SendMessageW(b.tree.get(), 4352 + 11, 9, handle as i64);
        if !handle.is_null() {
            SendMessageW(b.tree.get(), 4352 + 20, 0, handle as i64);
        }
        SendMessageW(list, 11, 0, 0);
        SendMessageW(list, 4096 + 9, 0, 0);
        let results = read_catalogs(|data| c.results_for(b, data, &entries));
        // Reserve the whole list once instead of growing it row by row.
        SendMessageW(list, 4096 + 47, results.len() as u64, 0);
        results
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
            b.selected.set([0; 1024]);
        }
        b.filling.set(false);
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

enum ThumbnailDraft {
    Material(BrowserMaterial),
    Model(ModelPreview),
}

impl ThumbnailDraft {
    /// # Safety
    /// The editor owns the active library and scene while the model
    /// is measured. The resulting preview owns all its source data.
    unsafe fn prepare(
        data: Catalogs<'_>,
        row: PlanRef<'_>,
        source: AssetSource,
        size: i32,
    ) -> Option<Self> {
        let item = data.resolve(row);
        if item.is_null() || !(1..=112).contains(&size) {
            return None;
        }
        if matches!(source, AssetSource::Style | AssetSource::Object) {
            Some(Self::Model(unsafe {
                catalog_model(item, source, source == AssetSource::Style, false)
            }))
        } else {
            let root = if source == AssetSource::User {
                data.user
            } else {
                data.plan
            };
            Some(Self::Material(BrowserMaterial::prepare(
                data.library,
                item,
                root,
                size,
            )))
        }
    }

    /// # Safety
    /// Paint on the editor thread with its live scene and preview services.
    unsafe fn bitmap(self, size: i32) -> Option<OwnedBitmap> {
        if !(1..=112).contains(&size) {
            return None;
        }
        match self {
            Self::Material(sample) => sample.bitmap(size),
            Self::Model(preview) => {
                let surface = MemorySurface::dib(size, -size)?;
                let mut rect = tagRECT {
                    left: 0,
                    top: 0,
                    right: size,
                    bottom: size,
                };
                // SAFETY: only the independently prepared model and this
                // private memory DC are used for the duration of painting.
                unsafe {
                    FillRect(surface.dc(), &raw mut rect, GetStockObject(0));
                    if preview.ready() {
                        preview.paint(surface.dc(), rect);
                    }
                }
                opaque_thumbnail(surface)
            }
        }
    }
}

/// Copy one result of the catalog. The list only supplies a tag, which
/// is resolved after its message returns and the generation is checked.
fn catalog_row(b: &Browser, index: i32) -> RowSnapshot {
    let Some(c) = b.catalog.get() else {
        return RowSnapshot::default();
    };
    ResultList::of(b)
        .and_then(|list| list.tag(index))
        .map_or_else(RowSnapshot::default, |tag| c.snapshot(tag))
}

unsafe fn catalog_image(b: &Browser, index: i32, render: bool) -> i32 {
    // SAFETY: the callback retains the browser, and the returned row and
    // cache have independent owners in case the control is rebuilt.
    let (generation, cache, snapshot) = unsafe {
        let generation = b.generation.get();
        let Some(cache) = b.pictures.images() else {
            return -2;
        };
        let snapshot = if b.catalog.get().is_some() {
            catalog_row(b, index)
        } else {
            RowSnapshot::copy(b.snapshot().view().at(index))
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
    let current =
        |panel: &Browser| panel.generation.get() == generation && panel.pictures.current(&cache);
    if !current(b) {
        return -2;
    }
    let key = row.field(c"id").stamp(0);
    let stamp = if matches!(source, AssetSource::Custom | AssetSource::User) {
        unsafe { read_catalogs(|data| data.resolve(row).stamp(key)) }
    } else {
        key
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
            if b.pictures.enqueue(request) && SetTimer(b.host.get(), 3, 10, None) == 0 {
                b.pictures.clear();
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
    let Some(draft) =
        (unsafe { read_catalogs(|data| ThumbnailDraft::prepare(data, row, source, side)) })
    else {
        return -2;
    };
    let Some(large) = (unsafe { draft.bitmap(side) }) else {
        return -2;
    };
    let small = cache
        .small
        .as_ref()
        .and_then(|_| reduced_thumbnail(&large, thumbnail_px(CATALOG_SMALL)));
    if !current(b) {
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

/// Render at most one visible thumbnail per timer tick.
///
/// # Safety
/// As for [`Panel::message`]. Only numbers and rectangles are kept
/// across a message to the tree or the result list.
unsafe fn catalog_load_visible(b: &Browser) {
    let pane = b.catalog.get().cloned();
    let id = if pane.is_some() { B_RESULTS } else { B_TREE };
    let mut client = b.client_rect(id).unwrap_or_default();
    while let Some(request) = b.pictures.pop() {
        if !b.visible.get() || b.generation.get() != request.generation {
            continue;
        }
        let index = request.row;
        let item = if let Some(c) = &pane {
            if !c.results.get() {
                continue;
            }
            ResultList::of(b).and_then(|list| list.row_rect(index))
        } else {
            PanelTree::capture(b).and_then(|tree| tree.item_rect(b.handle(index), false))
        };
        let Some(mut item) = item else {
            continue;
        };
        let mut clip = tagRECT::default();
        // SAFETY: the three rectangles are locals of this frame.
        let visible = unsafe { IntersectRect(&raw mut clip, &raw mut client, &raw mut item) } != 0;
        if b.generation.get() != request.generation || !visible {
            continue;
        }
        if unsafe { catalog_image(b, index, true) } >= 0 {
            b.repaint_part(id, clip);
        }
        break;
    }
    if b.pictures.pending.borrow().is_empty() {
        b.stop_timer(3);
    }
}

/// Switch the result list between its tiles and its detailed list.
///
/// # Safety
/// As for [`Panel::message`]. The view is saved and the results are
/// listed again, which reads the catalogs.
unsafe fn catalog_mode(b: &Browser, tiles: bool) {
    let Some(c) = b.catalog.get().cloned() else {
        return;
    };
    if tiles == c.tiles.get() {
        return;
    }
    c.tiles.set(tiles);
    if ResultList::of(b).is_some() {
        let spacing = u32::from(ui_px(90) as u16) | u32::from(ui_px(97) as u16) << 16;
        // SAFETY: the list was just found to be this panel's live child.
        // Its style, frame and icon spacing are all passed as numbers.
        unsafe {
            let style = GetWindowLongPtrW(c.list, -16);
            SetWindowLongPtrW(c.list, -16, (style & !3) | i64::from(!tiles));
            SetWindowPos(c.list, null_mut(), 0, 0, 0, 0, 32 | 2 | 1 | 4 | 16);
            if tiles {
                SendMessageW(c.list, 4096 + 53, 0, i64::from(spacing as i32));
            }
        }
    }
    unsafe {
        catalog_save_view(b);
        catalog_results(b);
    }
}

/// # Safety
/// Windows calls this for a result list subclassed by [`PanelBuilder`],
/// with the parameters of one message and the ticket of the registration.
unsafe extern "C" fn results_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _sid: u64,
    data: u64,
) -> i64 {
    // The registry is local to the editor thread. A retired ticket, or a
    // window that is not this panel's list, leaves the message alone.
    let owner = registered_panel(data).filter(|owner| owner.state.catalog_list() == h);
    // The wheel with Ctrl held switches between tiles and the list.
    if let Some(owner) = owner.filter(|_| msg == 522 && wp & 8 != 0) {
        // SAFETY: the editor holds no borrow of its documents across a
        // message, and this is its own thread.
        unsafe { catalog_mode(&owner.state, (wp >> 16) as i16 > 0) };
        return 0;
    }
    // SAFETY: forward the original parameters unchanged.
    unsafe { DefSubclassProc(h, msg, wp, lp) }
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
        let snapshot = self.snapshot();
        let rows = snapshot.view();
        let filter = self.query.get()[0] != 0;
        let open_all = self.catalog.get().is_none() && (filter || self.favorites.get());
        let mut results = 0;
        let mut expand = Vec::new();
        let mut first_path = None;
        let mut selected = None;
        let key_text = self.selected.get();
        let key = fixed_cstr(&key_text);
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
            .then(|| self.handles.borrow().get(saved.first).copied())
            .flatten();
        let name = if results == 1 { "item" } else { "items" };
        let favorite = if self.favorites.get() {
            "   Favorites"
        } else {
            ""
        };
        let limit = if rows.count() >= row_limit(self.index) as i32 {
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
    let b = Browser {
        index: P_WALK,
        ..Default::default()
    };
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
        // SAFETY: this panel has no tree window, so no entry is ever sent.
        unsafe { b.store_handle(i, handles[i]) };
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
    b.query.set({
        let mut v = [0; 512];
        v[0] = 32;
        v
    });
    let state = b.tree_restore(&saved);
    assert_eq!(state.expand, [handles[0], handles[2]]);
    assert!(state.top.is_none() && state.selected.is_none());
    b.selected.set(fixed_text(c"b"));
    b.favorites.set(true);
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
    fn begin(b: &Browser) -> Option<Self> {
        let tree = PanelTree::capture(b)?;
        let panel = b;
        if panel.filling.get() || panel.tree.get().is_null() || plan().is_null() {
            return None;
        }
        panel.filling.set(true);
        panel.generation.set(panel.generation.get().wrapping_add(1));
        panel.pictures.clear();
        Some(Self {
            tree,
            handle: panel.tree.get(),
            generation: panel.generation.get(),
            frozen: false,
        })
    }

    fn current(&self) -> bool {
        if !self.tree.current() {
            return false;
        }
        let b = &self.tree.owner.state;

        (b.generation.get() == self.generation && b.tree.get() == self.handle)
    }

    fn position(&self) -> Option<TreePosition> {
        if !self.current() {
            return None;
        }
        let b = &self.tree.owner.state;
        // SAFETY: copy only the top handle and the keys of folders. The
        // control receives no addresses into the panel or its JSON table.
        let top = unsafe { SendMessageW(self.handle, 4352 + 10, 5, 0) as *mut c_void };
        if !self.current() {
            return None;
        }
        let (first, folders) = {
            let panel = b;
            let first = panel
                .handles
                .borrow()
                .iter()
                .rposition(|&h| h == top)
                .unwrap_or(0);
            let folders: Vec<_> = panel
                .snapshot()
                .view()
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
        let b = &self.tree.owner.state;
        let mut query = [0; 512];
        unsafe {
            GetWindowTextW(b.search.get(), query.as_mut_ptr(), query.len() as i32);
        }
        if !self.current() {
            return false;
        }
        b.query.set(query);
        self.frozen = true;
        unsafe {
            SendMessageW(self.handle, 11, 0, 0);
        }
        if !self.current() {
            return false;
        }
        // No remembered item may outlive the rows the tree deletes next.
        b.handles.borrow_mut().clear();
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
        {
            b.start_rows();
            self.tree.generation = b.tree_generation.get();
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
            let b = &self.tree.owner.state;
            // SAFETY: the owned, terminated label is copied synchronously.
            unsafe {
                SetWindowTextW(b.status.get(), state.status.as_mut_ptr());
            }
        }
    }
}

impl Drop for TreeFill {
    fn drop(&mut self) {
        self.redraw();
        if self.current() {
            {
                self.tree.owner.state.filling.set(false);
            }
        }
    }
}

/// # Safety
/// The editor thread owns the browser and its child controls. Each
/// generator must end its document reads before dispatching messages.
unsafe fn populate(b: &Browser) {
    let Some(mut fill) = (TreeFill::begin(b)) else {
        return;
    };
    unsafe {
        KillTimer(b.host.get(), 3);
    }
    if b.strip.get().is_some() {
        unsafe { update_strip(b, true) }
    }
    let Some(saved) = fill.position() else { return };
    if !unsafe { fill.clear() } {
        return;
    }
    // SAFETY: these routines receive the registered panel pinned by fill.
    unsafe {
        match b.index {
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
    let (state, catalog) = (b.tree_restore(&saved), b.catalog.get().is_some());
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
    if tree.current() && !b.child_list.get().is_null() {
        unsafe { size_browser(b) }
        if tree.current() && (b.query.get()[0] == 0) {
            unsafe { palette_update(b) }
        }
    }
}

/// Run one of the editor's commands, as its menus do.
///
/// # Safety
/// No borrow of the drawing, the catalogs or the preferences is held.
/// The command may change any of them, or rebuild this panel.
unsafe fn dispatch_browser(cmd: i32) {
    if cmd > 0 {
        // SAFETY: the command travels to the main window as a number.
        unsafe { SendMessageW(app().main.get(), 273, cmd as u64, 0) };
    }
}

// Keep the inventory in source order. Repeated names (even in one folder)
// are distinct presets and are addressable by their short row number.
fn inventory_choice(row: inventory::Row) -> ListChoice {
    let title = CString::new(row.label().as_bytes()).unwrap();
    let mut hint = format!("{} / {}  #{}", row.kind, row.path(), row.index + 1);
    for field in [row.scientific, row.common, row.variety, row.aliases] {
        if !field.is_empty() {
            hint.push_str("  ");
            hint.push_str(field);
        }
    }
    ListChoice::new(&title, &CString::new(hint).unwrap(), row.index as i32, true)
}

fn inventory_asset(row: inventory::Row) -> Option<json::Owned> {
    let source = match row.destination() {
        inventory::Destination::Object => AssetSource::Object,
        inventory::Destination::Opening => AssetSource::Style,
        inventory::Destination::Material => AssetSource::Material,
        _ => return None,
    };
    let mut asset = json::Owned::empty_object();
    asset.edit().set_number(c"source", source as i32 as f64);
    asset.edit().set_text(c"ref", &CString::new(row.id()).unwrap());
    Some(asset)
}

/// # Safety
/// Runs on the editor thread while the main window owns a live plan.
pub(crate) unsafe fn choose_inventory_entry() {
    if visiting_specs() || !on_editor_thread() {
        return;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let prompt = ChoicePrompt::new(
        wide_str!("X18 Library"),
        inventory::rows().map(inventory_choice).collect(),
        0,
        wide_str!("Use"),
    );
    let Ok(index) = usize::try_from(unsafe { prompt.show(null_mut()) }) else {
        return;
    };
    let Some(row) = inventory::rows().nth(index) else {
        return;
    };
    // Dialog messages may have changed the drawing or selection.
    if !unsafe { mark.current() } {
        return;
    }
    use inventory::Destination::*;
    let applied = match row.destination() {
        Object | Material | Opening => {
            // Use the same placement and paint paths as the main browser.
            let asset = inventory_asset(row).unwrap();
            unsafe { activate_asset(asset.view(), true) };
            true
        }
        Block => unsafe { crate::x_cad::activate(row) },
        Annotation => unsafe { crate::x_notes::activate(row) },
        Surface => unsafe { crate::x_surfaces::activate(row) },
        Preset => unsafe { crate::x_presets::activate(row) },
        Trim => unsafe { crate::x_trim::activate(row) },
    };
    if !applied && unsafe { mark.current() } {
        unsafe { notice(wide_ptr!("This preset needs a compatible view or selection. Choose the item to edit in plan view and try again.")) };
    }
}

enum AssetUse {
    Paint(CString),
    Replace(AssetSource, json::Owned),
    Place(i32),
    Style(i32),
}

impl AssetUse {
    fn for_row(data: Catalogs<'_>, row: PlanRef<'_>, replace: bool) -> Option<Self> {
        let source = AssetSource::from_id(row.num(c"source") as i32)?;
        let item = data.resolve(row);
        if item.is_null() {
            return None;
        }
        if source.replacement_group().is_none() {
            return Some(Self::Paint(item.id().to_owned()));
        }
        if replace {
            return Some(Self::Replace(source, item.duplicate()?));
        }
        let index = data
            .collection(source)
            .child_index(item.as_ptr().cast_mut())?;
        match source {
            AssetSource::Object => Some(Self::Place(index)),
            AssetSource::Style if index < UNITS_MENU - STYLES => Some(Self::Style(index)),
            _ => None,
        }
    }
}

/// # Safety
/// Resolve the asset on the editor thread. No catalog reference crosses
/// a tool switch, redraw, preference update or native command.
unsafe fn activate_asset(row: PlanRef<'_>, place: bool) {
    let action = unsafe {
        read_catalogs(|data| {
            let replace = !place && can_replace(data.plan, row.num(c"source") as i32) != 0;
            AssetUse::for_row(data, row, replace)
        })
    };
    match action {
        Some(AssetUse::Paint(id)) => unsafe { select_paint(Some(id)) },
        Some(AssetUse::Replace(source, item)) => {
            let keys: Vec<_> = (0..selection_count()).map(|i| selected_at(i)).collect();
            if replace_rows(
                unsafe { PlanEdit::from_raw(plan()) },
                item.view(),
                source,
                &keys,
            ) != 0
            {
                app().action.set(fixed_text(c"Replace from library"));
                unsafe { changed(true) };
            }
        }
        Some(AssetUse::Place(index)) => {
            // Only a member of the editor's persistent object library may
            // become the native placement tool's borrowed item.
            unsafe {
                read_catalogs(|data| {
                    let item = data.collection(AssetSource::Object).at(index);
                    app().item.set(item.as_ptr().cast_mut());
                })
            };
            unsafe { switch_tool(PLACE) };
        }
        Some(AssetUse::Style(index)) => {
            let Some(mark) = DrawingMark::capture() else {
                return;
            };
            unsafe { dispatch_browser(STYLES + index) };
            if !mark.same_drawing()
                || !unsafe {
                    read_catalogs(|data| {
                        let style = data.collection(AssetSource::Style).at(index);
                        !style.is_null()
                            && style.as_ptr() == app().style.get()
                            && style.same_node(data.resolve(row))
                    })
                }
            {
                return;
            }
            if app().tool_options.get().is_null() {
                app()
                    .tool_options
                    .set(json::Owned::empty_object().into_raw());
            }
            unsafe { PlanEdit::from_raw(app().tool_options.get()) }.set_number(c"library", 1.);
            unsafe { update_ui() };
        }
        None => {}
    }
}

fn history_step(row: PlanRef<'_>, last: i32) -> Option<i32> {
    let step = row.number(c"step", -1.);
    (step.fract() == 0. && (0.0..=f64::from(last)).contains(&step)).then_some(step as i32)
}

fn info_action(selection: bool, placement: i32, tool: i32) -> i32 {
    if selection {
        SPEC
    } else if placement != 0 {
        placement
    } else if tool == PLACE {
        LIBRARY_PANEL
    } else {
        FLOOR_SPEC
    }
}

/// # Safety
/// Resolve the layer set in the current drawing on both sides of the
/// view transition. The command number refers to the new row position.
pub(crate) unsafe fn activate_layer_set(key: &CStr) {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = drawing.field(c"layerSets").find_id(key);
    let Some(request) = DrawingRow::capture(drawing, c"layerSets", row.as_ptr().cast_mut()) else {
        return;
    };
    if !drawing
        .field(c"layerSets")
        .id_index(key)
        .is_some_and(|i| i < RECENT_PLAN - LAYER_SETS)
    {
        return;
    }
    unsafe { show_view(PLAN_VIEW) };
    if app().view.get() != PLAN_VIEW || view_active() != 0 {
        return;
    }
    if let Some(index) = request
        .on_floor(app().level.get())
        .locate(unsafe { PlanRef::from_raw(plan()) })
        .filter(|&i| i < RECENT_PLAN - LAYER_SETS)
    {
        unsafe { dispatch_browser(LAYER_SETS + index) };
    }
}

/// # Safety
/// The owner is registered on the editor thread and has a live drawing.
/// The row is independent of the browser, even when an action rebuilds it.
unsafe fn activate(b: &Browser, selection: &RowSnapshot) {
    let row = selection.view();
    if row.is_null() || b.filling.get() || browser_owner(b).is_none() {
        return;
    }
    let key = row.text(c"ref");
    let panel = b.index;
    match row.num(c"type") as i32 {
        NODE_FOLDER => {
            let handle = b.row_handle(row);
            if !handle.is_null() {
                unsafe { SendMessageW(b.tree.get(), 4352 + 2, 3, handle as i64) };
            }
        }
        NODE_COMMAND => {
            let command = row.num(c"command") as i32;
            let section = row.text(c"section");
            if panel == P_PROPERTIES
                && app().tool.get() == PLACE
                && app().sel.get().is_null()
                && command == ROTATE_ITEM
            {
                unsafe { rotate_placement(false) };
            } else if !section.is_empty() {
                unsafe { edit_default_section(section) };
            } else {
                let cmd = if b.child_list.get().is_null() {
                    command
                } else {
                    let library = unsafe { PlanRef::from_raw(scene_library().data) };
                    child_status(toolbar_command(library, row.text(c"childKey"))).0
                };
                unsafe { dispatch_browser(cmd) };
            }
        }
        NODE_FLOOR => {
            unsafe { show_project_floor(key) };
        }
        NODE_ASSET => unsafe { activate_asset(row, false) },
        NODE_CAMERA => {
            let lens = unsafe { PlanRef::from_raw(plan()) }
                .field(c"cameras")
                .find_id(key)
                .duplicate();
            if let Some(lens) = lens {
                if !unsafe { open_lens(lens) } {
                    unsafe { notice(wide_ptr!("This camera's position is invalid.")) };
                }
            }
        }
        NODE_PATH => {
            let path = unsafe { PlanRef::from_raw(plan()) }
                .field(c"walkPaths")
                .find_id(key);
            if path.is_null() {
                return;
            }
            // Selection only changes scalar fields. Playback copies the
            // path before it enters the native window loop.
            unsafe { select_one(path.as_ptr().cast_mut()) };
            if panel == P_WALK {
                unsafe { walk_play(path.as_ptr().cast_mut(), false, 1.) };
            } else {
                unsafe { reveal_panel(P_WALK, row.id()) };
            }
        }
        NODE_LAYER => {
            let three = app().view.get() != PLAN_VIEW;
            let drawing = unsafe { PlanEdit::from_raw(plan()) };
            let show = !layer_visible(drawing.view(), row.id(), three);
            set_layer_visibility(drawing, row.id(), three, show);
            app().action.set(fixed_text(c"Change layer visibility"));
            unsafe { changed(true) };
        }
        NODE_STEP => {
            if let Some(history) = b.history.get() {
                if let Some(step) = history_step(row, history.last) {
                    unsafe { go_to_history(history, step) };
                }
            }
        }
        NODE_SHEET => {
            unsafe { open_sheet_key(key) };
        }
        NODE_SCHEDULE => {
            unsafe { show_catalog_schedule(key) };
        }
        NODE_LIST => {
            unsafe { open_list_key(key) };
        }
        NODE_LAYER_SET => unsafe { activate_layer_set(key) },
        NODE_COST => unsafe { cost_action(row) },
        NODE_FIELD => {
            if let Some(ui) = PropertyControls::capture(b, false) {
                unsafe { ui.focus(b.input_id(row) == Some(B_OPTION)) };
            }
        }
        NODE_INFO if panel == P_ESTIMATE => unsafe { cost_action(row) },
        NODE_INFO if panel == P_PROPERTIES => {
            let name = b.defaults_key.get();
            let section = fixed_cstr(&name);
            if !section.is_empty() {
                unsafe { edit_default_section(section) };
            } else {
                let action = info_action(
                    !app().sel.get().is_null(),
                    b.placement.get(),
                    app().tool.get(),
                );
                unsafe { dispatch_browser(action) };
            }
        }
        _ => {}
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

/// The label of the action button for a row of this kind.
fn use_caption(kind: i32) -> &'static [u16] {
    match kind {
        NODE_FOLDER => wide_str!("Expand"),
        NODE_ASSET => wide_str!("Place"),
        NODE_LAYER => wide_str!("Toggle"),
        NODE_STEP => wide_str!("Go to Step"),
        NODE_FIELD => wide_str!("Apply"),
        _ => wide_str!("Open"),
    }
}

/// A finish is painted, and an asset that can stand in for the selection
/// replaces it. Any other asset keeps the label of its row.
fn asset_caption(material: bool, replace: bool) -> Option<&'static [u16]> {
    if material {
        Some(wide_str!("Paint"))
    } else if replace {
        Some(wide_str!("Replace"))
    } else {
        None
    }
}

/// The picture a row of a document panel offers without any preparation.
fn document_preview(kind: i32) -> Option<i32> {
    match kind {
        NODE_CAMERA => Some(SHOW_VIEW),
        NODE_FLOOR | NODE_SHEET | NODE_LAYER_SET => Some(SHOW_PAGE),
        _ => None,
    }
}

#[test]
fn action_button_and_preview_follow_the_kind_of_the_selected_row() {
    let text = |units: &[u16]| String::from_utf16_lossy(wide_content(units));
    for (kind, label) in [
        (NODE_FOLDER, "Expand"),
        (NODE_ASSET, "Place"),
        (NODE_LAYER, "Toggle"),
        (NODE_STEP, "Go to Step"),
        (NODE_FIELD, "Apply"),
        (NODE_CAMERA, "Open"),
        (-1, "Open"),
    ] {
        let caption = use_caption(kind);
        assert_eq!(text(caption), label);
        // Every caption is terminated, as the control requires.
        assert_eq!(caption.last(), Some(&0));
    }
    assert_eq!(
        asset_caption(true, false).map(text).as_deref(),
        Some("Paint")
    );
    assert_eq!(
        asset_caption(true, true).map(text).as_deref(),
        Some("Paint")
    );
    assert_eq!(
        asset_caption(false, true).map(text).as_deref(),
        Some("Replace")
    );
    assert!(asset_caption(false, false).is_none());
    assert_eq!(document_preview(NODE_CAMERA), Some(SHOW_VIEW));
    for kind in [NODE_FLOOR, NODE_SHEET, NODE_LAYER_SET] {
        assert_eq!(document_preview(kind), Some(SHOW_PAGE));
    }
    assert_eq!(document_preview(NODE_PATH), None);
    assert_eq!(document_preview(NODE_ASSET), None);
}

/// The number of rooms on a floor, and whether the count was cut short.
///
/// # Safety
/// No edit of the drawing is in progress on the editor thread.
unsafe fn floor_rooms(level: &CStr) -> (usize, bool) {
    // SAFETY: the read ends before this function returns.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing.field(c"levels").at(app().level.get()).id() == level {
        let graph = app().faces.get();
        (graph.n.max(0) as usize, graph.limited)
    } else {
        let graph = DetectedFaces::new(drawing, level);
        (graph.rooms().len(), graph.limited())
    }
}

/// The model the Properties panel shows: the selection, or else the
/// item or opening style that is about to be placed.
///
/// # Safety
/// No edit of the drawing or of a catalog is in progress on the editor
/// thread. Only owned copies leave the reads.
unsafe fn property_model() -> Option<ModelPreview> {
    if !app().sel.get().is_null() {
        // SAFETY: the copy is complete before anything else can run.
        let trial = unsafe { PlanRef::from_raw(plan()) }.duplicate()?;
        return Some(ModelPreview::selected(trial, SpecPreview::default()));
    }
    let (source, key) = if app().tool.get() == PLACE {
        (AssetSource::Object, app().item.get())
    } else {
        (AssetSource::Style, app().style.get())
    };
    // SAFETY: only the owned definition leaves the catalog read.
    let item =
        unsafe { read_catalogs(|data| data.collection(source).resolve_child(key).duplicate()) }?;
    // SAFETY: the owned definition stays readable through preparation.
    Some(unsafe { catalog_model(item.view(), source, false, true) })
}

/// Show the selected row in the panel's buttons, details and preview.
///
/// # Safety
/// As for [`Panel::message`]. The row is an owned copy. After every call
/// that can change the selection, only the newest request continues.
unsafe fn preview_selection(b: &Browser) {
    let Some(update) = PreviewUpdate::begin(b) else {
        return;
    };
    if b.filling.get() {
        return;
    }
    let selected = current_row(b);
    if !update.current() {
        return;
    }
    let mut row = selected.view();
    let catalog = b.catalog.get().is_some();
    if catalog {
        let count = ResultList::of(b).map_or(0, |list| list.count());
        if !update.current() {
            return;
        }
        unsafe { catalog_buttons(b, count) };
        if !update.current() {
            return;
        }
        if row.num(c"type") != f64::from(NODE_ASSET) {
            row = PlanRef::empty();
        }
    }
    let kind = if !row.is_null() {
        b.selected.set(fixed_text(row.id()));
        row.num(c"type") as i32
    } else {
        -1
    };
    if b.index != P_PROPERTIES || !b.show_preview.get() {
        unsafe { update.clear() };
        if !update.current() {
            return;
        }
    }
    let rooms = (kind == NODE_FLOOR && b.show_details.get())
        .then(|| unsafe { floor_rooms(row.text(c"ref")) });
    let mut detail = preview_details(row, rooms);
    b.enable(B_USE, !row.is_null());
    if !update.current() {
        return;
    }
    b.caption(B_USE, use_caption(kind));
    if !update.current() {
        return;
    }
    if asset_panel(b.index) {
        // SAFETY: only the answer leaves the catalog read.
        let favorite = unsafe { read_catalogs(|data| includes_key(data.favorites, row.id())) };
        b.caption(
            B_FAV,
            if favorite {
                wide_str!("★")
            } else {
                wide_str!("☆")
            },
        );
        if !update.current() {
            return;
        }
        b.enable(B_FAV, kind == NODE_ASSET);
        if !update.current() {
            return;
        }
    }

    if kind == NODE_ASSET {
        let Some(source) = AssetSource::from_id(row.num(c"source") as i32) else {
            return;
        };
        let material = source.replacement_group().is_none();
        let replace = !material && unsafe { replaceable(source as i32) } != 0;
        if let Some(caption) = asset_caption(material, replace) {
            b.caption(B_USE, caption);
            if !update.current() {
                return;
            }
        }
        // The row is a snapshot. Resolve its source again after the
        // control messages and keep the definition through preparation.
        // SAFETY: only the owned definition leaves the catalog read.
        let asset = unsafe { read_catalogs(|data| data.resolve(row).duplicate()) };
        let item = asset.as_ref().map_or(PlanRef::empty(), json::Owned::view);
        // SAFETY: the drawing is read only while the text is composed.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        detail = asset_details(drawing, row, item, source, catalog, replace);
        if !item.is_null() && b.show_preview.get() {
            if material {
                // SAFETY: the sample copies what it needs from the sources.
                let sample = Rc::new(unsafe {
                    with_finish_sources(|sources| {
                        let owner = if source == AssetSource::User {
                            sources.catalog
                        } else {
                            sources.drawing
                        };
                        BrowserMaterial::prepare(sources.library, item, owner, 192)
                    })
                });
                if !update.current() {
                    return;
                }
                b.map.replace(Some(sample));
                b.preview_mode.set(SHOW_TEXTURE);
            } else {
                // SAFETY: the owned definition stays readable throughout.
                let model = unsafe { catalog_model(item, source, false, false) };
                if !update.current() {
                    return;
                }
                if model.ready() {
                    b.preview_mode.set(SHOW_MODEL);
                }
                b.model.replace(model);
            }
        }
    } else if b.index == P_PROPERTIES
        && b.show_preview.get()
        && (!app().sel.get().is_null()
            || (app().tool.get() == PLACE && !app().item.get().is_null())
            || (opening_tool() && !app().style.get().is_null()))
    {
        if !b.model.borrow().ready() {
            let Some(model) = (unsafe { property_model() }) else {
                return;
            };
            if !update.current() {
                return;
            }
            b.model.replace(model);
        }
        if b.model.borrow().ready() {
            b.preview_mode.set(SHOW_MODEL);
        }
    } else if b.show_preview.get() {
        if let Some(mode) = document_preview(kind) {
            b.preview_mode.set(mode);
        } else if kind == NODE_PATH {
            // SAFETY: the path is located and handed over within this
            // statement, before any control is notified.
            let shown = unsafe {
                let walk = PlanRef::from_raw(plan())
                    .field(c"walkPaths")
                    .find_id(row.text(c"ref"));
                show_route(b, walk.as_ptr().cast_mut())
            };
            if !update.current() {
                return;
            }
            if shown {
                b.preview_mode.set(SHOW_ROUTE);
            }
        }
    }
    if panel_route(b).is_none() {
        let mut label = [0u16; 2048];
        write_wide(&mut label, &detail);
        b.caption(B_INFO, &label);
        if !update.current() {
            return;
        }
    }
    if !b.value.get().is_null() {
        unsafe { property_load(b, row) };
        if !update.current() {
            return;
        }
    }
    if !b.slider.get().is_null() || !b.value.get().is_null() {
        unsafe { size_browser(b) };
        if !update.current() {
            return;
        }
    }
    b.repaint(B_PREVIEW);
}

fn thumbnail_area(rect: tagRECT, frame: PaperFrame) -> Option<tagRECT> {
    let (width, height) = rect.positive_extent()?;
    if !frame.w.is_finite() || !frame.h.is_finite() || frame.w <= 0. || frame.h <= 0. {
        return None;
    }
    let factor = (f64::from(width) / frame.w).min(f64::from(height) / frame.h);
    let w = (frame.w * factor).round() as i32;
    let h = (frame.h * factor).round() as i32;
    if !(1..=width).contains(&w) || !(1..=height).contains(&h) {
        return None;
    }
    let center =
        |lo, hi, span| i32::try_from((i64::from(lo) + i64::from(hi) - i64::from(span)) / 2).ok();
    let left = center(rect.left, rect.right, w)?;
    let top = center(rect.top, rect.bottom, h)?;
    Some(tagRECT {
        left,
        top,
        right: left.checked_add(w)?,
        bottom: top.checked_add(h)?,
    })
}

/// # Safety
/// The browser lends a live preview DC. The editor keeps the drawing
/// stable through sheet measurement and painting. Generated layouts
/// have a local owner even if measurement or painting fails.
unsafe fn draw_page_thumb(dc: *mut c_void, rect: tagRECT, row: PlanRef<'_>) -> bool {
    let kind = row.num(c"type") as i32;
    let key = row.text(c"ref");
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let owned;
    let (layout, page) = if kind == NODE_SHEET {
        let layout = drawing.field(c"layout");
        (layout, layout.field(c"sheets").find_id(key))
    } else {
        let mut setup = drawing_sheet_settings(drawing);
        setup.edit().set_text(
            if kind == NODE_FLOOR {
                c"levelId"
            } else {
                c"layerSetId"
            },
            key,
        );
        let Some(temporary) =
            (unsafe { quick_layout(drawing, setup.view(), PrintSelection::Drawing { fit: true }) })
        else {
            return false;
        };
        owned = temporary;
        (owned.view(), owned.view().field(c"sheets").at(0))
    };
    if page.is_null() {
        return false;
    }
    let Some(area) = thumbnail_area(rect, frame_of(layout, page)) else {
        return false;
    };
    // compose_page supplies its own message for individual missing items.
    unsafe { compose_page(dc, layout, page, area, PlanRef::empty(), false) };
    true
}

/// Paint the picture of the selected row, or say that there is none.
///
/// # Safety
/// `dc` is the context lent with the WM_DRAWITEM message being handled,
/// and no edit of the drawing is in progress on the editor thread.
unsafe fn draw_browser_preview(b: &Browser, dc: *mut c_void, mut r: tagRECT) {
    // SAFETY: the caller vouches for the context. Its state is restored
    // when `saved` is dropped.
    let Some(mut saved) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    saved.fill(r, ui_colors().field);
    let selected_row = current_row(b);
    let mut painted = false;
    if !b.filling.get() && r.positive_extent().is_some_and(|(w, h)| w > 5 && h > 5) {
        match b.preview_mode.get() {
            SHOW_MODEL => {
                let frame = b.model.borrow().clone();
                // SAFETY: the owned model paints into the lent context.
                painted = unsafe { frame.paint(dc, r) };
            }
            SHOW_TEXTURE => {
                if let Some(material) = b.material_preview() {
                    painted = material.paint(&mut saved, r);
                }
            }
            SHOW_VIEW => {
                // SAFETY: the camera is read only while it is painted,
                // which dispatches no command.
                painted = unsafe {
                    let camera = PlanRef::from_raw(plan())
                        .field(c"cameras")
                        .find_id(selected_row.view().text(c"ref"));
                    !camera.is_null() && paint_camera(dc, r, camera)
                };
            }
            SHOW_PAGE => {
                // SAFETY: the row is an owned copy, and the context is lent.
                painted = unsafe { draw_page_thumb(dc, r, selected_row.view()) };
            }
            SHOW_ROUTE => {
                if let Some(frame) = panel_route(b).and_then(|p| p.frame()) {
                    // SAFETY: the owned frame paints into the lent context.
                    painted = unsafe { paint_camera(dc, r, frame.view()) };
                }
            }
            _ => {}
        }
    }
    if !painted {
        // SAFETY: the context is still lent, the text is a constant and
        // the rectangle is a local. `saved` restores what is selected.
        unsafe {
            SetBkMode(dc, 1);
            SetTextColor(dc, ui_colors().muted);
            SelectObject(dc, app().font.get());
            DrawTextW(
                dc,
                if b.preview_mode.get() != 0 {
                    wide_ptr!("Preview unavailable")
                } else {
                    wide_ptr!("Preview")
                },
                -1,
                &raw mut r,
                1 | 4 | 32 | 32768,
            );
        }
    }
}

/// What the pointer asks of a panel's preview picture.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PreviewInput {
    /// The picture covers the whole control, so nothing is erased first.
    Erase,
    DoubleClick,
    Press((i32, i32)),
    Move((i32, i32)),
    /// The wheel turned by this many notches.
    Wheel(f64),
    /// The button was released, or the capture or the focus was lost.
    Release,
    Other,
}

impl PreviewInput {
    fn decode(msg: u32, wp: u64, lp: i64) -> Self {
        let at = tagPOINT::from_message(lp);
        match msg {
            20 => Self::Erase,
            515 => Self::DoubleClick,
            513 => Self::Press((at.x, at.y)),
            512 => Self::Move((at.x, at.y)),
            522 => Self::Wheel(f64::from((wp >> 16) as i16) / 120.),
            514 | 533 | 31 => Self::Release,
            _ => Self::Other,
        }
    }
}

/// Turn a model preview by a drag of this many pixels.
fn orbit_preview(view: &mut SpecPreview, dx: f64, dy: f64) {
    view.yaw -= dx * 0.014;
    view.pitch = clamp(view.pitch + dy * 0.014, -1.5, 1.5);
}

/// Scale a model preview by this many notches of the wheel.
fn zoom_preview(view: &mut SpecPreview, notches: f64) {
    view.scale = clamp(view.scale * pow(1.15, notches), 0.1, 20.);
}

#[test]
fn preview_input_is_decoded_and_keeps_the_model_within_its_limits() {
    assert_eq!(PreviewInput::decode(20, 0, 0), PreviewInput::Erase);
    assert_eq!(PreviewInput::decode(515, 0, 0), PreviewInput::DoubleClick);
    // Positions are signed, as they are while the mouse is captured.
    let at = (7 << 16) | 0xfffe;
    assert_eq!(
        PreviewInput::decode(513, 1, at),
        PreviewInput::Press((-2, 7))
    );
    assert_eq!(
        PreviewInput::decode(512, 1, at),
        PreviewInput::Move((-2, 7))
    );
    assert_eq!(
        PreviewInput::decode(522, 120 << 16, 0),
        PreviewInput::Wheel(1.)
    );
    assert_eq!(
        PreviewInput::decode(522, (-240i16 as u16 as u64) << 16, 0),
        PreviewInput::Wheel(-2.)
    );
    for released in [514, 533, 31] {
        assert_eq!(PreviewInput::decode(released, 0, 0), PreviewInput::Release);
    }
    assert_eq!(PreviewInput::decode(15, 0, 0), PreviewInput::Other);

    let mut view = SpecPreview {
        scale: 1.,
        ..Default::default()
    };
    orbit_preview(&mut view, 100., 50.);
    assert!((view.yaw + 1.4).abs() < 1e-12 && (view.pitch - 0.7).abs() < 1e-12);
    orbit_preview(&mut view, 0., 1000.);
    assert_eq!(view.pitch, 1.5);
    orbit_preview(&mut view, 0., -5000.);
    assert_eq!(view.pitch, -1.5);
    zoom_preview(&mut view, 1.);
    assert!((view.scale - 1.15).abs() < 1e-12);
    zoom_preview(&mut view, 100.);
    assert_eq!(view.scale, 20.);
    zoom_preview(&mut view, -100.);
    assert_eq!(view.scale, 0.1);
}

/// # Safety
/// Windows calls this for a preview subclassed by [`PanelBuilder`], with
/// the parameters of one message and the ticket of the registration.
unsafe extern "C" fn preview_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _sid: u64,
    data: u64,
) -> i64 {
    // The registry is local to the editor thread. A retired ticket, or a
    // window that is not this panel's preview, leaves the message alone.
    let owner = registered_panel(data).filter(|owner| owner.state.preview.get() == h);
    let Some(owner) = owner else {
        // SAFETY: forward the original parameters unchanged.
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    let b = &owner.state;
    let modeled = b.preview_mode.get() == SHOW_MODEL;
    // SAFETY: invalidating the window this message is for passes no
    // rectangle and dispatches nothing.
    let repaint = || unsafe {
        InvalidateRect(h, null_mut(), 0);
    };
    match PreviewInput::decode(msg, wp, lp) {
        PreviewInput::Erase => return 1,
        PreviewInput::DoubleClick => {
            if modeled {
                b.model.borrow_mut().reset();
                repaint();
            } else {
                b.defer_open(null_mut());
            }
            return 0;
        }
        PreviewInput::Press((x, y)) if modeled => {
            b.tracking.set(true);
            b.previous.set(tagPOINT { x, y });
            // SAFETY: the live preview takes the mouse on its own thread.
            unsafe { SetCapture(h) };
            return 0;
        }
        // SAFETY: the capture is only compared with this window.
        PreviewInput::Move((x, y))
            if modeled && b.tracking.get() && unsafe { GetCapture() } == h =>
        {
            let previous = b.previous.replace(tagPOINT { x, y });
            orbit_preview(
                &mut b.model.borrow_mut().view,
                f64::from(x) - f64::from(previous.x),
                f64::from(y) - f64::from(previous.y),
            );
            repaint();
            return 0;
        }
        PreviewInput::Wheel(notches) if modeled => {
            zoom_preview(&mut b.model.borrow_mut().view, notches);
            repaint();
            return 0;
        }
        PreviewInput::Release => {
            b.tracking.set(false);
            // SAFETY: the capture is compared and released on this thread.
            unsafe {
                if GetCapture() == h {
                    ReleaseCapture();
                }
            }
        }
        _ => {}
    }
    // SAFETY: forward the original parameters unchanged.
    unsafe { DefSubclassProc(h, msg, wp, lp) }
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
unsafe fn project_action(b: &Browser, snapshot: &RowSnapshot, cmd: i32) {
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
        unsafe { edit_view_layer_set(key, cmd == PB_DELETE) }
    } else if kind == NODE_FLOOR && cmd == PB_DELETE {
        if !b.filling.get() && unsafe { show_project_floor(key) } {
            unsafe { dispatch_browser(REMOVE_LEVEL) }
        }
    } else if kind == NODE_SHEET && cmd == PB_DELETE {
        if unsafe { open_sheet_key(key) } {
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
        source.text(c"terms"),c"\n\nHomeCraft contributors adapted the geometry, finishes and plan symbol. The model keeps its original license."],2047);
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
        format!("Label\nOriginal by Person{extra}\n\nSweet Home 3D / Example 1.9.3\ncredit\nurl\nlicense\n\nterms\n\nHomeCraft contributors adapted the geometry, finishes and plan symbol. The model keeps its original license."));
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
        if source >= LIB_MATERIAL {
            if source != LIB_USER {
                m.command(45, wide_str!("Edit Material in Plan..."), true);
            }
            m.command(46, wide_str!("Duplicate Material..."), true);
            if source != LIB_USER { m.command(47, wide_str!("Save to User Catalog..."), true); }
        } else {
            m.command(45, wide_str!("Open Object..."), true);
            m.command(46, wide_str!("Customize and Place..."), true);
            m.command(47, wide_str!("Save Copy to My Library..."), true);
        }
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
            m.command(31, wide_str!("Edit Material in User Catalog..."), true);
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
            m.checked_command(10, wide_str!("Favorites Only"), true, self.favorites.get());
            m.checked_command(11, wide_str!("Include Subfolders"), true, self.deep.get());
            m.command(12, wide_str!("Show All Folders"), true);
            if let Some(c) = self.catalog.get() {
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
            if !self.layer_grid.get().is_null() {
                m.command(25, wide_str!("Show Layer Table"), true);
            }
            m.separator();
        }
        if has_preview(self.index) {
            m.checked_command(13, wide_str!("Show Preview"), true, self.show_preview.get());
        }
        m.checked_command(14, wide_str!("Show Details"), true, self.show_details.get());
        if self.child_list.get().is_null() || self.query.get()[0] != 0 {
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
    unsafe fn capture(b: &Browser) -> Option<Self> {
        let tree = PanelTree::capture(b)?;
        let owner = &tree.owner.state;
        let generation = owner.generation.get();
        let catalog = owner.catalog.get().map(|c| (c.clone(), c.generation.get()));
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
        // this registration pins the panel on this thread.
        // Only compare local values, with no messages during the read.
        let b = &self.tree.owner.state;
        !b.host.get().is_null()
            && b.generation.get() == self.generation
            && match (&self.catalog, b.catalog.get()) {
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
unsafe fn menu(b: &Browser, pt: tagPOINT, context: bool) {
    let Some(session) = (unsafe { BrowserPopup::capture(b) }) else {
        return;
    };
    let selected_row = current_row(b);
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
                browser_item_commands(&m, b.index, row, data, PlanRef::from_raw(app().lens.get()))
            }
            b.display_commands(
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
    let now = current_row(b);
    if !session.same_panel()
        || !now.view().same_value(row)
        || !unsafe { session.target.current() }
        || unsafe { read_catalogs(|data| popup_item(data, row)) } != source
    {
        return;
    }
    unsafe { browser_choice(&session, b, &selected_row, cmd) }
}

/// A display setting of a panel. Changing one lays the panel out and
/// fills it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DisplayOption {
    FavoritesOnly,
    Subfolders,
    Preview,
    Details,
    CatalogFolders,
    CatalogResults,
    /// A preference that filters the layer list.
    LayerFilter(&'static CStr),
    Refresh,
}

/// A command chosen from a panel's menu, decoded from its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PopupChoice {
    /// One of the Project Browser's own commands.
    Project(i32),
    /// A tool family for the palette, by its position in the list.
    Family(i32),
    Credits,
    EditAsset(i32),
    FitPalette,
    PaletteDefaults,
    PaletteDisplay(i32),
    CatalogItem {
        remove: bool,
    },
    Activate,
    PlaceNew,
    Favorite,
    Reveal,
    Properties,
    AssignLayer,
    CopyName,
    LayerVisibility {
        three: bool,
    },
    LayerLock,
    FindLayerObjects,
    LayerSets,
    LayerTable,
    CatalogTiles(bool),
    PlantChooser,
    AllFolders,
    ExpandAll(bool),
    Display(DisplayOption),
}

impl PopupChoice {
    /// `None` is a number that no panel menu offers.
    fn decode(command: i32) -> Option<Self> {
        use DisplayOption as Show;
        Some(match command {
            PB_RENAME..=PB_CLOSE => Self::Project(command),
            100.. => Self::Family(command - 100),
            45..=47 => Self::EditAsset(command),
            OBJECT_CREDITS => Self::Credits,
            FIT_TOOLS => Self::FitPalette,
            DEFAULT_TOOLS => Self::PaletteDefaults,
            LIST_TOOLS | GRID_TOOLS | KEEP_TOOLS => Self::PaletteDisplay(command),
            31 => Self::CatalogItem { remove: false },
            32 => Self::CatalogItem { remove: true },
            1 => Self::Activate,
            2 => Self::PlaceNew,
            3 => Self::Favorite,
            4 => Self::Reveal,
            5 => Self::Properties,
            6 => Self::AssignLayer,
            7 => Self::CopyName,
            18 => Self::LayerVisibility { three: false },
            19 => Self::LayerVisibility { three: true },
            20 => Self::LayerLock,
            21 => Self::FindLayerObjects,
            22 => Self::Display(Show::LayerFilter(c"layersUsedOnly")),
            23 => Self::Display(Show::LayerFilter(c"layersSelectedOnly")),
            24 => Self::LayerSets,
            25 => Self::LayerTable,
            10 => Self::Display(Show::FavoritesOnly),
            26 => Self::Display(Show::CatalogFolders),
            27 => Self::Display(Show::CatalogResults),
            28 => Self::CatalogTiles(false),
            29 => Self::CatalogTiles(true),
            30 => Self::PlantChooser,
            11 => Self::Display(Show::Subfolders),
            12 => Self::AllFolders,
            13 => Self::Display(Show::Preview),
            14 => Self::Display(Show::Details),
            15 => Self::ExpandAll(true),
            16 => Self::ExpandAll(false),
            17 => Self::Display(Show::Refresh),
            _ => return None,
        })
    }
}

#[test]
fn panel_menu_numbers_decode_to_one_command_each() {
    use DisplayOption as Show;
    use PopupChoice as Choice;
    for command in [PB_RENAME, PB_DELETE, PB_FIND, PB_CLOSE] {
        assert_eq!(Choice::decode(command), Some(Choice::Project(command)));
    }
    assert_eq!(Choice::decode(100), Some(Choice::Family(0)));
    assert_eq!(Choice::decode(163), Some(Choice::Family(63)));
    assert_eq!(Choice::decode(OBJECT_CREDITS), Some(Choice::Credits));
    assert_eq!(Choice::decode(FIT_TOOLS), Some(Choice::FitPalette));
    assert_eq!(Choice::decode(DEFAULT_TOOLS), Some(Choice::PaletteDefaults));
    for command in [LIST_TOOLS, GRID_TOOLS, KEEP_TOOLS] {
        assert_eq!(
            Choice::decode(command),
            Some(Choice::PaletteDisplay(command))
        );
    }
    assert_eq!(
        Choice::decode(31),
        Some(Choice::CatalogItem { remove: false })
    );
    assert_eq!(
        Choice::decode(32),
        Some(Choice::CatalogItem { remove: true })
    );
    assert_eq!(
        Choice::decode(18),
        Some(Choice::LayerVisibility { three: false })
    );
    assert_eq!(
        Choice::decode(19),
        Some(Choice::LayerVisibility { three: true })
    );
    assert_eq!(
        Choice::decode(22),
        Some(Choice::Display(Show::LayerFilter(c"layersUsedOnly")))
    );
    assert_eq!(
        Choice::decode(23),
        Some(Choice::Display(Show::LayerFilter(c"layersSelectedOnly")))
    );
    assert_eq!(Choice::decode(28), Some(Choice::CatalogTiles(false)));
    assert_eq!(Choice::decode(29), Some(Choice::CatalogTiles(true)));
    assert_eq!(Choice::decode(15), Some(Choice::ExpandAll(true)));
    assert_eq!(Choice::decode(16), Some(Choice::ExpandAll(false)));
    assert_eq!(Choice::decode(17), Some(Choice::Display(Show::Refresh)));
    // Every number a panel menu offers is a command, and each is distinct.
    for command in 45..=47 {
        assert_eq!(Choice::decode(command), Some(Choice::EditAsset(command)));
    }
    let offered: Vec<_> = (1..=7).chain(10..=37).chain(40..=47).collect();
    let decoded: Vec<_> = offered
        .iter()
        .map(|&command| Choice::decode(command).unwrap())
        .collect();
    for (i, choice) in decoded.iter().enumerate() {
        assert!(!decoded[..i].contains(choice));
    }
    for command in [i32::MIN, -1, 0, 8, 9, 38, 39, 48, 99] {
        assert_eq!(Choice::decode(command), None);
    }
}

/// # Safety
/// The menu target has just been validated. The caller retains the
/// browser registration and an owned row until dispatch is complete.
unsafe fn browser_choice(
    session: &BrowserPopup,
    b: &Browser,
    selected_row: &RowSnapshot,
    cmd: i32,
) {
    let Some(choice) = PopupChoice::decode(cmd) else {
        return;
    };
    let row = selected_row.view();
    let t = row.num(c"type") as i32;
    let option = match choice {
        PopupChoice::Display(option) => option,
        PopupChoice::Project(command) => {
            return unsafe { project_action(b, selected_row, command) }
        }
        PopupChoice::Family(index) => {
            // SAFETY: only the owned name leaves the palette read.
            let name = unsafe {
                read_palette(|p| {
                    let family = p.families().at(index);
                    (!family.is_null()).then(|| family.text(c"family").to_owned())
                })
            };
            if let Some(name) = name.filter(|_| workspace_active().is_null()) {
                unsafe { apply_palette_family(&name) }
            }
            if !session.same_panel() {
                return;
            }
            save_settings_soon();
            b.caption(B_SEARCH, wide_str!(""));
            if session.same_panel() {
                b.stop_timer(1);
                unsafe { populate(b) }
            }
            return;
        }
        PopupChoice::Credits => {
            // SAFETY: only the owned text leaves the catalog read.
            let credits =
                unsafe { read_catalogs(|data| object_credits(data.library, data.resolve(row))) };
            if let Some(mut text) = credits {
                // SAFETY: the terminated text is owned by this frame for
                // as long as the prompt is open.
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
        PopupChoice::FitPalette => return unsafe { palette_fit() },
        PopupChoice::PaletteDefaults => {
            // SAFETY: the request owns everything it takes from the read.
            let request = unsafe { read_palette(|p| p.command_defaults(None)) };
            if let Some(request) = request {
                unsafe { request.run() }
            }
            return;
        }
        PopupChoice::PaletteDisplay(command) => {
            // SAFETY: the edit ends before the palette is measured.
            let fit = palette_display(unsafe { PlanEdit::from_raw(app().prefs.get()) }, command);
            if fit {
                unsafe { palette_fit() }
            }
            if session.same_panel() {
                save_settings_soon();
                unsafe { populate(b) }
            }
            return;
        }
        PopupChoice::EditAsset(which) => return unsafe { edit_asset(row, which, None) },
        PopupChoice::CatalogItem { remove } => {
            // The dialog can rebuild the panel, so it gets its own key.
            let key = row.text(c"ref").to_owned();
            // SAFETY: the terminated key is owned by this frame, and the
            // callee only reads it.
            return unsafe { catalog_item_action(key.as_ptr().cast_mut(), remove) };
        }
        PopupChoice::Activate => return unsafe { activate(b, selected_row) },
        PopupChoice::PlaceNew => return unsafe { activate_asset(row, true) },
        PopupChoice::Favorite => return unsafe { favorite(b, selected_row) },
        PopupChoice::Reveal => {
            let path = if t == NODE_ASSET {
                row.text(c"path")
            } else {
                row.id()
            };
            return unsafe { reveal_in_browser(b.index, path) };
        }
        PopupChoice::Properties => {
            let key = row.text(c"ref");
            match t {
                NODE_CAMERA | NODE_PATH => {
                    let group = if t == NODE_CAMERA {
                        c"cameras"
                    } else {
                        c"walkPaths"
                    };
                    // SAFETY: the read ends with the address of the item.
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
                NODE_LAYER => unsafe { edit_layer(row.id()) },
                _ => {}
            }
            return;
        }
        PopupChoice::AssignLayer => {
            if selection_count() > 0 {
                let applied = unsafe { assign_selection_layer(row.id()) };
                app().action.set(fixed_text(c"Assign layer"));
                unsafe { changed(applied) }
            }
            return;
        }
        PopupChoice::CopyName => {
            // SAFETY: only the owned text leaves the catalog read.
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
            if let Some(block) = block.filter(|_| b.attached()) {
                // SAFETY: the registered host owns the clipboard request.
                unsafe { block.give_to(b.host.get()) };
            }
            return;
        }
        PopupChoice::LayerVisibility { three } => {
            // SAFETY: the edit ends before the change is announced.
            let drawing = unsafe { PlanEdit::from_raw(plan()) };
            let visible = layer_visible(drawing.view(), row.id(), three);
            set_layer_visibility(drawing, row.id(), three, !visible);
            app().action.set(fixed_text(c"Change layer visibility"));
            return unsafe { changed(true) };
        }
        PopupChoice::LayerLock => {
            // SAFETY: the read ends with the flag.
            let locked = !row.id().is_empty()
                && unsafe { PlanRef::from_raw(plan()) }
                    .field(c"layerLocks")
                    .flag(row.id());
            unsafe { change_layer_lock(row.id(), !locked) }
            app().action.set(fixed_text(c"Change layer lock"));
            return unsafe { changed(true) };
        }
        PopupChoice::FindLayerObjects => {
            // Selecting the objects can rebuild the panel, so the search
            // gets its own key.
            let key = row.id().to_owned();
            // SAFETY: the terminated key is owned by this frame, and the
            // callee only reads it.
            let found = unsafe { find_layer_objects(key.as_ptr().cast_mut()) };
            if found <= 0 {
                // SAFETY: the message is a constant, terminated string.
                unsafe {
                    notice(if found != 0 {
                        wide_ptr!("More than 4,096 objects are on that layer.")
                    } else {
                        wide_ptr!("No objects are on that layer.")
                    })
                }
            }
            return;
        }
        PopupChoice::LayerTable => {
            if b.attached() {
                // SAFETY: the registered host takes this private message,
                // whose parameters are numbers.
                unsafe { SendMessageW(b.host.get(), PANEL_LAYER_TREE, 0, 0) };
            }
            return;
        }
        PopupChoice::LayerSets => return unsafe { dispatch_browser(LAYER_PRESETS) },
        PopupChoice::CatalogTiles(tiles) => return unsafe { catalog_mode(b, tiles) },
        PopupChoice::PlantChooser => return unsafe { dispatch_browser(PLANT_CHOOSE) },
        PopupChoice::AllFolders => return unsafe { reveal_in_browser(b.index, c"") },
        PopupChoice::ExpandAll(expand) => return unsafe { session.expand_folders(expand) },
    };
    match option {
        DisplayOption::LayerFilter(name) => {
            // SAFETY: the edit ends before the settings are saved.
            let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
            prefs.set_flag(name, !prefs.view().flag(name));
            save_settings_soon();
        }
        DisplayOption::FavoritesOnly => {
            b.favorites.set(!b.favorites.get());
            if session.catalog.is_some() {
                return unsafe { catalog_navigate(b) };
            }
        }
        DisplayOption::CatalogFolders | DisplayOption::CatalogResults => {
            if let Some((c, _)) = &session.catalog {
                let field = if option == DisplayOption::CatalogFolders {
                    &c.folders
                } else {
                    &c.results
                };
                field.set(!field.get())
            }
        }
        DisplayOption::Subfolders => b.deep.set(!b.deep.get()),
        DisplayOption::Preview => b.show_preview.set(!b.show_preview.get()),
        DisplayOption::Details => b.show_details.set(!b.show_details.get()),
        DisplayOption::Refresh => {}
    }
    if let Some((c, _)) = session
        .catalog
        .as_ref()
        .filter(|_| option != DisplayOption::Refresh)
    {
        if !c.folders.get() && !c.results.get() && !b.show_preview.get() {
            c.results.set(true)
        }
        unsafe { catalog_save_view(b) }
        if session.same_panel() {
            unsafe { catalog_results(b) }
        }
        return;
    }
    if matches!(
        option,
        DisplayOption::Subfolders | DisplayOption::Preview | DisplayOption::Details
    ) {
        // SAFETY: the browser fields are read without dispatch and are
        // independent of the preference object being updated.
        unsafe { b.save_display(PlanEdit::from_raw(app().prefs.get())) };
        save_settings_soon();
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
        pane.set_flag(c"details", self.show_details.get());
        pane.set_flag(c"preview", self.show_preview.get());
        pane.set_flag(c"subfolders", self.deep.get());
    }

    fn folder_handles(&self) -> Vec<*mut c_void> {
        self.snapshot()
            .view()
            .children()
            .enumerate()
            .filter(|(_, row)| row.num(c"type") == NODE_FOLDER as f64)
            .filter_map(|(i, _)| {
                self.handles
                    .borrow()
                    .get(i)
                    .copied()
                    .filter(|h| !h.is_null())
            })
            .collect()
    }
}

impl BrowserPopup {
    /// # Safety
    /// This is the active popup. The panel is pinned for the duration.
    /// Do not reuse a handle after a notification has replaced the tree.
    unsafe fn expand_folders(&self, expand: bool) {
        let b = &self.tree.owner.state;
        let (folders, tree, previous) = (b.folder_handles(), b.tree.get(), b.filling.get());
        b.filling.set(true);
        for handle in folders {
            if !self.same_panel() {
                break;
            }
            unsafe {
                SendMessageW(tree, 4352 + 2, if expand { 2 } else { 1 }, handle as i64);
            }
        }
        if self.tree.current() {
            b.filling.set(previous)
        }
        if self.same_panel() && self.catalog.is_some() {
            unsafe { catalog_save_expansion(b) }
        }
    }
}

/// A command from the finish strip above the materials tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StripAction {
    /// A notification the strip consumes without acting on it.
    Ignore,
    Scope,
    UsedOnly,
    Painter(i32),
    PaintTool,
    EditMaterial,
    Editor(i32),
    Recent(i32),
}

impl StripAction {
    /// `None` leaves a command from outside the strip to the panel.
    fn decode(id: i32, code: i32) -> Option<Self> {
        if !(B_PAINT..B_RECENT + RECENT_SWATCHES).contains(&id) {
            return None;
        }
        // The scope list reports a changed selection. Buttons report a click.
        if code != i32::from(id == B_SCOPE) {
            return Some(Self::Ignore);
        }
        Some(match id {
            B_SCOPE => Self::Scope,
            B_ONLY => Self::UsedOnly,
            B_MATCH => Self::Painter(MAT_MATCH),
            B_BLEND => Self::Painter(MAT_BLEND),
            B_PICK => Self::Painter(PAINT_PICK),
            B_DEFAULT => Self::Painter(MAT_RESTORE),
            B_PAINT => Self::PaintTool,
            B_COPY => Self::EditMaterial,
            B_NEW => Self::Editor(MAT_NEW),
            B_IMPORT => Self::Editor(MAT_IMPORT),
            B_PLAN => Self::Editor(MAT_PLAN),
            _ => Self::Recent(id - B_RECENT),
        })
    }
}

#[test]
fn finish_strip_commands_require_their_own_notification_code() {
    assert_eq!(StripAction::decode(B_ACTIVE, 0), None);
    assert_eq!(StripAction::decode(B_RECENT + RECENT_SWATCHES, 0), None);
    assert_eq!(StripAction::decode(B_SCOPE, 0), Some(StripAction::Ignore));
    assert_eq!(StripAction::decode(B_SCOPE, 1), Some(StripAction::Scope));
    assert_eq!(StripAction::decode(B_ONLY, 1), Some(StripAction::Ignore));
    assert_eq!(StripAction::decode(B_ONLY, 0), Some(StripAction::UsedOnly));
    assert_eq!(
        StripAction::decode(B_PICK, 0),
        Some(StripAction::Painter(PAINT_PICK))
    );
    assert_eq!(
        StripAction::decode(B_PLAN, 0),
        Some(StripAction::Editor(MAT_PLAN))
    );
    assert_eq!(
        StripAction::decode(B_DEFAULT, 0),
        Some(StripAction::Painter(MAT_RESTORE))
    );
    assert_eq!(
        StripAction::decode(B_RECENT, 0),
        Some(StripAction::Recent(0))
    );
    assert_eq!(
        StripAction::decode(B_RECENT + RECENT_SWATCHES - 1, 0),
        Some(StripAction::Recent(RECENT_SWATCHES - 1))
    );
}

/// Run a command from the finish strip. True means it was consumed.
///
/// # Safety
/// As for [`Panel::message`]. A painter command may open a dialog or
/// change the tool, so nothing is borrowed from the strip across it.
unsafe fn strip_command(b: &Browser, id: i32, code: i32) -> bool {
    let Some(action) = StripAction::decode(id, code) else {
        return false;
    };
    if action == StripAction::Ignore {
        return true;
    }
    let Some(strip) = b.strip.get().cloned() else {
        return false;
    };
    match action {
        StripAction::Ignore => {}
        StripAction::Scope => {
            let choice = b.child(B_SCOPE).map_or(-1, |scope| {
                // SAFETY: the combo box reports its selection by value.
                unsafe { SendMessageW(scope, 327, 0, 0) as i32 }
            });
            if (0..5).contains(&choice) {
                unsafe { painter_command(MAT_COMPONENT + choice) };
            }
        }
        StripAction::UsedOnly => {
            // SAFETY: the host reports the state of its own check box.
            let checked = b.attached() && unsafe { IsDlgButtonChecked(b.host.get(), B_ONLY) } == 1;
            strip.used.set(checked);
            unsafe { populate(b) };
        }
        StripAction::Painter(command) => {
            unsafe { painter_command(command) };
        }
        StripAction::PaintTool => {
            let painting = app().tool.get() == PAINT_TOOL && app().variant.get() == 0;
            unsafe { set_tool(if painting { SELECT_TOOL } else { PAINT_TOOL }) };
        }
        StripAction::EditMaterial => unsafe { edit_paint_material() },
        StripAction::Editor(command) => unsafe { dispatch_browser(command) },
        StripAction::Recent(index) => {
            // SAFETY: only the owned key leaves the palette read.
            let key = unsafe { read_recent(index, |_, material| material.id().to_owned()) };
            if let Some(key) = key {
                unsafe { select_paint(Some(key)) };
            }
        }
    }
    unsafe { update_strip(b, true) };
    true
}

unsafe fn draw_swatch(b: &Browser, item: DrawRequest, i: i32) {
    let images = b.strip.get().and_then(|f| f.icons.borrow().clone());
    let icon = images.as_ref().and_then(|images| {
        let size = thumbnail_px(SWATCH_PIXELS);
        // SAFETY: read the recent palette while attached to this editor.
        unsafe {
            read_recent(i, |sources, material| {
                FinishPreview::prepare(images, sources, material, size)
            })
        }
        .flatten()?
        .insert(images)
    });
    // SAFETY: WM_DRAWITEM lends its device context through this call.
    let Some(mut canvas) = (unsafe { SavedDc::save(item.dc) }) else {
        return;
    };
    let rect = item.rect;
    if let Some((images, index)) = images.zip(icon) {
        images.list.draw(
            &mut canvas,
            index,
            tagPOINT {
                x: rect.left + ui_px(1),
                y: rect.top + ui_px(1),
            },
            ImageStyle::Normal,
        );
    }
    canvas.frame(
        rect,
        if item.state & 1 != 0 {
            ui_colors().accent
        } else {
            ui_colors().border
        },
    );
    if item.state & 16 != 0 {
        canvas.focus_rectangle(rect);
    }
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
    let b = &owner.state;
    // the ticket pins the panel, and the separate reference
    // keeps its controls alive through synchronous capture changes.
    let Some(c) = b.catalog.get().cloned() else {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    if c.split.get(sid as usize) != Some(&h) {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    }
    // SAFETY: the subclass receives a live window and the packed mouse
    // coordinates. MapWindowPoints writes just the one local point.
    unsafe {
        match msg {
            513 | 512 if msg == 513 || GetCapture() == h => {
                let mut point = tagPOINT {
                    x: 0,
                    y: (lp >> 16) as i16 as i32,
                };
                MapWindowPoints(h, b.host.get(), &raw mut point, 1);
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

/// A tree borrows one list. A catalog or tool palette borrows two
/// independently. Windows can keep one slot when the other changes.
#[derive(Clone, Copy)]
enum PanelImageSlot {
    Tree,
    Large,
    Small,
}

impl Browser {
    fn attached(&self) -> bool {
        !self.host.get().is_null() && browser_owner(self).is_some()
    }

    /// # Safety
    /// Use a live tree or shared-image list view created for this panel.
    /// The host and the two image owners must be on the editor thread.
    unsafe fn bind_images(&self, slot: PanelImageSlot, next: Option<Rc<ControlImages>>) -> bool {
        if !self.attached() {
            return false;
        }
        let (window, id, set, get, index) = match slot {
            PanelImageSlot::Tree => (self.tree.get(), B_TREE, 4352 + 9, 4352 + 8, 0),
            PanelImageSlot::Large | PanelImageSlot::Small => {
                let (control, id) = if self.index == P_PALETTE {
                    (self.child_list.get(), B_CHILD_LIST)
                } else {
                    (self.catalog_list(), B_RESULTS)
                };
                (
                    control,
                    id,
                    4096 + 3,
                    4096 + 2,
                    usize::from(matches!(slot, PanelImageSlot::Small)),
                )
            }
        };
        let current = || {
            self.attached()
                && !window.is_null()
                && unsafe { GetDlgItem(self.host.get(), id) } == window
        };
        if !current() {
            return false;
        }
        let handle = next.as_ref().map_or(0, |icons| icons.handle() as i64);
        // Both generations stay alive across SET and GET. A failed set
        // keeps the prior owner. Other slots are never unpinned here.
        unsafe { SendMessageW(window, set, index as u64, handle) };
        if !current() {
            return false;
        }
        let installed = unsafe { SendMessageW(window, get, index as u64, 0) };
        if !current() || installed != handle {
            return false;
        }
        self.attached_images[index].replace(next);
        true
    }
}

unsafe fn browser_scale(b: &Browser) {
    let tree = b.tree.get();
    let dpi = ui_dpi();
    if tree.is_null() || b.dpi.get() == dpi || !b.attached() {
        return;
    }
    let current = || b.attached() && b.tree.get() == tree && ui_dpi() == dpi;
    let mut height = if b.index == P_ESTIMATE { 26 } else { 22 };
    if let Some(f) = b.strip.get() {
        let icons = FinishImages::new(thumbnail_px(SWATCH_PIXELS));
        let next = icons.as_ref().map(|f| f.list.clone());
        if !unsafe { b.bind_images(PanelImageSlot::Tree, next) } {
            return;
        }
        f.icons.replace(icons);
        height = SWATCH_PIXELS + 4;
    }
    if b.catalog.get().is_some() || matches!(b.index, P_LIBRARY | P_OPENINGS) {
        let cache = Thumbnails::new(b.catalog.get().is_some());
        let big = cache.as_ref().map(|c| c.large.clone());
        b.pictures.clear();
        if let Some(c) = b.catalog.get() {
            let small = cache.as_ref().and_then(|c| c.small.clone());
            if !unsafe { b.bind_images(PanelImageSlot::Large, big) }
                || !unsafe { b.bind_images(PanelImageSlot::Small, small) }
            {
                return;
            }
            let spacing = tagPOINT {
                x: ui_px(90),
                y: ui_px(97),
            }
            .message_bits();
            unsafe { SendMessageW(c.list, 4096 + 53, 0, spacing) };
        } else {
            if !unsafe { b.bind_images(PanelImageSlot::Tree, big) } {
                return;
            }
            height = CATALOG_TREE + 4;
            unsafe { SendMessageW(tree, 4352 + 7, ui_px(12) as u64, 0) };
        }
        b.pictures.cache.replace(cache);
    }
    if current() {
        unsafe { SendMessageW(tree, 4352 + 27, ui_px(height) as u64, 0) };
        if current() {
            b.dpi.set(dpi);
        }
    }
}

/// Compute the layout before moving any controls. Windows may synchronously
/// lay the panel out again during any move, visibility or caption change.
#[derive(Default)]
struct PanelLayout(Vec<PanelStep>);

enum PanelStep {
    Move(i32, tagRECT),
    Hide(i32),
    Caption(i32, &'static [u16]),
    Columns,
    PaletteWidth,
    Preview(bool),
    CatalogPanes([i32; 3]),
}

struct PanelOptions {
    family: bool,
    layer_table: bool,
    input: Option<i32>,
    picking: bool,
}

impl PanelLayout {
    fn hide(&mut self, id: i32) {
        self.0.push(PanelStep::Hide(id));
    }
    fn place(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, visible: bool) {
        if visible {
            self.0.push(PanelStep::Move(
                id,
                tagRECT {
                    left: ui_px(x),
                    top: ui_px(y),
                    right: ui_px(x.saturating_add(w)),
                    bottom: ui_px(y.saturating_add(h)),
                },
            ));
        } else {
            self.hide(id);
        }
    }

    fn finish_strip(&mut self, count: i32, picking: bool, w: i32, top: &mut i32, bottom: &mut i32) {
        let h = *bottom - *top;
        let room = h >= 235 && w >= 160;
        let active = room && h >= 270;
        let wide = w >= 240;
        let mut y = *top;
        let col = (w - 6) / 3;
        self.place(B_ACTIVE, 4, y, w - 71, 23, active);
        self.place(B_DEFAULT, w - 64, y, 68, 23, active);
        if active {
            y += 26;
        }
        self.place(B_PAINT, 4, y, col, 25, room);
        self.place(B_PICK, 7 + col, y, col, 25, room);
        self.place(B_COPY, 10 + col * 2, y, w - 2 * col - 6, 25, room);
        if room {
            y += 28;
        }
        self.place(B_SCOPE, 4, y, w - 72, 174, room);
        self.place(B_ONLY, w - 64, y, 68, 24, room);
        if room {
            y += 27;
        }
        self.place(B_MATCH, 4, y, w - 72, 23, room);
        self.place(B_BLEND, w - 64, y, 68, 23, room);
        if room {
            y += 26;
        }
        let n = if active && h >= 325 {
            count.min(w / 30)
        } else {
            0
        };
        for i in 0..RECENT_SWATCHES {
            self.place(B_RECENT + i, 4 + 30 * i, y, 29, 29, i < n);
        }
        *top = y + if n != 0 { 32 } else { 0 };
        let foot = h >= 185 && w >= 160;
        if foot {
            *bottom -= 28;
        }
        self.place(B_NEW, 4, *bottom, col, 25, foot);
        self.place(B_IMPORT, 7 + col, *bottom, col, 25, foot);
        self.place(B_PLAN, 10 + col * 2, *bottom, w - 2 * col - 6, 25, foot);
        if room {
            self.0.push(PanelStep::Caption(
                B_PICK,
                if picking {
                    wide_str!("Picking")
                } else if wide {
                    wide_str!("Pick up")
                } else {
                    wide_str!("Pick")
                },
            ));
            self.0.push(PanelStep::Caption(
                B_MATCH,
                if wide {
                    wide_str!("Match clicked material")
                } else {
                    wide_str!("Match only")
                },
            ));
        }
    }

    fn catalog(&mut self, b: &Browser, c: &CatalogPane, w: i32, h: i32) {
        let search = h >= 88;
        let nav = search && w >= 164;
        let full = search && w >= 211;
        let bar = h >= 157;
        let mut top = if search { 33 } else { 2 };
        let mut bottom = h - 4;
        self.place(B_PREVIOUS, 4, 4, 25, 25, nav);
        self.place(B_FORWARD, 31, 4, 25, 25, nav);
        self.place(B_HOME, 58, 4, 25, 25, full);
        let left = if full {
            85
        } else if nav {
            58
        } else {
            4
        };
        self.place(
            B_SEARCH,
            left,
            4,
            w + 4 - left - if full { 54 } else { 27 },
            25,
            search,
        );
        self.place(B_STARRED, w - 48, 4, 25, 25, full);
        self.place(B_MORE, w - 21, 4, 25, 25, search);
        let narrowed = c.term_count() != 0 || b.filter_path.get()[0] != 0;
        let filters = bar && (narrowed || b.favorites.get());
        let term = filters && narrowed && w > 168;
        self.place(B_PARAMETER, 4, top, w - 88, 24, term);
        self.place(
            B_TERMS,
            if term { w - 81 } else { 4 },
            top,
            if term { 85 } else { w },
            24,
            filters,
        );
        if filters {
            top += 28;
        }
        if bar {
            bottom -= 26;
        }
        let trees = bar && w >= 232;
        self.place(B_PLANTS, 4, bottom, 52, 25, trees);
        let left = if trees { 59 } else { 4 };
        self.place(
            B_STATUS,
            left,
            bottom,
            w - left - 94,
            25,
            bar && w > left + 100,
        );
        self.place(B_FAV, w - 93, bottom, 27, 25, bar);
        self.place(B_USE, w - 63, bottom, 67, 25, bar);
        if bar {
            bottom -= 4;
        }
        let layout = PaneLayout::calculate(
            top,
            bottom,
            [c.folders.get(), c.results.get(), b.show_preview.get()],
            c.size.get(),
        );
        let sizes = layout.sizes;
        let offset = layout.offsets;
        let enabled = sizes.map(|n| n > 0);
        self.0.push(PanelStep::CatalogPanes(sizes));
        for (id, y) in [B_SPLIT0, B_SPLIT1].into_iter().zip(layout.splitters) {
            self.place(id, 4, y.unwrap_or(0), w, PaneLayout::GAP, y.is_some());
        }
        let title = if sizes[0] >= 92 { 22 } else { 0 };
        self.place(B_FOLDERS_TITLE, 4, offset[0], w, title, title > 0);
        self.place(
            B_TREE,
            4,
            offset[0] + title,
            w,
            sizes[0] - title,
            enabled[0],
        );
        let title = if sizes[1] >= 75 { 27 } else { 0 };
        let buttons = if w > 256 { 140 } else { 54 };
        self.place(B_RESULTS_TITLE, 4, offset[1], w - buttons, title, title > 0);
        self.place(
            B_SUBFOLDERS,
            w - 134,
            offset[1],
            83,
            24,
            title > 0 && w > 256,
        );
        self.place(B_MODE, w - 48, offset[1], 52, 24, title > 0);
        self.place(
            B_RESULTS,
            4,
            offset[1] + title,
            w,
            sizes[1] - title,
            enabled[1],
        );
        if enabled[1] {
            self.0.push(PanelStep::Columns);
        }
        let preview = sizes[2];
        let side = w >= 335 && preview >= 85;
        let info = if b.show_details.get() && preview >= 100 {
            (f64::from(preview) * 0.39).clamp(45., 72.) as i32
        } else {
            0
        };
        if side && b.show_details.get() {
            let image = preview.min((f64::from(w) * 0.48) as i32);
            self.place(B_PREVIEW, 4, offset[2], image, preview, true);
            self.place(B_INFO, 8 + image, offset[2], w - image - 4, preview, true);
        } else {
            self.place(B_PREVIEW, 4, offset[2], w, preview - info, enabled[2]);
            self.place(
                B_INFO,
                4,
                offset[2] + preview - info + 1,
                w,
                info - 1,
                info > 0,
            );
        }
        self.0.push(PanelStep::Preview(enabled[2]));
    }

    fn keys(&mut self, w: i32, bottom: &mut i32, rows: i32) {
        let full = rows == 3;
        if full {
            *bottom -= 29;
        }
        let button = 77.min((f64::from(w) * 0.35) as i32);
        self.place(B_KEY_LIST, 4, *bottom, w - button - 3, 200, full);
        self.place(B_EDIT_KEY, 4 + w - button, *bottom, button, 25, full);
        if full {
            *bottom -= 29;
        }
        for i in 0..3 {
            let x = w * i / 3;
            self.place(
                B_DEFINE + i,
                4 + x,
                *bottom,
                w * (i + 1) / 3 - x - 2,
                25,
                full,
            );
        }
        if rows != 0 {
            *bottom -= 29;
        }
        let small = ((w - 58) / 5).clamp(16, 44);
        for i in 0..6 {
            self.place(
                B_PREV_KEY + i,
                4 + i * small,
                *bottom,
                if i == 5 { w - small * 5 } else { small - 1 },
                25,
                rows > 0,
            );
        }
    }

    fn arrange(&mut self, b: &Browser, rect: tagRECT, options: PanelOptions) {
        // Windows client extents fit signed screen coordinates. Bound
        // synthetic sizes as well so the multi-column products fit i32.
        let w = ui_units(rect.right)
            .saturating_sub(8)
            .clamp(1, i32::MAX / 8);
        let h = ui_units(rect.bottom).clamp(0, i32::MAX / 8);
        if let Some(c) = b.catalog.get() {
            self.catalog(b, c, w, h);
            return;
        }
        if b.index == P_LAYERS {
            if options.layer_table {
                self.0.push(PanelStep::Move(220, rect));
                for id in [B_TREE, B_SEARCH, B_MORE, B_USE, B_STATUS, B_INFO] {
                    self.hide(id);
                }
                return;
            }
            self.hide(220);
        }
        let mut bottom = h - 4;
        let asset = asset_panel(b.index);
        let properties = b.index == P_PROPERTIES;
        let search = h >= if properties { 98 } else { 88 };
        let mut top = if search { 33 } else { 2 };
        self.place(B_HOME, 4, 4, 25, 25, search && asset);
        self.place(
            B_SEARCH,
            if asset { 32 } else { 4 },
            4,
            w - if asset { 57 } else { 29 },
            25,
            search,
        );
        self.place(B_MORE, w - 21, 4, 25, 25, search);
        if b.index == P_PALETTE {
            if b.query.get()[0] == 0 {
                self.hide(B_TREE);
                self.hide(B_USE);
                let title = if h > 115 { 24 } else { 0 };
                self.place(B_STATUS, 4, top, w, title, title != 0);
                top += title;
                let info = if !options.family {
                    bottom - top
                } else if b.show_details.get() && h - top > 145 {
                    64
                } else {
                    0
                };
                self.place(B_INFO, 4, bottom - info, w, info, info > 0);
                self.place(
                    B_CHILD_LIST,
                    4,
                    top,
                    w,
                    bottom - top - info - 3,
                    options.family,
                );
                self.0.push(PanelStep::PaletteWidth);
                return;
            }
            self.hide(B_CHILD_LIST);
        }
        if b.index == P_ESTIMATE {
            let scope = h >= 115;
            let half = (w - 3) / 2;
            self.place(B_PLAN_TOTAL, 4, top, half, 25, scope);
            self.place(B_FLOOR_TOTAL, 7 + half, top, w - half - 3, 25, scope);
            if scope {
                top += 29;
            }
        }
        let input = options.input;
        if h >= 136 || (input.is_some() && h >= 42) {
            bottom -= 27;
            let controls = if asset { 96 } else { 70 };
            self.place(B_STATUS, 4, bottom, w - controls, 25, input.is_none());
            if properties {
                self.place(B_VALUE, 4, bottom, w - controls, 25, input == Some(B_VALUE));
                self.place(
                    B_OPTION,
                    4,
                    bottom,
                    w - controls,
                    240,
                    input == Some(B_OPTION),
                );
            }
            self.place(B_USE, w - 60, bottom, 64, 25, true);
            self.place(B_FAV, w - 89, bottom, 26, 25, asset);
            bottom -= 4;
        } else {
            self.hide(B_USE);
            self.hide(B_STATUS);
            if properties {
                self.hide(B_VALUE);
                self.hide(B_OPTION);
            }
            self.hide(B_FAV);
        }
        if b.index == P_HISTORY && h >= 112 {
            let half = (w - 3) / 2;
            self.place(B_HOME, 4, top, half, 25, true);
            self.place(B_FAV, 7 + half, top, w - half - 3, 25, true);
            top += 29;
        }
        if let Some(f) = b.strip.get() {
            self.finish_strip(f.count.get(), options.picking, w, &mut top, &mut bottom);
        }
        let route = panel_route(b).is_some() && b.preview_mode.get() == SHOW_ROUTE;
        let controls = route && b.index == P_WALK;
        let available = bottom - top;
        let info = if !b.show_details.get() || available <= 118 {
            0
        } else if route {
            23
        } else {
            46
        };
        let show = b.show_preview.get()
            && (!properties || b.preview_mode.get() == SHOW_MODEL)
            && available - info > if controls { 172 } else { 195 };
        let rows = if !show || !controls {
            0
        } else if available - info > 234 {
            3
        } else {
            1
        };
        let slider = if !show || !route {
            0
        } else if controls {
            30
        } else {
            24
        };
        let space = available - info - rows * 29 - slider;
        let preview = if !show {
            0
        } else if controls {
            (space - 50).min((f64::from(space) * 0.72).max(60.) as i32)
        } else {
            245.min((f64::from(space) * 0.37) as i32)
        };
        self.0.push(PanelStep::Preview(preview > 0));
        bottom -= info;
        self.place(B_INFO, 4, bottom, w, info, info > 0);
        if b.index == P_WALK {
            self.keys(w, &mut bottom, rows);
        }
        bottom -= slider;
        self.place(B_SLIDER, 4, bottom, w, slider, slider > 0);
        bottom -= preview;
        self.place(B_PREVIEW, 4, bottom, w, preview, preview > 0);
        self.place(B_TREE, 4, top, w, bottom - top - 3, true);
    }
}

struct PanelResize<'a> {
    panel: &'a Browser,
    revision: u64,
    dpi: i32,
}
impl<'a> PanelResize<'a> {
    fn start(panel: &'a Browser) -> Self {
        let revision = panel.layout_revision.get().wrapping_add(1);
        panel.layout_revision.set(revision);
        Self {
            panel,
            revision,
            dpi: ui_dpi(),
        }
    }
    fn current(&self) -> bool {
        self.panel.layout_revision.get() == self.revision
            && ui_dpi() == self.dpi
            && self.panel.attached()
    }
    fn child(&self, id: i32) -> Option<*mut c_void> {
        if !self.current() {
            return None;
        }
        // SAFETY: look up the child of this registered window by number.
        let window = unsafe { GetDlgItem(self.panel.host.get(), id) };
        (!window.is_null()).then_some(window)
    }

    fn columns(&self) {
        let Some(c) = self.panel.catalog.get().filter(|c| !c.tiles.get()) else {
            return;
        };
        if self.child(B_RESULTS) != Some(c.list) {
            return;
        }
        let mut bounds = tagRECT::default();
        // SAFETY: this list still belongs to the active panel. Each width
        // is passed by value. The first change may trigger another layout.
        if unsafe { GetClientRect(c.list, &mut bounds) } == 0 {
            return;
        }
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
        for (id, width) in [name, each].into_iter().enumerate() {
            if self.child(B_RESULTS) != Some(c.list) {
                return;
            }
            unsafe { SendMessageW(c.list, 4096 + 30, id as u64, i64::from(width as u16)) };
        }
    }

    /// # Safety
    /// The editor is available on the owning window thread. Native paint
    /// and route callbacks may enter a new layout and retire this one.
    unsafe fn apply(&self, layout: PanelLayout) {
        let b = self.panel;
        for step in layout.0 {
            if !self.current() {
                return;
            }
            match step {
                PanelStep::Move(id, r) => {
                    let Some(control) = self.child(id) else {
                        continue;
                    };
                    let width = r.right.saturating_sub(r.left).max(1);
                    let height = r.bottom.saturating_sub(r.top).max(1);
                    let mut top = r.top;
                    let row = match id {
                        B_SCOPE => Some(ui_px(24)),
                        B_KEY_LIST | B_OPTION => Some(ui_px(25)),
                        _ => None,
                    };
                    if let Some(row_h) = row {
                        let mut actual = tagRECT::default();
                        // SAFETY: an active child is queried for its closed combo height.
                        if unsafe { GetWindowRect(control, &mut actual) } != 0 {
                            let combo_h = actual.bottom.saturating_sub(actual.top);
                            top = top.saturating_add((row_h - combo_h) / 2);
                        }
                    }
                    // SAFETY: an active child is moved with scalar dimensions.
                    unsafe { MoveWindow(control, r.left, top, width, height, 1) };
                    if self.child(id) == Some(control) {
                        unsafe { ShowWindow(control, 8) };
                    }
                }
                PanelStep::Hide(id) => {
                    if let Some(control) = self.child(id) {
                        unsafe { ShowWindow(control, 0) };
                    }
                }
                PanelStep::Caption(id, text) => {
                    if let Some(control) = self.child(id) {
                        if text.last() == Some(&0) {
                            // SAFETY: the static label stays live across WM_SETTEXT.
                            unsafe { SetWindowTextW(control, text.as_ptr().cast_mut()) };
                        }
                    }
                }
                PanelStep::Columns => self.columns(),
                PanelStep::PaletteWidth => unsafe { palette_width(b) },
                PanelStep::CatalogPanes(sizes) => {
                    if let Some(c) = b.catalog.get() {
                        c.sizes.set(sizes);
                    }
                }
                PanelStep::Preview(show) => {
                    if b.preview_shown.replace(show) != show && b.catalog.get().is_none() {
                        if !show {
                            stop_route(b);
                        }
                        if self.current() && b.index == P_WALK && !app().canvas.get().is_null() {
                            unsafe { InvalidateRect(app().canvas.get(), null_mut(), 0) };
                        }
                    }
                }
            }
        }
    }
}

/// # Safety
/// Read editor data on the window thread. Control messages never run
/// while a plan value or palette entry is borrowed.
unsafe fn size_browser(b: &Browser) {
    if b.tree.get().is_null() || !b.attached() {
        return;
    }
    let pass = PanelResize::start(b);
    let mut bounds = tagRECT::default();
    if unsafe { GetClientRect(b.host.get(), &mut bounds) } == 0 {
        return;
    }
    let input = if b.index == P_PROPERTIES {
        let row = current_row(b);
        b.input_id(row.view())
    } else {
        None
    };
    if !pass.current() {
        return;
    }
    let family = b.index == P_PALETTE
        && b.query.get()[0] == 0
        && unsafe { read_palette(|p| !p.current(PaletteContext::current()).is_null()) };
    let layer_table =
        b.index == P_LAYERS && !unsafe { PlanRef::from_raw(app().prefs.get()) }.flag(c"layersTree");
    let picking = app().variant.get() == PAINT_PICK && app().tool.get() == PAINT_TOOL;
    let mut layout = PanelLayout::default();
    layout.arrange(
        b,
        bounds,
        PanelOptions {
            family,
            layer_table,
            input,
            picking,
        },
    );
    unsafe { pass.apply(layout) };
}

#[test]
fn browser_layout_uses_original_height_thresholds_and_last_key_column() {
    let mut layout = PanelLayout::default();
    let mut top = 33;
    let mut bottom = 358;
    layout.finish_strip(9, false, 240, &mut top, &mut bottom);
    assert_eq!((top, bottom), (172, 330));
    let shown = |id| {
        layout
            .0
            .iter()
            .any(|s| matches!(s,PanelStep::Move(i,_)if *i==id))
    };
    assert!(shown(B_RECENT + 7) && !shown(B_RECENT + 8));
    let mut keys = PanelLayout::default();
    keys.keys(241, &mut bottom, 3);
    assert_eq!(bottom, 243);
    assert!(keys
        .0
        .iter()
        .any(|s| matches!(s,PanelStep::Move(B_PLAY,r) if r.right==ui_px(245))));
}

#[test]
fn repeated_layouts_expire_the_previous_measurements() {
    let b = Browser::default();
    let first = PanelResize::start(&b);
    let second = PanelResize::start(&b);
    assert_ne!(first.revision, second.revision);
    assert!(!first.current());
    assert_eq!(b.layout_revision.get(), second.revision);
}

unsafe fn catalog_pop(b: &Browser, index: i32) {
    // SAFETY: the command pins the panel. Navigation can send messages,
    // so release the terms borrow before updating controls.
    unsafe {
        let Some(c) = b.catalog.get().cloned() else {
            return;
        };
        if index >= 0 {
            c.navigation.borrow_mut().remove(index);
        } else {
            b.filter_path.set([0; 1024]);
        }
        c.forced.set(false);
        catalog_navigate(b);
    }
}

/// # Safety
/// The catalog and its controls belong to the editor thread. Keep only
/// copied search terms and the pane registration while the menu is open.
unsafe fn catalog_filters(b: &Browser) {
    let Some(session) = (unsafe { BrowserPopup::capture(b) }) else {
        return;
    };
    let Some((pane, _)) = &session.catalog else {
        return;
    };
    let terms = pane.navigation.borrow().searches();
    let Some(menu) = ToolMenu::new() else { return };
    if b.filter_path.get()[0] != 0 {
        menu.command(50, wide_str!("Remove folder filter"), true)
    }
    if b.favorites.get() {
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
                b.favorites.set(false);
                catalog_navigate(b);
            }
            52 => reveal_in_browser(b.index, c""),
            n if n > 0 && n as usize <= terms.len() => catalog_pop(b, n - 1),
            _ => {}
        }
    }
}

fn catalog_widen(b: &Browser) {
    let panel = b;
    if panel.catalog.get().is_some_and(|c| c.forced.replace(false)) {
        panel.filter_path.set([0; 1024]);
    }
}

unsafe fn catalog_commit(b: &Browser) {
    let mut query = [0; 512];
    // SAFETY: the search control fills a local buffer. Its notifications
    // cannot invalidate the query or borrow the terms while they change.
    unsafe {
        let Some(c) = b.catalog.get().cloned() else {
            return;
        };
        GetWindowTextW(b.search.get(), query.as_mut_ptr(), query.len() as i32);
        if after_spaces(wide_content(&query)).is_empty() {
            return;
        }
        if c.term_count() >= CATALOG_TERMS as i32 {
            SetWindowTextW(b.status.get(), wide_ptr!("Remove a filter first"));
            return;
        }
        catalog_widen(b);
        if !c.navigation.borrow_mut().push(&query) {
            return;
        }
        SetWindowTextW(b.search.get(), wide_ptr!(""));
        catalog_navigate(b);
    }
}

// Private messages a panel posts to its own host. Their parameters are
// numbers that are checked on arrival, never addresses.
const PANEL_LAYER_TREE: u32 = 32768 + 55;
const PANEL_OPEN: u32 = 32768 + 67;
const PANEL_OPEN_RESULT: u32 = 32768 + 68;
const PANEL_CUSTOMIZE: u32 = 32768 + 92;

/// One message for a panel host, decoded without following any address
/// it carries. A record lent with the message is read separately, once
/// its sender is known to be one of the panel's own controls.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PanelEvent {
    /// The host and all of its children have been destroyed.
    Destroyed,
    /// The layer panel switches between its tree and its table.
    LayerTree(bool),
    Resized,
    /// The owner-drawn child with this ID needs painting.
    Draw(u64),
    Timer(u64),
    /// A trackbar moved.
    Slider(*mut c_void),
    /// A context menu was requested. The keyboard supplies no position.
    Menu {
        source: *mut c_void,
        at: Option<(i32, i32)>,
    },
    /// A child control lends a notification record.
    Notify,
    Command {
        id: i32,
        code: i32,
    },
    /// A deferred request to open a tree row.
    Open {
        generation: u64,
        item: i64,
    },
    /// A deferred request to open a catalog result.
    OpenResult {
        generation: u64,
        row: i32,
    },
    /// An extended mouse button asks to go back or forward.
    Travel {
        back: bool,
    },
    Other,
}

impl PanelEvent {
    fn decode(msg: u32, wp: u64, lp: i64) -> Self {
        let low = i32::from(wp as u16);
        let high = i32::from((wp >> 16) as u16);
        match msg {
            130 => Self::Destroyed,
            PANEL_LAYER_TREE => Self::LayerTree(wp != 0),
            5 => Self::Resized,
            43 if lp != 0 => Self::Draw(wp),
            275 => Self::Timer(wp),
            276 => Self::Slider(lp as *mut c_void),
            123 => {
                let at = tagPOINT::from_message(lp);
                Self::Menu {
                    source: wp as *mut c_void,
                    at: (at.x != -1 || at.y != -1).then_some((at.x, at.y)),
                }
            }
            78 if lp != 0 => Self::Notify,
            273 => Self::Command {
                id: low,
                code: high,
            },
            PANEL_OPEN => Self::Open {
                generation: wp,
                item: lp,
            },
            PANEL_OPEN_RESULT => Self::OpenResult {
                generation: wp,
                row: lp as i32,
            },
            524 => Self::Travel { back: high == 1 },
            _ => Self::Other,
        }
    }
}

/// Records lent with a message. Nothing outside this module can make a
/// [`Notice`] or change the address inside it, so every read of a lent
/// record starts from the parameter of a message being dispatched.
mod lent {
    use super::{c_void, tagNMHDR};
    use std::{marker::PhantomData, ptr::NonNull};

    /// A notification record lent by a child control, which keeps it
    /// allocated until the host's window procedure returns. Only the
    /// sender's window and the code are copied here. Any other field is
    /// read one at a time, by code that knows the sender's class and
    /// which fields that class fills in for the code.
    #[derive(Clone, Copy)]
    pub(super) struct Notice<'m> {
        record: NonNull<tagNMHDR>,
        from: *mut c_void,
        code: i32,
        lent: PhantomData<&'m tagNMHDR>,
    }

    impl<'m> Notice<'m> {
        /// # Safety
        /// `lp` is zero or the parameter of a WM_NOTIFY message that is
        /// being dispatched for as long as `_dispatch` is borrowed.
        pub(super) unsafe fn borrow(_dispatch: &'m (), lp: i64) -> Option<Self> {
            let record = NonNull::new(lp as *mut tagNMHDR)?;
            let header = record.as_ptr();
            // SAFETY: every sender fills in the header that begins its
            // record. Each field is copied without borrowing the record.
            let (from, code) = unsafe {
                (
                    (&raw const (*header).hwndFrom).read_unaligned(),
                    (&raw const (*header).code).read_unaligned(),
                )
            };
            Some(Self {
                record,
                from,
                code: code as i32,
                lent: PhantomData,
            })
        }

        /// The window that sent the record.
        pub(super) fn from(&self) -> *mut c_void {
            self.from
        }

        pub(super) fn code(&self) -> i32 {
            self.code
        }

        /// The address of the record, typed as the one the sender's class
        /// documents for this code. Following it is the caller's claim
        /// about that class, one field at a time.
        pub(super) fn record<T>(&self) -> *mut T {
            self.record.as_ptr().cast()
        }
    }
}
use lent::Notice;

/// What an owner-drawn control of a panel is asked to paint. Only the
/// fields that every such control fills in are copied from its record.
#[derive(Clone, Copy)]
struct DrawRequest {
    dc: *mut c_void,
    rect: tagRECT,
    state: u32,
}

impl DrawRequest {
    /// # Safety
    /// `lp` is zero or the parameter of a WM_DRAWITEM message that is
    /// being dispatched.
    unsafe fn read(lp: i64) -> Option<Self> {
        let record = std::ptr::NonNull::new(lp as *mut tagDRAWITEMSTRUCT)?.as_ptr();
        // SAFETY: every owner-drawn control states its context, bounds
        // and state. The item number and item data, which a button or a
        // static control leaves unused, are never read.
        unsafe {
            Some(Self {
                dc: (&raw const (*record).hDC).read_unaligned(),
                rect: (&raw const (*record).rcItem).read_unaligned(),
                state: (&raw const (*record).itemState).read_unaligned(),
            })
        }
    }
}

/// What came with one message. A notification record stays with its
/// sender until the host's window procedure returns, and no longer.
#[derive(Clone, Copy)]
enum Lent<'m> {
    Nothing,
    Draw(DrawRequest),
    Notice(Notice<'m>),
}

impl<'m> Lent<'m> {
    /// # Safety
    /// `lp` is the unchanged parameter of the message that produced
    /// `event`, which is being dispatched while `dispatch` is borrowed.
    unsafe fn read(dispatch: &'m (), event: PanelEvent, lp: i64) -> Self {
        match event {
            // SAFETY: WM_DRAWITEM lends one record. Its fields are copied
            // before any painting can dispatch another message.
            PanelEvent::Draw(_) => {
                unsafe { DrawRequest::read(lp) }.map_or(Self::Nothing, Self::Draw)
            }
            // SAFETY: WM_NOTIFY lends a record that begins with a header.
            PanelEvent::Notify => {
                unsafe { Notice::borrow(dispatch, lp) }.map_or(Self::Nothing, Self::Notice)
            }
            _ => Self::Nothing,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum NoticeSource {
    Tree,
    Results,
    Palette,
}

impl NoticeSource {
    fn id(self) -> i32 {
        match self {
            Self::Tree => B_TREE,
            Self::Results => B_RESULTS,
            Self::Palette => B_CHILD_LIST,
        }
    }
}

/// The item a tree is painting, with the context it lends for that.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PaintRow {
    dc: *mut c_void,
    item: *mut c_void,
    tag: i64,
}

/// The custom draw stages that concern one item carry this flag.
const DRAW_STAGE_ITEM: u32 = 65536;

/// What a tree view reported, copied out of the record it lent.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TreeNotice {
    /// One stage of custom drawing. Only a stage that concerns one item
    /// names that item.
    Paint {
        stage: u32,
        row: Option<PaintRow>,
    },
    /// A tooltip is wanted for this item.
    Tip(*mut c_void),
    /// An image is wanted for the row with this tag.
    Image(i64),
    Selected,
    Expanded,
    Return,
    Click {
        double: bool,
    },
    Other,
}

/// What a list view reported, copied out of the record it lent.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ListNotice {
    Image {
        row: i32,
        wanted: bool,
    },
    Tip {
        row: i32,
    },
    /// A row changed. The old and new states are present only when the
    /// state is what changed.
    Changed {
        row: i32,
        state: Option<(u32, u32)>,
    },
    Click {
        row: i32,
        double: bool,
    },
    Return,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PanelNotice {
    Tree(TreeNotice),
    Results(ListNotice),
    Palette(ListNotice),
    /// Not from a control whose records this panel reads.
    Foreign,
}

/// The typed result of one message. An answer that belongs in a lent
/// record is stored by the window procedure, in one place.
#[derive(Debug, PartialEq)]
enum Reply {
    /// Not handled here. Continue with the default procedure.
    Default,
    /// Handled, with this result.
    Done(i64),
    /// The image a tree or list item asked for.
    Image(i32),
    /// Tooltip text that must fit in full or be left empty.
    Tip(CString),
    /// Tooltip text cut to the room the control offers.
    ShortTip(Vec<u16>),
}

impl Reply {
    /// The units to store in a tooltip buffer that has room for
    /// `capacity` units, without their terminator.
    fn tip(&self, capacity: usize) -> Option<Vec<u16>> {
        match self {
            Self::Tip(text) if capacity > 0 => {
                // The native conversion left an empty tip when the text
                // did not fit. A larger buffer cannot change the result.
                let mut units = vec![0; capacity.min(text.count_bytes() + 1)];
                write_wide(&mut units, text);
                units.truncate(wide_content(&units).len());
                Some(units)
            }
            Self::ShortTip(units) if capacity > 0 => {
                let units = wide_content(units);
                Some(units[..units.len().min(capacity - 1)].to_vec())
            }
            _ => None,
        }
    }
}

/// # Safety
/// `out` is null or writable for `capacity` units.
unsafe fn put_tip(out: *mut u16, capacity: i32, reply: &Reply) {
    let Ok(capacity) = usize::try_from(capacity) else {
        return;
    };
    if out.is_null() {
        return;
    }
    if let Some(units) = reply.tip(capacity) {
        // SAFETY: the text is shorter than the buffer the caller vouches for.
        unsafe { put_wide(out, capacity, &units) };
    }
}

impl Notice<'_> {
    /// # Safety
    /// The sender is a tree view control.
    unsafe fn tree(&self) -> TreeNotice {
        match self.code() {
            -12 => {
                let draw = self.record::<tagNMCUSTOMDRAWINFO>();
                // SAFETY: a tree's custom draw record begins with this
                // one, and every stage states which stage it is.
                let stage = unsafe { (&raw const (*draw).dwDrawStage).read_unaligned() };
                // The stages for the whole control leave the item fields
                // unset, so they are read only in a stage for one item.
                let row = (stage & DRAW_STAGE_ITEM != 0).then(|| {
                    // SAFETY: an item stage fills in these three fields.
                    unsafe {
                        PaintRow {
                            dc: (&raw const (*draw).hdc).read_unaligned(),
                            item: (&raw const (*draw).dwItemSpec).read_unaligned() as *mut c_void,
                            tag: (&raw const (*draw).lItemlParam).read_unaligned(),
                        }
                    }
                });
                TreeNotice::Paint { stage, row }
            }
            -414 => {
                let tip = self.record::<tagNMTVGETINFOTIPW>();
                // SAFETY: a request for a tooltip names its item.
                TreeNotice::Tip(unsafe { (&raw const (*tip).hItem).read_unaligned() })
            }
            -452 => {
                let info = self.record::<tagTVDISPINFOW>();
                // SAFETY: a request for display data always carries the
                // number the tree keeps with the item.
                TreeNotice::Image(unsafe { (&raw const (*info).item.lParam).read_unaligned() })
            }
            -451 => TreeNotice::Selected,
            -455 => TreeNotice::Expanded,
            -4 => TreeNotice::Return,
            -2 => TreeNotice::Click { double: false },
            -3 => TreeNotice::Click { double: true },
            _ => TreeNotice::Other,
        }
    }

    /// # Safety
    /// The sender is a list view control.
    unsafe fn list(&self) -> ListNotice {
        let code = self.code();
        match code {
            -177 => {
                let info = self.record::<tagLVDISPINFOW>();
                // SAFETY: a request for display data states what it wants
                // and for which row. The item's later, optional fields
                // are never read.
                let (mask, row) = unsafe {
                    (
                        (&raw const (*info).item.mask).read_unaligned(),
                        (&raw const (*info).item.iItem).read_unaligned(),
                    )
                };
                ListNotice::Image {
                    row,
                    wanted: mask & 2 != 0,
                }
            }
            -158 => {
                let tip = self.record::<tagNMLVGETINFOTIPW>();
                // SAFETY: a request for a tooltip names its row.
                ListNotice::Tip {
                    row: unsafe { (&raw const (*tip).iItem).read_unaligned() },
                }
            }
            -101 => {
                let change = self.record::<tagNMLISTVIEW>();
                // SAFETY: a change names its row and what changed.
                let (row, changed) = unsafe {
                    (
                        (&raw const (*change).iItem).read_unaligned(),
                        (&raw const (*change).uChanged).read_unaligned(),
                    )
                };
                // The two states mean something only for a state change.
                let state = (changed & 8 != 0).then(|| {
                    // SAFETY: a state change fills in both states.
                    unsafe {
                        (
                            (&raw const (*change).uOldState).read_unaligned(),
                            (&raw const (*change).uNewState).read_unaligned(),
                        )
                    }
                });
                ListNotice::Changed { row, state }
            }
            -2 | -3 => {
                let click = self.record::<tagNMITEMACTIVATE>();
                // SAFETY: a click on a list view names the row under it.
                ListNotice::Click {
                    row: unsafe { (&raw const (*click).iItem).read_unaligned() },
                    double: code == -3,
                }
            }
            -4 => ListNotice::Return,
            _ => ListNotice::Other,
        }
    }

    /// Read the record for the control that sent it. Only this panel's
    /// own tree and lists are recognized, so their classes are known.
    fn read(&self, panel: &Browser) -> PanelNotice {
        let Some(source) = panel.notice_source(self.from()) else {
            return PanelNotice::Foreign;
        };
        // SAFETY: the sender is a tree or list view created by this panel.
        // Windows delivered its record with the message being handled.
        unsafe {
            match source {
                NoticeSource::Tree => PanelNotice::Tree(self.tree()),
                NoticeSource::Results => PanelNotice::Results(self.list()),
                NoticeSource::Palette => PanelNotice::Palette(self.list()),
            }
        }
    }

    /// # Safety
    /// The sender is a live control of the stated kind that has not yet
    /// returned from sending this record.
    unsafe fn store(&self, source: NoticeSource, reply: &Reply) {
        match (source, self.code(), reply) {
            (NoticeSource::Tree, -452, &Reply::Image(image)) => {
                let info = self.record::<tagTVDISPINFOW>();
                // SAFETY: set only the fields this request asked for,
                // without forming a reference into the control's record.
                unsafe {
                    let mask = (&raw const (*info).item.mask).read_unaligned();
                    if mask & 2 != 0 {
                        (&raw mut (*info).item.iImage).write_unaligned(image);
                    }
                    if mask & 32 != 0 {
                        (&raw mut (*info).item.iSelectedImage).write_unaligned(image);
                    }
                }
            }
            (NoticeSource::Results, -177, &Reply::Image(image)) => {
                let info = self.record::<tagLVDISPINFOW>();
                // SAFETY: as above, for the list view's request.
                unsafe {
                    if (&raw const (*info).item.mask).read_unaligned() & 2 != 0 {
                        (&raw mut (*info).item.iImage).write_unaligned(image);
                    }
                }
            }
            (NoticeSource::Tree, -414, _) => {
                let tip = self.record::<tagNMTVGETINFOTIPW>();
                // SAFETY: the tree lends this buffer and states its size.
                unsafe {
                    let out = (&raw const (*tip).pszText).read_unaligned();
                    let capacity = (&raw const (*tip).cchTextMax).read_unaligned();
                    put_tip(out, capacity, reply);
                }
            }
            (NoticeSource::Results | NoticeSource::Palette, -158, _) => {
                let tip = self.record::<tagNMLVGETINFOTIPW>();
                // SAFETY: the list lends this buffer and states its size.
                unsafe {
                    let out = (&raw const (*tip).pszText).read_unaligned();
                    let capacity = (&raw const (*tip).cchTextMax).read_unaligned();
                    put_tip(out, capacity, reply);
                }
            }
            _ => {}
        }
    }

    /// Store an answer in the record or buffer the control lent. Handling
    /// the request may have destroyed the control along with a buffer it
    /// allocated, so the sender must still be this panel's own child.
    fn answer(&self, panel: &Browser, reply: &Reply) {
        let from = self.from();
        let Some(source) = panel.notice_source(from) else {
            return;
        };
        if panel.owns(source.id(), from) {
            // SAFETY: the control is alive inside its own notification,
            // which keeps the record lent until this procedure returns.
            unsafe { self.store(source, reply) }
        }
    }
}

impl Browser {
    /// One of this panel's own children, looked up by number while the
    /// registration still owns the host.
    fn child(&self, id: i32) -> Option<*mut c_void> {
        if !self.attached() {
            return None;
        }
        // SAFETY: the registered host resolves a child ID to its window.
        let window = unsafe { GetDlgItem(self.host.get(), id) };
        (!window.is_null()).then_some(window)
    }

    fn owns(&self, id: i32, window: *mut c_void) -> bool {
        !window.is_null() && self.child(id) == Some(window)
    }

    /// Which of this panel's common controls has this window handle.
    fn notice_source(&self, from: *mut c_void) -> Option<NoticeSource> {
        if from.is_null() {
            None
        } else if from == self.tree.get() {
            Some(NoticeSource::Tree)
        } else if from == self.catalog_list() {
            Some(NoticeSource::Results)
        } else if from == self.child_list.get() {
            Some(NoticeSource::Palette)
        } else {
            None
        }
    }

    fn enable(&self, id: i32, on: bool) {
        if let Some(control) = self.child(id) {
            // SAFETY: a live child of this panel takes its state by value.
            unsafe { EnableWindow(control, i32::from(on)) };
        }
    }

    /// Replace a child's text. The control copies it before returning.
    fn caption(&self, id: i32, text: &[u16]) {
        if !text.contains(&0) {
            return;
        }
        if let Some(control) = self.child(id) {
            // SAFETY: the terminated text outlives this synchronous call.
            unsafe { SetWindowTextW(control, text.as_ptr().cast_mut()) };
        }
    }

    fn text_length(&self, id: i32) -> i32 {
        // SAFETY: the length query passes no addresses.
        self.child(id)
            .map_or(0, |control| unsafe { GetWindowTextLengthW(control) })
    }

    fn repaint(&self, id: i32) {
        if let Some(control) = self.child(id) {
            // SAFETY: a null rectangle invalidates the whole live child.
            unsafe { InvalidateRect(control, null_mut(), 0) };
        }
    }

    fn client_rect(&self, id: i32) -> Option<tagRECT> {
        let control = self.child(id)?;
        let mut rect = tagRECT::default();
        // SAFETY: the system writes one rectangle on this stack frame.
        (unsafe { GetClientRect(control, &raw mut rect) } != 0).then_some(rect)
    }

    /// Ask a child to paint part of itself again, without erasing it.
    fn repaint_part(&self, id: i32, mut part: tagRECT) {
        if let Some(control) = self.child(id) {
            // SAFETY: the rectangle is read from this frame during the call.
            unsafe { InvalidateRect(control, &raw mut part, 0) };
        }
    }

    fn screen_rect(&self, id: i32) -> Option<tagRECT> {
        let control = self.child(id)?;
        let mut rect = tagRECT::default();
        // SAFETY: the system writes one rectangle on this stack frame.
        (unsafe { GetWindowRect(control, &raw mut rect) } != 0).then_some(rect)
    }

    /// Convert a position inside a child to screen units. A child that
    /// is gone leaves the point as it was.
    fn to_screen(&self, id: i32, mut point: tagPOINT) -> tagPOINT {
        if let Some(control) = self.child(id) {
            // SAFETY: the system converts one point on this stack frame.
            unsafe { ClientToScreen(control, &raw mut point) };
        }
        point
    }

    /// Start one of the host's numbered timers. It has no callback, so
    /// Windows keeps no address and only posts WM_TIMER to the host.
    fn start_timer(&self, id: u64, milliseconds: u32) -> bool {
        // SAFETY: the registered host receives the timer messages.
        self.attached() && unsafe { SetTimer(self.host.get(), id, milliseconds, None) } != 0
    }

    fn stop_timer(&self, id: u64) {
        if self.attached() {
            // SAFETY: the registered host owns this numbered timer.
            unsafe { KillTimer(self.host.get(), id) };
        }
    }

    /// Open a tree row once the current notification has returned. The
    /// item travels as a number and is compared on arrival, never used.
    fn defer_open(&self, item: *mut c_void) {
        if self.attached() {
            let generation = u64::from(self.generation.get());
            // SAFETY: both parameters of this private message are numbers.
            unsafe { PostMessageW(self.host.get(), PANEL_OPEN, generation, item as i64) };
        }
    }

    fn defer_open_result(&self, row: i32) {
        if self.attached() {
            let generation = u64::from(self.generation.get());
            // SAFETY: both parameters of this private message are numbers.
            unsafe {
                PostMessageW(
                    self.host.get(),
                    PANEL_OPEN_RESULT,
                    generation,
                    i64::from(row),
                )
            };
        }
    }
}

/// Ask the main window to save the preferences after a short delay.
fn save_settings_soon() {
    let main = app().main.get();
    if !main.is_null() {
        // SAFETY: a timer without a callback retains no address.
        unsafe { SetTimer(main, 8, 300, None) };
    }
}

fn cursor_position() -> Option<tagPOINT> {
    let mut point = tagPOINT::default();
    // SAFETY: the system writes one point on this stack frame.
    (unsafe { GetCursorPos(&raw mut point) } != 0).then_some(point)
}

/// The catalog's result list while it is still a child of its registered
/// panel. Each request carries numbers or a record on this stack frame,
/// and the list is checked again before every one of them.
#[derive(Clone, Copy)]
struct ResultList<'a> {
    panel: &'a Browser,
    list: *mut c_void,
}

impl<'a> ResultList<'a> {
    fn of(panel: &'a Browser) -> Option<Self> {
        let results = Self {
            panel,
            list: panel.catalog_list(),
        };
        results.live().then_some(results)
    }

    fn live(&self) -> bool {
        self.panel.owns(B_RESULTS, self.list)
    }

    /// The number the list keeps with a row. It is a checked tag, never
    /// an address.
    fn tag(&self, row: i32) -> Option<i64> {
        if !self.live() {
            return None;
        }
        // SAFETY: the live list view fills a record on the callee's stack.
        unsafe { list_item_tag(self.list, row) }
    }

    /// The first selected row.
    fn selected(&self) -> Option<i32> {
        if !self.live() {
            return None;
        }
        // SAFETY: the list takes a starting row and a flag by value.
        let row = unsafe { SendMessageW(self.list, 4096 + 12, u64::MAX, 2) } as i32;
        (row >= 0).then_some(row)
    }

    fn count(&self) -> i32 {
        if !self.live() {
            return 0;
        }
        // SAFETY: counting rows passes no addresses.
        unsafe { SendMessageW(self.list, 4096 + 4, 0, 0) as i32 }
    }

    fn selected_count(&self) -> u32 {
        if !self.live() {
            return 0;
        }
        // SAFETY: counting selected rows passes no addresses.
        unsafe { SendMessageW(self.list, 4096 + 50, 0, 0) as u32 }
    }

    /// Change the selection and focus bits of one row, or of every row.
    fn set_state(&self, row: Option<i32>, mask: u32, state: u32) {
        if !self.live() {
            return;
        }
        let mut item = tagLVITEMW {
            stateMask: mask,
            state,
            ..Default::default()
        };
        let row = row.map_or(u64::MAX, |row| row as u64);
        // SAFETY: the list reads this local record before it returns.
        unsafe { SendMessageW(self.list, 4096 + 43, row, &raw mut item as i64) };
    }

    fn row_rect(&self, row: i32) -> Option<tagRECT> {
        if row < 0 || !self.live() {
            return None;
        }
        // The left edge selects the bounds of the whole row on input.
        let mut bounds = tagRECT::default();
        // SAFETY: the list writes one rectangle on this stack frame.
        let found =
            unsafe { SendMessageW(self.list, 4096 + 14, row as u64, &raw mut bounds as i64) };
        (found as i32 != 0).then_some(bounds)
    }

    /// The row under a screen position.
    fn hit(&self, screen: tagPOINT) -> Option<i32> {
        if !self.live() {
            return None;
        }
        let mut hit = tagLVHITTESTINFO {
            pt: screen,
            ..Default::default()
        };
        // SAFETY: both calls use only this local record.
        let row = unsafe {
            ScreenToClient(self.list, &raw mut hit.pt);
            SendMessageW(self.list, 4096 + 18, 0, &raw mut hit as i64) as i32
        };
        (row >= 0).then_some(row)
    }
}

impl PanelTree {
    /// The tree window while this generation of rows is still shown in
    /// its registered panel.
    fn window(&self) -> Option<*mut c_void> {
        let panel = &self.owner.state;
        let tree = panel.tree.get();
        (self.current() && panel.owns(B_TREE, tree)).then_some(tree)
    }

    /// The item that has the caret, or null.
    fn caret(&self) -> *mut c_void {
        let Some(tree) = self.window() else {
            return null_mut();
        };
        // SAFETY: asking for the caret passes no item to the tree.
        unsafe { SendMessageW(tree, 4352 + 10, 9, 0) as *mut c_void }
    }

    /// The item under a screen position and the part of it that was hit.
    fn hit(&self, screen: tagPOINT) -> Option<(*mut c_void, u32)> {
        let tree = self.window()?;
        let mut hit = tagTVHITTESTINFO {
            pt: screen,
            ..Default::default()
        };
        // SAFETY: both calls use only this local record.
        let item = unsafe {
            ScreenToClient(tree, &raw mut hit.pt);
            SendMessageW(tree, 4352 + 17, 0, &raw mut hit as i64) as *mut c_void
        };
        (!item.is_null()).then_some((item, hit.flags))
    }

    /// True while `item` shows one of this generation's rows. Every entry
    /// in the panel's table came from this tree, and the table is emptied
    /// before the tree deletes its items, so a match is a live item.
    fn holds(&self, item: *mut c_void) -> bool {
        !item.is_null()
            && self.window().is_some()
            && self.owner.state.handles.borrow().contains(&item)
    }

    /// The number the tree keeps with one of its rows.
    fn item_tag(&self, item: *mut c_void) -> Option<i64> {
        if !self.holds(item) {
            return None;
        }
        let mut row = tagTVITEMW {
            mask: 4,
            hItem: item,
            ..Default::default()
        };
        // SAFETY: `holds` found the item among the rows of this live
        // tree, which fills the local record before it returns.
        let found = unsafe {
            SendMessageW(
                self.owner.state.tree.get(),
                4352 + 62,
                0,
                &raw mut row as i64,
            )
        };
        (found != 0 && self.current()).then_some(row.lParam)
    }

    /// Move the caret to one of this generation's rows.
    fn select(&self, item: *mut c_void) {
        if self.holds(item) {
            // SAFETY: `holds` found the item among the rows of this live tree.
            unsafe { SendMessageW(self.owner.state.tree.get(), 4352 + 11, 9, item as i64) };
        }
    }

    /// Where the tree draws one of this generation's rows.
    fn item_rect(&self, item: *mut c_void, text_only: bool) -> Option<tagRECT> {
        if !self.holds(item) {
            return None;
        }
        // SAFETY: `holds` found the item among the rows of this live tree.
        unsafe { tree_item_rect(self.owner.state.tree.get(), item, text_only) }
    }
}

/// # Safety
/// As for [`menu`]. The list is asked again after each of its answers.
unsafe fn catalog_popup(b: &Browser, at: Option<tagPOINT>) {
    let Some(list) = ResultList::of(b) else {
        return;
    };
    let point = match at {
        None => {
            let anchor = list.selected().and_then(|row| list.row_rect(row)).map_or(
                tagPOINT { x: 4, y: 4 },
                |row| tagPOINT {
                    x: row.left,
                    y: row.bottom,
                },
            );
            b.to_screen(B_RESULTS, anchor)
        }
        Some(point) => {
            match list.hit(point) {
                Some(row) => list.set_state(Some(row), 2 | 1, 2 | 1),
                None => list.set_state(None, 2, 0),
            }
            point
        }
    };
    let context = list.selected_count() > 0;
    unsafe { menu(b, point, context) }
}

/// Handle the messages that belong to the Library Browser's result list,
/// folder tree and navigation buttons. `None` leaves the message to the
/// handlers shared by every panel.
///
/// # Safety
/// As for [`Panel::message`]. Every row is copied before it is used, and
/// the generation is compared again after each message to the list.
unsafe fn catalog_message(b: &Browser, event: PanelEvent, notice: PanelNotice) -> Option<Reply> {
    let c = b.catalog.get().cloned()?;
    match event {
        PanelEvent::OpenResult { generation, row } => {
            let current = || generation == u64::from(b.generation.get());
            if current() && ResultList::of(b).and_then(|list| list.selected()) == Some(row) {
                let selected = catalog_row(b, row);
                if current() {
                    unsafe { activate(b, &selected) };
                }
            }
            Some(Reply::Done(0))
        }
        PanelEvent::Timer(1) => {
            if b.text_length(B_SEARCH) != 0 {
                catalog_widen(b);
            }
            unsafe { catalog_results(b) };
            Some(Reply::Done(0))
        }
        PanelEvent::Menu { source, at } if !source.is_null() && source == c.list => {
            unsafe { catalog_popup(b, at.map(|(x, y)| tagPOINT { x, y })) };
            Some(Reply::Done(0))
        }
        PanelEvent::Menu { source, .. } if !source.is_null() && source == b.tree.get() => {
            if let Some(list) = ResultList::of(b) {
                list.set_state(None, 2, 0);
            }
            None
        }
        PanelEvent::Travel { back } => {
            unsafe { catalog_go(b, if back { -1 } else { 1 }) };
            Some(Reply::Done(1))
        }
        PanelEvent::Command { id, code: 0 } => {
            match id {
                B_PREVIOUS => unsafe { catalog_go(b, -1) },
                B_FORWARD => unsafe { catalog_go(b, 1) },
                B_STARRED => {
                    b.favorites.set(!b.favorites.get());
                    unsafe { catalog_navigate(b) };
                }
                B_MODE => unsafe { catalog_mode(b, !c.tiles.get()) },
                B_SUBFOLDERS => {
                    c.forced.set(false);
                    b.deep.set(!b.deep.get());
                    unsafe {
                        catalog_save_view(b);
                        catalog_results(b);
                    }
                }
                B_PLANTS => unsafe { dispatch_browser(PLANT_CHOOSE) },
                B_PARAMETER => unsafe { catalog_pop(b, c.term_count() - 1) },
                B_TERMS => unsafe { catalog_filters(b) },
                _ => return None,
            }
            Some(Reply::Done(0))
        }
        PanelEvent::Notify => match notice {
            PanelNotice::Tree(TreeNotice::Selected) => {
                let folder = selected_tree_row(b);
                c.forced.set(false);
                let key = folder.view().id();
                if !folder.view().is_null() && key != fixed_cstr(&b.filter_path.get()) {
                    b.filter_path.set(fixed_text(key));
                    b.selected.set([0; 1024]);
                    unsafe { catalog_navigate(b) };
                }
                Some(Reply::Done(0))
            }
            PanelNotice::Tree(TreeNotice::Expanded) => {
                unsafe { catalog_save_expansion(b) };
                Some(Reply::Done(0))
            }
            PanelNotice::Results(notice) => unsafe { result_notice(b, &c, notice) },
            _ => None,
        },
        _ => None,
    }
}

/// # Safety
/// As for [`catalog_message`], for a notification from the result list.
unsafe fn result_notice(b: &Browser, c: &CatalogPane, notice: ListNotice) -> Option<Reply> {
    match notice {
        ListNotice::Image { row, wanted } => Some(if wanted {
            Reply::Image(unsafe { catalog_image(b, row, false) })
        } else {
            Reply::Done(0)
        }),
        ListNotice::Tip { row } => {
            let snapshot = catalog_row(b, row);
            let row = snapshot.view();
            if row.is_null() {
                return Some(Reply::Done(0));
            }
            // SAFETY: only the owned text leaves the catalog read.
            let details = unsafe {
                read_catalogs(|data| {
                    catalog_result_details(data.plan, row, data.resolve(row), false)
                })
            };
            Some(Reply::Tip(bounded_label(&[details.as_c_str()], 2047)))
        }
        ListNotice::Changed { state, .. } => {
            if state.is_some_and(|(old, new)| (new ^ old) & 2 != 0) {
                if ResultList::of(b).is_some_and(|list| list.selected_count() == 0) {
                    b.selected.set([0; 1024]);
                }
                unsafe { preview_selection(b) };
            }
            Some(Reply::Done(0))
        }
        ListNotice::Click { double: true, row } if row >= 0 => {
            unsafe { PostMessageW(b.host.get(), PANEL_CUSTOMIZE, u64::from(b.generation.get()), i64::from(row)) };
            Some(Reply::Done(0))
        }
        ListNotice::Click { double: false, row } => {
            // A first click may start a double-click. Only explicit activation
            // (Enter or Replace) is allowed to change an existing object.
            if row >= 0 {
                let selected = catalog_row(b, row);
                if unsafe { replaceable(selected.view().num(c"source") as i32) } == 0 {
                    open_result(b, Some(row));
                }
            }
            Some(Reply::Done(0))
        }
        ListNotice::Return => {
            open_result(b, None);
            Some(Reply::Done(0))
        }
        _ => None,
    }
}

/// Select a clicked result, or keep the row the keyboard chose, and
/// open it once the list has finished its own notification.
fn open_result(b: &Browser, clicked: Option<i32>) {
    let Some(list) = ResultList::of(b) else {
        return;
    };
    let Some(row) = clicked.or_else(|| list.selected()).filter(|&row| row >= 0) else {
        return;
    };
    list.set_state(Some(row), 2 | 1, 2 | 1);
    b.defer_open_result(row);
}

/// # Safety
/// As for [`menu`]. An item is selected only while the tree that just
/// reported it still shows the same generation of rows.
unsafe fn tree_menu(b: &Browser, at: Option<tagPOINT>) {
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let point = match at {
        None => match tree.item_rect(tree.caret(), true) {
            Some(row) => b.to_screen(
                B_TREE,
                tagPOINT {
                    x: row.left,
                    y: row.bottom,
                },
            ),
            None => cursor_position().unwrap_or(tagPOINT { x: -1, y: -1 }),
        },
        Some(point) => {
            let Some((item, _)) = tree
                .hit(point)
                .filter(|&(_, part)| part & (2 | 4 | 64 | 32) != 0)
            else {
                return unsafe { menu(b, point, false) };
            };
            tree.select(item);
            point
        }
    };
    unsafe { menu(b, point, true) }
}

/// # Safety
/// As for [`Panel::message`]. Each step may close or rebuild the panel.
unsafe fn layer_tree_mode(b: &Browser, tree: bool) {
    // SAFETY: the edit ends before the settings are saved or shown.
    unsafe { PlanEdit::from_raw(app().prefs.get()) }.set_flag(c"layersTree", tree);
    unsafe {
        preferences_save();
    }
    b.stop_timer(1);
    unsafe {
        size_browser(b);
        browser_refresh(P_LAYERS, true);
    }
    if !b.attached() {
        return;
    }
    let target = if tree {
        b.tree.get()
    } else {
        // SAFETY: the layer table resolves one of its own children.
        unsafe { GetDlgItem(b.layer_grid.get(), 10) }
    };
    // SAFETY: the panel still owns the controls it created.
    unsafe { SetFocus(target) };
}

/// # Safety
/// As for [`Panel::message`]. The edit ends before the tree is rebuilt.
unsafe fn estimate_scope(b: &Browser, whole_plan: bool) {
    unsafe { PlanEdit::from_raw(app().prefs.get()) }
        .ensure_object(c"estimatingList")
        .set_text(c"panelScope", if whole_plan { c"all" } else { c"level" });
    unsafe { populate(b) };
    save_settings_soon();
}

/// The image for one row of a tree that shows finishes or thumbnails.
///
/// # Safety
/// As for [`Panel::message`]. Only owned pixels leave the catalog read.
unsafe fn tree_image(b: &Browser, index: usize) -> i32 {
    let Some(strip) = b.strip.get().cloned() else {
        return unsafe { catalog_image(b, index as i32, false) };
    };
    let icons = strip.icons.borrow().clone();
    let size = thumbnail_px(SWATCH_PIXELS);
    icons
        .and_then(|images| {
            let preview = unsafe {
                read_catalogs(|data| {
                    let sources = FinishSources {
                        library: data.library,
                        drawing: data.plan,
                        catalog: data.user,
                    };
                    let table = b.snapshot();
                    let row = table.view().at(index as i32);
                    FinishPreview::prepare(&images, sources, data.resolve(row), size)
                })
            }?;
            preview.insert(&images)
        })
        .unwrap_or(-2)
}

/// Selecting the clicked item can rebuild the tree, so the item is used
/// again only while its generation is current.
fn tree_click(b: &Browser, double: bool) -> Reply {
    let Some(tree) = PanelTree::capture(b) else {
        return Reply::Done(0);
    };
    let cursor = cursor_position().unwrap_or_default();
    let Some((item, _)) = tree
        .hit(cursor)
        .filter(|&(_, part)| part & (2 | 4 | 64) != 0)
    else {
        return Reply::Done(0);
    };
    tree.select(item);
    if !tree.current() {
        return Reply::Default;
    }
    let row = row_of(b, item);
    let kind = row.view().num(c"type") as i32;
    if double && kind == NODE_ASSET {
        unsafe { PostMessageW(b.host.get(), PANEL_CUSTOMIZE, u64::from(b.generation.get()), -1) };
        return Reply::Done(1);
    }
    if kind == NODE_ASSET && unsafe { replaceable(row.view().num(c"source") as i32) } > 0 {
        return Reply::Done(1);
    }
    let single = matches!(
        kind,
        NODE_COST | NODE_ASSET | NODE_LAYER | NODE_STEP | NODE_COMMAND
    );
    if kind != NODE_FOLDER && single != double {
        b.defer_open(item);
        return Reply::Done(1);
    }
    Reply::Default
}

/// # Safety
/// As for [`Panel::message`], for a notification from the panel's tree.
unsafe fn tree_notice(b: &Browser, notice: TreeNotice) -> Reply {
    match notice {
        TreeNotice::Paint { stage, row } if b.index == P_ESTIMATE => {
            // SAFETY: the tree lends the context of a row it is painting.
            Reply::Done(unsafe { draw_cost(b, stage, row) })
        }
        TreeNotice::Tip(item) => {
            let row = row_of(b, item);
            let hint = row.view().text(c"hint");
            if hint.is_empty() {
                Reply::Done(0)
            } else {
                Reply::Tip(hint.to_owned())
            }
        }
        TreeNotice::Image(tag)
            if b.strip.get().is_some()
                || (b.catalog.get().is_none() && b.pictures.images().is_some()) =>
        {
            match b.tagged_index(tag) {
                Some(index) => Reply::Image(unsafe { tree_image(b, index) }),
                None => Reply::Done(0),
            }
        }
        TreeNotice::Selected => {
            unsafe { preview_selection(b) };
            Reply::Done(0)
        }
        TreeNotice::Return => {
            b.defer_open(null_mut());
            Reply::Done(0)
        }
        TreeNotice::Click { double } => tree_click(b, double),
        _ => Reply::Default,
    }
}

impl Panel {
    /// Retire the registration before another message can reuse the
    /// slot. Callbacks still on the stack keep the panel and its attached
    /// images alive through their own references.
    fn retire(&self) {
        let b = &self.state;
        b.host.set(null_mut());
        b.visible.set(false);
        b.filling.set(true);
        if let Some(route) = self.route.take() {
            route.timer.take();
        }
        unregister_panel(b.index, self.ticket);
    }

    /// # Safety
    /// As for [`Panel::message`], for a command from one of its buttons.
    unsafe fn command(&self, id: i32, code: i32) -> Reply {
        let b = &self.state;
        if b.index == P_WALK && (B_PREV_KEY..=B_KEY_LIST).contains(&id) {
            if code == i32::from(id == B_KEY_LIST) {
                unsafe { route_button(b, id) };
            }
            return Reply::Done(0);
        }
        if b.strip.get().is_some() && unsafe { strip_command(b, id, code) } {
            return Reply::Done(0);
        }
        match id {
            B_SEARCH => {
                if code == 768 {
                    b.start_timer(1, 135);
                }
            }
            B_PLAN_TOTAL | B_FLOOR_TOTAL => {
                if b.index == P_ESTIMATE && code == 0 {
                    unsafe { estimate_scope(b, id == B_PLAN_TOTAL) };
                }
            }
            B_VALUE | B_OPTION => {
                if (id == B_VALUE && code == 768) || (id == B_OPTION && code == 1) {
                    b.enable(B_USE, true);
                }
            }
            B_USE => {
                let ui = PropertyControls::capture(b, false);
                let row = current_row(b);
                if ui.as_ref().is_some_and(|ui| !ui.current()) {
                    return Reply::Done(0);
                }
                if ui.is_some() && b.property(row.view()).is_some() {
                    unsafe { property_apply(b) };
                } else {
                    unsafe { activate(b, &row) };
                }
            }
            B_FAV => {
                if b.index == P_HISTORY {
                    unsafe { dispatch_browser(REDO) };
                } else {
                    let row = current_row(b);
                    unsafe { favorite(b, &row) };
                }
            }
            B_HOME => {
                if b.index == P_HISTORY {
                    unsafe { dispatch_browser(UNDO) };
                } else {
                    unsafe { reveal_in_browser(b.index, c"") };
                }
            }
            B_MORE => {
                let button = b.screen_rect(B_MORE).unwrap_or_default();
                let point = tagPOINT {
                    x: button.left,
                    y: button.bottom,
                };
                unsafe { menu(b, point, false) };
            }
            _ => return Reply::Default,
        }
        Reply::Done(0)
    }

    /// Handle one decoded message for this panel's host.
    ///
    /// # Safety
    /// Called by the host's window procedure on the editor thread, where
    /// no borrow of the drawing, the catalogs or the preferences is held
    /// across a message. Any record in `lent` belongs to this message.
    unsafe fn message(&self, event: PanelEvent, lent: Lent<'_>) -> Reply {
        let b = &self.state;
        match event {
            PanelEvent::Destroyed => {
                self.retire();
                return Reply::Default;
            }
            PanelEvent::LayerTree(tree) if !b.layer_grid.get().is_null() => {
                unsafe { layer_tree_mode(b, tree) };
                return Reply::Done(0);
            }
            PanelEvent::Resized if !self.opening.get() => {
                unsafe { size_browser(b) };
                return Reply::Done(0);
            }
            PanelEvent::Draw(id) => {
                if let Lent::Draw(item) = lent {
                    let recent = B_RECENT as u64..(B_RECENT + RECENT_SWATCHES) as u64;
                    if b.strip.get().is_some() && recent.contains(&id) {
                        // SAFETY: the context is lent with this message.
                        unsafe { draw_swatch(b, item, id as i32 - B_RECENT) };
                        return Reply::Done(1);
                    }
                    if id == B_PREVIEW as u64 {
                        // SAFETY: the context is lent with this message.
                        unsafe { draw_browser_preview(b, item.dc, item.rect) };
                        return Reply::Done(1);
                    }
                }
            }
            PanelEvent::Timer(3) => {
                unsafe { catalog_load_visible(b) };
                return Reply::Done(0);
            }
            PanelEvent::Timer(2) => {
                if let Some(route) = panel_route(b) {
                    unsafe { route.advance(true) };
                    return Reply::Done(0);
                }
            }
            PanelEvent::Slider(source) if !source.is_null() && source == b.slider.get() => {
                if let Some(route) = panel_route(b) {
                    unsafe { route.advance(false) };
                    return Reply::Done(0);
                }
            }
            _ => {}
        }
        if b.filling.get() {
            return Reply::Default;
        }
        let notice = match lent {
            Lent::Notice(notice) => notice.read(b),
            _ => PanelNotice::Foreign,
        };
        let palette = b.child_list.get();
        match (event, notice) {
            (PanelEvent::Menu { source, at }, _) if !palette.is_null() && source == palette => {
                let point = match at {
                    Some((x, y)) => tagPOINT { x, y },
                    None => b.to_screen(B_CHILD_LIST, tagPOINT { x: 12, y: 12 }),
                };
                unsafe { menu(b, point, false) };
                return Reply::Done(0);
            }
            (PanelEvent::Notify, PanelNotice::Palette(notice)) => {
                return match PaletteList::capture(b) {
                    Some(list) => unsafe { list.notify(notice) },
                    None => Reply::Done(0),
                };
            }
            _ => {}
        }
        if b.catalog.get().is_some() {
            if let Some(reply) = unsafe { catalog_message(b, event, notice) } {
                return reply;
            }
        }
        match event {
            PanelEvent::Open { generation, item } => {
                let current = || generation == u64::from(b.generation.get());
                if current() {
                    let selected = current_row(b);
                    if current() && (item == 0 || item == b.row_handle(selected.view()) as i64) {
                        unsafe { activate(b, &selected) };
                    }
                }
                Reply::Done(0)
            }
            PanelEvent::Command { id, code } => unsafe { self.command(id, code) },
            PanelEvent::Timer(1) => {
                b.stop_timer(1);
                unsafe { populate(b) };
                Reply::Done(0)
            }
            PanelEvent::Menu { source, at } if !source.is_null() && source == b.tree.get() => {
                unsafe { tree_menu(b, at.map(|(x, y)| tagPOINT { x, y })) };
                Reply::Done(0)
            }
            PanelEvent::Notify => match notice {
                PanelNotice::Tree(notice) => unsafe { tree_notice(b, notice) },
                _ => Reply::Default,
            },
            _ => Reply::Default,
        }
    }
}

/// # Safety
/// Windows calls this for a host subclassed by [`PanelBuilder`], with the
/// parameters of one message and the ticket of the registration.
unsafe extern "C" fn browser_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    // LVN_DELETEALLITEMS: rows own nothing, so decline a notification for
    // each of the thousands of library rows. This must also apply to a
    // retired panel, whose lists are emptied as the window is destroyed.
    // SAFETY: a notification that carries a record begins with its header.
    if msg == 78 && lp != 0 && unsafe { (*(lp as *const tagNMHDR)).code } as i32 == -104 {
        return 1;
    }
    // The registry is local to the editor thread. Any other caller, or a
    // retired ticket, finds no panel and leaves the message untouched.
    let owner = registered_panel(data).filter(|owner| owner.state.host.get() == h && sid == 1);
    let Some(owner) = owner else {
        // SAFETY: forward the original parameters unchanged.
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    if msg == PANEL_CUSTOMIZE {
        let b = &owner.state;
        let current = || wp == u64::from(b.generation.get());
        if asset_panel(b.index) && current() && (lp == -1 || ResultList::of(b).and_then(|list|list.selected()).map(i64::from)==Some(lp)) {
            let selected = current_row(b);
            if current() && selected.view().num(c"type") as i32 == NODE_ASSET {
                unsafe { edit_asset(selected.view(), 45, None) };
            }
        }
        return 0;
    }
    let event = PanelEvent::decode(msg, wp, lp);
    let dispatch = ();
    // SAFETY: Windows lends any record in `lp` to this procedure, which
    // drops the borrow before it returns.
    let lent = unsafe { Lent::read(&dispatch, event, lp) };
    // SAFETY: the editor ends every borrow of its documents before it
    // sends or dispatches a message, and this is its own thread.
    match unsafe { owner.message(event, lent) } {
        // SAFETY: forward the original parameters unchanged.
        Reply::Default => unsafe { DefSubclassProc(h, msg, wp, lp) },
        Reply::Done(result) => result,
        answer => {
            if let Lent::Notice(notice) = lent {
                notice.answer(&owner.state, &answer);
            }
            0
        }
    }
}

#[test]
fn panel_messages_decode_without_following_their_parameters() {
    let address = std::ptr::without_provenance_mut::<c_void>;
    assert_eq!(PanelEvent::decode(130, 0, 0), PanelEvent::Destroyed);
    assert_eq!(PanelEvent::decode(5, 0, 0), PanelEvent::Resized);
    assert_eq!(
        PanelEvent::decode(PANEL_LAYER_TREE, 1, 0),
        PanelEvent::LayerTree(true)
    );
    assert_eq!(
        PanelEvent::decode(PANEL_LAYER_TREE, 0, 9),
        PanelEvent::LayerTree(false)
    );
    // A drawing or notification message without a record is not one.
    assert_eq!(PanelEvent::decode(43, 3, 0), PanelEvent::Other);
    assert_eq!(PanelEvent::decode(43, 3, 64), PanelEvent::Draw(3));
    assert_eq!(PanelEvent::decode(78, 2, 0), PanelEvent::Other);
    assert_eq!(PanelEvent::decode(78, 2, 64), PanelEvent::Notify);
    assert_eq!(PanelEvent::decode(275, 3, 0), PanelEvent::Timer(3));
    assert_eq!(
        PanelEvent::decode(276, 0, 44),
        PanelEvent::Slider(address(44))
    );
    let command = (768 << 16) | B_SEARCH as u64;
    assert_eq!(
        PanelEvent::decode(273, command, 0),
        PanelEvent::Command {
            id: B_SEARCH,
            code: 768
        }
    );
    // The keyboard reports no position. A position keeps its signs.
    assert_eq!(
        PanelEvent::decode(123, 5, -1),
        PanelEvent::Menu {
            source: address(5),
            at: None
        }
    );
    assert_eq!(
        PanelEvent::decode(123, 5, (20 << 16) | 0xfffd),
        PanelEvent::Menu {
            source: address(5),
            at: Some((-3, 20))
        }
    );
    assert_eq!(
        PanelEvent::decode(524, 1 << 16, 0),
        PanelEvent::Travel { back: true }
    );
    assert_eq!(
        PanelEvent::decode(524, 2 << 16, 0),
        PanelEvent::Travel { back: false }
    );
    assert_eq!(
        PanelEvent::decode(PANEL_OPEN, 7, 9),
        PanelEvent::Open {
            generation: 7,
            item: 9
        }
    );
    assert_eq!(
        PanelEvent::decode(PANEL_OPEN_RESULT, 7, 9),
        PanelEvent::OpenResult {
            generation: 7,
            row: 9
        }
    );
    assert_eq!(PanelEvent::decode(15, 1, 1), PanelEvent::Other);
}

#[test]
fn tooltip_replies_never_exceed_the_buffer_a_control_offers() {
    let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    // A catalog tip must fit together with its terminator, or stay empty.
    let whole = Reply::Tip(c"Door".to_owned());
    assert_eq!(whole.tip(64), Some(wide("Door")));
    assert_eq!(whole.tip(5), Some(wide("Door")));
    assert_eq!(whole.tip(4), Some(Vec::new()));
    assert_eq!(whole.tip(1), Some(Vec::new()));
    assert_eq!(whole.tip(0), None);
    // A palette tip is cut to the room that is left for it.
    let mut name = wide("Window");
    name.extend([0, 88]);
    let short = Reply::ShortTip(name);
    assert_eq!(short.tip(64), Some(wide("Window")));
    assert_eq!(short.tip(4), Some(wide("Win")));
    assert_eq!(short.tip(1), Some(Vec::new()));
    assert_eq!(short.tip(0), None);
    for other in [Reply::Default, Reply::Done(1), Reply::Image(3)] {
        assert_eq!(other.tip(64), None);
    }

    let mut out = [0xffffu16; 6];
    // SAFETY: the buffer has room for the four units that are offered.
    unsafe { put_tip(out.as_mut_ptr(), 4, &short) };
    assert_eq!(out, [87, 105, 110, 0, 0xffff, 0xffff]);
    let mut out = [0xffffu16; 6];
    // SAFETY: as above. Text that cannot fit leaves an empty string.
    unsafe { put_tip(out.as_mut_ptr(), 4, &whole) };
    assert_eq!(out, [0, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]);
    let mut out = [0xffffu16; 6];
    // SAFETY: nothing is written without room, a buffer or a tip.
    unsafe {
        put_tip(out.as_mut_ptr(), 0, &short);
        put_tip(out.as_mut_ptr(), -1, &short);
        put_tip(null_mut(), 4, &short);
        put_tip(out.as_mut_ptr(), 4, &Reply::Done(0));
    }
    assert_eq!(out, [0xffff; 6]);
}

#[test]
fn lent_records_are_read_one_guaranteed_field_at_a_time() {
    let dispatch = ();
    let address = std::ptr::without_provenance_mut::<c_void>;
    let from = address(0x40);
    let header = |code: i32| tagNMHDR {
        hwndFrom: from,
        idFrom: 0,
        code: code as u32,
    };
    // A missing record is never followed, whatever the message claims.
    // SAFETY: zero stands for no record at all.
    unsafe {
        assert!(Notice::borrow(&dispatch, 0).is_none());
        assert!(DrawRequest::read(0).is_none());
        for event in [PanelEvent::Draw(3), PanelEvent::Notify] {
            assert!(matches!(Lent::read(&dispatch, event, 0), Lent::Nothing));
        }
    }
    // A message that lends nothing does not have its parameter followed.
    // SAFETY: the dangling address is ignored for this message.
    assert!(matches!(
        unsafe { Lent::read(&dispatch, PanelEvent::Timer(1), 8) },
        Lent::Nothing
    ));

    // SAFETY: zero is a valid value for every field of these records.
    let mut draw: tagDRAWITEMSTRUCT = unsafe { zeroed() };
    draw.hDC = address(0x50);
    draw.rcItem = tagRECT {
        left: 1,
        top: 2,
        right: 3,
        bottom: 4,
    };
    draw.itemState = 17;
    draw.itemData = u64::MAX;
    // SAFETY: the record is a live local for the whole call.
    let lent = unsafe { Lent::read(&dispatch, PanelEvent::Draw(3), &raw const draw as i64) };
    let Lent::Draw(request) = lent else {
        panic!("a drawing request was expected");
    };
    assert_eq!((request.dc, request.state), (address(0x50), 17));
    let rect = request.rect;
    assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (1, 2, 3, 4));

    // Codes that carry only a header are decoded from a bare header.
    for (code, tree, list) in [
        (-4, TreeNotice::Return, ListNotice::Return),
        (-451, TreeNotice::Selected, ListNotice::Other),
        (-455, TreeNotice::Expanded, ListNotice::Other),
        (-2, TreeNotice::Click { double: false }, ListNotice::Other),
        (-3, TreeNotice::Click { double: true }, ListNotice::Other),
        (-999, TreeNotice::Other, ListNotice::Other),
    ] {
        let bare = header(code);
        // SAFETY: the header is a live local, and a tree reads no more.
        let notice = unsafe { Notice::borrow(&dispatch, &raw const bare as i64) }.unwrap();
        assert_eq!((notice.from(), notice.code()), (from, code));
        assert_eq!(unsafe { notice.tree() }, tree);
        if !matches!(code, -2 | -3) {
            // SAFETY: a list reads no more than the header for these.
            assert_eq!(unsafe { notice.list() }, list);
        }
    }

    // SAFETY: zero is a valid value for every field of this record.
    let mut paint: tagNMCUSTOMDRAWINFO = unsafe { zeroed() };
    paint.hdr = header(-12);
    paint.hdc = address(0x60);
    paint.dwItemSpec = 0x70;
    paint.lItemlParam = 77;
    for (stage, row) in [
        // Before the whole tree is painted, no item is named.
        (1, None),
        (2, None),
        (
            65537,
            Some(PaintRow {
                dc: address(0x60),
                item: address(0x70),
                tag: 77,
            }),
        ),
        (
            65538,
            Some(PaintRow {
                dc: address(0x60),
                item: address(0x70),
                tag: 77,
            }),
        ),
    ] {
        paint.dwDrawStage = stage;
        // SAFETY: the record is a live local of the type a tree sends.
        let notice = unsafe { Notice::borrow(&dispatch, &raw const paint as i64) }.unwrap();
        assert_eq!(unsafe { notice.tree() }, TreeNotice::Paint { stage, row });
    }

    // SAFETY: zero is a valid value for every field of this record.
    let mut change: tagNMLISTVIEW = unsafe { zeroed() };
    change.hdr = header(-101);
    change.iItem = 3;
    change.uOldState = 0;
    change.uNewState = 2;
    for (changed, state) in [(1, None), (8, Some((0, 2))), (8 | 1, Some((0, 2)))] {
        change.uChanged = changed;
        // SAFETY: the record is a live local of the type a list sends.
        let notice = unsafe { Notice::borrow(&dispatch, &raw const change as i64) }.unwrap();
        assert_eq!(
            unsafe { notice.list() },
            ListNotice::Changed { row: 3, state }
        );
    }

    // SAFETY: zero is a valid value for every field of this record.
    let mut click: tagNMITEMACTIVATE = unsafe { zeroed() };
    click.iItem = 9;
    for (code, double) in [(-2, false), (-3, true)] {
        click.hdr = header(code);
        // SAFETY: the record is a live local of the type a list sends.
        let notice = unsafe { Notice::borrow(&dispatch, &raw const click as i64) }.unwrap();
        assert_eq!(
            unsafe { notice.list() },
            ListNotice::Click { row: 9, double }
        );
    }
}

#[test]
fn answers_touch_only_the_fields_a_request_asked_for() {
    let dispatch = ();
    let from = std::ptr::without_provenance_mut::<c_void>(0x40);
    let header = |code: i32| tagNMHDR {
        hwndFrom: from,
        idFrom: 0,
        code: code as u32,
    };

    for (mask, image, selected) in [(2, 4, -1), (32, -1, 4), (2 | 32, 4, 4), (1, -1, -1)] {
        let mut info = tagTVDISPINFOW {
            hdr: header(-452),
            item: tagTVITEMW {
                mask,
                iImage: -1,
                iSelectedImage: -1,
                lParam: 55,
                ..Default::default()
            },
        };
        // SAFETY: the record is a live local of the type a tree sends.
        let notice = unsafe { Notice::borrow(&dispatch, &raw mut info as i64) }.unwrap();
        assert_eq!(unsafe { notice.tree() }, TreeNotice::Image(55));
        // SAFETY: the record stays writable for this call.
        unsafe { notice.store(NoticeSource::Tree, &Reply::Image(4)) };
        assert_eq!(
            (info.item.iImage, info.item.iSelectedImage),
            (image, selected)
        );
    }

    for (mask, wanted, image) in [(2, true, 4), (1, false, -9), (2 | 1, true, 4)] {
        let mut info = tagLVDISPINFOW {
            hdr: header(-177),
            item: tagLVITEMW {
                mask,
                iItem: 6,
                iImage: -9,
                ..Default::default()
            },
        };
        // SAFETY: the record is a live local of the type a list sends.
        let notice = unsafe { Notice::borrow(&dispatch, &raw mut info as i64) }.unwrap();
        assert_eq!(
            unsafe { notice.list() },
            ListNotice::Image { row: 6, wanted }
        );
        // The palette list never supplies images, so nothing is stored.
        // SAFETY: the record stays writable for these calls.
        unsafe {
            notice.store(NoticeSource::Palette, &Reply::Image(4));
            notice.store(NoticeSource::Tree, &Reply::Image(4));
            notice.store(NoticeSource::Results, &Reply::Done(0));
        }
        assert_eq!(info.item.iImage, -9);
        unsafe { notice.store(NoticeSource::Results, &Reply::Image(4)) };
        assert_eq!(info.item.iImage, image);
    }

    let mut text = [0xffffu16; 8];
    // SAFETY: zero is a valid value for every field of this record.
    let mut tip: tagNMTVGETINFOTIPW = unsafe { zeroed() };
    tip.hdr = header(-414);
    tip.pszText = text.as_mut_ptr();
    tip.cchTextMax = 6;
    tip.hItem = from;
    // SAFETY: the record and its buffer are live locals.
    let notice = unsafe { Notice::borrow(&dispatch, &raw mut tip as i64) }.unwrap();
    assert_eq!(unsafe { notice.tree() }, TreeNotice::Tip(from));
    unsafe { notice.store(NoticeSource::Tree, &Reply::Tip(c"Hinge".to_owned())) };
    assert_eq!(text, [72, 105, 110, 103, 101, 0, 0xffff, 0xffff]);
    unsafe { notice.store(NoticeSource::Tree, &Reply::Tip(c"Hinges".to_owned())) };
    assert_eq!(text[0], 0);
    assert_eq!(text[6..], [0xffff, 0xffff]);
    // A reply that is not a tip leaves the buffer as it was.
    text[0] = 72;
    unsafe { notice.store(NoticeSource::Tree, &Reply::Done(0)) };
    assert_eq!(text[0], 72);

    let mut text = [0xffffu16; 8];
    // SAFETY: zero is a valid value for every field of this record.
    let mut tip: tagNMLVGETINFOTIPW = unsafe { zeroed() };
    tip.hdr = header(-158);
    tip.pszText = text.as_mut_ptr();
    tip.cchTextMax = 4;
    tip.iItem = 5;
    // SAFETY: the record and its buffer are live locals.
    let notice = unsafe { Notice::borrow(&dispatch, &raw mut tip as i64) }.unwrap();
    assert_eq!(unsafe { notice.list() }, ListNotice::Tip { row: 5 });
    let name = "Window".encode_utf16().collect();
    unsafe { notice.store(NoticeSource::Palette, &Reply::ShortTip(name)) };
    assert_eq!(text[..5], [87, 105, 110, 0, 0xffff]);
    unsafe { notice.store(NoticeSource::Results, &Reply::Tip(c"Window".to_owned())) };
    assert_eq!(text[..5], [0, 105, 110, 0, 0xffff]);
}

#[test]
fn notices_are_read_and_answered_only_for_the_panels_own_controls() {
    let dispatch = ();
    let address = std::ptr::without_provenance_mut::<c_void>;
    let panel = Browser::default();
    panel.tree.set(address(0x40));
    panel.child_list.set(address(0x48));
    assert_eq!(panel.notice_source(null_mut()), None);
    assert_eq!(panel.notice_source(address(0x44)), None);
    assert_eq!(panel.notice_source(address(0x40)), Some(NoticeSource::Tree));
    assert_eq!(
        panel.notice_source(address(0x48)),
        Some(NoticeSource::Palette)
    );

    let record = |from| tagTVDISPINFOW {
        hdr: tagNMHDR {
            hwndFrom: from,
            idFrom: 0,
            code: -452i32 as u32,
        },
        item: tagTVITEMW {
            mask: 2,
            iImage: -1,
            lParam: 55,
            ..Default::default()
        },
    };
    // A record from any other window is never interpreted.
    let mut foreign = record(address(0x44));
    // SAFETY: the record is a live local.
    let notice = unsafe { Notice::borrow(&dispatch, &raw mut foreign as i64) }.unwrap();
    assert_eq!(notice.read(&panel), PanelNotice::Foreign);
    notice.answer(&panel, &Reply::Image(4));
    assert_eq!(foreign.item.iImage, -1);

    // The tree's own record is read, but an answer is stored only while
    // the tree is still a child of the registered host.
    let mut own = record(address(0x40));
    // SAFETY: the record is a live local of the type a tree sends.
    let notice = unsafe { Notice::borrow(&dispatch, &raw mut own as i64) }.unwrap();
    assert_eq!(
        notice.read(&panel),
        PanelNotice::Tree(TreeNotice::Image(55))
    );
    assert!(!panel.attached());
    notice.answer(&panel, &Reply::Image(4));
    assert_eq!(own.item.iImage, -1);
}

/// Only these window classes and styles are used by browser panels.
/// Keeping style choices with the class prevents accidentally creating
/// a list view that takes ownership of a shared image list.
enum PanelPart {
    Button,
    Check,
    Toggle,
    Radio(bool),
    Swatch,
    Combo,
    Search,
    Details,
    Label,
    Status,
    Title(bool),
    Preview,
    Splitter,
    Slider(bool),
    Tree,
    List(bool),
}
impl PanelPart {
    fn spec(self) -> (&'static [u16], u32) {
        const TAB: u32 = 65536;
        const BORDER: u32 = 8388608;
        const SCROLL: u32 = 2097152;
        match self {
            Self::Button => (wide_str!("BUTTON"), TAB),
            Self::Check => (wide_str!("BUTTON"), 3 | TAB),
            Self::Toggle => (wide_str!("BUTTON"), 2 | 4096 | TAB),
            Self::Radio(first) => (
                wide_str!("BUTTON"),
                4 | 4096 | TAB | if first { 131072 } else { 0 },
            ),
            Self::Swatch => (wide_str!("BUTTON"), 11 | TAB),
            Self::Combo => (wide_str!("COMBOBOX"), 3 | SCROLL | TAB),
            Self::Search => (wide_str!("EDIT"), 128 | BORDER | TAB),
            Self::Details => (wide_str!("EDIT"), 4 | 2048 | 64 | SCROLL),
            Self::Label => (wide_str!("STATIC"), 128 | 16384),
            Self::Status => (wide_str!("STATIC"), 12 | 512 | 128 | 16384),
            Self::Title(ellipsis) => (
                wide_str!("STATIC"),
                12 | 512 | if ellipsis { 16384 } else { 0 },
            ),
            Self::Preview => (wide_str!("STATIC"), 13 | 256 | BORDER),
            Self::Splitter => (wide_str!("STATIC"), 256),
            Self::Slider(walk) => (
                wide_str!("msctls_trackbar32"),
                TAB | if walk { 0 } else { 16 },
            ),
            Self::Tree => (
                wide_str!("SysTreeView32"),
                1 | 4 | 2 | 32 | 2048 | BORDER | TAB,
            ),
            Self::List(tiles) => (
                wide_str!("SysListView32"),
                BORDER | TAB | 256 | 64 | 4 | 8 | 16384 | u32::from(!tiles),
            ),
        }
    }
}

#[derive(Clone, Copy)]
struct PanelChild {
    id: i32,
    window: *mut c_void,
}

/// A registration is provisional until all required controls are ready.
/// On failure, first make callbacks inert, then close the partial window.
/// The Rc keeps application-owned images live until destruction finishes.
struct PanelBuilder {
    owner: Rc<Panel>,
    host: *mut c_void,
    finished: bool,
}
impl Drop for PanelBuilder {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        let b = &self.owner.state;
        unregister_panel(b.index, b.ticket);
        if !self.host.is_null() && b.host.get() == self.host {
            b.host.set(null_mut());
            // SAFETY: the editor owns this provisional host. Destruction
            // through another callback would already have cleared its cell.
            unsafe { DestroyWindow(self.host) };
        }
    }
}
impl PanelBuilder {
    /// # Safety
    /// The caller provides the editor's live main window as parent.
    unsafe fn begin(index: i32, parent: *mut c_void) -> Option<Self> {
        if !on_editor_thread() || parent.is_null() {
            return None;
        }
        let owner = register_panel(index)?;
        let mut setup = Self {
            owner,
            host: null_mut(),
            finished: false,
        };
        let b = &setup.owner.state;
        {
            // SAFETY: no callbacks until these settings have been copied.
            let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) }
                .field(c"panelDisplay")
                .field(panel_key(index));
            b.show_preview
                .set(has_preview(index) && prefs.option(c"preview", true));
            b.show_details.set(prefs.option(c"details", true));
            b.deep.set(prefs.option(c"subfolders", true));
        }
        // SAFETY: the host is created on the owner's thread with no
        // retained Rust data. The subclass receives only a numeric ticket.
        let host = unsafe {
            CreateWindowExW(
                65536,
                wide_ptr!("STATIC"),
                wide_ptr!(""),
                1073741824 | 67108864 | 33554432 | 256,
                0,
                0,
                1,
                1,
                parent,
                null_mut(),
                app().instance.get(),
                null_mut(),
            )
        };
        setup.host = host;
        b.host.set(host);
        if !setup.live() || unsafe { SetWindowSubclass(host, browser_proc, 1, b.ticket) } == 0 {
            return None;
        }
        Some(setup)
    }

    fn live(&self) -> bool {
        self.host == self.owner.state.host.get() && self.owner.state.attached()
    }
    fn current(&self, child: PanelChild) -> bool {
        self.live()
            && !child.window.is_null()
            && unsafe { GetDlgItem(self.host, child.id) } == child.window
    }
    fn add(&self, id: i32, kind: PanelPart, text: &'static [u16]) -> Option<PanelChild> {
        if !self.live() || id <= 0 || text.last() != Some(&0) {
            return None;
        }
        let (class, style) = kind.spec();
        // SAFETY: class and title are terminated static strings. Windows
        // owns the child and destroys it along with this panel's host.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr().cast_mut(),
                text.as_ptr().cast_mut(),
                1073741824 | 67108864 | style,
                0,
                0,
                1,
                1,
                self.host,
                id as usize as *mut c_void,
                app().instance.get(),
                null_mut(),
            )
        };
        let child = PanelChild { id, window };
        if !self.current(child) {
            return None;
        }
        // SAFETY: the editor owns the font for all child windows.
        unsafe { SendMessageW(window, 48, app().font.get() as u64, 0) };
        self.current(child).then_some(child)
    }
    fn part(&self, id: i32, kind: PanelPart, text: &'static [u16]) -> Option<*mut c_void> {
        Some(self.add(id, kind, text)?.window)
    }
    fn blank(&self, id: i32, kind: PanelPart) -> Option<*mut c_void> {
        self.part(id, kind, wide_str!(""))
    }
    fn button(&self, id: i32, label: &'static [u16]) -> Option<*mut c_void> {
        self.part(id, PanelPart::Button, label)
    }
    fn watch(&self, child: PanelChild) -> Option<()> {
        let (callback, slot): (SubclassProc, u64) = match child.id {
            B_PREVIEW => (preview_proc, 1),
            B_RESULTS => (results_proc, 1),
            B_SPLIT0 | B_SPLIT1 => (catalog_sash, (child.id - B_SPLIT0) as u64),
            _ => return None,
        };
        if !self.current(child) {
            return None;
        }
        // SAFETY: the callback checks this registration before use.
        (unsafe { SetWindowSubclass(child.window, callback, slot, self.owner.ticket) } != 0)
            .then_some(())
    }
    fn edit(&self, id: i32, limit: u64) -> Option<*mut c_void> {
        let control = self.add(id, PanelPart::Search, wide_str!(""))?;
        // SAFETY: EM_SETLIMITTEXT consumes a character count.
        unsafe { SendMessageW(control.window, 197, limit, 0) };
        self.current(control).then_some(control.window)
    }

    fn hints(&self, entries: &[(*mut c_void, &'static [u16])]) -> Option<()> {
        if !self.live() {
            return None;
        }
        // SAFETY: the panel owns this optional tooltip popup. Windows
        // closes it with the panel. Text pointers live for the process.
        let tips = unsafe {
            CreateWindowExW(
                0,
                wide_ptr!("tooltips_class32"),
                null_mut(),
                0x80000000 | 1 | 2,
                i32::MIN,
                i32::MIN,
                i32::MIN,
                i32::MIN,
                self.host,
                null_mut(),
                app().instance.get(),
                null_mut(),
            )
        };
        if tips.is_null() {
            return self.live().then_some(());
        }
        for &(handle, label) in entries {
            if !self.live()
                || label.last() != Some(&0)
                || unsafe { IsChild(self.host, handle) } == 0
            {
                return None;
            }
            unsafe { control_tip(tips, self.host, handle, label.as_ptr().cast_mut()) };
        }
        self.live().then_some(())
    }

    fn list(&self, id: i32, title: &'static [u16], tiles: bool) -> Option<PanelChild> {
        let list = self.add(id, PanelPart::List(tiles), title)?;
        if id == B_RESULTS {
            self.watch(list)?;
        }
        // SAFETY: set only the original list-view style flags.
        unsafe { SendMessageW(list.window, 4096 + 54, 0, 65536 | 32 | 16384 | 1024) };
        self.current(list).then_some(list)
    }

    fn column(&self, list: PanelChild, i: u64, title: &'static [u16], width: i32) -> Option<()> {
        if !self.current(list)
            || title.last() != Some(&0)
            || !matches!(list.id, B_RESULTS | B_CHILD_LIST)
        {
            return None;
        }
        let mut col = tagLVCOLUMNW {
            mask: 4 | 2,
            cx: width,
            pszText: title.as_ptr().cast_mut(),
            ..Default::default()
        };
        // SAFETY: the list reads the complete local record and copies
        // the static title before returning.
        let n = unsafe { SendMessageW(list.window, 4096 + 97, i, &raw mut col as i64) };
        (n >= 0 && self.current(list)).then_some(())
    }
    fn palette(&self) -> Option<()> {
        let list = self.list(B_CHILD_LIST, wide_str!("Child Tool Palette"), true)?;
        self.owner.state.child_list.set(list.window);
        self.column(list, 0, wide_str!("Tool"), 195)
    }

    fn strip(&self) -> Option<()> {
        use PanelPart::*;
        let mut f = FinishStrip::default();
        f.active = self.blank(B_ACTIVE, Status)?;
        f.paint = self.button(B_PAINT, wide_str!("Paint"))?;
        f.pick = self.button(B_PICK, wide_str!("Pick"))?;
        f.edit = self.button(B_COPY, wide_str!("Copy..."))?;
        f.restore = self.button(B_DEFAULT, wide_str!("Default"))?;
        let scope = self.add(B_SCOPE, Combo, wide_str!(""))?;
        f.scope = scope.window;
        let scopes: [&[u16]; 5] = [
            wide_str!("Component"),
            wide_str!("Object"),
            wide_str!("Room"),
            wide_str!("Floor"),
            wide_str!("Plan"),
        ];
        for label in scopes {
            // SAFETY: the drop list copies the terminated static string.
            let index = unsafe { SendMessageW(f.scope, 323, 0, label.as_ptr() as i64) };
            if index < 0 || !self.current(scope) {
                return None;
            }
        }
        f.only = self.part(B_ONLY, Check, wide_str!("In plan"))?;
        f.match_ = self.part(B_MATCH, Check, wide_str!("Match only"))?;
        f.blend = self.part(B_BLEND, Check, wide_str!("Blend"))?;
        for (i, slot) in f.recent.iter_mut().enumerate() {
            *slot = self.blank(B_RECENT + i as i32, Swatch)?;
        }
        f.make = self.button(B_NEW, wide_str!("New..."))?;
        f.load = self.button(B_IMPORT, wide_str!("Import..."))?;
        f.plan0 = self.button(B_PLAN, wide_str!("Plan..."))?;
        self.owner.state.strip.set(Rc::new(f)).ok()
    }

    fn catalog(&self, mut c: CatalogPane) -> Option<()> {
        use PanelPart::*;
        let b = &self.owner.state;
        let list = self.list(B_RESULTS, wide_str!(""), c.tiles.get())?;
        c.list = list.window;
        let headings: [(&[u16], i32); 2] = [(wide_str!("Name"), 200), (wide_str!("Size"), 0)];
        for (i, (title, width)) in headings.into_iter().enumerate() {
            self.column(list, i as u64, title, width)?;
            let sash = self.add(B_SPLIT0 + i as i32, Splitter, wide_str!(""))?;
            self.watch(sash)?;
            c.split[i] = sash.window;
        }
        c.previous = self.button(B_PREVIOUS, wide_str!("←"))?;
        c.forward = self.button(B_FORWARD, wide_str!("→"))?;
        c.starred = self.part(B_STARRED, Toggle, wide_str!("☆"))?;
        c.mode = self.button(B_MODE, wide_str!("List"))?;
        c.subfolders = self.part(B_SUBFOLDERS, Toggle, wide_str!("Subfolders"))?;
        c.plants = self.button(B_PLANTS, wide_str!("Plants"))?;
        c.parameter = self.button(B_PARAMETER, wide_str!(""))?;
        c.terms = self.button(B_TERMS, wide_str!("Filters"))?;
        c.folders_title = self.part(B_FOLDERS_TITLE, Title(false), wide_str!("Folders"))?;
        c.results_title = self.part(B_RESULTS_TITLE, Title(true), wide_str!("Filter Results"))?;
        self.hints(&[
            (c.previous, wide_str!("Back")),
            (c.forward, wide_str!("Forward")),
            (
                b.home.get(),
                wide_str!("Show all folders and clear filters"),
            ),
            (c.starred, wide_str!("Show favorites only")),
            (
                b.favorite.get(),
                wide_str!("Add or remove the selected favorite"),
            ),
            (c.terms, wide_str!("Remove search filters")),
            (c.subfolders, wide_str!("Search subfolders")),
            (c.plants, wide_str!("Plant Chooser")),
            (b.more.get(), wide_str!("Library Browser settings")),
        ])?;
        b.catalog.set(Rc::new(c)).ok()
    }

    fn walkthrough(&self) -> Option<()> {
        const KEYS: [(&[u16], &[u16]); 10] = [
            (wide_str!("|<"), wide_str!("Previous key frame")),
            (wide_str!("<"), wide_str!("Previous frame")),
            (wide_str!(">"), wide_str!("Next frame")),
            (wide_str!(">|"), wide_str!("Next key frame")),
            (wide_str!("|▶"), wide_str!("Play from the beginning")),
            (wide_str!("Play"), wide_str!("Play or pause the preview")),
            (
                wide_str!("Define..."),
                wide_str!("Walkthrough Path Specification"),
            ),
            (
                wide_str!("Camera"),
                wide_str!("Create Camera View from this frame"),
            ),
            (
                wide_str!("Record..."),
                wide_str!("Record a walkthrough along this path"),
            ),
            (
                wide_str!("Edit key..."),
                wide_str!("Edit or clear this key frame"),
            ),
        ];
        let mut hints = Vec::with_capacity(KEYS.len());
        for (i, (label, hint)) in KEYS.into_iter().enumerate() {
            hints.push((self.button(B_PREV_KEY + i as i32, label)?, hint));
        }
        self.hints(&hints)?;
        self.owner
            .state
            .key_list
            .set(self.blank(B_KEY_LIST, PanelPart::Combo)?);
        Some(())
    }

    fn common(&self) -> Option<()> {
        use PanelPart::*;
        let b = &self.owner.state;
        let p = b.index;
        b.search.set(self.edit(B_SEARCH, 511)?);
        let cue: &[u16] = if asset_panel(p) {
            wide_str!("Search items or path:")
        } else {
            wide_str!("Search")
        };
        // SAFETY: EM_SETCUEBANNER reads the terminated static cue.
        unsafe { SendMessageW(b.search.get(), 5376 + 1, 1, cue.as_ptr() as i64) };
        b.more.set(self.button(B_MORE, wide_str!("..."))?);
        if p == P_HISTORY {
            b.home.set(self.button(B_HOME, wide_str!("Undo"))?);
            b.favorite.set(self.button(B_FAV, wide_str!("Redo"))?);
        } else if asset_panel(p) {
            b.home.set(self.button(B_HOME, wide_str!("↑"))?);
            b.favorite.set(self.button(B_FAV, wide_str!("☆"))?);
        }
        b.tree.set(self.blank(B_TREE, Tree)?);
        if has_preview(p) {
            let preview = self.add(B_PREVIEW, Preview, wide_str!(""))?;
            b.preview.set(preview.window);
            self.watch(preview)?;
        }
        if doc_panel(p) {
            let slider = self.add(B_SLIDER, Slider(p == P_WALK), wide_str!(""))?;
            b.slider.set(slider.window);
            // SAFETY: TBM_SETRANGE receives the range 0 to 1000 by value.
            unsafe { SendMessageW(slider.window, 1024 + 6, 1, 1000 << 16) };
            if !self.current(slider) {
                return None;
            }
        }
        if p == P_WALK {
            self.walkthrough()?;
        }
        b.info.set(self.blank(
            B_INFO,
            if p == P_BROWSER || doc_panel(p) {
                Details
            } else {
                Label
            },
        )?);
        b.status.set(self.blank(B_STATUS, Status)?);
        b.use_.set(self.button(B_USE, wide_str!("Open"))?);
        match p {
            P_ESTIMATE => {
                self.part(B_PLAN_TOTAL, Radio(true), wide_str!("All floors"))?;
                self.part(B_FLOOR_TOTAL, Radio(false), wide_str!("This floor"))?;
            }
            P_PROPERTIES => {
                b.value.set(self.edit(B_VALUE, 1023)?);
                b.option.set(self.blank(B_OPTION, Combo)?);
            }
            P_MATERIALS => self.strip()?,
            P_PALETTE => self.palette()?,
            _ => {}
        }
        self.live().then_some(())
    }

    /// # Safety
    /// The editor has initialized preferences, resources and the document.
    unsafe fn finish(mut self) -> Option<()> {
        self.common()?;
        let b = &self.owner.state;
        match b.index {
            P_MATERIALS => unsafe { update_strip(b, true) },
            P_BROWSER => {
                // SAFETY: copy all settings before creating native controls.
                let pane = unsafe {
                    edit_catalog_settings(|settings| catalog_settings(b, settings.view()))
                };
                self.catalog(pane)?;
            }
            P_LAYERS => {
                let grid = unsafe { create_layer_panel(self.host) };
                if grid.is_null() {
                    return None;
                }
                b.layer_grid.set(grid);
            }
            _ => {}
        }
        if !self.live() {
            return None;
        }
        unsafe { browser_scale(b) };
        if !self.live() {
            return None;
        }
        unsafe { theme_apply(self.host) };
        if !self.live() {
            return None;
        }
        b.filling.set(false);
        self.owner.opening.set(false);
        self.finished = true;
        unsafe { self.owner.place() };
        Some(())
    }
}

/// # Safety
/// The live editor parent owns all child windows. The document and
/// preferences must be ready before opening the first panel.
#[no_mangle]
pub unsafe extern "C" fn browser_init(index: i32, parent: *mut c_void) {
    if let Some(setup) = unsafe { PanelBuilder::begin(index, parent) } {
        unsafe { setup.finish() };
    }
}

#[test]
fn browser_list_styles_keep_shared_icons_in_both_layouts() {
    for tiles in [true, false] {
        let (class, style) = PanelPart::List(tiles).spec();
        assert_eq!(class, wide_str!("SysListView32"));
        assert_eq!(style & 64, 64);
        assert_eq!(style & 3, u32::from(!tiles));
    }
    assert_eq!(PanelPart::Slider(true).spec().1, 65536);
    assert_eq!(PanelPart::Slider(false).spec().1, 65536 | 16);
}

#[no_mangle]
pub unsafe extern "C" fn browser_control(index: i32, id0: i32) -> *mut c_void {
    if !on_editor_thread() {
        return null_mut();
    }
    let Some(owner) = panel(index) else {
        return null_mut();
    };
    let b = &owner.state;
    if id0 != 0 {
        // SAFETY: resolving a child number passes no addresses.
        unsafe { GetDlgItem(b.host.get(), id0) }
    } else {
        b.host.get()
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
struct PanelPlacement {
    bounds: [i32; 4],
    visible: bool,
    dpi: i32,
}

impl Panel {
    /// Queue nested size changes until the two image lists have finished
    /// switching. A callback may also close this panel or reopen its slot.
    unsafe fn place(&self) {
        if self.positioning.get() || self.opening.get() {
            return;
        }
        let _busy = TemporaryCell::new(&self.positioning, true);
        let b = &self.state;
        let mut previous = None;
        while let Some(position) = self.pending_position.take() {
            if !b.attached() {
                return;
            }
            if previous == Some(position) {
                break;
            }
            previous = Some(position);
            let host = b.host.get();
            b.visible.set(position.visible);
            let rescale = position.visible && b.dpi.get() != ui_dpi();
            if rescale {
                unsafe { browser_scale(b) };
            }
            if !b.attached() {
                return;
            }
            if position.visible {
                let [x, y, right, bottom] = position.bounds;
                let w = right.saturating_sub(x).max(1);
                let h = bottom.saturating_sub(y).max(1);
                unsafe { MoveWindow(host, x, y, w, h, 1) };
                if !b.attached() {
                    return;
                }
            }
            unsafe { ShowWindow(host, if position.visible { 8 } else { 0 }) };
            if !b.attached() {
                return;
            }
            if rescale {
                unsafe { size_browser(b) };
            }
            if !position.visible {
                unsafe { free_preview(b) };
            }
        }
    }
}

/// # Safety
/// Layout operations run synchronously on the owning editor thread.
#[no_mangle]
pub unsafe extern "C" fn browser_position(index: i32, r: tagRECT, show: bool) {
    if !on_editor_thread() {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    owner.pending_position.set(Some(PanelPlacement {
        bounds: [r.left, r.top, r.right, r.bottom],
        visible: show,
        dpi: ui_dpi(),
    }));
    unsafe { owner.place() };
}

#[no_mangle]
pub unsafe extern "C" fn browser_refresh(index: i32, model: bool) {
    if !on_editor_thread() {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = &owner.state;
    if !b.visible.get() || b.host.get().is_null() || (b.filling.get() as i32) != 0 {
        return;
    }
    let rev: u64 = app().current_revision().unwrap_or(0);
    let view: i32 = view_active();
    let mut changed0: bool =
        b.revision.get() != rev || b.level.get() != app().level.get() || b.view.get() != view;
    if index == P_PROJECT || index == P_CAMERAS {
        let stamp = wide_content(&app().path.get())
            .iter()
            .fold(0u32, |hash, &unit| {
                hash.wrapping_mul(31).wrapping_add(u32::from(unit))
            });
        let page = open_page();
        let n = view_count();
        changed0 |=
            b.open_views.get() != n || b.open_page.get() != page || b.file_stamp.get() != stamp;
        b.open_views.set(n);
        b.open_page.set(page);
        b.file_stamp.set(stamp);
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
            || fixed_cstr(&b.active_item.get()) != active
            || stamp != b.selection_stamp.get();
        b.active_item.set(fixed_text(active));
        b.selection_stamp.set(stamp);
        changed
    } else {
        false
    };
    let mut tools: bool =
        app().tool.get() != b.tool.get() || app().variant.get() != b.variant.get();
    if index == P_PROPERTIES {
        let stamp = PropertyTool::capture().stamp;
        tools |= stamp != b.tool_stamp.get();
        b.tool_stamp.set(stamp);
    }
    b.revision.set(rev);
    b.level.set(app().level.get());
    b.view.set(view);
    b.tool.set(app().tool.get());
    b.variant.set(app().variant.get());
    // SAFETY: only the comparison leaves the palette read.
    let same_palette = || {
        owner
            .palette
            .rows
            .borrow()
            .as_ref()
            .is_some_and(|rows| unsafe {
                read_palette(|p| p.style(p.current(PaletteContext::current())) == rows.style)
            })
    };
    if !b.child_list.get().is_null()
        && b.query.get()[0] == 0
        && !model
        && b.rows.is_some()
        && !changed0
        && !tools
        && same_palette()
    {
        unsafe { palette_update(b) };
        return;
    }
    if let Some(f) = b.strip.get().cloned() {
        if model {
            if let Some(icons) = f.icons.borrow().clone() {
                icons.clear();
            }
            f.uses.take();
        }
        unsafe { update_strip(b, model || changed0 || tools) };
        if f.used.get() && (model || changed0) {
            unsafe { populate(b) };
            return;
        }
        if model {
            b.repaint(B_TREE);
        }
    }
    if !model
        && !changed0
        && !selection
        && !(tools && (index == P_PALETTE || index == P_PROPERTIES || index == P_BROWSER))
    {
        return;
    }
    // SAFETY: the preference is read before the layer table is refreshed.
    let layer_table = !b.layer_grid.get().is_null()
        && !unsafe { flag(app().prefs.get(), c"layersTree".as_ptr().cast_mut()) };
    if layer_table {
        // SAFETY: the table is this panel's own live control.
        unsafe { refresh_layer_panel(b.layer_grid.get()) };
        return;
    }
    if asset_panel(index)
        && b.rows.is_some()
        && unsafe { catalog_stamp(b) } == b.catalog_stamp.get()
    {
        if selection || changed0 || model {
            unsafe { preview_selection(b) };
        } else if b.catalog.get().is_some() && tools {
            let count = ResultList::of(b).map_or(0, |list| list.count());
            unsafe { catalog_buttons(b, count) };
        }
        return;
    }
    unsafe { populate(b) };
}

/// A browser can be asked to reveal another row while its search box or
/// tree is notifying the parent. Coalesce recursion to an existing path.
/// Only the newest distinct request may finish choosing a row.
#[derive(Default)]
struct RevealState {
    generation: Cell<u64>,
    active: RefCell<Vec<CString>>,
}

struct BrowserReveal {
    owner: Rc<Panel>,
    generation: u64,
}

impl BrowserReveal {
    fn begin(owner: Rc<Panel>, key: &CStr) -> Option<Self> {
        {
            let mut active = owner.reveal.active.borrow_mut();
            if active.iter().any(|path| path.as_c_str() == key) {
                return None;
            }
            active.push(key.to_owned());
        }
        let generation = owner.reveal.generation.get().wrapping_add(1);
        owner.reveal.generation.set(generation);
        Some(Self { owner, generation })
    }
    fn current(&self) -> bool {
        self.generation == self.owner.reveal.generation.get()
            && registered_panel(self.owner.ticket)
                .is_some_and(|active| Rc::ptr_eq(&active, &self.owner))
    }
}

impl Drop for BrowserReveal {
    fn drop(&mut self) {
        self.owner.reveal.active.borrow_mut().pop();
    }
}

/// # Safety
/// Use the registered panel on the desktop thread. The path must belong
/// to the caller, not to a row that can be replaced during notification.
pub(crate) unsafe fn reveal_in_browser(index: i32, key: &CStr) {
    if !on_editor_thread() {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = &owner.state;
    let host = b.host.get();
    if host.is_null() {
        return;
    }
    let path = fixed_text::<1024>(key);
    let Some(request) = BrowserReveal::begin(Rc::clone(&owner), fixed_cstr(&path)) else {
        return;
    };
    // Replacing the search text may synchronously select a different
    // folder, rebuild the entire tree or close this instance.
    unsafe {
        b.filling.set(true);
        KillTimer(host, 1);
        SetWindowTextW(b.search.get(), wide_ptr!(""));
    }
    if !request.current() {
        return;
    }
    let pane = {
        b.favorites.set(false);
        if index == P_WALK {
            b.show_preview.set(true);
        }
        if asset_panel(index) {
            b.filter_path.set(path);
        }
        let pane = b.catalog.get().cloned();
        b.selected
            .set(if pane.is_some() { [0; 1024] } else { path });
        b.filling.set(false);
        pane
    };
    if let Some(c) = pane {
        c.navigation.borrow_mut().terms.clear();
        c.forced.set(path[0] != 0);
        c.results.set(true);
        let empty = c.items.borrow().is_none();
        if empty {
            unsafe { populate(b) }
        } else {
            unsafe { catalog_navigate(b) }
        }
        if request.current() {
            unsafe { catalog_save_expansion(b) };
        }
        return;
    }
    unsafe { populate(b) };
    if !request.current() || path[0] == 0 {
        return;
    }
    let Some(tree) = PanelTree::capture(b) else {
        return;
    };
    let (window, item) = {
        let table = b.snapshot();
        let row = table.view().find_id(fixed_cstr(&path));
        (b.tree.get(), b.row_handle(row))
    };
    if !item.is_null() && !window.is_null() {
        unsafe { SendMessageW(window, 4352 + 2, 2, item as i64) };
        if request.current() && tree.current() {
            unsafe { SendMessageW(window, 4352 + 20, 0, item as i64) };
        }
    }
}

/// # Safety
/// A non-null path must be terminated and readable through the initial
/// copy. The editor owns its browser windows on this thread.
#[no_mangle]
pub unsafe extern "C" fn browser_reveal(index: i32, key: *mut i8) {
    if !on_editor_thread() || !(0..PANEL_COUNT).contains(&index) {
        return;
    }
    let path = if key.is_null() {
        [0; 1024]
    } else {
        fixed_text(unsafe { CStr::from_ptr(key) })
    };
    unsafe { reveal_in_browser(index, fixed_cstr(&path)) };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BrowserFocus {
    Search,
    Tree,
    Item,
    PropertyText,
    PropertyChoice,
    Palette,
    Details,
    Button,
}
#[derive(Clone, Copy)]
struct BrowserKey {
    code: u64,
    focus: BrowserFocus,
    ctrl: bool,
    shift: bool,
    repeat: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BrowserAction {
    Native,
    Palette,
    Escape,
    Search,
    Tab,
    Refresh,
    Find,
    Save,
    Open,
    Project(i32),
    AllText,
}

impl BrowserKey {
    fn action(self, index: i32) -> BrowserAction {
        use BrowserAction::*;
        match self.code {
            13 | 32 if self.focus == BrowserFocus::Palette => Palette,
            27 => Escape,
            13 if self.focus == BrowserFocus::Search => Search,
            9 if !self.ctrl => Tab,
            116 => Refresh,
            70 if self.ctrl => Find,
            83 if self.ctrl => Save,
            13 if self.focus == BrowserFocus::Tree => Open,
            113 | 46
                if self.focus == BrowserFocus::Tree
                    && !self.ctrl
                    && !self.shift
                    && matches!(index, P_PROJECT | P_CAMERAS) =>
            {
                Project(if self.code == 113 {
                    PB_RENAME
                } else {
                    PB_DELETE
                })
            }
            65 if self.ctrl && self.focus == BrowserFocus::Search => AllText,
            _ => Native,
        }
    }
}

struct BrowserInput<'a> {
    browser: &'a Browser,
    host: *mut c_void,
    event: tagMSG,
    key: BrowserKey,
}

impl Browser {
    fn control(&self, window: *mut c_void) -> BrowserFocus {
        if window == self.search.get() {
            BrowserFocus::Search
        } else if window == self.tree.get() {
            BrowserFocus::Tree
        } else if !self.value.get().is_null() && window == self.value.get() {
            BrowserFocus::PropertyText
        } else if !self.value.get().is_null() && window == self.option.get() {
            BrowserFocus::PropertyChoice
        } else if window == self.child_list.get() {
            BrowserFocus::Palette
        } else if window == self.catalog_list() {
            BrowserFocus::Item
        } else if window == self.info.get() {
            BrowserFocus::Details
        } else {
            BrowserFocus::Button
        }
    }
}

impl BrowserInput<'_> {
    fn current(&self) -> bool {
        let b = self.browser;
        b.visible.get() && self.host==b.host.get() && browser_owner(b).is_some() &&
            b.control(self.event.hwnd)==self.key.focus &&
            // SAFETY: IsChild only compares window handles. The original
            // panel registration must still be on this thread.
            unsafe{IsChild(self.host,self.event.hwnd)}!=0
    }

    /// # Safety
    /// The input comes from this thread's message loop. Deliver it only
    /// while the panel and the child that received it still match.
    unsafe fn forward(&self) {
        let mut event = self.event;
        if self.current() {
            unsafe { TranslateMessage(&raw mut event) };
        }
        if self.current() {
            unsafe { DispatchMessageW(&raw mut event) };
        }
    }

    /// # Safety
    /// The property controls follow the editor's edit and combo protocols.
    unsafe fn property(&self) -> bool {
        let b = self.browser;
        if !matches!(
            self.key.focus,
            BrowserFocus::PropertyText | BrowserFocus::PropertyChoice
        ) {
            return false;
        }
        if self.key.focus == BrowserFocus::PropertyChoice {
            let open = unsafe { SendMessageW(self.event.hwnd, 343, 0, 0) } != 0;
            if !self.current() {
                return true;
            }
            if open {
                unsafe { self.forward() };
                return true;
            }
        }
        match self.key.code {
            27 => {
                if let Some(ui) = PropertyControls::capture(b, true) {
                    let row = current_row(b);
                    if let Some(field) = ui.snapshot(row.view()) {
                        let format = PropertyFormat::read(unsafe { PlanRef::from_raw(plan()) });
                        if self.current() {
                            unsafe { ui.restore(field.view(), format) };
                        }
                    }
                }
            }
            13 => unsafe { property_apply(b) },
            65 if self.key.ctrl && self.key.focus == BrowserFocus::PropertyText => {
                unsafe { SendMessageW(self.event.hwnd, 177, 0, -1) };
            }
            _ => return false,
        }
        true
    }

    /// # Safety
    /// The control handles identify this registered browser's catalog.
    /// List notifications may synchronously replace its result set.
    unsafe fn catalog(&self) -> bool {
        let b = self.browser;
        let Some(c) = b.catalog.get() else {
            return false;
        };
        let generation = c.generation.get();
        let current = || self.current() && generation == c.generation.get();
        let key = self.key;
        match (key.focus, key.code) {
            (BrowserFocus::Search, 13) => {
                if key.shift {
                    unsafe {
                        SetFocus(if c.results.get() {
                            c.list
                        } else {
                            b.tree.get()
                        })
                    };
                } else {
                    unsafe { catalog_commit(b) };
                }
            }
            (BrowserFocus::Search, 8) => {
                let length = unsafe { GetWindowTextLengthW(self.event.hwnd) };
                if !current() {
                    return true;
                }
                if length != 0 || c.term_count() == 0 {
                    return false;
                }
                unsafe { catalog_pop(b, c.term_count() - 1) };
            }
            (BrowserFocus::Search, 40) if c.results.get() => {
                let Some(list) = ResultList::of(b) else {
                    return !current();
                };
                let count = list.count();
                if !current() {
                    return true;
                }
                if count <= 0 {
                    return false;
                }
                // SAFETY: the list was just found to be this panel's child.
                unsafe { SetFocus(c.list) };
                if !current() {
                    return true;
                }
                // Each request checks again that the list is still there.
                if list.live() && list.selected().is_none() && current() {
                    list.set_state(Some(0), 3, 3);
                }
            }
            (BrowserFocus::Item, 13) => {
                let row = current_row(b);
                if current() && row.view().num(c"type") == f64::from(NODE_ASSET) {
                    unsafe { activate(b, &row) };
                }
            }
            (BrowserFocus::Item, 68) if key.ctrl => {
                let row = current_row(b);
                if current() {
                    unsafe { favorite(b, &row) };
                }
            }
            (BrowserFocus::Item, 8) => unsafe { catalog_go(b, -1) },
            (_, 219 | 221) if key.ctrl => unsafe {
                catalog_go(b, if key.code == 219 { -1 } else { 1 })
            },
            (focus, 13) if !matches!(focus, BrowserFocus::Tree | BrowserFocus::Details) => {
                unsafe { SendMessageW(self.event.hwnd, 245, 0, 0) };
            }
            _ => return false,
        }
        true
    }

    /// # Safety
    /// The input targets the active search edit. EM_REPLACESEL takes a
    /// terminated string which remains live until the message returns.
    unsafe fn search(&self) {
        let b = self.browser;
        let edit = self.event.hwnd;
        unsafe { KillTimer(self.host, 1) };
        let length = unsafe { GetWindowTextLengthW(edit) };
        if !self.current() {
            return;
        }
        if asset_panel(b.index) && length < 509 && !self.key.shift {
            unsafe { SendMessageW(edit, 177, u64::MAX, -1) };
            if !self.current() {
                return;
            }
            unsafe { SendMessageW(edit, 194, 1, wide_ptr!("; ") as i64) };
        } else {
            let list = b.child_list.get();
            unsafe {
                SetFocus(if !list.is_null() && length == 0 {
                    list
                } else {
                    b.tree.get()
                })
            };
        }
        if self.current() {
            unsafe { populate(b) };
        }
    }

    /// # Safety
    /// Handle a copied keydown for the active registered browser. Later
    /// operations cannot assume focus or the panel survived an earlier one.
    unsafe fn dispatch(&self) {
        let b = self.browser;
        let key = self.key;
        if let Ok(code) = i32::try_from(key.code) {
            if unsafe { view_shortcut(code, key.ctrl, key.shift, GetKeyState(18) < 0) } {
                return;
            }
        }
        if !self.current() || unsafe { self.property() } || !self.current() {
            return;
        }
        let grid = b.layer_grid.get();
        if !grid.is_null() && unsafe { route_layer_key(grid, self.event) } {
            return;
        }
        if !self.current() {
            return;
        }
        if b.index == P_HISTORY && key.focus == BrowserFocus::Tree && matches!(key.code, 38 | 40) {
            unsafe { dispatch_browser(if key.code == 38 { UNDO } else { REDO }) };
            return;
        }
        if unsafe { self.catalog() } || !self.current() {
            return;
        }
        let window = self.event.hwnd;
        match key.action(b.index) {
            BrowserAction::Native => unsafe { self.forward() },
            BrowserAction::Palette => {
                if !key.repeat {
                    if let Some(list) = PaletteList::capture(b) {
                        unsafe { list.activate(None, key.ctrl || key.shift) };
                    }
                }
            }
            BrowserAction::Escape => {
                let clear = key.focus == BrowserFocus::Search
                    && unsafe { GetWindowTextLengthW(window) } != 0;
                if !self.current() {
                    return;
                }
                if clear {
                    unsafe { SetWindowTextW(window, wide_ptr!("")) };
                } else {
                    let editor = workspace_active();
                    let target = if !editor.is_null() {
                        editor
                    } else if app().view.get() == PLAN_VIEW {
                        app().canvas.get()
                    } else {
                        app().gl.get()
                    };
                    unsafe { SetFocus(target) };
                }
            }
            BrowserAction::Search => unsafe { self.search() },
            BrowserAction::Tab => {
                let next = unsafe { GetNextDlgTabItem(self.host, window, i32::from(key.shift)) };
                if self.current() {
                    unsafe { SetFocus(next) };
                }
            }
            BrowserAction::Refresh => unsafe { populate(b) },
            BrowserAction::Find => {
                let search = b.search.get();
                unsafe { SetFocus(search) };
                if self.current() && search == b.search.get() {
                    unsafe { SendMessageW(search, 177, 0, -1) };
                }
            }
            BrowserAction::Save => unsafe {
                dispatch_browser(if key.shift { SAVE_AS } else { SAVE_PLAN })
            },
            BrowserAction::Open => {
                let row = selected_tree_row(b);
                if self.current() {
                    unsafe { activate(b, &row) };
                }
            }
            BrowserAction::Project(cmd) => {
                let row = current_row(b);
                if self.current() {
                    unsafe { project_action(b, &row, cmd) };
                }
            }
            BrowserAction::AllText => {
                unsafe { SendMessageW(window, 177, 0, -1) };
            }
        }
    }
}

/// # Safety
/// The message comes from the editor's Windows message loop and may
/// be dispatched synchronously. Its original storage is never retained.
pub(crate) unsafe fn route_browser_key(event: tagMSG) -> bool {
    if !on_editor_thread() || event.hwnd.is_null() || event.message != 256 {
        return false;
    }
    for index in 0..PANEL_COUNT {
        let Some(owner) = panel(index) else {
            continue;
        };
        let browser = &owner.state;
        let host = browser.host.get();
        if host.is_null() || !browser.visible.get() || unsafe { IsChild(host, event.hwnd) } == 0 {
            continue;
        }
        let key = BrowserKey {
            code: event.wParam,
            focus: browser.control(event.hwnd),
            ctrl: GetKeyState(17) < 0,
            shift: GetKeyState(16) < 0,
            repeat: event.lParam & (1 << 30) != 0,
        };
        let input = BrowserInput {
            browser,
            host,
            event,
            key,
        };
        unsafe { input.dispatch() };
        return true;
    }
    false
}

/// # Safety
/// Supply a readable native message from the editor thread's queue.
#[no_mangle]
pub unsafe extern "C" fn browser_input(m: *mut tagMSG) -> bool {
    if m.is_null() || !on_editor_thread() {
        return false;
    }
    unsafe { route_browser_key(m.read_unaligned()) }
}

#[no_mangle]
pub unsafe extern "C" fn browser_dispose() {
    if !on_editor_thread() || CLOSING_PANELS.get() {
        return;
    }
    scoped_value(&CLOSING_PANELS, true, || {
        // Remove every callback registration before DestroyWindow can
        // reenter another panel. Outstanding callbacks retain their Rc.
        let panels = PANELS.take();
        for owner in panels.into_iter().flatten() {
            let b = &owner.state;
            b.filling.set(true);
            b.visible.set(false);
            let host = b.host.get();
            if !host.is_null() {
                // SAFETY: the host is this editor's own window, and its
                // registration was removed before it is destroyed.
                unsafe { KillTimer(host, 1) };
                if let Some(route) = owner.route.take() {
                    route.timer.take();
                }
                // SAFETY: as above. Callbacks that are still running keep
                // the panel alive through their own references.
                unsafe { DestroyWindow(host) };
                b.host.set(null_mut());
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
    fn indexed_assets_resolve_by_stable_key_through_the_last_opening() {
        let last = inventory::rows()
            .filter(|r| r.destination() == inventory::Destination::Opening)
            .last().unwrap();
        let plant = inventory::rows().find(|r| r.variety == "Clemson spineless").unwrap();
        let paint = inventory::rows().find(|r| r.kind == "Material").unwrap();
        let styles = (0..154).map(|i| format!(r#"{{"id":"style-{i}"}},"#)).collect::<String>();
        let id = plant.id();
        let material = paint.id();
        let lib = data(format!(
            r#"{{"items":{{"{id}":{{"id":"{id}"}}}},"styles":[{styles}{{"id":"{}"}}],"materials":{{"{material}":{{"id":"{material}"}}}}}}"#,
            last.id()
        ).as_bytes());
        let resolve = |row| AssetUse::for_row(catalogs(lib.view()), inventory_asset(row).unwrap().view(), false);
        assert!(matches!(resolve(plant), Some(AssetUse::Place(0))));
        assert!(matches!(resolve(last), Some(AssetUse::Style(154))));
        assert!(matches!(resolve(paint), Some(AssetUse::Paint(key)) if key.to_bytes() == material.as_bytes()));
        assert!(STYLES + 154 < UNITS_MENU && UNITS_MENU + 5 <= ROOM_TYPES);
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
        let images = CatalogImages::default();
        let request = |row| ThumbnailRequest { generation: 8, row };
        assert!(!images.enqueue(request(-1)));
        assert!(!images.enqueue(request(CATALOG_ROWS as i32)));
        assert!(images.enqueue(request(0)));
        assert!(!images.enqueue(request(0)));
        for i in 1..=CATALOG_ICONS {
            assert!(!images.enqueue(request(i)));
        }
        assert_eq!(images.pending.borrow().len(), CATALOG_ICONS as usize);
        for i in 0..CATALOG_ICONS {
            assert_eq!(images.pop(), Some(request(i)));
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
            large: Rc::new(ControlImages::slots(12, CATALOG_ICONS).unwrap()),
            small: Some(Rc::new(ControlImages::slots(6, CATALOG_ICONS).unwrap())),
            slots: RefCell::default(),
        });
        let weak = Rc::downgrade(&list);
        let state = CatalogImages {
            cache: RefCell::new(Some(list.clone())),
            ..Default::default()
        };
        assert!(list.insert(33, &big, None).is_none());
        assert_eq!(list.slots.borrow().lookup(33), None);
        let index = list.insert(33, &big, Some(&small)).unwrap();
        assert_eq!(list.slots.borrow().lookup(33), Some(index as usize));
        state.cache.take();
        assert!(weak.upgrade().is_some());
        std::mem::drop(list);
        assert!(weak.upgrade().is_none());
        assert!(reduced_thumbnail(&big, -1).is_none());
        assert!(reduced_thumbnail(&big, 113).is_none());
        assert!(ControlImages::slots(0, CATALOG_ICONS).is_none());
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

    fn large_library(objects: usize, materials: usize) -> json::Owned {
        let items: Vec<_> = (0..objects)
            .map(|i| {
                format!(
                    r#"{{"id":"o{i}","name":"Object {i}","category":"Furniture/Set {}"}}"#,
                    i % 40
                )
            })
            .collect();
        let finishes: Vec<_> = (0..materials)
            .map(|i| {
                format!(
                    r#""m{i}":{{"id":"m{i}","name":"Finish {i}","category":"Group {}"}}"#,
                    i % 40
                )
            })
            .collect();
        data(
            format!(
                r#"{{"items":[{}],"materials":{{{}}},"expanded":[],"favorites":["mat:m{}"]}}"#,
                items.join(","),
                finishes.join(","),
                materials - 1
            )
            .as_bytes(),
        )
    }

    #[test]
    fn large_catalogs_count_search_and_select_every_entry() {
        let (objects, materials) = (5600, 3000);
        let total = objects + materials;
        let root = large_library(objects, materials);
        let catalogs = catalogs(root.view());
        let mut rows = catalogs.rows(None);
        assert_eq!(rows.len(), total);
        let options = |panel, saved| TreeOptions {
            panel,
            folder: c"",
            query: false,
            favorites: false,
            saved,
        };
        let tree = CatalogTree::build(
            &mut rows,
            options(P_BROWSER, Some(root.view().field(c"expanded"))),
        );
        for (name, expected) in [
            (c"core", total),
            (c"core/Interiors/Furniture", objects),
            (c"core/Interiors/Furniture/Set 39", objects / 40),
            (c"core/Materials", materials),
            (c"core/Materials/Group 39", materials / 40),
        ] {
            let CatalogNode::Folder(folder) = &tree.nodes[tree.positions[name]].1 else {
                panic!("expected a folder");
            };
            assert_eq!(folder.count, expected, "{name:?}");
        }
        // The docked panels keep their entries in the tree itself.
        let docked = CatalogTree::build(&mut rows, options(P_LIBRARY, None));
        let assets = docked
            .nodes
            .iter()
            .filter(|(_, node)| matches!(node, CatalogNode::Asset(_)));
        assert_eq!(assets.count(), total);

        sort_catalog(&mut rows);
        assert_eq!(rows[0].title.as_c_str(), c"Finish 0");
        assert_eq!(rows[total - 1].title.as_c_str(), c"Object 999");
        let pane = CatalogPane::default();
        let panel = Browser {
            index: P_BROWSER,
            ..Default::default()
        };
        panel.deep.set(true);
        panel.selected.set(fixed_text(c"obj:o999"));
        let results = pane.results_for(&panel, catalogs, &rows);
        assert_eq!(results.len(), total);
        assert!(results[total - 1].selected);
        assert_eq!(results.iter().filter(|r| r.selected).count(), 1);
        panel.query.set(std::array::from_fn(|i| {
            "o5599".encode_utf16().nth(i).unwrap_or(0)
        }));
        let found = pane.results_for(&panel, catalogs, &rows);
        assert_eq!(found.len(), 1);
        panel.query.set([0; 512]);
        panel.favorites.set(true);
        assert_eq!(pane.results_for(&panel, catalogs, &rows).len(), 1);

        pane.items.replace(Some(rows.into()));
        let chosen = pane.snapshot(results[total - 1].tag);
        assert_eq!(chosen.view().id(), c"obj:o999");
        assert_eq!(pane.snapshot(found[0].tag).view().id(), c"obj:o5599");
        // Listing the results must not build records for unseen rows.
        let items = pane.items.borrow();
        let built = items.as_ref().unwrap().iter();
        assert_eq!(built.filter(|row| row.cached.get().is_some()).count(), 2);
        let last = ThumbnailRequest {
            generation: 0,
            row: total as i32 - 1,
        };
        assert!(CatalogImages::default().enqueue(last));
    }

    #[test]
    fn catalog_rows_stop_at_their_own_limit_and_other_panels_keep_theirs() {
        let root = large_library(CATALOG_ROWS, 1);
        let mut rows = catalogs(root.view()).rows(None);
        assert_eq!(rows.len(), CATALOG_ROWS);
        let docked = CatalogTree::build(
            &mut rows,
            TreeOptions {
                panel: P_LIBRARY,
                folder: c"",
                query: false,
                favorites: false,
                saved: None,
            },
        );
        assert_eq!(docked.nodes.len(), CATALOG_ROWS);
        assert!(rows.len() < CATALOG_ROWS);
        for (index, limit) in [(P_HISTORY, PANEL_ROWS), (P_LIBRARY, CATALOG_ROWS)] {
            let panel = Browser {
                index,
                ..Default::default()
            };
            panel.start_rows();
            for _ in 0..limit {
                assert!(panel.append_row(NODE_INFO, c"", c"").is_some());
            }
            assert!(panel.append_row(NODE_INFO, c"", c"").is_none());
        }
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
        assert!(row_tag(0, CATALOG_ROWS).is_none());
        assert_eq!(
            row_index(row_tag(u32::MAX, 0).unwrap(), u32::MAX, 1),
            Some(0)
        );

        let panel = Browser::default();
        panel.start_rows();
        let (_, old) = panel.append_row(NODE_FOLDER, c"old", c"Old").unwrap();
        let table = panel.snapshot();
        let original = RowSnapshot::copy(table.tagged_row(old));
        let (_, more) = panel.append_row(NODE_FOLDER, c"more", c"More").unwrap();
        assert!(table.tagged_row(more).is_null());
        assert_eq!(table.view().count(), 1);
        assert_eq!(panel.snapshot().view().count(), 2);
        panel.start_rows();
        let (_, new) = panel.append_row(NODE_FOLDER, c"new", c"New").unwrap();
        assert!(panel.snapshot().tagged_row(old).is_null());
        assert_eq!(table.tagged_row(old).id(), c"old");
        assert_eq!(panel.snapshot().tagged_row(new).id(), c"new");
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
        let panel = Browser::default();
        let mut prefs = data(br#"{"mode":"list","folder":"user/Materials","panels":{"preview":false,"results":false,"folders":false},"sizes":[0,"18",1023]}"#);
        let c = catalog_settings(&panel, prefs.view());
        assert_eq!(c.size.get(), [1., 1.6, 0.9]);
        assert!(!c.tiles.get() && !c.folders.get() && c.results.get());
        c.size.set([1.41, 2.3, 3.7]);
        assert!(panel.catalog.set(Rc::new(c)).is_ok());
        save_settings(&panel, prefs.edit());
        let loaded = catalog_settings(&panel, prefs.view());
        assert_eq!(loaded.size.get(), [1.41, 2.3, 3.7]);
        assert_eq!(fixed_cstr(&panel.filter_path.get()), c"user/Materials");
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
    let ptr = &owner.state;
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
    ptr.start_rows();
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

#[test]
fn browser_favorites_keep_the_last_512_keys_and_remove_all_matches() {
    let mut prefs =
        json::Owned::from_bytes(br#"{"libraryBrowser":{"favorites":["red","green","red"]}}"#)
            .unwrap();
    assert!(toggle_favorite(prefs.edit(), c"red"));
    let list = prefs.view().property(c"libraryBrowser.favorites");
    assert_eq!(list.count(), 1);
    assert_eq!(list.at(0).as_text(), c"green");
    for i in 0..515 {
        assert!(toggle_favorite(
            prefs.edit(),
            &CString::new(format!("id{i}")).unwrap()
        ));
    }
    let list = prefs.view().property(c"libraryBrowser.favorites");
    assert_eq!(list.count(), 512);
    assert_eq!(list.at(0).as_text(), c"id3");
    assert_eq!(list.at(511).as_text(), c"id514");
    let mut malformed =
        json::Owned::from_bytes(br#"{"libraryBrowser":{"favorites":true}}"#).unwrap();
    let before = malformed.view().stamp(0);
    assert!(!toggle_favorite(malformed.edit(), c"new"));
    assert_eq!(malformed.view().stamp(0), before);
}

#[test]
fn browser_placement_resolves_the_key_and_replacement_owns_a_snapshot() {
    let action = {
        let lib = json::Owned::from_bytes(
            br#"{"items":[{"id":"x"},{"id":"chair","width":20}],"styles":[{"id":"s"}]}"#,
        )
        .unwrap();
        let catalog = Catalogs {
            library: lib.view(),
            plan: PlanRef::empty(),
            user: PlanRef::empty(),
            favorites: PlanRef::empty(),
        };
        let source =
            json::Owned::from_bytes(br#"{"source":0,"objectIndex":0,"ref":"chair"}"#).unwrap();
        let row = source.view();
        assert!(matches!(
            AssetUse::for_row(catalog, row, false),
            Some(AssetUse::Place(1))
        ));
        let style = json::Owned::from_bytes(br#"{"source":1,"ref":"s"}"#).unwrap();
        assert!(matches!(
            AssetUse::for_row(catalog, style.view(), false),
            Some(AssetUse::Style(0))
        ));
        let stale =
            json::Owned::from_bytes(br#"{"source":0,"objectIndex":1,"ref":"gone"}"#).unwrap();
        assert!(AssetUse::for_row(catalog, stale.view(), false).is_none());
        AssetUse::for_row(catalog, row, true)
    };
    let Some(AssetUse::Replace(AssetSource::Object, item)) = action else {
        panic!("missing replacement")
    };
    assert_eq!(item.view().num(c"width"), 20.);
    assert_eq!(item.view().id(), c"chair");
}

#[test]
fn browser_actions_reject_fractional_steps_and_center_thumbnails_without_overflow() {
    let mut row = json::Owned::empty_object();
    for (value, expected) in [
        (0., Some(0)),
        (2., Some(2)),
        (1.1, None),
        (-1., None),
        (3., None),
    ] {
        row.edit().set_number(c"step", value);
        assert_eq!(history_step(row.view(), 2), expected);
    }
    let mut frame = frame_of(PlanRef::empty(), PlanRef::empty());
    frame.w = 2.;
    frame.h = 1.;
    for start in [0, i32::MAX - 200, i32::MIN] {
        let area = tagRECT {
            left: start,
            right: start + 200,
            top: start,
            bottom: start + 200,
        };
        let thumb = thumbnail_area(area, frame).unwrap();
        assert_eq!(
            (thumb.left, thumb.top, thumb.right, thumb.bottom),
            (start, start + 50, start + 200, start + 150)
        );
    }
    frame.h = f64::NAN;
    assert!(thumbnail_area(
        tagRECT {
            left: 0,
            top: 0,
            right: 50,
            bottom: 60
        },
        frame
    )
    .is_none());
}

#[test]
fn recent_preview_materials_skip_missing_and_current_ids_in_display_order() {
    let library = json::Owned::from_bytes(
        br#"{"materials":{"a":{"id":"a","name":"Oak"},"b":{"id":"b","name":"Green"}}}"#,
    )
    .unwrap();
    let user =
        json::Owned::from_bytes(br#"{"customMaterials":[{"id":"c","name":"Paper"}]}"#).unwrap();
    let settings =
        json::Owned::from_bytes(br#"{"material":"a","recent":["a","ghost","c","b","a"]}"#).unwrap();
    let sources = FinishSources {
        library: library.view(),
        drawing: PlanRef::empty(),
        catalog: user.view(),
    };
    let recent = recent_finishes(sources, settings.view())
        .map(|item| item.id())
        .collect::<Vec<_>>();
    assert_eq!(recent, [c"c", c"b"]);
    let state = StripSettings::snapshot(sources, settings.view(), true, PAINT_PICK);
    assert!(state.pick && state.selected && !state.edit);
    assert_eq!(wide_content(&state.name), wide_content(wide_str!("Oak")));
    assert_eq!(state.recent.len(), 2);
    assert_eq!(
        wide_content(&state.recent[0]),
        wide_content(wide_str!("Paper"))
    );
}

#[test]
fn recursive_browser_paths_cannot_reopen_retired_panels() {
    let panel = register_panel(P_PROJECT).unwrap();
    let first = BrowserReveal::begin(panel.clone(), c"doc").unwrap();
    assert!(BrowserReveal::begin(panel.clone(), c"doc").is_none());
    assert!(first.current());
    {
        let nested = BrowserReveal::begin(panel.clone(), c"doc/floors").unwrap();
        assert!(!first.current() && nested.current());
        assert!(BrowserReveal::begin(panel.clone(), c"doc").is_none());
    }
    assert!(!first.current());
    std::mem::drop(first);
    assert!(panel.reveal.active.borrow().is_empty());
    let active = BrowserReveal::begin(panel.clone(), c"doc").unwrap();
    unregister_panel(P_PROJECT, panel.ticket);
    let replacement = register_panel(P_PROJECT).unwrap();
    assert!(!active.current());
    unregister_panel(P_PROJECT, replacement.ticket);
}

#[test]
fn shortcuts_distinguish_search_tree_and_control_focus() {
    let mut key = BrowserKey {
        code: 113,
        focus: BrowserFocus::Tree,
        ctrl: false,
        shift: false,
        repeat: false,
    };
    assert_eq!(key.action(P_PROJECT), BrowserAction::Project(PB_RENAME));
    assert_eq!(key.action(P_BROWSER), BrowserAction::Native);
    key.code = 46;
    assert_eq!(key.action(P_CAMERAS), BrowserAction::Project(PB_DELETE));
    key.shift = true;
    assert_eq!(key.action(P_PROJECT), BrowserAction::Native);
    key.code = 13;
    assert_eq!(key.action(P_PROJECT), BrowserAction::Open);
    key.focus = BrowserFocus::Palette;
    assert_eq!(key.action(P_PALETTE), BrowserAction::Palette);
    key.focus = BrowserFocus::Search;
    assert_eq!(key.action(P_PROJECT), BrowserAction::Search);
    key.ctrl = true;
    key.code = 65;
    assert_eq!(key.action(P_PROJECT), BrowserAction::AllText);
    key.code = u64::MAX;
    assert_eq!(key.action(P_PROJECT), BrowserAction::Native);
}
