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

#[no_mangle]
pub unsafe extern "C" fn clip_appearance(
    clip: *mut Json,
    group: *mut i8,
    source: *mut Json,
    target: *mut Json,
) {
    let p: *mut Json = plan();
    let src: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let materials: *mut Json = get(clip, c"materials".as_ptr().cast_mut());
    let layer: *mut i8 = object_layer(p, source, null_mut::<i8>());
    if !layer.is_null() {
        setstr(
            ensure(
                ensure(clip, c"objectLayers".as_ptr().cast_mut(), OBJECT),
                group,
                OBJECT,
            ),
            id(target),
            layer,
        );
    }
    let n: usize = strlen(id(source));
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(src) {
            {
                let m: *mut Json = at(src, j);
                if n == 0
                    || (*m).key.is_null()
                    || strncmp((*m).key, id(source), n) != 0
                    || (*(*m).key.offset(n as isize) as i32) != 58
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let slot: *mut i8 = (*m).key.offset(n as isize).offset(1isize);
                if strcmp(group, c"walls".as_ptr().cast_mut()) == 0
                    && (strncmp(slot, c"left@".as_ptr().cast_mut(), 5usize) == 0
                        || strncmp(slot, c"right@".as_ptr().cast_mut(), 6usize) == 0)
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(id(source), id(target)) == 0 {
                    put(materials, (*m).key, copy(m));
                } else {
                    let size: usize = strlen(id(target)) + strlen(slot) + 2usize;
                    let key: *mut i8 = (resize(null_mut::<c_void>(), size) as *mut i8);
                    snprintf(key, size, c"%s:%s".as_ptr().cast_mut(), id(target), slot);
                    put(materials, key, copy(m));
                    free(key as *mut c_void);
                }
            }
            j += 1;
        }
    }
}

unsafe fn endpoints_selected(p: *mut Json, wire: *mut Json) -> bool {
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    return (selected(find_id(items, text(wire, c"from".as_ptr().cast_mut()))) as i32) != 0
        && (selected(find_id(items, text(wire, c"to".as_ptr().cast_mut()))) as i32) != 0;
}

// A connection cannot be re-created without both ends. A finish belongs
// to the wall it covers. Never cut an item that would be lost on paste.

#[no_mangle]
pub unsafe extern "C" fn can_copy_items(command: i32) -> bool {
    let p: *mut Json = plan();
    let label: *mut Json = living_label();
    let terrain: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                if command == COPY_IN_PLACE
                    && ((!get(o, c"thickness".as_ptr().cast_mut()).is_null()
                        && !get(o, c"a".as_ptr().cast_mut()).is_null()
                        && find_id(get(p, c"walls".as_ptr().cast_mut()), id(o)) == o)
                        || (!get(o, c"pts".as_ptr().cast_mut()).is_null()
                            && !get(o, c"style".as_ptr().cast_mut()).is_null()
                            && find_id(get(p, c"fences".as_ptr().cast_mut()), id(o)) == o))
                {
                    return false;
                }
                let mut can: bool = !o.is_null()
                    && (*o).kind == OBJECT
                    && o != terrain
                    && o != label
                    && o != get(p, c"foundation".as_ptr().cast_mut())
                    && get(o, c"dormerId".as_ptr().cast_mut()).is_null();
                if (can as i32) != 0
                    && !get(o, c"s0".as_ptr().cast_mut()).is_null()
                    && !get(o, c"wallId".as_ptr().cast_mut()).is_null()
                {
                    can = selected(host(p, o));
                }
                if (can as i32) != 0
                    && (*text(o, c"from".as_ptr().cast_mut()) as i32) != 0
                    && (*text(o, c"to".as_ptr().cast_mut()) as i32) != 0
                {
                    can = endpoints_selected(p, o);
                }
                if !can && command == CUT {
                    return false;
                }
                {
                    let place = &raw mut any;
                    *place = ((*place as i32) | (can as i32)) != 0;
                    *place
                };
                if (any as i32) != 0 && command == COPY_ITEM {
                    return true;
                }
            }
            i += 1;
        }
    }
    return any;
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

