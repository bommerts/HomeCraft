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

pub(crate) fn normalize_display(plan: &mut PlanEdit<'_>, prefs: PlanRef<'_>) {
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

pub(crate) fn uses_metric(plan: PlanRef<'_>) -> bool {
    plan.is(c"units", c"metric") || (!plan.is(c"units", c"imperial") && plan_units(plan) >= MM)
}

pub(crate) fn template_units(plan: PlanRef<'_>) -> &'static CStr {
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

fn default_field(metric: bool) -> &'static CStr {
    if metric {
        c"defaultMetricTemplate"
    } else {
        c"defaultTemplate"
    }
}
fn blank_id(metric: bool) -> &'static CStr {
    if metric {
        c"blank-metric"
    } else {
        c"blank"
    }
}

pub(crate) fn template_by_id<'a>(
    library: PlanRef<'a>,
    profile: PlanRef<'a>,
    id: &CStr,
) -> PlanRef<'a> {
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

pub(crate) fn restore_settings(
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

#[derive(Clone, Copy, PartialEq, Eq)]
struct TemplateRevision {
    profile: *mut Json,
    stamp: u64,
    drawing: Option<DrawingMark>,
}
impl TemplateRevision {
    fn capture(profile: PlanRef<'_>) -> Self {
        Self {
            profile: profile.as_ptr().cast_mut(),
            stamp: profile.stamp(0),
            drawing: DrawingMark::capture(),
        }
    }
    /// # Safety
    /// The current profile must be a live editor tree. The original may
    /// have disappeared, so compare it only by identity and content.
    unsafe fn current(self) -> bool {
        let now = app().templates.get();
        now == self.profile
            && self.drawing == DrawingMark::capture()
            && unsafe { PlanRef::from_raw(now) }.stamp(0) == self.stamp
    }
}

struct TemplateEntry<'a> {
    name: &'a CStr,
    description: &'a CStr,
    defaults_only: bool,
    replace: Option<i32>,
}
impl TemplateEntry<'_> {
    fn prepare(
        &self,
        library: PlanRef<'_>,
        profile: PlanRef<'_>,
        source: PlanRef<'_>,
    ) -> Option<(json::Owned, i32)> {
        let count = profile.field(c"items").count();
        if self.name.is_empty()
            || self.name.to_bytes().len() > 1023
            || self.description.to_bytes().len() > 4095
            || self.replace.is_none() && count >= 32
        {
            return None;
        }
        let sample = template_drawing(library, source, self.defaults_only)?;
        let mut data = profile.duplicate()?;
        let ok = put_template(
            data.edit(),
            sample,
            template_units(source),
            self.name,
            self.description,
            self.replace,
            &timestamp(),
        );
        ok.then_some((data, self.replace.unwrap_or(count)))
    }
}

/// # Safety
/// The editor owns its entire library. No borrowing view of the previous
/// profile may remain in use after publishing the new one.
unsafe fn publish_template(next: Option<(json::Owned, i32)>) -> Option<i32> {
    let (data, index) = next?;
    unsafe { store_templates(data) }.then_some(index)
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
    if !editor_available() || p.is_null() || name.is_null() || description.is_null() {
        return false;
    }
    let next = unsafe {
        let entry = TemplateEntry {
            name: CStr::from_ptr(name),
            description: CStr::from_ptr(description),
            defaults_only,
            replace: None,
        };
        entry.prepare(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().templates.get()),
            PlanRef::from_raw(p),
        )
    };
    unsafe { publish_template(next) }.is_some()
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

struct DefaultChoice {
    metric: bool,
    id: std::ffi::CString,
}
impl DefaultChoice {
    fn from_entry(entry: PlanRef<'_>) -> Self {
        Self {
            metric: uses_metric(entry.field(c"plan")),
            id: entry.id().to_owned(),
        }
    }

    /// # Safety
    /// Use only with a live profile and editable preferences on the UI thread.
    unsafe fn save(&self) {
        let entry = unsafe {
            template_by_id(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().templates.get()),
                &self.id,
            )
        };
        if entry.is_null() || uses_metric(entry.field(c"plan")) != self.metric {
            return;
        }
        unsafe { PlanEdit::from_raw(app().prefs.get()) }
            .set_text(default_field(self.metric), &self.id);
        if !unsafe { preferences_save() } {
            unsafe {
                notice(wide_ptr!("The default template changed for this session only. Windows could not save the preference."))
            };
        }
    }
}

fn base_name(path: &DrawingPath) -> std::ffi::CString {
    let base = path_leaf(path.units());
    let end = base
        .iter()
        .rposition(|&ch| ch == 46)
        .filter(|&index| index != 0)
        .unwrap_or(base.len());
    String::from_utf16(&base[..end])
        .ok()
        .filter(|s| s.len() <= 1023)
        .and_then(|s| std::ffi::CString::new(s).ok())
        .unwrap_or_default()
}

fn simplify_name(name: &CStr) -> std::ffi::CString {
    let mut text = Vec::with_capacity(name.to_bytes().len().min(1023));
    let mut space = false;
    let mut bytes = name.to_bytes().iter().copied().peekable();
    while text.len() < 1022 {
        let Some(b) = bytes.next() else {
            break;
        };
        if matches!(b, b' ' | 9..=13) {
            space = !text.is_empty();
            continue;
        }
        if space {
            text.push(b' ');
            space = false;
        }
        text.push(b);
    }
    if bytes.peek().is_some_and(|&b| b & 192 == 128) {
        while text.last().is_some_and(|&b| b & 192 == 128) {
            text.pop();
        }
        text.pop();
    }
    while text.last() == Some(&b' ') {
        text.pop();
    }
    std::ffi::CString::new(text).unwrap_or_default()
}

fn imported_name(name: &CStr, items: PlanRef<'_>) -> std::ffi::CString {
    if named_entry(items, name).is_null() {
        return name.to_owned();
    }
    let bytes = name.to_bytes();
    for i in 2..=i64::from(items.count()) + 2 {
        let suffix = format!(" ({i})");
        let mut keep = bytes.len().min(1023 - suffix.len());
        while keep > 0 && bytes.get(keep).is_some_and(|&b| b & 192 == 128) {
            keep -= 1;
        }
        let mut result = bytes[..keep].to_vec();
        result.extend_from_slice(suffix.as_bytes());
        let candidate = std::ffi::CString::new(result).unwrap_or_default();
        if named_entry(items, &candidate).is_null() {
            return candidate;
        }
    }
    std::ffi::CString::default()
}

fn edit_fields(existing: bool, metric: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Template");
    fields.add(page, c"name", wide_str!("Name"), LABEL);
    fields.add(page, c"description", wide_str!("Description"), LABEL);
    if !existing {
        fields.add(page, c"keep", wide_str!("Include the drawing"), CHECK_BOX);
        fields.add(
            page,
            c"default",
            if metric {
                wide_str!("Default for metric plans")
            } else {
                wide_str!("Default for U.S. plans")
            },
            CHECK_BOX,
        );
        fields.add(
            page,
            c"open",
            wide_str!("Start a new plan after saving"),
            CHECK_BOX,
        );
    }
    fields
}

fn rename_template(
    profile: PlanRef<'_>,
    index: i32,
    name: &CStr,
    description: &CStr,
) -> Option<(json::Owned, i32)> {
    let mut next = profile.duplicate()?;
    let mut entry = next.edit().into_field(c"items").into_at(index);
    if entry.view().kind() != OBJECT {
        return None;
    }
    entry.set_text(c"name", name);
    entry.set_text(c"description", description);
    Some((next, index))
}

struct EditedTemplate {
    index: i32,
    start: bool,
}

