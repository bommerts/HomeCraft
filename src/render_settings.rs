use crate::*;
static COMMANDS: [i32; 9] = [
    SHADED, LINE_MODE, R_PBR, CLAY, R_GLASS, R_TECH, R_WATER, R_HAND, R_DUO,
];
const MODES: [&std::ffi::CStr; 9] = [
    c"standard",
    c"lines",
    c"pbr",
    c"clay",
    c"glass",
    c"technical",
    c"watercolor",
    c"handdrawn",
    c"duotone",
];
const TAB_NAMES: [&std::ffi::CStr; 8] = [
    c"plan",
    c"overview",
    c"camera",
    c"framing",
    c"front",
    c"side",
    c"isometric",
    c"floor",
];
fn render_class(cam: PlanRef<'_>) -> &'static std::ffi::CStr {
    if cam.has(c"section") || cam.is(c"view", c"elevation") {
        c"elevation"
    } else if cam.is(c"view", c"camera") || cam.is(c"view", c"walk") {
        c"camera"
    } else {
        c"overview"
    }
}

fn slot_name() -> std::borrow::Cow<'static, std::ffi::CStr> {
    use std::borrow::Cow;
    let slot = view_live();
    if slot > 0 {
        return Cow::Owned(tab_key(slot));
    }
    let n = app().view.get().saturating_sub(PLAN_VIEW);
    Cow::Borrowed(if n > 0 {
        TAB_NAMES.get(n as usize).copied().unwrap_or(c"overview")
    } else {
        c"overview"
    })
}

fn mode_index(key: &std::ffi::CStr) -> i32 {
    MODES
        .iter()
        .position(|&mode| mode == key)
        .map_or(-1, |i| i as i32)
}

pub(crate) fn mode_command(options: PlanRef<'_>) -> i32 {
    COMMANDS
        .get(mode_index(options.text(c"technique")) as usize)
        .copied()
        .unwrap_or(SHADED)
}

/// # Safety
/// Supply a readable settings tree or null for the default mode.
#[no_mangle]
pub unsafe extern "C" fn render_mode(o: *mut Json) -> i32 {
    mode_command(unsafe { PlanRef::from_raw(o) })
}

const RANGES: [(&std::ffi::CStr, f64, f64); 40] = [
    (c"clouds", 0.0, 1.0),
    (c"exposure", 0.05, 8.0),
    (c"aoIntensity", 0.0, 2.0),
    (c"bloomStrength", 0.0, 3.0),
    (c"fStop", 0.5, 64.0),
    (c"focusDistance", 0.0, 100000.0),
    (c"interiorAmbient", 0.0, 3.0),
    (c"daytimeAmbient", 0.0, 3.0),
    (c"nighttimeAmbient", 0.0, 3.0),
    (c"shadowIntensity", 0.0, 1.0),
    (c"lineWidth", 0.5, 6.0),
    (c"glassOpacity", 0.0, 1.0),
    (c"warmBlend", 0.0, 1.0),
    (c"coolBlend", 0.0, 1.0),
    (c"watercolorEdges", 0.0, 3.0),
    (c"watercolorGrain", 0.0, 3.0),
    (c"watercolorBleed", 0.0, 3.0),
    (c"hdThickness", 0.5, 6.0),
    (c"hdExtend", 0.0, 48.0),
    (c"hdAmplitude", 0.0, 6.0),
    (c"hdFrequency", 0.0, 6.0),
    (c"duoDesaturation", 0.0, 1.0),
    (c"duoTone", 0.0, 1.0),
    (c"ptBounces", 1.0, 20.0),
    (c"ptTransBounces", 1.0, 30.0),
    (c"ptMaxSamples", 1.0, 100000.0),
    (c"ptEnvironment", 0.0, 10.0),
    (c"ptNightEnvironment", 0.0, 10.0),
    (c"hue", -180., 180.0),
    (c"saturation", 0.0, 2.0),
    (c"brightness", 0.0, 2.0),
    (c"depthStart", 0.0, 100000.0),
    (c"depthEnd", 0.0, 100000.0),
    (c"depthOpacity", 0.0, 1.0),
    (c"sliceXPos", 0.0, 1000000.0),
    (c"sliceYPos", 0.0, 1000000.0),
    (c"sliceZPos", 0.0, 1000000.0),
    (c"sunIntensity", 0.0, 4.0),
    (c"sunTilt", -90., 90.0),
    (c"moonElevation", 1.0, 90.0),
];
#[no_mangle]
pub extern "C" fn degrees360(value: f64) -> f64 {
    return fmod(360.0f64 + fmod(value, 360.0f64), 360.0f64);
}

fn sanitize_render(mut settings: PlanEdit<'_>, library: PlanRef<'_>) {
    if settings.view().kind() != OBJECT {
        return;
    }
    let defaults = library.property(c"render.settings");
    for default in defaults.children() {
        let Some(key) = default.key() else {
            continue;
        };
        let value = settings.view().field(key);
        if value.is_null() {
            continue;
        }
        if value.kind() != default.kind()
            || (value.kind() == NUMBER && !value.scalar_number().is_finite())
            || (default.as_text().to_bytes().starts_with(b"#")
                && parse_color(value.as_text().to_bytes(), false).is_none())
        {
            settings.copy_value(key, default);
        }
    }
    if settings.view().has(c"technique") && mode_index(settings.view().text(c"technique")) < 0 {
        settings.set_text(c"technique", c"standard");
    }
    if settings.view().has(c"backgroundColor")
        && parse_color(settings.view().text(c"backgroundColor").to_bytes(), false).is_none()
    {
        settings.set_text(c"backgroundColor", c"");
    }
    if settings.view().has(c"toneMapping")
        && !matches!(
            settings.view().text(c"toneMapping").to_bytes(),
            b"aces" | b"hable" | b"neutral" | b"agx"
        )
    {
        settings.set_text(c"toneMapping", c"aces");
    }
    if !settings.view().has(c"backdrop") && settings.view().has(c"sky") {
        settings.set_text(
            c"backdrop",
            if settings.view().flag(c"sky") {
                c"sky"
            } else {
                c"color"
            },
        );
    }
    if settings.view().has(c"backdrop") {
        if !matches!(
            settings.view().text(c"backdrop").to_bytes(),
            b"image" | b"color" | b"sky"
        ) {
            settings.set_text(c"backdrop", c"sky");
        }
        settings.set_flag(c"sky", settings.view().is(c"backdrop", c"sky"));
    }
    for (key, min, max) in RANGES {
        let mut field = settings.field(key);
        if field.view().kind() != NUMBER {
            continue;
        }
        let value = clamp(field.view().scalar_number(), min, max);
        let integral = matches!(
            key.to_bytes(),
            b"ptBounces" | b"ptTransBounces" | b"ptMaxSamples"
        );
        field.update_scalar(if integral { value.round() } else { value });
    }
    if settings.view().has(c"depthEnd")
        && settings.view().num(c"depthEnd") < settings.view().num(c"depthStart")
    {
        settings.set_number(c"depthEnd", settings.view().num(c"depthStart"));
    }
    if settings.view().has(c"sunMode") && !settings.view().is(c"sunMode", c"fixed") {
        settings.set_text(c"sunMode", c"time");
    }
    if settings.view().has(c"sunSource") && !settings.view().is(c"sunSource", c"angle") {
        settings.set_text(c"sunSource", c"generic");
    }
    if settings.view().has(c"sunDirection") {
        settings.set_number(
            c"sunDirection",
            degrees360(settings.view().num(c"sunDirection") + 180.) - 180.,
        );
    }
    if settings.view().has(c"moonAzimuth") {
        let angle = settings.view().num(c"moonAzimuth");
        settings.set_number(
            c"moonAzimuth",
            if angle < 0. { -1. } else { degrees360(angle) },
        );
    }
    if settings.view().has(c"backdropRotation") {
        settings.set_number(
            c"backdropRotation",
            degrees360(settings.view().num(c"backdropRotation")),
        );
    }
    for key in [c"sliceXFrom", c"sliceYFrom"] {
        if settings.view().has(key) {
            settings.set_number(
                key,
                if settings.view().num(key) < 0. {
                    -1.
                } else {
                    1.
                },
            );
        }
    }
}

