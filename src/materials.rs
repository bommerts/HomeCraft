use crate::*;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::ffi::{CStr, CString};
use std::rc::Rc;
/// Whether `key` names an entry of a `key=Label|key|...` option list.
fn option_listed(options: &[u8], key: &[u8]) -> bool {
    if key.is_empty() {
        return false;
    }
    let mut rest = options;
    while !rest.is_empty() {
        let ends = |tail: &[u8]| matches!(tail.first(), None | Some(b'=' | b'|'));
        if rest.strip_prefix(key).is_some_and(ends) {
            return true;
        }
        match rest.iter().position(|&c| c == b'|') {
            Some(bar) => rest = &rest[bar + 1..],
            None => break,
        }
    }
    false
}

const MATERIAL_CLASSES: &CStr = c"general=General Material|matte=Matte|plastic=Plastic|polished=Polished|mirror=Mirror|metal=Shiny Metal|translucent=Translucent|transparent=Transparent|water=Water";
const MATERIAL_PATTERNS: &CStr = c"none=No pattern|lines=Parallel lines|crosshatch=Crosshatch|grid=Grid|grid-offset=Offset grid|grid-step=Step grid|brick=Brick|tile=Tile|shingles=Shingles|siding=Siding|herringbone=Herringbone|stone=Stone|concrete=Concrete|sand=Sand";

fn read_pair(item: PlanRef<'_>, key: &CStr, fallback: V) -> V {
    let pair = item.field(key);
    if pair.kind() != ARRAY
        || pair.count() != 2
        || pair.at(0).kind() != NUMBER
        || pair.at(1).kind() != NUMBER
    {
        return fallback;
    }
    v(pair.at(0).scalar_number(), pair.at(1).scalar_number())
}

fn pair_value(value: V, mut item: PlanEdit<'_>, key: &CStr) {
    item.set_numbers(key, &[value.x, value.y]);
}

fn clean_pair(item: &mut PlanEdit<'_>, key: &CStr, low: f64, high: f64) {
    if item.view().field(key).is_null() {
        return;
    }
    let pair = read_pair(item.view(), key, v(f64::NAN, f64::NAN));
    if (pair.x + pair.y).is_finite() {
        item.set_numbers(key, &[clamp(pair.x, low, high), clamp(pair.y, low, high)]);
    } else {
        item.unset(key);
    }
}

fn number_range(item: &mut PlanEdit<'_>, key: &CStr, low: f64, high: f64, fallback: f64) {
    let prior = item.view().number(key, fallback);
    item.set_number(key, clamp(prior, low, high));
}

fn sanitize_material(mut entry: PlanEdit<'_>) {
    crate::material_generator::sanitize(entry.reborrow());
    if entry
        .view()
        .text(c"name")
        .to_bytes()
        .iter()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
    {
        entry.set_text(c"name", c"Custom Material");
    }
    if parse_color(entry.view().text(c"color").to_bytes(), false).is_none() {
        entry.set_text(c"color", c"#c8c4bc");
    }
    for key in [c"accent", c"tint", c"emissive"] {
        let field = entry.view().field(key);
        if !field.is_null() && parse_color(field.as_text().to_bytes(), false).is_none() {
            if key == c"tint" {
                entry.set_text(key, c"#ffffff");
            } else {
                let color = entry.view().text(c"color").to_owned();
                entry.set_text(key, &color);
            }
        }
    }
    number_range(&mut entry, c"roughness", 0., 1., 0.8);
    number_range(&mut entry, c"metalness", 0., 1., 0.);
    number_range(&mut entry, c"opacity", 0.02, 1., 1.);
    for (key, low, high) in [
        (c"glow", 0., 100.),
        (c"angle", -360., 360.),
        (c"bump", 0., 10.),
        (c"transmission", 0., 1.),
    ] {
        if !entry.view().field(key).is_null() {
            number_range(&mut entry, key, low, high, 0.);
        }
    }
    if !option_listed(
        MATERIAL_CLASSES.to_bytes(),
        entry.view().text(c"materialClass").to_bytes(),
    ) {
        entry.unset(c"materialClass");
    }
    clean_pair(&mut entry, c"tile", 0.1, 100000.);
    clean_pair(&mut entry, c"offset", -100000., 100000.);
    if !option_listed(
        MATERIAL_PATTERNS.to_bytes(),
        entry.view().field(c"pattern").text(c"type").to_bytes(),
    ) {
        entry.unset(c"pattern");
        return;
    }
    let mut pattern = entry.field(c"pattern");
    number_range(&mut pattern, c"width", 0.05, 10000., 12.);
    number_range(&mut pattern, c"height", 0.05, 10000., 12.);
    for (key, low, high, fallback) in [
        (c"angle", -360., 360., 0.),
        (c"rowOffset", 0., 1., 0.5),
        (c"shading", 0., 100., 50.),
        (c"lineWeight", 0.25, 20., 1.),
    ] {
        if !pattern.view().field(key).is_null() {
            number_range(&mut pattern, key, low, high, fallback);
        }
    }
    if parse_color(pattern.view().text(c"lineColor").to_bytes(), false).is_none() {
        pattern.unset(c"lineColor");
    }
    clean_pair(&mut pattern, c"offset", -100000., 100000.);
}

pub(crate) fn normalize_finishes(mut plan: PlanEdit<'_>) {
    let list = plan.view().field(c"customMaterials");
    if list.is_null() {
        return;
    }
    if list.kind() != ARRAY {
        plan.unset(c"customMaterials");
        return;
    }
    // Keep the first definition of each id, without moving or replacing
    // any retained node. End all borrowed names before compacting the list.
    let keep: Vec<_> = {
        let mut seen = std::collections::HashSet::new();
        list.children()
            .map(|item| {
                let name = item.id();
                !name.is_empty() && seen.insert(name)
            })
            .collect()
    };
    let mut entries = plan.field(c"customMaterials");
    entries.retain_slots(&keep);
    for i in 0..entries.view().count() {
        sanitize_material(entries.at(i));
    }
}

/// # Safety
/// The plan must be null or exclusively available for this edit.
#[no_mangle]
pub unsafe extern "C" fn normalize_materials(p: *mut Json) {
    normalize_finishes(unsafe { PlanEdit::from_raw(p) });
}

pub(crate) fn material_named<'a>(
    library: PlanRef<'a>,
    plan: PlanRef<'a>,
    name: &CStr,
) -> PlanRef<'a> {
    if name.is_empty() {
        return PlanRef::empty();
    }
    let custom = plan.field(c"customMaterials").find_id(name);
    if custom.is_null() {
        library.field(c"materials").field(name)
    } else {
        custom
    }
}

/// # Safety
/// The supplied trees must be live and the name null or terminated.
/// Returned definitions are owned by the plan or library.
#[no_mangle]
pub unsafe extern "C" fn material_def(lib: Library, p: *mut Json, name: *mut i8) -> *mut Json {
    if name.is_null() {
        return null_mut();
    }
    unsafe {
        material_named(
            PlanRef::from_raw(lib.data),
            PlanRef::from_raw(p),
            CStr::from_ptr(name),
        )
    }
    .as_ptr()
    .cast_mut()
}

/// # Safety
/// The plan and active scene must be readable. The name is null or
/// terminated. Only the editor thread can fall back to the user's catalog.
#[no_mangle]
pub unsafe extern "C" fn catalog_material(p: *mut Json, name: *mut i8) -> *mut Json {
    if name.is_null() || (!rendering_copy() && !editor_available()) {
        return null_mut();
    }
    let (lookup, name) = unsafe { (SurfaceLookup::active(p), CStr::from_ptr(name)) };
    let mut def = material_named(lookup.library, lookup.plan, name);
    if def.is_null() && editor_available() && !rendering_copy() {
        // SAFETY: this editor holds the catalog for the duration of the lookup.
        let catalog = unsafe { PlanRef::from_raw(app().catalog.get()) };
        def = catalog.field(c"customMaterials").find_id(name);
    }
    def.as_ptr().cast_mut()
}

#[no_mangle]
pub extern "C" fn rgb_times(rgb: u32, tint: u32) -> u32 {
    let mut out = 0;
    for shift in [0, 8, 16] {
        out |= ((((rgb >> shift) & 255) * ((tint >> shift) & 255) + 127) / 255) << shift;
    }
    out
}

fn color_field(item: PlanRef<'_>, key: &CStr, fallback: u32) -> u32 {
    parse_color(item.text(key).to_bytes(), true).unwrap_or(fallback)
}

pub(crate) fn base_color(item: PlanRef<'_>, fallback: u32) -> u32 {
    let color = color_field(item, c"color", fallback);
    if item.text(c"texture").is_empty() {
        color
    } else {
        rgb_times(color, color_field(item, c"tint", 0xffffff))
    }
}

#[no_mangle]
pub unsafe extern "C" fn plan_color(
    lib: Library,
    p: *mut Json,
    name: *mut i8,
    fallback: u32,
) -> u32 {
    if name.is_null() {
        return fallback;
    }
    // SAFETY: all nodes are read only during the call.
    let definition = unsafe {
        material_named(
            PlanRef::from_raw(lib.data),
            PlanRef::from_raw(p),
            CStr::from_ptr(name),
        )
    };
    base_color(definition, fallback)
}

fn texture_generator<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    library.field(c"generators").field(item.text(c"texture"))
}

/// Construct the properties without allocating any image or graphics resource.
/// The definition pointer is an identity for the native scene. Preparing pixels
/// still requires the caller to pin the definition for that operation.
pub(crate) fn surface_map(library: PlanRef<'_>, item: PlanRef<'_>) -> MaterialMap {
    let generator = texture_generator(library, item);
    let tile = read_pair(item, c"tile", read_pair(generator, c"tile", v(48., 48.)));
    let color = base_color(item, 13157564);
    let mut map = MaterialMap {
        def: item.as_ptr().cast_mut(),
        rough: clamp(item.number(c"roughness", 0.85), 0., 1.),
        metal: clamp(item.num(c"metalness"), 0., 1.),
        opacity: clamp(item.number(c"opacity", 1.), 0.02, 1.),
        transmission: clamp(item.num(c"transmission"), 0., 1.),
        glow: clamp(
            item.number(c"glow", item.num(c"emissiveIntensity")),
            0.,
            100.,
        ),
        bump: clamp(item.num(c"bump"), 0., 10.),
        angle: clamp(item.num(c"angle"), -360., 360.) * std::f64::consts::PI / 180.,
        color,
        tint: color_field(item, c"tint", 0xffffff),
        light: color_field(item, c"emissive", color),
        flame: item.is(c"texture", c"fx-flame"),
        tile: v(clamp(tile.x, 0.1, 100000.), clamp(tile.y, 0.1, 100000.)),
        offset: read_pair(item, c"offset", v(0., 0.)),
        ..Default::default()
    };
    let kind = item.text(c"materialClass").to_bytes();
    if matches!(kind, b"" | b"general") {
        return map;
    }
    map.metal = if matches!(kind, b"metal" | b"mirror") {
        1.
    } else {
        0.
    };
    if !matches!(kind, b"transparent" | b"water" | b"translucent") {
        map.opacity = 1.;
    }
    if !matches!(kind, b"transparent" | b"translucent") {
        map.glow = 0.;
    }
    if !matches!(kind, b"transparent" | b"water") {
        map.transmission = 0.;
    }
    match kind {
        b"mirror" => map.rough = 0.02,
        b"matte" => map.rough = map.rough.max(0.6),
        b"polished" => map.rough = 0.12,
        b"water" | b"transparent" => {
            let water = kind == b"water";
            map.rough = if water { 0.06 } else { 0.04 };
            map.opacity = map.opacity.min(if water { 0.9 } else { 0.95 });
            map.transmission = clamp(
                item.number(c"transmission", if water { 0.6 } else { 0.9 }),
                0.,
                1.,
            );
        }
        _ => {}
    }
    map
}

/// # Safety
/// The scene catalog and definition are borrowed. Supply a fresh writable
/// output record or null. Release any previous pixel buffers before reuse.
#[no_mangle]
pub unsafe extern "C" fn material_properties(map: *mut MaterialMap, _p: *mut Json, def: *mut Json) {
    if map.is_null() {
        return;
    }
    // SAFETY: build the entire value before publishing it to the caller.
    let value = unsafe {
        surface_map(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(def),
        )
    };
    unsafe {
        map.write(value);
    }
}

const MAP_LIMIT: i32 = 2048;
const FINISH_LIMIT: i32 = 65536;
const FINISH_MASK: u32 = 0x4000_0000;
const SLOT_MASK: u32 = 0x00ff_ffff;

fn valid_table<T>(ptr: *const T, count: i32, capacity: i32, limit: i32) -> bool {
    (0..=limit).contains(&count)
        && count <= capacity
        && (capacity == 0 || (!ptr.is_null() && ptr.is_aligned()))
}

fn valid_book(book: &MaterialBook) -> bool {
    valid_table(book.maps, book.n, book.cap, MAP_LIMIT)
        && valid_table(book.refs, book.count, book.capacity, FINISH_LIMIT)
}

/// Read the initialized part of each array for one scene callback. The
/// builder can grow either array between callbacks, so no view is cached.
#[derive(Clone, Copy, Default)]
pub(crate) struct MaterialTable<'a> {
    pub maps: &'a [MaterialMap],
    pub finishes: &'a [FinishRef],
}

impl<'a> MaterialTable<'a> {
    /// # Safety
    /// For 'a, the book and both initialized prefixes must be live and
    /// unchanged. Reading the records does not license following their raw
    /// catalog pointers or extending the lifetime of their images.
    #[inline]
    pub(crate) unsafe fn read(raw: *const MaterialBook) -> Self {
        if raw.is_null() || !raw.is_aligned() {
            return Self::default();
        }
        // SAFETY: the caller pins the header and its initialized entries.
        let book = unsafe { &*raw };
        if !valid_book(book) {
            return Self::default();
        }
        Self {
            maps: if book.n == 0 {
                &[]
            } else {
                // SAFETY: checked count, capacity, alignment and pointer above.
                unsafe { std::slice::from_raw_parts(book.maps, book.n as usize) }
            },
            finishes: if book.count == 0 {
                &[]
            } else {
                // SAFETY: the same checks apply to the finish table.
                unsafe { std::slice::from_raw_parts(book.refs, book.count as usize) }
            },
        }
    }

    #[inline]
    pub(crate) fn finish(self, code: u32) -> Option<&'a FinishRef> {
        if code & FINISH_MASK == 0 {
            return None;
        }
        self.finishes.get((code & SLOT_MASK) as usize)
    }

    #[inline]
    pub(crate) fn map(self, index: i32) -> Option<&'a MaterialMap> {
        self.maps.get(usize::try_from(index).ok()?)
    }

    pub(crate) fn definition(self, index: i32) -> *mut Json {
        self.map(index).map_or(null_mut(), |map| map.def)
    }
}

/// Owns the CRT tables and their decoded images. The plan and catalog are
/// borrowed separately by scene_build and must still be live for decoding.
/// The transparent representation also lets the C ABI lend its own book
/// for one exclusive operation without transferring ownership.
#[repr(transparent)]
#[derive(Default)]
pub(crate) struct SceneBook(MaterialBook);

impl SceneBook {
    pub(crate) fn as_mut_ptr(&mut self) -> *mut MaterialBook {
        &raw mut self.0
    }

    pub(crate) fn into_raw(mut self) -> MaterialBook {
        std::mem::take(&mut self.0)
    }

    /// # Safety
    /// The book must have exclusive access to both CRT arrays, their
    /// initialized entries and each width by height image. No other access
    /// or release is allowed through the ABI until the borrow ends.
    #[inline]
    pub(crate) unsafe fn borrow<'a>(raw: *mut MaterialBook) -> Option<&'a mut Self> {
        if raw.is_null() || !raw.is_aligned() {
            return None;
        }
        // SAFETY: transparent header. The caller guarantees exclusive access.
        let book = unsafe { &mut *raw.cast::<Self>() };
        valid_book(&book.0).then_some(book)
    }

    #[inline]
    pub(crate) fn table(&self) -> MaterialTable<'_> {
        // SAFETY: this owner keeps the checked arrays live for the borrow.
        unsafe { MaterialTable::read(&self.0) }
    }

    fn maps_mut(&mut self) -> &mut [MaterialMap] {
        if self.0.n == 0 {
            return &mut [];
        }
        // SAFETY: the private header changes only when a complete entry
        // has been appended, or by a native call that upholds the contract.
        unsafe { std::slice::from_raw_parts_mut(self.0.maps, self.0.n as usize) }
    }

    pub(crate) fn limited(&self) -> bool {
        self.0.limited
    }

    pub(crate) fn mark_used(&mut self, code: u32) {
        let Some(finish) = self.table().finish(code) else {
            return;
        };
        if finish.used {
            return;
        }
        let index = (code & SLOT_MASK) as usize;
        // SAFETY: the immutable lookup checked this index. The record is
        // no longer borrowed, and no growth or callback intervenes.
        unsafe {
            (*self.0.refs.add(index)).used = true;
        }
    }

    fn append_map(&mut self, map: MaterialMap) -> i32 {
        let book = &mut self.0;
        if book.n >= MAP_LIMIT || !map.pixels.is_null() || !map.relief.is_null() {
            book.limited = true;
            return -1;
        }
        if book.n == book.cap {
            let cap = if book.cap == 0 {
                32
            } else {
                (book.cap * 2).min(MAP_LIMIT)
            };
            // SAFETY: resize uses the CRT and fails closed on allocation
            // failure. cap is positive and at most MAP_LIMIT.
            book.maps =
                unsafe { resize(book.maps.cast(), cap as usize * size_of::<MaterialMap>()) }.cast();
            book.cap = cap;
        }
        let index = book.n;
        // SAFETY: this is the first uninitialized entry, below capacity.
        unsafe {
            book.maps.add(index as usize).write(map);
        }
        book.n += 1;
        index
    }

    fn intern(&mut self, mut entry: FinishRef, slot: &CStr) -> u32 {
        if self.0.count >= FINISH_LIMIT {
            self.0.limited = true;
            return entry.rgb;
        }
        for (index, r) in self.table().finishes.iter().enumerate().rev().take(24) {
            if r.owner == entry.owner
                && r.room == entry.room
                && r.level == entry.level
                && r.map == entry.map
                && r.rgb == entry.rgb
                && r.molding == entry.molding
                && fixed_cstr(&r.slot) == slot
            {
                return FINISH_MASK | index as u32;
            }
        }
        copy_label(&mut entry.slot, slot);
        let book = &mut self.0;
        if book.count == book.capacity {
            let cap = if book.capacity == 0 {
                128
            } else {
                (book.capacity * 2).min(FINISH_LIMIT)
            };
            // SAFETY: exclusively owned CRT array with a bounded new size.
            book.refs =
                unsafe { resize(book.refs.cast(), cap as usize * size_of::<FinishRef>()) }.cast();
            book.capacity = cap;
        }
        let index = book.count;
        // SAFETY: the slot is in bounds and was not initialized yet.
        unsafe {
            book.refs.add(index as usize).write(entry);
        }
        book.count += 1;
        FINISH_MASK | index as u32
    }

    pub(crate) fn set_texture(&mut self, index: i32, name: u32) {
        if let Some(map) = self.maps_mut().get_mut(index as usize) {
            map.texture = name;
        }
    }

    pub(crate) fn upload_images(&mut self, mut upload: impl FnMut(u32, i32, i32, &mut [u32])) {
        for map in self.maps_mut() {
            if map.texture == 0 {
                continue;
            }
            let Some(n) = image_length(map) else { continue };
            // SAFETY: this book is the sole owner of the decoded image.
            // The callback's slice cannot outlive the current iteration.
            let pixels = unsafe { std::slice::from_raw_parts_mut(map.pixels, n) };
            upload(map.texture, map.width, map.height, pixels);
        }
    }

    pub(crate) fn image(&self, index: i32) -> Option<&[u32]> {
        let map = self.table().map(index)?;
        let n = image_length(map)?;
        // SAFETY: the book retains the initialized image until this borrow ends.
        Some(unsafe { std::slice::from_raw_parts(map.pixels, n) })
    }

    pub(crate) fn release_image(&mut self, index: i32) {
        let Some(map) = self.maps_mut().get_mut(index as usize) else {
            return;
        };
        let bytes = image_length(map).unwrap_or(0) * (4 + usize::from(!map.relief.is_null()));
        // SAFETY: these are the two independent CRT allocations owned by
        // the map. Clear both pointers before the export can reuse the map.
        unsafe {
            free(std::mem::take(&mut map.pixels).cast());
            free(std::mem::take(&mut map.relief).cast());
        }
        map.prepared = false;
        self.0.bytes = self.0.bytes.saturating_sub(bytes);
    }

    /// # Safety
    /// The plan, catalog, and the definition selected by index must be live
    /// on this thread throughout decoding.
    pub(crate) unsafe fn prepare(
        &mut self,
        index: i32,
        plan: *mut Json,
        pixels: i32,
        linework: bool,
    ) -> bool {
        let Some(map) = self.table().map(index) else {
            return false;
        };
        if map.prepared {
            return image_length(map).is_some();
        }
        // Joints and grain are finer than most library patterns.
        // SAFETY: the caller keeps the selected definition alive.
        let detailed = crate::material_generator::is_generated(unsafe { PlanRef::from_raw(map.def) });
        let pixels = if detailed { pixels.max(512) } else { pixels };
        let size = texture_resolution(self.0.bytes, pixels);
        let map = &mut self.maps_mut()[index as usize];
        let Some(size) = size else {
            map.prepared = true;
            self.0.limited = true;
            return false;
        };
        // SAFETY: the selected map is exclusively borrowed and the caller
        // keeps the definition and plan alive during the synchronous decode.
        let (library, definition, source) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(map.def),
                PlanRef::from_raw(plan),
            )
        };
        if !prepare_texture(map, library, definition, source, size, linework) {
            return false;
        }
        let Some(n) = image_length(map) else {
            return false;
        };
        self.0.bytes += n * (4 + usize::from(!map.relief.is_null()));
        true
    }
}

fn image_length(map: &MaterialMap) -> Option<usize> {
    if map.pixels.is_null()
        || !map.pixels.is_aligned()
        || !(1..=2048).contains(&map.width)
        || !(1..=2048).contains(&map.height)
    {
        return None;
    }
    Some(map.width as usize * map.height as usize)
}

fn texture_resolution(used: usize, mut pixels: i32) -> Option<i32> {
    if pixels > 2048 {
        return None;
    }
    let remaining = (64usize * 1024 * 1024).checked_sub(used)?;
    while pixels >= 32 {
        if 5 * pixels as usize * pixels as usize <= remaining {
            return Some(pixels);
        }
        pixels /= 2;
    }
    None
}

impl Drop for SceneBook {
    fn drop(&mut self) {
        // SAFETY: the book remains the unique owner unless into_raw took it.
        unsafe {
            free_material_book(&mut self.0);
        }
    }
}

/// # Safety
/// The caller exclusively owns the map and both optional CRT images.
#[no_mangle]
pub unsafe extern "C" fn free_material_map(map: *mut MaterialMap) {
    // SAFETY: detach the record before releasing either allocation.
    let Some(map) = (unsafe { map.as_mut() }) else {
        return;
    };
    let old = std::mem::take(map);
    unsafe {
        free(old.pixels.cast());
        free(old.relief.cast());
    }
}

/// # Safety
/// The caller owns the CRT arrays and the images of every initialized map.
/// Scene traversal and all outstanding borrows must have ended.
#[no_mangle]
pub unsafe extern "C" fn free_material_book(book: *mut MaterialBook) {
    // SAFETY: take ownership once, including on a second call after cleanup.
    let Some(book) = (unsafe { book.as_mut() }) else {
        return;
    };
    let raw = std::mem::take(book);
    if raw.n > 0 && valid_table(raw.maps, raw.n, raw.cap, MAP_LIMIT) {
        // SAFETY: the validated prefix is live and no longer reachable via book.
        for map in unsafe { std::slice::from_raw_parts_mut(raw.maps, raw.n as usize) } {
            unsafe {
                free_material_map(map);
            }
        }
    }
    // SAFETY: the arrays are separate CRT allocations, or null.
    unsafe {
        free(raw.maps.cast());
        free(raw.refs.cast());
    }
}

/// The map already prepared for a finish. A lamp shade also has to glow as
/// brightly, since each fixture may be dimmed separately.
fn prepared_map(maps: &[MaterialMap], def: *mut Json, glow: Option<f64>) -> Option<usize> {
    maps.iter()
        .position(|map| map.def == def && glow.map_or(true, |glow| (map.glow - glow).abs() < 1e-06))
}

/// The plan, material definition and optional owner are borrowed from
/// the live scene for the duration of this lookup.
unsafe fn map_index(
    book: &mut SceneBook,
    lookup: SurfaceLookup<'_>,
    def: PlanRef<'_>,
    owner: PlanRef<'_>,
) -> i32 {
    if def.is_null() {
        return -1;
    }
    let shade = def.id() == c"furn-lampshade";
    let p = lookup.plan.as_ptr().cast_mut();
    let mut brightness = 1.;
    let glow = if shade
        && unsafe {
            interior_lights(p, scene_view())
                && light_state(p, owner.as_ptr().cast_mut(), &mut brightness)
        } {
        0.9 * brightness
    } else {
        0.
    };
    if let Some(i) = prepared_map(
        book.table().maps,
        def.as_ptr().cast_mut(),
        shade.then_some(glow),
    ) {
        return i as i32;
    }
    if book.0.n >= MAP_LIMIT {
        book.0.limited = true;
        return -1;
    }
    let mut map = surface_map(lookup.loaded, def);
    if shade {
        map.glow = glow;
    }
    book.append_map(map)
}