/// # Safety
/// The dialog owner is live on the editor thread. The current template
/// profile and drawing must be readable, with no other live mutable borrow.
/// Treat the selection as an identity, never as a borrowed row.
unsafe fn edit_template(
    owner: *mut c_void,
    selection: Option<TemplateKey>,
) -> Option<EditedTemplate> {
    let profile = unsafe { PlanRef::from_raw(app().templates.get()) };
    let revision = TemplateRevision::capture(profile);
    let items = profile.field(c"items");
    let existing = match selection {
        None => None,
        Some(TemplateKey {
            slot: TemplateSlot::Local(index),
            stamp,
        }) => {
            let row = items.at(index);
            if row.is_null() || row.stamp(0) != stamp {
                return None;
            }
            Some(index)
        }
        Some(_) => return None,
    };
    let mut draft = json::Owned::empty_object();
    if let Some(index) = existing {
        let entry = items.at(index);
        draft.edit().set_text(c"name", entry.text(c"name"));
        draft
            .edit()
            .set_text(c"description", entry.text(c"description"));
    } else {
        let initial = base_name(&DrawingPath::current(&app()));
        draft.edit().set_text(
            c"name",
            if initial.is_empty() {
                c"My Template"
            } else {
                &initial
            },
        );
        draft.edit().set_text(c"description", c"");
    }
    let title: &[u16] = if existing.is_some() {
        wide_str!("Edit Template")
    } else {
        wide_str!("Save as Plan Template")
    };
    let metric = uses_metric(unsafe { PlanRef::from_raw(plan()) });
    let mut fields = edit_fields(existing.is_some(), metric);
    if !unsafe {
        fields.edit_using(
            title,
            &mut draft,
            Inspector {
                owner,
                ..Default::default()
            },
        )
    } || !unsafe { revision.current() }
    {
        return None;
    }
    let fields = draft.view();
    let name = simplify_name(fields.text(c"name"));
    if name.is_empty() {
        unsafe { notice(wide_ptr!("Enter a name for this template.")) };
        return None;
    }
    let profile = unsafe { PlanRef::from_raw(app().templates.get()) };
    let items = profile.field(c"items");
    let prior = items.child_index(named_entry(items, &name).as_ptr().cast_mut());
    let description = fields.text(c"description");
    let next = if let Some(index) = existing {
        if prior.is_some_and(|other| other != index) {
            unsafe { notice(wide_ptr!("A template already uses that name.")) };
            return None;
        }
        rename_template(profile, index, &name, description)
    } else {
        if prior.is_some()
            && (unsafe {
                native_prompt(
                    owner,
                    wide_ptr!("Replace the existing template with this name?"),
                    wide_ptr!("Save as Plan Template"),
                    4 | 32 | 256,
                )
            } != 6
                || !unsafe { revision.current() })
        {
            return None;
        }
        let entry = TemplateEntry {
            name: &name,
            description,
            defaults_only: !fields.flag(c"keep"),
            replace: prior,
        };
        unsafe {
            entry.prepare(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().templates.get()),
                PlanRef::from_raw(plan()),
            )
        }
    };
    let Some(index) = (unsafe { publish_template(next) }) else {
        unsafe { template_error() };
        return None;
    };
    if existing.is_none() && fields.flag(c"default") {
        let profile = unsafe { PlanRef::from_raw(app().templates.get()) };
        let saved = TemplateRevision::capture(profile);
        let choice = DefaultChoice::from_entry(profile.field(c"items").at(index));
        unsafe { choice.save() };
        if !unsafe { saved.current() } {
            return None;
        }
    }
    Some(EditedTemplate {
        index,
        start: existing.is_none() && fields.flag(c"open"),
    })
}

/// A modal import only needs the source settings and definitions. Copy
/// those fields before dispatching, not a borrowed preview or its geometry.
fn settings_snapshot(source: PlanRef<'_>) -> json::Owned {
    let mut snapshot = json::Owned::empty_object();
    for key in [c"units", c"settings", c"wallTypes", c"layerSets"] {
        snapshot.edit().copy_field(source, key);
    }
    snapshot
}

fn import_fields(source: PlanRef<'_>, metric: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Import");
    let system = if uses_metric(source) {
        c"Metric"
    } else {
        c"U.S. units"
    };
    let suffix = if uses_metric(source) != metric {
        c". The current plan keeps its units and display format."
    } else {
        c""
    };
    fields
        .add(page, c"_units", wide_str!("Source units"), READ_FIELD)
        .options(&bounded_label(&[system, suffix], 71));
    let settings = source.settings();
    for (key, label, value) in [
        (
            c"_ceiling",
            wide_str!("Ceiling height").as_slice(),
            settings.num(c"ceilingHeight"),
        ),
        (
            c"_floor",
            wide_str!("Floor structure").as_slice(),
            settings.num(c"floorThickness"),
        ),
        (
            c"_door",
            wide_str!("Door width").as_slice(),
            settings.field(c"door").num(c"width"),
        ),
    ] {
        let value =
            std::ffi::CString::new(plan_length_text(source, value).as_bytes()).unwrap_or_default();
        fields.add(page, key, label, READ_FIELD).options(&value);
    }
    fields
        .add(page, c"settings", wide_str!("Default settings"), CHECK_BOX)
        .initial(1.);
    let walls = format!("Wall types ({})", source.field(c"wallTypes").count())
        .encode_utf16()
        .collect::<Vec<_>>();
    let layers = format!("Layer sets ({})", source.field(c"layerSets").count())
        .encode_utf16()
        .collect::<Vec<_>>();
    fields.add(page, c"walls", &walls, CHECK_BOX).initial(1.);
    fields.add(page, c"layers", &layers, CHECK_BOX);
    fields
        .add(page, c"_replace", wide_str!("Matching names"), READ_FIELD)
        .options(c"Replace definitions and keep links.");
    fields
        .add(page, c"_history", wide_str!("Undo"), READ_FIELD)
        .options(c"Layer sets stay in place after Undo.");
    fields
}

/// # Safety
/// The owner is a live dialog or the editor window. The editor thread
/// exclusively owns the destination when the inspector returns.
unsafe fn import_options(owner: *mut c_void, source: json::Owned) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let metric = uses_metric(unsafe { PlanRef::from_raw(plan()) });
    let mut fields = import_fields(source.view(), metric);
    let mut draft = json::Owned::empty_object();
    if !unsafe {
        fields.edit_using(
            wide_str!("Import Settings"),
            &mut draft,
            Inspector {
                owner,
                ..Default::default()
            },
        )
    } || !mark.current()
    {
        return;
    }
    let selected = draft.view();
    let choices = ImportChoices {
        by_name: true,
        settings: selected.option(c"settings", true),
        walls: selected.option(c"walls", true),
        layers: selected.flag(c"layers"),
    };
    if !choices.settings && !choices.walls && !choices.layers {
        return;
    }
    if import_profile(
        unsafe { PlanEdit::from_raw(plan()) },
        source.view(),
        choices,
    ) {
        unsafe { changed(true) };
    } else {
        unsafe {
            notice(wide_ptr!(
                "Import would exceed 256 wall types or 999 saved views. No settings were changed."
            ))
        };
    }
}

fn defaults_prompt(source: PlanRef<'_>, profile: PlanRef<'_>, import: bool) -> Vec<u16> {
    let existing = profile.field(template_units(source));
    let action = if !existing.is_null() {
        "Replace"
    } else if import {
        "Import"
    } else {
        "Save"
    };
    let system = if uses_metric(source) {
        "metric"
    } else {
        "U.S."
    };
    let mut date = [0; 32];
    write_wide(&mut date, existing.text(c"saved"));
    let date = wide_content(&date[..10]);
    let saved = if date.is_empty() {
        String::new()
    } else {
        format!(" saved on {}", String::from_utf16_lossy(date))
    };
    let height = plan_length_text(source, source.settings().num(c"ceilingHeight"));
    let depth = plan_length_text(source, source.settings().num(c"floorThickness"));
    let count = source.field(c"wallTypes").count();
    format!("{action} My Defaults for {system} plans{saved}?\n\nCeiling height {height}\nFloor structure {depth}\n{count} wall types, location and plan settings").encode_utf16().chain([0]).collect()
}

/// # Safety
/// Run on the editor thread with a live dialog owner and profile. No
/// reference into the drawing or the profile survives the prompt.
unsafe fn confirm_save_defaults(owner: *mut c_void, source: json::Owned, import: bool) -> bool {
    let profile = unsafe { PlanRef::from_raw(app().templates.get()) };
    let revision = TemplateRevision::capture(profile);
    let mut prompt = defaults_prompt(source.view(), profile, import);
    let title = if import {
        wide_ptr!("Import My Defaults")
    } else {
        wide_ptr!("Save My Defaults")
    };
    if unsafe { native_prompt(owner, prompt.as_mut_ptr(), title, 1 | 32) } != 1
        || !unsafe { revision.current() }
    {
        return false;
    }
    let Some(mut next) = (unsafe { PlanRef::from_raw(app().templates.get()) }).duplicate() else {
        return false;
    };
    write_defaults(next.edit(), source.view(), &timestamp());
    if unsafe { store_templates(next) } {
        return true;
    }
    unsafe { template_error() };
    false
}

#[derive(Clone, Copy)]
enum TemplateImport {
    Library,
    MyDefaults,
    Settings,
    ForUnit(bool),
}

