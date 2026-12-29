use crate::*;
use std::ffi::{CStr, CString};
pub(crate) const DRAWING_GROUPS: [&std::ffi::CStr; 40] = [
    c"walls",
    c"objects",
    c"roomTags",
    c"dimensions",
    c"annotations",
    c"planSchedules",
    c"cadShapes",
    c"cadBlocks",
    c"cadImports",
    c"stairs",
    c"decks",
    c"countertops",
    c"backsplashes",
    c"beams",
    c"mepRuns",
    c"paved",
    c"roofPlanes",
    c"walkPaths",
    c"sunAngles",
    c"cameras",
    c"slabs",
    c"piers",
    c"ceilingPlanes",
    c"framingLines",
    c"framingMembers",
    c"moldingPolylines",
    c"cornerTrims",
    c"propertyLines",
    c"fences",
    c"terrainWalls",
    c"wallRegions",
    c"gableLines",
    c"dormers",
    c"skylights",
    c"openings",
    c"wires",
    c"terrain.lines",
    c"terrain.points",
    c"terrain.modifiers",
    c"terrain.breaks",
];

/// Keep the clipboard's precedence for duplicate IDs, including nested
/// terrain collections and the legacy name for the terrain itself.
pub(crate) fn drawing_item<'a>(drawing: PlanRef<'a>, key: &std::ffi::CStr) -> PlanRef<'a> {
    if key.is_empty() {
        return PlanRef::empty();
    }
    for group in DRAWING_GROUPS {
        let row = drawing.property(group).find_id(key);
        if !row.is_null() {
            return row;
        }
    }
    let base = drawing.field(c"foundation");
    if base.flag(c"built") && base.id() == key {
        return base;
    }
    let terrain = drawing.field(c"terrain");
    if key == c"terrain" || terrain.id() == key {
        terrain
    } else {
        PlanRef::empty()
    }
}

/// # Safety
/// The plan must be readable and the ID null or a terminated string.
/// The returned item belongs to the plan and expires when it is edited.
#[no_mangle]
pub unsafe extern "C" fn drawing_entity(p: *mut Json, identifier: *mut i8) -> *mut Json {
    if identifier.is_null() {
        return null_mut();
    }
    let (drawing, key) = unsafe { (PlanRef::from_raw(p), std::ffi::CStr::from_ptr(identifier)) };
    drawing_item(drawing, key).as_ptr().cast_mut()
}

#[test]
fn drawing_lookup_honors_clipboard_order_and_legacy_ids() {
    let root=json::Owned::from_bytes(br#"{"walls":[{"id":"part"}],"objects":[{"id":"part"}],"terrain":{"id":"lot","lines":[{"id":"trace"}]},"foundation":{"id":"part","built":true}}"#).unwrap();
    let plan = root.view();
    assert!(drawing_item(plan, c"part").same_node(plan.field(c"walls").at(0)));
    assert!(drawing_item(plan, c"trace").same_node(plan.field(c"terrain").field(c"lines").at(0)));
    assert!(drawing_item(plan, c"terrain").same_node(drawing_item(plan, c"lot")));
    for key in [c"", c"absent"] {
        assert!(drawing_item(plan, key).is_null())
    }
    assert!(object_group_name(-1).is_null());
    assert!(object_group_name(40).is_null());
}

/// Copy material slots in file order. A room-specific wall finish belongs
/// to the adjoining room and is resolved for each copied stretch separately.
pub(crate) fn copy_appearance(
    drawing: PlanRef<'_>,
    clip: &mut PlanEdit<'_>,
    group: &CStr,
    source: PlanRef<'_>,
    target: &CStr,
) {
    let group_name = group
        .to_bytes_with_nul()
        .strip_prefix(b"terrain.")
        .and_then(|suffix| CStr::from_bytes_with_nul(suffix).ok())
        .unwrap_or(group);
    if let Some(layer) = assigned_layer(drawing, group_name, source, None) {
        clip.ensure_object(c"objectLayers")
            .ensure_object(group)
            .set_text(target, layer);
    }
    let owner = source.id().to_bytes();
    if owner.is_empty() {
        return;
    }
    let mut materials = clip.field(c"materials");
    for entry in drawing.field(c"materials").children() {
        let Some(key) = entry.key() else { continue };
        let Some(slot) = key
            .to_bytes()
            .strip_prefix(owner)
            .and_then(|s| s.strip_prefix(b":"))
        else {
            continue;
        };
        if group == c"walls" && (slot.starts_with(b"left@") || slot.starts_with(b"right@")) {
            continue;
        }
        let Some(value) = entry.duplicate() else {
            continue;
        };
        if target == source.id() {
            materials.replace(key, value);
        } else if let Ok(key) = CString::new([target.to_bytes(), b":", slot].concat()) {
            materials.replace(&key, value);
        }
    }
}

/// # Safety
/// The active drawing and source are readable and the clipboard is
/// separately writable. The group is terminated. The target may be in
/// the clipboard, so snapshot its identifier before writing.
#[no_mangle]
pub unsafe extern "C" fn clip_appearance(
    clip: *mut Json,
    group: *mut i8,
    source: *mut Json,
    target: *mut Json,
) {
    if !on_editor_thread() || group.is_null() || clip.is_null() || source.is_null() {
        return;
    }
    let group = unsafe { CStr::from_ptr(group) }.to_owned();
    let target = unsafe { PlanRef::from_raw(target) }.id().to_owned();
    let mut clip = unsafe { PlanEdit::from_raw(clip) };
    let (drawing, source) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(source)) };
    copy_appearance(drawing, &mut clip, &group, source, &target);
}

#[derive(Default)]
pub struct CopyAccess {
    pub copy: bool,
    band: bool,
    pub cut: bool,
    pub in_place: bool,
}

impl CopyAccess {
    pub(crate) fn allows(&self, command: i32) -> bool {
        match command {
            CUT => self.cut,
            COPY_IN_PLACE => self.in_place,
            COPY_ITEM => self.copy || self.band,
            _ => self.copy,
        }
    }