fn adjacent(e: Stretch, left: bool) -> i32 {
    return if (left as i32) != 0 { e.left } else { e.right };
}

/// The room boundary stretches of a floor. A missing floor has none.
///
/// # Safety
/// `faces` must be null or live, with `edges` initialized stretches which
/// stay unchanged during the borrow.
unsafe fn wall_edges<'a>(faces: *mut Faces) -> &'a [Stretch] {
    if faces.is_null() || (*faces).edge.is_null() {
        return &[];
    }
    match usize::try_from((*faces).edges) {
        Ok(n) => std::slice::from_raw_parts((*faces).edge, n),
        Err(_) => &[],
    }
}

/// The room beside the stretch of `wall` nearest to `position`, or -1.
/// The first of equally near stretches wins.
pub(crate) fn nearest_room(edges: &[Stretch], wall: *mut Json, left: bool, position: V) -> i32 {
    let mut d: f64 = f64::INFINITY;
    let mut room: i32 = -1;
    for e in edges.iter().filter(|e| e.wall == wall) {
        let t: f64 = dist(closest(position, e.a, e.b), position);
        if t < d {
            d = t;
            room = adjacent(*e, left);
        }
    }
    room
}

/// Whether one side of a wall faces more than one room.
pub(crate) fn several_rooms(edges: &[Stretch], wall: *mut Json, left: bool) -> bool {
    let mut rooms = edges
        .iter()
        .filter(|e| e.wall == wall)
        .map(|e| adjacent(*e, left));
    match rooms.next() {
        Some(first) => rooms.any(|room| room != first),
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn side_room(
    faces: *mut Faces,
    wall: *mut Json,
    left: bool,
    position: V,
) -> i32 {
    nearest_room(wall_edges(faces), wall, left, position)
}

#[no_mangle]
pub unsafe extern "C" fn shared_side(faces: *mut Faces, wall: *mut Json, left: bool) -> bool {
    several_rooms(wall_edges(faces), wall, left)
}

pub(crate) fn write_wall_side(out: &mut [i8; 128], left: bool, name: Option<&CStr>) -> bool {
    let side = if left { c"left" } else { c"right" };
    copy_label(out, side);
    let Some(name) = name else {
        return true;
    };
    if name.is_empty() || name.count_bytes() > 118 {
        return false;
    }
    let n = side.count_bytes();
    out[n] = b'@' as i8;
    copy_label(&mut out[n + 1..], name);
    true
}

/// # Safety
/// Tags in the detected graph must still belong to the live plan.
pub(crate) unsafe fn wall_finish_slot(
    faces: FaceView<'_>,
    wall: *mut Json,
    left: bool,
    room: i32,
    out: &mut [i8; 128],
) -> bool {
    let name = if !several_rooms(faces.edges(), wall, left) {
        None
    } else if let Some(found) = faces.room(room) {
        // SAFETY: the caller pins this room's optional tag during the lookup.
        Some(unsafe { PlanRef::from_raw(found.tag) }.id())
    } else {
        Some(c"outside")
    };
    write_wall_side(out, left, name)
}

/// # Safety
/// The graph and its tags are readable. Supply space for a 128-byte slot.
#[no_mangle]
pub unsafe extern "C" fn face_slot(
    faces: *mut Faces,
    wall: *mut Json,
    left: bool,
    room: i32,
    slot: *mut i8,
) -> bool {
    if slot.is_null() {
        return false;
    }
    let mut key = [0; 128];
    // SAFETY: build the complete key before writing the caller's buffer.
    let found = unsafe { wall_finish_slot(FaceView::from_raw(faces), wall, left, room, &mut key) };
    let n = fixed_cstr(&key).to_bytes_with_nul().len();
    unsafe {
        std::ptr::copy_nonoverlapping(key.as_ptr(), slot, n);
    }
    found
}

/// A surface key must fit the native 768-byte field, including the colon
/// and terminator. An overlong name must never alias a shorter valid one.
struct SurfaceKey {
    bytes: [u8; 768],
    len: usize,
}

impl SurfaceKey {
    fn new(owner: &CStr, slot: &CStr) -> Option<Self> {
        let name = owner.to_bytes();
        let start = name.len().checked_add(1)?;
        let len = start.checked_add(slot.count_bytes())?;
        if len >= 768 {
            return None;
        }
        let mut bytes = [0; 768];
        bytes[..name.len()].copy_from_slice(name);
        bytes[name.len()] = b':';
        bytes[start..len].copy_from_slice(slot.to_bytes());
        Some(Self { bytes, len })
    }

    fn name(&self) -> &CStr {
        CStr::from_bytes_with_nul(&self.bytes[..=self.len]).unwrap_or_default()
    }

    fn wall_side(&mut self, slot: &CStr) -> Option<&CStr> {
        let suffix = slot.to_bytes().iter().position(|&b| b == b'@')?;
        self.len = self
            .len
            .checked_sub(slot.count_bytes())?
            .checked_add(suffix)?;
        *self.bytes.get_mut(self.len)? = 0;
        Some(self.name())
    }
}

pub(crate) fn paint_key(owner: &CStr, slot: &CStr) -> Option<CString> {
    if owner.is_empty() || slot.is_empty() {
        return None;
    }
    Some(SurfaceKey::new(owner, slot)?.name().to_owned())
}

/// All material names returned by a lookup belong to these live trees,
/// the supplied owner, or static storage. A slot is only a search term.
#[derive(Clone, Copy)]
pub(crate) struct SurfaceLookup<'a> {
    pub(crate) plan: PlanRef<'a>,
    pub(crate) library: PlanRef<'a>,
    // Legacy component defaults use the scene's active library even when
    // a separate library was passed for an imported object.
    pub(crate) loaded: PlanRef<'a>,
}

impl<'a> SurfaceLookup<'a> {
    /// # Safety
    /// The supplied trees and current scene library must stay readable and
    /// unchanged for the borrow, including any returned text.
    pub(crate) unsafe fn read(lib: Library, p: *mut Json) -> Self {
        let loaded = if rendering_copy() || editor_available() {
            scene_library()
        } else {
            lib
        };
        // SAFETY: all three roots are pinned by the caller.
        unsafe {
            Self {
                plan: PlanRef::from_raw(p),
                library: PlanRef::from_raw(lib.data),
                loaded: PlanRef::from_raw(loaded.data),
            }
        }
    }

    /// # Safety
    /// The active plan and scene library must outlive this read and its results.
    pub(crate) unsafe fn active(p: *mut Json) -> Self {
        let lib = scene_library();
        // SAFETY: no callbacks run between the two reads.
        unsafe { Self::read(lib, p) }
    }

    pub(crate) fn override_for(self, owner: PlanRef<'_>, slot: &CStr) -> &'a CStr {
        let materials = self.plan.field(c"materials");
        if owner.is_null() && slot == c"ground" {
            return materials.text(c"ground");
        }
        if owner.id().is_empty() || materials.is_null() {
            return c"";
        }
        let Some(mut key) = SurfaceKey::new(owner.id(), slot) else {
            return c"";
        };
        let name = materials.text(key.name());
        if !name.is_empty() {
            return name;
        }
        if slot == c"surface" && owner.same_node(self.plan.field(c"terrain")) {
            return materials.text(c"terrain:terrain");
        }
        if slot == c"duct" && !run_definition(self.loaded, owner).is_null() {
            return SurfaceKey::new(owner.id(), c"pipe")
                .map_or(c"", |pipe| materials.text(pipe.name()));
        }
        key.wall_side(slot).map_or(c"", |side| materials.text(side))
    }

    fn wall(self, owner: PlanRef<'a>, slot: &[u8]) -> &'a CStr {
        let (kind, side) = if let Some(side) = slot.strip_prefix(b"lower-") {
            (owner.field(c"pony").text(c"lowerTypeId"), side)
        } else {
            (owner.text(c"typeId"), slot)
        };
        let layers = self.plan.field(c"wallTypes").find_id(kind).field(c"layers");
        let left = side.first() == Some(&b'l');
        let index = if left != owner.flag(c"reverseLayers") {
            0
        } else {
            layers.count() - 1
        };
        let material = layers.at(index).text(c"material");
        if material == c"drywall" {
            c"paint-white"
        } else if !material.is_empty() {
            material
        } else if matches!(
            owner.text(c"kind").to_bytes(),
            b"foundation" | b"slab-footing"
        ) {
            c"concrete"
        } else if owner.is(c"typeId", c"glass-wall") {
            c"glass-clear"
        } else {
            c"paint-white"
        }
    }

    fn floor(self, owner: PlanRef<'a>) -> &'a CStr {
        if let Some(kind) = room_platform_kind(self.loaded, self.plan, owner) {
            let name = if self.library.is_null() || self.loaded.same_node(self.library) {
                kind
            } else {
                room_use(self.library, self.plan, owner)
            };
            if name == c"deck" {
                c"decking-cedar"
            } else {
                c"concrete-broom"
            }
        } else if owner.is(c"type", c"garage") {
            c"concrete"
        } else {
            c"floor-oak"
        }
    }

    fn wall_cap(self, pony: PlanRef<'_>) -> &'static CStr {
        let kind = self
            .plan
            .field(c"wallTypes")
            .find_id(pony.text(c"lowerTypeId"));
        let face = kind.field(c"layers").at(0).text(c"material").to_bytes();
        if face == b"flagstone"
            || face.starts_with(b"stone")
            || face.starts_with(b"brick")
            || face.starts_with(b"block")
            || face.starts_with(b"concrete")
        {
            c"concrete"
        } else {
            c"trim-white"
        }
    }

    pub(crate) fn default_for(self, owner: PlanRef<'a>, slot: &CStr) -> &'a CStr {
        let part = slot.to_bytes();
        if !owner.is_null() && owner.same_node(self.plan.field(c"foundation")) {
            return if matches!(part, b"beam" | b"post") {
                c"wood-oak"
            } else {
                c"concrete"
            };
        }
        let wall = !owner.field(c"wallId").is_null();
        match part {
            b"face" if wall && !owner.field(c"s0").is_null() => return c"stone-ledgestone",
            b"floor" => return self.floor(owner),
            b"ceiling" => return c"paint-ceiling",
            _ if owner.is_null() => return c"",
            b"pipe" | b"duct" if !run_definition(self.loaded, owner).is_null() => {
                let spec = pipe_material_spec(self.loaded, owner);
                let name = spec.field(c"matByKind").text(owner.text(c"kind"));
                return if name.is_empty() {
                    spec.text(c"mat")
                } else {
                    name
                };
            }
            _ if part.starts_with(b"molding") => {
                let material = owner.text(c"material");
                if !material.is_empty() {
                    return material;
                }
                let default = self.plan.settings().field(c"moldings").text(c"material");
                return if default.is_empty() {
                    c"trim-white"
                } else {
                    default
                };
            }
            _ => {}
        }
        let kind = owner.text(c"kind");
        if wall
            && !owner.field(c"offset").is_null()
            && matches!(kind.to_bytes(), b"door" | b"window" | b"opening")
        {
            let material = self.opening(owner, slot);
            if !material.is_empty() {
                return material;
            }
        }
        if !cabinet_spec(self.loaded, owner).is_null() {
            return self.cabinet(owner, slot);
        }
        if matches!(part, b"countertop" | b"backsplash") {
            let material = owner.text(c"material");
            return if material.is_empty() {
                self.cabinet(owner, slot)
            } else {
                material
            };
        }
        if part == b"cap" && !owner.field(c"pony").is_null() {
            return self.wall_cap(owner.field(c"pony"));
        }
        if !owner.field(c"catalogId").is_null() {
            let name = catalog_definition(self.library, owner)
                .field(c"slots")
                .text(slot);
            if !name.is_empty() {
                return name;
            }
        }
        if part.starts_with(b"left") || part.starts_with(b"right") || part.starts_with(b"lower-") {
            return self.wall(owner, part);
        }
        match part {
            b"railing" | b"balusters" => {
                let style = if kind == c"deck-railing" {
                    owner.field(c"deckRail").text(c"style")
                } else {
                    owner.text(c"railingStyle")
                };
                if part == b"balusters" && style == c"metal" {
                    c"metal-black"
                } else {
                    rail_finish_name(owner, style)
                }
            }
            b"stringer" | b"tread" | b"treads" if owner.is(c"type", c"ramp") => c"concrete",
            b"tread" | b"treads" | b"rail" => c"wood-oak",
            b"panel" if owner.is(c"railStyle", c"glass") => c"glass-clear",
            b"panel" | b"walls" => c"paint-white",
            b"runner" => c"carpet-gray",
            b"baluster" | b"newel" if owner.is(c"type", c"spiral") => c"metal-black",
            b"baluster" if owner.is(c"railStyle", c"cable") => c"metal-stainless",
            b"baluster" | b"newel" => {
                let custom = owner.text(c"railingMaterial");
                if custom.is_empty() {
                    c"trim-white"
                } else {
                    custom
                }
            }
            b"framing" | b"sill" => c"lumber-spf",
            b"leaf" => c"door-white",
            b"hardware" => c"metal-brushed",
            b"frame" | b"glass"
                if !owner.field(c"planeId").is_null() && !owner.field(c"center").is_null() =>
            {
                if part == b"frame" {
                    c"window-frame-bronze"
                } else {
                    c"glass-tinted"
                }
            }
            b"glass" => c"glass-clear",
            b"frame" | b"casing" | b"trim" | b"riser" | b"risers" | b"stringer" => c"trim-white",
            b"soffit" => self.plan.settings().text(c"roofSoffitMaterial"),
            b"gutter" => self.plan.settings().text(c"roofGutterMaterial"),
            b"fascia" => self.plan.settings().text(c"roofFasciaMaterial"),
            b"shaft" => self.plan.settings().text(c"roofCeilingMaterial"),
            _ => {
                if matches!(part, b"surface" | b"decking" | b"body") {
                    let custom = owner.text(c"material");
                    if !custom.is_empty() {
                        return custom;
                    }
                    if part == b"decking" || (kind == c"patio" && !owner.field(c"pts").is_null()) {
                        return default_surface(kind);
                    }
                    if owner.field(c"outline").is_null()
                        && (!owner.field(c"thickness").is_null() || !owner.field(c"top").is_null())
                    {
                        return c"concrete";
                    }
                }
                self.library
                    .field(c"materials")
                    .field(slot)
                    .key()
                    .unwrap_or(c"")
            }
        }
    }
}

/// # Safety
/// The plan, catalogs, detected graph and wall nodes are live. Returned text
/// is borrowed from the plan or catalog, never the temporary side buffer.
#[no_mangle]
pub unsafe extern "C" fn exterior_finish(lib: Library, p: *mut Json, faces: *mut Faces) -> *mut i8 {
    let (lookup, faces) = unsafe { (SurfaceLookup::read(lib, p), FaceView::from_raw(faces)) };
    for edge in faces.edges() {
        if (edge.left < 0) == (edge.right < 0) || dist(edge.a, edge.b) < 1.0 {
            continue;
        }
        let mut key = [0; 128];
        // SAFETY: this edge and its optional tags belong to the supplied graph.
        let owner = unsafe {
            wall_finish_slot(faces, edge.wall, edge.left < 0, -1, &mut key);
            PlanRef::from_raw(edge.wall)
        };
        let slot = fixed_cstr(&key);
        let mut name = lookup.override_for(owner, slot);
        if name.is_empty() {
            name = lookup.default_for(owner, slot);
        }
        if !name.is_empty() {
            return name.as_ptr().cast_mut();
        }
    }
    c"paint-white".as_ptr().cast_mut()
}

/// # Safety
/// The plan, owner and catalogs must be readable and slot terminated or null.
/// Returned text belongs to these trees or has static storage.
#[no_mangle]
pub unsafe extern "C" fn surface_default(
    lib: Library,
    p: *mut Json,
    o: *mut Json,
    slot: *mut i8,
) -> *mut i8 {
    if slot.is_null() {
        return c"".as_ptr().cast_mut();
    }
    // SAFETY: the input slot is used only as a query.
    unsafe { SurfaceLookup::read(lib, p).default_for(PlanRef::from_raw(o), CStr::from_ptr(slot)) }
        .as_ptr()
        .cast_mut()
}

/// Resolve the material before changing any of the drawing's lists.
/// A definition found in the drawing can already be the installed one.
pub(crate) fn install_named_finish(
    mut drawing: PlanEdit,
    library: PlanRef,
    catalog: PlanRef,
    name: &CStr,
) -> bool {
    let material = material_named(library, drawing.view(), name);
    let source = if material.is_null() {
        catalog.field(c"customMaterials").find_id(name)
    } else {
        material
    };
    FinishChange::from_catalog(drawing.view(), catalog, source)
        .is_some_and(|change| change.apply(drawing.reborrow()))
}

/// Resolve every borrowed name before installing anything. A catalog
/// material may already belong to the destination drawing.
pub(crate) fn apply_surface_choice(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    owner: &CStr,
    slot: &CStr,
    name: &CStr,
) -> bool {
    let Some(key) = paint_key(owner, slot) else {
        return false;
    };
    if !name.is_empty() && !install_named_finish(drawing.reborrow(), library, catalog, name) {
        return false;
    }
    set_surface(drawing, &key, Some(name))
}

pub(crate) fn set_surface(mut plan: PlanEdit<'_>, key: &CStr, name: Option<&CStr>) -> bool {
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        if plan.view().field(c"materials").kind() == NIL {
            plan.replace_object(c"materials");
        }
        let mut materials = plan.field(c"materials");
        if materials.view().kind() != OBJECT {
            return false;
        }
        materials.set_text(key, name);
    } else {
        plan.field(c"materials").unset(key);
    }
    true
}

/// # Safety
/// The plan must be editable, the owner readable, and supplied names
/// terminated. Any of the inputs can belong to the plan being updated.
#[no_mangle]
pub unsafe extern "C" fn assign_surface(
    p: *mut Json,
    owner: *mut Json,
    slot: *mut i8,
    name: *mut i8,
) -> bool {
    if slot.is_null() {
        return false;
    }
    // SAFETY: copy inputs before taking an exclusive edit of the tree.
    let Some(key) = (unsafe { paint_key(PlanRef::from_raw(owner).id(), CStr::from_ptr(slot)) })
    else {
        return false;
    };
    let value = (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_owned());
    set_surface(unsafe { PlanEdit::from_raw(p) }, &key, value.as_deref())
}

/// # Safety
/// The plan, owner and scene catalog must be readable. The slot must be
/// terminated or null. The result belongs to the plan or is static.
#[no_mangle]
pub unsafe extern "C" fn surface_override(
    p: *mut Json,
    owner: *mut Json,
    slot: *mut i8,
) -> *mut i8 {
    if slot.is_null() {
        return c"".as_ptr().cast_mut();
    }
    unsafe { SurfaceLookup::active(p).override_for(PlanRef::from_raw(owner), CStr::from_ptr(slot)) }
        .as_ptr()
        .cast_mut()
}

/// # Safety
/// The live scene has exclusive access to its book. The owner and names
/// must be readable independently of any storage that book may reallocate.
#[no_mangle]
pub unsafe extern "C" fn surface_finish(
    s: *mut Scene,
    mut o: *mut Json,
    slot: *mut i8,
    base: *mut i8,
    mut fallback: u32,
) -> u32 {
    if s.is_null() || slot.is_null() {
        return fallback;
    }
    if !(*s).proxy.is_null() {
        o = (*s).proxy;
    }
    // SAFETY: the scene, definition nodes, and optional strings stay live
    // throughout this call. No mutable book access overlaps the lookup.
    let (lookup, owner, slot, base, table) = unsafe {
        (
            SurfaceLookup::read((*s).lib, (*s).plan),
            PlanRef::from_raw(o),
            CStr::from_ptr(slot),
            if base.is_null() {
                c""
            } else {
                CStr::from_ptr(base)
            },
            MaterialTable::read((*s).book),
        )
    };
    let mut name = lookup.override_for(owner, slot);
    if name.is_empty() {
        name = base;
    }
    if let Some(previous) = table.finish(fallback) {
        if name.is_empty() {
            // SAFETY: the scene still owns the referenced material definition.
            name = unsafe { PlanRef::from_raw(table.definition(previous.map)) }.id();
        }
        fallback = previous.rgb;
    }
    if name.is_empty() {
        name = lookup.default_for(owner, slot);
    }
    let def = material_named(lookup.library, lookup.plan, name);
    let rgb = base_color(def, fallback);
    // SAFETY: the scene builder holds the only writable book for this
    // operation. The temporary read above ends before either array grows.
    let Some(book) = (unsafe { SceneBook::borrow((*s).book) }) else {
        return rgb;
    };
    if owner.id().is_empty() && (*s).room < 0 && slot != c"ground" {
        return rgb;
    }
    if book.0.count >= FINISH_LIMIT {
        book.0.limited = true;
        return rgb;
    }
    let index = map_index(book, lookup, def, owner);
    book.intern(
        FinishRef {
            owner: o,
            level: (*s).level,
            map: index,
            room: (*s).room,
            rgb,
            molding: (*s).molding,
            ..Default::default()
        },
        slot,
    )
}

pub(crate) fn fresh_id(mut item: PlanEdit<'_>, prefix: &CStr) {
    let serial = entity_name(b'm');
    let key = bounded_label(&[prefix, c":", &serial], 127);
    item.set_text(c"id", &key);
}

pub(crate) fn draft_finish(
    library: PlanRef<'_>,
    source: PlanRef<'_>,
    keep_id: bool,
) -> json::Owned {
    let mut draft = source.duplicate().unwrap_or_else(json::Owned::empty_object);
    let mut item = draft.edit();
    if source.is_null() {
        item.set_text(c"name", c"Custom Material");
        item.set_text(c"color", c"#c8c4bc");
    } else {
        let generator = texture_generator(library, source);
        let params = source.field(c"textureParams");
        let accent = generator.text(c"accent");
        let primary = params.text(generator.text(c"primary"));
        if source.same_node(library.field(c"materials").field(source.id()))
            && parse_color(primary.to_bytes(), false).is_some()
        {
            item.set_text(c"color", primary);
        }
        if source.field(c"accent").is_null()
            && !accent.is_empty()
            && parse_color(params.text(accent).to_bytes(), false).is_some()
        {
            item.set_text(c"accent", params.text(accent));
        }
        if source.field(c"glow").is_null() && !source.field(c"emissiveIntensity").is_null() {
            item.set_number(c"glow", source.num(c"emissiveIntensity"));
        }
        if !keep_id {
            let mut name = [0; 1024];
            write_suffixed_label(&mut name, source.text(c"name"), " (copy)");
            let label =
                CString::new(String::from_utf16_lossy(wide_content(&name))).unwrap_or_default();
            item.set_text(c"name", &label);
            item.unset(c"category");
            item.set_text(c"basedOn", source.id());
        }
    }
    if !keep_id || item.view().id().is_empty() {
        fresh_id(draft.edit(), c"custom");
    }
    sanitize_material(draft.edit());
    draft
}

/// # Safety
/// The source must be null or live for this read. The caller owns the returned copy.
#[no_mangle]
pub unsafe extern "C" fn material_draft(source: *mut Json, keep_id: bool) -> *mut Json {
    // SAFETY: nothing borrowed from the scene escapes in the new tree.
    let (library, source) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(source),
        )
    };
    draft_finish(library, source, keep_id).into_raw()
}

const CUSTOM_MATERIAL_LIMIT: i32 = 2048;

/// A replacement stays in its original slot. The returned row borrows
/// the destination and cannot survive a later edit of the same list.
pub(crate) fn store_finish(mut plan: PlanEdit<'_>, mut draft: json::Owned) -> PlanRef<'_> {
    if draft.view().id().is_empty() {
        return PlanRef::empty();
    }
    sanitize_material(draft.edit());
    let mut list = plan.ensure_array(c"customMaterials");
    if list.view().kind() != ARRAY {
        return PlanRef::empty();
    }
    let existing =
        (0..list.view().count()).find(|&index| list.view().at(index).is(c"id", draft.view().id()));
    let mut replaced = None;
    let index = if let Some(index) = existing {
        let Some(old) = list.exchange(index, draft) else {
            return PlanRef::empty();
        };
        replaced = picture_id(old.view()).map(CStr::to_owned);
        index
    } else {
        let index = list.view().count();
        if index >= CUSTOM_MATERIAL_LIMIT || !list.append_owned(draft) {
            return PlanRef::empty();
        }
        index
    };
    if let Some(id) = replaced {
        drop_generated_picture(plan.reborrow(), &id);
    }
    plan.into_view().field(c"customMaterials").at(index)
}

/// # Safety
/// The plan is editable and the draft is null or readable. The draft may
/// itself be an existing material that this call replaces.
#[no_mangle]
pub unsafe extern "C" fn save_material(p: *mut Json, draft: *mut Json) -> *mut Json {
    // SAFETY: take an independent copy before editing the destination.
    let Some(copy) = (unsafe { PlanRef::from_raw(draft) }).duplicate() else {
        return null_mut();
    };
    store_finish(unsafe { PlanEdit::from_raw(p) }, copy)
        .as_ptr()
        .cast_mut()
}

enum Blend<'a> {
    Existing(PlanRef<'a>),
    New(json::Owned),
}

fn blend<'a>(
    lookup: SurfaceLookup<'a>,
    user: PlanRef<'a>,
    mut base: PlanRef<'a>,
    paint: PlanRef<'_>,
) -> Option<Blend<'a>> {
    if base.text(c"texture").is_empty() || paint.is_null() || !paint.text(c"texture").is_empty() {
        return None;
    }
    let mark = c"--PAINTED: ";
    if base
        .text(c"name")
        .to_bytes()
        .windows(mark.count_bytes())
        .any(|s| s == mark.to_bytes())
    {
        let id = base.text(c"basedOn");
        let original = material_named(lookup.library, lookup.plan, id);
        let original = if original.is_null() {
            user.field(c"customMaterials").find_id(id)
        } else {
            original
        };
        if !original.is_null() {
            base = original;
        }
    }
    let name = bounded_label(&[base.text(c"name"), mark, paint.text(c"name")], 539);
    let tint = paint.text(c"color");
    let existing = lookup
        .plan
        .field(c"customMaterials")
        .children()
        .find(|item| {
            item.is(c"basedOn", base.id())
                && item.is(c"name", &name)
                && item
                    .text(c"tint")
                    .to_bytes()
                    .eq_ignore_ascii_case(tint.to_bytes())
        });
    if let Some(item) = existing {
        return Some(Blend::Existing(item));
    }
    let mut draft = draft_finish(lookup.library, base, false);
    let mut item = draft.edit();
    item.set_text(c"name", &name);
    item.set_text(c"category", c"Blended");
    item.set_text(c"tint", tint);
    Some(Blend::New(draft))
}

/// # Safety
/// The plan must be editable and the other inputs readable. The result
/// belongs to the plan, including when a matching blend already existed.
#[no_mangle]
pub unsafe extern "C" fn blend_material(
    p: *mut Json,
    base: *mut Json,
    paint: *mut Json,
) -> *mut Json {
    // SAFETY: finish all reads, including those of plan-owned inputs, before
    // transferring the independent draft into the plan.
    let result = unsafe {
        let user = if editor_available() && !rendering_copy() {
            PlanRef::from_raw(app().catalog.get())
        } else {
            PlanRef::empty()
        };
        blend(
            SurfaceLookup::active(p),
            user,
            PlanRef::from_raw(base),
            PlanRef::from_raw(paint),
        )
    };
    match result {
        None => null_mut(),
        Some(Blend::Existing(item)) => item.as_ptr().cast_mut(),
        Some(Blend::New(draft)) => store_finish(unsafe { PlanEdit::from_raw(p) }, draft)
            .as_ptr()
            .cast_mut(),
    }
}

/// The stored size of every embedded image, which the plan limits to 16 MiB.
fn texture_bytes(p: PlanRef<'_>) -> usize {
    p.field(c"textures")
        .children()
        .map(picture_bytes)
        .fold(0, usize::saturating_add)
}

fn picture_bytes(image: PlanRef<'_>) -> usize {
    image.text(c"dataUrl").count_bytes() + image.text(c"reliefUrl").count_bytes()
}

/// The slot of an image made by the Material Generator, when no more than
/// `users` materials, surfaces or tracings refer to it.
fn generated_picture(plan: PlanRef<'_>, id: &CStr, users: usize) -> Option<i32> {
    let pictures = plan.field(c"textures");
    let index = pictures.id_index(id)?;
    if !pictures.at(index).flag(c"generated") {
        return None;
    }
    let uses = plan
        .field(c"customMaterials")
        .children()
        .filter_map(picture_id)
        .chain(plan.field(c"materials").children().filter_map(|entry| {
            let key = entry.as_text().to_bytes_with_nul().strip_prefix(b"asset:")?;
            CStr::from_bytes_with_nul(key).ok()
        }))
        .chain(traced_images(plan))
        .filter(|&used| used == id)
        .count();
    (uses <= users).then_some(index)
}

/// Redrawing a generated material must not leave its old image behind.
fn drop_generated_picture(mut plan: PlanEdit<'_>, id: &CStr) {
    if let Some(index) = generated_picture(plan.view(), id, 0) {
        plan.field(c"textures").remove(index);
    }
}

const TEXTURE_COUNT_LIMIT: i32 = 256;
const TEXTURE_BYTE_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PictureSource {
    // An exact installation must never change an existing image's bytes.
    Exact,
    // Local clipboard references already belong to this drawing.
    Local,
    // An image from a different document can share an ID by accident.
    External,
}

/// Resolve all references before changing the destination. The source may
/// itself be a member of its texture list, including for native callers.
enum PictureTransfer {
    Existing(i32),
    Insert(json::Owned),
}

fn same_image(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    a.is(c"dataUrl", b.text(c"dataUrl")) && a.text(c"reliefUrl") == b.text(c"reliefUrl")
}

fn same_picture<'a>(items: PlanRef<'a>, photo: PlanRef<'_>) -> Option<PlanRef<'a>> {
    let url = photo.text(c"dataUrl");
    if url.is_empty() {
        return None;
    }
    items.children().find(|old| {
        old.same_node(photo)
            || (!old.id().is_empty() && old.id().count_bytes() <= 240 && same_image(*old, photo))
    })
}

pub(crate) fn picture_id(material: PlanRef<'_>) -> Option<&CStr> {
    material
        .text(c"texture")
        .to_bytes_with_nul()
        .strip_prefix(b"asset:")
        .and_then(|value| CStr::from_bytes_with_nul(value).ok())
}

fn linked_picture<'a>(plan: PlanRef<'a>, material: PlanRef<'_>) -> PlanRef<'a> {
    picture_id(material).map_or(PlanRef::empty(), |id| plan.field(c"textures").find_id(id))
}

fn reuse_picture<'a>(
    dest: PlanRef<'a>,
    mut material: PlanEdit<'_>,
    photo: PlanRef<'a>,
) -> PlanRef<'a> {
    let Some(existing) = same_picture(dest.field(c"textures"), photo) else {
        return photo;
    };
    if !existing.same_node(photo) {
        material.set_text(c"texture", &bounded_label(&[c"asset:", existing.id()], 255));
    }
    existing
}

