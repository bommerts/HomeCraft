use crate::*;
use std::ffi::CStr;

const TEMPLATE_FILTER: &str = "Open Architect (*.house)\0*.house\0JSON (*.json)\0*.json\0";

fn metric_unit(u: &CStr) -> bool {
    matches!(u.to_bytes(), b"mm" | b"cm" | b"m")
}

fn wants_metric(prefs: PlanRef<'_>) -> bool {
    prefs.is(c"newPlanUnits", c"metric")
        || (!prefs.is(c"newPlanUnits", c"imperial") && metric_unit(prefs.text(c"units")))
}

unsafe fn metric_defaults() -> bool {
    wants_metric(PlanRef::from_raw(app().prefs.get()))
}

fn normalize_display(plan: &mut PlanEdit<'_>, prefs: PlanRef<'_>) {
    let display = plan.view().settings().field(c"unitDisplay");
    let shown = display.text(c"units");
    let metric = match plan.view().text(c"units").to_bytes() {
        b"metric" => true,
        b"imperial" => false,
        _ if !shown.is_empty() => metric_unit(shown),
        _ => wants_metric(prefs),
    };
    let legacy =
        display.is_null() && !prefs.is_null() && metric_unit(prefs.text(c"units")) == metric;
    plan.set_text(c"units", if metric { c"metric" } else { c"imperial" });
    let mut settings = plan.field(c"settings");
    if settings.view().field(c"unitDisplay").kind() != OBJECT {
        settings.replace_object(c"unitDisplay");
    }
    let mut display = settings.field(c"unitDisplay");
    if legacy {
        display.set_text(c"units", prefs.text(c"units"));
        display.set_number(c"fraction", prefs.number(c"fraction", 8.0));
    }
    let shown = display.view().text(c"units");
    if !metric_unit(shown) && shown != c"ft-in" && shown != c"in" {
        display.set_text(c"units", if metric { c"mm" } else { c"ft-in" });
    }
    if !matches!(
        display.view().num(c"fraction"),
        2.0 | 4.0 | 8.0 | 16.0 | 32.0
    ) {
        display.set_number(c"fraction", 8.0);
    }
    if display.view().field(c"decimals").kind() == NUMBER {
        display.set_number(
            c"decimals",
            display.view().num(c"decimals").round().clamp(0.0, 4.0),
        );
    } else {
        display.set_null(c"decimals");
    }
}

/// # Safety
/// The editor thread must exclusively own the plan, separate from preferences.
#[no_mangle]
pub unsafe extern "C" fn normalize_plan_units(p: *mut Json) {
    normalize_display(
        &mut PlanEdit::from_raw(p),
        PlanRef::from_raw(app().prefs.get()),
    );
}

fn default_grid(metric: bool) -> f64 {
    if metric {
        10.0 / 25.4
    } else {
        1.0
    }
}

fn update_display(prefs: &mut PlanEdit<'_>, u: i32, fraction: i32) {
    let previous = metric_unit(prefs.view().text(c"units"));
    if previous != (u >= MM)
        && !prefs.view().field(c"grid").is_null()
        && (prefs.view().num(c"grid") - default_grid(previous)).abs() < 1e-6
    {
        prefs.set_number(c"grid", default_grid(u >= MM));
    }
    if !prefs.view().is(c"units", unit_name(u)) {
        prefs.set_text(c"units", unit_name(u));
    }
    if prefs.view().num(c"fraction") != f64::from(fraction) {
        prefs.set_number(c"fraction", f64::from(fraction));
    }
}

#[no_mangle]
pub unsafe extern "C" fn sync_plan_display() {
    let p = plan();
    if !app().prefs.get().is_null() && !p.is_null() {
        let u = units(p);
        let fraction = plan_fraction(p);
        update_display(&mut PlanEdit::from_raw(app().prefs.get()), u, fraction);
    }
}

fn uses_metric(plan: PlanRef<'_>) -> bool {
    plan.is(c"units", c"metric") || (!plan.is(c"units", c"imperial") && plan_units(plan) >= MM)
}

fn template_units(plan: PlanRef<'_>) -> &'static CStr {
    if uses_metric(plan) {
        c"metric"
    } else {
        c"imperial"
    }
}

/// # Safety
/// The plan is null or a readable tree for this call.
#[no_mangle]
pub unsafe extern "C" fn metric_plan(p: *mut Json) -> bool {
    uses_metric(unsafe { PlanRef::from_raw(p) })
}

unsafe fn system_of(p: *mut Json) -> *mut i8 {
    template_units(unsafe { PlanRef::from_raw(p) })
        .as_ptr()
        .cast_mut()
}

fn default_field(metric: bool) -> &'static CStr {
    if metric {
        c"defaultMetricTemplate"
    } else {
        c"defaultTemplate"
    }
}
fn default_key(metric: bool) -> *mut i8 {
    default_field(metric).as_ptr().cast_mut()
}

fn blank_id(metric: bool) -> &'static CStr {
    if metric {
        c"blank-metric"
    } else {
        c"blank"
    }
}

fn template_by_id<'a>(library: PlanRef<'a>, profile: PlanRef<'a>, id: &CStr) -> PlanRef<'a> {
    let built = library.field(c"templates").find_id(id);
    if !built.is_null() {
        built
    } else {
        profile.field(c"items").find_id(id)
    }
}

fn chosen_template<'a>(
    library: PlanRef<'a>,
    profile: PlanRef<'a>,
    prefs: PlanRef<'_>,
    metric: bool,
) -> PlanRef<'a> {
    let chosen = template_by_id(library, profile, prefs.text(default_field(metric)));
    let plan = chosen.field(c"plan");
    if plan.is_null() || metric != uses_metric(plan) {
        template_by_id(library, profile, blank_id(metric))
    } else {
        chosen
    }
}

/// # Safety
/// Read the active library and preferences on the editor thread. The result
/// expires when the editor replaces its template profile.
unsafe fn default_template(metric: bool) -> *mut Json {
    let (library, profile, prefs) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().templates.get()),
            PlanRef::from_raw(app().prefs.get()),
        )
    };
    chosen_template(library, profile, prefs, metric)
        .as_ptr()
        .cast_mut()
}

fn migrate_profile(library: PlanRef<'_>, mut prefs: PlanEdit<'_>, mut profile: PlanEdit<'_>) {
    if !matches!(
        prefs.view().text(c"newPlanUnits").to_bytes(),
        b"imperial" | b"metric"
    ) {
        let units = if wants_metric(prefs.view()) {
            c"metric"
        } else {
            c"imperial"
        };
        prefs.set_text(c"newPlanUnits", units);
    }
    let old = template_by_id(
        library,
        profile.view(),
        prefs.view().text(c"defaultTemplate"),
    );
    if !old.is_null() && uses_metric(old.field(c"plan")) {
        if prefs.view().text(c"defaultMetricTemplate").is_empty() {
            prefs.set_text(c"defaultMetricTemplate", old.id());
        }
        prefs.set_text(c"defaultTemplate", c"blank");
    }
    let key = template_units(profile.view());
    if profile.view().settings().kind() == OBJECT && !profile.view().has(key) {
        let mut legacy = json::Owned::empty_object();
        for name in [c"settings", c"wallTypes", c"saved"] {
            legacy.edit().copy_field(profile.view(), name);
            profile.unset(name);
        }
        legacy.edit().set_text(c"units", key);
        profile.replace(key, legacy);
    }
}

/// # Safety
/// The editor owns the profile and preferences as separate editable trees
/// and has a readable embedded library for the duration of migration.
#[no_mangle]
pub unsafe extern "C" fn migrate_templates() {
    if !editor_available() {
        return;
    }
    unsafe {
        migrate_profile(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(app().prefs.get()),
            PlanEdit::from_raw(app().templates.get()),
        )
    };
}

fn blank_drawing(library: PlanRef<'_>, metric: bool) -> PlanRef<'_> {
    library
        .field(c"templates")
        .find_id(blank_id(metric))
        .field(c"plan")
}

/// # Safety
/// The active library must be readable until the last use of the returned drawing.
unsafe fn blank(metric: bool) -> *mut Json {
    blank_drawing(unsafe { PlanRef::from_raw(scene_library().data) }, metric)
        .as_ptr()
        .cast_mut()
}

fn template_drawing(
    library: PlanRef<'_>,
    source: PlanRef<'_>,
    defaults_only: bool,
) -> Option<json::Owned> {
    if source.kind() != OBJECT {
        return None;
    }
    let mut plan = if defaults_only {
        blank_drawing(library, uses_metric(source))
    } else {
        source
    }
    .duplicate()?;
    let mut edit = plan.edit();
    edit.unset(c"ifcProjectId");
    prepare_copied_ids(edit.reborrow(), PlanRef::empty());
    edit.unset(c"templateInfo");
    edit.set_text(c"units", template_units(source));
    if !defaults_only {
        return Some(plan);
    }
    for key in [
        c"settings",
        c"wallTypes",
        c"layerSets",
        c"activeLayerSet",
        c"layers3d",
    ] {
        let value = source.field(key);
        if value.kind() != ARRAY || value.count() != 0 {
            edit.copy_value(key, value);
        }
    }
    let layers = edit.view().field(c"layerSets");
    if layers
        .find_id(edit.view().text(c"activeLayerSet"))
        .is_null()
    {
        let first = layers.at(0).id().to_owned();
        edit.set_text(c"activeLayerSet", &first);
    }
    let levels = source.field(c"levels");
    let first = levels
        .children()
        .find(|item| item.is(c"kind", c"floor"))
        .unwrap_or_else(|| levels.at(0));
    let settings = edit.view().settings();
    let height = first.number(c"height", settings.number(c"ceilingHeight", 96.));
    let thickness = first.number(c"floorThickness", settings.number(c"floorThickness", 12.));
    let mut level = edit.field(c"levels").into_at(0);
    if !first.text(c"name").is_empty() {
        level.set_text(c"name", first.text(c"name"));
    }
    level.set_number(c"height", height);
    level.set_number(c"floorThickness", thickness);
    let mut keep = json::Owned::empty_object();
    for material in source.field(c"materials").children() {
        if let Some(key) = material.key().filter(|key| !key.to_bytes().contains(&b':')) {
            keep.edit().copy_value(key, material);
        }
    }
    edit.replace(c"materials", keep);
    Some(plan)
}

/// # Safety
/// The source and active library must remain readable until the copy is
/// complete. The caller takes sole ownership of the returned drawing.
#[no_mangle]
pub unsafe extern "C" fn template_copy(source: *mut Json, defaults_only: bool) -> *mut Json {
    let library = if defaults_only {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    template_drawing(library, unsafe { PlanRef::from_raw(source) }, defaults_only)
        .map_or(null_mut(), json::Owned::into_raw)
}

fn named_entry<'a>(list: PlanRef<'a>, name: &CStr) -> PlanRef<'a> {
    if name.is_empty() {
        return PlanRef::empty();
    }
    let mut wanted = [0u16; 1024];
    let mut candidate = [0u16; 1024];
    write_wide(&mut wanted, name);
    for row in list.children() {
        let item = row.text(c"name");
        if wanted[0] == 0 {
            if item.to_bytes().eq_ignore_ascii_case(name.to_bytes()) {
                return row;
            }
        } else {
            write_wide(&mut candidate, item);
            // SAFETY: both local arrays have terminators and Windows
            // reads them only during the case-insensitive comparison.
            if candidate[0] != 0
                && unsafe {
                    CompareStringOrdinal(candidate.as_mut_ptr(), -1, wanted.as_mut_ptr(), -1, 1)
                } == 2
            {
                return row;
            }
        }
    }
    PlanRef::empty()
}

/// # Safety
/// Lend the list and terminated name. The returned child borrows the list.
unsafe fn same_name(list: *mut Json, name: *mut i8) -> *mut Json {
    if name.is_null() {
        return null_mut();
    }
    unsafe { named_entry(PlanRef::from_raw(list), CStr::from_ptr(name)) }
        .as_ptr()
        .cast_mut()
}

#[derive(Copy, Clone)]
struct ImportChoices {
    by_name: bool,
    settings: bool,
    walls: bool,
    layers: bool,
}

impl ImportChoices {
    const DEFAULTS: Self = Self {
        by_name: false,
        settings: true,
        walls: true,
        layers: false,
    };
}
type WallNames = std::collections::HashMap<std::ffi::CString, std::ffi::CString>;