    pub(crate) fn check(
        drawing: PlanRef<'_>,
        level: i32,
        slots: &[Option<SelectedRow<'_>>],
    ) -> Self {
        if matches!(slots, [Some(slot)] if slot.group == c"wallRegions") {
            return Self {
                band: true,
                ..Self::default()
            };
        }
        let floor = drawing.field(c"levels").at(level).id();
        let label = drawing.field(c"livingAreaLabels").field(floor);
        let walls = drawing.field(c"walls");
        let mut any = false;
        let mut all = true;
        let mut in_place = true;
        let chosen = |item: PlanRef<'_>| selected(item.as_ptr().cast_mut());
        for slot in slots {
            let Some(slot) = slot else {
                all = false;
                continue;
            };
            let row = slot.row;
            if (row.has(c"thickness") && row.has(c"a") && walls.find_id(row.id()).same_node(row))
                || (row.has(c"pts")
                    && row.has(c"style")
                    && drawing.field(c"fences").find_id(row.id()).same_node(row))
            {
                in_place = false;
            }
            let mut can = row.kind() == OBJECT
                && !row.same_node(drawing.field(c"terrain"))
                && !row.same_node(label)
                && !row.same_node(drawing.field(c"foundation"))
                && !row.has(c"dormerId");
            if can && row.has(c"s0") && row.has(c"wallId") {
                can = chosen(walls.find_id(row.text(c"wallId")));
            }
            if can && !row.text(c"from").is_empty() && !row.text(c"to").is_empty() {
                let items = drawing.field(c"objects");
                can = [c"from", c"to"]
                    .into_iter()
                    .all(|field| chosen(items.find_id(row.text(field))));
            }
            all &= can;
            any |= can;
        }
        Self {
            copy: any,
            band: false,
            cut: all && any,
            in_place: in_place && any,
        }
    }

    /// # Safety
    /// The active plan, temporary tags and framing preview must be readable.
    /// No selection or drawing reference escapes the check.
    pub unsafe fn capture() -> Self {
        if !editor_available() {
            return Self::default();
        }
        let editor = app();
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let slots = unsafe { selection_slots(drawing, &editor) };
        Self::check(drawing, editor.level.get(), &slots)
    }
}

/// # Safety
/// The editor's selection owners are live and readable during the check.
#[no_mangle]
pub unsafe extern "C" fn can_copy_items(command: i32) -> bool {
    unsafe { CopyAccess::capture() }.allows(command)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Asset {
    Picture,
    Finish,
    Assembly,
    Layer,
    Block,
    Drawing,
    Style,
    NoteType,
}

impl Asset {
    fn collection(self) -> &'static CStr {
        match self {
            Self::Picture => c"textures",
            Self::Finish => c"customMaterials",
            Self::Assembly => c"wallTypes",
            Self::Layer => c"userLayers",
            Self::Block => c"cadBlockDefs",
            Self::Drawing => c"cadData",
            Self::Style => c"textStyles",
            Self::NoteType => c"noteTypes",
        }
    }

    fn list(self, plan: PlanRef<'_>) -> PlanRef<'_> {
        let parent = if matches!(self, Self::Style | Self::NoteType) {
            plan.settings()
        } else {
            plan
        };
        parent.field(self.collection())
    }

    fn lookup<'a>(self, list: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
        if self == Self::Drawing {
            list.field(key)
        } else {
            list.find_id(key)
        }
    }

    fn source<'a>(self, plan: PlanRef<'a>, library: PlanRef<'a>) -> PlanRef<'a> {
        match self {
            Self::Style => text_styles(library, plan),
            Self::NoteType => note_choices_for(library, plan),
            _ => self.list(plan),
        }
    }

    fn limit(self) -> i32 {
        match self {
            Self::Layer => 256,
            Self::Block => 4096,
            _ => 1024,
        }
    }
}

#[derive(Clone, Copy)]
enum Transfer {
    Copy,
    LocalPaste,
    ExternalPaste,
}

fn same_definition(left: PlanRef<'_>, right: PlanRef<'_>) -> bool {
    left.kind() == OBJECT
        && right.kind() == OBJECT
        && left.count() == right.count()
        && left.children().all(|a| {
            let Some(key) = a.key() else { return false };
            let b = right.field(key);
            key == c"id" || (!b.is_null() && a.stamp(0) == b.stamp(0))
        })
}

fn save_definition(
    mut dest: PlanEdit<'_>,
    library: PlanRef<'_>,
    transfer: Transfer,
    kind: Asset,
    mut draft: json::Owned,
) -> Option<CString> {
    let external = matches!(transfer, Transfer::ExternalPaste);
    if kind == Asset::Finish {
        return import_finish_data(dest, draft.view(), external).map(|item| item.id().to_owned());
    }
    let key = kind.collection();
    if matches!(kind, Asset::Style | Asset::NoteType) {
        dest.ensure_object(c"settings");
        if !matches!(transfer, Transfer::Copy) && kind.list(dest.view()).count() == 0 {
            let defaults = kind.source(dest.view(), library);
            let fallback = defaults.find_id(draft.view().id());
            if !fallback.is_null() && (!external || same_definition(fallback, draft.view())) {
                return Some(fallback.id().to_owned());
            }
            if defaults.count() != 0 {
                let copy = defaults.duplicate()?;
                dest.field(c"settings").replace(key, copy);
            }
        }
        dest = dest.into_field(c"settings");
    }
    let mut list = if kind == Asset::Drawing {
        dest.ensure_object(key)
    } else {
        dest.ensure_array(key)
    };
    let rows = list.view();
    if rows.is_null() {
        return None;
    }
    let old = kind.lookup(rows, draft.view().id());
    if !old.is_null() {
        if !external || same_definition(old, draft.view()) {
            return Some(old.id().to_owned());
        }
        if let Some(other) = rows
            .children()
            .find(|entry| !entry.id().is_empty() && same_definition(*entry, draft.view()))
        {
            return Some(other.id().to_owned());
        }
        // There cannot be more distinct collisions than stored definitions.
        let id = (0..=rows.count())
            .map(|_| entity_name(key.to_bytes()[0]))
            .find(|name| kind.lookup(rows, name).is_null())?;
        draft.edit().set_text(c"id", &id);
    }
    if rows.count() >= kind.limit() {
        return None;
    }
    let id = draft.view().id().to_owned();
    if kind == Asset::Drawing {
        list.replace(&id, draft);
    } else if !list.append_owned(draft) {
        return None;
    }
    Some(id)
}

/// Only scalar links can change. Their row paths remain stable while
/// definitions are appended to separate collections in the destination.
struct AssetLink {
    path: Vec<i32>,
    kind: Asset,
    prefix: &'static CStr,
    key: CString,
}

fn asset_field(
    parent: PlanRef<'_>,
    field: PlanRef<'_>,
    group: Option<Asset>,
) -> Option<(Asset, &'static CStr)> {
    let key = field.key()?.to_bytes();
    let value = field.as_text();
    if key.is_empty() || value.is_empty() {
        return None;
    }
    let kind = if let Some(kind) = group {
        kind
    } else {
        match key {
            b"material" | b"finish" | b"ceiling" | b"floor" => Asset::Finish,
            _ if key.windows(8).any(|bytes| bytes == b"Material") => Asset::Finish,
            b"imageId" => Asset::Picture,
            b"texture" => return Some((Asset::Picture, c"asset:")),
            b"typeId" | b"lowerTypeId" => Asset::Assembly,
            b"layer" => Asset::Layer,
            b"style" if parent.is(c"kind", c"text") => Asset::Style,
            b"type" if parent.is(c"kind", c"note") || parent.is(c"kind", c"note-schedule") => {
                Asset::NoteType
            }
            _ => return None,
        }
    };
    Some(match kind {
        Asset::Layer => (kind, c"user:"),
        Asset::Finish if value.to_bytes().starts_with(b"asset:") => (Asset::Picture, c"asset:"),
        _ => (kind, c""),
    })
}

impl AssetLink {
    fn read(path: &[i32], field: PlanRef<'_>, kind: Asset, prefix: &'static CStr) -> Option<Self> {
        let key = field
            .as_text()
            .to_bytes_with_nul()
            .strip_prefix(prefix.to_bytes())?;
        let key = CStr::from_bytes_with_nul(key).ok()?;
        (!key.is_empty()).then(|| Self {
            path: path.to_vec(),
            kind,
            prefix,
            key: key.to_owned(),
        })
    }

    fn named(root: PlanRef<'_>, path: &mut Vec<i32>, field: &CStr, kind: Asset) -> Option<Self> {
        let index = root.children().position(|row| row.key() == Some(field))? as i32;
        path.push(index);
        let link = Self::read(path, root.at(index), kind, c"");
        path.pop();
        link
    }

    /// Walk the JSON iteratively. A deeply nested block or a long chain
    /// of material definitions must not multiply the native stack depth.
    fn collect(root: PlanRef<'_>, group: Option<Asset>) -> Vec<Self> {
        let mut links = Vec::new();
        let mut stack = vec![(root, 0, group)];
        let mut path = Vec::new();
        while let Some((parent, i, group)) = stack.pop() {
            if i >= parent.count() {
                path.pop();
                continue;
            }
            stack.push((parent, i + 1, group));
            let field = parent.at(i);
            path.push(i);
            if matches!(field.kind(), ARRAY | OBJECT) {
                let next = match field.key().map(CStr::to_bytes) {
                    Some(b"mat" | b"materials") => Some(Asset::Finish),
                    Some(b"layerMap") => Some(Asset::Layer),
                    _ => group,
                };
                stack.push((field, 0, next));
            } else {
                if let Some((kind, prefix)) = asset_field(parent, field, group) {
                    links.extend(Self::read(&path, field, kind, prefix));
                }
                path.pop();
            }
        }
        links
    }

    fn group(root: PlanRef<'_>, group: &CStr) -> Vec<Self> {
        let kind = match group.to_bytes() {
            b"materials" => Some(Asset::Finish),
            b"objectLayers" => Some(Asset::Layer),
            _ => None,
        };
        let mut links = Self::collect(root, kind);
        let (key, kind) = match group.to_bytes() {
            b"cadBlocks" => (c"def", Asset::Block),
            b"cadImports" => (c"src", Asset::Drawing),
            _ => return links,
        };
        for i in 0..root.count() {
            links.extend(Self::named(root.at(i), &mut vec![i], key, kind));
        }
        links
    }

    fn rename(self, mut root: PlanEdit<'_>, replacement: &CStr) -> bool {
        for row in self.path {
            root = root.into_at(row);
        }
        let Ok(name) = CString::new([self.prefix.to_bytes(), replacement.to_bytes()].concat())
        else {
            return false;
        };
        root.replace_contents(json::Owned::text(&name))
    }
}

struct ClipAssets<'a> {
    library: PlanRef<'a>,
    catalog: PlanRef<'a>,
    transfer: Transfer,
    mapped: std::collections::HashMap<Asset, std::collections::HashMap<CString, CString>>,
}