fn texture_fits(used: usize, added: usize) -> bool {
    used.checked_add(added)
        .is_some_and(|total| total <= TEXTURE_BYTE_LIMIT)
}

impl PictureTransfer {
    fn prepare(dest: PlanRef<'_>, photo: PlanRef<'_>, source: PictureSource) -> Option<Self> {
        if photo.is_null() || photo.id().is_empty() {
            return None;
        }
        let items = dest.field(c"textures");
        let same = items.find_id(photo.id());
        if !same.is_null() && (source == PictureSource::Local || same_image(same, photo)) {
            return items
                .child_index(same.as_ptr().cast_mut())
                .map(Self::Existing);
        }
        if source == PictureSource::External {
            if let Some(reused) = same_picture(items, photo) {
                return items
                    .child_index(reused.as_ptr().cast_mut())
                    .map(Self::Existing);
            }
        } else if !same.is_null() {
            return None;
        }
        if !matches!(items.kind(), NIL | ARRAY)
            || items.count() >= TEXTURE_COUNT_LIMIT
            || !texture_fits(texture_bytes(dest), picture_bytes(photo))
        {
            return None;
        }
        let mut copy = photo.copy_as_item()?;
        if !same.is_null() {
            // At most one collision per existing ID. Do not spin on a
            // damaged list or a failing source of unique identifiers.
            for _ in 0..=items.count() {
                fresh_id(copy.edit(), c"img");
                if items.find_id(copy.view().id()).is_null() {
                    return Some(Self::Insert(copy));
                }
            }
            return None;
        }
        Some(Self::Insert(copy))
    }

    /// Complete a transfer on the same destination without dispatching.
    fn install(self, mut dest: PlanEdit<'_>) -> Option<PlanRef<'_>> {
        let index = match self {
            Self::Existing(index) => index,
            Self::Insert(copy) => {
                let mut items = dest.ensure_array(c"textures");
                let index = items.view().count();
                if !items.append_owned(copy) {
                    return None;
                }
                index
            }
        };
        let saved = dest.into_view().field(c"textures").at(index);
        (!saved.is_null()).then_some(saved)
    }
}

pub(crate) fn import_picture_data<'a>(
    dest: PlanEdit<'a>,
    photo: PlanRef<'_>,
    external: bool,
) -> Option<PlanRef<'a>> {
    let source = if external {
        PictureSource::External
    } else {
        PictureSource::Local
    };
    PictureTransfer::prepare(dest.view(), photo, source)?.install(dest)
}

fn install_picture(dest: PlanEdit<'_>, photo: PlanRef<'_>) -> bool {
    PictureTransfer::prepare(dest.view(), photo, PictureSource::Exact)
        .and_then(|action| action.install(dest))
        .is_some()
}

/// Include tracing overlays placed directly or inside CAD blocks.
fn traced_images(plan: PlanRef<'_>) -> impl Iterator<Item = &CStr> {
    let drawings = plan.field(c"cadShapes").children();
    let blocks = plan
        .field(c"cadBlockDefs")
        .children()
        .flat_map(|block| block.field(c"shapes").children());
    drawings.chain(blocks).map(|shape| shape.text(c"imageId"))
}

/// # Safety
/// Lend a writable drawing and a readable picture for this call. The
/// returned texture belongs to the drawing, which may contain the source.
#[no_mangle]
pub unsafe extern "C" fn transfer_texture(
    dest: *mut Json,
    source: *mut Json,
    external: bool,
) -> *mut Json {
    let mode = if external {
        PictureSource::External
    } else {
        PictureSource::Local
    };
    let job = unsafe {
        PictureTransfer::prepare(PlanRef::from_raw(dest), PlanRef::from_raw(source), mode)
    };
    // SAFETY: all source borrows have ended, including the aliasing case.
    job.and_then(|job| job.install(unsafe { PlanEdit::from_raw(dest) }))
        .map_or(null_mut(), |stored| stored.as_ptr().cast_mut())
}

/// Track only identifiers present in the texture list, not every material
/// or drawing in the plan. Scan the references once for all stored images.
fn texture_usage(p: PlanRef<'_>) -> Vec<bool> {
    let textures = p.field(c"textures");
    if textures.count() == 0 {
        return Vec::new();
    }
    let mut referenced = textures
        .children()
        .map(|image| (image.id().to_bytes(), false))
        .collect::<std::collections::HashMap<_, _>>();
    let assets = p
        .field(c"customMaterials")
        .children()
        .map(|m| m.text(c"texture"))
        .chain(p.field(c"materials").children().map(PlanRef::as_text))
        .filter_map(|key| key.to_bytes().strip_prefix(b"asset:"));
    for key in assets.chain(traced_images(p).map(CStr::to_bytes)) {
        if let Some(used) = referenced.get_mut(key) {
            *used = true;
        }
    }
    textures
        .children()
        .map(|image| {
            referenced
                .get(image.id().to_bytes())
                .copied()
                .unwrap_or(false)
        })
        .collect()
}

fn unused_textures(plan: PlanRef<'_>) -> i32 {
    texture_usage(plan)
        .into_iter()
        .filter(|used| !*used)
        .count() as i32
}

fn purge_textures(mut plan: PlanEdit<'_>) -> i32 {
    let keep = texture_usage(plan.view());
    let count = keep.iter().filter(|&&used| !used).count() as i32;
    if count > 0 {
        plan.field(c"textures").retain_slots(&keep);
    }
    count
}

/// # Safety
/// The tree must be readable for a count and editable when erasing.
/// Finish all reads before freeing any texture that is no longer used.
#[no_mangle]
pub unsafe extern "C" fn discard_textures(p: *mut Json, erase: bool) -> i32 {
    if erase {
        purge_textures(unsafe { PlanEdit::from_raw(p) })
    } else {
        unused_textures(unsafe { PlanRef::from_raw(p) })
    }
}

fn equivalent_finish(a: PlanRef<'_>, b: PlanRef<'_>, root: bool) -> bool {
    if a.is_null() || b.is_null() || a.kind() != b.kind() {
        return a.same_node(b);
    }
    match a.kind() {
        STRING => a.as_text() == b.as_text(),
        NUMBER | J_BOOL => a.scalar_number() == b.scalar_number(),
        ARRAY => {
            a.count() == b.count()
                && a.children()
                    .zip(b.children())
                    .all(|(x, y)| equivalent_finish(x, y, false))
        }
        OBJECT => {
            let included =
                |key: &CStr| !root || !matches!(key.to_bytes(), b"id" | b"category" | b"basedOn");
            a.children().all(|part| {
                let Some(key) = part.key() else {
                    return false;
                };
                !included(key) || (b.has(key) && equivalent_finish(part, b.field(key), false))
            }) && b
                .children()
                .all(|part| part.key().is_some_and(|key| !included(key) || a.has(key)))
        }
        _ => true,
    }
}

enum FinishChange {
    Present,
    Add {
        draft: json::Owned,
        image: Option<PictureTransfer>,
    },
}

impl FinishChange {
    fn from_catalog(plan: PlanRef<'_>, catalog: PlanRef<'_>, item: PlanRef<'_>) -> Option<Self> {
        if item.is_null() {
            return None;
        }
        let list = plan.field(c"customMaterials");
        if !item.id().to_bytes().starts_with(b"user:") || !list.find_id(item.id()).is_null() {
            return Some(Self::Present);
        }
        if (!list.is_null() && list.kind() != ARRAY) || list.count() >= CUSTOM_MATERIAL_LIMIT {
            return None;
        }
        let image = if let Some(id) = picture_id(item) {
            let photo = catalog.field(c"textures").find_id(id);
            Some(PictureTransfer::prepare(plan, photo, PictureSource::Exact)?)
        } else {
            None
        };
        Some(Self::Add {
            draft: item.duplicate()?,
            image,
        })
    }

    fn to_catalog(
        library: PlanRef<'_>,
        catalog: PlanRef<'_>,
        dest: PlanRef<'_>,
        source: PlanRef<'_>,
        item: PlanRef<'_>,
        folder: &CStr,
        pending: PlanRef<'_>,
    ) -> Option<Self> {
        if item.is_null() || dest.is_null() {
            return None;
        }
        let list = dest.field(c"customMaterials");
        let mut draft = draft_finish(library, item, true);
        let asset = picture_id(draft.view()).is_some();
        let mut picture = PlanRef::empty();
        if asset {
            picture = if pending.is_null() {
                linked_picture(source, draft.view())
            } else {
                pending
            };
            if picture.is_null() {
                picture = linked_picture(catalog, draft.view());
            }
            picture = reuse_picture(dest, draft.edit(), picture);
        }
        if list
            .children()
            .any(|old| equivalent_finish(old, draft.view(), true))
        {
            return Some(Self::Present);
        }
        if list.count() >= CUSTOM_MATERIAL_LIMIT || (!list.is_null() && list.kind() != ARRAY) {
            return None;
        }
        let base = item.text(c"basedOn");
        draft
            .edit()
            .set_text(c"basedOn", if base.is_empty() { item.id() } else { base });
        draft.edit().set_text(c"category", folder);
        fresh_id(draft.edit(), c"user");
        let image = if asset {
            Some(PictureTransfer::prepare(
                dest,
                picture,
                PictureSource::Exact,
            )?)
        } else {
            None
        };
        Some(Self::Add { draft, image })
    }

    fn apply(self, mut dest: PlanEdit<'_>) -> bool {
        let Self::Add { draft, image } = self else {
            return true;
        };
        if image.is_some_and(|image| image.install(dest.reborrow()).is_none()) {
            return false;
        }
        !store_finish(dest, draft).is_null()
    }
}

pub(crate) fn install_finish(
    mut plan: PlanEdit<'_>,
    catalog: PlanRef<'_>,
    item: PlanRef<'_>,
) -> bool {
    FinishChange::from_catalog(plan.view(), catalog, item)
        .is_some_and(|job| job.apply(plan.reborrow()))
}

/// # Safety
/// The plan is editable and the catalog and selected finish are live on
/// the editor thread. The selected finish may already belong to the plan.
#[no_mangle]
pub unsafe extern "C" fn catalog_install(p: *mut Json, m: *mut Json) -> bool {
    let catalog = if editor_available() {
        unsafe { PlanRef::from_raw(app().catalog.get()) }
    } else {
        PlanRef::empty()
    };
    let job =
        unsafe { FinishChange::from_catalog(PlanRef::from_raw(p), catalog, PlanRef::from_raw(m)) };
    // SAFETY: the job holds only detached data and no source references.
    job.is_some_and(|job| job.apply(unsafe { PlanEdit::from_raw(p) }))
}

/// Find assignments in document order before installing anything. Updating
/// the top-level material lists can reallocate the very slots being scanned.
fn finish_assignments<'a>(plan: PlanRef<'_>, catalog: PlanRef<'a>) -> Vec<PlanRef<'a>> {
    let available = catalog.field(c"customMaterials");
    if available.count() == 0 {
        return Vec::new();
    }
    let mut pending = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut stack = vec![(plan, 0, false)];
    while let Some((parent, index, group)) = stack.pop() {
        if index >= parent.count() {
            continue;
        }
        stack.push((parent, index + 1, group));
        let part = parent.at(index);
        let key = part.key().unwrap_or(c"").to_bytes();
        if matches!(part.kind(), OBJECT | ARRAY) {
            if !parent.same_node(plan) || !matches!(key, b"customMaterials" | b"textures") {
                stack.push((part, 0, matches!(key, b"materials" | b"mat")));
            }
            continue;
        }
        let id = part.as_text();
        if !id.to_bytes().starts_with(b"user:")
            || !(group
                || matches!(key, b"material" | b"finish" | b"ceiling" | b"floor")
                || key.windows(8).any(|s| s == b"Material"))
        {
            continue;
        }
        let item = available.find_id(id);
        if !item.is_null() && seen.insert(item.id()) {
            pending.push(item);
        }
    }
    pending
}

pub(crate) fn adopt_catalog(mut plan: PlanEdit<'_>, catalog: PlanRef<'_>) -> bool {
    let items = finish_assignments(plan.view(), catalog);
    items
        .into_iter()
        .all(|item| install_finish(plan.reborrow(), catalog, item))
}

/// # Safety
/// The plan is editable, the user catalog is readable, and the trees
/// have separate owners. The operation must run on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn adopt_finishes(p: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let catalog = app().catalog.get();
    if p == catalog {
        return true;
    }
    unsafe { adopt_catalog(PlanEdit::from_raw(p), PlanRef::from_raw(catalog)) }
}

enum FinishTransfer {
    Existing(i32),
    Insert { draft: json::Owned, rename: bool },
}

impl FinishTransfer {
    fn prepare(dest: PlanRef<'_>, source: PlanRef<'_>, external: bool) -> Option<Self> {
        let list = dest.field(c"customMaterials");
        let same = list.find_id(source.id());
        if !same.is_null() {
            if !external || same.same_node(source) || equivalent_finish(same, source, true) {
                return list
                    .child_index(same.as_ptr().cast_mut())
                    .map(Self::Existing);
            }
            if let Some(index) =
                (0..list.count()).find(|&index| equivalent_finish(list.at(index), source, true))
            {
                return Some(Self::Existing(index));
            }
        }
        let mut draft = source.duplicate()?;
        if !same.is_null() {
            for _ in 0..=list.count() {
                fresh_id(draft.edit(), c"custom");
                if list.find_id(draft.view().id()).is_null() {
                    return Some(Self::Insert {
                        draft,
                        rename: true,
                    });
                }
            }
            return None;
        }
        Some(Self::Insert {
            draft,
            rename: false,
        })
    }

    fn apply(self, dest: PlanEdit<'_>) -> PlanRef<'_> {
        match self {
            Self::Existing(index) => dest.into_view().field(c"customMaterials").at(index),
            Self::Insert { draft, .. } => store_finish(dest, draft),
        }
    }
}

/// The caller owns a separate draft and only needs the stored definition.
/// Any replacement ID is read from the destination after insertion.
pub(crate) fn import_finish_data<'a>(
    dest: PlanEdit<'a>,
    draft: PlanRef<'_>,
    external: bool,
) -> Option<PlanRef<'a>> {
    let saved = FinishTransfer::prepare(dest.view(), draft, external)?.apply(dest);
    (!saved.is_null()).then_some(saved)
}

/// # Safety
/// Lend a writable destination and a live draft. A conflicting external
/// draft must be separately editable so its new identifier can be returned.
/// The returned row is owned by the destination.
#[no_mangle]
pub unsafe extern "C" fn transfer_finish(
    dest: *mut Json,
    draft: *mut Json,
    external: bool,
) -> *mut Json {
    let Some(job) = (unsafe {
        FinishTransfer::prepare(PlanRef::from_raw(dest), PlanRef::from_raw(draft), external)
    }) else {
        return null_mut();
    };
    if let FinishTransfer::Insert {
        draft: copy,
        rename: true,
    } = &job
    {
        unsafe { PlanEdit::from_raw(draft) }.set_text(c"id", copy.view().id());
    }
    job.apply(unsafe { PlanEdit::from_raw(dest) })
        .as_ptr()
        .cast_mut()
}

/// # Safety
/// Use the editor's live catalog and library. The three inputs may point
/// into that catalog, so finish all reads before installing the new entry.
#[no_mangle]
pub unsafe extern "C" fn catalog_take(p: *mut Json, m: *mut Json, folder: *mut i8) -> bool {
    if !editor_available() {
        return false;
    }
    let dest = app().catalog.get();
    let job = unsafe {
        let catalog = PlanRef::from_raw(dest);
        let folder = if folder.is_null() {
            c""
        } else {
            CStr::from_ptr(folder)
        };
        FinishChange::to_catalog(
            PlanRef::from_raw(scene_library().data),
            catalog,
            catalog,
            PlanRef::from_raw(p),
            PlanRef::from_raw(m),
            folder,
            PlanRef::empty(),
        )
    };
    job.is_some_and(|job| job.apply(unsafe { PlanEdit::from_raw(dest) }))
}

#[derive(Clone, Copy)]
pub(crate) struct FinishSources<'a> {
    pub(crate) library: PlanRef<'a>,
    pub(crate) drawing: PlanRef<'a>,
    pub(crate) catalog: PlanRef<'a>,
}

impl<'a> FinishSources<'a> {
    pub(crate) fn material(self, name: &CStr) -> PlanRef<'a> {
        let found = material_named(self.library, self.drawing, name);
        if !found.is_null() {
            found
        } else {
            self.catalog.field(c"customMaterials").find_id(name)
        }
    }

    fn texture_options(self, draft: PlanRef<'_>) -> json::Owned {
        let mut rows = json::Owned::empty_array();
        let mut list = rows.edit();
        list.append_owned(named_choice(c"", c"Solid color"));
        for generator in self.library.field(c"generators").children() {
            list.append_owned(named_choice(generator.id(), generator.text(c"label")));
        }
        let texture = draft.text(c"texture");
        for (source, current_only) in [(self.drawing, false), (self.catalog, true)] {
            for asset in source.field(c"textures").children() {
                let key = bounded_label(&[c"asset:", asset.id()], 255);
                if (!current_only || texture == key.as_c_str())
                    && list.view().find_id(&key).is_null()
                {
                    list.append_owned(named_choice(&key, asset.text(c"name")));
                }
            }
        }
        if !texture.is_empty() && list.view().find_id(texture).is_null() {
            list.append_owned(named_choice(texture, draft.text(c"name")));
        }
        rows
    }

    fn init_texture(self, mut material: PlanEdit<'_>) {
        let generator = texture_generator(self.library, material.view());
        material.unset(c"textureParams");
        if material.view().text(c"texture").is_empty() {
            for key in [c"texture", c"tile", c"offset", c"angle", c"bump", c"tint"] {
                material.unset(key);
            }
            material.field(c"_edit").set_flag(c"blend", false);
            return;
        }
        if !generator.is_null() {
            let params = generator.field(c"defaults");
            material.replace(
                c"textureParams",
                params.duplicate().unwrap_or_else(json::Owned::empty_object),
            );
            let primary = params.text(generator.text(c"primary"));
            let accent = params.text(generator.text(c"accent"));
            if !material.view().field(c"_edit").flag(c"touched")
                && parse_color(primary.to_bytes(), false).is_some()
            {
                material.set_text(c"color", primary);
            }
            if material.view().text(c"accent").is_empty()
                && parse_color(accent.to_bytes(), false).is_some()
            {
                material.set_text(c"accent", accent);
            }
            material.set_number(c"bump", generator.num(c"bump"));
            pair_value(
                read_pair(generator, c"tile", v(48., 48.)),
                material,
                c"tile",
            );
        } else if let Some(id) = picture_id(material.view()) {
            let photo = material.view().property(c"_edit.photo");
            let mut image = if photo.is(c"id", id) {
                photo
            } else {
                self.drawing.field(c"textures").find_id(id)
            };
            if image.is_null() {
                image = self.catalog.field(c"textures").find_id(id);
            }
            if !image.is_null() {
                let size = v(image.number(c"width", 48.), image.number(c"height", 48.));
                pair_value(size, material.reborrow(), c"tile");
            }
            if !material.view().has(c"tint") {
                material.set_text(c"tint", c"#ffffff");
            }
        }
    }
}