#[no_mangle]
pub unsafe extern "C" fn selection_clip(cutting: bool) -> *mut Json {
    let clip: *mut Json = node(OBJECT);
    let p: *mut Json = plan();
    put(clip, c"materials".as_ptr().cast_mut(), node(OBJECT));
    setnum(
        clip,
        c"instance".as_ptr().cast_mut(),
        app().doc.get().instance as f64,
    );
    {
        let mut g: i32 = 0;
        'cycle1: while (g < (DRAWING_GROUPS.len() as i32)) {
            {
                let a: *mut Json = property(p, DRAWING_GROUPS[g as usize].as_ptr().cast_mut());
                let out: *mut Json = put(
                    clip,
                    DRAWING_GROUPS[g as usize].as_ptr().cast_mut(),
                    node(ARRAY),
                );
                if DRAWING_GROUPS[g as usize] == c"wires" {
                    {
                        g += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            let mut take: bool = (selected(o) as i32) != 0
                                && get(o, c"dormerId".as_ptr().cast_mut()).is_null();
                            if counter_item(
                                PlanRef::from_raw(scene_library().data),
                                PlanRef::from_raw(o),
                            ) && (*id(get(o, c"host".as_ptr().cast_mut())) as i32) != 0
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"objects".as_ptr().cast_mut()),
                                            id(get(o, c"host".as_ptr().cast_mut())),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if DRAWING_GROUPS[g as usize] == c"framingMembers"
                                && strncmp(
                                    text(o, c"owner".as_ptr().cast_mut()),
                                    c"wall:".as_ptr().cast_mut(),
                                    5usize,
                                ) == 0
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"walls".as_ptr().cast_mut()),
                                            text(o, c"owner".as_ptr().cast_mut()).offset(5isize),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if DRAWING_GROUPS[g as usize] == c"wallRegions" {
                                take = selected(host(p, o));
                            } else if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32) | (selected(host(p, o)) as i32)) != 0;
                                    *place
                                };
                            }
                            if (cutting as i32) != 0
                                && !get(o, c"elecWall".as_ptr().cast_mut()).is_null()
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"walls".as_ptr().cast_mut()),
                                            text(
                                                get(o, c"elecWall".as_ptr().cast_mut()),
                                                c"wall".as_ptr().cast_mut(),
                                            ),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if (cutting as i32) != 0
                                && (DRAWING_GROUPS[g as usize] == c"dormers"
                                    || DRAWING_GROUPS[g as usize] == c"skylights")
                                && (*text(o, c"planeId".as_ptr().cast_mut()) as i32) != 0
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"roofPlanes".as_ptr().cast_mut()),
                                            text(o, c"planeId".as_ptr().cast_mut()),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if !take {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            push(out, copy(o));
                            if DRAWING_GROUPS[g as usize] == c"openings" && !host(p, o).is_null() {
                                setpt(
                                    ensure(clip, c"openingCenters".as_ptr().cast_mut(), OBJECT),
                                    id(o),
                                    along(host(p, o), num(o, c"offset".as_ptr().cast_mut())),
                                );
                            }
                            if DRAWING_GROUPS[g as usize] == c"roofPlanes" {
                                setnum(
                                    ensure(clip, c"roofElevations".as_ptr().cast_mut(), OBJECT),
                                    id(o),
                                    num(
                                        find_id(
                                            get(p, c"levels".as_ptr().cast_mut()),
                                            text(o, c"levelId".as_ptr().cast_mut()),
                                        ),
                                        c"elevation".as_ptr().cast_mut(),
                                    ),
                                );
                            }
                            clip_appearance(
                                clip,
                                DRAWING_GROUPS[g as usize].as_ptr().cast_mut(),
                                o,
                                o,
                            );
                        }
                        i += 1;
                    }
                }
            }
            g += 1;
        }
    }
    clip_devices(clip, p, cutting);
    copy_room_walls(clip);
    if cutting {
        setbool(clip, c"cut".as_ptr().cast_mut(), true);
    } else {
        prepare_copied_ids(PlanEdit::from_raw(clip), PlanRef::empty());
    }
    if !pack_assets(
        PlanEdit::from_raw(clip),
        PlanRef::from_raw(p),
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(app().catalog.get()),
    ) {
        drop(clip);
        notice(wide_ptr!(
            "Some definitions are missing or the selection exceeds a plan resource limit."
        ));
        return null_mut::<Json>();
    }
    if !app().preview_member.get().is_null() && (selected(app().preview_member.get()) as i32) != 0 {
        push(
            ensure(clip, c"framingMembers".as_ptr().cast_mut(), ARRAY),
            copy(app().preview_member.get()),
        );
    }
    let mut total: i32 = 0;
    {
        let mut i: i32 = 0;
        while (i < (DRAWING_GROUPS.len() as i32)) {
            total += count(get(clip, DRAWING_GROUPS[i as usize].as_ptr().cast_mut()));
            i += 1;
        }
    }
    if (total > 0
        && total <= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1)
    {
        let payload: *mut i8 = encode(clip);
        if !payload.is_null() {
            free(payload as *mut c_void);
            return clip;
        }
        notice(wide_ptr!(
            "The selection and its definitions exceed the clipboard limit."
        ));
        drop(clip);
        return null_mut::<Json>();
    }
    if total > 0 {
        notice(wide_ptr!(
            "The selection with its attached items exceeds 4,096 objects."
        ));
    }
    drop(clip);
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn clear_clipboard() {
    drop(app().clipboard.take());
    free(app().paste.take().points.cast());
}