fn merge_entries(
    mut dest: PlanEdit<'_>,
    source: PlanRef<'_>,
    layers: bool,
    by_name: bool,
    names: &mut WallNames,
) {
    if dest.view().kind() != ARRAY || source.kind() != ARRAY {
        return;
    }
    for src in source.children() {
        let key = src.id();
        if key.is_empty() {
            continue;
        }
        let list = dest.view();
        let entry = if by_name {
            named_entry(list, src.text(c"name"))
        } else {
            list.find_id(key)
        };
        let slot = list.child_index(entry.as_ptr().cast_mut());
        if layers {
            if let Some(index) = slot {
                dest.at(index).copy_field(src, c"overrides");
                continue;
            }
        }
        let Some(mut next) = src.duplicate() else {
            continue;
        };
        if slot.is_some() {
            next.edit().set_text(c"id", entry.id());
        } else if !list.find_id(key).is_null() {
            let prefix = if layers { "layer-set" } else { "wall-type" };
            // There are at most count occupied names, so the next count+1
            // candidates include a free one even if IDs contain gaps.
            let start = i64::from(list.count()) + 1;
            if let Some(id) = (start..start * 2)
                .map(|i| std::ffi::CString::new(format!("{prefix}-{i}")).unwrap())
                .find(|id| list.find_id(id).is_null())
            {
                next.edit().set_text(c"id", &id);
            }
        }
        if by_name && !layers {
            names.insert(key.to_owned(), next.view().id().to_owned());
        }
        if let Some(index) = slot {
            dest.exchange(index, next);
        } else {
            dest.append_owned(next);
        }
    }
}

fn take_settings(mut plan: PlanEdit<'_>, source: PlanRef<'_>, choices: ImportChoices) {
    if plan.view().is_null() || source.is_null() {
        return;
    }
    let mut names = WallNames::new();
    if choices.walls {
        merge_entries(
            plan.ensure_array(c"wallTypes"),
            source.field(c"wallTypes"),
            false,
            choices.by_name,
            &mut names,
        );
    }
    if choices.layers {
        merge_entries(
            plan.ensure_array(c"layerSets"),
            source.field(c"layerSets"),
            true,
            choices.by_name,
            &mut names,
        );
    }
    if !choices.settings {
        return;
    }
    let different_units = choices.by_name && uses_metric(plan.view()) != uses_metric(source);
    plan.ensure_object(c"settings");
    let Some(mut incoming) = source.settings().duplicate() else {
        return;
    };
    if different_units {
        incoming.edit().unset(c"unitDisplay");
    }
    for path in [
        c"exteriorWallType",
        c"interiorWallType",
        c"ponyDefaults.lowerTypeId",
    ] {
        let old = incoming.view().property(path).as_text();
        if old.is_empty() {
            continue;
        }
        let replacement = if let Some(mapped) = names.get(old).filter(|id| !id.is_empty()) {
            Some(json::Owned::text(mapped))
        } else if !choices.walls {
            let types = plan.view().field(c"wallTypes");
            let original = source.field(c"wallTypes").find_id(old);
            let found = if original.is_null() {
                types.find_id(old)
            } else {
                named_entry(types, original.text(c"name"))
            };
            if found.is_null() {
                plan.view().settings().property(path).duplicate()
            } else {
                Some(json::Owned::text(found.id()))
            }
        } else {
            continue;
        };
        incoming.edit().replace_property(path, replacement);
    }
    plan.field(c"settings").merge(incoming);
}

fn merge_fits(current: PlanRef<'_>, incoming: PlanRef<'_>, limit: i32) -> bool {
    if incoming.count() == 0 {
        return true;
    }
    if !current.is_null() && current.kind() != ARRAY {
        return false;
    }
    if current.count() > limit || incoming.count() > limit {
        return false;
    }
    if current.count() + incoming.count() <= limit {
        return true;
    }
    let mut extra = json::Owned::empty_array();
    for item in incoming.children() {
        let name = item.text(c"name");
        if item.id().is_empty()
            || !named_entry(current, name).is_null()
            || !named_entry(extra.view(), name).is_null()
        {
            continue;
        }
        if current.count() + extra.view().count() == limit {
            return false;
        }
        extra.edit().append_object().set_text(c"name", name);
    }
    true
}

fn import_profile(plan: PlanEdit<'_>, source: PlanRef<'_>, choices: ImportChoices) -> bool {
    if plan.view().is_null() || source.is_null() {
        return false;
    }
    for (use_list, key, limit) in [
        (choices.walls, c"wallTypes", MAX_WALL_TYPES),
        (choices.layers, c"layerSets", MAX_LAYER_SETS),
    ] {
        if use_list && !merge_fits(plan.view().field(key), source.field(key), limit) {
            return false;
        }
    }
    take_settings(plan, source, choices);
    true
}

/// # Safety
/// Lend an editable drawing and an independent readable settings source.
/// Null and identical roots are rejected.
#[no_mangle]
pub unsafe extern "C" fn import_settings(
    p: *mut Json,
    src: *mut Json,
    config: bool,
    walls: bool,
    layers: bool,
) -> bool {
    if p == src {
        return false;
    }
    let choices = ImportChoices {
        by_name: true,
        settings: config,
        walls,
        layers,
    };
    unsafe { import_profile(PlanEdit::from_raw(p), PlanRef::from_raw(src), choices) }
}

fn apply_profile(mut plan: PlanEdit<'_>, defaults: PlanRef<'_>) {
    if plan.view().is_null() || defaults.is_null() {
        return;
    }
    take_settings(plan.reborrow(), defaults, ImportChoices::DEFAULTS);
    if plan.view().field(c"walls").count() != 0 {
        return;
    }
    let settings = plan.view().settings();
    let height = settings.num(c"ceilingHeight");
    let thickness = settings.num(c"floorThickness");
    let mut levels = plan.field(c"levels");
    for i in 0..levels.view().count() {
        let mut level = levels.at(i);
        if height > 0. {
            level.set_number(c"height", height);
        }
        if thickness > 0. {
            level.set_number(c"floorThickness", thickness);
        }
    }
    stack_levels(&mut levels);
}

/// # Safety
/// Roots must be null or live. A distinct defaults tree must be disjoint
/// from the exclusively editable plan.
#[no_mangle]
pub unsafe extern "C" fn apply_defaults(p: *mut Json, defaults: *mut Json) {
    if p != defaults {
        unsafe { apply_profile(PlanEdit::from_raw(p), PlanRef::from_raw(defaults)) };
    }
}

fn restore_settings(
    mut plan: PlanEdit<'_>,
    library: PlanRef<'_>,
    profile: PlanRef<'_>,
    mine: bool,
) -> bool {
    let stock = blank_drawing(library, uses_metric(plan.view()));
    let saved = profile.field(template_units(plan.view()));
    if plan.view().is_null() || stock.is_null() || mine && !saved.has(c"settings") {
        return false;
    }
    plan.ensure_object(c"settings").merge_from(stock.settings());
    if mine {
        take_settings(plan, saved, ImportChoices::DEFAULTS);
    }
    true
}

/// # Safety
/// On the UI thread, the editable plan must be disjoint from the live
/// template profile and embedded library.
#[no_mangle]
pub unsafe extern "C" fn reset_plan_settings(p: *mut Json, mine: bool) -> bool {
    if !editor_available() {
        return false;
    }
    unsafe {
        restore_settings(
            PlanEdit::from_raw(p),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().templates.get()),
            mine,
        )
    }
}

/// Until the first accepted edit the editor still owns its original tree.
/// Afterwards the transaction holds that tree, including an originally
/// absent library. Subsequent edits replace only the preview.
enum TemplateTransaction {
    Unchanged,
    Preview(Option<json::Owned>),
}
thread_local! {
    static TRANSACTION:std::cell::RefCell<Option<TemplateTransaction>>=const{std::cell::RefCell::new(None)};
}

pub(crate) fn template_preferences_active() -> bool {
    TRANSACTION.with_borrow(Option::is_some)
}

#[no_mangle]
pub extern "C" fn template_preferences_begin() {
    if editor_available() {
        TRANSACTION.with_borrow_mut(|current| {
            current.get_or_insert(TemplateTransaction::Unchanged);
        });
    }
}

/// # Safety
/// On the editor thread the templates field owns its current tree.
/// All reads from the previous library must finish before replacement.
unsafe fn store_templates(next: json::Owned) -> bool {
    let preview = template_preferences_active();
    let stored = if preview {
        save_json(&[], next.view(), ProfileFile::Templates.limit())
    } else {
        ProfileFile::Templates.save(next.view())
    };
    if !stored {
        return false;
    }
    let old = unsafe { json::Owned::take_root(app().templates.replace(next.into_raw())) };
    if preview {
        TRANSACTION.with_borrow_mut(|current| {
            if matches!(current, Some(TemplateTransaction::Unchanged)) {
                *current = Some(TemplateTransaction::Preview(old));
            }
        });
    }
    true
}

/// # Safety
/// On the editor thread the templates field still owns the active preview.
/// The host must not replace that field while a transaction is in progress.
#[no_mangle]
pub unsafe extern "C" fn template_preferences_end(accept: bool) -> bool {
    if !editor_available() {
        return false;
    }
    let Some(TemplateTransaction::Preview(before)) = TRANSACTION.take() else {
        return true;
    };
    if accept && ProfileFile::Templates.save(unsafe { PlanRef::from_raw(app().templates.get()) }) {
        return true;
    }
    let restored = before.map_or(null_mut(), json::Owned::into_raw);
    unsafe { drop(app().templates.replace(restored)) };
    !accept
}

fn timestamp() -> std::ffi::CString {
    let mut t = _SYSTEMTIME::default();
    // SAFETY: Windows fills this record synchronously with UTC time.
    unsafe { GetSystemTime(&raw mut t) };
    std::ffi::CString::new(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    ))
    .expect("timestamp contains only ASCII digits and punctuation")
}

/// Replace the chosen slot without changing its ID. New entries reuse
/// the first unused number, preserving the order of the other templates.
fn put_template(
    mut data: PlanEdit<'_>,
    sample: json::Owned,
    units: &CStr,
    name: &CStr,
    description: &CStr,
    replace: Option<i32>,
    created: &CStr,
) -> bool {
    if name.is_empty() || name.to_bytes().len() > 1023 || description.to_bytes().len() > 4095 {
        return false;
    }
    let mut items = data.require_array(c"items");
    let list = items.view();
    let id = if let Some(index) = replace {
        let existing = list.at(index);
        if existing.is_null() {
            return false;
        }
        existing.id().to_owned()
    } else {
        if list.count() >= 32 {
            return false;
        }
        let Some(id) = (1..=32)
            .map(|i| std::ffi::CString::new(format!("user:{i}")).unwrap())
            .find(|id| list.find_id(id).is_null())
        else {
            return false;
        };
        id
    };
    let mut entry = json::Owned::empty_object();
    let mut row = entry.edit();
    row.set_text(c"created", created);
    row.set_text(c"id", &id);
    row.set_text(c"units", units);
    row.set_text(c"name", name);
    row.set_text(c"description", description);
    row.replace(c"plan", sample);
    if let Some(index) = replace {
        items.exchange(index, entry).is_some()
    } else {
        items.append_owned(entry)
    }
}