// Each read is scoped to a private draft update before any messages run.
/// # Safety
/// The drawing, catalog and scene library must remain readable throughout
/// this operation. The operation cannot dispatch editor commands.
pub(crate) unsafe fn with_finish_sources<R>(
    read: impl for<'a> FnOnce(FinishSources<'a>) -> R,
) -> R {
    let sources = unsafe {
        FinishSources {
            library: PlanRef::from_raw(scene_library().data),
            drawing: PlanRef::from_raw(plan()),
            catalog: PlanRef::from_raw(app().catalog.get()),
        }
    };
    read(sources)
}

fn apply_colors(library: PlanRef<'_>, mut material: PlanEdit<'_>) {
    let generator = texture_generator(library, material.view());
    if generator.is_null() {
        return;
    }
    if material.view().field(c"textureParams").kind() != OBJECT {
        material.replace_object(c"textureParams");
    }
    let color = material.view().text(c"color").to_owned();
    let accent = material.view().text(c"accent").to_owned();
    let mut params = material.field(c"textureParams");
    params.set_text(generator.text(c"primary"), &color);
    let key = generator.text(c"accent");
    if !key.is_empty() && parse_color(accent.to_bytes(), false).is_some() {
        params.set_text(key, &accent);
    }
}

fn pattern_height(pattern: PlanRef<'_>) -> bool {
    matches!(
        pattern.text(c"type").to_bytes(),
        b"grid" | b"grid-offset" | b"grid-step" | b"brick" | b"tile" | b"shingles" | b"herringbone"
    )
}

fn finish_size(x: V, min: f64, max: f64) -> V {
    v(
        clamp(round(x.x * 1000.) / 1000., min, max),
        clamp(round(x.y * 1000.) / 1000., min, max),
    )
}

fn set_finish_size(mut item: PlanEdit<'_>, size: V) {
    item.set_number(c"width", size.x);
    item.set_number(c"height", size.y);
}

fn change_pattern_type(mut pattern: PlanEdit<'_>) {
    pattern.unset(c"rowOffset");
    let size = match pattern.view().text(c"type").to_bytes() {
        b"lines" | b"crosshatch" | b"siding" | b"concrete" => v(6., 6.),
        b"grid-offset" | b"grid-step" => {
            pattern.set_number(c"rowOffset", 0.25);
            v(12., 6.)
        }
        b"brick" => v(8., 2.667),
        b"shingles" => v(12., 5.),
        b"herringbone" => v(12., 3.),
        b"sand" => v(3., 3.),
        _ => v(12., 12.),
    };
    set_finish_size(pattern, size);
}

fn change_class(mut material: PlanEdit<'_>) {
    let value = material.view();
    let opacity = value.num(c"opacity");
    let roughness = value.num(c"roughness");
    match value.text(c"materialClass").to_bytes() {
        b"water" if opacity > 0.8 => material.set_number(c"opacity", 0.7),
        b"transparent" if opacity > 0.8 => material.set_number(c"opacity", 0.3),
        b"translucent" if opacity > 0.95 => material.set_number(c"opacity", 0.75),
        b"plastic" if roughness > 0.6 => material.set_number(c"roughness", 0.4),
        b"metal" if roughness > 0.6 => material.set_number(c"roughness", 0.3),
        _ => {}
    }
}

fn update_finish_fields(library: PlanRef<'_>, mut material: PlanEdit<'_>) {
    let definition = material.view();
    let pattern = finish_pattern(definition);
    let tile = read_pair(
        definition,
        c"tile",
        read_pair(texture_generator(library, definition), c"tile", v(48., 48.)),
    );
    let offset = read_pair(definition, c"offset", v(0., 0.));
    let shift = read_pair(pattern.view(), c"offset", v(0., 0.));
    let automatic = !definition.has(c"pattern");
    let mut edit = material.field(c"_edit");
    set_finish_size(edit.reborrow(), tile);
    edit.set_number(c"x", offset.x);
    edit.set_number(c"y", offset.y);
    edit.set_number(c"patternX", shift.x);
    edit.set_number(c"patternY", shift.y);
    edit.set_flag(c"automatic", automatic);
    edit.replace(c"pattern", pattern);
}

fn place_finish(mut item: PlanEdit<'_>, pos: V, angle: f64) {
    if pos.x != 0. || pos.y != 0. {
        pair_value(pos, item.reborrow(), c"offset");
    } else {
        item.unset(c"offset");
    }
    let angle = fmod(fmod(angle, 360.) + 360., 360.);
    if angle != 0. {
        item.set_number(c"angle", angle);
    } else {
        item.unset(c"angle");
    }
}

/// Store geometry by value. Assigning a property can replace the pattern
/// or a parent object, so no path into the draft survives that assignment.
struct FinishGeometry {
    tile: V,
    size: V,
    offset: V,
    origin: V,
    angle: f64,
    turn: f64,
    sync: bool,
}

fn finish_dimensions(item: PlanRef<'_>) -> V {
    v(item.num(c"width"), item.num(c"height"))
}

fn proportional_size(original: V, current: V, width: bool, minimum: f64) -> V {
    let scale = if width {
        current.x / fmax(minimum, original.x)
    } else {
        current.y / fmax(minimum, original.y)
    };
    mul(original, scale)
}

impl FinishGeometry {
    fn read(material: PlanRef<'_>) -> Self {
        let edit = material.field(c"_edit");
        let pattern = edit.field(c"pattern");
        Self {
            tile: finish_dimensions(edit),
            size: finish_dimensions(pattern),
            offset: edit.xy(),
            origin: v(edit.num(c"patternX"), edit.num(c"patternY")),
            angle: material.num(c"angle"),
            turn: pattern.num(c"angle"),
            sync: material.flag(c"patternSync") && !material.text(c"texture").is_empty(),
        }
    }

    fn pattern(&self, mut material: PlanEdit<'_>, key: &CStr, change_type: bool) {
        if change_type {
            change_pattern_type(material.field(c"_edit").field(c"pattern"));
        }
        if matches!(
            key.to_bytes(),
            b"_edit.pattern.width" | b"_edit.pattern.height"
        ) {
            let width = key == c"_edit.pattern.width";
            let edit = material.view().field(c"_edit");
            let pattern = edit.field(c"pattern");
            let mut size = finish_dimensions(pattern);
            if !pattern_height(pattern) {
                let length = if width { size.x } else { size.y };
                size = v(length, length);
            } else if edit.flag(c"retainPattern") {
                size = proportional_size(self.size, size, width, 0.05);
            }
            size = finish_size(size, 0.05, 10000.);
            set_finish_size(material.field(c"_edit").field(c"pattern"), size);
            if self.sync {
                let tile = v(
                    self.tile.x * size.x / fmax(0.05, self.size.x),
                    self.tile.y * size.y / fmax(0.05, self.size.y),
                );
                pair_value(
                    finish_size(tile, 0.1, 100000.),
                    material.reborrow(),
                    c"tile",
                );
            }
        }
        let edit = material.view().field(c"_edit");
        let next = v(edit.num(c"patternX"), edit.num(c"patternY"));
        let turn = edit.field(c"pattern").num(c"angle");
        if self.sync && (dist(next, self.origin) > 0. || turn != self.turn) {
            place_finish(
                material.reborrow(),
                add(self.offset, sub(next, self.origin)),
                self.angle + turn - self.turn,
            );
        }
        place_finish(material.field(c"_edit").field(c"pattern"), next, turn);
        if let Some(copy) = material.view().property(c"_edit.pattern").duplicate() {
            material.replace(c"pattern", copy);
        }
    }

    fn resize(&self, mut material: PlanEdit<'_>, width: bool) {
        let edit = material.view().field(c"_edit");
        let mut next = finish_dimensions(edit);
        if edit.flag(c"retain") {
            next = proportional_size(self.tile, next, width, 0.1);
        }
        next = finish_size(next, 0.1, 100000.);
        pair_value(next, material.reborrow(), c"tile");
        if self.sync && material.view().has(c"pattern") {
            let sx = next.x / fmax(self.tile.x, 0.1);
            let sy = if pattern_height(material.view().property(c"_edit.pattern")) {
                next.y / fmax(self.tile.y, 0.1)
            } else {
                sx
            };
            let size = finish_size(v(self.size.x * sx, self.size.y * sy), 0.05, 10000.);
            set_finish_size(material.field(c"pattern"), size);
        }
    }

    fn move_tile(&self, mut material: PlanEdit<'_>) {
        let next = material.view().field(c"_edit").xy();
        let angle = material.view().num(c"angle");
        if self.sync && material.view().has(c"pattern") {
            place_finish(
                material.field(c"pattern"),
                add(self.origin, sub(next, self.offset)),
                self.turn + angle - self.angle,
            );
        }
        place_finish(material, next, angle);
    }
}

impl FinishSources<'_> {
    fn change(self, mut material: PlanEdit<'_>, key: &CStr, value: Option<json::Owned>) {
        let before = FinishGeometry::read(material.view());
        let change_type = key == c"_edit.pattern.type"
            && !material
                .view()
                .property(c"_edit.pattern")
                .is(c"type", value.as_ref().map_or(c"", |v| v.view().as_text()));
        material.replace_property(key, value);
        match key.to_bytes() {
            b"texture" => self.init_texture(material.reborrow()),
            b"materialClass" => change_class(material.reborrow()),
            b"color" => material.field(c"_edit").set_flag(c"touched", true),
            b"tint" => material.field(c"_edit").set_flag(c"blend", true),
            b"_edit.blend" => {
                if material.view().field(c"_edit").flag(c"blend")
                    || picture_id(material.view()).is_some()
                {
                    material.set_text(c"tint", c"#ffffff");
                } else {
                    material.unset(c"tint");
                }
            }
            b"_edit.useImage" => {
                let color = material.view().text(c"imageColor");
                if material.view().field(c"_edit").flag(c"useImage")
                    && parse_color(color.to_bytes(), false).is_some()
                {
                    let color = color.to_owned();
                    material.set_text(c"color", &color);
                }
            }
            b"_edit.automatic" => {
                let edit = material.view().field(c"_edit");
                if edit.flag(c"automatic") {
                    material.unset(c"pattern");
                } else if let Some(pattern) = edit.field(c"pattern").duplicate() {
                    material.replace(c"pattern", pattern);
                }
            }
            name if name.starts_with(b"_edit.pattern") => {
                before.pattern(material.reborrow(), key, change_type)
            }
            b"_edit.width" | b"_edit.height" => {
                before.resize(material.reborrow(), key == c"_edit.width")
            }
            b"angle" | b"_edit.x" | b"_edit.y" => before.move_tile(material.reborrow()),
            _ => {}
        }
        if matches!(key.to_bytes(), b"texture" | b"color" | b"accent") {
            apply_colors(self.library, material.reborrow());
        }
        sanitize_material(material.reborrow());
        update_finish_fields(self.library, material);
    }
}

/// # Safety
/// On the editor thread, the private working copy must not overlap the
/// active plan, catalog or scene library.
pub(crate) unsafe fn update_material_input(
    work: PlanEdit<'_>,
    key: &CStr,
    value: Option<json::Owned>,
) {
    unsafe { with_finish_sources(|sources| sources.change(work, key, value)) };
}

/// # Safety
/// The caller supplies an editable private material and a terminated path
/// on the editor thread. A non-null value transfers one detached JSON root.
#[no_mangle]
pub unsafe extern "C" fn change_finish(m: *mut Json, key: *mut i8, value: *mut Json) {
    let value = unsafe { json::Owned::take_root(value) };
    if m.is_null() || key.is_null() || !on_editor_thread() {
        return;
    }
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { update_material_input(PlanEdit::from_raw(m), &key, value) };
}

// Defaults mirror the selected generator. Leave absent parameters absent until
// a control is edited, including values inherited from a catalog finish.

/// # Safety
/// The caller lends a valid material and space for MAX_TEXTURE_FIELDS
/// settings. As before, every returned label, path and option is static.
#[no_mangle]
pub unsafe extern "C" fn texture_fields(work: *mut Json, fields: *mut Setting) -> i32 {
    if fields.is_null() {
        return 0;
    }
    // SAFETY: the input is borrowed only while building the list. The
    // output is disjoint and the limit is enforced by texture_settings.
    let result = texture_settings(unsafe { PlanRef::from_raw(work) });
    unsafe { std::ptr::copy_nonoverlapping(result.as_ptr(), fields, result.len()) };
    result.len() as i32
}

pub(crate) fn texture_settings(work: PlanRef<'_>) -> Vec<Setting> {
    let key = work.text(c"texture");
    let seed = texture_seed(key);
    if seed == 0 {
        return Vec::new();
    }
    let mut fields = Vec::with_capacity(MAX_TEXTURE_FIELDS as usize);
    fields.push(Setting {
        page: wide_ptr!("Texture details"),
        path: c"textureParams.seed".as_ptr().cast_mut(),
        label: wide_ptr!("Variation seed"),
        type_: INTEGER,
        initial: seed as f64,
        min: 1.0,
        max: 10000000.0,
        ..Setting::EMPTY
    });
    struct TextureParameter {
        kinds: &'static CStr,
        path: &'static CStr,
        field: Setting,
    }
    const PARAMS: &[TextureParameter; 133] = &[TextureParameter { kinds: c"wood-grain", path: c"textureParams.vertical", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Vertical grain"), type_: CHECK_BOX, initial: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks", path: c"textureParams.rows", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Plank rows"), type_: INTEGER, initial: 16.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks", path: c"textureParams.boards", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Average boards per row"), type_: REAL_VALUE, initial: 1.6f64, min: 0.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks", path: c"textureParams.bevel", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Edge bevel"), type_: REAL_VALUE, initial: 1.5f64, min: 0.01f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-grain", path: c"textureParams.rings", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain rings"), type_: INTEGER, initial: 34.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks", path: c"textureParams.rings", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain rings"), type_: INTEGER, initial: 64.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-grain", path: c"textureParams.figure", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain variation"), type_: REAL_VALUE, initial: 1.2f64, min: 0.0f64, max: 12.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks", path: c"textureParams.figure", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain variation"), type_: REAL_VALUE, initial: 1.4f64, min: 0.0f64, max: 12.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-grain", path: c"textureParams.cathedral", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain arches"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 4.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks", path: c"textureParams.cathedral", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain arches"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 4.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"herringbone", path: c"textureParams.chevron", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Chevron"), type_: CHECK_BOX, ..Setting::EMPTY } }, TextureParameter { kinds: c"herringbone", path: c"textureParams.ratio", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Length to width ratio"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 32.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"herringbone", path: c"textureParams.rings", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain rings"), type_: INTEGER, initial: 60.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"herringbone|checker", path: c"textureParams.cols", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Columns"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"brick|tile-grid|subway|slate|pavers", path: c"textureParams.cols", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Columns"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"barrel-tile", path: c"textureParams.cols", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Columns"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"herringbone|subway|shingles|slate|cedar-shake|pavers", path: c"textureParams.rows", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Rows"), type_: INTEGER, initial: 8.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid", path: c"textureParams.rows", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Rows"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"checker", path: c"textureParams.rows", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Rows"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"barrel-tile", path: c"textureParams.rows", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Rows"), type_: INTEGER, initial: 5.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"brick", path: c"textureParams.courses", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Courses"), type_: INTEGER, initial: 12.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"brick", path: c"textureParams.bond", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Brick bond"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"running=Running|stack=Stack".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"brick", path: c"textureParams.surface", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"brick=Brick|cmu=Concrete block".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"brick", path: c"textureParams.painted", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Painted"), type_: CHECK_BOX, ..Setting::EMPTY } }, TextureParameter { kinds: c"brick", path: c"textureParams.flash", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color flashes"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"brick|ashlar|tile-grid|checker|subway|hex-tile|penny-tile", path: c"textureParams.color2", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Second color"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#3a3a3a".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks|herringbone|checker", path: c"textureParams.joint", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint color"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#3b2a1d".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks|herringbone", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 1.6f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"brick", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 5.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ashlar", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 6.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"fieldstone", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 9.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ledgestone|subway|hex-tile|penny-tile", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 3.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 4.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"checker", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 2.0f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"pavers", path: c"textureParams.jointWidth", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Joint size (pixels)"), type_: REAL_VALUE, initial: 3.5f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"pavers", path: c"textureParams.pattern", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Paver pattern"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"herringbone=Herringbone|basket=Basket weave|running=Running|random=Random|stack=Stack".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|subway|checker", path: c"textureParams.checker", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Alternate colors"), type_: CHECK_BOX, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker", path: c"textureParams.offset", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Row offset (fraction)"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"subway", path: c"textureParams.offset", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Row offset (fraction)"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"subway", path: c"textureParams.bevel", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Edge bevel"), type_: REAL_VALUE, initial: 4.0f64, min: 0.01f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker", path: c"textureParams.bevel", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Edge bevel"), type_: REAL_VALUE, initial: 2.0f64, min: 0.01f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|subway|checker", path: c"textureParams.glaze", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Glazed edges"), type_: CHECK_BOX, ..Setting::EMPTY } }, TextureParameter { kinds: c"penny-tile", path: c"textureParams.pairs", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Column pairs"), type_: INTEGER, initial: 8.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"hex-tile", path: c"textureParams.pairs", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Column pairs"), type_: INTEGER, initial: 4.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"penny-tile", path: c"textureParams.size", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Diameter fraction"), type_: REAL_VALUE, initial: 0.84f64, min: 0.05f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile", path: c"textureParams.mix", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Second color mix"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile", path: c"textureParams.surface", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Tile finish"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plain=Plain|glazed=Glazed|stone=Stone|travertine=Travertine|marble=Marble|slate=Slate|terracotta=Terracotta|concrete=Concrete|wood=Wood|zellige=Zellige".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile", path: c"textureParams.vein", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Vein or grain color"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#8c8c8a".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile", path: c"textureParams.rings", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Wood grain rings"), type_: INTEGER, initial: 40.0f64, min: 1.0f64, max: 1024.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile|marble", path: c"textureParams.veins", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Marble veins"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile|marble", path: c"textureParams.warp", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Vein variation"), type_: REAL_VALUE, initial: 2.2f64, min: 0.0f64, max: 30.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|hex-tile|penny-tile", path: c"textureParams.sharp", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Vein sharpness"), type_: REAL_VALUE, initial: 7.0f64, min: 0.01f64, max: 100.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"marble", path: c"textureParams.sharp", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Vein sharpness"), type_: REAL_VALUE, initial: 8.0f64, min: 0.01f64, max: 100.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"marble", path: c"textureParams.secondary", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Fine veins"), type_: REAL_VALUE, initial: 0.45f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"marble", path: c"textureParams.cloud", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Clouding"), type_: REAL_VALUE, initial: 0.06f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"marble", path: c"textureParams.color3", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Accent veins"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#b49a6a".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"ashlar", path: c"textureParams.courses", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Courses"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ledgestone", path: c"textureParams.courses", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Courses"), type_: INTEGER, initial: 20.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ashlar", path: c"textureParams.heightVar", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Height variation"), type_: REAL_VALUE, initial: 0.35f64, min: 0.0f64, max: 0.95f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ashlar", path: c"textureParams.widthVar", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Width variation"), type_: REAL_VALUE, initial: 0.45f64, min: 0.0f64, max: 0.95f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ashlar", path: c"textureParams.aspect", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Stone width to height"), type_: REAL_VALUE, initial: 2.2f64, min: 0.05f64, max: 50.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ledgestone", path: c"textureParams.aspect", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Stone width to height"), type_: REAL_VALUE, initial: 7.0f64, min: 0.05f64, max: 50.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ashlar|ledgestone", path: c"textureParams.rough", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Roughness"), type_: REAL_VALUE, initial: 1.0f64, min: 0.0f64, max: 4.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"ashlar|ledgestone", path: c"textureParams.pillow", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Rounded edges"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"fieldstone", path: c"textureParams.pillow", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Rounded edges"), type_: REAL_VALUE, initial: 0.8f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"fieldstone", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Stone count"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"fieldstone", path: c"textureParams.stretch", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Horizontal stretch"), type_: REAL_VALUE, initial: 1.25f64, min: 0.1f64, max: 10.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"shingles", path: c"textureParams.style", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Shingle style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"architectural=Architectural|3tab=Three tab".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"shingles", path: c"textureParams.tabs", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Shingle tabs"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"shingles", path: c"textureParams.shadow", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Shadow"), type_: REAL_VALUE, initial: 0.55f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"standing-seam", path: c"textureParams.panels", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Panels"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"standing-seam", path: c"textureParams.ribs", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Ribs per panel"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"standing-seam", path: c"textureParams.seam", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Seam width"), type_: REAL_VALUE, initial: 6.0f64, min: 0.1f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"cedar-shake", path: c"textureParams.weathered", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Weathering"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"cedar-shake", path: c"textureParams.gap", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Gap"), type_: REAL_VALUE, initial: 2.5f64, min: 0.0f64, max: 64.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"cedar-shake", path: c"textureParams.aspect", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Shake width to height"), type_: REAL_VALUE, initial: 0.85f64, min: 0.1f64, max: 10.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"lap-siding", path: c"textureParams.profile", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Profile"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"lap=Lap|dutch=Dutch|vinyl=Vinyl".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"lap-siding", path: c"textureParams.boards", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Boards"), type_: INTEGER, initial: 8.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"lap-siding", path: c"textureParams.grain", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Wood grain"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"lap-siding", path: c"textureParams.shadow", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Shadow"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"board-batten", path: c"textureParams.battens", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Battens"), type_: INTEGER, initial: 3.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"board-batten", path: c"textureParams.width", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Batten width fraction"), type_: REAL_VALUE, initial: 0.18f64, min: 0.01f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"board-batten", path: c"textureParams.grain", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Wood grain"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"stucco", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain count"), type_: INTEGER, initial: 22.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"stucco", path: c"textureParams.roughness", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Roughness"), type_: REAL_VALUE, initial: 0.6f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"log", path: c"textureParams.rows", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Log courses"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"log", path: c"textureParams.chink", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Chinking fraction"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 0.9f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"concrete|broom", path: c"textureParams.joints", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Slab joints"), type_: CHECK_BOX, ..Setting::EMPTY } }, TextureParameter { kinds: c"concrete|broom", path: c"textureParams.pits", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Pits"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"concrete", path: c"textureParams.stain", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Staining"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"broom", path: c"textureParams.stain", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Staining"), type_: REAL_VALUE, initial: 0.07f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"concrete|broom", path: c"textureParams.broom", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Broom finish"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"asphalt", path: c"textureParams.density", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Aggregate density"), type_: REAL_VALUE, initial: 0.3f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"gravel", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Stone count"), type_: INTEGER, initial: 60.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"mulch", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Chip count"), type_: INTEGER, initial: 36.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"soil", path: c"textureParams.pebbles", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Pebbles"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"soil", path: c"textureParams.grain", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain"), type_: REAL_VALUE, initial: 0.14f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"soil", path: c"textureParams.ripples", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Ripples"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"granite", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Crystal count"), type_: INTEGER, initial: 110.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"granite", path: c"textureParams.flecks", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Flecks"), type_: REAL_VALUE, initial: 0.45f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"granite", path: c"textureParams.big", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Large crystals"), type_: REAL_VALUE, initial: 0.0f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"terrazzo", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Chip count"), type_: INTEGER, initial: 44.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"terrazzo", path: c"textureParams.density", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Chip density"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"terrazzo", path: c"textureParams.big", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Large chips"), type_: REAL_VALUE, initial: 0.18f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"speckle", path: c"textureParams.density", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Speck density"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"speckle", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Speck count"), type_: INTEGER, initial: 150.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"speckle", path: c"textureParams.cloud", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Clouding"), type_: REAL_VALUE, initial: 0.04f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"carpet", path: c"textureParams.pattern", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Carpet pattern"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plain=Plain|berber=Berber".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"carpet", path: c"textureParams.pile", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Pile"), type_: REAL_VALUE, initial: 0.14f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"fabric", path: c"textureParams.threads", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Thread count"), type_: INTEGER, initial: 96.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"fabric", path: c"textureParams.weave", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Weave"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plain=Plain|basket=Basket|twill=Twill".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"fabric", path: c"textureParams.slub", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Thread thickness variation"), type_: REAL_VALUE, initial: 0.25f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"velvet", path: c"textureParams.sheen", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Sheen"), type_: REAL_VALUE, initial: 0.18f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"leather", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Grain count"), type_: INTEGER, initial: 64.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"leather", path: c"textureParams.crease", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Creases"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wallpaper-stripes", path: c"textureParams.stripes", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Stripes"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wallpaper-stripes", path: c"textureParams.ratio", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Stripe width fraction"), type_: REAL_VALUE, initial: 0.5f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"wallpaper-stripes", path: c"textureParams.pinstripe", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Pinstripes"), type_: CHECK_BOX, ..Setting::EMPTY } }, TextureParameter { kinds: c"grasscloth", path: c"textureParams.seams", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Seams"), type_: INTEGER, initial: 1.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"brushed", path: c"textureParams.streak", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Streaks"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"spangle", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Flakes"), type_: INTEGER, initial: 9.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"spangle", path: c"textureParams.contrast", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Contrast"), type_: REAL_VALUE, initial: 0.05f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"foliage", path: c"textureParams.cells", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Leaves"), type_: INTEGER, initial: 34.0f64, min: 1.0f64, max: 512.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"foliage", path: c"textureParams.density", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Flower density"), type_: REAL_VALUE, initial: 0.35f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"bark", path: c"textureParams.style", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Bark style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"furrowed=Furrowed|birch=Birch".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"fiber", path: c"textureParams.style", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Fiber type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"batt=Batt|wrap=Wrap|paper=Paper".as_ptr().cast_mut(), ..Setting::EMPTY } }, TextureParameter { kinds: c"wood-planks|herringbone|brick|fieldstone|slate|pavers", path: c"textureParams.variation", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.12f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"shingles|barrel-tile|ashlar|ledgestone", path: c"textureParams.variation", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.1f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"tile-grid|checker|subway|penny-tile", path: c"textureParams.variation", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.04f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"hex-tile", path: c"textureParams.variation", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.03f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"cedar-shake", path: c"textureParams.variation", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.18f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"carpet", path: c"textureParams.variation", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.06f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }, TextureParameter { kinds: c"fabric", path: c"textureParams.variation", field: Setting { page: wide_ptr!("Texture details"), label: wide_ptr!("Color variation"), type_: REAL_VALUE, initial: 0.05f64, min: 0.0f64, max: 1.0f64, ..Setting::EMPTY } }];
    let params = work.field(c"textureParams");
    for entry in PARAMS {
        if fields.len() >= MAX_TEXTURE_FIELDS as usize {
            break;
        }
        if !option_listed(entry.kinds.to_bytes(), key.to_bytes()) {
            continue;
        }
        let mut f = entry.field;
        f.path = entry.path.as_ptr().cast_mut();
        match (key.to_bytes(), entry.path.to_bytes()) {
            (b"checker", b"textureParams.color2") => continue,
            (b"checker", b"textureParams.checker")
            | (b"subway", b"textureParams.surface")
            | (b"broom", b"textureParams.broom") => f.initial = 1.,
            (b"wood-planks", b"textureParams.rows") => f.initial = params.number(c"planks", 16.),
            (b"wood-planks", b"textureParams.rings") => {
                f.initial = params.number(c"rows", params.number(c"planks", 16.)) * 4.;
            }
            (b"foliage", b"textureParams.density") if params.field(c"flowers").count() == 0 => {
                continue
            }
            _ => {}
        }
        fields.push(f);
    }
    fields
}