/// # Safety
/// Run on the owning editor thread. The editor and native owner must be
/// available for the file dialog, migration and any confirmation prompts.
unsafe fn read_template(owner: *mut c_void, mode: TemplateImport) -> Option<i32> {
    let revision = TemplateRevision::capture(unsafe { PlanRef::from_raw(app().templates.get()) });
    let path = unsafe { choose_file(&[], false, "house", TEMPLATE_FILTER) }?;
    if !unsafe { revision.current() } {
        return None;
    }
    let loaded = read_json_file(path.units()).and_then(|mut data| {
        let info = data.view().field(c"templateInfo");
        let units = info.text(c"units");
        if matches!(units.to_bytes(), b"imperial" | b"metric") {
            let units = units.to_owned();
            data.edit().set_text(c"units", &units);
        }
        unsafe { PreviewDocument::load(data) }
    });
    let Some(doc) = loaded else {
        unsafe { notice(wide_ptr!("Choose a valid Open Architect plan or template.")) };
        return None;
    };
    let source = doc.drawing();
    match mode {
        TemplateImport::ForUnit(metric) if uses_metric(source) != metric => {
            let message = if metric {
                wide_ptr!("Choose a metric template for metric plans.")
            } else {
                wide_ptr!("Choose a U.S. template for U.S. plans.")
            };
            unsafe { native_prompt(owner, message, wide_ptr!("Plan Templates"), 64) };
            return None;
        }
        TemplateImport::Settings => {
            unsafe { import_options(owner, settings_snapshot(source)) };
            return None;
        }
        TemplateImport::MyDefaults => {
            unsafe { confirm_save_defaults(owner, settings_snapshot(source), true) };
            return None;
        }
        _ => (),
    }
    let info = source.field(c"templateInfo");
    let title = info.text(c"name");
    let mut name = if title.is_empty() {
        simplify_name(&base_name(&path))
    } else {
        simplify_name(title)
    };
    if name.is_empty() {
        name = c"Imported Template".to_owned();
    }
    let items = unsafe { PlanRef::from_raw(app().templates.get()) }.field(c"items");
    let found = named_entry(items, &name);
    let replace = if matches!(mode, TemplateImport::ForUnit(_))
        && !found.flag(c"defaultsOnly")
        && uses_metric(found.field(c"plan")) == uses_metric(source)
    {
        items.child_index(found.as_ptr().cast_mut())
    } else {
        None
    };
    if replace.is_some() {
        if unsafe {
            native_prompt(
                owner,
                wide_ptr!("Replace the existing template of this name with the selected file?"),
                wide_ptr!("Plan Templates"),
                4 | 256 | 32,
            )
        } != 6
            || !unsafe { revision.current() }
        {
            return None;
        }
    } else {
        name = imported_name(&name, items);
    }
    let entry = TemplateEntry {
        name: &name,
        description: info.text(c"description"),
        defaults_only: false,
        replace,
    };
    let next = unsafe {
        entry.prepare(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().templates.get()),
            source,
        )
    };
    let added = unsafe { publish_template(next) };
    if added.is_none() {
        unsafe { template_error() };
    }
    added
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

struct TemplateExport {
    current: DrawingPath,
    suggested: DrawingPath,
    file: Option<json::Owned>,
}
impl TemplateExport {
    fn new(library: PlanRef<'_>, entry: PlanRef<'_>, defaults: bool) -> Self {
        let current = DrawingPath::current(&app());
        let suggested = export_name(
            &current,
            entry.text(c"name"),
            c"",
            wide_content(wide_str!(".house")),
        )
        .unwrap_or_default();
        Self {
            current,
            suggested,
            file: template_document(library, entry, defaults),
        }
    }