/// # Safety
/// The caller lends a writable settings object separate from the
/// editor's catalog or the render worker's frozen catalog.
#[no_mangle]
pub unsafe extern "C" fn render_sanitize(o: *mut Json) {
    if o.is_null() {
        return;
    }
    let library = if editor_available() || rendering_copy() {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    sanitize_render(unsafe { PlanEdit::from_raw(o) }, library);
}

fn known_options(mut settings: PlanEdit<'_>, library: PlanRef<'_>, defaults: bool) {
    let schema = library.property(c"render.settings");
    if schema.count() != 0 {
        settings.retain_fields(|key| {
            (defaults && key == c"techniques")
                || (schema.has(key) && (defaults || key != c"nightLights"))
        });
    }
    if settings.view().has(c"techniques") && settings.view().field(c"techniques").kind() != OBJECT {
        settings.unset(c"techniques");
    } else {
        let types = library.property(c"render.techniques");
        let mut techniques = settings.field(c"techniques");
        for index in (0..techniques.view().count()).rev() {
            let value = techniques.view().at(index);
            if mode_index(value.as_text()) < 0
                || (types.count() != 0 && !value.key().is_some_and(|key| types.has(key)))
            {
                techniques.remove(index);
            }
        }
    }
    sanitize_render(settings, library);
}

/// A saved camera has its own rendering options. Keep the overrides
/// attached to surviving cameras when repairing a loaded plan or an edit.
pub(crate) fn repair_render_settings(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    loading: bool,
) {
    if drawing.view().has(c"rendering") && drawing.view().field(c"rendering").kind() != OBJECT {
        drawing.unset(c"rendering");
    }
    if loading {
        let mut settings = drawing.field(c"rendering");
        known_options(settings.reborrow(), library, true);
        if settings.view().has(c"technique") && !settings.view().has(c"techniques") {
            let mode = settings.view().text(c"technique").to_owned();
            let mut types = settings.ensure_object(c"techniques");
            for kind in [c"camera", c"overview", c"elevation"] {
                types.set_text(kind, &mode);
            }
        }
        if drawing.view().has(c"renderBackdrops")
            && drawing.view().field(c"renderBackdrops").kind() != ARRAY
        {
            drawing.unset(c"renderBackdrops");
        } else {
            drawing
                .field(c"renderBackdrops")
                .retain_rows(|b| !b.id().is_empty() && !b.text(c"src").is_empty());
        }
    }
    if drawing.view().has(c"renderViews") && drawing.view().field(c"renderViews").kind() != OBJECT {
        drawing.unset(c"renderViews");
        return;
    }
    let (mut views, cameras) = drawing.field_with(c"renderViews", c"cameras");
    for index in (0..views.view().count()).rev() {
        let item = views.view().at(index);
        if item.kind() != OBJECT || !item.key().is_some_and(|id| cameras.id_index(id).is_some()) {
            views.remove(index);
        } else if loading {
            known_options(views.at(index), library, false);
        }
    }
}

/// # Safety
/// Supply an exclusively writable plan. Its rendering settings are
/// independent from the read-only embedded catalog.
#[no_mangle]
pub unsafe extern "C" fn normalize_render(p: *mut Json, loading: bool) {
    let library = if loading && (editor_available() || rendering_copy()) {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    repair_render_settings(library, unsafe { PlanEdit::from_raw(p) }, loading);
}

#[test]
fn rendering_repair_preserves_camera_overrides_and_filters_only_on_load() {
    let library=json::Owned::from_bytes(br##"{"render":{"settings":{"technique":"standard","sunColor":"#abcdef","exposure":1,"nightLights":true},"techniques":{"camera":"standard"}}}"##).unwrap();
    let mut plan=json::Owned::from_bytes(br#"{"cameras":[{"id":"view"}],"renderViews":{"view":{"sunColor":"bad","nightLights":false,"rogue":1},"old":{"technique":"lines"}},"rendering":{"technique":"clay","exposure":42,"nightLights":false},"renderBackdrops":[{},{"id":"ok","src":"data"}]}"#).unwrap();
    repair_render_settings(library.view(), plan.edit(), false);
    let views = plan.view().field(c"renderViews");
    assert!(!views.has(c"old"));
    assert!(views.field(c"view").has(c"rogue"));
    assert_eq!(plan.view().field(c"renderBackdrops").count(), 2);
    repair_render_settings(library.view(), plan.edit(), true);
    let view = plan.view().field(c"renderViews").field(c"view");
    assert_eq!(view.count(), 1);
    assert_eq!(view.text(c"sunColor"), c"#abcdef");
    let render = plan.view().field(c"rendering");
    assert_eq!(render.num(c"exposure"), 8.);
    assert!(render.field(c"techniques").is(c"camera", c"clay"));
    assert!(!render.flag(c"nightLights"));
    assert_eq!(plan.view().field(c"renderBackdrops").count(), 1);
}

#[test]
fn rendering_options_wrap_angles_and_reject_bad_color_and_mode_names() {
    let mut fields=json::Owned::from_bytes(br##"{"sunDirection":540,"moonAzimuth":-30,"backdropRotation":-1,"backgroundColor":"#fff","technique":"none","toneMapping":"invalid","depthStart":50,"depthEnd":20,"ptBounces":3.5,"sky":false,"sliceYFrom":0}"##).unwrap();
    sanitize_render(fields.edit(), PlanRef::empty());
    let v = fields.view();
    assert_eq!(v.num(c"sunDirection"), -180.);
    assert_eq!(v.num(c"moonAzimuth"), -1.);
    assert_eq!(v.num(c"backdropRotation"), 359.);
    assert!(v.text(c"backgroundColor").is_empty());
    assert_eq!(mode_command(v), SHADED);
    assert!(v.is(c"toneMapping", c"aces"));
    assert_eq!(v.num(c"depthEnd"), 50.);
    assert_eq!(v.num(c"ptBounces"), 4.);
    assert!(v.is(c"backdrop", c"color"));
    assert_eq!(v.num(c"sliceYFrom"), 1.);
}

use std::cell::RefCell;
use std::rc::{Rc, Weak};

thread_local! {
    // Only a live owner can update a modal preview. Nested dialogs suspend
    // the previous owner. Resetting a view revokes the entire chain.
    static PREVIEW_OWNER: RefCell<Option<Weak<()>>> = const { RefCell::new(None) };
}

pub(crate) fn preview_in_use() -> bool {
    PREVIEW_OWNER.with_borrow(Option::is_some)
}

/// # Safety
/// The editor lends its preview root exclusively. This slot always owns
/// either an independent JSON root or null, never a child of a tab.
pub(crate) unsafe fn exchange_render_preview(next: Option<json::Owned>) -> Option<json::Owned> {
    let old = app()
        .render_preview
        .replace(next.map_or(null_mut(), json::Owned::into_raw));
    // SAFETY: replacement detached the old root without any callbacks.
    unsafe { json::Owned::take_root(old) }
}

/// # Safety
/// Called during an editor reset with exclusive use of the preview slot.
pub(crate) unsafe fn cancel_render_preview() {
    PREVIEW_OWNER.set(None);
    unsafe {
        exchange_render_preview(None);
    }
}

/// A temporary drawing can reset or edit the preview and tabs. Keep the
/// suspended roots in the editor snapshot and give the drawing private
/// copies. The backup also suspends any live dialog's update permission.
pub(crate) struct RenderBackup(Option<Weak<()>>);
impl RenderBackup {
    /// # Safety
    /// Only after saving both original pointers. The snapshot must put
    /// them back immediately after discard, before calling any other code.
    pub(crate) unsafe fn suspend() -> Self {
        // SAFETY: snapshot creation has exclusive access to both roots.
        let private = |root| {
            unsafe { PlanRef::from_raw(root) }
                .duplicate()
                .map_or(null_mut(), json::Owned::into_raw)
        };
        let preview = private(app().render_preview.get());
        let tabs = private(app().render_tabs.get());
        app().render_preview.set(preview);
        app().render_tabs.set(tabs);
        Self(PREVIEW_OWNER.take())
    }
    /// # Safety
    /// Restore in stack order with exclusive access to the temporary roots.
    pub(crate) unsafe fn discard(&mut self) {
        // SAFETY: both temporary slots contain independently owned roots.
        unsafe {
            exchange_render_preview(None);
            json::Owned::take_root(app().render_tabs.take());
        }
        PREVIEW_OWNER.set(self.0.take());
    }
}

/// # Safety
/// For an isolated camera output only. Its tabs and preview are private.
pub(crate) unsafe fn use_camera_tab(slot: Option<i32>) {
    let tabs = unsafe { json::Owned::take_root(app().render_tabs.take()) };
    let preview = slot.and_then(|id| tabs.as_ref()?.view().field(&tab_key(id)).duplicate());
    unsafe {
        exchange_render_preview(preview);
    }
}

fn tab_key(id: i32) -> std::ffi::CString {
    std::ffi::CString::new(format!("tab{id}")).expect("decimal tab ID")
}

#[must_use]
pub(crate) struct RenderPreview {
    id: Rc<()>,
    parent: Option<Weak<()>>,
    previous: Option<json::Owned>,
    drawing: Option<DrawingMark>,
    view: ViewMark,
}

impl RenderPreview {
    /// # Safety
    /// Use only in a synchronous modal editor operation. The host may
    /// inspect the preview, but may only release it via the reset paths.
    pub(crate) unsafe fn begin() -> Self {
        let id = Rc::new(());
        let parent = PREVIEW_OWNER.replace(Some(Rc::downgrade(&id)));
        Self {
            id,
            parent,
            previous: unsafe { exchange_render_preview(None) },
            drawing: DrawingMark::capture(),
            view: ViewMark::capture(),
        }
    }
    fn owns_slot(&self) -> bool {
        PREVIEW_OWNER.with_borrow(|owner| {
            owner
                .as_ref()
                .is_some_and(|w| std::ptr::eq(w.as_ptr(), Rc::as_ptr(&self.id)))
        })
    }
    pub(crate) fn current(&self) -> bool {
        self.owns_slot() && self.view.current() && self.drawing == DrawingMark::capture()
    }
    pub(crate) fn update(&self, next: json::Owned) -> bool {
        if !self.current() {
            return false;
        }
        // SAFETY: only this modal owner can exchange the independent
        // root. No reference or writable field survives a callback.
        let current = unsafe { PlanRef::from_raw(app().render_preview.get()) };
        if same_data(current, next.view()) {
            return false;
        }
        unsafe {
            exchange_render_preview(Some(next));
        }
        true
    }
    pub(crate) fn finish(self) -> Option<json::Owned> {
        if !self.current() {
            return None;
        }
        // SAFETY: move the current patch to the caller before Drop puts
        // the suspended preview back in the slot.
        unsafe { exchange_render_preview(None) }
    }
}

impl Drop for RenderPreview {
    fn drop(&mut self) {
        if !self.owns_slot() {
            return;
        }
        let restore = self.current() && self.parent.as_ref().is_none_or(|w| w.strong_count() != 0);
        if restore {
            PREVIEW_OWNER.set(self.parent.take());
            // SAFETY: this owner still controls both independent roots.
            unsafe {
                exchange_render_preview(self.previous.take());
            }
        } else {
            // SAFETY: no other owner has taken the active slot. Never
            // revive either preview after a tab or drawing replacement.
            unsafe {
                cancel_render_preview();
            }
        }
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    fn options(n: i32) -> json::Owned {
        let mut patch = json::Owned::empty_object();
        patch.edit().set_number(c"lineWidth", n as f64);
        patch
    }
    #[test]
    fn modal_previews_can_nest_and_reset_without_reviving_an_old_owner() {
        with_test_editor(|| {
            // SAFETY: the current test owns this editor and its detached
            // settings. The inner scope runs synchronously.
            let outer = unsafe { RenderPreview::begin() };
            assert!(outer.update(options(1)));
            let original = app().render_preview.get();
            let child = unsafe { RenderPreview::begin() };
            assert!(!outer.update(options(7)));
            assert!(child.update(options(2)));
            assert!(!child.update(options(2)));
            assert_eq!(child.finish().unwrap().view().num(c"lineWidth"), 2.);
            assert_eq!(app().render_preview.get(), original);
            assert!(outer.current());
            let child = unsafe { RenderPreview::begin() };
            assert!(child.update(options(3)));
            unsafe {
                cancel_render_preview();
            }
            let fresh = unsafe { RenderPreview::begin() };
            assert!(fresh.update(options(4)));
            assert!(child.finish().is_none());
            assert!(outer.finish().is_none());
            assert_eq!(fresh.finish().unwrap().view().num(c"lineWidth"), 4.);
            assert!(app().render_preview.get().is_null() && !preview_in_use());
        })
    }

    #[test]
    fn output_cleanup_keeps_the_live_preview_and_tab_unchanged() {
        with_test_editor(|| {
            let mut tabs = json::Owned::empty_object();
            tabs.edit()
                .ensure_object(c"tab3")
                .set_text(c"technique", c"clay");
            let original = tabs.into_raw();
            app().render_tabs.set(original);
            // SAFETY: the synchronous render suspends the test editor.
            let dialog = unsafe { RenderPreview::begin() };
            assert!(dialog.update(options(1)));
            let before = app().render_preview.get();
            {
                let _saved = unsafe { EditorSnapshot::save() };
                assert_ne!(app().render_tabs.get(), original);
                assert_ne!(app().render_preview.get(), before);
                assert!(!dialog.current());
                unsafe {
                    use_camera_tab(Some(3));
                }
                assert!(app().render_tabs.get().is_null());
                let patch = unsafe { exchange_render_preview(None) }.unwrap();
                assert!(patch.view().is(c"technique", c"clay"));
                unsafe {
                    exchange_render_preview(Some(patch));
                    cancel_render_preview();
                }
            }
            assert_eq!(app().render_tabs.get(), original);
            assert_eq!(app().render_preview.get(), before);
            assert_eq!(dialog.finish().unwrap().view().num(c"lineWidth"), 1.);
            let tabs = unsafe { json::Owned::take_root(app().render_tabs.take()) }.unwrap();
            assert!(tabs.view().field(c"tab3").is(c"technique", c"clay"));
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn render_reset() {
    preview_stop();
    clear_backdrop();
    effects_reset();
    drop(app().render_tabs.take());
    cancel_render_preview();
}

fn effective_render_settings(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    camera: PlanRef<'_>,
    tab: PlanRef<'_>,
    preview: PlanRef<'_>,
) -> json::Owned {
    let mut result = library
        .property(c"render.settings")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let mut out = result.edit();
    let rendering = drawing.field(c"rendering");
    out.merge_from(rendering);
    let types = rendering.field(c"techniques");
    let mode = types.text(render_class(camera));
    if mode_index(mode) >= 0 {
        out.set_text(c"technique", mode);
    } else if !types.is_null() {
        out.set_text(c"technique", c"standard");
    }
    if camera.has(c"shadows") || camera.has(c"section") {
        out.set_flag(c"shadows", camera.flag(c"shadows"));
    }
    if camera.has(c"sunlight") {
        out.set_flag(c"sunlight", camera.flag(c"sunlight"));
    }
    if camera.has(c"hideFacing") {
        out.set_flag(c"hideFacingWalls", camera.flag(c"hideFacing"));
    }
    let custom = if camera.id().is_empty() {
        tab
    } else {
        drawing.field(c"renderViews").field(camera.id())
    };
    out.merge_from(custom);
    out.merge_from(preview);
    out.set_flag(c"nightLights", rendering.option(c"nightLights", true));
    if out.view().is(c"sunSource", c"angle")
        && drawing
            .field(c"sunAngles")
            .find_id(out.view().text(c"sunAngleId"))
            .is_null()
    {
        out.set_text(c"sunSource", c"generic");
    }
    sanitize_render(out.reborrow(), library);
    if camera.is(c"kind", c"orthographic") && out.view().is(c"technique", c"pbr") {
        out.set_text(c"technique", c"standard");
    }
    result
}

/// # Safety
/// The editor or the current render job must keep its catalog readable.
/// Only the exact active view may inherit temporary preview settings.
pub(crate) unsafe fn render_settings_for(drawing: PlanRef<'_>, camera: PlanRef<'_>) -> json::Owned {
    let library = if editor_available() || rendering_copy() {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    let active = editor_available()
        && !rendering_copy()
        && drawing.as_ptr().cast_mut() == plan()
        && camera.as_ptr().cast_mut() == app().lens.get();
    let (tab, preview) = if active {
        // SAFETY: no callbacks occur during this synchronous read. No
        // borrowed view escapes the independent result.
        let tabs = unsafe { PlanRef::from_raw(app().render_tabs.get()) };
        (tabs.field(&slot_name()), unsafe {
            PlanRef::from_raw(app().render_preview.get())
        })
    } else {
        (PlanRef::empty(), PlanRef::empty())
    };
    effective_render_settings(library, drawing, camera, tab, preview)
}

/// # Safety
/// Called on the editor thread with a live plan and camera, or an
/// untitled view with no camera.
pub(crate) unsafe fn active_render_settings() -> json::Owned {
    unsafe {
        render_settings_for(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    }
}

/// # Safety
/// The drawing and camera are borrowed for this call. The caller takes
/// ownership of the independent settings tree.
#[no_mangle]
pub unsafe extern "C" fn render_options(p: *mut Json, camera: *mut Json) -> *mut Json {
    unsafe { render_settings_for(PlanRef::from_raw(p), PlanRef::from_raw(camera)) }.into_raw()
}

const CAMERA_FIELDS: [(&std::ffi::CStr, &std::ffi::CStr); 3] = [
    (c"shadows", c"shadows"),
    (c"sunlight", c"sunlight"),
    (c"hideFacing", c"hideFacingWalls"),
];

fn camera_look(mut draft: PlanEdit<'_>, options: PlanRef<'_>) {
    for (field, key) in CAMERA_FIELDS {
        draft.set_flag(field, options.flag(key));
    }
}

fn remove_look_overrides(mut view: PlanEdit<'_>, edited: [bool; 3]) {
    for ((_, key), changed) in CAMERA_FIELDS.into_iter().zip(edited) {
        if changed {
            view.unset(key);
        }
    }
}

// The specification shows the effective view. Only an explicit edit
// replaces an override. Editing a position leaves lighting untouched.
/// # Safety
/// The editor lends its camera, and either a writable draft or readable
/// changes. The camera and changes may refer to the active drawing.
#[no_mangle]
pub unsafe extern "C" fn render_specification(
    camera: *mut Json,
    draft: *mut Json,
    changes: *mut Json,
) {
    if !editor_available() {
        return;
    }
    let lens = if unsafe { PlanRef::from_raw(camera) }.id().is_empty() {
        app().lens.get()
    } else {
        camera
    };
    if changes.is_null() {
        let options =
            unsafe { render_settings_for(PlanRef::from_raw(plan()), PlanRef::from_raw(lens)) };
        camera_look(unsafe { PlanEdit::from_raw(draft) }, options.view());
    } else {
        let changes = unsafe { PlanRef::from_raw(changes) };
        let edited = CAMERA_FIELDS.map(|(field, _)| changes.has(field));
        let id = unsafe { PlanRef::from_raw(lens) }.id().to_owned();
        // No borrowed keys or field references survive the mutation.
        if !id.is_empty() {
            let view = unsafe { PlanEdit::from_raw(plan()) }
                .into_field(c"renderViews")
                .into_field(&id);
            remove_look_overrides(view, edited);
        } else if lens == app().lens.get() {
            let tab =
                unsafe { PlanEdit::from_raw(app().render_tabs.get()) }.into_field(&slot_name());
            remove_look_overrides(tab, edited);
        }
    }
}

pub(crate) fn copy_camera_look(
    mut drawing: PlanEdit<'_>,
    dest: &std::ffi::CStr,
    source: &std::ffi::CStr,
    tab: PlanRef<'_>,
) {
    if dest.is_empty() {
        return;
    }
    let settings = if source.is_empty() {
        tab
    } else {
        drawing.view().field(c"renderViews").field(source)
    };
    if settings.count() == 0 {
        return;
    }
    if let Some(owned) = settings.duplicate() {
        drawing.ensure_object(c"renderViews").replace(dest, owned);
    }
}

/// # Safety
/// Supply a live writable drawing and readable cameras. Capture their
/// names before editing since either row may belong to the drawing.
#[no_mangle]
pub unsafe extern "C" fn render_copy_camera(p: *mut Json, dest: *mut Json, source: *mut Json) {
    let to = unsafe { PlanRef::from_raw(dest) }.id().to_owned();
    let from = unsafe { PlanRef::from_raw(source) }.id().to_owned();
    let tab = if editor_available() && p == plan() && source == app().lens.get() && from.is_empty()
    {
        unsafe { PlanRef::from_raw(app().render_tabs.get()) }.field(&slot_name())
    } else {
        PlanRef::empty()
    };
    copy_camera_look(unsafe { PlanEdit::from_raw(p) }, &to, &from, tab);
}

fn global_render_field(key: &std::ffi::CStr) -> bool {
    matches!(key.to_bytes(), b"nightLights" | b"techniques")
}

/// Return whether this patch changed the drawing. Unsaved view changes
/// belong to their tab and must stay out of plan history.
fn install_render_patch(
    mut drawing: PlanEdit<'_>,
    mut tabs: PlanEdit<'_>,
    tab: &std::ffi::CStr,
    saved: Option<&std::ffi::CStr>,
    patch: PlanRef<'_>,
) -> bool {
    let mut edited = false;
    for value in patch.children() {
        let Some(key) = value.key() else {
            continue;
        };
        if global_render_field(key) {
            let mut settings = drawing.ensure_object(c"rendering");
            if key == c"techniques" {
                settings.ensure_object(key).merge_from(value);
            } else {
                settings.copy_value(key, value);
            }
            edited = true;
        } else if let Some(camera) = saved {
            drawing
                .ensure_object(c"renderViews")
                .ensure_object(camera)
                .copy_value(key, value);
            edited = true;
        } else {
            tabs.ensure_object(tab).copy_value(key, value);
        }
    }
    edited
}

/// # Safety
/// Called on the editor thread. The sanitized patch is detached from
/// the current document, render tabs, and every editor-owned preview.
unsafe fn publish_render_change(patch: PlanRef<'_>) {
    let saved = {
        // SAFETY: copy the key before any plan field or tab is changed.
        let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
        let cameras = unsafe { PlanRef::from_raw(plan()) }.field(c"cameras");
        (!lens.id().is_empty() && !cameras.find_id(lens.id()).is_null())
            .then(|| lens.id().to_owned())
    };
    if saved.is_none()
        && app().render_tabs.get().is_null()
        && patch
            .children()
            .any(|v| v.key().is_some_and(|key| !global_render_field(key)))
    {
        app()
            .render_tabs
            .set(json::Owned::empty_object().into_raw());
    }
    let tab = slot_name();
    // SAFETY: plan and render_tabs are distinct owned roots on this
    // editor. Both edits end before any native notification is sent.
    let edited = install_render_patch(
        unsafe { PlanEdit::from_raw(plan()) },
        unsafe { PlanEdit::from_raw(app().render_tabs.get()) },
        &tab,
        saved.as_deref(),
        patch,
    );
    app().rebuild.set(true);
    if edited {
        unsafe {
            changed(true);
        }
    } else {
        unsafe {
            update_ui();
            redraw();
        }
    }
}

/// # Safety
/// The active editor and its catalog must be live on this thread.
pub(crate) unsafe fn change_render_settings(mut patch: json::Owned) {
    if !on_editor_thread() || patch.view().kind() != OBJECT || patch.view().count() == 0 {
        return;
    }
    known_options(
        patch.edit(),
        unsafe { PlanRef::from_raw(scene_library().data) },
        true,
    );
    unsafe {
        publish_render_change(patch.view());
    }
}

/// # Safety
/// The caller lends a writable settings object on the editor thread.
/// The native API also leaves the normalized edits in that object.
#[no_mangle]
pub unsafe extern "C" fn render_change(patch: *mut Json) {
    if !on_editor_thread() {
        return;
    }
    let mut patch = unsafe { PlanEdit::from_raw(patch) };
    if patch.view().kind() != OBJECT || patch.view().count() == 0 {
        return;
    }
    known_options(
        patch.reborrow(),
        unsafe { PlanRef::from_raw(scene_library().data) },
        true,
    );
    // The native input can be a view inside the drawing. Clone before
    // updating its parent or dispatching any editor notifications.
    if let Some(snapshot) = patch.into_view().duplicate() {
        unsafe {
            publish_render_change(snapshot.view());
        }
    }
}

#[test]
fn saved_camera_and_unsaved_tab_changes_have_separate_destinations() {
    let mut drawing = json::Owned::empty_object();
    let mut tabs = json::Owned::empty_object();
    let patch = json::Owned::from_bytes(br#"{"shadows":true,"technique":"clay"}"#).unwrap();
    assert!(!install_render_patch(
        drawing.edit(),
        tabs.edit(),
        c"tab4",
        None,
        patch.view()
    ));
    assert_eq!(drawing.view().count(), 0);
    assert!(tabs.view().field(c"tab4").flag(c"shadows"));
    let patch = json::Owned::from_bytes(
        br#"{"shadows":false,"nightLights":true,"techniques":{"camera":"pbr"}}"#,
    )
    .unwrap();
    assert!(install_render_patch(
        drawing.edit(),
        tabs.edit(),
        c"tab4",
        Some(c"portrait"),
        patch.view()
    ));
    let saved = drawing.view().field(c"renderViews").field(c"portrait");
    assert!(!saved.flag(c"shadows") && saved.has(c"shadows"));
    assert!(!saved.has(c"nightLights") && !saved.has(c"techniques"));
    let defaults = drawing.view().field(c"rendering");
    assert!(defaults.flag(c"nightLights") && defaults.field(c"techniques").is(c"camera", c"pbr"));
    assert!(tabs.view().field(c"tab4").flag(c"shadows"));
}

#[derive(Clone, Copy)]
pub(crate) struct Sunlight {
    pub(crate) direction: V3,
    pub(crate) tint: V3,
    pub(crate) state: i32,
    disable_shadows: bool,
}

impl Sunlight {
    pub(crate) fn apply(self, mut options: PlanEdit<'_>) {
        if self.disable_shadows {
            options.set_flag(c"shadows", false);
        }
    }
}

/// A study overrides both the position and the named source. Scene
/// workers use the location captured with their own render settings.
pub(crate) fn sunlight(
    drawing: PlanRef<'_>,
    options: PlanRef<'_>,
    forward: V3,
    preview: PlanRef<'_>,
) -> Sunlight {
    let location = options.field(c"_location");
    let site = if location.is_null() {
        drawing.settings()
    } else {
        location
    };
    let angle = if preview.is_null() && options.is(c"sunSource", c"angle") {
        drawing
            .field(c"sunAngles")
            .find_id(options.text(c"sunAngleId"))
    } else {
        PlanRef::empty()
    };
    let north = site.num(c"northAngle");
    let direction = if !angle.is_null() || !preview.is_null() {
        sun_vector(
            solar_position(site, if angle.is_null() { preview } else { angle }),
            north,
        )
    } else if options.flag(c"sunFollowsCamera") {
        let (x, z) = (-forward.x, -forward.z);
        let a = if hypot(x, z) > 0.0001 {
            atan2(x, z) + 0.5
        } else {
            0.5
        };
        V3 {
            x: sin(a) * cos(0.7),
            y: sin(0.7),
            z: cos(a) * cos(0.7),
        }
    } else if options.is(c"sunMode", c"fixed") {
        let t = options.num(c"sunTilt") * std::f64::consts::PI / 180.;
        let d = options.num(c"sunDirection") * std::f64::consts::PI / 180.;
        V3 {
            x: -cos(t) * cos(d),
            y: -sin(t),
            z: cos(t) * sin(d),
        }
    } else {
        sun_vector(solar_position(site, site.field(c"sun")), north)
    };
    let (color, intensity) = if angle.is_null() {
        (
            options.text(c"sunColor"),
            options.number(c"sunIntensity", 1.),
        )
    } else {
        (angle.text(c"color"), angle.number(c"intensity", 1.))
    };
    let rgb = parse_color(color.to_bytes(), true).unwrap_or(0xffffff);
    let tint = times(
        V3 {
            x: f64::from(rgb >> 16),
            y: f64::from((rgb >> 8) & 255),
            z: f64::from(rgb & 255),
        },
        intensity / 255.,
    );
    let state = if preview.is_null() && !options.option(c"sunlight", true) {
        -1
    } else {
        i32::from(direction.y > 0.)
    };
    Sunlight {
        direction,
        tint,
        state,
        disable_shadows: !angle.is_null() && !angle.option(c"castsShadows", true),
    }
}

/// # Safety
/// Both trees must be live or null. The options may be edited once the
/// calculation releases its input views.
pub(crate) unsafe fn scene_sun(options: *mut Json, p: *mut Json, forward: V3) -> Sunlight {
    let drawing = unsafe { PlanRef::from_raw(p) };
    let settings = unsafe { PlanRef::from_raw(options) };
    let light = if !rendering_copy() && p == plan() && !settings.has(c"_location") {
        study_sun(drawing, settings, forward)
    } else {
        sunlight(drawing, settings, forward, PlanRef::empty())
    };
    light.apply(unsafe { PlanEdit::from_raw(options) });
    light
}

/// # Safety
/// See scene_sun. Non-null output pointers must address writable V3 records.
#[no_mangle]
pub unsafe extern "C" fn render_sun(
    o: *mut Json,
    p: *mut Json,
    forward: V3,
    dir: *mut V3,
    tint: *mut V3,
) -> i32 {
    let light = unsafe { scene_sun(o, p, forward) };
    if !dir.is_null() {
        unsafe { dir.write(light.direction) }
    }
    if !tint.is_null() {
        unsafe { tint.write(light.tint) }
    }
    light.state
}

#[no_mangle]
pub unsafe extern "C" fn save_picture(
    path: *mut u16,
    pixels: *mut u8,
    w: i32,
    h: i32,
    options: *mut Json,
) -> bool {
    if (path.is_null()
        || (*path) == 0
        || pixels.is_null()
        || w < 1
        || h < 1
        || w > 16384
        || h > 16384
        || (w as usize) * (h as usize) > 64000000usize)
    {
        return false;
    }
    let mut out: FileOutput = FileOutput::default();
    let f: *mut c_void = begin_output(&raw mut out, path);
    return !f.is_null()
        && (end_output(&raw mut out, encode_pixels(f, pixels, w, h, options)) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn render_image(path: *mut u16, w: i32, h: i32) -> bool {
    return capture_picture(path, w, h, null_mut::<Json>());
}

const BACKDROP_FILTER:&str="Backdrop images\0*.png;*.jpg;*.jpeg;*.webp;*.hdr;*.tif;*.tiff;*.gif;*.bmp\0Radiance panoramas\0*.hdr\0All files\0*.*\0";
const BACKDROP_LIMIT: i32 = 64;
const BACKDROP_BYTES: usize = 16 * 1024 * 1024;

fn read_backdrop(path: &DrawingPath) -> Option<json::Owned> {
    if path.has_extension(".hdr") {
        panorama_from_file(path)
    } else {
        Some(picture_from_file(path, 2048, false)?.0)
    }
}

struct BackdropChoice {
    id: std::ffi::CString,
    spherical: bool,
}

impl BackdropChoice {
    fn from_asset(asset: PlanRef<'_>) -> Self {
        Self {
            id: asset.id().to_owned(),
            spherical: asset.flag(c"spherical"),
        }
    }
    fn apply(&self, mut settings: PlanEdit<'_>) {
        settings.set_text(c"backdrop", c"image");
        settings.set_text(c"backdropImage", &self.id);
        settings.set_flag(c"backdropSpherical", self.spherical);
    }
}

fn add_backdrop(mut drawing: PlanEdit<'_>, image: PlanRef<'_>) -> Option<BackdropChoice> {
    let data = image.text(c"dataUrl");
    let assets = drawing.view().field(c"renderBackdrops");
    if data.is_empty() || (!assets.is_null() && assets.kind() != ARRAY) {
        return None;
    }
    let mut bytes = data.count_bytes();
    for asset in assets.children() {
        let src = asset.text(c"src");
        if data == src {
            return Some(BackdropChoice::from_asset(asset));
        }
        bytes = bytes.checked_add(src.count_bytes())?;
    }
    if assets.count() >= BACKDROP_LIMIT || bytes > BACKDROP_BYTES {
        return None;
    }
    let title = image.text(c"name").to_bytes();
    let title = &title[..title.len().min(1023)];
    let end = title
        .iter()
        .rposition(|&b| b == b'.')
        .filter(|&i| i > 0)
        .unwrap_or(title.len());
    let title = std::ffi::CString::new(&title[..end]).ok()?;
    let hdr = image.flag(c"hdr");
    let sphere = hdr || (image.num(c"width") / image.num(c"height") - 2.).abs() < 0.05;
    let mut asset = drawing.append_entity(c"renderBackdrops", None);
    if asset.view().is_null() {
        return None;
    }
    asset.set_text(c"name", &title);
    asset.set_text(c"src", data);
    asset.set_flag(c"spherical", sphere);
    if hdr {
        asset.set_flag(c"hdr", true);
    }
    Some(BackdropChoice::from_asset(asset.view()))
}

/// # Safety
/// The caller lends a terminated path and live writable drawing and
/// settings objects. Settings may be a child of the supplied drawing.
#[no_mangle]
pub unsafe extern "C" fn render_import(p: *mut Json, path: *mut u16, o: *mut Json) -> bool {
    if p.is_null() || o.is_null() {
        return false;
    }
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let _busy = EditorGuard::enter();
    let Some(image) = read_backdrop(&path) else {
        return false;
    };
    // Finish the parent edit and copy the asset ID before borrowing the
    // settings object. Appending a row never replaces an existing child.
    let Some(choice) = add_backdrop(unsafe { PlanEdit::from_raw(p) }, image.view()) else {
        return false;
    };
    choice.apply(unsafe { PlanEdit::from_raw(o) });
    true
}

fn clear_image_use(mut settings: PlanEdit<'_>, key: &std::ffi::CStr) {
    if !settings.view().is(c"backdropImage", key) {
        return;
    }
    settings.set_text(c"backdropImage", c"");
    if settings.view().is(c"backdrop", c"image") {
        settings.set_text(c"backdrop", c"sky");
        settings.set_flag(c"sky", true);
    }
}

fn clear_view_images(mut views: PlanEdit<'_>, key: &std::ffi::CStr) {
    for index in 0..views.view().count() {
        clear_image_use(views.at(index), key);
    }
}

fn discard_backdrop(mut drawing: PlanEdit<'_>, key: &std::ffi::CStr) -> bool {
    let assets = drawing.view().field(c"renderBackdrops");
    let Some(index) = assets.id_index(key) else {
        return false;
    };
    clear_image_use(drawing.field(c"rendering"), key);
    clear_view_images(drawing.field(c"renderViews"), key);
    drawing.field(c"renderBackdrops").remove(index);
    true
}

/// # Safety
/// Supply a live drawing and terminated asset key. For the active drawing
/// call on its editor thread with exclusive access to the render settings.
#[no_mangle]
pub unsafe extern "C" fn remove_backdrop(p: *mut Json, key: *mut i8) -> bool {
    if key.is_null() || p.is_null() {
        return false;
    }
    // The key can belong to the deleted asset or a field that is cleared.
    let name = unsafe { std::ffi::CStr::from_ptr(key) }.to_owned();
    if !discard_backdrop(unsafe { PlanEdit::from_raw(p) }, &name) {
        return false;
    }
    if on_editor_thread() && p == plan() {
        clear_view_images(
            unsafe { PlanEdit::from_raw(app().render_tabs.get()) },
            &name,
        );
        clear_backdrop();
    }
    true
}

/// # Safety
/// Initiated from the main editor on its window thread. Dialog callbacks
/// and Windows codecs can both dispatch nested messages.
unsafe fn choose_backdrop() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let Some(path) = (unsafe { choose_file(&[], false, "", BACKDROP_FILTER) }) else {
        return;
    };
    if !mark.current() || !view.current() {
        return;
    }
    let image = {
        let _busy = EditorGuard::enter();
        read_backdrop(&path)
    };
    if !mark.current() || !view.current() {
        return;
    }
    let Some(choice) = image.as_ref().and_then(|image| {
        // SAFETY: the checked document is current and the image is an
        // independent tree. This edit makes no calls into window code.
        add_backdrop(unsafe { PlanEdit::from_raw(plan()) }, image.view())
    }) else {
        unsafe {
            notice(wide_ptr!("Could not import the backdrop. Check the image and the 16 MB total backdrop limit."));
        }
        return;
    };
    let mut patch = json::Owned::empty_object();
    choice.apply(patch.edit());
    if app().view.get() == PLAN_VIEW {
        unsafe {
            show_view(ORBIT_VIEW);
        }
    }
    if mark.current() {
        unsafe {
            change_render_settings(patch);
        }
        if mark.same_drawing() {
            unsafe {
                changed(true);
            }
        }
    }
}

#[cfg(test)]
mod backdrop_tests {
    use super::*;

    fn example() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"name":"Ridge.high.png","width":20,"height":10,"dataUrl":"image-data"}"#,
        )
        .unwrap()
    }

    #[test]
    fn backdrops_reuse_data_and_clear_only_the_views_using_it() {
        let mut drawing = json::Owned::empty_object();
        let image = example();
        let choice = add_backdrop(drawing.edit(), image.view()).unwrap();
        assert!(choice.spherical);
        let second = add_backdrop(drawing.edit(), image.view()).unwrap();
        assert_eq!(choice.id, second.id);
        let assets = drawing.view().field(c"renderBackdrops");
        assert_eq!(assets.count(), 1);
        assert_eq!(assets.at(0).text(c"name"), c"Ridge.high");
        choice.apply(drawing.edit().ensure_object(c"rendering"));
        choice.apply(
            drawing
                .edit()
                .ensure_object(c"renderViews")
                .ensure_object(c"camera"),
        );
        drawing
            .edit()
            .field(c"renderViews")
            .ensure_object(c"other")
            .set_text(c"backdropImage", c"lake");
        assert!(discard_backdrop(drawing.edit(), &choice.id));
        assert!(!discard_backdrop(drawing.edit(), &choice.id));
        assert!(drawing.view().field(c"rendering").flag(c"sky"));
        let views = drawing.view().field(c"renderViews");
        assert!(views.field(c"camera").is(c"backdrop", c"sky"));
        assert!(views.field(c"other").is(c"backdropImage", c"lake"));
    }

    #[test]
    fn full_backdrop_lists_can_reuse_an_image_but_cannot_grow() {
        let mut drawing = json::Owned::empty_object();
        let mut image = example();
        image.edit().set_flag(c"hdr", true);
        image.edit().set_number(c"width", 15.);
        let choice = add_backdrop(drawing.edit(), image.view()).unwrap();
        assert!(choice.spherical);
        for _ in 1..BACKDROP_LIMIT {
            drawing.edit().append_entity(c"renderBackdrops", None);
        }
        assert!(add_backdrop(drawing.edit(), image.view()).is_some());
        image.edit().set_text(c"dataUrl", c"new-image");
        let before = drawing.view().stamp(0);
        assert!(add_backdrop(drawing.edit(), image.view()).is_none());
        assert_eq!(before, drawing.view().stamp(0));
        let mut malformed = json::Owned::from_bytes(br#"{"renderBackdrops":false}"#).unwrap();
        let before = malformed.view().stamp(0);
        assert!(add_backdrop(malformed.edit(), image.view()).is_none());
        assert_eq!(before, malformed.view().stamp(0));
    }
}

unsafe fn prepare_render_edit(patch: *mut Json, defaults: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let key: *mut i8 = if i != 0 {
                    c"_reverseY".as_ptr().cast_mut()
                } else {
                    c"_reverseX".as_ptr().cast_mut()
                };
                if !get(patch, key).is_null() {
                    setnum(
                        patch,
                        if i != 0 {
                            c"sliceYFrom".as_ptr().cast_mut()
                        } else {
                            c"sliceXFrom".as_ptr().cast_mut()
                        },
                        (if (flag(patch, key) as i32) != 0 {
                            (-1i32)
                        } else {
                            1
                        }) as f64,
                    );
                    unset(patch, key);
                }
            }
            i += 1;
        }
    }
    if (is(
        patch,
        c"sunSource".as_ptr().cast_mut(),
        c"angle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (*text(patch, c"sunAngleId".as_ptr().cast_mut())) == 0
    {
        setstr(
            patch,
            c"sunAngleId".as_ptr().cast_mut(),
            text(defaults, c"sunAngleId".as_ptr().cast_mut()),
        );
    }
    if (is(
        patch,
        c"backdrop".as_ptr().cast_mut(),
        c"image".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (*text(patch, c"backdropImage".as_ptr().cast_mut())) == 0
        && (*text(defaults, c"backdropImage".as_ptr().cast_mut())) == 0
    {
        let asset: *mut Json = at(get(plan(), c"renderBackdrops".as_ptr().cast_mut()), 0);
        if !asset.is_null() {
            setstr(patch, c"backdropImage".as_ptr().cast_mut(), id(asset));
        }
    }
    if (*text(patch, c"backdropImage".as_ptr().cast_mut())) != 0 {
        let image: *mut Json = find_id(
            get(plan(), c"renderBackdrops".as_ptr().cast_mut()),
            text(patch, c"backdropImage".as_ptr().cast_mut()),
        );
        if get(patch, c"backdrop".as_ptr().cast_mut()).is_null() {
            setstr(
                patch,
                c"backdrop".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            );
        }
        if get(patch, c"backdropSpherical".as_ptr().cast_mut()).is_null() {
            setbool(
                patch,
                c"backdropSpherical".as_ptr().cast_mut(),
                flag(image, c"spherical".as_ptr().cast_mut()),
            );
        }
    }
    if flag(patch, c"_timeColor".as_ptr().cast_mut()) {
        setstr(
            patch,
            c"backgroundColor".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        );
    }
    unset(patch, c"_timeColor".as_ptr().cast_mut());
    render_sanitize(patch);
}

const panel_fields: &[[*mut i8; 15]; 10] = &[
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"interiorAmbient".as_ptr().cast_mut();
        values[2] = c"daytimeAmbient".as_ptr().cast_mut();
        values[3] = c"nighttimeAmbient".as_ptr().cast_mut();
        values[4] = c"handDrawnOnTop".as_ptr().cast_mut();
        values[5] = c"exposure".as_ptr().cast_mut();
        values[6] = c"toneMapping".as_ptr().cast_mut();
        values[7] = c"ao".as_ptr().cast_mut();
        values[8] = c"aoIntensity".as_ptr().cast_mut();
        values[9] = c"bloom".as_ptr().cast_mut();
        values[10] = c"bloomStrength".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"shadowIntensity".as_ptr().cast_mut();
        values[2] = c"shadingContrast".as_ptr().cast_mut();
        values[3] = c"lineWidth".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"autoExposure".as_ptr().cast_mut();
        values[1] = c"exposure".as_ptr().cast_mut();
        values[2] = c"toneMapping".as_ptr().cast_mut();
        values[3] = c"ptBounces".as_ptr().cast_mut();
        values[4] = c"ptTransBounces".as_ptr().cast_mut();
        values[5] = c"ptMaxSamples".as_ptr().cast_mut();
        values[6] = c"ptDenoise".as_ptr().cast_mut();
        values[7] = c"ptEnvironment".as_ptr().cast_mut();
        values[8] = c"ptNightEnvironment".as_ptr().cast_mut();
        values[9] = c"ptOnlyBackdrop".as_ptr().cast_mut();
        values[10] = c"hue".as_ptr().cast_mut();
        values[11] = c"saturation".as_ptr().cast_mut();
        values[12] = c"brightness".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"clayColor".as_ptr().cast_mut();
        values[1] = c"clayUseMaterial".as_ptr().cast_mut();
        values[2] = c"opaqueGlass".as_ptr().cast_mut();
        values[3] = c"aoIntensity".as_ptr().cast_mut();
        values[4] = c"exposure".as_ptr().cast_mut();
        values[5] = c"toneMapping".as_ptr().cast_mut();
        values[6] = c"handDrawnOnTop".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"glassColor".as_ptr().cast_mut();
        values[1] = c"glassOpacity".as_ptr().cast_mut();
        values[2] = c"lineWidth".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"warmColor".as_ptr().cast_mut();
        values[2] = c"coolColor".as_ptr().cast_mut();
        values[3] = c"warmBlend".as_ptr().cast_mut();
        values[4] = c"coolBlend".as_ptr().cast_mut();
        values[5] = c"shadowIntensity".as_ptr().cast_mut();
        values[6] = c"lineWidth".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"watercolorBleed".as_ptr().cast_mut();
        values[2] = c"watercolorGrain".as_ptr().cast_mut();
        values[3] = c"watercolorEdges".as_ptr().cast_mut();
        values[4] = c"handDrawnOnTop".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"hdColor".as_ptr().cast_mut();
        values[2] = c"hdThickness".as_ptr().cast_mut();
        values[3] = c"hdExtend".as_ptr().cast_mut();
        values[4] = c"hdAmplitude".as_ptr().cast_mut();
        values[5] = c"hdFrequency".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"opaqueGlass".as_ptr().cast_mut();
        values[1] = c"duoLight".as_ptr().cast_mut();
        values[2] = c"duoDark".as_ptr().cast_mut();
        values[3] = c"duoDesaturation".as_ptr().cast_mut();
        values[4] = c"duoTone".as_ptr().cast_mut();
        values[5] = c"handDrawnOnTop".as_ptr().cast_mut();
        values
    },
    {
        let mut values = [null_mut::<i8>(); 15];
        values[0] = c"sunIntensity".as_ptr().cast_mut();
        values[1] = c"sunColor".as_ptr().cast_mut();
        values[2] = c"sunFollowsCamera".as_ptr().cast_mut();
        values[3] = c"sunMode".as_ptr().cast_mut();
        values[4] = c"sunTilt".as_ptr().cast_mut();
        values[5] = c"sunDirection".as_ptr().cast_mut();
        values
    },
];
unsafe fn copy_panel(h: *mut c_void, dest: *mut Json, source: *mut Json, panel: i32) {
    let Some(keys) = panel_fields.get(panel as usize) else {
        return;
    };
    for &key in keys {
        if key.is_null() {
            break;
        }
        let value = get(source, key);
        if !value.is_null() {
            put(dest, key, copy(value));
            if !h.is_null() {
                refresh_inspector_field(h, key);
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RenderEdit {
    pub defaults: *mut Json,
    pub last: *mut Json,
}
unsafe fn adjust_render_fields(h: *mut c_void, changes: *mut Json, edit: *mut RenderEdit) {
    let last: *mut Json = (*edit).last;
    if (flag(changes, c"_resetStyle".as_ptr().cast_mut()) as i32) != 0
        || (flag(changes, c"_resetSun".as_ptr().cast_mut()) as i32) != 0
    {
        let base: *mut Json = copy(property(
            scene_library().data,
            c"render.settings".as_ptr().cast_mut(),
        ));
        merge_fields(base, get(plan(), c"rendering".as_ptr().cast_mut()));
        let mode: *mut i8 = text(
            if !get(changes, c"technique".as_ptr().cast_mut()).is_null() {
                changes
            } else {
                last
            },
            c"technique".as_ptr().cast_mut(),
        );
        let panel: i32 = (if (flag(changes, c"_resetSun".as_ptr().cast_mut()) as i32) != 0 {
            ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)
        } else {
            mode_index(std::ffi::CStr::from_ptr(mode))
        });
        copy_panel(h, changes, base, panel);
        drop(base);
        SetDlgItemTextW(
            h,
            13,
            wide_ptr!("Restored plan defaults. Choose OK to keep these changes."),
        );
    } else {
        if !get(changes, c"exposure".as_ptr().cast_mut()).is_null()
            && num(changes, c"exposure".as_ptr().cast_mut())
                != num(last, c"exposure".as_ptr().cast_mut())
        {
            setbool(changes, c"autoExposure".as_ptr().cast_mut(), false);
            refresh_inspector_field(h, c"autoExposure".as_ptr().cast_mut());
        }
        if (!get(changes, c"sunTilt".as_ptr().cast_mut()).is_null()
            && num(changes, c"sunTilt".as_ptr().cast_mut())
                != num(last, c"sunTilt".as_ptr().cast_mut()))
            || (!get(changes, c"sunDirection".as_ptr().cast_mut()).is_null()
                && num(changes, c"sunDirection".as_ptr().cast_mut())
                    != num(last, c"sunDirection".as_ptr().cast_mut()))
        {
            setstr(
                changes,
                c"sunMode".as_ptr().cast_mut(),
                c"fixed".as_ptr().cast_mut(),
            );
            setstr(
                changes,
                c"sunSource".as_ptr().cast_mut(),
                c"generic".as_ptr().cast_mut(),
            );
            setbool(changes, c"sunFollowsCamera".as_ptr().cast_mut(), false);
            refresh_inspector_field(h, c"sunMode".as_ptr().cast_mut());
            refresh_inspector_field(h, c"sunSource".as_ptr().cast_mut());
            refresh_inspector_field(h, c"sunFollowsCamera".as_ptr().cast_mut());
        }
        if !get(changes, c"sunAngleId".as_ptr().cast_mut()).is_null()
            && !is(
                last,
                c"sunAngleId".as_ptr().cast_mut(),
                text(changes, c"sunAngleId".as_ptr().cast_mut()),
            )
        {
            setstr(
                changes,
                c"sunSource".as_ptr().cast_mut(),
                c"angle".as_ptr().cast_mut(),
            );
            refresh_inspector_field(h, c"sunSource".as_ptr().cast_mut());
        }
        if !get(changes, c"backdropImage".as_ptr().cast_mut()).is_null()
            && !is(
                last,
                c"backdropImage".as_ptr().cast_mut(),
                text(changes, c"backdropImage".as_ptr().cast_mut()),
            )
        {
            let asset: *mut Json = find_id(
                get(plan(), c"renderBackdrops".as_ptr().cast_mut()),
                text(changes, c"backdropImage".as_ptr().cast_mut()),
            );
            setstr(
                changes,
                c"backdrop".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            );
            setbool(
                changes,
                c"backdropSpherical".as_ptr().cast_mut(),
                flag(asset, c"spherical".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"backdrop".as_ptr().cast_mut());
            refresh_inspector_field(h, c"backdropSpherical".as_ptr().cast_mut());
        }
    }
    merge_fields(last, changes);
}

unsafe extern "C" fn preview_render_edit(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let edit: *mut RenderEdit = context as *mut RenderEdit;
    adjust_render_fields(h, changes, edit);
    let patch: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(changes) {
            {
                let field0: *mut Json = at(changes, i);
                assign_property(patch, (*field0).key, copy(field0));
            }
            i += 1;
        }
    }
    prepare_render_edit(patch, (*edit).defaults);
    if json_stamp(0u64, app().render_preview.get()) == json_stamp(0u64, patch) {
        drop(patch);
        return;
    }
    drop(app().render_preview.get());
    app().render_preview.set(patch);
    app().rebuild.set(true);
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn inspect_render(ui: *mut Inspector) -> bool {
    let before: *mut Json = app().render_preview.get();
    app().render_preview.set(null_mut::<Json>());
    let mut edit: RenderEdit = RenderEdit {
        defaults: (*ui).defaults,
        last: copy((*ui).defaults),
    };
    (*ui).on_edit = Some(preview_render_edit);
    (*ui).context = &raw mut edit as *mut c_void;
    let ok: bool = inspect_settings(ui);
    drop(edit.last);
    (*ui).on_edit = None;
    (*ui).context = null_mut::<c_void>();
    drop(app().render_preview.get());
    app().render_preview.set(before);
    app().rebuild.set(true);
    redraw();
    if ok {
        prepare_render_edit((*ui).target, (*ui).defaults);
    }
    return ok;
}

unsafe fn render_dialog(cmd: i32) {
    let mut defaults = active_render_settings();
    let r = defaults.as_mut_ptr();
    let patch: *mut Json = node(OBJECT);
    let choices: *mut Json = property(scene_library().data, c"render.modes".as_ptr().cast_mut());
    let images: *mut Json = get(plan(), c"renderBackdrops".as_ptr().cast_mut());
    let defs: *mut Json = copy(property(
        scene_library().data,
        c"render.techniques".as_ptr().cast_mut(),
    ));
    merge_fields(defs, get(r, c"techniques".as_ptr().cast_mut()));
    put(r, c"techniques".as_ptr().cast_mut(), defs);
    setbool(
        r,
        c"_reverseX".as_ptr().cast_mut(),
        num(r, c"sliceXFrom".as_ptr().cast_mut()) < 0.0f64,
    );
    setbool(
        r,
        c"_reverseY".as_ptr().cast_mut(),
        num(r, c"sliceYFrom".as_ptr().cast_mut()) < 0.0f64,
    );
    let mut fields: [Setting; 82] = [
        Setting {
            page: wide_ptr!("Technique"),
            path: c"technique".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"shadows".as_ptr().cast_mut(),
            label: wide_ptr!("Cast shadows"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"reflections".as_ptr().cast_mut(),
            label: wide_ptr!("Reflections"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"opaqueGlass".as_ptr().cast_mut(),
            label: wide_ptr!("Opaque glass"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"hideFacingWalls".as_ptr().cast_mut(),
            label: wide_ptr!("Hide facing walls"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"shadingContrast".as_ptr().cast_mut(),
            label: wide_ptr!("Shading contrast"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"lineWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Line width (pixels)"),
            type_: REAL_VALUE,
            initial: 1.25f64,
            min: 0.5f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"handDrawnOnTop".as_ptr().cast_mut(),
            label: wide_ptr!("Overlay hand drawn edges"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Technique"),
            path: c"_resetStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Selected style"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Reset to Defaults".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"exposure".as_ptr().cast_mut(),
            label: wide_ptr!("Exposure"),
            type_: REAL_VALUE,
            initial: 1.05f64,
            min: 0.05f64,
            max: 8.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"autoExposure".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic exposure"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"toneMapping".as_ptr().cast_mut(),
            label: wide_ptr!("Tone mapping"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"aces=ACES|agx=AgX|hable=Hable|neutral=Neutral"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"interiorAmbient".as_ptr().cast_mut(),
            label: wide_ptr!("Interior ambient"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"daytimeAmbient".as_ptr().cast_mut(),
            label: wide_ptr!("Daylight ambient"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"nighttimeAmbient".as_ptr().cast_mut(),
            label: wide_ptr!("Night ambient"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Lighting"),
            path: c"shadowIntensity".as_ptr().cast_mut(),
            label: wide_ptr!("Shadow strength"),
            type_: REAL_VALUE,
            initial: 0.55f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"ao".as_ptr().cast_mut(),
            label: wide_ptr!("Ambient occlusion"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"aoIntensity".as_ptr().cast_mut(),
            label: wide_ptr!("Occlusion strength"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 2.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"bloom".as_ptr().cast_mut(),
            label: wide_ptr!("Bloom"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"bloomStrength".as_ptr().cast_mut(),
            label: wide_ptr!("Bloom strength"),
            type_: REAL_VALUE,
            initial: 0.35f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"hue".as_ptr().cast_mut(),
            label: wide_ptr!("Hue (degrees)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -180i32 as f64,
            max: 180.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"saturation".as_ptr().cast_mut(),
            label: wide_ptr!("Saturation"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 2.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Effects"),
            path: c"brightness".as_ptr().cast_mut(),
            label: wide_ptr!("Brightness"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 2.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdrop".as_ptr().cast_mut(),
            label: wide_ptr!("Background"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"sky=Generated sky|color=Solid color|image=Imported picture"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backgroundColor".as_ptr().cast_mut(),
            label: wide_ptr!("Solid color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdropImage".as_ptr().cast_mut(),
            label: wide_ptr!("Picture"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: images,
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdropSpherical".as_ptr().cast_mut(),
            label: wide_ptr!("Wrap around the camera"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"backdropRotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation (degrees)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"clouds".as_ptr().cast_mut(),
            label: wide_ptr!("Cloud cover"),
            type_: REAL_VALUE,
            initial: 0.25f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"_timeColor".as_ptr().cast_mut(),
            label: wide_ptr!("Match solid color to time of day"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Backdrop"),
            path: c"_remove".as_ptr().cast_mut(),
            label: wide_ptr!("Remove chosen picture from plan"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth of Field"),
            path: c"dof".as_ptr().cast_mut(),
            label: wide_ptr!("Depth of field"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth of Field"),
            path: c"fStop".as_ptr().cast_mut(),
            label: wide_ptr!("Lens f-stop"),
            type_: REAL_VALUE,
            initial: 4.0f64,
            min: 0.5f64,
            max: 64.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth of Field"),
            path: c"focusDistance".as_ptr().cast_mut(),
            label: wide_ptr!("Focus distance (0 for auto)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthCue".as_ptr().cast_mut(),
            label: wide_ptr!("Fade distant objects"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthStart".as_ptr().cast_mut(),
            label: wide_ptr!("Start distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthEnd".as_ptr().cast_mut(),
            label: wide_ptr!("End distance"),
            type_: DISTANCE,
            initial: 480.0f64,
            min: 0.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthOpacity".as_ptr().cast_mut(),
            label: wide_ptr!("Fade strength"),
            type_: REAL_VALUE,
            initial: 0.6f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Depth Cue"),
            path: c"depthColor".as_ptr().cast_mut(),
            label: wide_ptr!("Fade color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceX".as_ptr().cast_mut(),
            label: wide_ptr!("Cut from the left"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceXPos".as_ptr().cast_mut(),
            label: wide_ptr!("Horizontal distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"_reverseX".as_ptr().cast_mut(),
            label: wide_ptr!("Measure from right"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceY".as_ptr().cast_mut(),
            label: wide_ptr!("Cut from the back"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceYPos".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"_reverseY".as_ptr().cast_mut(),
            label: wide_ptr!("Measure from front"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceZ".as_ptr().cast_mut(),
            label: wide_ptr!("Cut down from top"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Cross Section"),
            path: c"sliceZPos".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical distance"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"glassColor".as_ptr().cast_mut(),
            label: wide_ptr!("Glass house color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"glassOpacity".as_ptr().cast_mut(),
            label: wide_ptr!("Glass house opacity"),
            type_: REAL_VALUE,
            initial: 0.22f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"clayColor".as_ptr().cast_mut(),
            label: wide_ptr!("Clay color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"clayUseMaterial".as_ptr().cast_mut(),
            label: wide_ptr!("Tint clay with materials"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"warmColor".as_ptr().cast_mut(),
            label: wide_ptr!("Warm color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"warmBlend".as_ptr().cast_mut(),
            label: wide_ptr!("Warm blend"),
            type_: REAL_VALUE,
            initial: 0.3f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"coolColor".as_ptr().cast_mut(),
            label: wide_ptr!("Cool color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"coolBlend".as_ptr().cast_mut(),
            label: wide_ptr!("Cool blend"),
            type_: REAL_VALUE,
            initial: 0.35f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"watercolorEdges".as_ptr().cast_mut(),
            label: wide_ptr!("Watercolor edges"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"watercolorGrain".as_ptr().cast_mut(),
            label: wide_ptr!("Paper grain"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Illustration"),
            path: c"watercolorBleed".as_ptr().cast_mut(),
            label: wide_ptr!("Color bleed"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdColor".as_ptr().cast_mut(),
            label: wide_ptr!("Ink color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness (pixels)"),
            type_: REAL_VALUE,
            initial: 1.5f64,
            min: 0.5f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdExtend".as_ptr().cast_mut(),
            label: wide_ptr!("Overrun (pixels)"),
            type_: REAL_VALUE,
            initial: 3.0f64,
            min: 0.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdAmplitude".as_ptr().cast_mut(),
            label: wide_ptr!("Wobble amplitude"),
            type_: REAL_VALUE,
            initial: 0.6f64,
            min: 0.0f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Hand Drawn"),
            path: c"hdFrequency".as_ptr().cast_mut(),
            label: wide_ptr!("Wobble frequency"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoLight".as_ptr().cast_mut(),
            label: wide_ptr!("Light color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoDark".as_ptr().cast_mut(),
            label: wide_ptr!("Dark color"),
            type_: HEX_COLOR,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoDesaturation".as_ptr().cast_mut(),
            label: wide_ptr!("Desaturation"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Duotone"),
            path: c"duoTone".as_ptr().cast_mut(),
            label: wide_ptr!("Tone balance"),
            type_: REAL_VALUE,
            initial: 0.6f64,
            min: 0.0f64,
            max: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptBounces".as_ptr().cast_mut(),
            label: wide_ptr!("Diffuse bounces"),
            type_: INTEGER,
            initial: 6.0f64,
            min: 1.0f64,
            max: 20.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptTransBounces".as_ptr().cast_mut(),
            label: wide_ptr!("Transmission bounces"),
            type_: INTEGER,
            initial: 8.0f64,
            min: 1.0f64,
            max: 30.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptMaxSamples".as_ptr().cast_mut(),
            label: wide_ptr!("Sample limit"),
            type_: INTEGER,
            initial: 500.0f64,
            min: 1.0f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptEnvironment".as_ptr().cast_mut(),
            label: wide_ptr!("Day environment"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 10.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptNightEnvironment".as_ptr().cast_mut(),
            label: wide_ptr!("Night environment"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 10.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptOnlyBackdrop".as_ptr().cast_mut(),
            label: wide_ptr!("Use backdrop for environment"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Ray Tracing"),
            path: c"ptDenoise".as_ptr().cast_mut(),
            label: wide_ptr!("Denoise ray traced images"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.camera".as_ptr().cast_mut(),
            label: wide_ptr!("Camera"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.overview".as_ptr().cast_mut(),
            label: wide_ptr!("Overview"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Elevation"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.cameraAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate camera"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.overviewAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate overview"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"techniques.elevationAlt".as_ptr().cast_mut(),
            label: wide_ptr!("Alternate elevation"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"_defaults".as_ptr().cast_mut(),
            label: wide_ptr!("Use all settings as plan defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Default Techniques"),
            path: c"_styleDefault".as_ptr().cast_mut(),
            label: wide_ptr!("Use current style settings as defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Rendering Technique Options"),
        target: patch,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 82]>() / size_of::<Setting>()) as i32),
        initial_page: if cmd == R_DEPTH {
            wide_ptr!("Depth Cue")
        } else {
            (if cmd == R_SLICE {
                wide_ptr!("Cross Section")
            } else {
                (if cmd == R_BACKDROP {
                    wide_ptr!("Backdrop")
                } else {
                    wide_ptr!("Technique")
                })
            })
        },
        defaults: r,
        ..Default::default()
    };
    if inspect_render(&raw mut ui) {
        let mut edited: bool = false;
        let asset: *mut Json = find_id(
            images,
            text(
                if !get(patch, c"backdropImage".as_ptr().cast_mut()).is_null() {
                    patch
                } else {
                    r
                },
                c"backdropImage".as_ptr().cast_mut(),
            ),
        );
        if (flag(patch, c"_remove".as_ptr().cast_mut()) as i32) != 0 && !asset.is_null() {
            let key = PlanRef::from_raw(asset).id().to_owned();
            clear_image_use(PlanEdit::from_raw(r), &key);
            clear_image_use(PlanEdit::from_raw(patch), &key);
            edited = remove_backdrop(plan(), key.as_ptr().cast_mut());
            setstr(
                patch,
                c"backdropImage".as_ptr().cast_mut(),
                c"".as_ptr().cast_mut(),
            );
            if is(
                patch,
                c"backdrop".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            ) {
                setstr(
                    patch,
                    c"backdrop".as_ptr().cast_mut(),
                    c"sky".as_ptr().cast_mut(),
                );
            }
        } else if !asset.is_null()
            && !get(patch, c"backdropSpherical".as_ptr().cast_mut()).is_null()
            && (flag(patch, c"backdropSpherical".as_ptr().cast_mut()) as i32)
                != (flag(asset, c"spherical".as_ptr().cast_mut()) as i32)
        {
            setbool(
                asset,
                c"spherical".as_ptr().cast_mut(),
                flag(patch, c"backdropSpherical".as_ptr().cast_mut()),
            );
            edited = true;
        }
        unset(patch, c"_remove".as_ptr().cast_mut());
        if (flag(patch, c"_styleDefault".as_ptr().cast_mut()) as i32) != 0
            && !flag(patch, c"_defaults".as_ptr().cast_mut())
        {
            let look: *mut Json = copy(r);
            merge_fields(look, patch);
            copy_panel(
                null_mut::<c_void>(),
                ensure(plan(), c"rendering".as_ptr().cast_mut(), OBJECT),
                look,
                mode_index(PlanRef::from_raw(look).text(c"technique")),
            );
            drop(look);
            edited = true;
        }
        unset(patch, c"_styleDefault".as_ptr().cast_mut());
        if flag(patch, c"_defaults".as_ptr().cast_mut()) {
            unset(patch, c"_defaults".as_ptr().cast_mut());
            unset(r, c"_reverseX".as_ptr().cast_mut());
            unset(r, c"_reverseY".as_ptr().cast_mut());
            merge_fields(r, patch);
            render_sanitize(r);
            merge_fields(ensure(plan(), c"rendering".as_ptr().cast_mut(), OBJECT), r);
            edited = true;
        }
        if edited {
            changed(true);
        }
        render_change(patch);
    }
    drop(patch);
}

const TOGGLES: [(i32, &std::ffi::CStr); 8] = [
    (R_REFLECT, c"reflections"),
    (R_DENOISE, c"ptDenoise"),
    (R_EDGES, c"handDrawnOnTop"),
    (R_AO, c"ao"),
    (R_BLOOM, c"bloom"),
    (R_SKY, c"sky"),
    (SUN_ON, c"sunlight"),
    (SUN_NIGHT, c"nightLights"),
];

fn render_command_patch(cmd: i32, current: PlanRef<'_>, ortho: bool) -> json::Owned {
    let mut result = json::Owned::empty_object();
    let mut patch = result.edit();
    if let Some(index) = COMMANDS.iter().position(|&id| id == cmd) {
        patch.set_text(c"technique", MODES[index]);
    } else if cmd == R_TRACE {
        patch.set_text(
            c"technique",
            if mode_command(current) == R_PBR {
                c"standard"
            } else {
                c"pbr"
            },
        );
    } else if matches!(cmd, R_NEXT | R_PREV) {
        let mut index = mode_index(current.text(c"technique"));
        let step = if cmd == R_NEXT { 1 } else { -1 };
        for _ in MODES {
            index = (index + step).rem_euclid(MODES.len() as i32);
            if !ortho || COMMANDS[index as usize] != R_PBR {
                patch.set_text(c"technique", MODES[index as usize]);
                break;
            }
        }
    }
    for (id, key) in TOGGLES {
        if cmd == id {
            let on = !current.flag(key);
            patch.set_flag(key, on);
            if cmd == R_SKY {
                patch.set_text(c"backdrop", if on { c"sky" } else { c"color" });
            }
        }
    }
    result
}

#[test]
fn render_commands_cycle_in_order_and_keep_orthographic_modes_supported() {
    let mut view = json::Owned::empty_object();
    for (i, mode) in MODES.into_iter().enumerate() {
        view.edit().set_text(c"technique", mode);
        for (cmd, step) in [(R_NEXT, 1), (R_PREV, MODES.len() - 1)] {
            let next = (i + step) % MODES.len();
            assert_eq!(
                render_command_patch(cmd, view.view(), false)
                    .view()
                    .text(c"technique"),
                MODES[next]
            );
            let allowed = if COMMANDS[next] == R_PBR {
                (next + step) % MODES.len()
            } else {
                next
            };
            assert_eq!(
                render_command_patch(cmd, view.view(), true)
                    .view()
                    .text(c"technique"),
                MODES[allowed]
            );
        }
    }
    for (cmd, key) in TOGGLES {
        let enabled = render_command_patch(cmd, PlanRef::empty(), false);
        assert!(enabled.view().flag(key));
        let disabled = render_command_patch(cmd, enabled.view(), false);
        assert!(disabled.view().has(key) && !disabled.view().flag(key));
        if cmd == R_SKY {
            assert!(enabled.view().is(c"backdrop", c"sky"));
            assert!(disabled.view().is(c"backdrop", c"color"));
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Sliders {
    pub size: [f64; 3],
    pub options: *mut Json,
    pub reverse: [bool; 2],
    pub manual: [bool; 2],
    pub loading: bool,
}
const PLANES: [*mut i8; 3] = [
    c"sliceX".as_ptr().cast_mut(),
    c"sliceY".as_ptr().cast_mut(),
    c"sliceZ".as_ptr().cast_mut(),
];
const AMOUNTS: [*mut i8; 3] = [
    c"sliceXPos".as_ptr().cast_mut(),
    c"sliceYPos".as_ptr().cast_mut(),
    c"sliceZPos".as_ptr().cast_mut(),
];
const SIDES: [*mut i8; 2] = [
    c"sliceXFrom".as_ptr().cast_mut(),
    c"sliceYFrom".as_ptr().cast_mut(),
];
unsafe fn slice_preview(h: *mut c_void, s: *mut Sliders, i: i32, slide: bool) {
    if slide {
        CheckDlgButton(h, 10 + i, 1u32);
    }
    let on: bool = IsDlgButtonChecked(h, 10 + i) == 1u32;
    if (i < 2
        && (on as i32) != 0
        && !(*s).loading
        && !flag(app().render_preview.get(), PLANES[i as usize])
        && !(*s).manual[i as usize])
    {
        CheckDlgButton(
            h,
            40 + i,
            (if ((*s).reverse[i as usize] as i32) != 0 {
                1
            } else {
                0
            }) as u32,
        );
    }
    let reverse: bool = i < 2 && IsDlgButtonChecked(h, 40 + i) == 1u32;
    let pos: f64 = if (slide as i32) != 0 {
        (((SendDlgItemMessageW(h, 20 + i, 1024u32, 0u64, 0i64) as f64) * (*s).size[i as usize])
            / 2000.0f64)
    } else {
        num(app().render_preview.get(), AMOUNTS[i as usize])
    };
    if !slide {
        SendDlgItemMessageW(
            h,
            20 + i,
            (1024 + 5) as u32,
            1u64,
            round(2000.0f64 * clamp(pos / (*s).size[i as usize], 0.0f64, 1.0f64)) as i64,
        );
    }
    if i < 2 {
        SetDlgItemTextW(
            h,
            10 + i,
            if i != 0 {
                (if (reverse as i32) != 0 {
                    wide_ptr!("From front")
                } else {
                    wide_ptr!("From back")
                })
            } else {
                (if (reverse as i32) != 0 {
                    wide_ptr!("From right")
                } else {
                    wide_ptr!("From left")
                })
            },
        );
    }
    if (slide as i32) != 0 || SendDlgItemMessageW(h, 30 + i, 184u32, 0u64, 0i64) == 0 {
        let mut buf: [i8; 64] = [0; 64];
        let mut label: [u16; 64] = [0; 64];
        plan_length(&raw mut buf as *mut i8, pos, plan());
        write_wide(&mut label, fixed_cstr(&buf));
        SetDlgItemTextW(h, 30 + i, &raw mut label as *mut u16);
        SendDlgItemMessageW(h, 30 + i, 185u32, 0u64, 0i64);
        SetDlgItemTextW(h, 52, wide_ptr!(""));
    }
    setbool(app().render_preview.get(), PLANES[i as usize], on);
    setnum(app().render_preview.get(), AMOUNTS[i as usize], pos);
    if i < 2 {
        setnum(
            app().render_preview.get(),
            SIDES[i as usize],
            (if (reverse as i32) != 0 { (-1i32) } else { 1 }) as f64,
        );
    }
    app().rebuild.set(true);
    redraw();
}

unsafe fn slice_text(h: *mut c_void, s: *mut Sliders, slot: i32) -> bool {
    if SendDlgItemMessageW(h, 30 + slot, 184u32, 0u64, 0i64) == 0 {
        return true;
    }
    let mut text0: [u16; 128] = [0; 128];
    let mut buf: [i8; 512] = [0; 512];
    let mut pos: f64 = 0.0;
    GetDlgItemTextW(
        h,
        30 + slot,
        &raw mut text0 as *mut u16,
        ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
    );
    if (WideCharToMultiByte(
        65001u32,
        128u32,
        &raw mut text0 as *mut u16,
        -1i32,
        &raw mut buf as *mut i8,
        ((size_of::<[i8; 512]>() / size_of::<i8>()) as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0
        || !read_length(&raw mut buf as *mut i8, units(plan()), &raw mut pos)
        || !(fpclassify(2, 1, -1i32, -2i32, 0, pos as f64) <= 0)
        || pos < 0.0f64
        || pos > 1000000.0f64)
    {
        SetDlgItemTextW(h, 52, wide_ptr!("Enter a valid distance of zero or more."));
        return false;
    }
    setnum(app().render_preview.get(), AMOUNTS[slot as usize], pos);
    SendDlgItemMessageW(h, 30 + slot, 185u32, 0u64, 0i64);
    CheckDlgButton(h, 10 + slot, 1u32);
    slice_preview(h, s, slot, false);
    return true;
}

unsafe extern "C" fn slider_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut s: *mut Sliders = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Sliders);
    if msg == 272u32 {
        s = lp as *mut Sliders;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*s).loading = true;
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    SendDlgItemMessageW(
                        h,
                        20 + i,
                        (1024 + 6) as u32,
                        1u64,
                        (((((((0u64 & 65535u64) as u16) as u32)
                            | ((((2000u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    );
                    SendDlgItemMessageW(h, 20 + i, (1024 + 20) as u32, 200u64, 0i64);
                    SendDlgItemMessageW(h, 30 + i, 197u32, 127u64, 0i64);
                    setnum(
                        app().render_preview.get(),
                        AMOUNTS[i as usize],
                        num((*s).options, AMOUNTS[i as usize]),
                    );
                    let active: bool = flag((*s).options, PLANES[i as usize]);
                    CheckDlgButton(h, 10 + i, (if (active as i32) != 0 { 1 } else { 0 }) as u32);
                    if i < 2 {
                        let reverse: bool = ((if (active as i32) != 0 {
                            ((num((*s).options, SIDES[i as usize]) < 0.0f64) as i32)
                        } else {
                            ((*s).reverse[i as usize] as i32)
                        }) != 0);
                        CheckDlgButton(
                            h,
                            40 + i,
                            (if (reverse as i32) != 0 { 1 } else { 0 }) as u32,
                        );
                    }
                    slice_preview(h, s, i, false);
                }
                i += 1;
            }
        }
        (*s).loading = false;
        let mut parent: tagRECT = tagRECT::default();
        let mut r: tagRECT = tagRECT::default();
        if GetWindowRect(app().main.get(), &raw mut parent) != 0
            && GetWindowRect(h, &raw mut r) != 0
        {
            SetWindowPos(
                h,
                null_mut::<c_void>(),
                fmax(
                    parent.left as f64,
                    (((parent.right - r.right) + r.left) - 20) as f64,
                ) as i32,
                parent.top + 100,
                0,
                0,
                (4 | 1) as u32,
            );
        }
        return 1i64;
    }
    if s.is_null() {
        return 0i64;
    }
    if msg == 276u32 && lp != 0 {
        let i: i32 = GetDlgCtrlID(lp as *mut c_void) - 20;
        if i >= 0 && i < 3 {
            slice_preview(h, s, i, true);
        }
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 51 || cmd == 2 {
        if cmd != 2 {
            {
                let mut i: i32 = 0;
                while i < 3 {
                    if !slice_text(h, s, i) {
                        SetFocus(GetDlgItem(h, 30 + i));
                        SendDlgItemMessageW(h, 30 + i, 177u32, 0u64, -1i32 as i64);
                        return 1i64;
                    }
                    i += 1;
                }
            }
        }
        EndDialog(h, cmd as i64);
    } else if cmd == 50 {
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    setnum(app().render_preview.get(), AMOUNTS[i as usize], 0.0f64);
                    SendDlgItemMessageW(h, 30 + i, 185u32, 0u64, 0i64);
                    CheckDlgButton(h, 10 + i, 0u32);
                    if i < 2 {
                        (*s).manual[i as usize] = false;
                        CheckDlgButton(
                            h,
                            40 + i,
                            (if ((*s).reverse[i as usize] as i32) != 0 {
                                1
                            } else {
                                0
                            }) as u32,
                        );
                    }
                    slice_preview(h, s, i, false);
                }
                i += 1;
            }
        }
    } else if cmd >= 10 && cmd <= 12 {
        if cmd < 12 && IsDlgButtonChecked(h, cmd) != 1u32 {
            (*s).manual[(cmd - 10) as usize] = false;
        }
        slice_preview(h, s, cmd - 10, false);
    } else if cmd == 40 || cmd == 41 {
        (*s).manual[(cmd - 40) as usize] = true;
        slice_preview(h, s, cmd - 40, false);
    } else if (cmd >= 30 && cmd <= 32 && ((((wp >> 16) & 65535u64) as u16) as i32) == 512) {
        slice_text(h, s, cmd - 30);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn slide_view() {
    let ModelExtent {
        bounds: b,
        low: lo,
        high: hi,
    } = model_extent(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(plan()),
    );
    let mut options = active_render_settings();
    let mut s: Sliders = Sliders {
        size: [
            fmax(1.0f64, b.hi.x - b.lo.x),
            fmax(1.0f64, b.hi.y - b.lo.y),
            fmax(1.0f64, hi - lo),
        ],
        options: options.as_mut_ptr(),
        ..Default::default()
    };
    let lens: *mut Json = node(OBJECT);
    capture_camera(lens);
    let eye: *mut Json = get(lens, c"position".as_ptr().cast_mut());
    s.reverse[0] =
        (b.valid as i32) != 0 && num(eye, c"x".as_ptr().cast_mut()) > (b.hi.x + b.lo.x) * 0.5f64;
    s.reverse[1] =
        (b.valid as i32) != 0 && num(eye, c"z".as_ptr().cast_mut()) > (b.hi.y + b.lo.y) * 0.5f64;
    drop(lens);
    drop(app().render_preview.get());
    app().render_preview.set(node(OBJECT));
    let answer: i64 = native_dialog(
        app().instance.get(),
        (209u16 as u64) as *mut u16,
        app().main.get(),
        slider_proc,
        &raw mut s as i64,
    );
    let patch: *mut Json = app().render_preview.get();
    app().render_preview.set(null_mut::<Json>());
    if answer == 1i64 || answer == 51i64 {
        render_change(patch);
    }
    drop(patch);
    app().rebuild.set(true);
    redraw();
    if answer == 51i64 {
        render_dialog(R_SLICE);
    }
}

#[no_mangle]
pub unsafe extern "C" fn picture_size(o: *mut Json, width: i32, height: i32) -> bool {
    let mut w: f64 = width as f64;
    let mut h: f64 = height as f64;
    if o.is_null() || width < 1 || height < 1 {
        return false;
    }
    if is(
        o,
        c"size".as_ptr().cast_mut(),
        c"square".as_ptr().cast_mut(),
    ) {
        w = {
            let value = 2048.0f64;
            h = value;
            value
        };
    } else if (is(o, c"size".as_ptr().cast_mut(), c"view4".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"size".as_ptr().cast_mut(),
            c"double".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let factor: f64 =
            (if (is(o, c"size".as_ptr().cast_mut(), c"view4".as_ptr().cast_mut()) as i32) != 0 {
                4
            } else {
                2
            }) as f64;
        w *= factor;
        h *= factor;
    } else if is(o, c"size".as_ptr().cast_mut(), c"hd".as_ptr().cast_mut()) {
        w = 1920.0f64;
        h = 1080.0f64;
    } else if is(o, c"size".as_ptr().cast_mut(), c"qhd".as_ptr().cast_mut()) {
        w = 2560.0f64;
        h = 1440.0f64;
    } else if is(o, c"size".as_ptr().cast_mut(), c"4k".as_ptr().cast_mut()) {
        w = 3840.0f64;
        h = 2160.0f64;
    } else if is(
        o,
        c"size".as_ptr().cast_mut(),
        c"pixels".as_ptr().cast_mut(),
    ) {
        w = num(o, c"w".as_ptr().cast_mut());
        h = num(o, c"h".as_ptr().cast_mut());
    } else if is(
        o,
        c"size".as_ptr().cast_mut(),
        c"inches".as_ptr().cast_mut(),
    ) {
        let dpi: f64 = number(o, c"dpi".as_ptr().cast_mut(), 300.0f64);
        if dpi < 36.0f64 || dpi > 1200.0f64 {
            return false;
        }
        w = round(num(o, c"inW".as_ptr().cast_mut()) * dpi);
        h = round(num(o, c"inH".as_ptr().cast_mut()) * dpi);
    } else if !is(o, c"size".as_ptr().cast_mut(), c"view".as_ptr().cast_mut()) {
        return false;
    }
    if !(w >= 16.0f64 && h >= 16.0f64 && w <= 8192.0f64 && h <= 8192.0f64)
        || w != round(w)
        || h != round(h)
        || w * h > 16777216.0f64
    {
        return false;
    }
    setnum(o, c"width".as_ptr().cast_mut(), w);
    setnum(o, c"height".as_ptr().cast_mut(), h);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PictureForm {
    pub aspect: f64,
    pub previous: [f64; 4],
    pub options: *mut Json,
    pub samples: i32,
}
unsafe extern "C" fn picture_edit(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let form: *mut PictureForm = context as *mut PictureForm;
    let o: *mut Json = (*form).options;
    let mut page: [u16; 64] = [0; 64];
    GetDlgItemTextW(
        h,
        12,
        &raw mut page as *mut u16,
        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
    );
    let size: *mut i8 = text(
        if !get(edits, c"size".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            o
        },
        c"size".as_ptr().cast_mut(),
    );
    let view: bool = strcmp(size, c"view".as_ptr().cast_mut()) == 0;
    let pixels: bool = strcmp(size, c"pixels".as_ptr().cast_mut()) == 0;
    let inches: bool = strcmp(size, c"inches".as_ptr().cast_mut()) == 0;
    if wcscmp(&raw mut page as *mut u16, wide_ptr!("Physically Based")) == 0 {
        let use_: bool = (view as i32) != 0 && (*form).samples > 0;
        EnableWindow(GetDlgItem(h, 300), use_ as i32);
        let retrace: bool = !use_
            || !option(
                edits,
                c"current".as_ptr().cast_mut(),
                flag(o, c"current".as_ptr().cast_mut()),
            );
        EnableWindow(GetDlgItem(h, 301), retrace as i32);
        EnableWindow(GetDlgItem(h, 302), retrace as i32);
        return;
    }
    if wcscmp(&raw mut page as *mut u16, wide_ptr!("Picture")) != 0 {
        return;
    }
    EnableWindow(
        GetDlgItem(h, 301),
        !is(
            if !get(edits, c"format".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                o
            },
            c"format".as_ptr().cast_mut(),
            c"png".as_ptr().cast_mut(),
        ) as i32,
    );
    {
        let mut i: i32 = 3;
        while i < 8 {
            EnableWindow(
                GetDlgItem(h, 300 + i),
                (if i < 5 {
                    (pixels as i32)
                } else {
                    (inches as i32)
                }),
            );
            i += 1;
        }
    }
    EnableWindow(
        GetDlgItem(h, 308),
        ((pixels as i32) != 0 || (inches as i32) != 0) as i32,
    );
    let mut keys: [*mut i8; 4] = [
        c"w".as_ptr().cast_mut(),
        c"h".as_ptr().cast_mut(),
        c"inW".as_ptr().cast_mut(),
        c"inH".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle2: while i < 4 {
            {
                let v0: f64 = number(edits, keys[i as usize], num(o, keys[i as usize]));
                if v0 == (*form).previous[i as usize] {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                (*form).previous[i as usize] = v0;
                if (!option(
                    edits,
                    c"lock".as_ptr().cast_mut(),
                    flag(o, c"lock".as_ptr().cast_mut()),
                ) || (if i < 2 {
                    (pixels as i32)
                } else {
                    (inches as i32)
                }) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let j: i32 = i ^ 1;
                let mut next: f64 = if (i % 2) != 0 {
                    (v0 * (*form).aspect)
                } else {
                    (v0 / (*form).aspect)
                };
                next = if i < 2 {
                    clamp(round(next), 16.0f64, 8192.0f64)
                } else {
                    clamp(round(next * 100.0f64) / 100.0f64, 0.5f64, 200.0f64)
                };
                (*form).previous[j as usize] = next;
                setnum(edits, keys[j as usize], next);
                let mut value: [u16; 48] = [0; 48];
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.10g"),
                    next,
                );
                SetDlgItemTextW(h, 303 + j, &raw mut value as *mut u16);
                SendDlgItemMessageW(h, 303 + j, 185u32, 0u64, 0i64);
            }
            i += 1;
        }
    }
    let draft: *mut Json = copy(o);
    merge_fields(draft, edits);
    let mut summary: [u16; 96] = [0; 96];
    if picture_size(draft, app().width.get(), app().height.get()) {
        swprintf(
            &raw mut summary as *mut u16,
            (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Output size   %.0f x %.0f pixels"),
            num(draft, c"width".as_ptr().cast_mut()),
            num(draft, c"height".as_ptr().cast_mut()),
        );
    } else {
        wcscpy(
            &raw mut summary as *mut u16,
            wide_ptr!("Use 16 to 8192 pixels per side and up to 16 megapixels."),
        );
    }
    SetDlgItemTextW(h, 13, &raw mut summary as *mut u16);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn picture_options(o: *mut Json, traced: bool) -> bool {
    if app().width.get() < 1 || app().height.get() < 1 {
        return false;
    }
    let aspect: f64 = (app().width.get() as f64) / (app().height.get() as f64);
    let options = active_render_settings();
    let live_samples: i32 = if (traced as i32) != 0 {
        trace_samples()
    } else {
        0
    };
    setstr(o, c"size".as_ptr().cast_mut(), c"view".as_ptr().cast_mut());
    setstr(o, c"format".as_ptr().cast_mut(), c"png".as_ptr().cast_mut());
    setnum(o, c"quality".as_ptr().cast_mut(), 92.0f64);
    setnum(o, c"dpi".as_ptr().cast_mut(), 300.0f64);
    setbool(o, c"lock".as_ptr().cast_mut(), true);
    setnum(
        o,
        c"w".as_ptr().cast_mut(),
        clamp((app().width.get() as f64) * 2.0f64, 16.0f64, 8192.0f64),
    );
    setnum(
        o,
        c"h".as_ptr().cast_mut(),
        clamp((app().height.get() as f64) * 2.0f64, 16.0f64, 8192.0f64),
    );
    setnum(o, c"inW".as_ptr().cast_mut(), 10.0f64);
    setnum(
        o,
        c"inH".as_ptr().cast_mut(),
        clamp(round(1000.0f64 / aspect) / 100.0f64, 0.5f64, 200.0f64),
    );
    setnum(
        o,
        c"samples".as_ptr().cast_mut(),
        fmax(64.0f64, options.view().num(c"ptMaxSamples")),
    );
    setnum(
        o,
        c"bounces".as_ptr().cast_mut(),
        options.view().num(c"ptBounces"),
    );
    setbool(o, c"current".as_ptr().cast_mut(), live_samples > 0);
    let mut current: [u16; 100] = [0; 100];
    swprintf(
        &raw mut current as *mut u16,
        (((size_of::<[u16; 100]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Use current preview (%d samples)"),
        live_samples,
    );
    let mut fields: [Setting; 12] = [Setting { page: wide_ptr!("Picture"), path: c"format".as_ptr().cast_mut(), label: wide_ptr!("File format"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"png=PNG|jpg=JPEG|webp=WebP".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"quality".as_ptr().cast_mut(), label: wide_ptr!("Quality (%)"), type_: INTEGER, initial: 92.0f64, min: 10.0f64, max: 100.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"size".as_ptr().cast_mut(), label: wide_ptr!("Image size"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"view=Current view|double=Double view size|view4=Current view 4x|square=Square 2048 x 2048|hd=HD 1920 x 1080|qhd=QHD 2560 x 1440|4k=4K UHD 3840 x 2160|pixels=Custom pixels|inches=Custom inches".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"w".as_ptr().cast_mut(), label: wide_ptr!("Width (pixels)"), type_: INTEGER, initial: 1280.0f64, min: 16.0f64, max: 8192.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"h".as_ptr().cast_mut(), label: wide_ptr!("Height (pixels)"), type_: INTEGER, initial: 720.0f64, min: 16.0f64, max: 8192.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"inW".as_ptr().cast_mut(), label: wide_ptr!("Width (inches)"), type_: REAL_VALUE, initial: 10.0f64, min: 0.5f64, max: 200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"inH".as_ptr().cast_mut(), label: wide_ptr!("Height (inches)"), type_: REAL_VALUE, initial: 7.0f64, min: 0.5f64, max: 200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"dpi".as_ptr().cast_mut(), label: wide_ptr!("Resolution (DPI)"), type_: INTEGER, initial: 300.0f64, min: 36.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Picture"), path: c"lock".as_ptr().cast_mut(), label: wide_ptr!("Lock aspect ratio"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Physically Based"), path: c"current".as_ptr().cast_mut(), label:   &raw mut current  as *mut u16 , type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Physically Based"), path: c"samples".as_ptr().cast_mut(), label: wide_ptr!("Ray tracing samples"), type_: INTEGER, initial: 64.0f64, min: 1.0f64, max: 100000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Physically Based"), path: c"bounces".as_ptr().cast_mut(), label: wide_ptr!("Light bounces"), type_: INTEGER, initial: 6.0f64, min: 1.0f64, max: 20.0f64, ..Default::default() }];
    let mut form: PictureForm = PictureForm {
        aspect: aspect,
        previous: [
            num(o, c"w".as_ptr().cast_mut()),
            num(o, c"h".as_ptr().cast_mut()),
            num(o, c"inW".as_ptr().cast_mut()),
            num(o, c"inH".as_ptr().cast_mut()),
        ],
        options: o,
        samples: live_samples,
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Export Picture"),
        target: o,
        fields: &raw mut fields as *mut Setting,
        count: (if (traced as i32) != 0 {
            ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)
        } else {
            9
        }),
        context: &raw mut form as *mut c_void,
        on_edit: Some(picture_edit),
        ..Default::default()
    };
    while inspect_settings(&raw mut ui) {
        if picture_size(o, app().width.get(), app().height.get()) {
            return true;
        }
        notice(wide_ptr!(
            "Choose a size from 16 to 8192 pixels per side and up to 16 megapixels."
        ));
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn export_picture(path: *mut u16, o: *mut Json, traced: bool) -> bool {
    if !picture_size(o, app().width.get(), app().height.get()) {
        return false;
    }
    if !traced {
        return capture_picture(
            path,
            num(o, c"width".as_ptr().cast_mut()) as i32,
            num(o, c"height".as_ptr().cast_mut()) as i32,
            o,
        );
    }
    if (is(o, c"size".as_ptr().cast_mut(), c"view".as_ptr().cast_mut()) as i32) != 0
        && (flag(o, c"current".as_ptr().cast_mut()) as i32) != 0
    {
        return save_live_preview(path, o);
    }
    return render_media(path, R_EXPORT, o, null_mut::<Json>());
}

unsafe fn export_dialog() {
    if app().view.get() == PLAN_VIEW {
        show_view(ORBIT_VIEW);
    }
    if app().view.get() == PLAN_VIEW {
        return;
    }
    let settings0 = active_render_settings();
    let o: *mut Json = node(OBJECT);
    let traced = mode_command(settings0.view()) == R_PBR
        && !orthographic_view()
        && !study_running()
        && !walk_playing()
        && !app().mep_xray.get()
        && !recording_active();
    if picture_options(o, traced) {
        let title = PlanRef::from_raw(app().lens.get()).text(c"name");
        let title = if title.is_empty() { c"3D View" } else { title };
        let request = PictureRequest::new(
            &DrawingPath::current(&app()),
            PlanRef::from_raw(o),
            Some(title),
            c"",
        );
        if let Some(path) = request.and_then(|request| request.choose()) {
            if !export_picture(path.as_ptr(), o, traced) {
                notice(wide_ptr!(
                    "Could not save the picture. Check the file location and image size."
                ));
            }
        }
    }
    drop(o);
}

/// # Safety
/// Windows lends the active menu on its editor thread. Finish all menu
/// writes before sending any messages to toolbar windows.
#[no_mangle]
pub unsafe extern "C" fn render_checks(menu: *mut c_void) {
    if !on_editor_thread() {
        return;
    }
    let settings = unsafe { active_render_settings() };
    let o = settings.view();
    let mode = mode_command(o);
    let can_trace = !unsafe { orthographic_view() };
    let study = study_running();
    let show_bar = unsafe { PlanRef::from_raw(app().prefs.get()) }.flag(c"renderingBar");
    let bar = app().render_bar.get();
    let camera = app().camera_bar.get();
    let view = ViewMark::capture();
    let modes = COMMANDS.map(|cmd| (cmd, mode == cmd));
    let toggles = TOGGLES.map(|(cmd, key)| (cmd, o.flag(key)));
    let drags = [SUN_MOVE, MOON_MOVE, R_ROTATE].map(|cmd| {
        (
            cmd,
            app().view.get() > PLAN_VIEW && app().mouse_nav.get() == cmd,
        )
    });
    let hidden = o.flag(c"hideFacingWalls");
    let checks = [
        (R_TRACE, mode == R_PBR),
        (R_DEPTH, o.flag(c"depthCue")),
        (
            R_SLICE,
            [c"sliceX", c"sliceY", c"sliceZ"]
                .into_iter()
                .any(|key| o.flag(key)),
        ),
        (R_BAR, show_bar),
        (SUN_STUDY, study),
        (NAV_SHADOW, o.flag(c"shadows")),
        (NAV_HIDE, hidden),
    ];
    for (id, checked) in modes.into_iter().chain(toggles).chain(drags).chain(checks) {
        // SAFETY: only a command identifier and flag reach the menu.
        unsafe {
            CheckMenuItem(menu, id as u32, if checked { 8 } else { 0 });
        }
    }
    for (id, enabled) in [
        (R_TRACE, can_trace),
        (R_PBR, can_trace),
        (R_DENOISE, mode == R_PBR),
    ] {
        unsafe {
            EnableMenuItem(menu, id as u32, u32::from(!enabled));
        }
    }
    const ENABLE: u32 = 1024 + 1;
    const CHECK: u32 = 1024 + 2;
    let buttons = modes
        .into_iter()
        .chain(toggles)
        .map(|(cmd, on)| (CHECK, cmd, on))
        .chain([(ENABLE, R_PBR, can_trace), (CHECK, SUN_STUDY, study)]);
    for (msg, id, on) in buttons {
        if !view.current() || app().render_bar.get() != bar {
            return;
        }
        if !bar.is_null() {
            // SAFETY: the toolbar receives only scalar values. Recheck
            // the original view and handle after each synchronous send.
            unsafe {
                SendMessageW(bar, msg, id as u64, i64::from(on));
            }
        }
    }
    if view.current() && !camera.is_null() && app().camera_bar.get() == camera {
        unsafe {
            SendMessageW(camera, CHECK, NAV_HIDE as u64, i64::from(hidden));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn render_command(cmd: i32) -> bool {
    if cmd == R_EXPORT {
        export_dialog();
        return true;
    }
    if cmd == R_BAR {
        setbool(
            app().prefs.get(),
            c"renderingBar".as_ptr().cast_mut(),
            !flag(app().prefs.get(), c"renderingBar".as_ptr().cast_mut()),
        );
        preferences_save();
        arrange_windows();
        update_ui();
        return true;
    }
    if cmd == R_ROTATE
        || (!(cmd >= R_PBR && cmd <= R_BAR)
            && cmd != SHADED
            && cmd != CLAY
            && cmd != LINE_MODE
            && cmd != SUN_ON
            && cmd != SUN_NIGHT)
    {
        return false;
    }
    if cmd == R_IMPORT {
        unsafe {
            choose_backdrop();
        }
        return true;
    }
    if app().view.get() == PLAN_VIEW && cmd != SUN_NIGHT {
        show_view(ORBIT_VIEW);
    }
    if cmd == R_SLICE {
        slide_view();
        return true;
    }
    if (cmd == R_PBR || cmd == R_TRACE) && (orthographic_view() as i32) != 0 {
        notice(wide_ptr!("Choose a perspective view for ray tracing."));
        return true;
    }
    if cmd == R_DEPTH || cmd == R_BACKDROP || cmd == R_OPTIONS {
        render_dialog(cmd);
        return true;
    }
    let settings = unsafe { active_render_settings() };
    let patch = render_command_patch(
        cmd,
        settings.view(),
        matches!(cmd, R_NEXT | R_PREV) && unsafe { orthographic_view() },
    );
    unsafe {
        change_render_settings(patch);
    }
    true
}