fn pending_picture(work: PlanEdit<'_>) -> PlanRef<'_> {
    let photo = work.view().property(c"_edit.photo");
    if photo.is_null() || picture_id(work.view()) != Some(photo.id()) {
        return PlanRef::empty();
    }
    let tile = read_pair(work.view(), c"tile", v(48., 48.));
    let mut picture = work.into_field(c"_edit").into_field(c"photo");
    picture.set_number(c"width", tile.x);
    picture.set_number(c"height", tile.y);
    picture.into_view()
}

fn save_pending_picture(mut data: PlanEdit<'_>, mut work: PlanEdit<'_>) -> bool {
    let list = data.view().field(c"customMaterials");
    let full = (!list.is_null() && list.kind() != ARRAY)
        || (list.find_id(work.view().id()).is_null() && list.count() >= CUSTOM_MATERIAL_LIMIT);
    let work_id = work.view().id().to_owned();
    let photo = pending_picture(work.reborrow());
    if photo.is_null() {
        return true;
    }
    if full {
        return false;
    }
    if let Some(old) = same_picture(data.view().field(c"textures"), photo) {
        work.set_text(c"texture", &bounded_label(&[c"asset:", old.id()], 255));
        return true;
    }
    // A redrawn material takes over the slot of its own previous image.
    let drawing = data.view();
    let before = drawing
        .field(c"customMaterials")
        .find_id(work_id.as_c_str());
    let slot = picture_id(before).and_then(|id| generated_picture(drawing, id, 1));
    if let Some(slot) = slot.filter(|_| photo.flag(c"generated")) {
        let old = picture_bytes(drawing.field(c"textures").at(slot));
        let Some(copy) = photo.copy_as_item() else {
            return false;
        };
        return texture_fits(texture_bytes(drawing) - old, picture_bytes(photo))
            && data.field(c"textures").exchange(slot, copy).is_some();
    }
    install_picture(data.reborrow(), photo)
}

fn texture_name(file: &CStr) -> CString {
    let mut buf = [0; 1024];
    write_wide(&mut buf, file);
    let units = wide_content(&buf);
    let end = units
        .iter()
        .rposition(|&ch| ch == 46)
        .unwrap_or(units.len());
    let mut name = Vec::with_capacity(end);
    for &ch in &units[..end] {
        if ch == 95 || ch == 45 {
            if !name.is_empty() && name.last() != Some(&32) {
                name.push(32);
            }
        } else {
            name.push(ch);
        }
    }
    let Some(start) = name.iter().position(|&ch| !wide_space(ch)) else {
        return c"Imported Texture".to_owned();
    };
    let end = name
        .iter()
        .rposition(|&ch| !wide_space(ch))
        .unwrap_or(start);
    // Match the editor's first-character case conversion, including when
    // the rest of the name contains a surrogate pair or a second dot.
    upper_wide(&mut name[start..=start]);
    CString::new(String::from_utf16_lossy(&name[start..=end])).unwrap_or_default()
}

struct FinishImage {
    asset: json::Owned,
    rgb: u32,
}

impl FinishImage {
    /// # Safety
    /// Open the native file picker only on the live editor thread. Keep
    /// all material and choice list borrows outside this nested dialog.
    unsafe fn choose() -> Option<Self> {
        let _busy = EditorGuard::enter();
        let path = unsafe { choose_file(&[], false, "png", PICTURE_FILTER) }?;
        let Some((mut asset, rgb)) = picture_from_file(&path, 1024, true) else {
            unsafe {
                notice(wide_ptr!("Could not read this image. Choose a supported image under 64 MiB and 100 megapixels."))
            };
            return None;
        };
        let name = texture_name(asset.view().text(c"name"));
        asset.edit().set_text(c"name", &name);
        fresh_id(asset.edit(), c"tx");
        Some(Self { asset, rgb })
    }

    fn apply(
        mut self,
        library: PlanRef<'_>,
        mut work: PlanEdit<'_>,
        choices: &InspectorChoices,
    ) -> bool {
        let previous = work.view().property(c"_edit.photo");
        let remove = (!previous.is_null()).then(|| bounded_label(&[c"asset:", previous.id()], 255));
        let asset = self.asset.view();
        let key = bounded_label(&[c"asset:", asset.id()], 255);
        let name = asset.text(c"name");
        if !choices.replace_choice(remove.as_deref(), &key, name) {
            return false;
        }
        let current = work.view().text(c"name");
        if current == c"Custom Material"
            || current == c"New Material"
            || (!previous.is_null() && current == previous.text(c"name"))
        {
            work.set_text(c"name", name);
        }
        let height = (4800. * asset.num(c"height") / asset.num(c"width").max(1.)).round() / 100.;
        let tile = v(48., height.clamp(0.1, 100000.));
        self.asset.edit().set_number(c"width", tile.x);
        self.asset.edit().set_number(c"height", tile.y);
        work.field(c"_edit").replace(c"photo", self.asset);
        work.set_text(c"texture", &key);
        work.unset(c"textureParams");
        let color = CString::new(format!("#{:06x}", self.rgb)).unwrap_or_default();
        work.set_text(c"color", &color);
        work.set_text(c"imageColor", &color);
        if !work.view().field(c"_edit").flag(c"blend") || !work.view().has(c"tint") {
            work.set_text(c"tint", c"#ffffff");
        }
        if !work.view().has(c"bump") {
            work.set_number(c"bump", 0.3);
        }
        pair_value(tile, work.reborrow(), c"tile");
        work.field(c"_edit").set_flag(c"touched", true);
        update_finish_fields(library, work);
        true
    }
}

pub(crate) fn start_finish(library: PlanRef<'_>, mut work: PlanEdit<'_>) {
    let input = work.view();
    let touched = !input.is(c"name", c"Custom Material")
        || !input.text(c"basedOn").is_empty()
        || !input.is(c"color", c"#c8c4bc");
    let tint = input.text(c"tint").to_bytes();
    let blend = !tint.is_empty() && !tint.eq_ignore_ascii_case(b"#ffffff");
    work.replace_object(c"_edit");
    let mut edit = work.field(c"_edit");
    edit.set_flag(c"touched", touched);
    edit.set_flag(c"blend", blend);
    edit.set_flag(c"retain", true);
    edit.set_flag(c"retainPattern", true);
    update_finish_fields(library, work);
}

fn clean_finish_draft(mut work: PlanEdit<'_>) {
    work.unset(c"_edit");
    if picture_id(work.view()).is_none() {
        work.unset(c"imageColor");
    }
    for field in [c"name", c"category"] {
        let current = work.view().field(field);
        if current.kind() == STRING {
            let trimmed = trimmed_name(current.as_text());
            work.set_text(field, &trimmed);
        }
    }
    sanitize_material(work);
}

fn finish_fields(textures: &InspectorChoices, user: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields.add(wide_str!("General"), c"name", wide_str!("Name"), LABEL);
    fields.add(
        wide_str!("General"),
        c"category",
        wide_str!("Category"),
        LABEL,
    );
    fields.add(
        wide_str!("General"),
        c"color",
        wide_str!("Main color"),
        HEX_COLOR,
    );
    fields.add(
        wide_str!("General"),
        c"accent",
        wide_str!("Accent or joint color"),
        HEX_COLOR,
    );
    fields.add(
        wide_str!("General"),
        c"_edit.blend",
        wide_str!("Blend with texture"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("General"),
            c"tint",
            wide_str!("Texture tint"),
            HEX_COLOR,
        )
        .options(c"#ffffff");
    fields
        .add(
            wide_str!("General"),
            c"materialClass",
            wide_str!("Material class"),
            CHOICE,
        )
        .options(MATERIAL_CLASSES);
    fields.add(
        wide_str!("General"),
        c"doubleSided",
        wide_str!("Show both sides"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Texture"),
            c"texture",
            wide_str!("Texture"),
            CHOICE,
        )
        .shared_items(textures);
    fields
        .add(
            wide_str!("Texture"),
            c"_edit.width",
            wide_str!("Repeat width"),
            POSITIVE,
        )
        .range(48.0, 0.1, 100000.0);
    fields
        .add(
            wide_str!("Texture"),
            c"_edit.height",
            wide_str!("Repeat height"),
            POSITIVE,
        )
        .range(48.0, 0.1, 100000.0);
    fields
        .add(
            wide_str!("Texture"),
            c"_edit.retain",
            wide_str!("Retain aspect ratio"),
            CHECK_BOX,
        )
        .initial(1.0);
    fields.add(
        wide_str!("Texture"),
        c"patternSync",
        wide_str!("Sync pattern and texture"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Texture"),
            c"_edit.x",
            wide_str!("Horizontal offset"),
            DISTANCE,
        )
        .range(0.0, -100000.0, 100000.0);
    fields
        .add(
            wide_str!("Texture"),
            c"_edit.y",
            wide_str!("Vertical offset"),
            DISTANCE,
        )
        .range(0.0, -100000.0, 100000.0);
    fields
        .add(
            wide_str!("Texture"),
            c"angle",
            wide_str!("Angle (degrees)"),
            REAL_VALUE,
        )
        .range(0.0, -360., 360.0);
    fields
        .add(
            wide_str!("Texture"),
            c"bump",
            wide_str!("Relief"),
            REAL_VALUE,
        )
        .range(0.0, 0.0, 10.0);
    fields
        .add(
            wide_str!("Finish"),
            c"roughness",
            wide_str!("Roughness"),
            REAL_VALUE,
        )
        .range(0.8, 0.0, 1.0);
    fields
        .add(
            wide_str!("Finish"),
            c"metalness",
            wide_str!("Metallic"),
            REAL_VALUE,
        )
        .range(0.0, 0.0, 1.0);
    fields
        .add(
            wide_str!("Finish"),
            c"opacity",
            wide_str!("Opacity"),
            REAL_VALUE,
        )
        .range(1.0, 0.02, 1.0);
    fields
        .add(
            wide_str!("Finish"),
            c"transmission",
            wide_str!("Light transmission"),
            REAL_VALUE,
        )
        .range(0.0, 0.0, 1.0);
    fields.add(
        wide_str!("Finish"),
        c"emissive",
        wide_str!("Emitted light color"),
        HEX_COLOR,
    );
    fields
        .add(wide_str!("Finish"), c"glow", wide_str!("Glow"), REAL_VALUE)
        .range(0.0, 0.0, 100.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.automatic",
            wide_str!("Follow texture layout"),
            CHECK_BOX,
        )
        .initial(1.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.pattern.type",
            wide_str!("Line pattern"),
            CHOICE,
        )
        .options(MATERIAL_PATTERNS);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.pattern.width",
            wide_str!("Width"),
            POSITIVE,
        )
        .range(12.0, 0.05, 10000.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.pattern.height",
            wide_str!("Height"),
            POSITIVE,
        )
        .range(12.0, 0.05, 10000.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.retainPattern",
            wide_str!("Retain aspect ratio"),
            CHECK_BOX,
        )
        .initial(1.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.pattern.rowOffset",
            wide_str!("Row offset (fraction)"),
            REAL_VALUE,
        )
        .range(0.5, 0.0, 1.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.pattern.angle",
            wide_str!("Angle (degrees)"),
            REAL_VALUE,
        )
        .range(0.0, -360., 360.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.patternX",
            wide_str!("Horizontal offset"),
            DISTANCE,
        )
        .range(0.0, -100000.0, 100000.0);
    fields
        .add(
            wide_str!("Pattern"),
            c"_edit.patternY",
            wide_str!("Vertical offset"),
            DISTANCE,
        )
        .range(0.0, -100000.0, 100000.0);
    fields
        .add(
            wide_str!("Pattern lines"),
            c"_edit.pattern.lineColor",
            wide_str!("Line color"),
            HEX_COLOR,
        )
        .options(c"#000000");
    fields
        .add(
            wide_str!("Pattern lines"),
            c"_edit.pattern.lineWeight",
            wide_str!("Line weight"),
            REAL_VALUE,
        )
        .range(1.0, 0.25, 20.0);
    fields
        .add(
            wide_str!("Pattern lines"),
            c"_edit.pattern.shading",
            wide_str!("Shading (%)"),
            REAL_VALUE,
        )
        .range(50.0, 0.0, 100.0);
    fields.add(
        wide_str!("Pattern lines"),
        c"patternSync",
        wide_str!("Sync pattern and texture"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Image"),
            c"_browse",
            wide_str!("Texture image"),
            ACTION_FIELD,
        )
        .options(c"Browse...");
    fields.add(
        wide_str!("Image"),
        c"_edit.useImage",
        wide_str!("Restore image color"),
        CHECK_BOX,
    );
    if !user {
        fields
            .add(
                wide_str!("Image"),
                c"_library",
                wide_str!("User Catalog"),
                ACTION_FIELD,
            )
            .options(c"Add to Library");
    }
    fields
}

pub(crate) struct FinishRevision {
    drawing: PropertyMark,
    catalog: ProfileRevision,
}

impl FinishRevision {
    /// # Safety
    /// Capture on the editor thread with live document and profile roots.
    pub(crate) unsafe fn capture() -> Option<Self> {
        // SAFETY: snapshot both live roots on the editor thread. Neither
        // the drawing nor a catalog entry is borrowed by the result.
        Some(Self {
            drawing: unsafe { PropertyMark::capture() }?,
            catalog: ProfileRevision::capture(ProfileFile::Materials, unsafe {
                PlanRef::from_raw(app().catalog.get())
            }),
        })
    }

    /// # Safety
    /// Recheck on the same live editor thread after dispatch.
    pub(crate) unsafe fn current(&self) -> bool {
        unsafe { self.drawing.current() && self.catalog.current() }
    }
}

/// The inspector's target and texture list keep the same roots while
/// Windows dispatches messages. No draft or list borrow crosses a dialog.
struct FinishDialog {
    work: RefCell<json::Owned>,
    textures: InspectorChoices,
    revision: RefCell<FinishRevision>,
    // Plan Materials has a private working copy. Share neither its
    // pointers nor its mutable reference with a nested inspector.
    source: Option<json::Owned>,
    staged: RefCell<Option<json::Owned>>,
    saved: Cell<bool>,
    user: bool,
}

impl FinishDialog {
    unsafe fn current(&self) -> bool {
        self.revision
            .try_borrow()
            .is_ok_and(|revision| unsafe { revision.current() })
    }

    unsafe fn add(&self) -> Option<&'static [u16]> {
        if self.user || !unsafe { self.current() } {
            return None;
        }
        let mut next = unsafe { catalog_copy(self.staged.try_borrow().ok()?.as_ref()) }?;
        let before = next.view().field(c"customMaterials").count();
        let change = {
            let mut work = self.work.try_borrow_mut().ok()?;
            // Keep the photograph separate from the saved definition.
            let mut draft = work.view().duplicate()?;
            clean_finish_draft(draft.edit());
            let photo = pending_picture(work.edit());
            let category = draft.view().text(c"category");
            let folder = if category.is_empty() {
                c"My materials"
            } else {
                category
            };
            // SAFETY: source trees are read only while preparing an owned
            // transfer. No borrow into them survives a catalog replacement.
            unsafe {
                with_finish_sources(|sources| {
                    let source = self
                        .source
                        .as_ref()
                        .map_or(sources.drawing, json::Owned::view);
                    FinishChange::to_catalog(
                        sources.library,
                        sources.catalog,
                        next.view(),
                        source,
                        draft.view(),
                        folder,
                        photo,
                    )
                })
            }?
        };
        if !change.apply(next.edit()) {
            return None;
        }
        if next.view().field(c"customMaterials").count() == before {
            return Some(wide_str!("This material is already in your User Catalog."));
        }
        if self.source.is_some() {
            self.staged.replace(Some(next));
            return Some(wide_str!(
                "Click OK in Plan Materials to keep this catalog entry."
            ));
        }
        if !unsafe { commit_catalog(next) } {
            return None;
        }
        self.saved.set(true);
        self.revision.borrow_mut().catalog =
            ProfileRevision::capture(ProfileFile::Materials, unsafe {
                PlanRef::from_raw(app().catalog.get())
            });
        Some(wide_str!("Added to the User Catalog."))
    }
}

unsafe extern "C" fn finish_action(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<FinishDialog>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    let Some((browse, add)) = ui.edit(|changes| {
        let edits = changes.view();
        (edits.flag(c"_browse"), edits.flag(c"_library"))
    }) else {
        return;
    };
    if browse {
        // SAFETY: this registered callback is running on the editor
        // thread. A file dialog can close or replace the inspector.
        let Some(image) = (unsafe { FinishImage::choose() }) else {
            return;
        };
        if !ui.active() || !unsafe { state.current() } {
            return;
        }
        let used = {
            let Ok(mut work) = state.work.try_borrow_mut() else {
                return;
            };
            image.apply(
                unsafe { PlanRef::from_raw(scene_library().data) },
                work.edit(),
                &state.textures,
            )
        };
        if used {
            ui.hint(wide_str!("Choose OK to keep this image with the material."));
        }
    } else if add {
        ui.hint(unsafe { state.add() }.unwrap_or(wide_str!(
            "Could not save this material. Check the catalog folder and size limit."
        )));
    }
}

/// # Safety
/// The initialized editor owns the native parent and live document. Pass
/// only a private draft. A manager, when present, excludes recursive edits
/// through its own modal dispatch guard.
unsafe fn inspect_finish(
    owner: *mut c_void,
    mut draft: json::Owned,
    mut manager: Option<&mut FinishManager>,
    importing: bool,
) -> Option<PendingFinish> {
    if !importing && crate::material_generator::is_generated(draft.view()) {
        use crate::material_generator::Editor;
        let mark = unsafe { FinishRevision::capture() }?;
        let choice = unsafe { crate::material_generator::choose_editor(owner) };
        if !unsafe { mark.current() } {
            return None;
        }
        match choice {
            Editor::Cancel => return None,
            Editor::Generator => {
                return unsafe { crate::material_generator::edit_generated(owner, draft) }
            }
            Editor::Properties => {}
        }
    }
    let revision = unsafe { FinishRevision::capture() }?;
    let user = manager.as_ref().is_some_and(|e| e.user);
    let textures = InspectorChoices::new(unsafe {
        with_finish_sources(|sources| sources.texture_options(draft.view()))
    });
    let data = manager
        .as_ref()
        .map_or_else(|| unsafe { PlanRef::from_raw(plan()) }, |e| e.data.view());
    let mut image = linked_picture(data, draft.view()).duplicate();
    let source = if manager.is_some() && !user {
        let mut snapshot = json::Owned::empty_object();
        snapshot.edit().copy_field(data, c"textures");
        Some(snapshot)
    } else {
        None
    };
    start_finish(
        unsafe { PlanRef::from_raw(scene_library().data) },
        draft.edit(),
    );
    if importing {
        let photo = unsafe { FinishImage::choose() }?;
        if !unsafe { revision.current() }
            || !photo.apply(
                unsafe { PlanRef::from_raw(scene_library().data) },
                draft.edit(),
                &textures,
            )
        {
            return None;
        }
    }
    let state = Rc::new(FinishDialog {
        work: RefCell::new(draft),
        textures,
        revision: RefCell::new(revision),
        source,
        staged: RefCell::new(None),
        saved: Cell::new(false),
        user,
    });
    let callback = InspectorContext::register(state.clone())?;
    if let Some(e) = manager.as_mut().filter(|e| !e.user) {
        state.staged.replace(e.catalog.take());
    }
    let mut fields = finish_fields(&state.textures, user);
    let target = state.work.borrow_mut().as_mut_ptr();
    // SAFETY: the registered state owns the target until this synchronous
    // call ends. Inspector edits and the callback take turns, with no
    // active draft borrow across dispatch. The optional image is private.
    let ok = unsafe {
        fields.inspect_live(
            wide_str!("Define Material"),
            target,
            Inspector {
                owner,
                material: true,
                image: image.as_mut().map_or(null_mut(), json::Owned::as_mut_ptr),
                context: callback.token(),
                on_edit: Some(finish_action),
                ..Default::default()
            },
        )
    };
    std::mem::drop(callback);
    if let Some(e) = manager.as_mut().filter(|e| !e.user) {
        // Add to Library is a separate action, even if Define is canceled.
        e.catalog = state.staged.take();
    }
    if state.saved.get() {
        unsafe { refresh() };
    }
    if !ok || !unsafe { state.current() } {
        return None;
    }
    Some(PendingFinish(Rc::try_unwrap(state).ok()?.work.into_inner()))
}

/// Keep a selected image in the draft until the caller has reselected
/// the painted surface, including its owning object and floor.
pub(crate) struct PendingFinish(json::Owned);

impl PendingFinish {
    /// The draft holds its new image, if any, as `_edit.photo`.
    pub(crate) fn new(draft: json::Owned) -> Self {
        Self(draft)
    }

    #[cfg(test)]
    pub(crate) fn install_for_test(self, dest: PlanEdit<'_>) -> Option<json::Owned> {
        self.install(dest)
    }

    fn install(mut self, dest: PlanEdit<'_>) -> Option<json::Owned> {
        if !save_pending_picture(dest, self.0.edit()) {
            return None;
        }
        clean_finish_draft(self.0.edit());
        Some(self.0)
    }

    /// # Safety
    /// Supply the same live destination checked after modal dispatch.
    /// A failed transfer can show a notice after releasing the edit.
    unsafe fn accept(self, dest: PlanEdit<'_>) -> Option<json::Owned> {
        let result = self.install(dest);
        if result.is_none() {
            unsafe {
                notice(wide_ptr!("Could not add this image. Check the 2,048 materials, 256 textures and 16 MiB image limits."))
            };
        }
        result
    }

    /// # Safety
    /// The original drawing must still be active on the editor thread.
    pub(crate) unsafe fn accept_in_plan(self) -> Option<json::Owned> {
        unsafe { self.accept(PlanEdit::from_raw(plan())) }
    }
}

/// # Safety
/// The active desktop must own the document and the material editor.
/// Check any caller-specific target again before publishing the result.
pub(crate) unsafe fn review_finish(draft: json::Owned) -> Option<PendingFinish> {
    unsafe { inspect_finish(null_mut(), draft, None, false) }
}

/// # Safety
/// Supply a private editable root which remains allocated throughout
/// the synchronous dialog and is separate from the plan and catalog.
#[no_mangle]
pub unsafe extern "C" fn define_material(draft: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(copy) = (unsafe { PlanRef::from_raw(draft) }).duplicate() else {
        return false;
    };
    let Some(result) = (unsafe { review_finish(copy).and_then(|edit| edit.accept_in_plan()) })
    else {
        return false;
    };
    unsafe { PlanEdit::from_raw(draft) }.replace_contents(result)
}

/// The text of a fixed buffer. One without a terminator ends at its size.
fn fixed_text(text: &[i8]) -> Vec<u8> {
    text.iter()
        .map(|&c| c as u8)
        .take_while(|&c| c != 0)
        .collect()
}

/// One painted surface: the owner and slot it is filed under, and its finish.
struct MaterialUse<'a> {
    key: Vec<u8>,
    definition: PlanRef<'a>,
}

/// The key a surface has in the plan's paint table: `owner` or `owner:slot`.
fn usage_key(owner: &[u8], slot: &[u8]) -> Vec<u8> {
    let mut key = Vec::with_capacity(owner.len() + slot.len() + 1);
    key.extend_from_slice(owner);
    if !slot.is_empty() {
        key.push(b':');
        key.extend_from_slice(slot);
    }
    key
}

/// A room has no id of its own. Its level and index name it within one index
/// of the plan, written the way the CRT prints `#room:%p:%d`.
fn room_key(level: usize, room: i32) -> Vec<u8> {
    format!("#room:{level:016X}:{room}").into_bytes()
}

/// Sort the surfaces by key and return the position of the first of each key.
fn distinct_uses(uses: &mut [MaterialUse]) -> Vec<usize> {
    crt_sort(uses, |a, b| a.key.cmp(&b.key));
    (0..uses.len())
        .filter(|&i| i == 0 || uses[i - 1].key != uses[i].key)
        .collect()
}

fn surface_listed(uses: &[MaterialUse], key: &[u8]) -> bool {
    crt_search(uses, |item| key.cmp(item.key.as_slice())).is_some()
}

/// Mark names from the sorted inventory in nested components and defaults.
fn direct_uses(item: PlanRef<'_>, ids: &[&CStr], linked: &mut [bool]) {
    for value in item.subtree() {
        let name = value.as_text();
        if name.is_empty() {
            continue;
        }
        if let Some(flag) =
            crt_search(ids, |&id| name.cmp(id)).and_then(|index| linked.get_mut(index))
        {
            *flag = true;
        }
    }
}

fn material_entry<'a>(mut rows: PlanEdit<'a>, material: PlanRef<'_>) -> PlanEdit<'a> {
    if let Some(i) = rows.view().id_index(material.id()) {
        return rows.into_at(i);
    }
    let index = rows.view().count();
    let mut row = rows.append_object();
    row.set_text(c"label", material.text(c"name"));
    row.set_text(c"hint", material.text(c"category"));
    row.set_text(c"id", material.id());
    rows.into_at(index)
}

fn count_usage(mut entry: PlanEdit<'_>) {
    let count = entry.view().num(c"uses");
    entry.set_number(c"uses", count + 1.);
}

/// Retain definitions named in defaults and embedded specifications
/// even when their components have no geometry in the scene.
fn mark_links(plan: PlanRef<'_>, mut rows: PlanEdit<'_>) {
    rows.sort_rows(|a, b| a.id().cmp(b.id()));
    let links = {
        let ids: Vec<_> = rows.view().children().map(PlanRef::id).collect();
        let mut linked = vec![false; ids.len()];
        let (list, paint) = (plan.field(c"customMaterials"), plan.field(c"materials"));
        for part in plan.children() {
            if part.same_node(list) || part.same_node(paint) || part.key() == Some(c"textures") {
                continue;
            }
            direct_uses(part, &ids, &mut linked);
        }
        linked
    };
    for (i, linked) in links.into_iter().enumerate() {
        if linked {
            rows.at(i as i32).set_flag(c"linked", true);
        }
    }
}

fn usage_rows<'a>(
    library: PlanRef<'a>,
    plan: PlanRef<'a>,
    mut items: Vec<MaterialUse<'a>>,
    limited: bool,
) -> json::Owned {
    let paint = plan.field(c"materials");
    let ground = paint.text(c"ground");
    let material = material_named(
        library,
        plan,
        if ground.is_empty() {
            c"ground-grass"
        } else {
            ground
        },
    );
    if !material.is_null() {
        items.push(MaterialUse {
            key: usage_key(b"ground", b""),
            definition: material,
        });
    }
    let mut result = json::Owned::empty_array();
    let mut rows = result.edit();
    for i in distinct_uses(&mut items) {
        count_usage(material_entry(rows.reborrow(), items[i].definition));
    }
    for item in paint.children() {
        let Some(key) = item.key() else {
            continue;
        };
        let material = material_named(library, plan, item.as_text());
        if material.is_null() {
            continue;
        }
        let mut entry = material_entry(rows.reborrow(), material);
        entry.set_flag(c"assigned", true);
        if !surface_listed(&items, key.to_bytes()) {
            count_usage(entry);
        }
    }
    for material in plan.field(c"customMaterials").children() {
        let mut entry = material_entry(rows.reborrow(), material);
        entry.set_flag(c"custom", true);
        if limited {
            entry.set_flag(c"limited", true);
        }
    }
    if rows.view().count() != 0 {
        mark_links(plan, rows);
    }
    result
}

/// # Safety
/// Keep the drawing and scene library live for this synchronous surface
/// index. The returned list owns its labels, IDs, flags and counts.
pub(crate) unsafe fn material_inventory(p: *mut Json) -> json::Owned {
    let book = unsafe { indexed_surfaces(p, null_mut()) };
    let mut limited = book.limited();
    let table = book.table();
    let mut items = Vec::with_capacity(table.finishes.len() + 1);
    for r in table.finishes {
        let slot = fixed_cstr(&r.slot).to_bytes();
        if !r.used || r.map < 0 || slot == b"ground" {
            continue;
        }
        let Some(map) = table.map(r.map) else {
            limited = true;
            continue;
        };
        // SAFETY: the completed scene holds references only to the
        // supplied drawing and its active library. This read cannot
        // dispatch or replace either tree.
        let owner = unsafe { PlanRef::from_raw(r.owner) }.id().to_bytes();
        let key = if owner.is_empty() {
            usage_key(&room_key(r.level.addr(), r.room), slot)
        } else if owner.len() > 768 {
            limited = true;
            continue;
        } else {
            usage_key(owner, slot)
        };
        items.push(MaterialUse {
            key,
            definition: unsafe { PlanRef::from_raw(map.def) },
        });
    }
    let (library, plan) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    usage_rows(library, plan, items, limited)
}

/// # Safety
/// Supply the active scene's readable plan. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn used_materials(p: *mut Json) -> *mut Json {
    unsafe { material_inventory(p) }.into_raw()
}