#[no_mangle]
pub unsafe extern "C" fn copy_selection(cutting: bool) -> bool {
    let clip: *mut Json = selection_clip(cutting);
    if clip.is_null() {
        return false;
    }
    clear_clipboard();
    app().clipboard.set(clip);
    trace_clipboard(app().paste.as_ptr());
    return true;
}

#[no_mangle]
pub extern "C" fn object_group_name(index: i32) -> *mut i8 {
    DRAWING_GROUPS
        .get(index as usize)
        .map_or(null_mut(), |group| group.as_ptr().cast_mut())
}

#[no_mangle]
pub unsafe extern "C" fn erase_group_item(group: *mut i8, o: *mut Json) {
    if strcmp(group, c"roofPlanes".as_ptr().cast_mut()) == 0 {
        if flag(o, c"auto".as_ptr().cast_mut()) {
            setbool(settings(plan()), c"autoRoof".as_ptr().cast_mut(), false);
        }
        let mut keys: [*mut i8; 2] = [
            c"dormers".as_ptr().cast_mut(),
            c"skylights".as_ptr().cast_mut(),
        ];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let items: *mut Json = get(plan(), keys[k as usize]);
                    {
                        let mut j: i32 = count(items) - 1;
                        while j >= 0 {
                            if is(at(items, j), c"planeId".as_ptr().cast_mut(), id(o)) {
                                erase(plan(), at(items, j));
                            }
                            j -= 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    erase(plan(), o);
}

#[no_mangle]
pub unsafe extern "C" fn erase_selection() {
    let shadows: *mut Json = get(plan(), c"sunShadows".as_ptr().cast_mut());
    {
        let mut i: i32 = count(shadows) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(shadows, i);
                if selected(o) {
                    toggle_selection(o);
                    remove_at(shadows, i);
                }
            }
            i -= 1;
        }
    }
    let label: *mut Json = living_label();
    if (selected(label) as i32) != 0 && !item_locked(label) {
        setbool(label, c"hidden".as_ptr().cast_mut(), true);
    }
    {
        let mut g: i32 = ((DRAWING_GROUPS.len() as i32) - 1);
        while g >= 0 {
            {
                let a: *mut Json = property(plan(), DRAWING_GROUPS[g as usize].as_ptr().cast_mut());
                {
                    let mut i: i32 = count(a) - 1;
                    'cycle3: while i >= 0 {
                        {
                            let o: *mut Json = at(a, i);
                            if o.is_null() || !selected(o) {
                                {
                                    i -= 1;
                                    continue 'cycle3;
                                }
                            }
                            toggle_selection(o);
                            erase_group_item(DRAWING_GROUPS[g as usize].as_ptr().cast_mut(), o);
                        }
                        i -= 1;
                    }
                }
            }
            g -= 1;
        }
    }
    if selected(get(plan(), c"terrain".as_ptr().cast_mut())) {
        unset(
            get(plan(), c"materials".as_ptr().cast_mut()),
            c"terrain:surface".as_ptr().cast_mut(),
        );
        unset(
            get(plan(), c"materials".as_ptr().cast_mut()),
            c"terrain:skirt".as_ptr().cast_mut(),
        );
        unset(plan(), c"terrain".as_ptr().cast_mut());
    }
    select_one(null_mut::<Json>());
}