impl ClipAssets<'_> {
    fn resolve(
        &mut self,
        source: PlanRef<'_>,
        dest: &mut PlanEdit<'_>,
        link: &AssetLink,
        depth: usize,
    ) -> Option<()> {
        let kind = link.kind;
        let key = link.key.as_c_str();
        if self
            .mapped
            .get(&kind)
            .is_some_and(|map| map.contains_key(key))
        {
            return Some(());
        }
        if matches!(self.transfer, Transfer::LocalPaste)
            && !kind.lookup(kind.list(dest.view()), key).is_null()
        {
            self.mapped
                .entry(kind)
                .or_default()
                .insert(key.to_owned(), key.to_owned());
            return Some(());
        }
        let copy = matches!(self.transfer, Transfer::Copy);
        let list = if copy {
            kind.source(source, self.library)
        } else {
            kind.list(source)
        };
        let mut entry = kind.lookup(list, key);
        if entry.is_null() && copy && matches!(kind, Asset::Finish | Asset::Picture) {
            entry = kind.lookup(kind.list(self.catalog), key);
        }
        if entry.is_null() {
            return (!matches!(kind, Asset::Block | Asset::Drawing)).then_some(());
        }
        if depth >= 32 {
            return None;
        }
        // Reserve the original ID before following basedOn and other cycles.
        self.mapped
            .entry(kind)
            .or_default()
            .insert(key.to_owned(), key.to_owned());
        let saved = if kind == Asset::Picture {
            import_picture_data(
                dest.reborrow(),
                entry,
                matches!(self.transfer, Transfer::ExternalPaste),
            )?
            .id()
            .to_owned()
        } else {
            let mut draft = entry.duplicate()?;
            if kind == Asset::Drawing {
                if !draft.view().is(c"id", key) {
                    draft.edit().set_text(c"id", key);
                }
            } else {
                let mut links = AssetLink::collect(draft.view(), None);
                if kind == Asset::Finish {
                    links.extend(AssetLink::named(
                        draft.view(),
                        &mut Vec::new(),
                        c"basedOn",
                        Asset::Finish,
                    ));
                }
                let edits = self.follow(links, source, dest, depth + 1)?;
                Self::apply(edits, draft.edit())?;
            }
            save_definition(dest.reborrow(), self.library, self.transfer, kind, draft)?
        };
        self.mapped
            .entry(kind)
            .or_default()
            .insert(key.to_owned(), saved);
        Some(())
    }

    fn follow(
        &mut self,
        links: Vec<AssetLink>,
        source: PlanRef<'_>,
        dest: &mut PlanEdit<'_>,
        depth: usize,
    ) -> Option<Vec<(AssetLink, CString)>> {
        let mut edits = Vec::new();
        for link in links {
            self.resolve(source, dest, &link, depth)?;
            if matches!(self.transfer, Transfer::ExternalPaste) {
                if let Some(new) = self
                    .mapped
                    .get(&link.kind)
                    .and_then(|map| map.get(&link.key))
                {
                    if *new != link.key {
                        edits.push((link, new.clone()));
                    }
                }
            }
        }
        Some(edits)
    }

    fn apply(edits: Vec<(AssetLink, CString)>, mut parent: PlanEdit<'_>) -> Option<()> {
        for (link, name) in edits {
            if !link.rename(parent.reborrow(), &name) {
                return None;
            }
        }
        Some(())
    }
}

fn asset_groups() -> impl Iterator<Item = &'static CStr> {
    [c"materials", c"objectLayers"]
        .into_iter()
        .chain(DRAWING_GROUPS)
}

fn pack_assets(
    mut clip: PlanEdit<'_>,
    source: PlanRef<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
) -> bool {
    let mut assets = ClipAssets {
        library,
        catalog,
        transfer: Transfer::Copy,
        mapped: Default::default(),
    };
    for group in asset_groups() {
        let links = AssetLink::group(clip.view().field(group), group);
        if assets.follow(links, source, &mut clip, 0).is_none() {
            return false;
        }
    }
    true
}

fn paste_assets(
    mut dest: PlanEdit<'_>,
    mut clip: PlanEdit<'_>,
    library: PlanRef<'_>,
    instance: u32,
) -> bool {
    let transfer = if clip.view().num(c"instance") == instance as f64 {
        Transfer::LocalPaste
    } else {
        Transfer::ExternalPaste
    };
    let mut assets = ClipAssets {
        library,
        catalog: PlanRef::empty(),
        transfer,
        mapped: Default::default(),
    };
    for group in asset_groups() {
        let links = AssetLink::group(clip.view().field(group), group);
        let Some(edits) = assets.follow(links, clip.view(), &mut dest, 0) else {
            return false;
        };
        if ClipAssets::apply(edits, clip.field(group)).is_none() {
            return false;
        }
    }
    true
}

/// Add the finishes, pictures, layers and styles that these detached rows
/// use, so that they can be kept outside the drawing.
pub(crate) fn pack_definitions(
    rows: PlanEdit<'_>,
    source: PlanRef<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
) -> bool {
    pack_assets(rows, source, library, catalog)
}