/// # Safety
/// The editor owns the current template library. The input plan and
/// terminated strings must be live until their contents have been copied.
/// A replacement is an identity only, never a pointer to follow.
unsafe fn store_entry(
    p: *mut Json,
    name: *mut i8,
    description: *mut i8,
    defaults_only: bool,
    replace: *mut Json,
) -> bool {
    if !editor_available() || p.is_null() || name.is_null() || description.is_null() {
        return false;
    }
    let profile = unsafe { PlanRef::from_raw(app().templates.get()) };
    let items = profile.field(c"items");
    let index = if replace.is_null() {
        None
    } else {
        let Some(index) = items.child_index(replace) else {
            return false;
        };
        Some(index)
    };
    let (name, description) = unsafe { (CStr::from_ptr(name), CStr::from_ptr(description)) };
    if name.is_empty()
        || name.to_bytes().len() > 1023
        || description.to_bytes().len() > 4095
        || index.is_none() && items.count() >= 32
    {
        return false;
    }
    let source = unsafe { PlanRef::from_raw(p) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(sample) = template_drawing(library, source, defaults_only) else {
        return false;
    };
    let Some(mut data) = profile.duplicate() else {
        return false;
    };
    let units = template_units(source);
    if !put_template(
        data.edit(),
        sample,
        units,
        name,
        description,
        index,
        &timestamp(),
    ) {
        return false;
    }
    unsafe { store_templates(data) }
}

/// # Safety
/// Supply a readable plan and terminated labels. The editor exclusively
/// owns the template library and replaces it on success.
#[no_mangle]
pub unsafe extern "C" fn template_insert(
    p: *mut Json,
    name: *mut i8,
    description: *mut i8,
    defaults_only: bool,
) -> bool {
    unsafe { store_entry(p, name, description, defaults_only, null_mut()) }
}

fn open_template(entry: PlanRef<'_>, profile: PlanRef<'_>, use_mine: bool) -> Option<json::Owned> {
    let mut plan = template_drawing(PlanRef::empty(), entry.field(c"plan"), false)?;
    let units = entry.text(c"units");
    if matches!(units.to_bytes(), b"metric" | b"imperial") {
        plan.edit().set_text(c"units", units);
    }
    if use_mine {
        let saved = profile.field(template_units(plan.view()));
        apply_profile(plan.edit(), saved);
    }
    Some(plan)
}

/// # Safety
/// Lend the template and, if requested, a live editor profile. The returned
/// independent drawing transfers to the caller.
#[no_mangle]
pub unsafe extern "C" fn plan_from_template(t: *mut Json, use_mine: bool) -> *mut Json {
    let profile = if use_mine {
        unsafe { PlanRef::from_raw(app().templates.get()) }
    } else {
        PlanRef::empty()
    };
    open_template(unsafe { PlanRef::from_raw(t) }, profile, use_mine)
        .map_or(null_mut(), json::Owned::into_raw)
}

#[no_mangle]
pub unsafe extern "C" fn sample_plan() -> *mut Json {
    let p: *mut Json = template_copy(blank(false), false);
    if p.is_null() {
        return null_mut::<Json>();
    }
    let l: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), 0);
    let s: *mut Json = settings(p);
    const lines: &[[f64; 4]; 10] = &[
        [0.0f64, 0.0f64, 44.0f64, 0.0f64],
        [44.0f64, 0.0f64, 44.0f64, 32.0f64],
        [44.0f64, 32.0f64, 0.0f64, 32.0f64],
        [0.0f64, 32.0f64, 0.0f64, 0.0f64],
        [24.0f64, 0.0f64, 24.0f64, 32.0f64],
        [24.0f64, 14.0f64, 44.0f64, 14.0f64],
        [24.0f64, 19.0f64, 44.0f64, 19.0f64],
        [34.0f64, 19.0f64, 34.0f64, 32.0f64],
        [34.0f64, 0.0f64, 34.0f64, 14.0f64],
        [0.0f64, 18.0f64, 12.0f64, 18.0f64],
    ];
    let mut walls: [*mut Json; 10] = [null_mut::<Json>(); 10];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[f64; 4]; 10]>() / size_of::<[f64; 4]>()) as i32)) {
            {
                let [x1, y1, x2, y2] = lines[i as usize];
                let w: *mut Json = {
                    let value = wall_add(
                        p,
                        id(l),
                        v(x1 * 12.0, y1 * 12.0),
                        v(x2 * 12.0, y2 * 12.0),
                        num(
                            s,
                            if i < 4 {
                                c"exteriorWallThickness".as_ptr().cast_mut()
                            } else {
                                c"interiorWallThickness".as_ptr().cast_mut()
                            },
                        ),
                        c"wall".as_ptr().cast_mut(),
                    );
                    walls[i as usize] = value;
                    value
                };
                if w.is_null() {
                    drop(p);
                    return null_mut::<Json>();
                }
                setstr(
                    w,
                    c"typeId".as_ptr().cast_mut(),
                    text(
                        s,
                        if i < 4 {
                            c"exteriorWallType".as_ptr().cast_mut()
                        } else {
                            c"interiorWallType".as_ptr().cast_mut()
                        },
                    ),
                );
                setstr(
                    w,
                    c"typeAuto".as_ptr().cast_mut(),
                    c"position".as_ptr().cast_mut(),
                );
                if i < 4 {
                    setstr(
                        w,
                        c"extSide".as_ptr().cast_mut(),
                        c"right".as_ptr().cast_mut(),
                    );
                    setbool(w, c"reverseLayers".as_ptr().cast_mut(), true);
                }
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct TemplatesRecord387 {
        pub wall: i32,
        pub offset: f64,
        pub width: f64,
        pub window: bool,
        pub reverse: bool,
        pub hinge: bool,
    }
    const cuts: &[TemplatesRecord387; 17] = &[
        TemplatesRecord387 {
            wall: 2,
            offset: 28.0f64,
            width: 36.0f64,
            window: false,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 2,
            offset: 38.0f64,
            width: 60.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 2,
            offset: 15.0f64,
            width: 36.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 2,
            offset: 5.0f64,
            width: 36.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 0,
            offset: 6.0f64,
            width: 48.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 0,
            offset: 17.0f64,
            width: 72.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 0,
            offset: 29.0f64,
            width: 36.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 0,
            offset: 39.0f64,
            width: 36.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 1,
            offset: 7.0f64,
            width: 36.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 1,
            offset: 26.0f64,
            width: 36.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 3,
            offset: 23.0f64,
            width: 48.0f64,
            window: true,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 4,
            offset: 16.5f64,
            width: 32.0f64,
            window: false,
            reverse: true,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 5,
            offset: 5.0f64,
            width: 30.0f64,
            window: false,
            reverse: false,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 5,
            offset: 15.0f64,
            width: 30.0f64,
            window: false,
            reverse: false,
            hinge: true,
        },
        TemplatesRecord387 {
            wall: 6,
            offset: 5.0f64,
            width: 30.0f64,
            window: false,
            reverse: true,
            hinge: false,
        },
        TemplatesRecord387 {
            wall: 6,
            offset: 15.0f64,
            width: 30.0f64,
            window: false,
            reverse: true,
            hinge: true,
        },
        TemplatesRecord387 {
            wall: 9,
            offset: 8.0f64,
            width: 32.0f64,
            window: false,
            reverse: false,
            hinge: false,
        },
    ];
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[TemplatesRecord387; 17]>() / size_of::<TemplatesRecord387>()) as i32))
        {
            {
                let o: *mut Json = create(p, c"openings".as_ptr().cast_mut(), null_mut::<i8>());
                let window: bool = cuts[i as usize].window;
                setstr(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    if (window as i32) != 0 {
                        c"window".as_ptr().cast_mut()
                    } else {
                        c"door".as_ptr().cast_mut()
                    },
                );
                setstr(
                    o,
                    c"style".as_ptr().cast_mut(),
                    if (window as i32) != 0 {
                        c"double-hung".as_ptr().cast_mut()
                    } else {
                        c"hinged".as_ptr().cast_mut()
                    },
                );
                setnum(o, c"width".as_ptr().cast_mut(), cuts[i as usize].width);
                setnum(
                    o,
                    c"height".as_ptr().cast_mut(),
                    (if (window as i32) != 0 {
                        (if i == 4 { 38 } else { 48 })
                    } else {
                        80
                    }) as f64,
                );
                setnum(
                    o,
                    c"sill".as_ptr().cast_mut(),
                    (if (window as i32) != 0 {
                        (if i == 4 { 42 } else { 32 })
                    } else {
                        0
                    }) as f64,
                );
                if cuts[i as usize].reverse {
                    setbool(o, c"swingRight".as_ptr().cast_mut(), true);
                }
                if cuts[i as usize].hinge {
                    setbool(o, c"hingeAtB".as_ptr().cast_mut(), true);
                }
                if !position_saved_opening(
                    PlanEdit::from_raw(p),
                    walls[cuts[i as usize].wall as usize],
                    o,
                    cuts[i as usize].offset * 12.0f64,
                ) {
                    drop(p);
                    return null_mut::<Json>();
                }
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct TemplatesRecord425 {
        pub x: f64,
        pub y: f64,
        pub name: *mut i8,
        pub type_: *mut i8,
    }
    const ROOMS: [TemplatesRecord425; 6] = [
        TemplatesRecord425 {
            x: 12.0f64,
            y: 8.0f64,
            name: c"Great Room".as_ptr().cast_mut(),
            type_: c"living".as_ptr().cast_mut(),
        },
        TemplatesRecord425 {
            x: 29.0f64,
            y: 7.0f64,
            name: c"Bedroom 2".as_ptr().cast_mut(),
            type_: c"bedroom".as_ptr().cast_mut(),
        },
        TemplatesRecord425 {
            x: 39.0f64,
            y: 7.0f64,
            name: c"Bath".as_ptr().cast_mut(),
            type_: c"bath".as_ptr().cast_mut(),
        },
        TemplatesRecord425 {
            x: 34.0f64,
            y: 16.5f64,
            name: c"Hall".as_ptr().cast_mut(),
            type_: c"hall".as_ptr().cast_mut(),
        },
        TemplatesRecord425 {
            x: 29.0f64,
            y: 25.0f64,
            name: c"Bedroom 3".as_ptr().cast_mut(),
            type_: c"bedroom".as_ptr().cast_mut(),
        },
        TemplatesRecord425 {
            x: 39.0f64,
            y: 25.0f64,
            name: c"Primary Bedroom".as_ptr().cast_mut(),
            type_: c"bedroom".as_ptr().cast_mut(),
        },
    ];
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[TemplatesRecord425; 6]>() / size_of::<TemplatesRecord425>()) as i32))
        {
            {
                let tag: *mut Json = create(p, c"roomTags".as_ptr().cast_mut(), id(l));
                setpt(
                    tag,
                    c"at".as_ptr().cast_mut(),
                    v(ROOMS[i as usize].x * 12.0f64, ROOMS[i as usize].y * 12.0f64),
                );
                setstr(tag, c"name".as_ptr().cast_mut(), ROOMS[i as usize].name);
                setstr(tag, c"type".as_ptr().cast_mut(), ROOMS[i as usize].type_);
            }
            i += 1;
        }
    }
    return p;
}

/// # Safety
/// The editor owns readable template and preference trees. The caller
/// assumes ownership of the resulting new drawing.
#[no_mangle]
pub unsafe extern "C" fn default_plan() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    let (library, profile, prefs) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().templates.get()),
            PlanRef::from_raw(app().prefs.get()),
        )
    };
    let chosen = chosen_template(library, profile, prefs, wants_metric(prefs));
    open_template(
        chosen,
        profile,
        prefs.field(c"templates").option(c"useMyDefaults", true),
    )
    .map_or(null_mut(), json::Owned::into_raw)
}

fn write_defaults(mut target: PlanEdit<'_>, source: PlanRef<'_>, saved: &CStr) {
    let key = template_units(source);
    let mut value = json::Owned::empty_object();
    let mut defaults = value.edit();
    defaults.copy_field(source, c"settings");
    defaults.set_text(c"units", key);
    if source.field(c"wallTypes").count() != 0 {
        defaults.copy_field(source, c"wallTypes");
    }
    defaults.set_text(c"saved", saved);
    target.replace(key, value);
}

/// # Safety
/// Lend a live drawing on the editor thread. The current template
/// library must be exclusively available for replacement.
#[no_mangle]
pub unsafe extern "C" fn save_defaults(p: *mut Json) -> bool {
    if !editor_available() || p.is_null() {
        return false;
    }
    let Some(mut next) = (unsafe { PlanRef::from_raw(app().templates.get()) }).duplicate() else {
        return false;
    };
    write_defaults(next.edit(), unsafe { PlanRef::from_raw(p) }, &timestamp());
    unsafe { store_templates(next) }
}

unsafe fn template_error() {
    notice(wide_ptr!("Could not save the template library. Check the folder permissions and the limits of 32 custom templates and 32 MB total."));
}

unsafe fn default_choice(t: *mut Json) {
    setstr(
        app().prefs.get(),
        default_key(metric_plan(get(t, c"plan".as_ptr().cast_mut()))),
        id(t),
    );
    if !preferences_save() {
        notice(wide_ptr!("The default template changed for this session only. Windows could not save the preference."));
    }
}

unsafe fn base_name(path: *mut u16, out: *mut i8) {
    let mut base: *mut u16 = path;
    {
        let mut c: *mut u16 = path;
        while (*c) != 0 {
            if (*c as i32) == (47u16 as i32) || (*c as i32) == (92u16 as i32) {
                base = c.offset(1isize);
            }
            c = c.add(1);
        }
    }
    let dot: *mut u16 = wcsrchr(base, 46u16);
    let n: i32 = (if !dot.is_null() && dot != base {
        (dot.offset_from(base) as usize)
    } else {
        wcslen(base)
    }) as i32;
    let end: i32 = if n != 0 {
        WideCharToMultiByte(
            65001u32,
            128u32,
            base,
            n,
            out,
            1023,
            null_mut::<i8>(),
            null_mut::<i32>(),
        )
    } else {
        0
    };
    (*out.offset(end as isize)) = 0 as i8;
}