fn plan_folder(path: &[u16]) -> CString {
    let leaf = String::from_utf16_lossy(crate::files::path_leaf(wide_content(path)));
    let name = leaf
        .rsplit_once('.')
        .map_or(leaf.as_ref(), |(stem, _)| stem);
    if leaf.len() >= 1024 || name.is_empty() {
        c"Untitled".to_owned()
    } else {
        CString::new(name).unwrap_or_else(|_| c"Untitled".to_owned())
    }
}

enum CatalogSelection<'a> {
    Material(&'a CStr),
    Used(PlanRef<'a>),
}

/// Stage every addition in a detached catalog. A failed transfer or
/// file write must leave the current catalog and all its rows intact.
fn prepare_catalog(
    sources: FinishSources<'_>,
    selection: CatalogSelection<'_>,
    folder: &CStr,
) -> Option<json::Owned> {
    let mut next = sources.catalog.duplicate()?;
    let mut add = |item: PlanRef<'_>| {
        let transfer = FinishChange::to_catalog(
            sources.library,
            next.view(),
            next.view(),
            sources.drawing,
            item,
            folder,
            PlanRef::empty(),
        )?;
        transfer.apply(next.edit()).then_some(())
    };
    match selection {
        CatalogSelection::Material(name) => add(sources.material(name))?,
        CatalogSelection::Used(rows) => {
            for row in rows.children() {
                if row.num(c"uses") == 0. && !row.flag(c"assigned") {
                    continue;
                }
                let material = material_named(sources.library, sources.drawing, row.id());
                if !material.is_null() {
                    add(material)?;
                }
            }
        }
    }
    Some(next)
}

/// Save one stored material to the User Catalog without another dialog.
pub(crate) unsafe fn commit_material_catalog(name: &CStr, folder: &CStr) -> bool {
    let next = unsafe {
        with_finish_sources(|sources| {
            prepare_catalog(sources, CatalogSelection::Material(name), folder)
        })
    };
    next.is_some_and(|next| unsafe { commit_catalog(next) })
}

pub(crate) unsafe fn save_to_catalog(selected: Option<CString>) {
    let Some(revision) = (unsafe { FinishRevision::capture() }) else {
        return;
    };
    let folder = if selected.is_none() {
        plan_folder(&app().path.get())
    } else {
        c"My materials".to_owned()
    };
    let mut values = json::Owned::empty_object();
    values.edit().set_text(c"folder", &folder);
    let mut fields = InspectorFields::default();
    fields.add(
        wide_str!("Materials"),
        c"folder",
        wide_str!("Catalog folder"),
        LABEL,
    );
    // SAFETY: the values and labels are private to the inspector. The
    // selected key survives a nested plan edit or profile replacement.
    if !unsafe { fields.edit(wide_str!("Add to User Catalog"), &mut values) }
        || !unsafe { revision.current() }
    {
        return;
    }
    let rows;
    let selection = if let Some(name) = selected.as_deref() {
        CatalogSelection::Material(name)
    } else {
        rows = unsafe { material_inventory(plan()) };
        CatalogSelection::Used(rows.view())
    };
    let next = unsafe {
        with_finish_sources(|sources| {
            prepare_catalog(sources, selection, values.view().text(c"folder"))
        })
    };
    if !next.is_some_and(|next| unsafe { commit_catalog(next) }) {
        unsafe {
            notice(wide_ptr!(
                "Could not save these materials. Check the catalog location and 16 MiB limit."
            ))
        };
    }
    unsafe { refresh() };
}

pub(crate) fn material_choices(
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    drawing: PlanRef<'_>,
) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    let local = drawing.field(c"customMaterials");
    let overrides: std::collections::HashSet<_> = local.children().map(PlanRef::id).collect();
    for (index, (list, label)) in [
        (local, Some(c"Plan materials")),
        (catalog.field(c"customMaterials"), Some(c"User catalog")),
        (library.field(c"materials"), None),
    ]
    .into_iter()
    .enumerate()
    {
        for item in list.children() {
            if index > 0 && overrides.contains(item.id()) {
                continue;
            }
            let mut row = json::Owned::empty_object();
            row.edit().set_text(c"label", item.text(c"name"));
            row.edit()
                .set_text(c"hint", label.unwrap_or_else(|| item.text(c"category")));
            row.edit().set_text(c"id", item.id());
            rows.edit().append_owned(row);
        }
    }
    rows
}

/// # Safety
/// The current editor owns readable plan and catalog roots for the call.
/// The caller owns the returned choices.
#[no_mangle]
pub unsafe extern "C" fn material_list() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    unsafe {
        material_choices(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().catalog.get()),
            PlanRef::from_raw(plan()),
        )
    }
    .into_raw()
}

unsafe fn choose_replacement(
    h: *mut c_void,
    mut manager: Option<&mut json::Owned>,
    source: &CStr,
) -> i32 {
    let Some(revision) = (unsafe { FinishRevision::capture() }) else {
        return 0;
    };
    let mut rows = unsafe {
        with_finish_sources(|sources| {
            let drawing = manager
                .as_deref()
                .map_or(sources.drawing, json::Owned::view);
            material_choices(sources.library, sources.catalog, drawing)
        })
    };
    let mut list = rows.edit();
    let mut default = list.append_object();
    default.set_text(c"label", c"Default finish");
    default.set_text(c"hint", c"Remove matching overrides");
    default.set_text(c"id", c"");
    let choices = ChoicePrompt::read(
        wide_str!("Replace Material Throughout Plan"),
        rows.view(),
        0,
        wide_str!("Replace"),
    );
    // SAFETY: the dialog has owned labels and keys. Neither source nor
    // destination needs a live reference into the plan during the prompt.
    let index = unsafe { choices.show(h) };
    let row = rows.view().at(index);
    if row.is_null() || !unsafe { revision.current() } {
        return 0;
    }
    let key = row.id();
    let p = manager
        .as_deref_mut()
        .map_or_else(|| plan(), json::Owned::as_mut_ptr);
    let target = unsafe { catalog_material(p, key.as_ptr().cast_mut()) };
    if !key.is_empty() && target.is_null() {
        return -1;
    }
    unsafe { replace_paint(p, source, target) }
}

enum Definition {
    Blank,
    Import,
    Source { key: CString, duplicate: bool },
}

impl Definition {
    fn prepare(self, sources: FinishSources<'_>) -> Option<(json::Owned, Option<json::Owned>)> {
        let (item, keep) = match &self {
            Self::Blank | Self::Import => (PlanRef::empty(), true),
            Self::Source { key, duplicate } => {
                let material = sources.material(key);
                if material.is_null() {
                    return None;
                }
                (material, !duplicate)
            }
        };
        let mut draft = draft_finish(sources.library, item, keep);
        if matches!(self, Self::Import) {
            draft.edit().set_text(c"category", c"Imported");
        }
        let source = if item.id().to_bytes().starts_with(b"user:") {
            item.duplicate()
        } else {
            None
        };
        Some((draft, source))
    }
}

pub(crate) fn store_definition(
    mut drawing: PlanEdit<'_>,
    catalog: PlanRef<'_>,
    source: Option<json::Owned>,
    draft: json::Owned,
) -> Option<CString> {
    if let Some(source) = source {
        if !install_finish(drawing.reborrow(), catalog, source.view()) {
            return None;
        }
    }
    let saved = store_finish(drawing, draft);
    (!saved.is_null()).then(|| saved.id().to_owned())
}

pub(crate) unsafe fn library_finish(key: CString, duplicate: bool) {
    unsafe { edit_definition(Definition::Source { key, duplicate }) }
}

unsafe fn edit_definition(definition: Definition) {
    let importing = matches!(definition, Definition::Import);
    // SAFETY: the live material is read only until both draft and
    // optional catalog source have independent owners.
    let Some((draft, source)) =
        (unsafe { with_finish_sources(|sources| definition.prepare(sources)) })
    else {
        return;
    };
    let Some(edit) = (unsafe { inspect_finish(null_mut(), draft, None, importing) }) else {
        return;
    };
    let Some(draft) = (unsafe { edit.accept_in_plan() }) else {
        return;
    };
    let before = DrawingMark::capture();
    let key = unsafe {
        store_definition(
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(app().catalog.get()),
            source,
            draft,
        )
    };
    let ok = key.is_some();
    if ok {
        unsafe { select_paint(key) };
    }
    if before.is_some_and(DrawingMark::current) {
        unsafe { publish_edit(ok) };
    }
}

/// # Safety
/// The live desktop owns the drawing and the current material.
#[no_mangle]
pub unsafe extern "C" fn edit_paint_material() {
    if !on_editor_thread() {
        return;
    }
    let selected = unsafe { PlanRef::from_raw(paint_current()) };
    if !selected.is_null() {
        let key = selected.id().to_owned();
        let duplicate = unsafe { PlanRef::from_raw(plan()) }
            .field(c"customMaterials")
            .find_id(&key)
            .is_null();
        unsafe { edit_definition(Definition::Source { key, duplicate }) };
    }
}

/// # Safety
/// Called with a live drawing on the editor thread. Every modal
/// command validates its own destination after Windows returns.
#[no_mangle]
pub unsafe extern "C" fn material_command(cmd: i32) -> bool {
    if !editor_available() || !(MAT_PLAN..=MAT_KEEP).contains(&cmd) {
        return false;
    }
    let current = unsafe { PlanRef::from_raw(paint_current()) };
    let selected = (!current.is_null()).then(|| current.id().to_owned());
    match cmd {
        MAT_NEW => unsafe { edit_definition(Definition::Blank) },
        MAT_IMPORT => unsafe { edit_definition(Definition::Import) },
        MAT_PLAN | MAT_CATALOG => unsafe { show_materials(cmd == MAT_CATALOG) },
        MAT_LIBRARY => unsafe { save_to_catalog(None) },
        MAT_EDIT => {
            unsafe { begin_variant(PAINT_TOOL, PAINT_EDIT, None) };
        }
        MAT_KEEP | MAT_REPLACE | MAT_DUPLICATE => {
            if let Some(key) = selected {
                if cmd == MAT_KEEP {
                    unsafe { save_to_catalog(Some(key)) };
                } else if cmd == MAT_REPLACE {
                    let count = unsafe { choose_replacement(null_mut(), None, &key) };
                    if count != 0 {
                        unsafe { publish_edit(count > 0) };
                    }
                } else {
                    unsafe {
                        edit_definition(Definition::Source {
                            key,
                            duplicate: true,
                        })
                    };
                }
            } else {
                unsafe { notice(wide_ptr!("Select a material first.")) };
            }
        }
        MAT_PURGE => {
            let before = DrawingMark::capture();
            let p = PlanRef::from_raw(plan());
            let keep = texture_usage(p);
            let count = keep.iter().filter(|&&used| !used).count();
            if count == 0 {
                notice(wide_ptr!("No unused textures were found."));
            } else {
                let stamp = p.field(c"textures").stamp(0);
                let plural = if count == 1 { "" } else { "s" };
                let mut message =
                    format!("Remove {count} unused texture image{plural} from this plan?")
                        .encode_utf16()
                        .chain([0])
                        .collect::<Vec<_>>();
                if native_prompt(
                    app().main.get(),
                    message.as_mut_ptr(),
                    wide_ptr!("Plan Materials"),
                    1 | 32,
                ) == 1
                    && before.is_some_and(DrawingMark::current)
                    && PlanRef::from_raw(plan()).field(c"textures").stamp(0) == stamp
                    && texture_usage(PlanRef::from_raw(plan())) == keep
                {
                    PlanEdit::from_raw(plan())
                        .field(c"textures")
                        .retain_slots(&keep);
                    changed(true);
                }
            }
        }
        _ => return false,
    }
    true
}

struct FinishManager {
    data: json::Owned,
    catalog: Option<json::Owned>,
    rows: Vec<FinishRow>,
    paint: Option<CString>,
    layout: DialogFrame,
    pane: Option<MaterialPane>,
    user: bool,
    dirty: bool,
    descending: bool,
    sort: i32,
}

impl FinishManager {
    fn new(data: PlanRef<'_>, user: bool) -> Option<Self> {
        Some(Self {
            data: data.duplicate()?,
            catalog: None,
            rows: Vec::new(),
            paint: None,
            layout: DialogFrame::default(),
            pane: None,
            user,
            dirty: false,
            descending: false,
            sort: 0,
        })
    }
}

/// Each row survives rebuilding the list and has no borrow into the
/// working plan, catalog or active Windows control.
struct FinishRow {
    id: CString,
    title: CString,
    category: CString,
    origin: &'static CStr,
    uses: i32,
    custom: bool,
    limited: bool,
    linked: bool,
    active: bool,
}

impl FinishRow {
    fn read(row: PlanRef<'_>, materials: PlanRef<'_>, user: bool) -> Self {
        let custom = row.flag(c"custom");
        let origin = if user {
            c"User Catalog"
        } else if !custom {
            c"Library"
        } else if materials.field(row.id()).is_null() {
            c"Plan"
        } else {
            c"Edited library"
        };
        Self {
            id: row.id().to_owned(),
            title: row.text(c"label").to_owned(),
            category: row.text(c"hint").to_owned(),
            origin,
            uses: row.num(c"uses") as i32,
            custom,
            limited: row.flag(c"limited"),
            linked: row.flag(c"linked"),
            active: in_use(row),
        }
    }

    fn removable(&self, user: bool) -> bool {
        user || (self.custom && !self.active)
    }

    fn compare(&self, other: &Self, column: i32) -> Ordering {
        match column {
            1 => self.uses.cmp(&other.uses),
            2 => name_order(self.origin, other.origin),
            3 => name_order(&self.category, &other.category),
            _ => Ordering::Equal,
        }
        .then_with(|| name_order(&self.title, &other.title))
        .then_with(|| self.id.cmp(&other.id))
    }
}

fn in_use(row: PlanRef<'_>) -> bool {
    row.num(c"uses") > 0. || row.flag(c"assigned") || row.flag(c"linked") || row.flag(c"limited")
}

unsafe fn finish_rows(data: &mut json::Owned, user: bool) -> Vec<FinishRow> {
    let source = if user {
        let mut list = json::Owned::empty_array();
        for material in data.view().field(c"customMaterials").children() {
            material_entry(list.edit(), material);
        }
        list
    } else {
        unsafe { material_inventory(data.as_mut_ptr()) }
    };
    let library = PlanRef::from_raw(scene_library().data).field(c"materials");
    source
        .view()
        .children()
        .map(|r| FinishRow::read(r, library, user))
        .collect()
}

fn finish_tags(rows: &[FinishRow], column: i32, descending: bool) -> Vec<i64> {
    list_tags(rows, descending, |a, b| a.compare(b, column))
}

fn material_search(name: &[u16], words: &[u16]) -> bool {
    wide_content(words)
        .split(|ch| matches!(ch, 32 | 9))
        .filter(|word| !word.is_empty())
        .all(|word| SearchLocale::User.contains(name, word))
}

fn selected_finishes(list: ReportList<'_>, rows: &[FinishRow]) -> Vec<usize> {
    list.selections()
        .take(rows.len())
        .filter_map(|row| list.row_index(row, rows.len()))
        .collect()
}

impl FinishRow {
    fn details(&self, count: usize) -> Vec<u16> {
        let mut name = [0; 256];
        let mut category = [0; 160];
        write_wide(&mut name, &self.title);
        write_wide(&mut category, &self.category);
        let mut text = Vec::new();
        if count > 1 {
            text.extend(format!("{count} selected. Merge keeps ").encode_utf16());
            text.extend(wide_content(&name).iter().take(125));
            text.push(46);
        } else {
            text.extend(wide_content(&name).iter().take(120));
            text.extend("\r\n".encode_utf16());
            text.extend(wide_content(&category).iter().take(96));
            let status = if self.linked {
                "  Used in settings"
            } else if self.limited {
                "  Usage incomplete"
            } else {
                "  "
            };
            text.extend(status.encode_utf16());
        }
        text.push(0);
        text
    }

    fn insert(&self, list: ReportList<'_>, user: bool, words: &[u16], tag: i64) -> Option<i32> {
        let mut title = [0; 384];
        let mut hint = [0; 256];
        let mut source = [0; 64];
        write_wide_label(&mut title, &self.title);
        write_wide_label(&mut hint, &self.category);
        write_wide(&mut source, self.origin);
        if !words.is_empty() {
            let line = [
                wide_content(&title),
                wide_content(&hint),
                wide_content(&source),
            ]
            .join(&32);
            if !material_search(&line, words) {
                return None;
            }
        }
        let uses = if user {
            vec![0]
        } else {
            self.uses.to_string().encode_utf16().chain([0]).collect()
        };
        list.insert([&title, &uses, &source, &hint], tag)
    }
}

impl FinishManager {
    fn material<'a>(&'a self, library: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
        if self.user {
            self.data.view().field(c"customMaterials").find_id(key)
        } else {
            material_named(library, self.data.view(), key)
        }
    }

    fn selection(&self, list: ReportList<'_>) -> Option<CString> {
        let index = list.row_index(list.selected()?, self.rows.len())?;
        Some(self.rows.get(index)?.id.clone())
    }

    unsafe fn buttons(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        let selected = selected_finishes(list, &self.rows);
        if !list.live() {
            return;
        }
        let row = selected.first().and_then(|&i| self.rows.get(i));
        let count = selected.len();
        let available = {
            // SAFETY: read only until display copies both preview trees.
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let item = self.material(library, row.map_or(c"", |r| r.id.as_c_str()));
            let available = !item.is_null();
            if let Some(pane) = &self.pane {
                pane.display(item, linked_picture(self.data.view(), item));
            }
            available
        };
        let one = count == 1 && available;
        let erase = count > 0 && selected.iter().all(|&i| self.rows[i].removable(self.user));
        let merge = count > 1 && selected.iter().all(|&i| !self.rows[i].limited);
        let restore = one && !self.user && row.is_some_and(|r| r.origin == c"Edited library");
        let replace = one && !self.user && row.is_some_and(|r| !r.limited);
        for (id, enabled) in [
            (14, one),
            (16, one),
            (17, erase),
            (19, merge && !self.user),
            (20, replace),
            (21, count > 0 && !self.user),
            (22, one),
            (23, restore),
        ] {
            window.enable_child(id, enabled);
        }
        let details = row
            .filter(|_| available)
            .map_or_else(|| vec![0], |r| r.details(count));
        window.child_text(13, &details);
    }

    unsafe fn fill(
        &mut self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        select: &CStr,
        rebuild: bool,
    ) {
        if rebuild {
            self.rows = unsafe { finish_rows(&mut self.data, self.user) };
        }
        let tags = finish_tags(&self.rows, self.sort, self.descending);
        let mut words = [0; 256];
        let words = window.read_child(10, &mut words).unwrap_or_default();
        let Some(redraw) = list.refill() else {
            return;
        };
        let mut purge = unused_textures(self.data.view()) > 0;
        let mut active = 0;
        let mut any = false;
        for (row, tag) in self.rows.iter().zip(tags) {
            active += i32::from(row.active);
            purge |= row.removable(self.user);
            if let Some(i) = row.insert(list, self.user, words, tag) {
                any = true;
                if row.id.as_c_str() == select {
                    list.focus_row(i);
                }
            }
        }
        list.sort_tags(None);
        if let Some(row) = list.selected() {
            list.ensure_visible(row);
        } else if any {
            list.focus_row(0);
            list.ensure_visible(0);
        }
        std::mem::drop(redraw);
        let mut status = format!("{} materials", self.rows.len());
        if !self.user {
            status.push_str(&format!(", {active} in use"));
        }
        let line: Vec<u16> = status.encode_utf16().chain([0]).collect();
        window.child_text(11, &line);
        window.enable_child(18, purge && !self.user);
        unsafe { self.buttons(window, list) };
    }
}