    /// # Safety
    /// Use the live main window on the UI thread. The file dialog may
    /// change the library or the current path, so keep only detached data.
    unsafe fn save(self) {
        let Self {
            current,
            suggested,
            file,
        } = self;
        let Some(path) =
            (unsafe { choose_file(suggested.units(), true, "house", TEMPLATE_FILTER) })
        else {
            return;
        };
        if !path.allowed_target()
            || path.same_file_name(&current)
            || path.same_file_name(&DrawingPath::current(&app()))
        {
            unsafe { notice(wide_ptr!("Choose a separate .house file for the template.")) };
        } else if !file.is_some_and(|data| {
            save_json(path.units(), data.view(), ProfileFile::Templates.limit())
        }) {
            unsafe { notice(wide_ptr!("The file could not be written.")) };
        }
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
    let Some(entry) = (unsafe {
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
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let export = TemplateExport::new(library, entry.view(), true);
    unsafe { export.save() };
}

/// A preview is a drawing snapshot. No pointers into a document, a room
/// graph or a native window have to survive until the next paint.
#[derive(Default)]
struct TemplatePreview {
    metric: Option<bool>,
    floors: i32,
    living: f64,
    garage: f64,
    area: Bounds,
    site: [Vec<(Vec<V>, bool)>; 4],
    rooms: Vec<Vec<V>>,
    walls: Vec<[V; 4]>,
    openings: Vec<([V; 4], bool)>,
    plants: Vec<(V, f64)>,
}

fn floor_wall(wall: PlanRef<'_>, level: PlanRef<'_>) -> bool {
    !level.is_null()
        && wall.is(c"levelId", level.id())
        && !wall.flag(c"foundationAuto")
        && !wall.is(c"kind", c"foundation")
}

fn preferred_level(current: PlanRef<'_>, next: PlanRef<'_>) -> bool {
    current.is_null() || next.is(c"kind", c"floor") && !current.is(c"kind", c"floor")
}

impl TemplatePreview {
    fn new(library: PlanRef<'_>, plan: PlanRef<'_>) -> Self {
        let mut preview = Self::default();
        if plan.is_null() {
            return preview;
        }
        preview.metric = Some(uses_metric(plan));
        let profiles = RoomProfiles::new(library, library, plan);
        let tags = plan.field(c"roomTags");
        let walls = plan.field(c"walls");
        let mut main = PlanRef::empty();
        let mut site = PlanRef::empty();
        for level in plan.field(c"levels").children() {
            if preferred_level(site, level) {
                site = level;
            }
            if !walls.children().any(|wall| floor_wall(wall, level)) {
                continue;
            }
            preview.floors += 1;
            let graph = DetectedFaces::new(plan, level.id());
            let faces = FaceView::detected(&graph);
            for (index, room) in graph.rooms().iter().enumerate() {
                let kind = profiles.kind(tags.resolve_child(room.tag));
                if kind == c"open-below" {
                    continue;
                }
                if profiles.living(plan, faces, index as i32, level) {
                    preview.living += room.standard_area;
                } else if kind == c"garage" {
                    preview.garage += room.standard_area;
                }
            }
            if preferred_level(main, level) {
                main = level;
                preview.rooms = (0..graph.rooms().len())
                    .map(|index| graph.corners(index).to_vec())
                    .collect();
            }
        }
        let all = WallSet::all(walls);
        for wall in walls.children().filter(|&wall| floor_wall(wall, main)) {
            let corners = all.outline(wall);
            for point in corners {
                grow(&mut preview.area, point);
            }
            if !matches!(
                wall.text(c"kind").to_bytes(),
                b"divider" | b"railing" | b"deck-railing"
            ) {
                preview.walls.push(corners);
            }
        }
        for opening in plan.field(c"openings").children() {
            let wall = walls.find_id(opening.text(c"wallId"));
            if !floor_wall(wall, main) {
                continue;
            }
            let x = opening.num(c"offset");
            let half = opening.num(c"width") * 0.5;
            let corners = section_shape(plan, all, wall, WALL_UPPER, x - half, x + half);
            preview
                .openings
                .push((corners, opening.is(c"kind", c"window")));
        }
        let perimeter = plan.field(c"terrain").field(c"perimeter");
        preview.site[0].push((outline_points(perimeter), true));
        for (i, key) in [c"paved", c"propertyLines", c"fences"]
            .into_iter()
            .enumerate()
        {
            for item in plan.field(key).children() {
                let closed = item.flag(c"closed");
                let points = if i == 0 {
                    paving_points(item)
                } else {
                    path_points(item, closed)
                };
                preview.site[i + 1].push((points, closed));
            }
        }
        for (points, _) in preview.site.iter().flatten() {
            for &point in points {
                grow(&mut preview.area, point);
            }
        }
        if !site.is_null() {
            let catalog = library.field(c"items");
            for object in plan.field(c"objects").children() {
                if !object.is(c"levelId", site.id())
                    || !catalog.field(object.text(c"catalogId")).has(c"plant")
                {
                    continue;
                }
                let radius = fmax(object.num(c"width"), object.num(c"depth")) / 2.;
                if radius > 0. {
                    let center = object.xy();
                    grow(&mut preview.area, sub(center, v(radius, radius)));
                    grow(&mut preview.area, add(center, v(radius, radius)));
                    preview.plants.push((center, radius));
                }
            }
        }
        preview
    }

    fn label(&self, drawing: PlanRef<'_>, selected: bool) -> Vec<u16> {
        let Some(metric) = self.metric else {
            let text = if selected {
                "This template could not be read."
            } else {
                "No templates in this group."
            };
            return text.encode_utf16().chain([0]).collect();
        };
        let system = if metric { "Metric" } else { "U.S. units" };
        let floors = self.floors;
        let floor = if floors == 1 { "floor" } else { "floors" };
        let walls = drawing.field(c"walls").count();
        let height = plan_length_text(drawing, drawing.settings().num(c"ceilingHeight"));
        let metric_area = plan_units(drawing) >= MM;
        let living = area_text(self.living, metric_area);
        let garage = area_text(self.garage, metric_area);
        format!("{system}   |   {floors} {floor}   |   {walls} walls   |   {height} ceilings\nLiving {living}     Garage {garage}").encode_utf16().chain([0]).collect()
    }
}

struct Thumbnail {
    center: V,
    origin: V,
    zoom: f64,
}
impl Thumbnail {
    fn pixel(&self, point: V) -> tagPOINT {
        let q = add(self.center, mul(sub(point, self.origin), self.zoom));
        tagPOINT {
            x: round(clamp(q.x, -100000., 100000.)) as i32,
            y: round(clamp(q.y, -100000., 100000.)) as i32,
        }
    }
    fn vertices(&self, points: &[V], closed: bool) -> Vec<tagPOINT> {
        let mut result = Vec::with_capacity(points.len() + usize::from(closed));
        result.extend(points.iter().map(|&pt| self.pixel(pt)));
        if closed && result.len() >= 2 {
            result.push(result[0]);
        }
        result
    }
}

const fn preview_ink(r: u8, g: u8, b: u8) -> u32 {
    u32::from_le_bytes([r, g, b, 0])
}

impl TemplatePreview {
    fn paint(&self, canvas: &mut SavedDc, bounds: tagRECT) {
        const PAPER: u32 = preview_ink(252, 251, 248);
        const GRID: u32 = preview_ink(231, 227, 218);
        const ROOM: u32 = preview_ink(241, 233, 218);
        const WALL: u32 = preview_ink(52, 50, 45);
        const WINDOW: u32 = preview_ink(169, 212, 239);
        const SITE: [u32; 4] = [
            preview_ink(230, 239, 220),
            preview_ink(217, 214, 207),
            preview_ink(176, 80, 60),
            preview_ink(138, 122, 98),
        ];
        if !canvas.clip(bounds) {
            return;
        }
        canvas.fill(bounds, PAPER);
        let width = bounds.right.saturating_sub(bounds.left);
        let height = bounds.bottom.saturating_sub(bounds.top);
        if width <= 0 || height <= 0 {
            return;
        }
        if !self.area.valid {
            for x in (bounds.left..bounds.right).step_by(12).skip(1) {
                canvas.line(
                    tagPOINT { x, y: bounds.top },
                    tagPOINT {
                        x,
                        y: bounds.bottom,
                    },
                    GRID,
                );
            }
            for y in (bounds.top..bounds.bottom).step_by(12).skip(1) {
                canvas.line(
                    tagPOINT { x: bounds.left, y },
                    tagPOINT { x: bounds.right, y },
                    GRID,
                );
            }
            let caption: &[u16] = match self.metric {
                Some(true) => wide_str!("Empty metric plan"),
                Some(false) => wide_str!("Empty U.S. plan"),
                None => wide_str!("No preview"),
            };
            canvas.transparent();
            canvas.centered(bounds, preview_ink(76, 73, 68), wide_content(caption));
            return;
        }
        let extent = sub(self.area.hi, self.area.lo);
        let map = Thumbnail {
            origin: mul(add(self.area.lo, self.area.hi), 0.5),
            center: v(
                (f64::from(bounds.left) + f64::from(bounds.right)) * 0.5,
                (f64::from(bounds.top) + f64::from(bounds.bottom)) * 0.5,
            ),
            zoom: fmin(
                f64::from(width) / fmax(1., extent.x),
                f64::from(height) / fmax(1., extent.y),
            ) * 0.86,
        };
        for (index, (paths, color)) in self.site.iter().zip(SITE).enumerate() {
            if paths.is_empty() {
                continue;
            }
            if index == 2 {
                if let Some(pen) = Pen::dash_dot(color) {
                    if let Some(mut stroke) = canvas.pen(&pen) {
                        stroke.transparent();
                        for (points, closed) in paths {
                            stroke.line(&map.vertices(points, *closed));
                        }
                        continue;
                    }
                }
            }
            for (points, closed) in paths {
                if index >= 2 {
                    canvas.polyline(&map.vertices(points, *closed), color);
                } else {
                    canvas.polygon(&map.vertices(points, false), color, color);
                }
            }
        }
        for room in &self.rooms {
            canvas.polygon(&map.vertices(room, false), ROOM, ROOM);
        }
        for wall in &self.walls {
            canvas.polygon(&wall.map(|p| map.pixel(p)), WALL, WALL);
        }
        for (opening, window) in &self.openings {
            let color = if *window { WINDOW } else { PAPER };
            canvas.polygon(&opening.map(|p| map.pixel(p)), color, color);
        }
        for &(center, radius) in &self.plants {
            let d = round(clamp(radius * map.zoom, 2., 100000.)) as i32;
            let point = map.pixel(center);
            let rect = tagRECT {
                left: point.x - d,
                top: point.y - d,
                right: point.x + d,
                bottom: point.y + d,
            };
            canvas.ellipse(rect, preview_ink(79, 125, 58), preview_ink(127, 174, 99));
        }
    }
}

/// # Safety
/// The owner and editor must be live on the UI thread. A prompt may
/// dispatch edits to the profile before control returns here.
unsafe fn forget_defaults(h: *mut c_void, metric: bool) {
    let key = saved_field(metric);
    let revision = unsafe {
        inspect_templates(|src| {
            src.profile
                .has(key)
                .then(|| TemplateRevision::capture(src.profile))
        })
    };
    let Some(revision) = revision else {
        return;
    };
    if unsafe {
        native_prompt(
            h,
            wide_ptr!("Forget saved defaults for this unit system?"),
            wide_ptr!("My Defaults"),
            4 | 32 | 256,
        )
    } != 6
        || !unsafe { revision.current() }
    {
        return;
    }
    let Some(mut next) = (unsafe { inspect_templates(|src| src.profile.duplicate()) }) else {
        return;
    };
    next.edit().unset(key);
    if !unsafe { store_templates(next) } {
        unsafe { template_error() };
    }
}

pub(crate) fn template_choices(
    library: PlanRef<'_>,
    profile: PlanRef<'_>,
) -> [InspectorChoices; 2] {
    let mut lists = [json::Owned::empty_array(), json::Owned::empty_array()];
    for entry in library
        .field(c"templates")
        .children()
        .chain(profile.field(c"items").children())
    {
        let plan = entry.field(c"plan");
        if !plan.is_null() && !entry.flag(c"defaultsOnly") {
            lists[usize::from(uses_metric(plan))]
                .edit()
                .append_owned(named_choice(entry.id(), entry.text(c"name")));
        }
    }
    lists.map(InspectorChoices::new)
}

struct PreferenceRequest {
    browse: Option<bool>,
    metric: bool,
    import: bool,
    export: bool,
    forget: bool,
}

struct ProfileChoice {
    metric: bool,
    id: std::ffi::CString,
    name: std::ffi::CString,
}
struct PreferenceReply {
    added: Option<ProfileChoice>,
    saved: bool,
    info: std::ffi::CString,
}

impl PreferenceRequest {
    fn read(changes: PlanRef<'_>, prefs: PlanRef<'_>) -> Self {
        let browse = if changes.flag(c"_browseUS") {
            Some(false)
        } else {
            changes.flag(c"_browseMetric").then_some(true)
        };
        let units = if changes.has(c"newPlanUnits") {
            changes
        } else {
            prefs
        };
        Self {
            browse,
            metric: units.is(c"newPlanUnits", c"metric"),
            import: changes.flag(c"_importMine"),
            export: changes.flag(c"_exportMine"),
            forget: changes.flag(c"_forgetMine"),
        }
    }

    /// # Safety
    /// All nested dialogs must have the same live owner and editor thread.
    /// Test the registration again before continuing an interrupted command.
    unsafe fn run(self, h: *mut c_void, active: impl Fn() -> bool) -> Option<PreferenceReply> {
        let mut added = None;
        if let Some(metric) = self.browse {
            let result = unsafe { read_template(h, TemplateImport::ForUnit(metric)) };
            if !active() {
                return None;
            }
            if let Some(index) = result {
                added = unsafe {
                    inspect_templates(|src| {
                        let entry = src.entry(TemplateSlot::Local(index));
                        (!entry.is_null()).then(|| ProfileChoice {
                            metric,
                            id: entry.id().to_owned(),
                            name: entry.text(c"name").to_owned(),
                        })
                    })
                };
            }
        }
        if self.import {
            unsafe { read_template(h, TemplateImport::MyDefaults) };
            if !active() {
                return None;
            }
        }
        let key = saved_field(self.metric);
        if self.export && unsafe { inspect_templates(|src| src.profile.has(key)) } {
            unsafe { export_defaults(true, self.metric) };
            if !active() {
                return None;
            }
        }
        if self.forget {
            unsafe { forget_defaults(h, self.metric) };
            if !active() {
                return None;
            }
        }
        Some(unsafe {
            inspect_templates(|src| PreferenceReply::new(src.profile, self.metric, added))
        })
    }
}
impl PreferenceReply {
    fn new(profile: PlanRef<'_>, metric: bool, added: Option<ProfileChoice>) -> Self {
        let mine = profile.field(saved_field(metric));
        let saved = !mine.is_null();
        let units = if metric { "Metric" } else { "U.S." };
        let prefix = if saved { "saved " } else { "none saved" };
        let date = mine.text(c"saved").to_bytes();
        let date = String::from_utf8_lossy(&date[..date.len().min(10)]);
        let info = std::ffi::CString::new(format!("{units} plans ({prefix}{date})")).unwrap();
        Self { added, saved, info }
    }
    fn apply(&self, mut changes: PlanEdit<'_>) {
        if let Some(choice) = &self.added {
            changes.set_text(default_field(choice.metric), &choice.id);
        }
        changes.set_text(c"_savedDefaults", &self.info);
    }
}

/// # Safety
/// Forward only a live Preferences edit on the UI thread. Each choice
/// list is owned by both the field and the callback registration.
pub(crate) unsafe fn edit_template_choices(
    h: *mut c_void,
    ui: &InspectorUpdate,
    lists: &[InspectorChoices; 2],
) -> bool {
    let Some(action) = ui.edit(|changes| {
        PreferenceRequest::read(changes.view(), unsafe {
            PlanRef::from_raw(app().prefs.get())
        })
    }) else {
        return false;
    };
    let Some(result) = (unsafe { action.run(h, || ui.active()) }) else {
        return false;
    };
    if let Some(entry) = &result.added {
        if !lists[usize::from(entry.metric)].include(&entry.id, &entry.name) {
            return false;
        }
    }
    if ui.edit(|changes| result.apply(changes)).is_none() {
        return false;
    }
    if let Some(entry) = &result.added {
        ui.refresh(default_field(entry.metric));
    }
    ui.refresh(c"_savedDefaults");
    ui.enable(c"_exportMine", result.saved);
    ui.enable(c"_forgetMine", result.saved);
    ui.active()
}

/// # Safety
/// Native callers lend a live inspector, exclusive changes and two
/// disjoint owned list roots for the complete synchronous call, including
/// nested file dialogs. The pointers must remain valid until it returns.
#[no_mangle]
pub unsafe extern "C" fn template_preferences_edit(
    h: *mut c_void,
    changes: *mut Json,
    lists: *mut *mut Json,
) {
    if !editor_available() || changes.is_null() {
        return;
    }
    // Copy the fixed ABI array without lending the caller's storage across a message.
    let roots = if lists.is_null() {
        [null_mut(); 2]
    } else {
        unsafe { lists.cast::<[*mut Json; 2]>().read() }
    };
    let action = unsafe {
        PreferenceRequest::read(
            PlanRef::from_raw(changes),
            PlanRef::from_raw(app().prefs.get()),
        )
    };
    let Some(result) = (unsafe { action.run(h, || true) }) else {
        return;
    };
    if let Some(entry) = &result.added {
        let mut list = unsafe { PlanEdit::from_raw(roots[usize::from(entry.metric)]) };
        if list.view().find_id(&entry.id).is_null() {
            list.append_owned(named_choice(&entry.id, &entry.name));
        }
    }
    result.apply(unsafe { PlanEdit::from_raw(changes) });
    if let Some(entry) = &result.added {
        unsafe { refresh_inspector_field(h, default_field(entry.metric).as_ptr().cast_mut()) };
    }
    unsafe {
        refresh_inspector_field(h, c"_savedDefaults".as_ptr().cast_mut());
        enable_inspector_field(h, c"_exportMine".as_ptr().cast_mut(), result.saved);
        enable_inspector_field(h, c"_forgetMine".as_ptr().cast_mut(), result.saved);
    }
}

fn saved_field(metric: bool) -> &'static CStr {
    if metric {
        c"metric"
    } else {
        c"imperial"
    }
}

fn defaults_menu(drawing: PlanRef<'_>, profile: PlanRef<'_>, metric: bool) -> ChoicePrompt {
    let current = uses_metric(drawing);
    let mine = profile.field(saved_field(metric));
    let mut rows = vec![
        ListChoice::new(
            c"Save current settings as My Defaults...",
            if current {
                c"Save the open metric plan's settings and wall types."
            } else {
                c"Save the open U.S. plan's settings and wall types."
            },
            0,
            true,
        ),
        ListChoice::new(
            c"Import My Defaults...",
            c"Read a plan or defaults file from another computer.",
            1,
            true,
        ),
        ListChoice::new(
            c"Export current settings...",
            if current {
                c"Save the metric settings without the drawing."
            } else {
                c"Save the U.S. settings without the drawing."
            },
            2,
            true,
        ),
        ListChoice::new(
            c"Reset plan to factory settings...",
            c"Keep the drawing and restore the original settings for this plan's units.",
            3,
            true,
        ),
    ];
    if !mine.is_null() {
        rows.push(ListChoice::new(
            c"Export My Defaults...",
            mine.text(c"saved"),
            4,
            true,
        ));
        rows.push(ListChoice::new(
            c"Forget My Defaults...",
            mine.text(c"saved"),
            5,
            true,
        ));
        if current == metric {
            rows.push(ListChoice::new(
                c"Apply My Defaults to this plan",
                c"Keep the current drawing. Undo restores the previous settings.",
                6,
                true,
            ));
        }
    }
    ChoicePrompt::new(
        if metric {
            wide_str!("My Defaults (Metric)")
        } else {
            wide_str!("My Defaults (U.S.)")
        },
        rows,
        0,
        wide_str!("Continue"),
    )
}

/// # Safety
/// Run on the UI thread with the picker and the editor's current drawing.
/// Never carry a borrow of the library or document into a child dialog.
unsafe fn manage_defaults(window: DialogWindow<'_>, metric: bool) {
    let h = window.handle;
    let (revision, menu) = unsafe {
        inspect_templates(|src| {
            (
                TemplateRevision::capture(src.profile),
                defaults_menu(PlanRef::from_raw(plan()), src.profile, metric),
            )
        })
    };
    let choice = unsafe { menu.show(h) };
    if !window.is_live() || !unsafe { revision.current() } {
        return;
    }
    match choice {
        0 => {
            let snapshot = settings_snapshot(unsafe { PlanRef::from_raw(plan()) });
            unsafe { confirm_save_defaults(h, snapshot, false) };
        }
        1 => {
            unsafe { read_template(h, TemplateImport::MyDefaults) };
        }
        2 | 4 => unsafe { export_defaults(choice == 4, metric) },
        3 | 6 => {
            if choice == 3
                && (unsafe {
                    native_prompt(h,wide_ptr!("Restore factory defaults for this plan's units? Existing objects will stay in the plan."),wide_ptr!("Default Settings"),4|32|256)
                } != 6
                    || !window.is_live()
                    || !unsafe { revision.current() })
            {
                return;
            }
            // SAFETY: the revalidated drawing is distinct from the two
            // read-only source trees. Only change it after confirmation.
            let restored = unsafe {
                restore_settings(
                    PlanEdit::from_raw(plan()),
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(app().templates.get()),
                    choice == 6,
                )
            };
            if restored || choice == 3 {
                unsafe { changed(restored) };
            }
        }
        5 => unsafe { forget_defaults(h, metric) },
        _ => (),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TemplateSlot {
    BuiltIn(i32),
    Local(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TemplateKey {
    slot: TemplateSlot,
    stamp: u64,
}

struct TemplateRow {
    key: TemplateKey,
    label: Vec<u16>,
}

/// Borrow the three live trees only while reading. A modal command or a
/// list notification can replace any of them, including a row at the same index.
#[derive(Clone, Copy)]
struct TemplateSources<'a> {
    library: PlanRef<'a>,
    profile: PlanRef<'a>,
    prefs: PlanRef<'a>,
}

impl<'a> TemplateSources<'a> {
    fn entry(self, slot: TemplateSlot) -> PlanRef<'a> {
        match slot {
            TemplateSlot::BuiltIn(index) => self.library.field(c"templates").at(index),
            TemplateSlot::Local(index) => self.profile.field(c"items").at(index),
        }
    }

    fn key(self, slot: TemplateSlot) -> Option<TemplateKey> {
        let entry = self.entry(slot);
        (!entry.is_null()).then(|| TemplateKey {
            slot,
            stamp: entry.stamp(0),
        })
    }

    fn resolve(self, key: TemplateKey) -> Option<PlanRef<'a>> {
        let entry = self.entry(key.slot);
        (!entry.is_null() && entry.stamp(0) == key.stamp).then_some(entry)
    }

    fn default(self, metric: bool) -> PlanRef<'a> {
        chosen_template(self.library, self.profile, self.prefs, metric)
    }

    fn rows(self, filter: i32, selected: Option<TemplateKey>) -> (Vec<TemplateRow>, Option<usize>) {
        let mut rows = Vec::new();
        let mut first = None;
        let defaults = [self.default(false), self.default(true)];
        let preferred = defaults[usize::from(wants_metric(self.prefs))];
        let slots = (0..self.library.field(c"templates").count())
            .map(TemplateSlot::BuiltIn)
            .chain((0..self.profile.field(c"items").count()).map(TemplateSlot::Local));
        for slot in slots {
            let entry = self.entry(slot);
            let local = matches!(slot, TemplateSlot::Local(_));
            let metric = uses_metric(entry.field(c"plan"));
            if (filter == 1 && metric) || (filter == 2 && !metric) || (filter == 3 && !local) {
                continue;
            }
            let Some(key) = self.key(slot) else {
                continue;
            };
            let mut name = [0u16; 1024];
            write_wide(&mut name, entry.text(c"name"));
            let mut label = if name[0] == 0 {
                wide_content(wide_str!("Unnamed template")).to_vec()
            } else {
                wide_content(&name).to_vec()
            };
            if local {
                label.extend("  (mine)".encode_utf16());
            }
            if entry.same_node(defaults[usize::from(metric)]) {
                label.extend("  *".encode_utf16());
            }
            label.push(0);
            if selected.map_or_else(|| entry.same_node(preferred), |id| id == key) {
                first = Some(rows.len());
            }
            rows.push(TemplateRow { key, label });
        }
        (rows, first)
    }

    fn remove(self, key: TemplateKey) -> Option<(json::Owned, Option<&'static CStr>)> {
        let TemplateSlot::Local(index) = key.slot else {
            return None;
        };
        let entry = self.resolve(key)?;
        let default = default_field(uses_metric(entry.field(c"plan")));
        let reset = self.prefs.is(default, entry.id()).then_some(default);
        let mut next = self.profile.duplicate()?;
        next.edit().field(c"items").take_slot(index)?;
        Some((next, reset))
    }
}

/// # Safety
/// Read the editor's live trees on its thread. The closure must finish
/// before sending messages, mutating the trees or opening another dialog.
unsafe fn inspect_templates<T>(read: impl for<'a> FnOnce(TemplateSources<'a>) -> T) -> T {
    // SAFETY: the closure cannot return a borrowed view of any of these trees.
    read(unsafe {
        TemplateSources {
            library: PlanRef::from_raw(scene_library().data),
            profile: PlanRef::from_raw(app().templates.get()),
            prefs: PlanRef::from_raw(app().prefs.get()),
        }
    })
}

struct TemplateResult {
    plan: json::Owned,
    default: Option<DefaultChoice>,
}

struct TemplateSelection {
    key: TemplateKey,
    settings: json::Owned,
    applied: Option<u64>,
}

impl TemplateSelection {
    fn read(
        &self,
        src: TemplateSources<'_>,
        use_mine: bool,
        make_default: bool,
    ) -> Option<TemplateResult> {
        let entry = src.resolve(self.key)?;
        let saved = src.profile.field(template_units(self.settings.view()));
        let applied = (use_mine && !saved.is_null()).then(|| saved.stamp(0));
        if applied != self.applied {
            return None;
        }
        Some(TemplateResult {
            plan: open_template(entry, src.profile, use_mine)?,
            default: make_default.then(|| DefaultChoice::from_entry(entry)),
        })
    }
}

#[derive(Default)]
struct TemplateDialog {
    layout: DialogLayout,
    rows: Vec<TemplateRow>,
    displayed: Option<TemplateKey>,
    generation: u32,
    selection: Option<TemplateSelection>,
    result: Option<TemplateResult>,
    use_mine: bool,
    make_default: bool,
    drawing: Option<DrawingMark>,
}

// Owner-draw messages can arrive during a list refresh or a nested prompt.
// Keep the immutable picture separate from the state lent to the command.
type TemplatePicture = std::cell::RefCell<std::rc::Rc<TemplatePreview>>;

struct TemplateDetails {
    preview: TemplatePreview,
    selection: Option<TemplateSelection>,
    description: Vec<u16>,
    label: Vec<u16>,
    hint: Vec<u16>,
    default_hint: Vec<u16>,
    local: bool,
    have_mine: bool,
    is_default: bool,
}
impl TemplateDetails {
    /// # Safety
    /// On the editor thread the catalog and preferences must stay live
    /// during preview migration. No messages may be sent until it finishes.
    unsafe fn load(src: TemplateSources<'_>, key: Option<TemplateKey>, use_mine: bool) -> Self {
        let entry = key
            .and_then(|key| src.resolve(key))
            .unwrap_or_else(PlanRef::empty);
        let local = !entry.is_null() && matches!(key.map(|k| k.slot), Some(TemplateSlot::Local(_)));
        let mut description = vec![0u16; 4096];
        write_wide(&mut description, entry.text(c"description"));
        let doc = open_template(entry, src.profile, use_mine)
            .and_then(|data| unsafe { PreviewDocument::load(data) });
        let drawing = doc
            .as_ref()
            .map_or(PlanRef::empty(), PreviewDocument::drawing);
        let preview = TemplatePreview::new(src.library, drawing);
        let label = preview.label(drawing, !entry.is_null());
        let metric = preview.metric.unwrap_or(false);
        let is_default = !entry.is_null() && entry.same_node(src.default(metric));
        let mine = if drawing.is_null() {
            PlanRef::empty()
        } else {
            src.profile.field(template_units(drawing))
        };
        let have_mine = !mine.is_null();
        let selection = key
            .filter(|_| !drawing.is_null())
            .map(|key| TemplateSelection {
                key,
                settings: settings_snapshot(drawing),
                applied: (use_mine && have_mine).then(|| mine.stamp(0)),
            });
        let mut date = [0u16; 32];
        write_wide(&mut date, mine.text(c"saved"));
        date[10] = 0;
        let mut hint = "Start with My Defaults".encode_utf16().collect::<Vec<_>>();
        if !have_mine {
            hint.extend(" (none saved for these units)".encode_utf16());
        } else if date[0] != 0 {
            hint.extend(" saved on ".encode_utf16());
            hint.extend_from_slice(wide_content(&date));
        }
        hint.push(0);
        let action = if is_default {
            "Default template"
        } else {
            "Set as default"
        };
        let unit = if metric { "metric" } else { "U.S." };
        let default_hint = format!("{action} for new {unit} plans")
            .encode_utf16()
            .chain([0])
            .collect();
        Self {
            preview,
            selection,
            description,
            label,
            hint,
            default_hint,
            local,
            have_mine,
            is_default,
        }
    }
}

impl TemplateDialog {
    fn selected(&self, list: TextList<'_>) -> Option<TemplateKey> {
        let index = list.selected(self.generation, self.rows.len())?;
        Some(self.rows.get(index)?.key)
    }