unsafe fn simplify_name(out: *mut i8, mut in_: *mut i8) {
    let mut space: bool = false;
    let mut n: usize = 0usize;
    'cycle1: while ((*in_ as i32) != 0 && n < 1022usize) {
        {
            if isspace((*in_ as u8) as i32) != 0 {
                space = n > 0usize;
                {
                    in_ = in_.add(1);
                    continue 'cycle1;
                }
            }
            if space {
                (*out.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize)) = 32 as i8;
            }
            space = false;
            (*out.offset({
                let old = n;
                n += 1;
                old
            } as isize)) = *in_;
        }
        in_ = in_.add(1);
    }
    if (((*in_ as u8) as i32) & 192) == 128 {
        while n != 0 && (((*out.offset((n - 1usize) as isize) as u8) as i32) & 192) == 128 {
            n -= 1;
        }
        if n != 0 {
            n -= 1;
        }
    }
    while n != 0 && (*out.offset((n - 1usize) as isize) as i32) == 32 {
        n -= 1;
    }
    (*out.offset(n as isize)) = 0 as i8;
}

unsafe fn edit_template(owner: *mut c_void, t: *mut Json, open_new: *mut bool) -> *mut Json {
    let items: *mut Json = get(app().templates.get(), c"items".as_ptr().cast_mut());
    let draft: *mut Json = node(OBJECT);
    let mut initial: [i8; 1024] = [0; 1024];
    base_name(
        app().path.as_ptr().cast::<u16>(),
        &raw mut initial as *mut i8,
    );
    setstr(
        draft,
        c"name".as_ptr().cast_mut(),
        if !t.is_null() {
            text(t, c"name".as_ptr().cast_mut())
        } else {
            (if (*(&raw mut initial as *mut i8) as i32) != 0 {
                (&raw mut initial as *mut i8)
            } else {
                c"My Template".as_ptr().cast_mut()
            })
        },
    );
    setstr(
        draft,
        c"description".as_ptr().cast_mut(),
        text(t, c"description".as_ptr().cast_mut()),
    );
    let mut f: [Setting; 5] = [
        Setting {
            page: wide_ptr!("Template"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Template"),
            path: c"description".as_ptr().cast_mut(),
            label: wide_ptr!("Description"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Template"),
            path: c"keep".as_ptr().cast_mut(),
            label: wide_ptr!("Include the drawing"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Template"),
            path: c"default".as_ptr().cast_mut(),
            label: if (metric_plan(plan()) as i32) != 0 {
                wide_ptr!("Default for metric plans")
            } else {
                wide_ptr!("Default for U.S. plans")
            },
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Template"),
            path: c"open".as_ptr().cast_mut(),
            label: wide_ptr!("Start a new plan after saving"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if !t.is_null() {
            wide_ptr!("Edit Template")
        } else {
            wide_ptr!("Save as Plan Template")
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (if !t.is_null() {
            2
        } else {
            ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32)
        }),
        owner: owner,
        ..Default::default()
    };
    let mut result: *mut Json = null_mut::<Json>();
    if inspect_settings(&raw mut ui) {
        let mut name: [i8; 1024] = [0; 1024];
        simplify_name(
            &raw mut name as *mut i8,
            text(draft, c"name".as_ptr().cast_mut()),
        );
        let prior: *mut Json = same_name(items, &raw mut name as *mut i8);
        if (*(&raw mut name as *mut i8)) == 0 {
            notice(wide_ptr!("Enter a name for this template."));
        } else if !t.is_null() {
            if !prior.is_null() && prior != t {
                notice(wide_ptr!("A template already uses that name."));
            } else {
                let mut data = PlanRef::from_raw(app().templates.get())
                    .duplicate()
                    .unwrap_or_else(json::Owned::empty_object);
                let entry = find_id(get(data.as_mut_ptr(), c"items".as_ptr().cast_mut()), id(t));
                setstr(entry, c"name".as_ptr().cast_mut(), name.as_mut_ptr());
                setstr(
                    entry,
                    c"description".as_ptr().cast_mut(),
                    text(draft, c"description".as_ptr().cast_mut()),
                );
                if store_templates(data) {
                    result = entry;
                } else {
                    template_error();
                }
            }
        } else if prior.is_null()
            || native_prompt(
                owner,
                wide_ptr!("Replace the existing template with this name?"),
                wide_ptr!("Save as Plan Template"),
                ((4 | 32) | 256) as u32,
            ) == 6
        {
            if store_entry(
                plan(),
                &raw mut name as *mut i8,
                text(draft, c"description".as_ptr().cast_mut()),
                !flag(draft, c"keep".as_ptr().cast_mut()),
                prior,
            ) {
                result = same_name(
                    get(app().templates.get(), c"items".as_ptr().cast_mut()),
                    &raw mut name as *mut i8,
                );
                if flag(draft, c"default".as_ptr().cast_mut()) {
                    default_choice(result);
                }
                if !open_new.is_null() {
                    (*open_new) = flag(draft, c"open".as_ptr().cast_mut());
                }
            } else {
                template_error();
            }
        }
    }
    drop(draft);
    return result;
}

unsafe fn import_options(owner: *mut c_void, p: *mut Json) {
    let pick: *mut Json = node(OBJECT);
    let mut h: [i8; 64] = [0; 64];
    let mut d: [i8; 64] = [0; 64];
    let mut f: [i8; 64] = [0; 64];
    let mut system: [i8; 72] = [0; 72];
    plan_length(
        &raw mut h as *mut i8,
        num(settings(p), c"ceilingHeight".as_ptr().cast_mut()),
        p,
    );
    plan_length(
        &raw mut d as *mut i8,
        num(
            get(settings(p), c"door".as_ptr().cast_mut()),
            c"width".as_ptr().cast_mut(),
        ),
        p,
    );
    plan_length(
        &raw mut f as *mut i8,
        num(settings(p), c"floorThickness".as_ptr().cast_mut()),
        p,
    );
    snprintf(
        &raw mut system as *mut i8,
        size_of::<[i8; 72]>(),
        c"%s%s".as_ptr().cast_mut(),
        if (metric_plan(p) as i32) != 0 {
            c"Metric".as_ptr().cast_mut()
        } else {
            c"U.S. units".as_ptr().cast_mut()
        },
        if (metric_plan(p) as i32) != (metric_plan(plan()) as i32) {
            c". The current plan keeps its units and display format."
                .as_ptr()
                .cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    let mut types: [u16; 80] = [0; 80];
    let mut sets: [u16; 80] = [0; 80];
    swprintf(
        &raw mut types as *mut u16,
        (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Wall types (%d)"),
        count(get(p, c"wallTypes".as_ptr().cast_mut())),
    );
    swprintf(
        &raw mut sets as *mut u16,
        (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Layer sets (%d)"),
        count(get(p, c"layerSets".as_ptr().cast_mut())),
    );
    let mut fields: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Import"),
            path: c"_units".as_ptr().cast_mut(),
            label: wide_ptr!("Source units"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut system as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling height"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut h as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor structure"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut f as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_door".as_ptr().cast_mut(),
            label: wide_ptr!("Door width"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut d as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"settings".as_ptr().cast_mut(),
            label: wide_ptr!("Default settings"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"walls".as_ptr().cast_mut(),
            label: &raw mut types as *mut u16,
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"layers".as_ptr().cast_mut(),
            label: &raw mut sets as *mut u16,
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_replace".as_ptr().cast_mut(),
            label: wide_ptr!("Matching names"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Replace definitions and keep links.".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Import"),
            path: c"_history".as_ptr().cast_mut(),
            label: wide_ptr!("Undo"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Layer sets stay in place after Undo.".as_ptr().cast_mut(),
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Import Settings"),
        target: pick,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32),
        owner: owner,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let config: bool = option(pick, c"settings".as_ptr().cast_mut(), true);
        let walls: bool = option(pick, c"walls".as_ptr().cast_mut(), true);
        let layers: bool = flag(pick, c"layers".as_ptr().cast_mut());
        if (config as i32) != 0 || (walls as i32) != 0 || (layers as i32) != 0 {
            if import_settings(plan(), p, config, walls, layers) {
                changed(true);
            } else {
                notice(wide_ptr!("Import would exceed 256 wall types or 999 saved views. No settings were changed."));
            }
        }
    }
    drop(pick);
}

unsafe fn confirm_save_defaults(owner: *mut c_void, p: *mut Json, import: bool) -> bool {
    let mut prompt: [u16; 512] = [0; 512];
    let mut date: [u16; 32] = [0; 32];
    let mut height: [u16; 64] = [0; 64];
    let mut depth: [u16; 64] = [0; 64];
    let mine: *mut Json = get(app().templates.get(), system_of(p));
    let mut value: [i8; 64] = [0; 64];
    plan_length(
        &raw mut value as *mut i8,
        num(settings(p), c"ceilingHeight".as_ptr().cast_mut()),
        p,
    );
    write_wide(&mut height, fixed_cstr(&value));
    plan_length(
        &raw mut value as *mut i8,
        num(settings(p), c"floorThickness".as_ptr().cast_mut()),
        p,
    );
    write_wide(&mut depth, fixed_cstr(&value));
    write_wide(&mut date, PlanRef::from_raw(mine).text(c"saved"));
    date[10] = 0u16;
    swprintf(  &raw mut prompt  as *mut u16 , (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%ls My Defaults for %ls plans%ls%ls?\n\nCeiling height %ls\nFloor structure %ls\n%d wall types, location and plan settings"),  if ! mine .is_null() { wide_ptr!("Replace") } else { (if  (import as i32) != 0  { wide_ptr!("Import") } else { wide_ptr!("Save") }) } ,  if  (metric_plan(p) as i32) != 0  { wide_ptr!("metric") } else { wide_ptr!("U.S.") } ,  if  ( *( &raw mut date  as *mut u16)  as i32) != 0  { wide_ptr!(" saved on ") } else { wide_ptr!("") } ,   &raw mut date  as *mut u16 ,   &raw mut height  as *mut u16 ,   &raw mut depth  as *mut u16 , count(get(p, c"wallTypes".as_ptr().cast_mut())));
    if native_prompt(
        owner,
        &raw mut prompt as *mut u16,
        if (import as i32) != 0 {
            wide_ptr!("Import My Defaults")
        } else {
            wide_ptr!("Save My Defaults")
        },
        (1 | 32) as u32,
    ) != 1
    {
        return false;
    }
    if save_defaults(p) {
        return true;
    }
    template_error();
    return false;
}

const IMPORT_TEMPLATE: i32 = 0;
const IMPORT_MINE: i32 = 1;
const IMPORT_SETTINGS_FILE: i32 = 2;
const IMPORT_US: i32 = 3;
const IMPORT_METRIC: i32 = 4;
unsafe fn read_template(owner: *mut c_void, mode: i32) -> *mut Json {
    let Some(path) = (unsafe { choose_file(&[], false, "house", TEMPLATE_FILTER) }) else {
        return null_mut();
    };
    let mut d: Document = zeroed::<Document>();
    let p = read_json_file(path.units()).map_or(null_mut(), json::Owned::into_raw);
    let info = get(p, c"templateInfo".as_ptr().cast_mut());
    let mut base = [0i8; 1024];
    base_name(path.as_ptr(), base.as_mut_ptr());
    if (is(
        info,
        c"units".as_ptr().cast_mut(),
        c"metric".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            info,
            c"units".as_ptr().cast_mut(),
            c"imperial".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            p,
            c"units".as_ptr().cast_mut(),
            text(info, c"units".as_ptr().cast_mut()),
        );
    }
    if !load_doc(&raw mut d, p) {
        notice(wide_ptr!("Choose a valid Open Architect plan or template."));
        return null_mut::<Json>();
    }
    let mut added: *mut Json = null_mut::<Json>();
    if (mode == IMPORT_METRIC || mode == IMPORT_US)
        && (metric_plan(p) as i32) != ((mode == IMPORT_METRIC) as i32)
    {
        native_prompt(
            owner,
            if mode == IMPORT_METRIC {
                wide_ptr!("Choose a metric template for metric plans.")
            } else {
                wide_ptr!("Choose a U.S. template for U.S. plans.")
            },
            wide_ptr!("Plan Templates"),
            (0 | 64) as u32,
        );
    } else if mode == IMPORT_SETTINGS_FILE {
        import_options(owner, p);
    } else if mode == IMPORT_MINE {
        confirm_save_defaults(owner, p, true);
    } else {
        let mut name: [i8; 1024] = [0; 1024];
        let mut candidate: [i8; 1100] = [0; 1100];
        simplify_name(
            &raw mut name as *mut i8,
            if (*text(info, c"name".as_ptr().cast_mut()) as i32) != 0 {
                text(info, c"name".as_ptr().cast_mut())
            } else {
                (&raw mut base as *mut i8)
            },
        );
        if (*(&raw mut name as *mut i8)) == 0 {
            strcpy(
                &raw mut name as *mut i8,
                c"Imported Template".as_ptr().cast_mut(),
            );
        }
        strcpy(&raw mut candidate as *mut i8, &raw mut name as *mut i8);
        let items: *mut Json = get(app().templates.get(), c"items".as_ptr().cast_mut());
        let mut twin: *mut Json = (if mode == IMPORT_TEMPLATE {
            null_mut::<Json>()
        } else {
            same_name(items, &raw mut candidate as *mut i8)
        });
        if !twin.is_null()
            && ((flag(twin, c"defaultsOnly".as_ptr().cast_mut()) as i32) != 0
                || (metric_plan(get(twin, c"plan".as_ptr().cast_mut())) as i32)
                    != (metric_plan(p) as i32))
        {
            twin = null_mut::<Json>();
        }
        if !twin.is_null()
            && native_prompt(
                owner,
                wide_ptr!("Replace the existing template of this name with the selected file?"),
                wide_ptr!("Plan Templates"),
                ((4 | 256) | 32) as u32,
            ) != 6
        {
            release_doc(&raw mut d);
            return null_mut::<Json>();
        }
        {
            let mut i: i32 = 2;
            while twin.is_null() && !same_name(items, &raw mut candidate as *mut i8).is_null() {
                {
                    let mut suffix: [i8; 24] = [0; 24];
                    snprintf(
                        &raw mut suffix as *mut i8,
                        size_of::<[i8; 24]>(),
                        c" (%d)".as_ptr().cast_mut(),
                        i,
                    );
                    let mut keep: usize = 1023usize - strlen(&raw mut suffix as *mut i8);
                    if strlen(&raw mut name as *mut i8) > keep {
                        while keep != 0 && (((name[keep as usize] as u8) as i32) & 192) == 128 {
                            keep -= 1;
                        }
                        name[keep as usize] = 0 as i8;
                    }
                    snprintf(
                        &raw mut candidate as *mut i8,
                        size_of::<[i8; 1100]>(),
                        c"%s%s".as_ptr().cast_mut(),
                        &raw mut name as *mut i8,
                        &raw mut suffix as *mut i8,
                    );
                }
                i += 1;
            }
        }
        if store_entry(
            p,
            &raw mut candidate as *mut i8,
            text(info, c"description".as_ptr().cast_mut()),
            false,
            twin,
        ) {
            added = same_name(
                get(app().templates.get(), c"items".as_ptr().cast_mut()),
                &raw mut candidate as *mut i8,
            );
        } else {
            template_error();
        }
    }
    release_doc(&raw mut d);
    return added;
}

fn template_document(
    library: PlanRef<'_>,
    entry: PlanRef<'_>,
    defaults: bool,
) -> Option<json::Owned> {
    let mut drawing = template_drawing(library, entry.field(c"plan"), defaults)?;
    let mut metadata = json::Owned::empty_object();
    let mut info = metadata.edit();
    info.set_text(c"kind", if defaults { c"defaults" } else { c"template" });
    info.set_text(c"units", template_units(drawing.view()));
    info.set_text(c"name", entry.text(c"name"));
    info.set_text(c"description", entry.text(c"description"));
    let created = entry.text(c"created");
    if created.is_empty() {
        info.set_text(c"created", &timestamp());
    } else {
        info.set_text(c"created", created);
    }
    drawing.edit().replace(c"templateInfo", metadata);
    Some(drawing)
}

/// # Safety
/// Lend a live entry and embedded library. The returned tree is detached
/// and must be released by the caller.
#[no_mangle]
pub unsafe extern "C" fn template_file(t: *mut Json, defaults: bool) -> *mut Json {
    let library = if defaults {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    template_document(library, unsafe { PlanRef::from_raw(t) }, defaults)
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// Run on the editor thread with a live entry. Build a detached export
/// before opening the common dialog, which may replace the template library.
unsafe fn export_template(t: *mut Json, defaults: bool) {
    let current = DrawingPath::current(&app());
    let (suggested, file) = {
        let entry = unsafe { PlanRef::from_raw(t) };
        let suggested = export_name(
            &current,
            entry.text(c"name"),
            c"",
            wide_content(wide_str!(".house")),
        )
        .unwrap_or_default();
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        (suggested, template_document(library, entry, defaults))
    };
    let Some(path) = (unsafe { choose_file(suggested.units(), true, "house", TEMPLATE_FILTER) })
    else {
        return;
    };
    if !path.allowed_target()
        || path.same_file_name(&current)
        || path.same_file_name(&DrawingPath::current(&app()))
    {
        unsafe { notice(wide_ptr!("Choose a separate .house file for the template.")) };
    } else if !file
        .is_some_and(|data| save_json(path.units(), data.view(), ProfileFile::Templates.limit()))
    {
        unsafe { notice(wide_ptr!("The file could not be written.")) };
    }
}

fn defaults_entry(
    library: PlanRef<'_>,
    profile: PlanRef<'_>,
    drawing: PlanRef<'_>,
    saved: bool,
    metric: bool,
) -> Option<json::Owned> {
    let mut entry = json::Owned::empty_object();
    let source = if saved {
        let mine = profile.field(if metric { c"metric" } else { c"imperial" });
        if mine.is_null() {
            return None;
        }
        let mut source = blank_drawing(library, metric).duplicate()?;
        source.edit().copy_field(mine, c"settings");
        source.edit().copy_field(mine, c"wallTypes");
        entry.edit().set_text(c"created", mine.text(c"saved"));
        entry.edit().set_text(
            c"name",
            if metric {
                c"My Defaults (Metric)"
            } else {
                c"My Defaults (U.S.)"
            },
        );
        source
    } else {
        entry.edit().set_text(c"name", c"Current Plan Defaults");
        drawing.duplicate()?
    };
    entry.edit().replace(c"plan", source);
    Some(entry)
}

/// # Safety
/// The editor is initialized on this thread and owns all three trees.
unsafe fn export_defaults(saved: bool, metric: bool) {
    let Some(mut entry) = (unsafe {
        defaults_entry(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().templates.get()),
            PlanRef::from_raw(plan()),
            saved,
            metric,
        )
    }) else {
        return;
    };
    unsafe { export_template(entry.as_mut_ptr(), true) };
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct TemplatePreview {
    pub plan: *mut Json,
    pub main: *mut Json,
    pub site: *mut Json,
    pub rooms: Faces,
    pub area: Bounds,
    pub corners: *mut [V; 4],
    pub floors: i32,
    pub living: f64,
    pub garage: f64,
}
fn floor_wall(w: PlanRef<'_>, l: PlanRef<'_>) -> bool {
    return !l.is_null()
        && w.is(c"levelId", l.id())
        && !w.flag(c"foundationAuto")
        && !w.is(c"kind", c"foundation");
}

unsafe fn plant_radius(o: *mut Json, site: *mut Json) -> f64 {
    if site.is_null()
        || !is(o, c"levelId".as_ptr().cast_mut(), id(site))
        || get(
            get(
                get(scene_library().data, c"items".as_ptr().cast_mut()),
                text(o, c"catalogId".as_ptr().cast_mut()),
            ),
            c"plant".as_ptr().cast_mut(),
        )
        .is_null()
    {
        return 0.0f64;
    }
    return fmax(
        num(o, c"width".as_ptr().cast_mut()),
        num(o, c"depth".as_ptr().cast_mut()),
    ) / 2.0f64;
}

const SITE_GROUPS: [*mut i8; 4] = [
    c"terrain".as_ptr().cast_mut(),
    c"paved".as_ptr().cast_mut(),
    c"propertyLines".as_ptr().cast_mut(),
    c"fences".as_ptr().cast_mut(),
];
unsafe fn preview_path(p: *mut Json, group: i32, i: i32) -> *mut Json {
    if group == 0 {
        return copy(get(
            get(p, c"terrain".as_ptr().cast_mut()),
            c"perimeter".as_ptr().cast_mut(),
        ));
    }
    let obj: *mut Json = at(get(p, SITE_GROUPS[group as usize]), i);
    return if group == 1 {
        site_polygon(obj)
    } else {
        site_path(obj, flag(obj, c"closed".as_ptr().cast_mut()))
    };
}

unsafe fn preview_template(v0: *mut TemplatePreview, p: *mut Json) {
    free_faces(&raw mut (*v0).rooms);
    free((*v0).corners as *mut c_void);
    (*v0) = TemplatePreview {
        plan: p,
        ..Default::default()
    };
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if (*v0).site.is_null()
                    || ((is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) as i32)
                        != 0
                        && !is(
                            (*v0).site,
                            c"kind".as_ptr().cast_mut(),
                            c"floor".as_ptr().cast_mut(),
                        ))
                {
                    (*v0).site = l;
                }
                let mut found: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(walls) {
                        if floor_wall(PlanRef::from_raw(at(walls, j)), PlanRef::from_raw(l)) {
                            found = true;
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
                if !found {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*v0).floors += 1;
                let mut f: Faces = detect(p, id(l));
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < f.n {
                        {
                            let tag: *mut Json = (*f.room.offset(k as isize)).tag;
                            let kind: *mut i8 = room_kind(scene_library(), p, tag);
                            if strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0 {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            if room_living(p, &raw mut f, k, l) {
                                (*v0).living += (*f.room.offset(k as isize)).standard_area;
                            } else if strcmp(kind, c"garage".as_ptr().cast_mut()) == 0 {
                                (*v0).garage += (*f.room.offset(k as isize)).standard_area;
                            }
                        }
                        k += 1;
                    }
                }
                if (*v0).main.is_null()
                    || ((is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) as i32)
                        != 0
                        && !is(
                            (*v0).main,
                            c"kind".as_ptr().cast_mut(),
                            c"floor".as_ptr().cast_mut(),
                        ))
                {
                    free_faces(&raw mut (*v0).rooms);
                    (*v0).rooms = f;
                    (*v0).main = l;
                } else {
                    free_faces(&raw mut f);
                }
            }
            i += 1;
        }
    }
    if count(walls) != 0 {
        (*v0).corners = (resize(
            null_mut::<c_void>(),
            ((count(walls) as usize) * size_of::<[V; 4]>()),
        ) as *mut [V; 4]);
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !floor_wall(PlanRef::from_raw(w), PlanRef::from_raw((*v0).main)) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let q: *mut V = (*v0).corners.offset(i as isize) as *mut V;
                outline(walls, w, q);
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        include(&raw mut (*v0).area, *q.offset(k as isize));
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let n: i32 = if k != 0 {
                    count(get(p, SITE_GROUPS[k as usize]))
                } else {
                    1
                };
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let path: *mut Json = preview_path(p, k, i);
                            {
                                let mut j: i32 = 0;
                                while j < count(path) {
                                    include(&raw mut (*v0).area, xy(at(path, j)));
                                    j += 1;
                                }
                            }
                            drop(path);
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let radius: f64 = plant_radius(o, (*v0).site);
                if radius > 0.0f64 {
                    include(&raw mut (*v0).area, sub(xy(o), v(radius, radius)));
                    include(&raw mut (*v0).area, add(xy(o), v(radius, radius)));
                }
            }
            i += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Thumbnail {
    pub dc: *mut c_void,
    pub origin: V,
    pub center: V,
    pub zoom: f64,
}
fn thumb_pixel(t: Thumbnail, p: V) -> tagPOINT {
    let q: V = add(t.center, mul(sub(p, t.origin), t.zoom));
    return tagPOINT {
        x: round(clamp(q.x, -100000i32 as f64, 100000.0f64)) as i32,
        y: round(clamp(q.y, -100000i32 as f64, 100000.0f64)) as i32,
    };
}

unsafe fn thumb_shape(
    t: Thumbnail,
    points: *mut V,
    path: *mut Json,
    n: i32,
    color: u32,
    line: bool,
    closed: bool,
) {
    if n < 2 {
        return;
    }
    let mut local: [tagPOINT; 8] = [tagPOINT::default(); 8];
    let q: *mut tagPOINT = ((if n <= 7 {
        ((&raw mut local as *mut tagPOINT) as *mut c_void)
    } else {
        resize(
            null_mut::<c_void>(),
            (((n as usize) + 1usize) * size_of::<tagPOINT>()),
        )
    }) as *mut tagPOINT);
    {
        let mut i: i32 = 0;
        while i < n {
            (*q.offset(i as isize)) = thumb_pixel(
                t,
                if !points.is_null() {
                    (*points.offset(i as isize))
                } else {
                    xy(at(path, i))
                },
            );
            i += 1;
        }
    }
    SetDCPenColor(t.dc, color);
    SetDCBrushColor(t.dc, color);
    if line {
        (*q.offset(n as isize)) = *q.offset(0isize);
        Polyline(t.dc, q, n + (closed as i32));
    } else {
        Polygon(t.dc, q, n);
    }
    if q != (&raw mut local as *mut tagPOINT) {
        free(q as *mut c_void);
    }
}

unsafe fn paint_template(dc: *mut c_void, mut r: tagRECT, v0: *mut TemplatePreview) {
    let saved: i32 = SaveDC(dc);
    let width: i32 = r.right - r.left;
    let height: i32 = r.bottom - r.top;
    if saved == 0 {
        return;
    }
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SelectObject(dc, GetStockObject(18));
    SelectObject(dc, GetStockObject(19));
    let paper_local: u32 =
        ((((252u8 as i32) | (((251u8 as u16) as i32) << 8)) as u32) | ((248u8 as u32) << 16));
    SetDCBrushColor(dc, paper_local);
    FillRect(dc, &raw mut r, GetStockObject(18));
    let b: Bounds = (*v0).area;
    let p: *mut Json = (*v0).plan;
    if !b.valid || width <= 0 || height <= 0 {
        SetDCPenColor(
            dc,
            ((((231u8 as i32) | (((227u8 as u16) as i32) << 8)) as u32) | ((218u8 as u32) << 16)),
        );
        {
            let mut i: i32 = r.left + 12;
            while i < r.right {
                {
                    MoveToEx(dc, i, r.top, null_mut::<tagPOINT>());
                    LineTo(dc, i, r.bottom);
                }
                i += 12;
            }
        }
        {
            let mut i: i32 = r.top + 12;
            while i < r.bottom {
                {
                    MoveToEx(dc, r.left, i, null_mut::<tagPOINT>());
                    LineTo(dc, r.right, i);
                }
                i += 12;
            }
        }
        SetBkMode(dc, 1);
        SetTextColor(
            dc,
            ((((76u8 as i32) | (((73u8 as u16) as i32) << 8)) as u32) | ((68u8 as u32) << 16)),
        );
        DrawTextW(
            dc,
            if !p.is_null() {
                (if (metric_plan(p) as i32) != 0 {
                    wide_ptr!("Empty metric plan")
                } else {
                    wide_ptr!("Empty U.S. plan")
                })
            } else {
                wide_ptr!("No preview")
            },
            -1i32,
            &raw mut r,
            ((1 | 4) | 32) as u32,
        );
        RestoreDC(dc, saved);
        return;
    }
    let extent: V = sub(b.hi, b.lo);
    let t: Thumbnail = Thumbnail {
        dc: dc,
        origin: mul(add(b.lo, b.hi), 0.5f64),
        center: v(
            ((r.left + r.right) as f64) * 0.5f64,
            ((r.top + r.bottom) as f64) * 0.5f64,
        ),
        zoom: fmin(
            (width as f64) / fmax(1.0f64, extent.x),
            (height as f64) / fmax(1.0f64, extent.y),
        ) * 0.86f64,
    };
    let mut site: [u32; 4] = [
        ((((230u8 as i32) | (((239u8 as u16) as i32) << 8)) as u32) | ((220u8 as u32) << 16)),
        ((((217u8 as i32) | (((214u8 as u16) as i32) << 8)) as u32) | ((207u8 as u32) << 16)),
        ((((176u8 as i32) | (((80u8 as u16) as i32) << 8)) as u32) | ((60u8 as u32) << 16)),
        ((((138u8 as i32) | (((122u8 as u16) as i32) << 8)) as u32) | ((98u8 as u32) << 16)),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let objects: *mut Json = get(p, SITE_GROUPS[k as usize]);
                let n: i32 = if k != 0 { count(objects) } else { 1 };
                let dash: *mut c_void = (if k == 2 {
                    CreatePen(3, 1, site[k as usize])
                } else {
                    null_mut::<c_void>()
                });
                if !dash.is_null() {
                    SelectObject(dc, dash);
                    SetBkMode(dc, 1);
                }
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let path: *mut Json = preview_path(p, k, i);
                            thumb_shape(
                                t,
                                null_mut::<V>(),
                                path,
                                count(path),
                                site[k as usize],
                                k >= 2,
                                flag(at(objects, i), c"closed".as_ptr().cast_mut()),
                            );
                            drop(path);
                        }
                        i += 1;
                    }
                }
                if !dash.is_null() {
                    SelectObject(dc, GetStockObject(19));
                    DeleteObject(dash);
                }
            }
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*v0).rooms.n {
            {
                let room: *mut Room = (*v0).rooms.room.offset(i as isize);
                thumb_shape(
                    t,
                    (*room).p,
                    null_mut::<Json>(),
                    (*room).n,
                    ((((241u8 as i32) | (((233u8 as u16) as i32) << 8)) as u32)
                        | ((218u8 as u32) << 16)),
                    false,
                    true,
                );
            }
            i += 1;
        }
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (floor_wall(PlanRef::from_raw(w), PlanRef::from_raw((*v0).main)) as i32) != 0
                    && !is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    )
                    && !is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    )
                    && !is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"deck-railing".as_ptr().cast_mut(),
                    )
                {
                    thumb_shape(
                        t,
                        (*v0).corners.offset(i as isize) as *mut V,
                        null_mut::<Json>(),
                        4,
                        ((((52u8 as i32) | (((50u8 as u16) as i32) << 8)) as u32)
                            | ((45u8 as u32) << 16)),
                        false,
                        true,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle7: while i < count(ops) {
            {
                let op: *mut Json = at(ops, i);
                let w: *mut Json = host(p, op);
                if !floor_wall(PlanRef::from_raw(w), PlanRef::from_raw((*v0).main)) {
                    {
                        i += 1;
                        continue 'cycle7;
                    }
                }
                let x: f64 = num(op, c"offset".as_ptr().cast_mut());
                let width0: f64 = num(op, c"width".as_ptr().cast_mut()) / 2.0f64;
                let mut q: [V; 4] = [V::default(); 4];
                section_corners(
                    p,
                    w,
                    WALL_UPPER,
                    x - width0,
                    x + width0,
                    &raw mut q as *mut V,
                );
                thumb_shape(
                    t,
                    &raw mut q as *mut V,
                    null_mut::<Json>(),
                    4,
                    (if (is(
                        op,
                        c"kind".as_ptr().cast_mut(),
                        c"window".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        ((((169u8 as i32) | (((212u8 as u16) as i32) << 8)) as u32)
                            | ((239u8 as u32) << 16))
                    } else {
                        paper_local
                    }),
                    false,
                    true,
                );
            }
            i += 1;
        }
    }
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    SetDCPenColor(
        dc,
        ((((79u8 as i32) | (((125u8 as u16) as i32) << 8)) as u32) | ((58u8 as u32) << 16)),
    );
    SetDCBrushColor(
        dc,
        ((((127u8 as i32) | (((174u8 as u16) as i32) << 8)) as u32) | ((99u8 as u32) << 16)),
    );
    {
        let mut i: i32 = 0;
        'cycle8: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let radius: f64 = plant_radius(o, (*v0).site);
                if radius <= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle8;
                    }
                }
                let k: i32 = round(clamp(radius * t.zoom, 2.0f64, 100000.0f64)) as i32;
                let at0: tagPOINT = thumb_pixel(t, xy(o));
                Ellipse(dc, at0.x - k, at0.y - k, at0.x + k, at0.y + k);
            }
            i += 1;
        }
    }
    RestoreDC(dc, saved);
}

unsafe fn forget_defaults(h: *mut c_void, metric: bool) {
    if native_prompt(
        h,
        wide_ptr!("Forget saved defaults for this unit system?"),
        wide_ptr!("My Defaults"),
        ((4 | 32) | 256) as u32,
    ) != 6
    {
        return;
    }
    let Some(mut next) = PlanRef::from_raw(app().templates.get()).duplicate() else {
        return;
    };
    next.edit()
        .unset(if metric { c"metric" } else { c"imperial" });
    if !store_templates(next) {
        template_error();
    }
}

#[no_mangle]
pub unsafe extern "C" fn template_preferences_edit(
    h: *mut c_void,
    changes: *mut Json,
    lists: *mut *mut Json,
) {
    let action: *mut i8 = if (flag(changes, c"_browseUS".as_ptr().cast_mut()) as i32) != 0 {
        c"US".as_ptr().cast_mut()
    } else {
        (if (flag(changes, c"_browseMetric".as_ptr().cast_mut()) as i32) != 0 {
            c"metric".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        })
    };
    if (*action) != 0 {
        let metric: bool = strcmp(action, c"metric".as_ptr().cast_mut()) == 0;
        let added: *mut Json = read_template(
            h,
            if (metric as i32) != 0 {
                IMPORT_METRIC
            } else {
                IMPORT_US
            },
        );
        if !added.is_null() {
            let key: *mut i8 = default_key(metric);
            let list: *mut Json = *lists.offset(metric as isize);
            if find_id(list, id(added)).is_null() {
                setstr(
                    list_row(
                        list,
                        text(added, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(added),
                );
            }
            setstr(changes, key, id(added));
            refresh_inspector_field(h, key);
        }
    }
    let metric: bool = is(
        if !get(changes, c"newPlanUnits".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            app().prefs.get()
        },
        c"newPlanUnits".as_ptr().cast_mut(),
        c"metric".as_ptr().cast_mut(),
    );
    let key: *mut i8 = if (metric as i32) != 0 {
        c"metric".as_ptr().cast_mut()
    } else {
        c"imperial".as_ptr().cast_mut()
    };
    if flag(changes, c"_importMine".as_ptr().cast_mut()) {
        read_template(h, IMPORT_MINE);
    }
    if !get(app().templates.get(), key).is_null() {
        if flag(changes, c"_exportMine".as_ptr().cast_mut()) {
            export_defaults(true, metric);
        }
        if flag(changes, c"_forgetMine".as_ptr().cast_mut()) {
            forget_defaults(h, metric);
        }
    }
    let mine: *mut Json = get(app().templates.get(), key);
    let mut info: [i8; 144] = [0; 144];
    format_utf8!(
        ((&raw mut info) as *mut i8),
        size_of::<[i8; 144]>(),
        c"%s plans (%s%.10s)".as_ptr().cast_mut(),
        (if ((metric as i32) != 0) {
            c"Metric".as_ptr().cast_mut()
        } else {
            c"U.S.".as_ptr().cast_mut()
        }),
        (if !(mine).is_null() {
            c"saved ".as_ptr().cast_mut()
        } else {
            c"none saved".as_ptr().cast_mut()
        }),
        text(mine, c"saved".as_ptr().cast_mut())
    );
    setstr(
        changes,
        c"_savedDefaults".as_ptr().cast_mut(),
        &raw mut info as *mut i8,
    );
    refresh_inspector_field(h, c"_savedDefaults".as_ptr().cast_mut());
    enable_inspector_field(
        h,
        c"_exportMine".as_ptr().cast_mut(),
        (mine != (null_mut::<c_void>() as *mut Json)),
    );
    enable_inspector_field(
        h,
        c"_forgetMine".as_ptr().cast_mut(),
        (mine != (null_mut::<c_void>() as *mut Json)),
    );
}

unsafe fn manage_defaults(h: *mut c_void, metric: bool) {
    let key: *mut i8 = if (metric as i32) != 0 {
        c"metric".as_ptr().cast_mut()
    } else {
        c"imperial".as_ptr().cast_mut()
    };
    let mine: *mut Json = get(app().templates.get(), key);
    let rows: *mut Json = node(ARRAY);
    list_row(
        rows,
        c"Save current settings as My Defaults..."
            .as_ptr()
            .cast_mut(),
        if (metric_plan(plan()) as i32) != 0 {
            c"Save the open metric plan's settings and wall types."
                .as_ptr()
                .cast_mut()
        } else {
            c"Save the open U.S. plan's settings and wall types."
                .as_ptr()
                .cast_mut()
        },
    );
    list_row(
        rows,
        c"Import My Defaults...".as_ptr().cast_mut(),
        c"Read a plan or defaults file from another computer."
            .as_ptr()
            .cast_mut(),
    );
    list_row(
        rows,
        c"Export current settings...".as_ptr().cast_mut(),
        if (metric_plan(plan()) as i32) != 0 {
            c"Save the metric settings without the drawing."
                .as_ptr()
                .cast_mut()
        } else {
            c"Save the U.S. settings without the drawing."
                .as_ptr()
                .cast_mut()
        },
    );
    list_row(
        rows,
        c"Reset plan to factory settings...".as_ptr().cast_mut(),
        c"Keep the drawing and restore the original settings for this plan's units."
            .as_ptr()
            .cast_mut(),
    );
    if !mine.is_null() {
        list_row(
            rows,
            c"Export My Defaults...".as_ptr().cast_mut(),
            text(mine, c"saved".as_ptr().cast_mut()),
        );
        list_row(
            rows,
            c"Forget My Defaults...".as_ptr().cast_mut(),
            text(mine, c"saved".as_ptr().cast_mut()),
        );
        if (metric_plan(plan()) as i32) == (metric as i32) {
            list_row(
                rows,
                c"Apply My Defaults to this plan".as_ptr().cast_mut(),
                c"Keep the current drawing. Undo restores the previous settings."
                    .as_ptr()
                    .cast_mut(),
            );
        }
    }
    let choice: i32 = ChoicePrompt::read(
        if (metric as i32) != 0 {
            wide_str!("My Defaults (Metric)")
        } else {
            wide_str!("My Defaults (U.S.)")
        },
        PlanRef::from_raw(rows),
        0,
        wide_str!("Continue"),
    )
    .show(h);
    drop(rows);
    if  choice == 0  {
confirm_save_defaults(h, plan(), false);
}
else if  choice == 1  {
read_template(h, IMPORT_MINE);
}
else if  choice == 2  {
export_defaults(false, metric);
}
else if   choice == 3  &&  native_prompt(h, wide_ptr!("Restore factory defaults for this plan's units? Existing objects will stay in the plan."), wide_ptr!("Default Settings"),  ((4 | 32) | 256) as u32 ) == 6   {
changed(reset_plan_settings(plan(), false));
}
else if  choice == 4  {
export_defaults(true, metric);
}
else if  choice == 5  {
forget_defaults(h, metric);
}
else if   choice == 6  &&  (reset_plan_settings(plan(), true) as i32) != 0   {
changed(true);
}
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TemplateDialog {
    pub layout: DialogLayout,
    pub preview: TemplatePreview,
    pub drawing: Document,
    pub result: *mut Json,
    pub use_mine: bool,
    pub make_default: bool,
}
unsafe fn template_at(i: i32) -> *mut Json {
    let built: *mut Json = get(scene_library().data, c"templates".as_ptr().cast_mut());
    return if i < count(built) {
        at(built, i)
    } else {
        at(
            get(app().templates.get(), c"items".as_ptr().cast_mut()),
            i - count(built),
        )
    };
}

unsafe fn selected_template(h: *mut c_void) -> *mut Json {
    let i: i32 = SendDlgItemMessageW(h, 11, 392u32, 0u64, 0i64) as i32;
    return (if i < 0 {
        null_mut::<Json>()
    } else {
        template_at(SendDlgItemMessageW(h, 11, 409u32, i as u64, 0i64) as i32)
    });
}

unsafe fn template_options(h: *mut c_void, d: *mut TemplateDialog) {
    let t: *mut Json = selected_template(h);
    let p: *mut Json = (*d).preview.plan;
    let user: bool = !t.is_null()
        && find_id(
            get(app().templates.get(), c"items".as_ptr().cast_mut()),
            id(t),
        ) == t;
    let metric: bool = !p.is_null() && (metric_plan(p) as i32) != 0;
    let is_default: bool = !t.is_null() && t == default_template(metric);
    let mine: *mut Json = if !p.is_null() {
        get(app().templates.get(), system_of(p))
    } else {
        null_mut::<Json>()
    };
    let mut hint: [u16; 160] = [0; 160];
    let mut date: [u16; 32] = [0; 32];
    write_wide(&mut date, PlanRef::from_raw(mine).text(c"saved"));
    date[10] = 0u16;
    swprintf(
        &raw mut hint as *mut u16,
        (((size_of::<[u16; 160]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Start with My Defaults%ls%ls"),
        if !mine.is_null() {
            (if (*(&raw mut date as *mut u16) as i32) != 0 {
                wide_ptr!(" saved on ")
            } else {
                wide_ptr!("")
            })
        } else {
            wide_ptr!(" (none saved for these units)")
        },
        &raw mut date as *mut u16,
    );
    SetDlgItemTextW(h, 20, &raw mut hint as *mut u16);
    swprintf(
        &raw mut hint as *mut u16,
        (((size_of::<[u16; 160]>() / size_of::<u16>()) as i32) as usize),
        if (is_default as i32) != 0 {
            wide_ptr!("Default template for new %ls plans")
        } else {
            wide_ptr!("Set as default for new %ls plans")
        },
        if (metric as i32) != 0 {
            wide_ptr!("metric")
        } else {
            wide_ptr!("U.S.")
        },
    );
    SetDlgItemTextW(h, 21, &raw mut hint as *mut u16);
    CheckDlgButton(
        h,
        20,
        (if ((*d).use_mine as i32) != 0 && !mine.is_null() {
            1
        } else {
            0
        }) as u32,
    );
    CheckDlgButton(
        h,
        21,
        (if ((*d).make_default as i32) != 0 || (is_default as i32) != 0 {
            1
        } else {
            0
        }) as u32,
    );
    EnableWindow(
        GetDlgItem(h, 20),
        ((mine != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(GetDlgItem(h, 21), (!p.is_null() && !is_default) as i32);
    EnableWindow(
        GetDlgItem(h, 16),
        ((p != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(GetDlgItem(h, 17), user as i32);
    EnableWindow(GetDlgItem(h, 19), user as i32);
    EnableWindow(
        GetDlgItem(h, 23),
        ((p != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 1),
        ((p != (null_mut::<c_void>() as *mut Json)) as i32),
    );
}

unsafe fn refresh_template(h: *mut c_void, d: *mut TemplateDialog) {
    let t: *mut Json = selected_template(h);
    preview_template(&raw mut (*d).preview, null_mut::<Json>());
    release_doc(&raw mut (*d).drawing);
    let ok: bool = !t.is_null()
        && (load_doc(&raw mut (*d).drawing, plan_from_template(t, (*d).use_mine)) as i32) != 0;
    let p: *mut Json = (if (ok as i32) != 0 {
        (*d).drawing.plan
    } else {
        null_mut::<Json>()
    });
    if !p.is_null() {
        preview_template(&raw mut (*d).preview, p);
    }
    template_options(h, d);
    let mut label: [u16; 1024] = [0; 1024];
    let mut description: [u16; 4096] = [0; 4096];
    if p.is_null() {
        wcscpy(
            &raw mut label as *mut u16,
            if !t.is_null() {
                wide_ptr!("This template could not be read.")
            } else {
                wide_ptr!("No templates in this group.")
            },
        );
    } else {
        let mut living: [i8; 64] = [0; 64];
        let mut garage: [i8; 64] = [0; 64];
        let mut height: [i8; 64] = [0; 64];
        let mut detail: [i8; 512] = [0; 512];
        format_area(&raw mut living as *mut i8, (*d).preview.living, units(p));
        format_area(&raw mut garage as *mut i8, (*d).preview.garage, units(p));
        plan_length(
            &raw mut height as *mut i8,
            num(settings(p), c"ceilingHeight".as_ptr().cast_mut()),
            p,
        );
        snprintf(
            &raw mut detail as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s   |   %d %s   |   %d walls   |   %s ceilings\nLiving %s     Garage %s"
                .as_ptr()
                .cast_mut(),
            if (metric_plan(p) as i32) != 0 {
                c"Metric".as_ptr().cast_mut()
            } else {
                c"U.S. units".as_ptr().cast_mut()
            },
            (*d).preview.floors,
            if (*d).preview.floors == 1 {
                c"floor".as_ptr().cast_mut()
            } else {
                c"floors".as_ptr().cast_mut()
            },
            count(get(p, c"walls".as_ptr().cast_mut())),
            &raw mut height as *mut i8,
            &raw mut living as *mut i8,
            &raw mut garage as *mut i8,
        );
        write_wide(&mut label, fixed_cstr(&detail));
    }
    write_wide(&mut description, PlanRef::from_raw(t).text(c"description"));
    SetDlgItemTextW(h, 13, &raw mut label as *mut u16);
    SetDlgItemTextW(h, 14, &raw mut description as *mut u16);
    InvalidateRect(GetDlgItem(h, 12), null_mut::<tagRECT>(), 0);
}

unsafe fn select_template(h: *mut c_void, d: *mut TemplateDialog) {
    (*d).make_default = false;
    refresh_template(h, d);
}

unsafe fn template_list(h: *mut c_void, d: *mut TemplateDialog, selected0: *mut Json) {
    let built: *mut Json = get(scene_library().data, c"templates".as_ptr().cast_mut());
    let items: *mut Json = get(app().templates.get(), c"items".as_ptr().cast_mut());
    let filter: i32 = SendDlgItemMessageW(h, 10, 327u32, 0u64, 0i64) as i32;
    let mut first: i32 = 0;
    SendDlgItemMessageW(h, 11, 11u32, 0u64, 0i64);
    SendDlgItemMessageW(h, 11, 388u32, 0u64, 0i64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(built) + count(items) {
            {
                let t: *mut Json = template_at(i);
                let p: *mut Json = get(t, c"plan".as_ptr().cast_mut());
                let metric: bool = metric_plan(p);
                let user: bool = i >= count(built);
                if (filter == 1 && (metric as i32) != 0)
                    || (filter == 2 && !metric)
                    || (filter == 3 && !user)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut name: [u16; 1024] = [0; 1024];
                let mut label: [u16; 1100] = [0; 1100];
                write_wide(&mut name, PlanRef::from_raw(t).text(c"name"));
                swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 1100]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%ls%ls%ls"),
                    if (*(&raw mut name as *mut u16) as i32) != 0 {
                        (&raw mut name as *mut u16)
                    } else {
                        wide_ptr!("Unnamed template")
                    },
                    if (user as i32) != 0 {
                        wide_ptr!("  (mine)")
                    } else {
                        wide_ptr!("")
                    },
                    if t == default_template(metric) {
                        wide_ptr!("  *")
                    } else {
                        wide_ptr!("")
                    },
                );
                let j: i32 =
                    SendDlgItemMessageW(h, 11, 384u32, 0u64, (&raw mut label as *mut u16) as i64)
                        as i32;
                if j >= 0 {
                    SendDlgItemMessageW(h, 11, 410u32, j as u64, i as i64);
                    if t == selected0 {
                        first = j;
                    }
                }
            }
            i += 1;
        }
    }
    SendDlgItemMessageW(h, 11, 390u32, first as u64, 0i64);
    SendDlgItemMessageW(h, 11, 11u32, 1u64, 0i64);
    InvalidateRect(GetDlgItem(h, 11), null_mut::<tagRECT>(), 1);
    select_template(h, d);
}

unsafe extern "C" fn template_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut TemplateDialog = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut TemplateDialog);
    if msg == 272u32 {
        static anchors: [DialogAnchor; 15] = [
            DialogAnchor {
                id: 11,
                flags: GROW_Y,
            },
            DialogAnchor {
                id: 12,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 13,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 14,
                flags: GROW_X | MOVE_Y,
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
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 21,
                flags: GROW_X | MOVE_Y,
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
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        let mut groups: [*mut u16; 4] = [
            wide_ptr!("All templates"),
            wide_ptr!("U.S. units"),
            wide_ptr!("Metric units"),
            wide_ptr!("My templates"),
        ];
        d = lp as *mut TemplateDialog;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).layout = dialog_layout(h, &anchors);
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                SendDlgItemMessageW(h, 10, 323u32, 0u64, groups[i as usize] as i64);
                i += 1;
            }
        }
        SendDlgItemMessageW(h, 10, 334u32, 0u64, 0i64);
        template_list(h, d, default_template(metric_defaults()));
        SetFocus(GetDlgItem(h, 11));
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 43u32 && wp == 12u64 {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        paint_template((*di).hDC, (*di).rcItem, &raw mut (*d).preview);
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let control: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    let t: *mut Json = selected_template(h);
    if control == 2 {
        EndDialog(h, 2i64);
    } else if control == 10 && event == 1 {
        template_list(h, d, t);
    } else if control == 11 && event == 1 {
        select_template(h, d);
    } else if control == 20 {
        (*d).use_mine = IsDlgButtonChecked(h, 20) == 1u32;
        refresh_template(h, d);
    } else if control == 21 {
        (*d).make_default = IsDlgButtonChecked(h, 21) == 1u32;
    } else if (control == 1 || (control == 11 && event == 2))
        && !(*d).preview.plan.is_null()
        && !t.is_null()
    {
        (*d).result = t;
        EndDialog(h, 1i64);
    } else if control == 15 || control == 17 || control == 18 {
        let mut start: bool = false;
        let added: *mut Json = if control == 15 {
            read_template(h, IMPORT_TEMPLATE)
        } else {
            edit_template(
                h,
                if control == 17 { t } else { null_mut::<Json>() },
                &raw mut start,
            )
        };
        if !added.is_null() {
            if start {
                (*d).result = added;
                (*d).use_mine = {
                    let value = false;
                    (*d).make_default = value;
                    value
                };
                EndDialog(h, 1i64);
            } else {
                if control != 17 {
                    SendDlgItemMessageW(h, 10, 334u32, 0u64, 0i64);
                }
                template_list(h, d, added);
            }
        }
    } else if control == 16 && !t.is_null() {
        export_template(t, false);
    } else if control == 19
        && !t.is_null()
        && find_id(
            get(app().templates.get(), c"items".as_ptr().cast_mut()),
            id(t),
        ) == t
    {
        if native_prompt(
            h,
            wide_ptr!("Delete this template from the local library?"),
            wide_ptr!("Plan Templates"),
            ((4 | 32) | 256) as u32,
        ) == 6
        {
            let key: *mut i8 = default_key(metric_plan(get(t, c"plan".as_ptr().cast_mut())));
            let current: bool = is(app().prefs.get(), key, id(t));
            let mut data = PlanRef::from_raw(app().templates.get())
                .duplicate()
                .unwrap_or_else(json::Owned::empty_object);
            let id = PlanRef::from_raw(t).id();
            let mut items = data.edit().into_field(c"items");
            if let Some(index) = items
                .view()
                .child_index(items.view().find_id(id).as_ptr().cast_mut())
            {
                items.take_slot(index);
            }
            if !store_templates(data) {
                template_error();
            } else {
                if current {
                    unset(app().prefs.get(), key);
                    preferences_save();
                }
                template_list(h, d, default_template(metric_defaults()));
            }
        }
    } else if control == 22 {
        let metric: bool = (if !t.is_null() {
            (metric_plan(get(t, c"plan".as_ptr().cast_mut())) as i32)
        } else {
            (metric_defaults() as i32)
        }) != 0;
        manage_defaults(h, metric);
        refresh_template(h, d);
    } else if control == 23 && !(*d).preview.plan.is_null() && !t.is_null() {
        if ((*d).use_mine as i32) != 0
            && !get(app().templates.get(), system_of((*d).preview.plan)).is_null()
        {
            let mut original: Document = zeroed::<Document>();
            if load_doc(&raw mut original, plan_from_template(t, false)) {
                import_options(h, original.plan);
            }
            release_doc(&raw mut original);
        } else {
            import_options(h, (*d).preview.plan);
        }
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn templates() {
    let mut d: TemplateDialog = TemplateDialog {
        use_mine: option(
            get(app().prefs.get(), c"templates".as_ptr().cast_mut()),
            c"useMyDefaults".as_ptr().cast_mut(),
            true,
        ),
        ..zeroed()
    };
    let result: i64 = native_dialog(
        app().instance.get(),
        (219u16 as u64) as *mut u16,
        app().main.get(),
        template_proc,
        &raw mut d as i64,
    );
    preview_template(&raw mut d.preview, null_mut::<Json>());
    release_doc(&raw mut d.drawing);
    if result == 1i64 && !d.result.is_null() {
        if (install_plan(
            plan_from_template(d.result, d.use_mine),
            wide_ptr!(""),
            false,
        ) as i32)
            != 0
            && (d.make_default as i32) != 0
        {
            default_choice(d.result);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn template_command(cmd: i32) {
    'cases1: {
        match cmd {
            USER_TEMPLATES => {
                templates();
            }
            SAVE_TEMPLATE => {
                let mut start: bool = false;
                let t: *mut Json =
                    edit_template(app().main.get(), null_mut::<Json>(), &raw mut start);
                if !t.is_null() && (start as i32) != 0 {
                    install_plan(plan_from_template(t, false), wide_ptr!(""), false);
                }
            }
            SAVE_DEFAULTS => {
                confirm_save_defaults(app().main.get(), plan(), false);
            }
            IMPORT_DEFAULTS => {
                read_template(app().main.get(), IMPORT_SETTINGS_FILE);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;
    fn profile(value: &[u8]) -> json::Owned {
        json::Owned::from_bytes(value).unwrap()
    }

    #[test]
    fn layer_capacity_is_checked_before_importing_wall_types_or_preferences() {
        let mut plan = profile(br#"{"wallTypes":[],"layerSets":[],"settings":{"x":1}}"#);
        let mut layers = plan.edit().into_field(c"layerSets");
        for i in 0..MAX_LAYER_SETS {
            let name = std::ffi::CString::new(i.to_string()).unwrap();
            layers.append_object().set_text(c"name", &name);
        }
        let before = plan.view().stamp(0);
        let source=profile(br#"{"settings":{"x":2},"wallTypes":[{"id":"a","name":"A"}],"layerSets":[{"id":"m","name":"New"}]}"#);
        let choices = ImportChoices {
            settings: true,
            walls: true,
            layers: true,
            by_name: true,
        };
        assert!(!import_profile(plan.edit(), source.view(), choices));
        assert_eq!(plan.view().stamp(0), before);
    }

    #[test]
    fn importing_metric_wall_types_keeps_drawing_units_and_maps_names_to_stable_ids() {
        let mut plan = profile(
            br#"{
            "units":"imperial","settings":{"unitDisplay":{"units":"in"}},
            "wallTypes":[{"id":"a","name":"Brick"},{"id":"wall-type-3","name":"Spare"}],
            "layerSets":[{"id":"l","name":"Original","keep":1}]
        }"#,
        );
        let source=profile(br#"{
            "units":"metric","settings":{"unitDisplay":{"units":"mm"},"exteriorWallType":"b","ponyDefaults":{"lowerTypeId":"a"}},
            "wallTypes":[{"id":"b","name":"BRICK","width":7},{"id":"a","name":"Other"}],
            "layerSets":[{"id":"different","name":"original","overrides":{"wall":true}}]
        }"#);
        let choices = ImportChoices {
            settings: true,
            walls: true,
            layers: true,
            by_name: true,
        };
        assert!(import_profile(plan.edit(), source.view(), choices));
        let settings = plan.view().settings();
        assert!(settings.field(c"unitDisplay").is(c"units", c"in"));
        assert!(settings.is(c"exteriorWallType", c"a"));
        assert!(settings
            .field(c"ponyDefaults")
            .is(c"lowerTypeId", c"wall-type-4"));
        let layer = plan.view().field(c"layerSets").at(0);
        assert_eq!(layer.id(), c"l");
        assert_eq!(layer.num(c"keep"), 1.);
        assert!(layer.field(c"overrides").flag(c"wall"));
        assert_eq!(plan.view().field(c"wallTypes").at(0).num(c"width"), 7.);
    }

    #[test]
    fn template_copies_only_retain_materials_applicable_to_the_blank_drawing() {
        let library = profile(
            br#"{"templates":[{"id":"blank","plan":{"levels":[{}],"layerSets":[{"id":"base"}]}}]}"#,
        );
        let source=profile(br#"{
            "ifcProjectId":"x","templateInfo":{"state":"old"},
            "levels":[{"kind":"basement","height":90},{"kind":"floor","name":"Living","height":101}],
            "activeLayerSet":"removed","materials":{"wood":1,"wall:paint":2},
            "walls":[{"ifcGuid":"bad"}],"settings":{"floorThickness":14}
        }"#);
        let copy = template_drawing(library.view(), source.view(), true).unwrap();
        let saved = copy.view();
        assert_eq!(saved.text(c"activeLayerSet"), c"base");
        assert_eq!(saved.field(c"levels").at(0).num(c"height"), 101.);
        assert_eq!(saved.field(c"levels").at(0).num(c"floorThickness"), 14.);
        assert_eq!(saved.field(c"materials").count(), 1);
        assert_eq!(saved.field(c"materials").num(c"wood"), 1.);
        let full = template_drawing(library.view(), source.view(), false).unwrap();
        assert!(!full.view().has(c"templateInfo") && !full.view().has(c"ifcProjectId"));
        assert!(!full.view().field(c"walls").at(0).has(c"ifcGuid"));
        assert!(source.view().field(c"walls").at(0).has(c"ifcGuid"));
    }

    #[test]
    fn template_edits_preserve_slots_reject_stale_replacements_and_reuse_ids() {
        let mut data = profile(br#"{"items":[{"id":"user:2"},{"id":"user:4"}]}"#);
        let add = |data: &mut json::Owned, slot, name: &CStr| {
            put_template(
                data.edit(),
                json::Owned::empty_object(),
                c"metric",
                name,
                c"Description",
                slot,
                c"date",
            )
        };
        let before = data.view().stamp(0);
        assert!(!add(&mut data, Some(-1), c"Negative"));
        assert!(!add(&mut data, Some(2), c"Missing"));
        assert!(!add(&mut data, None, c""));
        assert_eq!(data.view().stamp(0), before);
        assert!(add(&mut data, Some(0), c"Replacement"));
        assert!(add(&mut data, None, c"Next"));
        let items = data.view().field(c"items");
        assert_eq!(items.at(0).id(), c"user:2");
        assert_eq!(items.at(1).id(), c"user:4");
        assert_eq!(items.at(2).id(), c"user:1");
        assert_eq!(items.at(0).text(c"name"), c"Replacement");
        for _ in 3..32 {
            assert!(add(&mut data, None, c"New"));
        }
        assert!(!add(&mut data, None, c"Full"));
        assert!(add(&mut data, Some(31), c"Last"));
        assert_eq!(data.view().field(c"items").at(31).id(), c"user:32");
    }

    #[test]
    fn failed_save_and_cancel_restore_the_original_after_nested_previews() {
        let path = app().templates_path.get();
        let original = profile(br#"{"items":[]}"#).into_raw();
        let old = app().templates.replace(original);
        // A reserved Windows device name always fails staging.
        let mut invalid = [0u16; 1024];
        assert!(append_wide(&mut invalid, "NUL.json"));
        app().templates_path.set(invalid);
        for accept in [false, true] {
            template_preferences_begin();
            // SAFETY: this test thread owns the isolated template field
            // and passes fresh detached roots for both preview updates.
            unsafe {
                assert!(store_templates(profile(br#"{"items":[1]}"#)));
                template_preferences_begin();
                preferences_init(null_mut());
                assert!(store_templates(profile(br#"{"items":[2]}"#)));
                assert_ne!(app().templates.get(), original);
                assert_eq!(template_preferences_end(accept), !accept);
                assert_eq!(app().templates.get(), original);
                assert!(!template_preferences_active());
            }
        }
        app().templates_path.set(path);
        unsafe { drop(app().templates.replace(old)) };
    }

    #[test]
    fn template_transaction_can_restore_an_absent_library() {
        let old = app().templates.replace(null_mut());
        template_preferences_begin();
        // SAFETY: this test owns the only live template tree.
        unsafe {
            assert!(store_templates(json::Owned::empty_object()));
            assert!(template_preferences_end(false));
        }
        assert!(app().templates.replace(old).is_null());
    }

    #[test]
    fn defaults_are_independent_and_keep_the_other_unit_system() {
        let mut data = profile(br#"{"imperial":{"saved":"original"}}"#);
        let mut source =
            profile(br#"{"settings":{"unitDisplay":{"units":"mm"}},"wallTypes":[{"id":"one"}]}"#);
        write_defaults(data.edit(), source.view(), c"today");
        source.edit().unset(c"wallTypes");
        let saved = data.view().field(c"metric");
        assert_eq!(saved.text(c"units"), c"metric");
        assert_eq!(saved.field(c"wallTypes").at(0).id(), c"one");
        assert_eq!(data.view().field(c"imperial").text(c"saved"), c"original");
    }
}