unsafe fn existing_room(tag: *mut Json, delta: V) -> *mut Json {
    let pos: V = add(pt(tag, c"at".as_ptr().cast_mut()), delta);
    let tags: *mut Json = get(plan(), c"roomTags".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(tags) {
            {
                let o: *mut Json = at(tags, i);
                if ((here(o) as i32) != 0 && dist(pt(o, c"at".as_ptr().cast_mut()), pos) < 0.5f64) {
                    return o;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn paste_selection(delta: V) -> bool {
    if ((flag(app().clipboard.get(), c"roomOnly".as_ptr().cast_mut()) as i32) != 0
        && length(delta) < 0.5f64)
    {
        let tags: *mut Json = get(app().clipboard.get(), c"roomTags".as_ptr().cast_mut());
        let mut same: bool = count(tags) > 0;
        {
            let mut i: i32 = 0;
            while i < count(tags) {
                {
                    let o: *mut Json = at(tags, i);
                    if !here(o) || !is(existing_room(o, delta), c"id".as_ptr().cast_mut(), id(o)) {
                        same = false;
                    }
                }
                i += 1;
            }
        }
        if same {
            select_one(null_mut::<Json>());
            {
                let mut i: i32 = 0;
                while i < count(tags) {
                    toggle_selection(existing_room(at(tags, i), delta));
                    i += 1;
                }
            }
            return true;
        }
    }
    if !paste_entities(delta, true) {
        return false;
    }
    WallMotion::Paste.apply(
        PlanEdit::from_raw(plan()),
        PlanRef::from_raw(scene_library().data),
        WallGroup::Selected,
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn paste_copy(delta: V) -> bool {
    return paste_entities(delta, false);
}

unsafe fn wire_end(clip: *mut Json, items: *mut Json, key: *mut i8) -> *mut i8 {
    let replacement: *mut i8 = text(items, key);
    if (*replacement) != 0 {
        return replacement;
    }
    if num(clip, c"instance".as_ptr().cast_mut()) != (app().doc.get().instance as f64)
        || !flag(get(clip, c"externalDevices".as_ptr().cast_mut()), key)
    {
        return c"".as_ptr().cast_mut();
    }
    let o: *mut Json = find_id(get(plan(), c"objects".as_ptr().cast_mut()), key);
    return if (here(o) as i32) != 0 && (device_connectable(o) as i32) != 0 {
        key
    } else {
        c"".as_ptr().cast_mut()
    };
}

unsafe fn paste_entities(delta: V, reuse_rooms: bool) -> bool {
    let p: *mut Json = plan();
    let mut clip: *mut Json = app().clipboard.get();
    let map: *mut Json = node(OBJECT);
    let typed: *mut Json = node(OBJECT);
    let walls: *mut Json = ensure(typed, c"walls".as_ptr().cast_mut(), OBJECT);
    let items: *mut Json = ensure(typed, c"objects".as_ptr().cast_mut(), OBJECT);
    let planes: *mut Json = ensure(typed, c"roofPlanes".as_ptr().cast_mut(), OBJECT);
    let openings: *mut Json = ensure(typed, c"openings".as_ptr().cast_mut(), OBJECT);
    select_one(null_mut::<Json>());
    let same_plan: bool =
        num(clip, c"instance".as_ptr().cast_mut()) == (app().doc.get().instance as f64);
    let working: *mut Json = (if (same_plan as i32) != 0 && !flag(clip, c"cut".as_ptr().cast_mut())
    {
        null_mut::<Json>()
    } else {
        copy(clip)
    });
    if !working.is_null() {
        clip = working;
        if flag(clip, c"cut".as_ptr().cast_mut()) {
            let destination = if same_plan {
                PlanRef::from_raw(p)
            } else {
                PlanRef::empty()
            };
            prepare_copied_ids(PlanEdit::from_raw(clip), destination);
        }
    }
    let mut ok = paste_assets(
        PlanEdit::from_raw(p),
        PlanEdit::from_raw(clip),
        PlanRef::from_raw(scene_library().data),
        app().doc.get().instance,
    );
    {
        let mut g: i32 = 0;
        while (g < (DRAWING_GROUPS.len() as i32) && (ok as i32) != 0) {
            {
                let src: *mut Json = get(clip, DRAWING_GROUPS[g as usize].as_ptr().cast_mut());
                let ids: *mut Json = ensure(
                    typed,
                    DRAWING_GROUPS[g as usize].as_ptr().cast_mut(),
                    OBJECT,
                );
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(src) {
                        {
                            let o: *mut Json = at(src, i);
                            let mut from: *mut i8 = null_mut::<i8>();
                            let mut to: *mut i8 = null_mut::<i8>();
                            if DRAWING_GROUPS[g as usize] == c"wires" {
                                from = wire_end(clip, items, text(o, c"from".as_ptr().cast_mut()));
                                to = wire_end(clip, items, text(o, c"to".as_ptr().cast_mut()));
                                if (*from) == 0 || (*to) == 0 {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            if (reuse_rooms as i32) != 0
                                && DRAWING_GROUPS[g as usize] == c"roomTags"
                            {
                                let existing: *mut Json = existing_room(o, delta);
                                if !existing.is_null() {
                                    setstr(ids, id(o), id(existing));
                                    if !selected(existing) && !toggle_selection(existing) {
                                        ok = false;
                                        break 'cycle2;
                                    }
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            let c: *mut Json = (if strncmp(
                                DRAWING_GROUPS[g as usize].as_ptr().cast_mut(),
                                c"terrain.".as_ptr().cast_mut(),
                                8usize,
                            ) == 0
                            {
                                create(
                                    terrain_edit(),
                                    DRAWING_GROUPS[g as usize]
                                        .as_ptr()
                                        .cast_mut()
                                        .offset(8isize),
                                    null_mut::<i8>(),
                                )
                            } else {
                                create(
                                    p,
                                    DRAWING_GROUPS[g as usize].as_ptr().cast_mut(),
                                    if !get(o, c"levelId".as_ptr().cast_mut()).is_null() {
                                        level_id()
                                    } else {
                                        null_mut::<i8>()
                                    },
                                )
                            });
                            setstr(map, id(o), id(c));
                            setstr(ids, id(o), id(c));
                            {
                                let mut k: i32 = 0;
                                while k < count(o) {
                                    {
                                        let a: *mut Json = at(o, k);
                                        if !(strcmp((*a).key, c"id".as_ptr().cast_mut()) == 0)
                                            && !(strcmp((*a).key, c"levelId".as_ptr().cast_mut())
                                                == 0)
                                        {
                                            put(c, (*a).key, copy(a));
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if !get(c, c"elecWall".as_ptr().cast_mut()).is_null() {
                                let mount: *mut Json = get(c, c"elecWall".as_ptr().cast_mut());
                                let wall: *mut i8 =
                                    text(walls, text(mount, c"wall".as_ptr().cast_mut()));
                                if (*wall) != 0 {
                                    setstr(mount, c"wall".as_ptr().cast_mut(), wall);
                                    setpt(
                                        mount,
                                        c"a".as_ptr().cast_mut(),
                                        add(pt(mount, c"a".as_ptr().cast_mut()), delta),
                                    );
                                    setpt(
                                        mount,
                                        c"b".as_ptr().cast_mut(),
                                        add(pt(mount, c"b".as_ptr().cast_mut()), delta),
                                    );
                                } else {
                                    unset(c, c"elecWall".as_ptr().cast_mut());
                                }
                            }
                            if DRAWING_GROUPS[g as usize] == c"cameras" {
                                camera_paste(p, c, o);
                            }
                            if DRAWING_GROUPS[g as usize] == c"sunAngles" {
                                setstr(
                                    c,
                                    c"levelId".as_ptr().cast_mut(),
                                    solar_level(p, floor_data()),
                                );
                            }
                            if DRAWING_GROUPS[g as usize] == c"framingMembers" {
                                let owner: *mut i8 = text(o, c"owner".as_ptr().cast_mut());
                                let key: *mut i8 = strchr(owner, 58);
                                let owner_kind: i32 = group_id(owner);
                                let parents: *mut Json = if owner_kind == FRAME_WALL {
                                    walls
                                } else {
                                    (if owner_kind == FRAME_ROOF {
                                        planes
                                    } else {
                                        null_mut::<Json>()
                                    })
                                };
                                if !key.is_null() && !get(parents, key.offset(1isize)).is_null() {
                                    let mut buf: [i8; 512] = [0; 512];
                                    snprintf(
                                        &raw mut buf as *mut i8,
                                        size_of::<[i8; 512]>(),
                                        c"%s:%s".as_ptr().cast_mut(),
                                        frame_group(owner_kind),
                                        text(parents, key.offset(1isize)),
                                    );
                                    setstr(
                                        c,
                                        c"owner".as_ptr().cast_mut(),
                                        &raw mut buf as *mut i8,
                                    );
                                } else {
                                    unset(c, c"owner".as_ptr().cast_mut());
                                }
                                unset(c, c"planLevelId".as_ptr().cast_mut());
                                let old: *mut Json = find_id(
                                    get(p, c"levels".as_ptr().cast_mut()),
                                    text(o, c"levelId".as_ptr().cast_mut()),
                                );
                                let geometry: *mut Json = get(c, c"g".as_ptr().cast_mut());
                                let dy: f64 = num(floor_data(), c"elevation".as_ptr().cast_mut())
                                    - num(old, c"elevation".as_ptr().cast_mut());
                                if count(geometry) >= 8 {
                                    update_number(at(geometry, 1), (*at(geometry, 1)).number + dy);
                                    update_number(at(geometry, 4), (*at(geometry, 4)).number + dy);
                                }
                            }
                            if DRAWING_GROUPS[g as usize] == c"mepRuns" {
                                unset(c, c"auto".as_ptr().cast_mut());
                            }
                            if DRAWING_GROUPS[g as usize] == c"roofPlanes" {
                                setbool(c, c"auto".as_ptr().cast_mut(), false);
                                unset(c, c"edited".as_ptr().cast_mut());
                                unset(c, c"dormerId".as_ptr().cast_mut());
                                unset(c, c"childCuts".as_ptr().cast_mut());
                                if get(o, c"childCuts".as_ptr().cast_mut()).is_null()
                                    && get(o, c"cutouts".as_ptr().cast_mut()).is_null()
                                    && count(get(o, c"holes".as_ptr().cast_mut())) != 0
                                {
                                    put(
                                        c,
                                        c"cutouts".as_ptr().cast_mut(),
                                        copy(get(o, c"holes".as_ptr().cast_mut())),
                                    );
                                }
                                unset(c, c"holes".as_ptr().cast_mut());
                                let old: *mut Json = find_id(
                                    get(p, c"levels".as_ptr().cast_mut()),
                                    text(o, c"levelId".as_ptr().cast_mut()),
                                );
                                setnum(
                                    c,
                                    c"baseHeight".as_ptr().cast_mut(),
                                    (num(c, c"baseHeight".as_ptr().cast_mut())
                                        + num(floor_data(), c"elevation".as_ptr().cast_mut()))
                                        - number(
                                            get(clip, c"roofElevations".as_ptr().cast_mut()),
                                            id(o),
                                            num(old, c"elevation".as_ptr().cast_mut()),
                                        ),
                                );
                            }
                            if DRAWING_GROUPS[g as usize] == c"gableLines" {
                                relink_gable(c, openings);
                            }
                            if !get(c, c"planeId".as_ptr().cast_mut()).is_null()
                                && !get(planes, text(c, c"planeId".as_ptr().cast_mut())).is_null()
                            {
                                setstr(
                                    c,
                                    c"planeId".as_ptr().cast_mut(),
                                    text(planes, text(c, c"planeId".as_ptr().cast_mut())),
                                );
                            }
                            if DRAWING_GROUPS[g as usize] == c"wallRegions" {
                                {
                                    let mut end: i32 = 0;
                                    while end < 2 {
                                        {
                                            let stop: *mut Json = get(
                                                c,
                                                if end != 0 {
                                                    c"to".as_ptr().cast_mut()
                                                } else {
                                                    c"from".as_ptr().cast_mut()
                                                },
                                            );
                                            let stem: *mut i8 = text(
                                                walls,
                                                text(stop, c"stem".as_ptr().cast_mut()),
                                            );
                                            if (*stem) != 0 {
                                                setstr(stop, c"stem".as_ptr().cast_mut(), stem);
                                            } else {
                                                unset(stop, c"stem".as_ptr().cast_mut());
                                                unset(stop, c"end".as_ptr().cast_mut());
                                            }
                                        }
                                        end += 1;
                                    }
                                }
                            }
                            if DRAWING_GROUPS[g as usize] == c"dimensions" {
                                dim_detach_auto(c);
                                translate_body(c, delta);
                            } else if (!get(c, c"n".as_ptr().cast_mut()).is_null()
                                || !get(c, c"at".as_ptr().cast_mut()).is_null())
                                && !get(c, c"wallId".as_ptr().cast_mut()).is_null()
                            {
                                let new_host: *mut i8 =
                                    text(walls, text(c, c"wallId".as_ptr().cast_mut()));
                                if (*new_host) != 0 {
                                    setstr(c, c"wallId".as_ptr().cast_mut(), new_host);
                                } else {
                                    unset(c, c"wallId".as_ptr().cast_mut());
                                }
                                translate_body(c, delta);
                            } else if !get(c, c"wallId".as_ptr().cast_mut()).is_null() {
                                let new_host: *mut i8 =
                                    text(walls, text(c, c"wallId".as_ptr().cast_mut()));
                                if (*new_host) != 0 {
                                    setstr(c, c"wallId".as_ptr().cast_mut(), new_host);
                                } else if strcmp(
                                    DRAWING_GROUPS[g as usize].as_ptr().cast_mut(),
                                    c"openings".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    let centers: *mut Json =
                                        get(clip, c"openingCenters".as_ptr().cast_mut());
                                    ok = !get(centers, id(o)).is_null()
                                        && (move_opening(c, add(pt(centers, id(o)), delta), true)
                                            as i32)
                                            != 0;
                                } else {
                                    ok = (here(host(p, c)) as i32) != 0
                                        && (translate(c, delta, 0, v(0.0f64, 0.0f64)) as i32) != 0;
                                }
                            } else if !from.is_null() && !to.is_null() {
                                setstr(c, c"from".as_ptr().cast_mut(), from);
                                setstr(c, c"to".as_ptr().cast_mut(), to);
                            } else if DRAWING_GROUPS[g as usize] == c"walls" {
                                setpt(
                                    c,
                                    c"a".as_ptr().cast_mut(),
                                    add(pt(c, c"a".as_ptr().cast_mut()), delta),
                                );
                                setpt(
                                    c,
                                    c"b".as_ptr().cast_mut(),
                                    add(pt(c, c"b".as_ptr().cast_mut()), delta),
                                );
                                let curve: *mut Json = get(c, c"curve".as_ptr().cast_mut());
                                if !curve.is_null() {
                                    let mut key: [i8; 512] = [0; 512];
                                    snprintf(
                                        &raw mut key as *mut i8,
                                        size_of::<[i8; 512]>(),
                                        c"curve:%s".as_ptr().cast_mut(),
                                        id(curve),
                                    );
                                    if get(map, &raw mut key as *mut i8).is_null() {
                                        setstr(map, &raw mut key as *mut i8, id(c));
                                    }
                                    setstr(
                                        curve,
                                        c"id".as_ptr().cast_mut(),
                                        text(map, &raw mut key as *mut i8),
                                    );
                                    setnum(
                                        curve,
                                        c"cx".as_ptr().cast_mut(),
                                        num(curve, c"cx".as_ptr().cast_mut()) + delta.x,
                                    );
                                    setnum(
                                        curve,
                                        c"cy".as_ptr().cast_mut(),
                                        num(curve, c"cy".as_ptr().cast_mut()) + delta.y,
                                    );
                                }
                            } else if find_id(get(p, c"roomTags".as_ptr().cast_mut()), id(c)) == c {
                                translate_body(c, delta);
                            } else {
                                ok = translate(c, delta, 0, v(0.0f64, 0.0f64));
                            }
                            let layer: *mut i8 = text(
                                get(
                                    get(clip, c"objectLayers".as_ptr().cast_mut()),
                                    DRAWING_GROUPS[g as usize].as_ptr().cast_mut(),
                                ),
                                id(o),
                            );
                            if (*layer) != 0 {
                                assign_layer(c, layer);
                            }
                            if !ok || !toggle_selection(c) {
                                ok = false;
                                break 'cycle2;
                            }
                        }
                        i += 1;
                    }
                }
            }
            g += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle5: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let h: *mut Json = get(o, c"host".as_ptr().cast_mut());
                if is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) {
                    let target: *mut Json = get(o, c"target".as_ptr().cast_mut());
                    let type_: *mut i8 = text(target, c"type".as_ptr().cast_mut());
                    let mut links: *mut Json = (if (*type_ as i32) != 0 {
                        null_mut::<Json>()
                    } else {
                        map
                    });
                    {
                        let mut j: i32 = 0;
                        'cycle6: while ((*type_ as i32) != 0 && j < (DRAWING_GROUPS.len() as i32)) {
                            {
                                let group: *mut i8 = DRAWING_GROUPS[j as usize].as_ptr().cast_mut();
                                if strcmp(type_, entity_type(group)) == 0
                                    || strcmp(type_, group) == 0
                                    || (strcmp(type_, c"mepRun".as_ptr().cast_mut()) == 0
                                        && strcmp(group, c"mepRuns".as_ptr().cast_mut()) == 0)
                                {
                                    links = get(typed, group);
                                    break 'cycle6;
                                }
                            }
                            j += 1;
                        }
                    }
                    let replacement: *mut i8 = text(links, id(target));
                    if (*replacement) != 0 {
                        setstr(target, c"id".as_ptr().cast_mut(), replacement);
                    }
                }
                if !get(o, c"anchors".as_ptr().cast_mut()).is_null()
                    && strcmp(entity_group(p, o), c"dimensions".as_ptr().cast_mut()) == 0
                {
                    {
                        let mut j: i32 = count(get(o, c"anchors".as_ptr().cast_mut())) - 1;
                        'cycle7: while j >= 0 {
                            {
                                let a: *mut Json = at(get(o, c"anchors".as_ptr().cast_mut()), j);
                                if a.is_null() || (*a).kind != OBJECT {
                                    {
                                        j -= 1;
                                        continue 'cycle7;
                                    }
                                }
                                let key: *mut i8 = if !get(a, c"w".as_ptr().cast_mut()).is_null() {
                                    c"w".as_ptr().cast_mut()
                                } else {
                                    (if !get(a, c"o".as_ptr().cast_mut()).is_null() {
                                        c"o".as_ptr().cast_mut()
                                    } else {
                                        c"id".as_ptr().cast_mut()
                                    })
                                };
                                let links: *mut Json = if !get(a, c"w".as_ptr().cast_mut())
                                    .is_null()
                                {
                                    walls
                                } else {
                                    (if (is(a, c"k".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut())
                                        as i32)
                                        != 0
                                    {
                                        items
                                    } else {
                                        (if (is(
                                            a,
                                            c"k".as_ptr().cast_mut(),
                                            c"open".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0
                                        {
                                            openings
                                        } else {
                                            (if (is(
                                                a,
                                                c"k".as_ptr().cast_mut(),
                                                c"cad".as_ptr().cast_mut(),
                                            )
                                                as i32)
                                                != 0
                                            {
                                                get(typed, c"cadShapes".as_ptr().cast_mut())
                                            } else {
                                                map
                                            })
                                        })
                                    })
                                };
                                let replacement: *mut i8 = text(links, text(a, key));
                                if (*replacement) != 0 {
                                    setstr(a, key, replacement);
                                } else {
                                    set_dimension_option(
                                        &mut PlanEdit::from_raw(o),
                                        c"anchors",
                                        j,
                                        None,
                                    );
                                }
                            }
                            j -= 1;
                        }
                    }
                }
                if (*id(h)) == 0 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let new_id: *mut i8 = text(items, id(h));
                if (*new_id) != 0 {
                    setstr(h, c"id".as_ptr().cast_mut(), new_id);
                    setxy(h, xy(o));
                } else {
                    unset(o, c"host".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    let materials: *mut Json = get(clip, c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle8: while i < count(materials) {
            {
                let m: *mut Json = at(materials, i);
                if (*m).key.is_null() {
                    {
                        i += 1;
                        continue 'cycle8;
                    }
                }
                let mut owners: [*mut i8; 40] = [null_mut::<i8>(); 40];
                let mut n: i32 = 0;
                let mut prefix: usize = 0usize;
                {
                    let mut j: i32 = 0;
                    while j < count(typed) {
                        {
                            let links: *mut Json = at(typed, j);
                            {
                                let mut k: i32 = 0;
                                'cycle10: while k < count(links) {
                                    {
                                        let a: *mut Json = at(links, k);
                                        let len: usize = strlen((*a).key);
                                        if (len == 0
                                            || len < prefix
                                            || strncmp((*a).key, (*m).key, len) != 0
                                            || (*(*m).key.offset(len as isize) as i32) != 58)
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle10;
                                            }
                                        }
                                        if len > prefix {
                                            n = 0;
                                            prefix = len;
                                        }
                                        owners[{
                                            let old = n;
                                            n += 1;
                                            old
                                        }
                                            as usize] = str(a);
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                let tail: *mut i8 = (*m).key.offset(prefix as isize);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let size: usize = strlen(tail) + strlen(owners[j as usize]) + 1usize;
                            let key: *mut i8 = (resize(null_mut::<c_void>(), size) as *mut i8);
                            snprintf(
                                key,
                                size,
                                c"%s%s".as_ptr().cast_mut(),
                                owners[j as usize],
                                tail,
                            );
                            put(get(p, c"materials".as_ptr().cast_mut()), key, copy(m));
                            free(key as *mut c_void);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if (ok as i32) != 0
        && num(clip, c"instance".as_ptr().cast_mut()) == (app().doc.get().instance as f64)
    {
        paste_light_states(p, clip, items);
    }
    drop(working);
    drop(typed);
    drop(map);
    if !ok {
        select_one(null_mut::<Json>());
    }
    return ok;
}