unsafe fn manager_delete(
    e: &mut FinishManager,
    names: PlanRef<'_>,
    purge: bool,
    restore: bool,
) -> bool {
    let library = PlanRef::from_raw(scene_library().data).field(c"materials");
    let mut changed = false;
    {
        let mut data = e.data.edit();
        let mut list = data.field(c"customMaterials");
        for i in (0..list.view().count()).rev() {
            let id = list.view().at(i).id();
            if !purge && names.field(id).is_null() {
                continue;
            }
            let allowed = if restore {
                !library.field(id).is_null()
            } else {
                e.rows
                    .iter()
                    .find(|r| r.id.as_c_str() == id)
                    .is_some_and(|r| r.removable(e.user))
            };
            if allowed {
                list.remove(i);
                changed = true;
            }
        }
    }
    if purge || e.user {
        changed |= purge_textures(e.data.edit()) > 0;
    }
    changed
}

unsafe fn catalog_copy(existing: Option<&json::Owned>) -> Option<json::Owned> {
    // SAFETY: take a detached copy on the editor thread before changing
    // the user's staged entries or invoking any catalog storage operations.
    existing
        .map_or_else(
            || unsafe { PlanRef::from_raw(app().catalog.get()) },
            json::Owned::view,
        )
        .duplicate()
}

unsafe fn manager_library(e: &mut FinishManager, names: PlanRef<'_>) -> bool {
    let Some(mut next) = catalog_copy(e.catalog.as_ref()) else {
        return false;
    };
    for row in names.children() {
        let Some(name) = row.key() else { continue };
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let material = e.material(library, name);
        let category = material.text(c"category");
        let folder = if category.is_empty() {
            c"My materials"
        } else {
            category
        };
        if !FinishChange::to_catalog(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().catalog.get()),
            next.view(),
            e.data.view(),
            material,
            folder,
            PlanRef::empty(),
        )
        .is_some_and(|job| job.apply(next.edit()))
        {
            return false;
        }
    }
    e.catalog = Some(next);
    true
}

unsafe fn manager_edit(
    window: Option<DialogWindow<'_>>,
    e: &mut FinishManager,
    name: &CStr,
    cmd: i32,
) -> Option<CString> {
    let h = window.map_or_else(|| app().main.get(), |window| window.handle);
    // SAFETY: read the source only when creating the independent draft.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let item = if cmd == 15 {
        PlanRef::empty()
    } else {
        let selected = e.material(library, name);
        if selected.is_null() {
            return None;
        }
        selected
    };
    let mut draft = draft_finish(library, item, cmd == 14);
    if e.user && cmd != 14 {
        fresh_id(draft.edit(), c"user");
    }
    let edit = unsafe { inspect_finish(h, draft, Some(e), false) }?;
    let draft = unsafe { edit.accept(e.data.edit()) }?;
    let mut ok = true;
    if picture_id(draft.view()).is_some() && linked_picture(e.data.view(), draft.view()).is_null() {
        let source = PlanRef::from_raw(if e.user { plan() } else { app().catalog.get() });
        ok = install_picture(e.data.edit(), linked_picture(source, draft.view()));
    }
    let saved = if ok {
        store_finish(e.data.edit(), draft)
    } else {
        PlanRef::empty()
    };
    if saved.is_null() {
        let error = wide_str!("Could not save the material. Check the image and material limits.");
        if let Some(window) = window {
            window.child_text(24, error);
        } else {
            unsafe { notice(error.as_ptr().cast_mut()) };
        }
        return None;
    }
    Some(saved.id().to_owned())
}

impl FinishManager {
    unsafe fn action(&mut self, window: DialogWindow<'_>, list: ReportList<'_>, cmd: i32) {
        if !window.child_enabled(cmd) {
            return;
        }
        let selected = selected_finishes(list, &self.rows);
        if !list.live() {
            return;
        }
        let mut selection = selected
            .first()
            .map(|&i| self.rows[i].id.clone())
            .unwrap_or_default();
        let mut names = json::Owned::empty_object();
        for i in selected {
            names.edit().set_flag(&self.rows[i].id, true);
        }
        let mut dirty = false;
        match cmd {
            14..=16 => {
                if let Some(saved) = unsafe { manager_edit(Some(window), self, &selection, cmd) } {
                    selection = saved;
                    dirty = true;
                }
            }
            17 | 18 | 23 => {
                dirty = unsafe { manager_delete(self, names.view(), cmd == 18, cmd == 23) }
            }
            19 => {
                names.edit().unset(&selection);
                // SAFETY: the manager owns the list and the draft. Resolve
                // the material only for this synchronous assignment.
                let keep = self
                    .material(
                        unsafe { PlanRef::from_raw(scene_library().data) },
                        &selection,
                    )
                    .as_ptr()
                    .cast_mut();
                if keep.is_null() {
                    return;
                }
                let n = unsafe { merge_finishes(self.data.as_mut_ptr(), names.as_mut_ptr(), keep) };
                if n < 0 {
                    window.child_text(
                        24,
                        wide_str!(
                            "The plan exceeds the material or surface limit. Merge canceled."
                        ),
                    );
                } else {
                    let current = unsafe { finish_rows(&mut self.data, false) };
                    let prior = std::mem::replace(&mut self.rows, current);
                    dirty = unsafe { manager_delete(self, names.view(), false, false) } || n > 0;
                    self.rows = prior;
                }
            }
            20 if !selection.is_empty() => {
                let n =
                    unsafe { choose_replacement(window.handle, Some(&mut self.data), &selection) };
                dirty = n > 0;
                if n < 0 {
                    window.child_text(24,wide_str!("The plan exceeds the material, image or surface limit. Replacement canceled."));
                }
            }
            21 => {
                let status: &[u16] = if unsafe { manager_library(self, names.view()) } {
                    wide_str!("Click OK to save the selected materials to the User Catalog.")
                } else {
                    wide_str!(
                        "Could not add the selection. Check the User Catalog and its 16 MiB limit."
                    )
                };
                window.child_text(24, status);
            }
            _ => {}
        }
        if dirty && list.live() {
            self.dirty = true;
            window.child_text(10, wide_str!(""));
            unsafe { self.fill(window, list, &selection, true) };
            window.child_text(
                24,
                wide_str!("Click OK to keep your changes or Cancel to discard them."),
            );
        }
    }

    unsafe fn initialize(&mut self, window: DialogWindow<'_>, list: ReportList<'_>) {
        if self.user {
            window.title(wide_str!("User Catalog Materials"));
            for id in [18, 19, 20, 21, 23] {
                window.enable_child(id, false);
                window.hide_child(id);
            }
            window.child_text(
                24,
                wide_str!(
                    "Edits to the User Catalog leave copies already saved in plans unchanged."
                ),
            );
        } else {
            window.child_text(24,wide_str!("Select several materials with Ctrl or Shift. Merge keeps the first one listed. Purge removes unused definitions and images."));
        }
        if !window.is_live() {
            return;
        }
        // SAFETY: the parent is registered on this thread. Keep the
        // preview registration until the whole dialog is released.
        self.pane = unsafe { MaterialPane::attach(window.handle, 402, 8, 196, 177) };
        if !window.is_live() {
            return;
        }
        static ANCHORS: [DialogAnchor; 23] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 11,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 12,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 15,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 18,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 19,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 20,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 21,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 22,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 23,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 24,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 30,
                flags: MOVE_X | GROW_Y,
            },
            DialogAnchor {
                id: 31,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 32,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 33,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 34,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 35,
                flags: MOVE_X | MOVE_Y,
            },
        ];

        self.layout = unsafe { dialog_layout(window.handle, &ANCHORS) };
        window.edit_limit(10, 255);
        list.configure();
        let widths = if self.user {
            [191, 0, 73, 109]
        } else {
            [153, 38, 73, 109]
        };
        if !list.fixed_columns(
            [
                wide_str!("Material"),
                wide_str!("Uses"),
                wide_str!("Source"),
                wide_str!("Category"),
            ],
            widths,
            &[1],
        ) {
            return;
        }
        let selected = unsafe { PlanRef::from_raw(paint_current()) }
            .id()
            .to_owned();
        unsafe { self.fill(window, list, &selected, true) };
    }

    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !window.is_live() {
            return 0;
        }
        if msg != 272 && unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) } {
            return 1;
        }
        if !matches!(msg, 272 | 273 | 78) {
            return 0;
        }
        // SAFETY: control 12 is the material list in resource 215.
        let Some(list) = (unsafe { ReportList::attach(window, 12) }) else {
            return 0;
        };
        if msg == 272 {
            unsafe { self.initialize(window, list) };
            return 1;
        }
        if msg == 78 {
            // SAFETY: consume this WM_NOTIFY payload once, before
            // dispatching another command. Reject other controls.
            match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => unsafe { self.buttons(window, list) },
                Some(ReportEvent::Click { twice: true, .. }) => unsafe {
                    self.action(window, list, 14)
                },
                Some(ReportEvent::Column(column @ 0..=3)) => {
                    self.descending = self.sort == column && !self.descending;
                    self.sort = column;
                    let tags = finish_tags(&self.rows, column, self.descending);
                    list.sort_tags(Some(&tags));
                    unsafe { self.buttons(window, list) };
                }
                Some(ReportEvent::Key(46)) => unsafe { self.action(window, list, 17) },
                Some(ReportEvent::Key(65)) if keydown(17) => {
                    list.mark_all(true);
                    unsafe { self.buttons(window, list) };
                }
                _ => {}
            }
            return 0;
        }
        if self
            .pane
            .as_ref()
            .is_some_and(|pane| pane.dispatch(window.handle, wp))
        {
            return 1;
        }
        let cmd = (wp & 65535) as i32;
        let event = (wp >> 16) as u16;
        match cmd {
            10 if event == 768 => {
                let selected = self.selection(list).unwrap_or_default();
                unsafe { self.fill(window, list, &selected, false) };
            }
            2 => window.end(false),
            1 => window.end(true),
            22 => {
                if list.selections().take(2).count() != 1 {
                    return 1;
                }
                let Some(id) = self.selection(list) else {
                    return 1;
                };
                self.paint = Some(id);
                window.end(true);
            }
            14..=23 if event == 0 => unsafe { self.action(window, list, cmd) },
            _ => return 0,
        }
        1
    }
}

unsafe fn commit_catalog(next: json::Owned) -> bool {
    // Do not publish the replacement until storage has accepted it.
    // On failure the previous catalog is still current and next drops.
    if !ProfileFile::Materials.save(next.view()) {
        return false;
    }
    let old = app().catalog.replace(next.into_raw());
    drop(old);
    true
}

/// # Safety
/// Called on the editor thread with a live, terminated material key.
#[no_mangle]
pub unsafe extern "C" fn catalog_item_action(id0: *mut i8, remove: bool) {
    if !on_editor_thread() || id0.is_null() {
        return;
    }
    let _guard = EditorGuard::enter();
    let key = CStr::from_ptr(id0).to_owned();
    let catalog = PlanRef::from_raw(app().catalog.get());
    if catalog.field(c"customMaterials").find_id(&key).is_null() {
        return;
    }
    let before = ProfileRevision::capture(ProfileFile::Materials, catalog);
    if remove
        && native_prompt(
            app().main.get(),
            wide_ptr!(
                "Delete this material from the User Catalog? Copies in saved plans will be kept."
            ),
            wide_ptr!("Delete Material"),
            (4 | 32) as u32,
        ) != 6
    {
        return;
    }
    if !unsafe { before.current() } {
        return;
    }
    let Some(mut e) = FinishManager::new(unsafe { PlanRef::from_raw(app().catalog.get()) }, true)
    else {
        return;
    };
    if remove {
        let mut data = e.data.edit();
        let mut materials = data.field(c"customMaterials");
        let Some(index) = materials.view().id_index(&key) else {
            return;
        };
        materials.remove(index);
    } else if unsafe { manager_edit(None, &mut e, &key, 14) }.is_none() {
        return;
    }
    if !unsafe { before.current() } {
        return;
    }
    purge_textures(e.data.edit());
    if commit_catalog(e.data) {
        refresh();
    } else {
        notice(wide_ptr!(
            "Could not save the User Catalog. Check the catalog location and its 16 MiB limit."
        ));
    }
}

fn apply_materials(mut plan: PlanEdit<'_>, draft: PlanRef<'_>) {
    for key in [c"customMaterials", c"textures", c"materials"] {
        plan.copy_field(draft, key);
    }
    plan.extend_missing(c"roomTags", draft.field(c"roomTags"));
}