    fn filters(window: DialogWindow<'_>) {
        let groups: [&[u16]; 4] = [
            wide_str!("All templates"),
            wide_str!("U.S. units"),
            wide_str!("Metric units"),
            wide_str!("My templates"),
        ];
        window.combo(10, groups, 0);
    }

    /// # Safety
    /// A live template dialog and its standard string list are required.
    /// Never retain a tree view across a control update.
    unsafe fn refill(
        &mut self,
        window: DialogWindow<'_>,
        list: TextList<'_>,
        picture: &TemplatePicture,
        selected: Option<TemplateKey>,
    ) {
        let Some(filter) = window.combo_index(10) else {
            return;
        };
        let (rows, first) = unsafe { inspect_templates(|src| src.rows(filter, selected)) };
        self.generation = self.generation.wrapping_add(1);
        self.rows = rows;
        self.make_default = false;
        if list
            .refill(
                self.rows.iter().map(|row| row.label.as_slice()),
                self.generation,
                first,
            )
            .is_none()
        {
            self.rows.clear();
        }
        unsafe { self.refresh(window, list, picture) };
    }

    /// # Safety
    /// Called on the editor thread with the same live resource as refill.
    unsafe fn refresh(
        &mut self,
        window: DialogWindow<'_>,
        list: TextList<'_>,
        picture: &TemplatePicture,
    ) {
        let key = self.selected(list);
        if !window.is_live() {
            return;
        }
        let details =
            unsafe { inspect_templates(|src| TemplateDetails::load(src, key, self.use_mine)) };
        self.selection = details.selection;
        self.displayed = key;
        picture.replace(std::rc::Rc::new(details.preview));
        let valid = self.selection.is_some();
        window.child_text(20, &details.hint);
        window.child_text(21, &details.default_hint);
        window.check(20, self.use_mine && details.have_mine);
        window.check(21, self.make_default || details.is_default);
        window.enable_child(20, details.have_mine);
        window.enable_child(21, valid && !details.is_default);
        for id in [16, 23, 1] {
            window.enable_child(id, valid);
        }
        for id in [17, 19] {
            window.enable_child(id, details.local);
        }
        window.child_text(13, &details.label);
        window.child_text(14, &details.description);
        window.invalidate_child(12);
    }