/// Bring the definitions packed with some rows into a drawing, and link the
/// rows to them. The rows themselves are not added.
pub(crate) fn adopt_definitions(
    dest: PlanEdit<'_>,
    rows: PlanEdit<'_>,
    library: PlanRef<'_>,
) -> bool {
    // No drawing uses this number, so every definition is treated as foreign.
    paste_assets(dest, rows, library, u32::MAX)
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    fn tree(source: &[u8]) -> json::Owned {
        json::Owned::from_bytes(source).unwrap()
    }

    fn copy_chain(length: usize, cycle: bool) -> (bool, json::Owned) {
        let mut src = json::Owned::empty_object();
        for i in 0..length {
            let mut row = json::Owned::empty_object();
            row.edit()
                .set_text(c"id", &CString::new(format!("f{i}")).unwrap());
            if i + 1 < length || cycle {
                row.edit().set_text(
                    c"basedOn",
                    &CString::new(format!("f{}", (i + 1) % length)).unwrap(),
                );
            }
            assert!(src
                .edit()
                .ensure_array(c"customMaterials")
                .append_owned(row));
        }
        let mut clip = tree(br#"{"walls":[{"material":"f0"},{"finish":"f0"}]}"#);
        let ok = pack_assets(clip.edit(), src.view(), PlanRef::empty(), PlanRef::empty());
        (ok, clip)
    }

    #[test]
    fn material_dependencies_stop_at_the_limit_and_reuse_cycles() {
        for cycle in [false, true] {
            let (ok, clip) = copy_chain(32, cycle);
            assert!(ok);
            let list = clip.view().field(c"customMaterials");
            assert_eq!(list.count(), 32);
            assert_eq!(list.at(0).id(), c"f31");
            assert_eq!(list.at(31).id(), c"f0");
            assert_eq!(list.at(0).has(c"basedOn"), cycle);
            let (ok, clip) = copy_chain(33, cycle);
            assert!(!ok);
            assert!(!clip.view().has(c"customMaterials"));
        }
    }

    #[test]
    fn external_layer_collisions_reuse_equivalent_entries_in_nested_fields() {
        let mut clip = tree(
            br#"{"instance":2,"userLayers":[{"id":"in","name":"Interior"}],
            "walls":[{"layer":"user:in","nested":[{"layer":"user:in"}],"other":"user:in"}],
            "cadImports":[{"layerMap":{"wall":"user:in","x":"fixed"}}],
            "objectLayers":{"walls":{"w":"user:in"}}}"#,
        );
        let mut dest = tree(
            br#"{"userLayers":[{"id":"in","name":"Exterior"},{"name":"Interior","id":"saved"}]}"#,
        );
        let stamp = dest.view().stamp(0);
        assert!(paste_assets(dest.edit(), clip.edit(), PlanRef::empty(), 1));
        assert_eq!(stamp, dest.view().stamp(0));
        let wall = clip.view().field(c"walls").at(0);
        assert!(wall.is(c"layer", c"user:saved"));
        assert!(wall.field(c"nested").at(0).is(c"layer", c"user:saved"));
        assert!(wall.is(c"other", c"user:in"));
        let map = clip.view().field(c"cadImports").at(0).field(c"layerMap");
        assert!(map.is(c"wall", c"user:saved") && map.is(c"x", c"fixed"));
        assert!(clip
            .view()
            .property(c"objectLayers.walls")
            .is(c"w", c"user:saved"));
    }

    #[test]
    fn local_paste_keeps_ids_and_requires_live_cad_definitions() {
        let mut clip =
            tree(br#"{"instance":42,"cadBlocks":[{"def":"block"}],"cadImports":[{"src":"file"}]}"#);
        let stamp = clip.view().stamp(0);
        let mut dest =
            tree(br#"{"cadBlockDefs":[{"id":"block"}],"cadData":{"file":{"id":"file"}}}"#);
        assert!(paste_assets(dest.edit(), clip.edit(), PlanRef::empty(), 42));
        assert_eq!(clip.view().stamp(0), stamp);
        assert!(!paste_assets(
            dest.edit(),
            clip.edit(),
            PlanRef::empty(),
            41
        ));
        dest.edit().unset(c"cadData");
        assert!(!paste_assets(
            dest.edit(),
            clip.edit(),
            PlanRef::empty(),
            42
        ));
        assert_eq!(clip.view().stamp(0), stamp);
    }

    #[test]
    fn clipboard_limits_count_attachments_in_all_collections() {
        let mut clip = json::Owned::empty_object();
        assert_eq!(validate_clip(clip.view()), Err(CopyError::Empty));
        for _ in 0..4095 {
            clip.edit().ensure_array(c"walls").append_object();
        }
        clip.edit().ensure_array(c"openings").append_object();
        assert_eq!(validate_clip(clip.view()), Ok(()));
        clip.edit().ensure_array(c"wires").append_object();
        assert_eq!(validate_clip(clip.view()), Err(CopyError::TooMany));
    }

    #[test]
    fn connection_copy_keeps_only_selected_lights_and_cut_external_ends() {
        let drawing = tree(br#"{
            "wires":[{"id":"one","from":"a","to":"b"},{"id":"two","from":"c","to":"a"}],
            "materials":{"one:wire":"red","two:wire":"blue"},
            "lightSets":[{"id":"set","on":{"a":true,"b":false,"c":true},"brightness":{"a":25,"c":60}}]
        }"#);
        let ids = tree(br#"{"a":"newA","c":"outside"}"#);
        for cut in [false, true] {
            let mut clip =
                tree(br#"{"objects":[{"id":"a"},{"id":"b"}],"wires":[],"materials":{}}"#);
            copy_connections(drawing.view(), &mut clip.edit(), cut);
            let data = clip.view();
            assert_eq!(data.field(c"wires").count(), if cut { 2 } else { 1 });
            assert_eq!(data.field(c"externalDevices").flag(c"c"), cut);
            assert_eq!(data.field(c"materials").has(c"two:wire"), cut);
            assert!(data.field(c"materials").is(c"one:wire", c"red"));
            assert!(!data.property(c"lightStates.set.on").has(c"c"));
            assert!(data.property(c"lightStates.set.on").has(c"b"));
            let mut dest = tree(br#"{"lightSets":[{"id":"set"}]}"#);
            restore_light_states(dest.edit(), data, ids.view());
            let set = dest.view().field(c"lightSets").at(0);
            assert_eq!(set.field(c"on").count(), 1);
            assert!(set.field(c"on").flag(c"newA"));
            assert_eq!(set.field(c"brightness").num(c"newA"), 25.);
        }
    }

    #[test]
    fn copying_wall_appearance_preserves_colons_and_leaves_room_overrides_to_the_run() {
        let drawing = tree(br#"{
            "walls":[{"id":"wall:a"}],
            "materials":{"wall:b:cap":"wrong","wall:a:left":"paint","wall:a:right@room":"inside","wall:a:edge:part":"detail"},
            "objectLayers":{"wall:wall:a":"user:blue"}
        }"#);
        let mut clip = tree(br#"{"materials":{}}"#);
        copy_appearance(
            drawing.view(),
            &mut clip.edit(),
            c"walls",
            drawing.view().field(c"walls").at(0),
            c"new",
        );
        let paints = clip.view().field(c"materials");
        assert_eq!(paints.count(), 2);
        assert!(paints.is(c"new:left", c"paint"));
        assert!(paints.is(c"new:edge:part", c"detail"));
        assert!(clip
            .view()
            .property(c"objectLayers.walls")
            .is(c"new", c"user:blue"));
    }

    #[test]
    fn asset_limits_refuse_new_layers_and_keep_existing_names() {
        let mut clip =
            tree(br#"{"walls":[{"layer":"user:new"}],"userLayers":[{"id":"new","name":"Next"}]}"#);
        let mut dest = json::Owned::empty_object();
        for i in 0..256 {
            dest.edit()
                .ensure_array(c"userLayers")
                .append_object()
                .set_number(c"n", i as f64);
        }
        let stamp = dest.view().stamp(0);
        assert!(!paste_assets(dest.edit(), clip.edit(), PlanRef::empty(), 1));
        assert_eq!(dest.view().stamp(0), stamp);
        assert!(clip.view().field(c"walls").at(0).is(c"layer", c"user:new"));
    }
}

struct ClipSource<'a> {
    lookup: SurfaceLookup<'a>,
    rooms: RoomSelection<'a>,
    catalog: PlanRef<'a>,
    preview: PlanRef<'a>,
    instance: u32,
}

#[derive(Debug, PartialEq, Eq)]
enum CopyError {
    Empty,
    Definitions,
    TooMany,
    TooLarge,
}

impl ClipSource<'_> {
    fn includes(&self, group: &CStr, row: PlanRef<'_>, cutting: bool) -> bool {
        let plan = self.lookup.plan;
        let chosen = |item: PlanRef<'_>| selected(item.as_ptr().cast_mut());
        let wall = |id| chosen(plan.field(c"walls").find_id(id));
        if group == c"wallRegions" {
            return wall(row.text(c"wallId"));
        }
        if chosen(row) && !row.has(c"dormerId") {
            return true;
        }
        if row.has(c"wallId") && wall(row.text(c"wallId")) {
            return true;
        }
        let host = row.field(c"host").id();
        if !host.is_empty()
            && counter_item(self.lookup.library, row)
            && chosen(plan.field(c"objects").find_id(host))
        {
            return true;
        }
        if group == c"framingMembers" {
            if let Some(id) = row
                .text(c"owner")
                .to_bytes_with_nul()
                .strip_prefix(b"wall:")
                .and_then(|bytes| CStr::from_bytes_with_nul(bytes).ok())
            {
                if wall(id) {
                    return true;
                }
            }
        }
        if !cutting {
            return false;
        }
        if row.has(c"elecWall") && wall(row.field(c"elecWall").text(c"wall")) {
            return true;
        }
        let plane = row.text(c"planeId");
        matches!(group.to_bytes(), b"dormers" | b"skylights")
            && !plane.is_empty()
            && chosen(plan.field(c"roofPlanes").find_id(plane))
    }

    fn collect(&self, mut clip: PlanEdit<'_>, cutting: bool) -> Result<(), CopyError> {
        let drawing = self.lookup.plan;
        clip.replace_object(c"materials");
        clip.set_number(c"instance", self.instance as f64);
        for group in DRAWING_GROUPS {
            clip.default_array(group);
            if group == c"wires" {
                continue;
            }
            for row in drawing.property(group).children() {
                if !self.includes(group, row, cutting) {
                    continue;
                }
                let copy = row.duplicate().ok_or(CopyError::Definitions)?;
                if !clip.field(group).append_owned(copy) {
                    return Err(CopyError::TooLarge);
                }
                if group == c"openings" {
                    let wall = drawing.field(c"walls").find_id(row.text(c"wallId"));
                    if !wall.is_null() {
                        clip.ensure_object(c"openingCenters")
                            .set_point(row.id(), wall.along(row.num(c"offset")));
                    }
                } else if group == c"roofPlanes" {
                    let level = drawing.field(c"levels").find_id(row.text(c"levelId"));
                    clip.ensure_object(c"roofElevations")
                        .set_number(row.id(), level.num(c"elevation"));
                }
                copy_appearance(drawing, &mut clip, group, row, row.id());
            }
        }
        copy_connections(drawing, &mut clip, cutting);
        copy_room_runs(self.lookup, &mut clip, self.rooms);
        if cutting {
            clip.set_flag(c"cut", true);
        } else {
            prepare_copied_ids(clip.reborrow(), PlanRef::empty());
        }
        if !pack_assets(clip.reborrow(), drawing, self.lookup.library, self.catalog) {
            return Err(CopyError::Definitions);
        }
        if !self.preview.is_null() && selected(self.preview.as_ptr().cast_mut()) {
            let copy = self.preview.duplicate().ok_or(CopyError::Definitions)?;
            if !clip.field(c"framingMembers").append_owned(copy) {
                return Err(CopyError::TooLarge);
            }
        }
        validate_clip(clip.view())
    }
}

fn validate_clip(clip: PlanRef<'_>) -> Result<(), CopyError> {
    let total: usize = DRAWING_GROUPS
        .iter()
        .map(|group| clip.field(group).count() as usize)
        .sum();
    if total == 0 {
        return Err(CopyError::Empty);
    }
    if total > 4096 {
        return Err(CopyError::TooMany);
    }
    if clip.encode_bounded(usize::MAX).is_none() {
        return Err(CopyError::TooLarge);
    }
    Ok(())
}

/// # Safety
/// The editor owns the current drawing, room graph and catalog until the
/// snapshot is complete. Failure notices can dispatch arbitrary commands.
pub(crate) unsafe fn copied_selection(cutting: bool) -> Option<json::Owned> {
    if !editor_available() {
        return None;
    }
    let mut clip = json::Owned::empty_object();
    let result = {
        let editor = app();
        // SAFETY: all source views are read-only, end here and are separate
        // from the new clipboard. Collection never dispatches messages.
        let source = unsafe {
            let lookup = SurfaceLookup::active(plan());
            ClipSource {
                lookup,
                rooms: RoomSelection {
                    faces: FaceView::from_raw(editor.faces.as_ptr().cast_const()),
                    temporary: PlanRef::from_raw(editor.room_refs.get()),
                    level: lookup.plan.field(c"levels").at(editor.level.get()).id(),
                },
                catalog: PlanRef::from_raw(editor.catalog.get()),
                preview: PlanRef::from_raw(editor.preview_member.get()),
                instance: editor.doc.get().instance,
            }
        };
        source.collect(clip.edit(), cutting)
    };
    let message = match result {
        Ok(()) => return Some(clip),
        Err(CopyError::Empty) => return None,
        Err(CopyError::Definitions) => wide_ptr!(
            "Some definitions are missing or the selection exceeds a plan resource limit."
        ),
        Err(CopyError::TooLarge) => {
            wide_ptr!("The selection and its definitions exceed the clipboard limit.")
        }
        Err(CopyError::TooMany) => {
            wide_ptr!("The selection with its attached items exceeds 4,096 objects.")
        }
    };
    std::mem::drop(clip);
    // SAFETY: the notice text is static. No drawing or clipboard borrow survives.
    unsafe { notice(message) };
    None
}

/// # Safety
/// Run on the editor thread with live selection owners. The caller takes
/// ownership of the detached clipboard on success.
#[no_mangle]
pub unsafe extern "C" fn selection_clip(cutting: bool) -> *mut Json {
    unsafe { copied_selection(cutting) }.map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// Both clipboard allocations belong exclusively to the editor thread.
#[no_mangle]
pub unsafe extern "C" fn clear_clipboard() {
    let editor = app();
    let old = editor.clipboard.take();
    let trace = editor.paste.take();
    // SAFETY: both owners have been detached before releasing either.
    unsafe {
        drop(old);
        free(trace.points.cast());
    }
}

/// # Safety
/// The editor thread owns the current clipboard and a stable selection.
#[no_mangle]
pub unsafe extern "C" fn copy_selection(cutting: bool) -> bool {
    if !cutting && app().selection_len() == 1 {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let region = drawing.field(c"wallRegions").resolve_child(app().sel.get());
        if let Some(clip) = crate::walls::copy_band(drawing, region) {
            unsafe { clear_clipboard() };
            app().clipboard.set(clip.into_raw());
            return true;
        }
    }
    let Some(clip) = (unsafe { copied_selection(cutting) }) else {
        return false;
    };
    // SAFETY: finish the private trace before publishing either half.
    let outline = unsafe { crate::plan::traced_selection(clip.view()) };
    unsafe { clear_clipboard() };
    let editor = app();
    editor.clipboard.set(clip.into_raw());
    editor.paste.set(outline);
    true
}

#[no_mangle]
pub extern "C" fn object_group_name(index: i32) -> *mut i8 {
    DRAWING_GROUPS
        .get(index as usize)
        .map_or(null_mut(), |group| group.as_ptr().cast_mut())
}

/// Resolve the parent ID before deleting any child. Only this operation
/// removes an entire roof assembly when its plane is deleted.
pub(crate) fn erase_group_row(
    library: PlanRef<'_>,
    drawing: &mut PlanEdit<'_>,
    group: &CStr,
    index: i32,
) -> bool {
    if group == c"roofPlanes" {
        let plane = drawing.view().field(group).at(index);
        if plane.is_null() {
            return false;
        }
        let id = plane.id().to_owned();
        if plane.flag(c"auto") {
            drawing.field(c"settings").set_flag(c"autoRoof", false);
        }
        for children in [c"dormers", c"skylights"] {
            for i in (0..drawing.view().field(children).count()).rev() {
                if drawing.view().field(children).at(i).is(c"planeId", &id) {
                    erase_row(library, drawing, children, i);
                }
            }
        }
    }
    erase_row(library, drawing, owner_group(group), index)
}

/// # Safety
/// The editor owns the drawing and library. A supplied group is
/// terminated. Treat the candidate only as an identity, even if another
/// deletion has already removed its parent.
#[no_mangle]
pub unsafe extern "C" fn erase_group_item(group: *mut i8, o: *mut Json) {
    if !on_editor_thread() || group.is_null() || o.is_null() {
        return;
    }
    let (mut drawing, library) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let Some((list, index)) = stored_location(drawing.view(), o) else {
        return;
    };
    if list == owner_group(unsafe { CStr::from_ptr(group) }) && index >= 0 {
        erase_group_row(library, &mut drawing, list, index);
    }
}

fn erase_chosen(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    level: i32,
    chosen: impl Fn(PlanRef<'_>) -> bool,
) {
    let mut shadows = drawing.field(c"sunShadows");
    for index in (0..shadows.view().count()).rev() {
        if chosen(shadows.view().at(index)) {
            shadows.remove(index);
        }
    }
    let p = drawing.view();
    let floor = p.field(c"levels").at(level).id();
    let label = p.field(c"livingAreaLabels").field(floor);
    if !label.is_null() && chosen(label) && !group_locked(library, p, c"livingAreaLabels", label) {
        let key = floor.to_owned();
        drawing
            .field(c"livingAreaLabels")
            .field(&key)
            .set_flag(c"hidden", true);
    }
    for group in DRAWING_GROUPS.into_iter().rev() {
        // A cabinet can own fixtures earlier in the same list. Recheck
        // every slot after a deletion, even when scanning backwards.
        for index in (0..drawing.view().property(group).count()).rev() {
            let row = drawing.view().property(group).at(index);
            if !row.is_null() && chosen(row) {
                erase_group_row(library, &mut drawing, group, index);
            }
        }
    }
    let terrain = drawing.view().field(c"terrain");
    if !terrain.is_null() && chosen(terrain) {
        let mut materials = drawing.field(c"materials");
        materials.unset(c"terrain:surface");
        materials.unset(c"terrain:skirt");
        drawing.unset(c"terrain");
    }
}

/// # Safety
/// The editor grants exclusive access to the drawing. No commands
/// insert new rows or replace the catalog until removal finishes.
#[no_mangle]
pub unsafe extern "C" fn erase_selection() {
    if !on_editor_thread() {
        return;
    }
    let editor = app();
    // Compare identities only. No tree reference survives a deletion,
    // and the shared selection cannot expose children as they are freed.
    let wanted: std::collections::HashSet<_> = (0..editor.selection_len())
        .map(|i| editor.selection_at(i as i32).cast_const())
        .collect();
    editor.clear_selection();
    let (drawing, library) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    erase_chosen(library, drawing, editor.level.get(), |row| {
        wanted.contains(&row.as_ptr())
    });
}

#[test]
fn deleting_a_plane_clears_only_its_own_children_and_their_appearance() {
    let mut plan = json::Owned::from_bytes(
        br#"{
        "roofPlanes":[{"id":"a","auto":true},{"id":"b"}],
        "settings":{"autoRoof":true},
        "skylights":[{"id":"s","planeId":"a"},{"id":"u","planeId":"b"}],
        "dormers":[{"id":"d","planeId":"a"}],
        "materials":{"s:glass":"red","u:glass":"blue","a:top":"gray"},
        "objectLayers":{"dormer:d":"high"}
    }"#,
    )
    .unwrap();
    erase_chosen(PlanRef::empty(), plan.edit(), 0, |row| row.id() == c"a");
    let drawing = plan.view();
    assert_eq!(drawing.field(c"roofPlanes").at(0).id(), c"b");
    assert_eq!(drawing.field(c"skylights").at(0).id(), c"u");
    assert_eq!(drawing.field(c"dormers").count(), 0);
    assert_eq!(drawing.field(c"materials").count(), 1);
    assert_eq!(drawing.field(c"objectLayers").count(), 0);
    assert!(!drawing.settings().flag(c"autoRoof"));
}

#[test]
fn deleting_selected_terrain_keeps_unrelated_paint_and_locked_labels() {
    let mut plan=json::Owned::from_bytes(br#"{
        "terrain":{"points":[{"id":"a"}]},"materials":{"terrain:surface":"x","terrain:skirt":"y","floor:cap":"z"},
        "levels":[{"id":"F"}],"livingAreaLabels":{"F":{}},"layerLocks":{"custom":true},
        "objectLayers":{"living-area:F":"custom"}
    }"#).unwrap();
    erase_chosen(PlanRef::empty(), plan.edit(), 0, |_| true);
    assert!(!plan.view().has(c"terrain"));
    assert_eq!(plan.view().field(c"materials").count(), 1);
    assert!(!plan.view().property(c"livingAreaLabels.F").flag(c"hidden"));
}

fn relink_pasted_item(mut row: PlanEdit<'_>, group: &CStr, flat: PlanRef<'_>, groups: PlanRef<'_>) {
    if row.view().is(c"kind", c"label") {
        let mut target = row.field(c"target");
        let name = target.view().text(c"type");
        let links = if name.is_empty() {
            flat
        } else {
            DRAWING_GROUPS
                .into_iter()
                .find(|&g| {
                    name == type_for_group(g) || name == g || (name == c"mepRun" && g == c"mepRuns")
                })
                .map_or_else(PlanRef::empty, |g| groups.field(g))
        };
        let id = links.text(target.view().id());
        if !id.is_empty() {
            target.set_text(c"id", id);
        }
    }
    if group == c"dimensions" {
        // Removing an anchor can resize the options list. Reacquire each
        // position in reverse order so surviving dimensions stay aligned.
        for i in (0..row.view().field(c"anchors").count()).rev() {
            let anchor = row.view().field(c"anchors").at(i);
            if anchor.kind() != OBJECT {
                continue;
            }
            let key = if anchor.has(c"w") {
                c"w"
            } else if anchor.has(c"o") {
                c"o"
            } else {
                c"id"
            };
            let links = if key == c"w" {
                groups.field(c"walls")
            } else {
                match anchor.text(c"k").to_bytes() {
                    b"obj" => groups.field(c"objects"),
                    b"open" => groups.field(c"openings"),
                    b"cad" => groups.field(c"cadShapes"),
                    _ => flat,
                }
            };
            let id = links.text(anchor.text(key));
            if id.is_empty() {
                set_dimension_option(&mut row, c"anchors", i, None);
            } else {
                row.field(c"anchors").at(i).set_text(key, id);
            }
        }
    }
    let old = row.view().field(c"host").id();
    if !old.is_empty() {
        let id = groups.field(c"objects").text(old);
        if id.is_empty() {
            row.unset(c"host");
        } else {
            let pos = row.view().xy();
            let mut host = row.field(c"host");
            host.set_text(c"id", id);
            host.set_xy(pos);
        }
    }
}

/// A binding belongs to the longest matching owner ID followed by ':'.
/// Different collections may use the same ID, so keep all matches in
/// collection order. Never split the material slot at a room ID's colon.
fn restore_paint(mut dest: PlanEdit<'_>, src: PlanRef<'_>, groups: PlanRef<'_>) {
    if src.count() == 0 {
        return;
    }
    let mut owners: std::collections::HashMap<&[u8], Vec<&CStr>> = std::collections::HashMap::new();
    let mut longest = 0;
    for links in groups.children() {
        for pair in links.children() {
            let Some(key) = pair.key().filter(|key| !key.is_empty()) else {
                continue;
            };
            longest = longest.max(key.count_bytes());
            owners
                .entry(key.to_bytes())
                .or_default()
                .push(pair.as_text());
        }
    }
    for binding in src.children() {
        let Some(key) = binding.key().map(CStr::to_bytes) else {
            continue;
        };
        let Some((targets, tail)) = key
            .iter()
            .take(longest + 1)
            .enumerate()
            .rev()
            .filter(|&(_, b)| *b == b':')
            .find_map(|(index, _)| {
                owners
                    .get(&key[..index])
                    .map(|targets| (targets, &key[index..]))
            })
        else {
            continue;
        };
        for target in targets {
            if let Ok(name) = CString::new([target.to_bytes(), tail].concat()) {
                dest.copy_value(&name, binding);
            }
        }
    }
}

#[test]
fn pasted_paint_uses_longest_id_in_each_matching_group() {
    let groups = json::Owned::from_bytes(
        br#"{"walls":{"a":"short","a:b":"first"},"objects":{"a:b":"second"}}"#,
    )
    .unwrap();
    let source =
        json::Owned::from_bytes(br#"{"a:b:face@room:1":"blue","a:edge":"trim","unrelated":"no"}"#)
            .unwrap();
    let mut dest = json::Owned::empty_object();
    restore_paint(dest.edit(), source.view(), groups.view());
    assert_eq!(dest.view().count(), 3);
    assert!(dest.view().is(c"first:face@room:1", c"blue"));
    assert!(dest.view().is(c"second:face@room:1", c"blue"));
    assert!(dest.view().is(c"short:edge", c"trim"));
}

#[test]
fn pasted_labels_and_hosts_use_their_own_collections() {
    let groups =
        json::Owned::from_bytes(br#"{"mepRuns":{"id":"duct"},"objects":{"id":"chair"}}"#).unwrap();
    let flat = json::Owned::from_bytes(br#"{"id":"other"}"#).unwrap();
    let mut row = json::Owned::from_bytes(
        br#"{
        "kind":"label","target":{"type":"mepRun","id":"id"},"host":{"id":"id"},"x":30,"y":45
    }"#,
    )
    .unwrap();
    relink_pasted_item(row.edit(), c"annotations", flat.view(), groups.view());
    assert_eq!(row.view().field(c"target").id(), c"duct");
    let host = row.view().field(c"host");
    assert_eq!(host.id(), c"chair");
    assert_eq!((host.num(c"x"), host.num(c"y")), (30., 45.));
}

fn existing_room(
    drawing: PlanRef<'_>,
    level: &CStr,
    tag: PlanRef<'_>,
    delta: V,
) -> Option<PlacedRow> {
    let pos = add(tag.point(c"at"), delta);
    let tags = drawing.field(c"roomTags");
    let index = (0..tags.count()).find(|&i| {
        let row = tags.at(i);
        row.is(c"levelId", level) && dist(row.point(c"at"), pos) < 0.5
    })?;
    Some(PlacedRow {
        group: c"roomTags",
        index,
    })
}

/// Pasting a room back onto itself only changes the selection. Match
/// toggle order, including duplicate tags and promotion of the last row.
fn unchanged_rooms(
    drawing: PlanRef<'_>,
    level: &CStr,
    clip: PlanRef<'_>,
    delta: V,
) -> Option<Vec<PlacedRow>> {
    let tags = clip.field(c"roomTags");
    if !clip.flag(c"roomOnly") || length(delta) >= 0.5 || tags.count() == 0 {
        return None;
    }
    let mut rows = Vec::new();
    for tag in tags.children() {
        let row = existing_room(drawing, level, tag, delta)?;
        if !tag.is(c"levelId", level) || !row.view(drawing).is(c"id", tag.id()) {
            return None;
        }
        if let Some(at) = rows.iter().position(|&r| r == row) {
            rows.swap_remove(at);
        } else if rows.len() < 4096 {
            rows.push(row);
        }
    }
    Some(rows)
}

struct Paste<'a> {
    drawing: PlanEdit<'a>,
    library: PlanRef<'a>,
    clip: PlanRef<'a>,
    level: CString,
    elevation: f64,
    solar: CString,
    same_plan: bool,
    reuse_rooms: bool,
    delta: V,
    aspect: f64,
    ids: json::Owned,
    groups: json::Owned,
    placed: Vec<PlacedRow>,
}

fn frame_owner(groups: PlanRef<'_>, owner: &CStr) -> Option<CString> {
    for (prefix, list) in [(c"wall:", c"walls"), (c"roof:", c"roofPlanes")] {
        if let Some(key) = owner.to_bytes_with_nul().strip_prefix(prefix.to_bytes()) {
            let old = CStr::from_bytes_with_nul(key).ok()?;
            let parents = groups.field(list);
            return parents
                .has(old)
                .then(|| bounded_label(&[prefix, parents.text(old)], 511));
        }
    }
    None
}

fn remap_mount(mut item: PlanEdit<'_>, walls: PlanRef<'_>, delta: V) {
    if !item.view().has(c"elecWall") {
        return;
    }
    let wall = walls.text(item.view().field(c"elecWall").text(c"wall"));
    if wall.is_empty() {
        item.unset(c"elecWall");
        return;
    }
    let mut mount = item.field(c"elecWall");
    mount.set_text(c"wall", wall);
    for end in [c"a", c"b"] {
        mount.set_point(end, add(mount.view().point(end), delta));
    }
}

fn remap_region(mut item: PlanEdit<'_>, walls: PlanRef<'_>) {
    for key in [c"from", c"to"] {
        let mut stop = item.field(key);
        let stem = walls.text(stop.view().text(c"stem"));
        if stem.is_empty() {
            stop.unset(c"stem");
            stop.unset(c"end");
        } else {
            stop.set_text(c"stem", stem);
        }
    }
}

fn shift_clip_wall(mut row: PlanEdit<'_>, mut ids: PlanEdit<'_>, delta: V) {
    for end in [c"a", c"b"] {
        row.set_point(end, add(row.view().point(end), delta));
    }
    if row.view().has(c"curve") {
        let key = bounded_label(&[c"curve:", row.view().field(c"curve").id()], 511);
        if !ids.view().has(&key) {
            ids.set_text(&key, row.view().id());
        }
        let mut curve = row.field(c"curve");
        curve.set_text(c"id", ids.view().text(&key));
        for (key, shift) in [(c"cx", delta.x), (c"cy", delta.y)] {
            curve.set_number(key, curve.view().num(key) + shift);
        }
    }
}

fn adjust_clip_frame(mut item: PlanEdit<'_>, groups: PlanRef<'_>, dy: f64) {
    let owner = frame_owner(groups, item.view().text(c"owner"));
    if let Some(owner) = owner {
        item.set_text(c"owner", &owner);
    } else {
        item.unset(c"owner");
    }
    item.unset(c"planLevelId");
    let mut geometry = item.field(c"g");
    if geometry.view().count() >= 8 {
        for i in [1, 4] {
            let mut value = geometry.at(i);
            value.update_scalar(value.view().scalar_number() + dy);
        }
    }
}

fn adjust_clip_plane(mut item: PlanEdit<'_>, source: PlanRef<'_>, elevation: f64, old: f64) {
    item.set_flag(c"auto", false);
    for key in [c"edited", c"dormerId", c"childCuts"] {
        item.unset(key);
    }
    if !source.has(c"childCuts") && !source.has(c"cutouts") && source.field(c"holes").count() != 0 {
        item.copy_value(c"cutouts", source.field(c"holes"));
    }
    item.unset(c"holes");
    item.set_number(
        c"baseHeight",
        item.view().num(c"baseHeight") + elevation - old,
    );
}

impl Paste<'_> {
    fn wire_end(&self, key: &CStr) -> Option<CString> {
        let id = self.groups.view().field(c"objects").text(key);
        if !id.is_empty() {
            return Some(id.to_owned());
        }
        if key.is_empty() || !self.same_plan || !self.clip.field(c"externalDevices").flag(key) {
            return None;
        }
        let object = self.drawing.view().field(c"objects").find_id(key);
        (object.is(c"levelId", &self.level) && connectable(self.library, object))
            .then(|| key.to_owned())
    }

    fn remember(&mut self, row: PlacedRow) -> bool {
        if self.placed.len() >= 4096 {
            return false;
        }
        self.placed.push(row);
        true
    }

    fn append(&mut self, group: &'static CStr, source: PlanRef<'_>) -> Option<PlacedRow> {
        let list = group
            .to_bytes_with_nul()
            .strip_prefix(b"terrain.")
            .and_then(|b| CStr::from_bytes_with_nul(b).ok())
            .unwrap_or(group);
        let terrain = terrain_group(list);
        let mut parent = if terrain {
            prepare_terrain(&mut self.drawing, self.library.field(c"site"));
            self.drawing.field(c"terrain")
        } else {
            self.drawing.reborrow()
        };
        let level = (!terrain && source.has(c"levelId")).then_some(self.level.as_c_str());
        let index = parent.view().field(list).count();
        let mut item = parent.append_entity(list, level);
        if item.view().is_null() {
            return None;
        }
        let id = item.view().id();
        self.ids.edit().set_text(source.id(), id);
        self.groups.edit().field(group).set_text(source.id(), id);
        for field in source.children() {
            let key = field.key()?;
            if key != c"id" && key != c"levelId" {
                item.copy_value(key, field);
            }
        }
        Some(PlacedRow { group: list, index })
    }

    fn rebase(&mut self, row: PlacedRow, source: PlanRef<'_>) {
        let groups = self.groups.view();
        let walls = groups.field(c"walls");
        remap_mount(row.edit(self.drawing.reborrow()), walls, self.delta);
        match row.group.to_bytes() {
            b"cameras" => paste_camera(self.drawing.reborrow(), row.index, source),
            b"sunAngles" => row
                .edit(self.drawing.reborrow())
                .set_text(c"levelId", &self.solar),
            b"framingMembers" | b"roofPlanes" => {
                let old = self
                    .drawing
                    .view()
                    .field(c"levels")
                    .find_id(source.text(c"levelId"))
                    .num(c"elevation");
                let item = row.edit(self.drawing.reborrow());
                if row.group == c"framingMembers" {
                    adjust_clip_frame(item, groups, self.elevation - old);
                } else {
                    let base = self.clip.field(c"roofElevations").number(source.id(), old);
                    adjust_clip_plane(item, source, self.elevation, base);
                }
            }
            b"mepRuns" => row.edit(self.drawing.reborrow()).unset(c"auto"),
            b"gableLines" => {
                relink_gable_openings(row.edit(self.drawing.reborrow()), groups.field(c"openings"));
            }
            _ => {}
        }
        let planes = groups.field(c"roofPlanes");
        if source.has(c"planeId") && planes.has(source.text(c"planeId")) {
            row.edit(self.drawing.reborrow())
                .set_text(c"planeId", planes.text(source.text(c"planeId")));
        }
        if row.group == c"wallRegions" {
            remap_region(row.edit(self.drawing.reborrow()), walls);
        }
    }

    fn translate_body(&mut self, row: PlacedRow) {
        let plan = self.drawing.view();
        let change = ItemTransform::resolve(self.library, plan, row.view(plan));
        change.apply(
            row.edit(self.drawing.reborrow()),
            Transform {
                delta: self.delta,
                ..Default::default()
            },
        );
    }

    fn translate(&mut self, row: PlacedRow, height: &HeightQuery<'_>) -> bool {
        let plan = self.drawing.view();
        let item = row.view(plan);
        let delta = self.delta;
        if item.has(c"position") && item.has(c"target") {
            let Some(change) =
                CameraMove::between(item, 0, sub(V::default(), delta), V::default(), false)
            else {
                return false;
            };
            let adjustment = change.prepare(self.library, plan, item, self.aspect, height);
            adjustment.apply(row.edit(self.drawing.reborrow()));
            return true;
        }
        match ItemShift::resolve(plan, item, delta, 0, V::default()) {
            None => return false,
            // Pasted walls are handled before ordinary shapes. A non-wall
            // must never resize an existing wall through a matching id.
            Some(ItemShift::Wall(..)) => return false,
            Some(ItemShift::Detach) => row.edit(self.drawing.reborrow()).unset(c"wallId"),
            Some(ItemShift::Body) => {
                if item.has(c"baseA") && item.has(c"outline") {
                    let parent = (row.group == c"roofPlanes"
                        && plan.field(c"roofPlanes").find_id(item.id()).same_node(item))
                    .then(|| item.id().to_owned());
                    if mark_edited_plane(row.edit(self.drawing.reborrow())) {
                        self.drawing.field(c"settings").set_flag(c"autoRoof", false);
                    }
                    // Roof planes are inserted before skylights and dormers.
                    // Their new children will be offset when their turn comes.
                    if let Some(id) = parent {
                        move_roof_children(
                            self.drawing.reborrow(),
                            &id,
                            Transform {
                                delta,
                                ..Default::default()
                            },
                            |_| false,
                        );
                    }
                }
            }
            Some(change) => return change.apply(row.edit(self.drawing.reborrow())),
        }
        self.translate_body(row);
        true
    }

    fn position(
        &mut self,
        row: PlacedRow,
        source: PlanRef<'_>,
        wire: Option<[CString; 2]>,
        height: &HeightQuery<'_>,
    ) -> bool {
        let plan = self.drawing.view();
        let item = row.view(plan);
        if row.group == c"dimensions" {
            detach_automatic_dimension(row.edit(self.drawing.reborrow()));
            self.translate_body(row);
        } else if item.has(c"wallId") {
            let host = item.text(c"wallId");
            let wall = self.groups.view().field(c"walls").text(host);
            if item.has(c"n") || item.has(c"at") {
                let mut part = row.edit(self.drawing.reborrow());
                if wall.is_empty() {
                    part.unset(c"wallId");
                } else {
                    part.set_text(c"wallId", wall);
                }
                self.translate_body(row);
            } else if !wall.is_empty() {
                row.edit(self.drawing.reborrow()).set_text(c"wallId", wall);
            } else if row.group == c"openings" {
                let center = self.clip.field(c"openingCenters").field(source.id());
                if center.is_null() {
                    return false;
                }
                let target = add(center.xy(), self.delta);
                let Some(fit) = dragged_opening(plan, item, &self.level, target, true) else {
                    return false;
                };
                fit.apply(row.edit(self.drawing.reborrow()));
            } else {
                return plan
                    .field(c"walls")
                    .find_id(host)
                    .is(c"levelId", &self.level)
                    && self.translate(row, height);
            }
        } else if let Some([from, to]) = wire {
            let mut part = row.edit(self.drawing.reborrow());
            part.set_text(c"from", &from);
            part.set_text(c"to", &to);
        } else if row.group == c"walls" {
            shift_clip_wall(
                row.edit(self.drawing.reborrow()),
                self.ids.edit(),
                self.delta,
            );
        } else if row.group == c"roomTags"
            && plan.field(c"roomTags").find_id(item.id()).same_node(item)
        {
            self.translate_body(row);
        } else {
            return self.translate(row, height);
        }
        true
    }

    fn insert(
        &mut self,
        group: &'static CStr,
        source: PlanRef<'_>,
        height: &HeightQuery<'_>,
    ) -> bool {
        let wire = if group == c"wires" {
            let Some(from) = self.wire_end(source.text(c"from")) else {
                return true;
            };
            let Some(to) = self.wire_end(source.text(c"to")) else {
                return true;
            };
            Some([from, to])
        } else {
            None
        };
        if self.reuse_rooms && group == c"roomTags" {
            let plan = self.drawing.view();
            if let Some(row) = existing_room(plan, &self.level, source, self.delta) {
                self.groups
                    .edit()
                    .field(group)
                    .set_text(source.id(), row.view(plan).id());
                return self.placed.contains(&row) || self.remember(row);
            }
        }
        let Some(row) = self.append(group, source) else {
            return false;
        };
        self.rebase(row, source);
        let ok = self.position(row, source, wire, height);
        let layer = self
            .clip
            .field(c"objectLayers")
            .field(group)
            .text(source.id());
        if !layer.is_empty() {
            let plan = self.drawing.view();
            let base = group_layer_name(self.library, plan, row.group, row.view(plan));
            let override_name = (base != layer).then_some(layer);
            set_row_layer(&mut self.drawing, row.group, row.index, override_name);
        }
        ok && self.remember(row)
    }

    fn finish(mut self, height: &HeightQuery<'_>) -> Option<Vec<PlacedRow>> {
        for group in [c"walls", c"objects", c"roofPlanes", c"openings"] {
            self.groups.edit().ensure_object(group);
        }
        let ok = DRAWING_GROUPS.into_iter().all(|group| {
            self.groups.edit().ensure_object(group);
            let rows = self.clip.field(group);
            rows.children()
                .all(|source| self.insert(group, source, height))
        });
        // Resolve forward references only after all available IDs are known.
        // The enclosing editor command owns rollback on failure.
        for &row in &self.placed {
            relink_pasted_item(
                row.edit(self.drawing.reborrow()),
                row.group,
                self.ids.view(),
                self.groups.view(),
            );
        }
        restore_paint(
            self.drawing.field(c"materials"),
            self.clip.field(c"materials"),
            self.groups.view(),
        );
        if ok && self.same_plan {
            restore_light_states(
                self.drawing.reborrow(),
                self.clip,
                self.groups.view().field(c"objects"),
            );
        }
        ok.then_some(self.placed)
    }
}

type HeightQuery<'a> = dyn Fn(PlanRef<'_>, PlanRef<'_>, V) -> f64 + 'a;

#[derive(Clone, Copy)]
struct PasteTarget {
    level: i32,
    instance: u32,
    aspect: f64,
    delta: V,
    reuse_rooms: bool,
}

impl PasteTarget {
    fn apply(
        self,
        mut drawing: PlanEdit<'_>,
        library: PlanRef<'_>,
        source: PlanEdit<'_>,
        height: &HeightQuery<'_>,
    ) -> Option<Vec<PlacedRow>> {
        let same_plan = source.view().num(c"instance") == self.instance as f64;
        let mut working;
        let mut payload = if same_plan && !source.view().flag(c"cut") {
            source
        } else {
            working = source.view().duplicate()?;
            if working.view().flag(c"cut") {
                let destination = if same_plan {
                    drawing.view()
                } else {
                    PlanRef::empty()
                };
                prepare_copied_ids(working.edit(), destination);
            }
            working.edit()
        };
        if !paste_assets(
            drawing.reborrow(),
            payload.reborrow(),
            library,
            self.instance,
        ) {
            return None;
        }
        let floor = drawing.view().field(c"levels").at(self.level);
        let level = floor.id().to_owned();
        let elevation = floor.num(c"elevation");
        let solar = solar_floor(drawing.view(), floor.as_ptr().cast_mut())
            .id()
            .to_owned();
        Paste {
            drawing,
            library,
            clip: payload.view(),
            level,
            elevation,
            solar,
            same_plan,
            reuse_rooms: self.reuse_rooms,
            delta: self.delta,
            aspect: self.aspect,
            ids: json::Owned::empty_object(),
            groups: json::Owned::empty_object(),
            placed: Vec::new(),
        }
        .finish(height)
    }
}

/// # Safety
/// The editor owns its drawing exclusively. The source must be separate
/// from it and from every library used during this synchronous paste.
pub(crate) unsafe fn paste_entities(
    source: PlanEdit<'_>,
    delta: V,
    reuse_rooms: bool,
) -> Option<Vec<PlacedRow>> {
    if !on_editor_thread() || source.view().is_null() {
        return None;
    }
    let editor = app();
    let doc = editor.doc.get();
    if doc.plan.is_null() {
        return None;
    }
    let destination = PasteTarget {
        instance: doc.instance,
        level: editor.level.get(),
        aspect: camera_aspect(),
        delta,
        reuse_rooms,
    };
    editor.clear_selection();
    // SAFETY: the editor retains its cache throughout this synchronous
    // operation. Sampling finishes before each camera is edited.
    let rows = destination.apply(
        unsafe { PlanEdit::from_raw(doc.plan) },
        unsafe { PlanRef::from_raw(scene_library().data) },
        source,
        &|drawing, floor, pos| unsafe { walking_height(drawing, floor, pos) },
    )?;
    // The drawing and clipboard loans have ended before publishing any identity.
    if !unsafe { select_placed(&rows) } {
        editor.clear_selection();
        return None;
    }
    Some(rows)
}

/// # Safety
/// The editor holds the active drawing, clipboard, catalog and room graph
/// until the paste finishes. No callback may switch documents during it.
#[no_mangle]
pub unsafe extern "C" fn paste_selection(delta: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let clip = unsafe { PlanRef::from_raw(editor.clipboard.get()) };
    let level = drawing.field(c"levels").at(editor.level.get());
    if let Some(rows) = unchanged_rooms(drawing, level.id(), clip, delta) {
        editor.clear_selection();
        return unsafe { select_placed(&rows) };
    }
    let source = unsafe { PlanEdit::from_raw(editor.clipboard.get()) };
    if unsafe { paste_entities(source, delta, true) }.is_none() {
        return false;
    }
    WallMotion::Paste.apply(
        unsafe { PlanEdit::from_raw(plan()) },
        unsafe { PlanRef::from_raw(scene_library().data) },
        WallGroup::Selected,
    );
    true
}

/// # Safety
/// The active clipboard and drawing must be separate and editable on
/// the scene's owning thread for this entire operation.
#[no_mangle]
pub unsafe extern "C" fn paste_copy(delta: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    unsafe { paste_entities(PlanEdit::from_raw(app().clipboard.get()), delta, false) }.is_some()
}

#[cfg(test)]
mod paste_tests {
    use super::*;

    fn target() -> PasteTarget {
        PasteTarget {
            level: 0,
            instance: 8,
            aspect: 1.5,
            delta: v(7., 9.),
            reuse_rooms: true,
        }
    }

    #[test]
    fn pasting_relinks_wires_and_layers_without_changing_the_foreign_clipboard() {
        let mut clip = json::Owned::from_bytes(
            br#"{
            "instance":6,
            "objects":[{"id":"a","levelId":"lower"},{"id":"b","levelId":"lower"}],
            "wires":[{"from":"b","to":"a"},{"from":"a","to":"missing"}],
            "terrain.points":[{"id":"mark","x":1,"y":2}],
            "objectLayers":{"terrain.points":{"mark":"user:survey"}}
        }"#,
        )
        .unwrap();
        let original = clip.view().stamp(0);
        let mut plan =
            json::Owned::from_bytes(br#"{"levels":[{"id":"upper","elevation":125}]}"#).unwrap();
        let rows = target()
            .apply(plan.edit(), PlanRef::empty(), clip.edit(), &|_, _, _| 0.)
            .unwrap();
        assert_eq!(clip.view().stamp(0), original);
        std::mem::drop(clip);
        assert_eq!(rows.len(), 4);
        let drawing = plan.view();
        assert!(rows[0].view(drawing).is(c"levelId", c"upper"));
        let wire = rows[2].view(drawing);
        assert!(wire.is(c"from", rows[1].view(drawing).id()));
        assert!(wire.is(c"to", rows[0].view(drawing).id()));
        assert_eq!(drawing.field(c"wires").count(), 1);
        let point = rows[3].view(drawing);
        assert_eq!(rows[3].group, c"points");
        assert_eq!(
            assigned_layer(drawing, c"points", point, None),
            Some(c"user:survey")
        );
    }

    #[test]
    fn room_only_paste_checks_the_floor_and_keeps_duplicate_toggle_order() {
        let drawing = json::Owned::from_bytes(
            br#"{"roomTags":[
            {"id":"a","levelId":"f","at":{"x":1}},
            {"id":"b","levelId":"f","at":{"x":2}},
            {"id":"c","levelId":"f","at":{"x":3}}
        ]}"#,
        )
        .unwrap();
        let mut clip = drawing.view().duplicate().unwrap();
        clip.edit().set_flag(c"roomOnly", true);
        let first = drawing.view().field(c"roomTags").at(0).duplicate().unwrap();
        clip.edit().field(c"roomTags").append_owned(first);
        let rooms = |level, dx| unchanged_rooms(drawing.view(), level, clip.view(), v(dx, 0.));
        let order = rooms(c"f", 0.)
            .unwrap()
            .into_iter()
            .map(|r| r.index)
            .collect::<Vec<_>>();
        assert_eq!(order, [2, 1]);
        assert!(rooms(c"f", 0.5).is_none());
        assert!(rooms(c"upper", 0.).is_none());
    }

    #[test]
    fn malformed_destination_does_not_publish_a_nonexistent_row() {
        let mut plan = json::Owned::from_bytes(br#"{"walls":{"old":1}}"#).unwrap();
        let mut clip = json::Owned::from_bytes(br#"{"walls":[{"id":"a"}]}"#).unwrap();
        assert!(target()
            .apply(plan.edit(), PlanRef::empty(), clip.edit(), &|_, _, _| 0.)
            .is_none());
        assert_eq!(plan.view().field(c"walls").num(c"old"), 1.);
    }
}