#[no_mangle]
pub unsafe extern "C" fn show_materials(user: bool) {
    if !on_editor_thread() {
        return;
    }
    let _guard = EditorGuard::enter();
    let Some(revision) = (unsafe { FinishRevision::capture() }) else {
        return;
    };
    let original = if user { app().catalog.get() } else { plan() };
    let Some(editor) = FinishManager::new(PlanRef::from_raw(original), user) else {
        return;
    };
    // SAFETY: resource 215 matches the registered controls. run_form
    // lends the manager to just one message at a time and returns its
    // ownership only after the last nested notification has unwound.
    let (result, mut e) =
        unsafe { run_form(app().main.get(), 215, editor, FinishManager::message) };
    if result != 1 || !unsafe { revision.current() } {
        return;
    }
    e.pane = None;
    if user && e.dirty {
        purge_textures(e.data.edit());
        e.catalog = Some(std::mem::replace(&mut e.data, json::Owned::empty_object()));
    }
    if let Some(next) = e.catalog {
        if !commit_catalog(next) {
            notice(wide_ptr!(
                "Could not save the User Catalog. Check the catalog location and its 16 MiB limit."
            ));
            return;
        }
        refresh();
        if !unsafe { revision.drawing.current() } {
            return;
        }
    }
    let before = DrawingMark::capture();
    if !user && e.dirty {
        apply_materials(PlanEdit::from_raw(plan()), e.data.view());
        changed(true);
    }
    if let Some(id) = e
        .paint
        .filter(|_| before.is_some_and(DrawingMark::same_drawing))
    {
        if unsafe { with_finish_sources(|sources| !sources.material(&id).is_null()) } {
            unsafe { select_paint(Some(id)) };
        }
    }
}

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn material_folders_keep_the_original_file_stem_and_byte_limit() {
        for (path, name) in [
            (r"C:\Job\Living room.a.plan", c"Living room.a"),
            (r"C:\Job/.plan", c"Untitled"),
            ("work/été.plan", c"été"),
            ("folder/", c"Untitled"),
            ("a.plan\0ignored", c"a"),
            ("", c"Untitled"),
        ] {
            assert_eq!(
                plan_folder(&path.encode_utf16().collect::<Vec<_>>()).as_c_str(),
                name
            );
        }
        assert_eq!(plan_folder(&vec![0x00E9; 512]).as_c_str(), c"Untitled");
        assert_eq!(plan_folder(&vec![b'A' as u16; 1023]).as_bytes().len(), 1023);
    }

    #[test]
    fn catalog_batch_discards_prior_additions_when_an_image_is_missing() {
        let drawing=json::Owned::from_bytes(br#"{"customMaterials":[{"id":"first","name":"Ceramic"},{"id":"second","name":"Pine","texture":"asset:gone"}]}"#).unwrap();
        let catalog = json::Owned::from_bytes(br#"{"customMaterials":[]}"#).unwrap();
        let list = json::Owned::from_bytes(
            br#"[{"id":"first","uses":3},{"id":"second","assigned":true}]"#,
        )
        .unwrap();
        let sources = FinishSources {
            library: PlanRef::empty(),
            drawing: drawing.view(),
            catalog: catalog.view(),
        };
        let before = catalog.view().stamp(0);
        let single =
            prepare_catalog(sources, CatalogSelection::Material(c"first"), c"Folder").unwrap();
        assert!(single
            .view()
            .field(c"customMaterials")
            .at(0)
            .is(c"category", c"Folder"));
        assert!(prepare_catalog(sources, CatalogSelection::Used(list.view()), c"Folder").is_none());
        assert_eq!(before, catalog.view().stamp(0));
    }

    #[test]
    fn texture_names_keep_spaces_and_use_only_the_final_extension() {
        for (file, expected) in [
            (c"__birch--floor__tile.jpg", c"Birch floor tile"),
            (c"  --   copper.v2  finish  .png", c"Copper.v2  finish"),
            (c" _- .svg", c"Imported Texture"),
            (c"élan_bois", c"Élan bois"),
            (c"  cedar___--\t", c"Cedar"),
            (c".hidden", c"Imported Texture"),
        ] {
            assert_eq!(texture_name(file).as_c_str(), expected);
        }
        let long = CString::new("x".repeat(4097)).unwrap();
        assert!(texture_name(&long).as_bytes().len() <= 4095);
    }

    #[test]
    fn reselecting_images_only_replaces_the_pending_choice_and_keeps_a_custom_name() {
        let mut work=json::Owned::from_bytes(br##"{"name":"Custom Material","tint":"#FFffff","color":"#c8c4bc","textureParams":{"old":1}}"##).unwrap();
        let library = PlanRef::empty();
        start_finish(library, work.edit());
        assert!(!work.view().field(c"_edit").flag(c"blend"));
        let choices = InspectorChoices::new(json::Owned::empty_array());
        assert!(choices.include(c"asset:saved", c"Saved"));
        let root = choices.root();
        for (id, name) in [(c"a", c"Red"), (c"b", c"Green"), (c"c", c"Blue")] {
            let mut asset = json::Owned::empty_object();
            asset.edit().set_text(c"id", id);
            asset.edit().set_text(c"name", name);
            asset.edit().set_number(c"width", 320.);
            asset.edit().set_number(c"height", 640.);
            let pic = FinishImage { asset, rgb: 0x1060 };
            assert!(pic.apply(library, work.edit(), &choices));
            assert_eq!(choices.root(), root);
            assert_eq!(
                work.view().text(c"name"),
                if id == c"c" { c"My tile" } else { name }
            );
            assert_eq!(picture_id(work.view()), Some(id));
            assert!(work.view().is(c"imageColor", c"#001060"));
            assert!(!work.view().has(c"textureParams"));
            assert_eq!(pending_picture(work.edit()).num(c"height"), 96.);
            if id == c"b" {
                work.edit().set_text(c"name", c"My tile");
            }
        }
        for (key, exists) in [
            (c"asset:saved", true),
            (c"asset:a", false),
            (c"asset:b", false),
            (c"asset:c", true),
        ] {
            assert_eq!(choices.find(key, |row| !row.is_null()), Some(exists));
        }
        let mut data = json::Owned::empty_object();
        assert!(save_pending_picture(data.edit(), work.edit()));
        clean_finish_draft(work.edit());
        assert!(!work.view().has(c"_edit"));
        assert!(linked_picture(data.view(), work.view()).is(c"name", c"Blue"));
        assert_eq!(
            finish_fields(&choices, false).entry(38).unwrap().0,
            c"_library"
        );
        assert!(finish_fields(&choices, true).entry(38).is_none());
    }

    #[test]
    fn external_pictures_keep_local_bytes_and_reuse_identical_content() {
        let mut p = json::Owned::from_bytes(
            br#"{"textures":[{"id":"local","dataUrl":"first"},{"id":"other","dataUrl":"second"}]}"#,
        )
        .unwrap();
        let mut document = json::Owned::from_bytes(
            br#"{"image":{"id":"local","dataUrl":"second","extra":{"name":"copied"}}}"#,
        )
        .unwrap();
        let source = document.view().field(c"image");
        assert!(!install_picture(p.edit(), source));
        assert_eq!(
            import_picture_data(p.edit(), source, false).unwrap().id(),
            c"local"
        );
        assert_eq!(
            import_picture_data(p.edit(), source, true).unwrap().id(),
            c"other"
        );
        document
            .edit()
            .field(c"image")
            .set_text(c"dataUrl", c"third");
        let inserted =
            import_picture_data(p.edit(), document.view().field(c"image"), true).unwrap();
        assert_ne!(inserted.id(), c"local");
        assert!(inserted.key().is_none());
        assert!(inserted.field(c"extra").is(c"name", c"copied"));
        assert_eq!(document.view().field(c"image").id(), c"local");
        assert!(p.view().field(c"textures").at(0).is(c"dataUrl", c"first"));
        assert_eq!(p.view().field(c"textures").count(), 3);
    }

    #[test]
    fn texture_budget_rejects_overflow_and_allows_existing_entries_when_full() {
        assert!(texture_fits(TEXTURE_BYTE_LIMIT - 5, 5));
        assert!(!texture_fits(TEXTURE_BYTE_LIMIT - 5, 6));
        assert!(!texture_fits(usize::MAX, 2));
        let mut p = json::Owned::empty_object();
        for i in 0..TEXTURE_COUNT_LIMIT {
            let mut picture = json::Owned::empty_object();
            picture
                .edit()
                .set_text(c"id", &CString::new(i.to_string()).unwrap());
            p.edit().ensure_array(c"textures").append_owned(picture);
        }
        let before = p.view().stamp(0);
        let existing = json::Owned::from_bytes(br#"{"id":"130"}"#).unwrap();
        let extra = json::Owned::from_bytes(br#"{"id":"extra"}"#).unwrap();
        assert!(install_picture(p.edit(), existing.view()));
        assert!(!install_picture(p.edit(), extra.view()));
        assert_eq!(p.view().stamp(0), before);
    }

    #[test]
    fn cleanup_keeps_images_used_by_materials_bindings_and_block_overlays() {
        let mut p=json::Owned::from_bytes(br#"{"textures":[{"id":"p"},{"id":"lost"},{"id":"m"},{"id":"b"},{"id":"trace"},{"id":"gone"}],
        "materials":{"floor":"asset:b"},"customMaterials":[{"texture":"asset:m"}],"cadShapes":[{"imageId":"p"}],
        "cadBlockDefs":[{"shapes":[{"imageId":"trace"}]}]}"#).unwrap();
        assert_eq!(unused_textures(p.view()), 2);
        assert_eq!(purge_textures(p.edit()), 2);
        let ids = p
            .view()
            .field(c"textures")
            .children()
            .map(PlanRef::id)
            .collect::<Vec<_>>();
        assert_eq!(ids, [c"p", c"m", c"b", c"trace"]);
        assert_eq!(purge_textures(p.edit()), 0);
    }

    #[test]
    fn material_installation_skips_definition_lists_and_keeps_first_use_order() {
        let mut plan=json::Owned::from_bytes(br#"{"customMaterials":[{"id":"a","finish":"user:unused"}],"walls":[{"trimMaterial":"user:t","label":"user:unused"}],"mat":{"a":"user:b"},"materials":{"b":"user:t"},"textures":[{"ceiling":"user:unused"}]}"#).unwrap();
        let catalog = json::Owned::from_bytes(
            br#"{"customMaterials":[{"id":"user:b"},{"id":"user:t"},{"id":"user:unused"}]}"#,
        )
        .unwrap();
        assert!(adopt_catalog(plan.edit(), catalog.view()));
        assert!(adopt_catalog(plan.edit(), catalog.view()));
        let ids = plan
            .view()
            .field(c"customMaterials")
            .children()
            .map(PlanRef::id)
            .collect::<Vec<_>>();
        assert_eq!(ids, [c"a", c"user:t", c"user:b"]);
    }

    #[test]
    fn finish_equality_ignores_only_root_identity_and_category() {
        let base = json::Owned::from_bytes(
            br#"{"id":"a","params":{"id":"nested","points":[1,2,true]},"category":"One"}"#,
        )
        .unwrap();
        let mut other = json::Owned::from_bytes(
            br#"{"basedOn":"z","params":{"points":[1,2,true],"id":"nested"},"id":"b"}"#,
        )
        .unwrap();
        assert!(equivalent_finish(base.view(), other.view(), true));
        other.edit().field(c"params").set_text(c"id", c"new");
        assert!(!equivalent_finish(base.view(), other.view(), true));
        other.edit().field(c"params").set_text(c"id", c"nested");
        other.edit().field(c"params").field(c"points").remove(1);
        assert!(!equivalent_finish(base.view(), other.view(), true));
    }

    #[test]
    fn copy_label_reserves_the_suffix_and_never_splits_a_surrogate_pair() {
        for (n, tail, expected) in [
            (1014, "🏠", "🏠 (copy)"),
            (1014, "🏠X", "… (copy)"),
            (1015, "🏠", "… (copy)"),
            (1016, "", " (copy)"),
        ] {
            let mut item = json::Owned::empty_object();
            let prefix = "x".repeat(n);
            let original = CString::new(format!("{prefix}{tail}")).unwrap();
            item.edit().set_text(c"name", &original);
            let draft = draft_finish(PlanRef::empty(), item.view(), false);
            let label = draft.view().text(c"name").to_str().unwrap();
            assert_eq!(label, format!("{prefix}{expected}"));
            assert!(label.encode_utf16().count() <= 1023);
            assert_eq!(item.view().text(c"name"), original.as_c_str());
        }
    }

    #[test]
    fn normalize_materials_keeps_first_ids_and_validates_each_pair() {
        let mut plan = json::Owned::from_bytes(br##"{"customMaterials":[
            {"id":"a", "name":"   ","tile":[0,-3],"offset":[1],"color":"#123","accent":"white",
            "pattern":{"type":"brick","width":0,"lineColor":"#000000","shading":150}},
            {"id":"a","name":"duplicate"},null,{},{"id":"b","name":"B","tint":"red","pattern":{"type":"bad"}}]}"##).unwrap();
        let first = plan.view().field(c"customMaterials").at(0).as_ptr();
        normalize_finishes(plan.edit());
        normalize_finishes(plan.edit());
        let list = plan.view().field(c"customMaterials");
        let a = list.at(0);
        assert_eq!(list.count(), 2);
        assert_eq!(a.as_ptr(), first);
        assert!(a.is(c"name", c"Custom Material"));
        assert!(a.is(c"accent", c"#c8c4bc"));
        assert!(a.field(c"offset").is_null());
        assert_eq!(read_pair(a, c"tile", v(0., 0.)).y, 0.1);
        assert_eq!(a.field(c"pattern").num(c"width"), 0.05);
        assert_eq!(a.field(c"pattern").num(c"shading"), 100.);
        assert!(list.at(1).is(c"tint", c"#ffffff"));
        assert!(list.at(1).field(c"pattern").is_null());
    }

    #[test]
    fn material_properties_apply_only_the_selected_class() {
        let lib =
            json::Owned::from_bytes(br#"{"generators":{"fx-flame":{"tile":[10,20]}}}"#).unwrap();
        let mut m = json::Owned::from_bytes(br##"{"color":"#00ff00","texture":"fx-flame",
            "tint":"#008800","emissiveIntensity":5,"tile":[0,null],"opacity":0.98,"roughness":0.1}"##).unwrap();
        for (class, rough, opacity, metal, glow, transmission) in [
            (c"general", 0.1, 0.98, 0., 5., 0.),
            (c"mirror", 0.02, 1., 1., 0., 0.),
            (c"matte", 0.6, 1., 0., 0., 0.),
            (c"water", 0.06, 0.9, 0., 0., 0.6),
            (c"transparent", 0.04, 0.95, 0., 5., 0.9),
            (c"translucent", 0.1, 0.98, 0., 5., 0.),
        ] {
            m.edit().set_text(c"materialClass", class);
            let map = surface_map(lib.view(), m.view());
            assert_eq!(
                (
                    map.rough,
                    map.opacity,
                    map.metal,
                    map.glow,
                    map.transmission
                ),
                (rough, opacity, metal, glow, transmission)
            );
            assert_eq!((map.tile.x, map.tile.y), (10., 20.));
            assert_eq!(map.color, 0x008800);
            assert_eq!(map.light, map.color);
            assert!(map.flame && map.pixels.is_null());
        }
    }

    #[test]
    fn saving_replaces_only_the_requested_entry_and_observes_the_limit() {
        let mut plan = json::Owned::from_bytes(br#"{"customMaterials":[]}"#).unwrap();
        for i in 0..CUSTOM_MATERIAL_LIMIT {
            let mut p = plan.edit();
            let mut list = p.field(c"customMaterials");
            list.append_object()
                .set_text(c"id", &CString::new(i.to_string()).unwrap());
        }
        let before = plan.view().field(c"customMaterials").at(0).as_ptr();
        let extra = json::Owned::from_bytes(br#"{"id":"extra"}"#).unwrap();
        assert!(store_finish(plan.edit(), extra).is_null());
        let replacement = json::Owned::from_bytes(br#"{"id":"37","name":"New"}"#).unwrap();
        assert!(!store_finish(plan.edit(), replacement).is_null());
        let list = plan.view().field(c"customMaterials");
        assert_eq!(list.at(0).as_ptr(), before);
        assert_eq!(list.count(), CUSTOM_MATERIAL_LIMIT);
        assert!(list.at(37).is(c"name", c"New"));
    }

    fn lookup<'a>(library: &'a json::Owned, plan: &'a json::Owned) -> SurfaceLookup<'a> {
        SurfaceLookup {
            library: library.view(),
            loaded: library.view(),
            plan: plan.view(),
        }
    }

    #[test]
    fn fallback_names_do_not_borrow_the_query_buffer() {
        let library = json::Owned::from_bytes(br#"{"materials":{"oak":{"id":"oak"}}}"#).unwrap();
        let plan = json::Owned::empty_object();
        let source = lookup(&library, &plan);
        let name = {
            let query = CString::new("oak").unwrap();
            source.default_for(plan.view(), &query)
        };
        assert_eq!(name, c"oak");
        assert_eq!(
            name.as_ptr(),
            library
                .view()
                .field(c"materials")
                .field(c"oak")
                .key()
                .unwrap()
                .as_ptr()
        );
        assert_eq!(source.default_for(plan.view(), c"absent"), c"");
    }

    #[test]
    fn an_override_keeps_room_precedence_and_legacy_names() {
        let library = json::Owned::from_bytes(br#"{"mep":{"kinds":{"supply":{}}}}"#).unwrap();
        let plan = json::Owned::from_bytes(
            br#"{
            "terrain":{"id":"yard"},"duct":{"id":"run","kind":"supply"},"wall":{"id":"outer@1"},
            "materials":{"ground":"soil","yard:terrain":"stone","terrain:terrain":"sand","run:pipe":"metal",
              "outer@1:left":"blue","outer@1:left@lobby":"pink"}} "#,
        )
        .unwrap();
        let source = lookup(&library, &plan);
        let wall = plan.view().field(c"wall");
        assert_eq!(source.override_for(wall, c"left@lobby"), c"pink");
        assert_eq!(source.override_for(wall, c"left@outside"), c"blue");
        assert_eq!(
            source.override_for(plan.view().field(c"duct"), c"duct"),
            c"metal"
        );
        assert_eq!(
            source.override_for(plan.view().field(c"terrain"), c"surface"),
            c"sand"
        );
        assert_eq!(source.override_for(PlanRef::empty(), c"ground"), c"soil");
        let too_long = CString::new(format!("left@{}", "X".repeat(768))).unwrap();
        assert_eq!(source.override_for(wall, &too_long), c"");
    }

    #[test]
    fn assigning_an_override_copies_inputs_before_replacing_any_material() {
        let mut plan =
            json::Owned::from_bytes(br#"{"o":{"id":"unit"},"materials":{"unit:top":"oak"}}"#)
                .unwrap();
        let key = c"unit:top";
        let original = plan
            .view()
            .field(c"materials")
            .text(key)
            .as_ptr()
            .cast_mut();
        let owner = plan.view().field(c"o").as_ptr().cast_mut();
        // SAFETY: both pointers belong to this plan. The call may replace the
        // field that holds the input text, so do not inspect either pointer later.
        assert!(unsafe {
            assign_surface(
                plan.as_mut_ptr(),
                owner,
                c"top".as_ptr().cast_mut(),
                original,
            )
        });
        assert!(plan.view().field(c"materials").is(key, c"oak"));
        assert!(set_surface(plan.edit(), key, None));
        assert!(plan.view().field(c"materials").field(key).is_null());
        let mut invalid = json::Owned::from_bytes(br#"{"materials":[]}"#).unwrap();
        assert!(!set_surface(invalid.edit(), key, Some(c"leather")));
        assert_eq!(invalid.view().field(c"materials").kind(), ARRAY);
    }

    #[test]
    fn walls_keep_layer_order_and_lower_wall_finishes() {
        let plan = json::Owned::from_bytes(
            br#"{
            "wallTypes":[{"id":"a","layers":[{"material":"drywall"},{"material":"brick-red"}]},
              {"id":"b","layers":[{"material":"stone-rough"},{"material":"blue"}]}],
            "wall":{"typeId":"a","reverseLayers":true,"pony":{"lowerTypeId":"b"}}}"#,
        )
        .unwrap();
        let source = lookup(&plan, &plan);
        let wall = plan.view().field(c"wall");
        assert_eq!(source.default_for(wall, c"left@entry"), c"brick-red");
        assert_eq!(source.default_for(wall, c"right"), c"paint-white");
        assert_eq!(source.default_for(wall, c"lower-left"), c"blue");
        assert_eq!(source.default_for(wall, c"cap"), c"concrete");
    }

    #[test]
    fn individual_openings_keep_style_defaults_and_old_paint() {
        let library = json::Owned::from_bytes(
            br#"{"styles":[
            {"id":"door","kind":"door","family":"entry","resolved":{"hardware":"brass"}},
            {"id":"glass","kind":"window","family":"single-hung","mats":{"frame":"copper"}}]}"#,
        )
        .unwrap();
        let plan = json::Owned::from_bytes(br#"{
            "settings":{"openingDefaults":{"window":{"glass":"tinted"},"door-exterior":{"hardware":"black"}}},
            "materials":{"a:copper":"bronze"},
            "o":{"kind":"door","wallId":"w","offset":1,"mulled":{"components":[
                {"id":"a","kind":"window","style":"glass"},
                {"id":"b","kind":"door","style":"door","location":"exterior"},
                {"id":"c","kind":"window","style":"glass","glass":"frosted","opaqueGlass":"opaque"}]}}}"#).unwrap();
        let source = lookup(&library, &plan);
        let door = plan.view().field(c"o");
        assert_eq!(source.default_for(door, c"c0:frame"), c"bronze");
        assert_eq!(source.default_for(door, c"c0:glass"), c"glass-tinted");
        assert_eq!(source.default_for(door, c"c1:hardware"), c"metal-black");
        assert_eq!(source.default_for(door, c"c2:glass"), c"glass-opaque");
        assert_eq!(source.default_for(door, c"c200:glass"), c"");
    }

    #[test]
    fn cabinet_surfaces_respect_per_item_family_and_global_options() {
        let library = json::Owned::from_bytes(
            br#"{"cabinets":{"types":{"c":{"family":"wall"}},
            "family":{"wall":{"mat":{"body":"gray","hardware":"gold"}}}}}"#,
        )
        .unwrap();
        let plan = json::Owned::from_bytes(br#"{
            "settings":{"cabinets":{"wall":{"mat":{"body":"maple","trim":"birch"}},"mat":{"top":"white"}}},
            "materials":{"a:countertop":"oak"},
            "o":{"id":"a","catalogId":"c","props":{"mat":{"body":"cherry"},"sink":"farmhouse"}}}"#).unwrap();
        let source = lookup(&library, &plan);
        let item = plan.view().field(c"o");
        for (key, expected) in [
            (c"countertop-run", c"oak"),
            (c"body", c"cherry"),
            (c"trim", c"birch"),
            (c"top", c"white"),
            (c"hardware", c"gold"),
            (c"sink", c"porcelain-white"),
        ] {
            assert_eq!(source.default_for(item, key), expected, "{key:?}");
        }
    }

    #[test]
    fn numeric_list_tags_preserve_identity_when_columns_change() {
        let rows=json::Owned::from_bytes(br#"[{"id":"b","label":"Ash","hint":"Cool","uses":3},{"id":"a","label":"ash","hint":"Warm","custom":true,"uses":1},{"id":"c","label":"Oak","hint":"Gray","uses":2}]"#).unwrap();
        let library = json::Owned::from_bytes(br#"{"a":{}}"#).unwrap();
        let entries: Vec<_> = rows
            .view()
            .children()
            .map(|r| FinishRow::read(r, library.view(), false))
            .collect();
        std::mem::drop((library, rows));
        for (column, indices) in [
            (0, [1, 0, 2]),
            (1, [1, 2, 0]),
            (2, [1, 0, 2]),
            (3, [0, 2, 1]),
        ] {
            for descending in [false, true] {
                let mut tags = finish_tags(&entries, column, descending);
                tags.sort_by(|&a, &b| compare_list_tags(a, b, 0).cmp(&0));
                let got: Vec<_> = tags
                    .into_iter()
                    .map(|tag| list_tag_index(tag, entries.len()).unwrap())
                    .collect();
                let mut expected = indices;
                if descending {
                    expected.reverse()
                }
                assert_eq!(got, expected);
            }
        }
        for tag in [-1, 0, 4, 1 << 32, (3 << 32) + 1, i64::MAX] {
            assert_eq!(list_tag_index(tag, 3), None);
        }
        assert_eq!(list_tag_index(1, 0), None);
    }

    #[test]
    fn material_search_uses_only_supplied_units() {
        let line: Vec<_> = "Natural Oak, Warm".encode_utf16().collect();
        let query: Vec<_> = " WARM\t oak ".encode_utf16().collect();
        assert!(material_search(&line, &query));
        assert!(material_search(&line, &[]));
        assert!(!material_search(&line, wide_str!("oak blue")));
        assert!(!material_search(&line[..7], &query));
    }

    #[test]
    fn plan_material_updates_keep_existing_room_tags_and_unrelated_fields() {
        let mut plan = json::Owned::from_bytes(
            br#"{"roomTags":[{"id":"first"}],"textures":[1],"other":true}"#,
        )
        .unwrap();
        let draft = json::Owned::from_bytes(
            br#"{"roomTags":[{"id":"replace"},{"id":"added"}],"textures":[2],"other":false}"#,
        )
        .unwrap();
        apply_materials(plan.edit(), draft.view());
        apply_materials(plan.edit(), draft.view());
        std::mem::drop(draft);
        let tags = plan.view().field(c"roomTags");
        assert_eq!(tags.count(), 2);
        assert_eq!(tags.at(0).id(), c"first");
        assert_eq!(tags.at(1).id(), c"added");
        assert_eq!(plan.view().field(c"textures").at(0).scalar_number(), 2.);
        assert!(plan.view().flag(c"other"));
        assert!(plan.view().field(c"materials").is_null());
    }

    fn wall(n: usize) -> *mut Json {
        // Only compared, never read.
        (n * 64) as *mut Json
    }

    fn stretch(a: (f64, f64), b: (f64, f64), w: usize, left: i32, right: i32) -> Stretch {
        Stretch {
            a: v(a.0, a.1),
            b: v(b.0, b.1),
            wall: wall(w),
            left,
            right,
        }
    }

    #[test]
    fn search_follows_the_crt_probe_order_among_equal_keys() {
        let find = |items: &[i32], key: i32| crt_search(items, |item| key.cmp(item));
        assert_eq!(find(&[], 1), None);
        assert_eq!(find(&[1], 1), Some(0));
        assert_eq!(find(&[1, 1], 1), Some(0));
        assert_eq!(find(&[0, 1, 1], 1), Some(1));
        assert_eq!(find(&[1, 1, 1, 1], 1), Some(1));
        assert_eq!(find(&[1, 1, 1, 1, 1], 1), Some(2));
        assert_eq!(find(&[0, 0, 0, 0, 0, 1, 1], 1), Some(5));
        for n in 0..40 {
            let items: Vec<i32> = (0..n).map(|i| i * 2).collect();
            for (i, &key) in items.iter().enumerate() {
                assert_eq!(find(&items, key), Some(i));
                assert_eq!(find(&items, key + 1), None);
            }
            assert_eq!(find(&items, -1), None);
        }
    }

    #[test]
    fn options_match_whole_keys_only() {
        let kinds = b"none=No pattern|grid=Grid|grid-offset=Offset grid|sand=Sand";
        assert!(option_listed(kinds, b"none"));
        assert!(option_listed(kinds, b"grid"));
        assert!(option_listed(kinds, b"grid-offset"));
        assert!(option_listed(kinds, b"sand"));
        assert!(!option_listed(kinds, b"grid-"));
        assert!(!option_listed(kinds, b"Grid"));
        assert!(!option_listed(kinds, b"offset"));
        assert!(!option_listed(kinds, b""));
        assert!(!option_listed(b"", b"none"));
        let bare = b"material|finish|ceiling|floor";
        assert!(option_listed(bare, b"material"));
        assert!(option_listed(bare, b"floor"));
        assert!(!option_listed(bare, b"finis"));
        assert!(!option_listed(bare, b"floors"));
        // The original compared text across a separator.
        assert!(option_listed(bare, b"finish|ceiling"));
    }

    #[test]
    fn usage_keys_match_the_paint_table() {
        assert_eq!(usage_key(b"wall-1", b"left@room-2"), b"wall-1:left@room-2");
        assert_eq!(usage_key(b"ground", b""), b"ground");
        assert_eq!(room_key(0x12ab, 3), b"#room:00000000000012AB:3");
        assert_eq!(room_key(usize::MAX, -1), b"#room:FFFFFFFFFFFFFFFF:-1");
        assert_eq!(fixed_text(&[102, 108, 0, 120]), b"fl");
        assert_eq!(fixed_text(&[102, 108]), b"fl");
    }

    #[test]
    fn each_surface_counts_once() {
        let mut uses: Vec<MaterialUse> = ["w2:left", "w1", "w2:left", "ground", "w1:right", "w1"]
            .iter()
            .map(|key| MaterialUse {
                key: key.as_bytes().to_vec(),
                definition: PlanRef::empty(),
            })
            .collect();
        let first = distinct_uses(&mut uses);
        let keys: Vec<&[u8]> = first.iter().map(|&i| uses[i].key.as_slice()).collect();
        let expected: [&[u8]; 4] = [b"ground", b"w1", b"w1:right", b"w2:left"];
        assert_eq!(keys, expected);
        assert_eq!(uses.len(), 6);
        assert!(uses.windows(2).all(|pair| pair[0].key <= pair[1].key));
        for key in expected {
            assert!(surface_listed(&uses, key));
        }
        assert!(!surface_listed(&uses, b"w1:left"));
        assert!(!surface_listed(&uses, b"w"));
        assert!(!surface_listed(&[], b"w1"));
        assert!(distinct_uses(&mut []).is_empty());
    }

    #[test]
    fn wall_faces_find_their_rooms() {
        let edges = [
            stretch((0., 0.), (10., 0.), 1, 4, -1),
            stretch((10., 0.), (20., 0.), 1, 7, -1),
            stretch((0., 5.), (10., 5.), 2, 4, 4),
        ];
        assert_eq!(nearest_room(&edges, wall(1), true, v(2., 1.)), 4);
        assert_eq!(nearest_room(&edges, wall(1), true, v(18., 1.)), 7);
        assert_eq!(nearest_room(&edges, wall(1), false, v(18., 1.)), -1);
        // The first of two equally near stretches wins.
        assert_eq!(nearest_room(&edges, wall(1), true, v(10., 3.)), 4);
        assert_eq!(nearest_room(&edges, wall(3), true, v(2., 1.)), -1);
        assert_eq!(nearest_room(&[], wall(1), true, v(2., 1.)), -1);
        assert!(several_rooms(&edges, wall(1), true));
        assert!(!several_rooms(&edges, wall(1), false));
        assert!(!several_rooms(&edges, wall(2), true));
        assert!(!several_rooms(&edges, wall(3), true));
        // SAFETY: a missing floor is never read.
        assert!(unsafe { wall_edges(null_mut()) }.is_empty());
    }

    #[test]
    fn lamp_shades_keep_a_map_for_each_brightness() {
        let map = |def: usize, glow: f64| MaterialMap {
            def: wall(def),
            glow,
            ..Default::default()
        };
        let maps = [map(1, 0.0), map(2, 0.9), map(2, 0.45)];
        assert_eq!(prepared_map(&maps, wall(1), None), Some(0));
        assert_eq!(prepared_map(&maps, wall(2), None), Some(1));
        assert_eq!(prepared_map(&maps, wall(2), Some(0.45)), Some(2));
        assert_eq!(prepared_map(&maps, wall(2), Some(0.2)), None);
        assert_eq!(prepared_map(&maps, wall(3), None), None);
        assert_eq!(prepared_map(&[], wall(1), None), None);
    }

    #[test]
    fn plan_searches_read_the_whole_tree() {
        let src = br#"{
            "textures":[{"id":"t1","dataUrl":"12345"},{"id":"t2"},{"id":"t3","dataUrl":"123"}],
            "cadShapes":[{"imageId":"t1"}],
            "cadBlockDefs":[{"shapes":[{"id":"s"},{"imageId":"t3"}]}],
            "customMaterials":[{"id":"oak"}],
            "defaults":{"door":{"finish":"oak","parts":["pine",{"trim":"walnut"}]}},
            "walls":[{"id":"w","material":"brick"}]
        }"#;
        let tree = json::Owned::from_bytes(src).unwrap();
        let plan = tree.view();
        assert_eq!(texture_bytes(plan), 8);
        assert_eq!(texture_bytes(plan.field(c"walls")), 0);
        assert!(traced_images(plan).any(|id| id == c"t1"));
        assert!(!traced_images(plan).any(|id| id == c"t2"));
        assert!(traced_images(plan).any(|id| id == c"t3"));
        let ids = [c"brick", c"oak", c"pine", c"teak", c"walnut"];
        let mut linked = [false; 5];
        direct_uses(plan.field(c"defaults"), &ids, &mut linked);
        assert_eq!(linked, [false, true, true, false, true]);
        direct_uses(plan.field(c"walls"), &ids, &mut linked);
        assert_eq!(linked, [true, true, true, false, true]);
    }
}

#[cfg(test)]
mod book_tests {
    use super::*;

    #[test]
    fn scene_storage_grows_without_losing_earlier_surface_ids() {
        let mut book = SceneBook::default();
        for i in 0..270 {
            let map = book.append_map(MaterialMap {
                color: i,
                ..Default::default()
            });
            assert_eq!(map, i as i32);
            let entry = FinishRef {
                map,
                rgb: i,
                ..Default::default()
            };
            let code = book.intern(entry, c"front");
            assert_eq!(code, FINISH_MASK | i);
            assert_eq!(book.intern(entry, c"front"), code);
        }
        book.mark_used(FINISH_MASK | 42);
        book.mark_used(FINISH_MASK | 300);
        let table = book.table();
        assert_eq!(table.finishes.len(), 270);
        assert_eq!(table.maps.len(), 270);
        assert_eq!(table.finishes.iter().filter(|r| r.used).count(), 1);
        assert_eq!(
            table
                .map(table.finish(FINISH_MASK | 42).unwrap().map)
                .unwrap()
                .color,
            42
        );
        assert!(table.finish(42).is_none());
        assert!(table.finish(FINISH_MASK | 270).is_none());
        for i in [-1, 270, i32::MAX] {
            assert!(table.map(i).is_none());
        }
        let mut raw = book.into_raw();
        // SAFETY: into_raw transfers both arrays, the second call sees an empty book.
        unsafe {
            free_material_book(&mut raw);
            free_material_book(&mut raw);
        }
        assert!(raw.maps.is_null() && raw.refs.is_null());
    }

    #[test]
    fn table_validation_rejects_invalid_counts_before_reading_entries() {
        let mut map = MaterialMap::default();
        for (n, cap) in [(-1, 1), (1, -1), (2, 1), (MAP_LIMIT + 1, MAP_LIMIT + 1)] {
            let header = MaterialBook {
                maps: &mut map,
                n,
                cap,
                ..Default::default()
            };
            assert!(!valid_book(&header));
        }
        assert!(!valid_book(&MaterialBook {
            count: 1,
            capacity: 1,
            ..Default::default()
        }));
        assert!(valid_book(&MaterialBook::default()));
    }

    #[test]
    fn image_budget_is_checked_before_arithmetic_or_allocation() {
        let cap = 64 * 1024 * 1024;
        assert_eq!(texture_resolution(0, 2048), Some(2048));
        assert_eq!(texture_resolution(cap - 5 * 128 * 128, 256), Some(128));
        assert_eq!(texture_resolution(cap - 5 * 32 * 32 + 1, 32), None);
        assert_eq!(texture_resolution(usize::MAX, 2048), None);
        assert_eq!(texture_resolution(0, i32::MAX), None);
        assert_eq!(texture_resolution(0, -1), None);
    }

    #[test]
    fn surface_slots_are_terminated_and_component_names_remain_distinct() {
        let mut book = SceneBook::default();
        let first = book.intern(FinishRef::default(), c"wall");
        let second = book.intern(FinishRef::default(), c"wall:trim");
        assert_ne!(first, second);
        let key = CString::new(vec![b'z'; 400]).unwrap();
        let long = book.intern(FinishRef::default(), &key);
        assert_eq!(
            fixed_cstr(&book.table().finish(long).unwrap().slot)
                .to_bytes()
                .len(),
            127
        );
    }
}