    /// # Safety
    /// Use the current editor profile and its matching template dialog.
    unsafe fn delete(
        &mut self,
        window: DialogWindow<'_>,
        list: TextList<'_>,
        picture: &TemplatePicture,
        key: TemplateKey,
    ) {
        if !matches!(key.slot, TemplateSlot::Local(_)) {
            return;
        }
        let Some(revision) = (unsafe {
            inspect_templates(|src| {
                src.resolve(key)
                    .map(|_| TemplateRevision::capture(src.profile))
            })
        }) else {
            return;
        };
        // The prompt may change the profile, drawing, list selection or window.
        if unsafe {
            native_prompt(
                window.handle,
                wide_ptr!("Delete this template from the local library?"),
                wide_ptr!("Plan Templates"),
                4 | 32 | 256,
            )
        } != 6
            || !window.is_live()
            || self.selected(list) != Some(key)
            || !unsafe { revision.current() }
        {
            return;
        }
        let Some((next, reset)) = (unsafe { inspect_templates(|src| src.remove(key)) }) else {
            return;
        };
        if !unsafe { store_templates(next) } {
            unsafe { template_error() };
            return;
        }
        if let Some(field) = reset {
            unsafe { PlanEdit::from_raw(app().prefs.get()) }.unset(field);
            unsafe { preferences_save() };
        }
        unsafe { self.refill(window, list, picture, None) };
    }

    /// # Safety
    /// Only process commands from dialog 219 on the editor thread.
    unsafe fn edited(
        &mut self,
        window: DialogWindow<'_>,
        list: TextList<'_>,
        picture: &TemplatePicture,
        control: i32,
        edit: EditedTemplate,
    ) {
        if !window.is_live() {
            return;
        }
        let slot = TemplateSlot::Local(edit.index);
        if edit.start {
            let plan = unsafe {
                inspect_templates(|src| open_template(src.entry(slot), PlanRef::empty(), false))
            };
            if let Some(plan) = plan {
                self.result = Some(TemplateResult {
                    plan,
                    default: None,
                });
                window.end(true);
            }
        } else {
            let key = unsafe { inspect_templates(|src| src.key(slot)) };
            if control != 17 {
                Self::filters(window);
            }
            unsafe { self.refill(window, list, picture, key) };
        }
    }

    /// # Safety
    /// The callback must have the original message from resource 219.
    /// The editor and catalog stay live, but individual rows can change.
    unsafe fn message(
        &mut self,
        window: DialogWindow<'_>,
        msg: u32,
        wp: u64,
        lp: i64,
        picture: &TemplatePicture,
    ) -> i64 {
        let h = window.handle;
        if unsafe { resize_dialog(h, self.layout, msg, wp, lp) } {
            return 1;
        }
        if !matches!(msg, 272 | 273) {
            return 0;
        }
        if msg == 273 && wp & 65535 == 2 {
            window.end(false);
            return 1;
        }
        // SAFETY: the unsorted Unicode list in resource 219 owns its strings.
        let Some(list) = (unsafe { TextList::attach(window, 11) }) else {
            return 0;
        };
        if msg == 272 {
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

            self.layout = unsafe { dialog_layout(h, &anchors) };
            Self::filters(window);
            unsafe { self.refill(window, list, picture, None) };
            window.focus_edit(11, false);
            return 0;
        }
        let control = (wp & 65535) as i32;
        let event = ((wp >> 16) & 65535) as i32;
        let key = self.selected(list);
        if !window.is_live() || self.drawing.is_some_and(|mark| !mark.same_drawing()) {
            return 0;
        }
        let selected = key.filter(|&k| Some(k) == self.displayed);
        match control {
            10 if event == 1 => unsafe { self.refill(window, list, picture, key) },
            11 if event == 1 => {
                self.make_default = false;
                unsafe { self.refresh(window, list, picture) };
            }
            20 => {
                self.use_mine = window.checked(20);
                unsafe { self.refresh(window, list, picture) };
            }
            21 => self.make_default = window.checked(21),
            1 | 11 if control == 1 || event == 2 => {
                let Some(shown) = self.selection.as_ref().filter(|s| Some(s.key) == selected)
                else {
                    return 0;
                };
                self.result = unsafe {
                    inspect_templates(|src| shown.read(src, self.use_mine, self.make_default))
                };
                if self.result.is_some() {
                    window.end(true);
                } else {
                    unsafe { self.refill(window, list, picture, key) };
                }
            }
            15 | 17 | 18 => {
                let added = match control {
                    15 => unsafe { read_template(h, TemplateImport::Library) }.map(|index| {
                        EditedTemplate {
                            index,
                            start: false,
                        }
                    }),
                    17 if selected.is_some() => unsafe { edit_template(h, selected) },
                    18 => unsafe { edit_template(h, None) },
                    _ => None,
                };
                if let Some(edit) = added {
                    unsafe { self.edited(window, list, picture, control, edit) };
                }
            }
            16 => {
                let file = unsafe {
                    inspect_templates(|src| {
                        Some(TemplateExport::new(
                            src.library,
                            src.resolve(selected?)?,
                            false,
                        ))
                    })
                };
                if let Some(file) = file {
                    unsafe { file.save() };
                }
            }
            19 => {
                if let Some(key) = selected {
                    unsafe { self.delete(window, list, picture, key) };
                }
            }
            22 => {
                let metric = unsafe {
                    inspect_templates(|src| {
                        selected.and_then(|k| src.resolve(k)).map_or_else(
                            || wants_metric(src.prefs),
                            |entry| uses_metric(entry.field(c"plan")),
                        )
                    })
                };
                unsafe { manage_defaults(window, metric) };
                if window.is_live() {
                    unsafe { self.refresh(window, list, picture) };
                }
            }
            23 => {
                let Some(shown) = self.selection.as_ref().filter(|s| Some(s.key) == selected)
                else {
                    return 0;
                };
                let settings = unsafe {
                    inspect_templates(|src| {
                        let entry = src.resolve(shown.key)?;
                        if shown.applied.is_some() {
                            // Import the original settings, even when the thumbnail
                            // is showing this user's saved defaults.
                            let plan = open_template(entry, PlanRef::empty(), false)?;
                            let doc = PreviewDocument::load(plan)?;
                            Some(settings_snapshot(doc.drawing()))
                        } else {
                            shown.settings.view().duplicate()
                        }
                    })
                };
                if let Some(settings) = settings {
                    unsafe { import_options(h, settings) };
                }
            }
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// Use the UI thread's live main window, drawing and template profile.
unsafe fn templates() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    let dialog = TemplateDialog {
        drawing: DrawingMark::capture(),
        use_mine: unsafe {
            inspect_templates(|src| src.prefs.field(c"templates").option(c"useMyDefaults", true))
        },
        ..Default::default()
    };
    let slot = Rc::new(Cell::new(Some(dialog)));
    let callback = slot.clone();
    let picture = RefCell::new(Rc::new(TemplatePreview::default()));
    // SAFETY: the registration owns its state. A nested message can repaint
    // the last complete picture but cannot start a second command.
    let result = unsafe {
        run_dialog(app().main.get(), 219, move |window, msg, wp, lp| {
            if msg == 43 && wp == 12 {
                // WM_DRAWITEM lends the record and DC only for this message.
                let Some(item) = (lp as *const tagDRAWITEMSTRUCT).as_ref().copied() else {
                    return 0;
                };
                // Offscreen callers can identify the preview by control ID
                // alone. A supplied window must match this dialog's child.
                if item.CtlID != 12
                    || (!item.hwndItem.is_null() && item.hwndItem != GetDlgItem(window.handle, 12))
                {
                    return 0;
                }
                let preview = Rc::clone(&picture.borrow());
                if let Some(mut canvas) = SavedDc::save(item.hDC) {
                    preview.paint(&mut canvas, item.rcItem);
                }
                return 1;
            }
            let Some(mut state) = callback.take() else {
                return 0;
            };
            let handled = state.message(window, msg, wp, lp, &picture);
            callback.set(Some(state));
            handled
        })
    };
    if result != 1 {
        return;
    }
    let Some(dialog) = slot.take() else {
        return;
    };
    if dialog.drawing.is_some_and(|mark| !mark.same_drawing()) {
        return;
    }
    let Some(selected) = dialog.result else {
        return;
    };
    // install_plan consumes the detached drawing on success or cancellation.
    if unsafe { install_plan(selected.plan.into_raw(), wide_ptr!(""), false) } {
        if let Some(choice) = selected.default {
            unsafe { choice.save() };
        }
    }
}

/// # Safety
/// Call on the editor thread with the live main window, current drawing,
/// preferences and template library. The host must support modal dialogs.
#[no_mangle]
pub unsafe extern "C" fn template_command(cmd: i32) {
    if !on_editor_thread() {
        return;
    }
    let owner = app().main.get();
    match cmd {
        USER_TEMPLATES => unsafe { templates() },
        SAVE_TEMPLATE => {
            let Some(edit) = (unsafe { edit_template(owner, None) }) else {
                return;
            };
            if edit.start {
                let entry = unsafe { PlanRef::from_raw(app().templates.get()) }
                    .field(c"items")
                    .at(edit.index);
                if let Some(data) = open_template(entry, PlanRef::empty(), false) {
                    unsafe { install_plan(data.into_raw(), wide_ptr!(""), false) };
                }
            }
        }
        SAVE_DEFAULTS => {
            let draft = settings_snapshot(unsafe { PlanRef::from_raw(plan()) });
            unsafe { confirm_save_defaults(owner, draft, false) };
        }
        IMPORT_DEFAULTS => {
            unsafe { read_template(owner, TemplateImport::Settings) };
        }
        _ => (),
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;
    fn profile(value: &[u8]) -> json::Owned {
        json::Owned::from_bytes(value).unwrap()
    }

    #[test]
    fn picker_separates_local_rows_from_built_ins_and_filters_by_units() {
        let library=profile(br#"{"templates":[{"id":"blank","name":"Standard","plan":{}},{"id":"blank-metric","name":"Metric","plan":{"units":"metric"}}]}"#);
        let local = profile(br#"{"items":[{"id":"user:1","name":"My Plan","plan":{}}]}"#);
        let prefs = profile(br#"{"defaultTemplate":"user:1","newPlanUnits":"imperial"}"#);
        let src = TemplateSources {
            library: library.view(),
            profile: local.view(),
            prefs: prefs.view(),
        };
        let (rows, first) = src.rows(0, None);
        assert_eq!(first, Some(2));
        let labels = rows
            .iter()
            .map(|row| String::from_utf16(wide_content(&row.label)).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["Standard", "Metric  *", "My Plan  (mine)  *"]);
        assert!(src.remove(rows[0].key).is_none());
        assert_eq!(src.rows(1, Some(rows[2].key)).1, Some(1));
        assert_eq!(src.rows(2, None).0.len(), 1);
        assert_eq!(src.rows(3, None).0[0].key, rows[2].key);
        let (deleted, field) = src.remove(rows[2].key).unwrap();
        assert_eq!(field, Some(c"defaultTemplate"));
        assert_eq!(deleted.view().field(c"items").count(), 0);
        assert_eq!(local.view().field(c"items").count(), 1);
    }

    #[test]
    fn picker_rechecks_the_content_of_reused_slots_and_saved_settings() {
        let mut local=profile(br#"{"items":[{"id":"user:1","plan":{"settings":{"ceilingHeight":96}}}],"imperial":{"settings":{"ceilingHeight":110}}}"#);
        fn src(profile: PlanRef<'_>) -> TemplateSources<'_> {
            TemplateSources {
                library: PlanRef::empty(),
                prefs: PlanRef::empty(),
                profile,
            }
        }
        let mut saved = local.view().duplicate().unwrap();
        let initial = src(saved.view());
        let key = initial.key(TemplateSlot::Local(0)).unwrap();
        let selection = TemplateSelection {
            key,
            settings: settings_snapshot(initial.entry(key.slot).field(c"plan")),
            applied: Some(initial.profile.field(c"imperial").stamp(0)),
        };
        let result = selection.read(initial, true, true).unwrap();
        assert!(result.default.is_some());
        local
            .edit()
            .field(c"imperial")
            .field(c"settings")
            .set_number(c"ceilingHeight", 120.);
        assert!(selection.read(src(local.view()), true, false).is_none());
        local
            .edit()
            .field(c"items")
            .at(0)
            .set_text(c"name", c"Replacement");
        assert!(src(local.view()).remove(key).is_none());
        assert!(src(local.view()).resolve(key).is_none());
        saved.edit().unset(c"items");
        assert_eq!(result.plan.view().settings().num(c"ceilingHeight"), 110.);
    }

    #[test]
    fn template_names_ignore_surrounding_space_without_splitting_utf8() {
        assert_eq!(
            simplify_name(c"\t New\x0b  House \n").as_c_str(),
            c"New House"
        );
        assert!(simplify_name(c"\x0c \r\n").is_empty());
        let label = std::ffi::CString::new("屋".repeat(342)).unwrap();
        let name = simplify_name(&label);
        assert_eq!(name.to_str().unwrap().chars().count(), 340);
        let mut list = json::Owned::empty_array();
        list.edit().append_object().set_text(c"name", &name);
        let second = imported_name(&name, list.view());
        assert!(second.to_str().unwrap().ends_with(" (2)"));
        assert_eq!(second.to_bytes().len(), 1021);
        list.edit().append_object().set_text(c"name", &second);
        assert!(imported_name(&name, list.view())
            .to_str()
            .unwrap()
            .ends_with(" (3)"));
    }

    #[test]
    fn template_titles_follow_the_last_extension_with_valid_windows_text() {
        for (path, expected) in [
            (r"C:\Plans\Site.v3.house", c"Site.v3"),
            ("folder/.hidden", c".hidden"),
            ("Décor", c"Décor"),
            ("x/", c""),
        ] {
            let path = DrawingPath::new(&path.encode_utf16().collect::<Vec<_>>()).unwrap();
            assert_eq!(base_name(&path).as_c_str(), expected);
        }
        let invalid = DrawingPath::new(&[0xd800, 65]).unwrap();
        assert!(base_name(&invalid).is_empty());
    }

    #[test]
    fn an_import_snapshot_owns_its_settings_and_omits_geometry() {
        let mut source=profile(br#"{"units":"metric","walls":[1],"settings":{"floorThickness":16},"layerSets":[{}],"wallTypes":[{}]}"#);
        let draft = settings_snapshot(source.view());
        source.edit().unset(c"settings");
        assert_eq!(draft.view().settings().num(c"floorThickness"), 16.);
        assert_eq!(draft.view().field(c"layerSets").count(), 1);
        assert_eq!(draft.view().field(c"wallTypes").count(), 1);
        assert!(!draft.view().has(c"walls"));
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
