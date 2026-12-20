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

pub(crate) fn render_slot_name() -> std::borrow::Cow<'static, std::ffi::CStr> {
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

pub(crate) fn effective_render_settings(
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
        (tabs.field(&render_slot_name()), unsafe {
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

pub(crate) fn fill_camera_look(mut draft: PlanEdit<'_>, options: PlanRef<'_>) {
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

/// # Safety
/// Read only on the editor thread with a live drawing, lens and catalog.
pub(crate) unsafe fn camera_form_lighting(camera: PlanRef<'_>) -> json::Owned {
    let lens = if camera.id().is_empty() {
        unsafe { PlanRef::from_raw(app().lens.get()) }
    } else {
        camera
    };
    unsafe { render_settings_for(PlanRef::from_raw(plan()), lens) }
}

/// # Safety
/// Called after validating the view and camera. Only explicit lighting
/// edits remove an override, so moving a camera preserves its lighting.
pub(crate) unsafe fn apply_camera_lighting(camera: &std::ffi::CStr, changes: PlanRef<'_>) {
    let edited = CAMERA_FIELDS.map(|(field, _)| changes.has(field));
    let id = if camera.is_empty() {
        unsafe { PlanRef::from_raw(app().lens.get()) }.id()
    } else {
        camera
    }
    .to_owned();
    // SAFETY: copy keys before changing any child of the editor's drawing.
    let target = if !id.is_empty() {
        unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"renderViews")
            .into_field(&id)
    } else {
        unsafe { PlanEdit::from_raw(app().render_tabs.get()) }.into_field(&render_slot_name())
    };
    remove_look_overrides(target, edited);
}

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
    let camera = unsafe { PlanRef::from_raw(camera) };
    if changes.is_null() {
        let options = unsafe { camera_form_lighting(camera) };
        fill_camera_look(unsafe { PlanEdit::from_raw(draft) }, options.view());
    } else {
        let key = camera.id().to_owned();
        let Some(edits) = unsafe { PlanRef::from_raw(changes) }.duplicate() else {
            return;
        };
        unsafe {
            apply_camera_lighting(&key, edits.view());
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
/// Called after inserting a camera into the live editor's drawing.
pub(crate) unsafe fn copy_active_camera_look(dest: &std::ffi::CStr) {
    let source = unsafe { PlanRef::from_raw(app().lens.get()) }
        .id()
        .to_owned();
    let tab = unsafe { PlanRef::from_raw(app().render_tabs.get()) }.field(&render_slot_name());
    copy_camera_look(unsafe { PlanEdit::from_raw(plan()) }, dest, &source, tab);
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
        unsafe { PlanRef::from_raw(app().render_tabs.get()) }.field(&render_slot_name())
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
    let tab = render_slot_name();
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

fn prepare_render_edit(
    mut patch: PlanEdit<'_>,
    defaults: PlanRef<'_>,
    images: PlanRef<'_>,
    library: PlanRef<'_>,
) {
    for (key, from) in [(c"_reverseX", c"sliceXFrom"), (c"_reverseY", c"sliceYFrom")] {
        if patch.view().has(key) {
            patch.set_number(from, if patch.view().flag(key) { -1. } else { 1. });
            patch.unset(key);
        }
    }
    if patch.view().is(c"sunSource", c"angle") && patch.view().text(c"sunAngleId").is_empty() {
        patch.set_text(c"sunAngleId", defaults.text(c"sunAngleId"));
    }
    if patch.view().is(c"backdrop", c"image")
        && patch.view().text(c"backdropImage").is_empty()
        && defaults.text(c"backdropImage").is_empty()
        && !images.at(0).is_null()
    {
        patch.set_text(c"backdropImage", images.at(0).id());
    }
    if !patch.view().text(c"backdropImage").is_empty() {
        let image = images.find_id(patch.view().text(c"backdropImage"));
        if !patch.view().has(c"backdrop") {
            patch.set_text(c"backdrop", c"image");
        }
        if !patch.view().has(c"backdropSpherical") {
            patch.set_flag(c"backdropSpherical", image.flag(c"spherical"));
        }
    }
    if patch.view().flag(c"_timeColor") {
        patch.set_text(c"backgroundColor", c"");
    }
    patch.unset(c"_timeColor");
    sanitize_render(patch, library);
}

const PANEL_FIELDS: [&[&std::ffi::CStr]; 10] = [
    &[
        c"opaqueGlass",
        c"interiorAmbient",
        c"daytimeAmbient",
        c"nighttimeAmbient",
        c"handDrawnOnTop",
        c"exposure",
        c"toneMapping",
        c"ao",
        c"aoIntensity",
        c"bloom",
        c"bloomStrength",
    ],
    &[
        c"opaqueGlass",
        c"shadowIntensity",
        c"shadingContrast",
        c"lineWidth",
    ],
    &[
        c"autoExposure",
        c"exposure",
        c"toneMapping",
        c"ptBounces",
        c"ptTransBounces",
        c"ptMaxSamples",
        c"ptDenoise",
        c"ptEnvironment",
        c"ptNightEnvironment",
        c"ptOnlyBackdrop",
        c"hue",
        c"saturation",
        c"brightness",
    ],
    &[
        c"clayColor",
        c"clayUseMaterial",
        c"opaqueGlass",
        c"aoIntensity",
        c"exposure",
        c"toneMapping",
        c"handDrawnOnTop",
    ],
    &[c"glassColor", c"glassOpacity", c"lineWidth"],
    &[
        c"opaqueGlass",
        c"warmColor",
        c"coolColor",
        c"warmBlend",
        c"coolBlend",
        c"shadowIntensity",
        c"lineWidth",
    ],
    &[
        c"opaqueGlass",
        c"watercolorBleed",
        c"watercolorGrain",
        c"watercolorEdges",
        c"handDrawnOnTop",
    ],
    &[
        c"opaqueGlass",
        c"hdColor",
        c"hdThickness",
        c"hdExtend",
        c"hdAmplitude",
        c"hdFrequency",
    ],
    &[
        c"opaqueGlass",
        c"duoLight",
        c"duoDark",
        c"duoDesaturation",
        c"duoTone",
        c"handDrawnOnTop",
    ],
    &[
        c"sunIntensity",
        c"sunColor",
        c"sunFollowsCamera",
        c"sunMode",
        c"sunTilt",
        c"sunDirection",
    ],
];

fn copy_panel(
    mut dest: PlanEdit<'_>,
    source: PlanRef<'_>,
    panel: i32,
) -> Vec<&'static std::ffi::CStr> {
    let mut copied = Vec::new();
    if let Some(&keys) = PANEL_FIELDS.get(panel as usize) {
        for &key in keys {
            if source.has(key) {
                dest.copy_value(key, source.field(key));
                copied.push(key);
            }
        }
    }
    copied
}

struct RenderEdit {
    defaults: json::Owned,
    last: RefCell<json::Owned>,
    preview: RenderPreview,
    refreshing: std::cell::Cell<bool>,
}

struct RenderAdjustment {
    patch: json::Owned,
    refresh: Vec<&'static std::ffi::CStr>,
    restored: bool,
}

/// Finish all document reads and release all edits before refreshing
/// controls. A synchronous refresh can dispatch another dialog message.
fn adjust_render_fields(
    mut changes: PlanEdit<'_>,
    mut last: PlanEdit<'_>,
    defaults: PlanRef<'_>,
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
) -> RenderAdjustment {
    let mut refresh = Vec::new();
    let restored = changes.view().flag(c"_resetStyle") || changes.view().flag(c"_resetSun");
    let images = drawing.field(c"renderBackdrops");
    if restored {
        let mut base = library
            .property(c"render.settings")
            .duplicate()
            .unwrap_or_else(json::Owned::empty_object);
        base.edit().merge_from(drawing.field(c"rendering"));
        let mode = if changes.view().has(c"technique") {
            changes.view()
        } else {
            last.view()
        };
        let panel = if changes.view().flag(c"_resetSun") {
            MODES.len() as i32
        } else {
            mode_index(mode.text(c"technique"))
        };
        refresh = copy_panel(changes.reborrow(), base.view(), panel);
    } else {
        let adjusted = |view: PlanRef<'_>, key: &std::ffi::CStr| {
            view.has(key) && view.num(key) != last.view().num(key)
        };
        if adjusted(changes.view(), c"exposure") {
            changes.set_flag(c"autoExposure", false);
            refresh.push(c"autoExposure");
        }
        if adjusted(changes.view(), c"sunTilt") || adjusted(changes.view(), c"sunDirection") {
            changes.set_text(c"sunMode", c"fixed");
            changes.set_text(c"sunSource", c"generic");
            changes.set_flag(c"sunFollowsCamera", false);
            refresh.extend([c"sunMode", c"sunSource", c"sunFollowsCamera"]);
        }
        let selected = |view: PlanRef<'_>, key: &std::ffi::CStr| {
            view.has(key) && !last.view().is(key, view.text(key))
        };
        if selected(changes.view(), c"sunAngleId") {
            changes.set_text(c"sunSource", c"angle");
            refresh.push(c"sunSource");
        }
        if selected(changes.view(), c"backdropImage") {
            let asset = images.find_id(changes.view().text(c"backdropImage"));
            changes.set_text(c"backdrop", c"image");
            changes.set_flag(c"backdropSpherical", asset.flag(c"spherical"));
            refresh.extend([c"backdrop", c"backdropSpherical"]);
        }
    }
    last.merge_from(changes.view());
    let mut patch = json::Owned::empty_object();
    for value in changes.view().children() {
        if let Some(key) = value.key() {
            patch.edit().copy_property(key, value);
        }
    }
    prepare_render_edit(patch.edit(), defaults, images, library);
    RenderAdjustment {
        patch,
        refresh,
        restored,
    }
}

unsafe extern "C" fn preview_render_edit(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(edit) = InspectorContext::<RenderEdit>::lookup(context) else {
        return;
    };
    let Some(form) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    if !edit.preview.current() || edit.refreshing.get() {
        return;
    }
    let _guard = TemporaryCell::new(&edit.refreshing, true);
    let Some(update) = form.edit(|changes| {
        // SAFETY: this is the registered modal inspector on the editor
        // thread. No window messages are sent during this calculation.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        adjust_render_fields(
            changes,
            edit.last.borrow_mut().edit(),
            edit.defaults.view(),
            drawing,
            library,
        )
    }) else {
        return;
    };
    for key in update.refresh {
        if !edit.preview.current() || !form.active() {
            return;
        }
        form.refresh(key);
    }
    if update.restored && edit.preview.current() && form.active() {
        form.hint(wide_str!(
            "Restored plan defaults. Choose OK to keep these changes."
        ));
    }
    if form.active() && edit.preview.update(update.patch) {
        app().rebuild.set(true);
        unsafe {
            redraw();
        }
    }
}

/// # Safety
/// Supply a valid synchronous inspector descriptor. Lend its independent
/// target for editing and keep descriptor strings, choices and defaults
/// live for this call. The caller's callback and context are preserved.
#[no_mangle]
pub unsafe extern "C" fn inspect_render(ui: *mut Inspector) -> bool {
    if !on_editor_thread() || ui.is_null() {
        return false;
    }
    // SAFETY: use a private descriptor. No callback gets the address of
    // the caller's descriptor or an address into this stack frame.
    let mut ui = unsafe { ui.read() };
    if ui.target.is_null() {
        return false;
    }
    let defaults = unsafe { PlanRef::from_raw(ui.defaults) }
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let last = defaults.view().duplicate().expect("owned defaults");
    let view = ViewMark::capture();
    let drawing = DrawingMark::capture();
    let accepted = {
        let edit = Rc::new(RenderEdit {
            defaults,
            last: RefCell::new(last),
            refreshing: std::cell::Cell::new(false),
            preview: unsafe { RenderPreview::begin() },
        });
        let Some(binding) = InspectorContext::register(Rc::clone(&edit)) else {
            return false;
        };
        ui.on_edit = Some(preview_render_edit);
        ui.context = binding.token();
        // SAFETY: binding, descriptor and target live until the inspector
        // is closed. Reentry must still resolve this particular ticket.
        let ok = unsafe { inspect_settings(&mut ui) } && edit.preview.current();
        if ok {
            let images = unsafe { PlanRef::from_raw(plan()) }.field(c"renderBackdrops");
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            prepare_render_edit(
                unsafe { PlanEdit::from_raw(ui.target) },
                edit.defaults.view(),
                images,
                library,
            );
        }
        ok
    };
    // The previous preview must be restored before the redraw.
    app().rebuild.set(true);
    unsafe {
        redraw();
    }
    accepted && view.current() && drawing == DrawingMark::capture()
}

/// # Safety
/// Run the modal rendering form on the editor thread.
pub(crate) unsafe fn edit_render_settings(
    title: &[u16],
    fields: &mut InspectorFields,
    defaults: &mut json::Owned,
    initial: Option<&'static [u16]>,
) -> Option<json::Owned> {
    let mut draft = json::Owned::empty_object();
    let options = Inspector {
        defaults: defaults.as_mut_ptr(),
        initial_page: initial
            .filter(|page| page.last() == Some(&0))
            .map_or(null_mut(), |p| p.as_ptr().cast_mut()),
        ..Default::default()
    };
    // SAFETY: the field table, initial page, defaults and detached target
    // all outlive the modal call.
    let ok = fields.with_descriptor(title, draft.as_mut_ptr(), options, |ui| unsafe {
        inspect_render(ui)
    });
    ok.then_some(draft)
}

#[test]
fn render_adjustments_keep_pending_edits_and_nested_technique_fields() {
    let mut changes=json::Owned::from_bytes(br#"{"exposure":1.5,"sunDirection":30,"sunAngleId":"sun1","backdropImage":"photo","_reverseX":true,"techniques.camera":"lines"}"#).unwrap();
    let drawing =
        json::Owned::from_bytes(br#"{"renderBackdrops":[{"id":"photo","spherical":true}]}"#)
            .unwrap();
    let mut last = json::Owned::empty_object();
    let update = adjust_render_fields(
        changes.edit(),
        last.edit(),
        PlanRef::empty(),
        drawing.view(),
        PlanRef::empty(),
    );
    let patch = update.patch.view();
    assert!(patch.is(c"sunSource", c"angle") && patch.is(c"sunMode", c"fixed"));
    assert!(patch.is(c"backdrop", c"image") && patch.flag(c"backdropSpherical"));
    assert!(patch.has(c"autoExposure") && !patch.flag(c"autoExposure"));
    assert!(patch.property(c"techniques.camera").as_text() == c"lines");
    assert_eq!(patch.num(c"sliceXFrom"), -1.);
    assert!(!patch.has(c"_reverseX") && last.view().flag(c"_reverseX"));
    let again = adjust_render_fields(
        changes.edit(),
        last.edit(),
        PlanRef::empty(),
        drawing.view(),
        PlanRef::empty(),
    );
    assert!(again.refresh.is_empty());
}

#[test]
fn render_reset_restores_only_the_requested_panel() {
    let drawing = json::Owned::from_bytes(
        br#"{"rendering":{"sunIntensity":1.4,"lineWidth":3.5,"exposure":0.5}}"#,
    )
    .unwrap();
    let library = json::Owned::from_bytes(
        br#"{"render":{"settings":{"lineWidth":2,"sunMode":"fixed","sunIntensity":1.1}}}"#,
    )
    .unwrap();
    let mut changes = json::Owned::from_bytes(br#"{"_resetSun":true,"exposure":3}"#).unwrap();
    let mut last = json::Owned::empty_object();
    let update = adjust_render_fields(
        changes.edit(),
        last.edit(),
        PlanRef::empty(),
        drawing.view(),
        library.view(),
    );
    assert!(update.restored && update.refresh.contains(&c"sunMode"));
    assert_eq!(changes.view().num(c"sunIntensity"), 1.4);
    assert_eq!(changes.view().num(c"exposure"), 3.);
    assert!(!changes.view().has(c"lineWidth"));
}

fn render_backdrop_choices(images: PlanRef<'_>) -> Option<json::Owned> {
    if images.is_null() {
        return None;
    }
    // The combo needs the metadata. Keep the potentially large encoded
    // image data in the drawing and keep all row labels alive locally.
    let mut choices = json::Owned::empty_object();
    let mut rows = json::Owned::empty_array();
    for image in images.children() {
        let mut row = json::Owned::empty_object();
        for field in image.children() {
            if let Some(key) = field.key().filter(|&key| key != c"src") {
                row.edit().copy_value(key, field);
            }
        }
        rows.edit().append_owned(row);
    }
    choices.edit().replace(c"renderBackdrops", rows);
    choices.view().field(c"renderBackdrops").duplicate()
}

fn render_form(
    mut defaults: PlanEdit<'_>,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
) -> InspectorFields {
    let choices = InspectorChoices::new(
        library
            .property(c"render.modes")
            .duplicate()
            .unwrap_or_else(json::Owned::empty_array),
    );
    let images = render_backdrop_choices(drawing.field(c"renderBackdrops"));
    let mut modes = library
        .property(c"render.techniques")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    modes
        .edit()
        .merge_from(defaults.view().field(c"techniques"));
    defaults.replace(c"techniques", modes);
    defaults.set_flag(c"_reverseX", defaults.view().num(c"sliceXFrom") < 0.);
    defaults.set_flag(c"_reverseY", defaults.view().num(c"sliceYFrom") < 0.);
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Technique"),
            c"technique",
            wide_str!("Style"),
            CHOICE,
        )
        .shared_items(&choices);
    fields.add(
        wide_str!("Technique"),
        c"shadows",
        wide_str!("Cast shadows"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Technique"),
        c"reflections",
        wide_str!("Reflections"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Technique"),
        c"opaqueGlass",
        wide_str!("Opaque glass"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Technique"),
        c"hideFacingWalls",
        wide_str!("Hide facing walls"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Technique"),
        c"shadingContrast",
        wide_str!("Shading contrast"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Technique"),
            c"lineWidth",
            wide_str!("Line width (pixels)"),
            REAL_VALUE,
        )
        .range(1.25f64, 0.5f64, 6.);
    fields.add(
        wide_str!("Technique"),
        c"handDrawnOnTop",
        wide_str!("Overlay hand drawn edges"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Technique"),
            c"_resetStyle",
            wide_str!("Selected style"),
            ACTION_FIELD,
        )
        .options(c"Reset to Defaults");
    fields
        .add(
            wide_str!("Lighting"),
            c"exposure",
            wide_str!("Exposure"),
            REAL_VALUE,
        )
        .range(1.05f64, 0.05f64, 8.);
    fields.add(
        wide_str!("Lighting"),
        c"autoExposure",
        wide_str!("Automatic exposure"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Lighting"),
            c"toneMapping",
            wide_str!("Tone mapping"),
            CHOICE,
        )
        .options(c"aces=ACES|agx=AgX|hable=Hable|neutral=Neutral");
    fields
        .add(
            wide_str!("Lighting"),
            c"interiorAmbient",
            wide_str!("Interior ambient"),
            REAL_VALUE,
        )
        .range(1., 0., 3.);
    fields
        .add(
            wide_str!("Lighting"),
            c"daytimeAmbient",
            wide_str!("Daylight ambient"),
            REAL_VALUE,
        )
        .range(1., 0., 3.);
    fields
        .add(
            wide_str!("Lighting"),
            c"nighttimeAmbient",
            wide_str!("Night ambient"),
            REAL_VALUE,
        )
        .range(1., 0., 3.);
    fields
        .add(
            wide_str!("Lighting"),
            c"shadowIntensity",
            wide_str!("Shadow strength"),
            REAL_VALUE,
        )
        .range(0.55f64, 0., 1.);
    fields.add(
        wide_str!("Effects"),
        c"ao",
        wide_str!("Ambient occlusion"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Effects"),
            c"aoIntensity",
            wide_str!("Occlusion strength"),
            REAL_VALUE,
        )
        .range(1., 0., 2.);
    fields.add(
        wide_str!("Effects"),
        c"bloom",
        wide_str!("Bloom"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Effects"),
            c"bloomStrength",
            wide_str!("Bloom strength"),
            REAL_VALUE,
        )
        .range(0.35f64, 0., 3.);
    fields
        .add(
            wide_str!("Effects"),
            c"hue",
            wide_str!("Hue (degrees)"),
            REAL_VALUE,
        )
        .range(0., -180., 180.);
    fields
        .add(
            wide_str!("Effects"),
            c"saturation",
            wide_str!("Saturation"),
            REAL_VALUE,
        )
        .range(1., 0., 2.);
    fields
        .add(
            wide_str!("Effects"),
            c"brightness",
            wide_str!("Brightness"),
            REAL_VALUE,
        )
        .range(1., 0., 2.);
    fields
        .add(
            wide_str!("Backdrop"),
            c"backdrop",
            wide_str!("Background"),
            CHOICE,
        )
        .options(c"sky=Generated sky|color=Solid color|image=Imported picture");
    fields.add(
        wide_str!("Backdrop"),
        c"backgroundColor",
        wide_str!("Solid color"),
        HEX_COLOR,
    );
    {
        let image_field = fields.add(
            wide_str!("Backdrop"),
            c"backdropImage",
            wide_str!("Picture"),
            CHOICE,
        );
        if let Some(items) = images {
            image_field.items(items);
        }
    }
    fields.add(
        wide_str!("Backdrop"),
        c"backdropSpherical",
        wide_str!("Wrap around the camera"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Backdrop"),
            c"backdropRotation",
            wide_str!("Rotation (degrees)"),
            REAL_VALUE,
        )
        .range(0., -360., 360.);
    fields
        .add(
            wide_str!("Backdrop"),
            c"clouds",
            wide_str!("Cloud cover"),
            REAL_VALUE,
        )
        .range(0.25f64, 0., 1.);
    fields.add(
        wide_str!("Backdrop"),
        c"_timeColor",
        wide_str!("Match solid color to time of day"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Backdrop"),
        c"_remove",
        wide_str!("Remove chosen picture from plan"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Depth of Field"),
        c"dof",
        wide_str!("Depth of field"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Depth of Field"),
            c"fStop",
            wide_str!("Lens f-stop"),
            REAL_VALUE,
        )
        .range(4., 0.5f64, 64.);
    fields
        .add(
            wide_str!("Depth of Field"),
            c"focusDistance",
            wide_str!("Focus distance (0 for auto)"),
            DISTANCE,
        )
        .range(0., 0., 100000.);
    fields.add(
        wide_str!("Depth Cue"),
        c"depthCue",
        wide_str!("Fade distant objects"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Depth Cue"),
            c"depthStart",
            wide_str!("Start distance"),
            DISTANCE,
        )
        .range(0., 0., 100000.);
    fields
        .add(
            wide_str!("Depth Cue"),
            c"depthEnd",
            wide_str!("End distance"),
            DISTANCE,
        )
        .range(480., 0., 100000.);
    fields
        .add(
            wide_str!("Depth Cue"),
            c"depthOpacity",
            wide_str!("Fade strength"),
            REAL_VALUE,
        )
        .range(0.6f64, 0., 1.);
    fields.add(
        wide_str!("Depth Cue"),
        c"depthColor",
        wide_str!("Fade color"),
        HEX_COLOR,
    );
    fields.add(
        wide_str!("Cross Section"),
        c"sliceX",
        wide_str!("Cut from the left"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Cross Section"),
            c"sliceXPos",
            wide_str!("Horizontal distance"),
            DISTANCE,
        )
        .range(0., 0., 1000000.);
    fields.add(
        wide_str!("Cross Section"),
        c"_reverseX",
        wide_str!("Measure from right"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Cross Section"),
        c"sliceY",
        wide_str!("Cut from the back"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Cross Section"),
            c"sliceYPos",
            wide_str!("Depth"),
            DISTANCE,
        )
        .range(0., 0., 1000000.);
    fields.add(
        wide_str!("Cross Section"),
        c"_reverseY",
        wide_str!("Measure from front"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Cross Section"),
        c"sliceZ",
        wide_str!("Cut down from top"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Cross Section"),
            c"sliceZPos",
            wide_str!("Vertical distance"),
            DISTANCE,
        )
        .range(0., 0., 1000000.);
    fields.add(
        wide_str!("Materials"),
        c"glassColor",
        wide_str!("Glass house color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Materials"),
            c"glassOpacity",
            wide_str!("Glass house opacity"),
            REAL_VALUE,
        )
        .range(0.22f64, 0., 1.);
    fields.add(
        wide_str!("Materials"),
        c"clayColor",
        wide_str!("Clay color"),
        HEX_COLOR,
    );
    fields.add(
        wide_str!("Materials"),
        c"clayUseMaterial",
        wide_str!("Tint clay with materials"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Illustration"),
        c"warmColor",
        wide_str!("Warm color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Illustration"),
            c"warmBlend",
            wide_str!("Warm blend"),
            REAL_VALUE,
        )
        .range(0.3f64, 0., 1.);
    fields.add(
        wide_str!("Illustration"),
        c"coolColor",
        wide_str!("Cool color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Illustration"),
            c"coolBlend",
            wide_str!("Cool blend"),
            REAL_VALUE,
        )
        .range(0.35f64, 0., 1.);
    fields
        .add(
            wide_str!("Illustration"),
            c"watercolorEdges",
            wide_str!("Watercolor edges"),
            REAL_VALUE,
        )
        .range(1., 0., 3.);
    fields
        .add(
            wide_str!("Illustration"),
            c"watercolorGrain",
            wide_str!("Paper grain"),
            REAL_VALUE,
        )
        .range(1., 0., 3.);
    fields
        .add(
            wide_str!("Illustration"),
            c"watercolorBleed",
            wide_str!("Color bleed"),
            REAL_VALUE,
        )
        .range(1., 0., 3.);
    fields.add(
        wide_str!("Hand Drawn"),
        c"hdColor",
        wide_str!("Ink color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Hand Drawn"),
            c"hdThickness",
            wide_str!("Thickness (pixels)"),
            REAL_VALUE,
        )
        .range(1.5f64, 0.5f64, 6.);
    fields
        .add(
            wide_str!("Hand Drawn"),
            c"hdExtend",
            wide_str!("Overrun (pixels)"),
            REAL_VALUE,
        )
        .range(3., 0., 48.);
    fields
        .add(
            wide_str!("Hand Drawn"),
            c"hdAmplitude",
            wide_str!("Wobble amplitude"),
            REAL_VALUE,
        )
        .range(0.6f64, 0., 6.);
    fields
        .add(
            wide_str!("Hand Drawn"),
            c"hdFrequency",
            wide_str!("Wobble frequency"),
            REAL_VALUE,
        )
        .range(1., 0., 6.);
    fields.add(
        wide_str!("Duotone"),
        c"duoLight",
        wide_str!("Light color"),
        HEX_COLOR,
    );
    fields.add(
        wide_str!("Duotone"),
        c"duoDark",
        wide_str!("Dark color"),
        HEX_COLOR,
    );
    fields
        .add(
            wide_str!("Duotone"),
            c"duoDesaturation",
            wide_str!("Desaturation"),
            REAL_VALUE,
        )
        .range(1., 0., 1.);
    fields
        .add(
            wide_str!("Duotone"),
            c"duoTone",
            wide_str!("Tone balance"),
            REAL_VALUE,
        )
        .range(0.6f64, 0., 1.);
    fields
        .add(
            wide_str!("Ray Tracing"),
            c"ptBounces",
            wide_str!("Diffuse bounces"),
            INTEGER,
        )
        .range(6., 1., 20.);
    fields
        .add(
            wide_str!("Ray Tracing"),
            c"ptTransBounces",
            wide_str!("Transmission bounces"),
            INTEGER,
        )
        .range(8., 1., 30.);
    fields
        .add(
            wide_str!("Ray Tracing"),
            c"ptMaxSamples",
            wide_str!("Sample limit"),
            INTEGER,
        )
        .range(500., 1., 100000.);
    fields
        .add(
            wide_str!("Ray Tracing"),
            c"ptEnvironment",
            wide_str!("Day environment"),
            REAL_VALUE,
        )
        .range(1., 0., 10.);
    fields
        .add(
            wide_str!("Ray Tracing"),
            c"ptNightEnvironment",
            wide_str!("Night environment"),
            REAL_VALUE,
        )
        .range(1., 0., 10.);
    fields.add(
        wide_str!("Ray Tracing"),
        c"ptOnlyBackdrop",
        wide_str!("Use backdrop for environment"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Ray Tracing"),
        c"ptDenoise",
        wide_str!("Denoise ray traced images"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Default Techniques"),
            c"techniques.camera",
            wide_str!("Camera"),
            CHOICE,
        )
        .shared_items(&choices);
    fields
        .add(
            wide_str!("Default Techniques"),
            c"techniques.overview",
            wide_str!("Overview"),
            CHOICE,
        )
        .shared_items(&choices);
    fields
        .add(
            wide_str!("Default Techniques"),
            c"techniques.elevation",
            wide_str!("Elevation"),
            CHOICE,
        )
        .shared_items(&choices);
    fields
        .add(
            wide_str!("Default Techniques"),
            c"techniques.cameraAlt",
            wide_str!("Alternate camera"),
            CHOICE,
        )
        .shared_items(&choices);
    fields
        .add(
            wide_str!("Default Techniques"),
            c"techniques.overviewAlt",
            wide_str!("Alternate overview"),
            CHOICE,
        )
        .shared_items(&choices);
    fields
        .add(
            wide_str!("Default Techniques"),
            c"techniques.elevationAlt",
            wide_str!("Alternate elevation"),
            CHOICE,
        )
        .shared_items(&choices);
    fields.add(
        wide_str!("Default Techniques"),
        c"_defaults",
        wide_str!("Use all settings as plan defaults"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Default Techniques"),
        c"_styleDefault",
        wide_str!("Use current style settings as defaults"),
        CHECK_BOX,
    );
    fields
}

#[derive(Default)]
struct RenderEffects {
    edited: bool,
    clear_image: bool,
}

fn apply_render_form(
    mut drawing: PlanEdit<'_>,
    tabs: PlanEdit<'_>,
    mut defaults: PlanEdit<'_>,
    mut patch: PlanEdit<'_>,
    library: PlanRef<'_>,
) -> RenderEffects {
    let mut effects = RenderEffects::default();
    let source = if patch.view().has(c"backdropImage") {
        patch.view()
    } else {
        defaults.view()
    };
    let images = drawing.view().field(c"renderBackdrops");
    if let Some(index) = images.id_index(source.text(c"backdropImage")) {
        let asset = images.at(index);
        if patch.view().flag(c"_remove") {
            let key = asset.id().to_owned();
            clear_image_use(defaults.reborrow(), &key);
            clear_image_use(patch.reborrow(), &key);
            if discard_backdrop(drawing.reborrow(), &key) {
                clear_view_images(tabs, &key);
                effects.clear_image = true;
                effects.edited = true;
            }
            patch.set_text(c"backdropImage", c"");
            if patch.view().is(c"backdrop", c"image") {
                patch.set_text(c"backdrop", c"sky");
            }
        } else if patch.view().has(c"backdropSpherical")
            && patch.view().flag(c"backdropSpherical") != asset.flag(c"spherical")
        {
            drawing
                .field(c"renderBackdrops")
                .at(index)
                .set_flag(c"spherical", patch.view().flag(c"backdropSpherical"));
            effects.edited = true;
        }
    }
    patch.unset(c"_remove");
    if patch.view().flag(c"_styleDefault") && !patch.view().flag(c"_defaults") {
        if let Some(mut look) = defaults.view().duplicate() {
            look.edit().merge_from(patch.view());
            copy_panel(
                drawing.ensure_object(c"rendering"),
                look.view(),
                mode_index(look.view().text(c"technique")),
            );
            effects.edited = true;
        }
    }
    patch.unset(c"_styleDefault");
    if patch.view().flag(c"_defaults") {
        patch.unset(c"_defaults");
        defaults.unset(c"_reverseX");
        defaults.unset(c"_reverseY");
        defaults.merge_from(patch.view());
        sanitize_render(defaults.reborrow(), library);
        drawing
            .ensure_object(c"rendering")
            .merge_from(defaults.view());
        effects.edited = true;
    }
    effects
}

/// # Safety
/// Run on the active editor thread. All modal inputs are detached and
/// no plan, tab or catalog borrow survives a synchronous notification.
unsafe fn render_dialog(cmd: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let mut defaults = unsafe { active_render_settings() };
    let mut fields = render_form(
        defaults.edit(),
        unsafe { PlanRef::from_raw(scene_library().data) },
        unsafe { PlanRef::from_raw(plan()) },
    );
    let page: &[u16] = match cmd {
        R_DEPTH => wide_str!("Depth Cue"),
        R_SLICE => wide_str!("Cross Section"),
        R_BACKDROP => wide_str!("Backdrop"),
        _ => wide_str!("Technique"),
    };
    let Some(mut patch) = (unsafe {
        edit_render_settings(
            wide_str!("Rendering Technique Options"),
            &mut fields,
            &mut defaults,
            Some(page),
        )
    }) else {
        return;
    };
    if !mark.current() || !view.current() {
        return;
    }
    // SAFETY: reacquire the original drawing and independent tab roots
    // after the modal dialog. Finish editing before notifying the window.
    let effects = apply_render_form(
        unsafe { PlanEdit::from_raw(plan()) },
        unsafe { PlanEdit::from_raw(app().render_tabs.get()) },
        defaults.edit(),
        patch.edit(),
        unsafe { PlanRef::from_raw(scene_library().data) },
    );
    if effects.clear_image {
        clear_backdrop();
    }
    if effects.edited && mark.current() && view.current() {
        unsafe {
            changed(true);
        }
    }
    if mark.same_drawing() && view.current() {
        unsafe {
            change_render_settings(patch);
        }
    }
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

struct SliceAxis {
    id: i32,
    plane: &'static std::ffi::CStr,
    distance: &'static std::ffi::CStr,
    side: Option<&'static std::ffi::CStr>,
    extent: f64,
    from_eye: bool,
    reverse: bool,
    manual: bool,
    enabled: bool,
    position: f64,
}

impl SliceAxis {
    fn refresh(
        &mut self,
        window: DialogWindow<'_>,
        loading: bool,
        slide: Option<i32>,
        mut patch: PlanEdit<'_>,
    ) {
        if slide.is_some() {
            window.check(10 + self.id, true);
        }
        let on = window.checked(10 + self.id);
        if self.side.is_some() && on && !loading && !self.enabled && !self.manual {
            window.check(40 + self.id, self.from_eye);
        }
        self.enabled = on;
        self.reverse = self.side.is_some() && window.checked(40 + self.id);
        if let Some(value) = slide {
            self.position = f64::from(value) * self.extent / 2000.;
        } else if let Some(track) = self.track(window) {
            track.set((2000. * clamp(self.position / self.extent, 0., 1.)).round() as i32);
        }
        if self.side.is_some() {
            let text: &[u16] = match (self.id, self.reverse) {
                (0, false) => wide_str!("From left"),
                (0, true) => wide_str!("From right"),
                (_, false) => wide_str!("From back"),
                (_, true) => wide_str!("From front"),
            };
            window.child_text(10 + self.id, text);
        }
        if window.is_live() && (slide.is_some() || !window.edit_modified(30 + self.id)) {
            // SAFETY: format into owned text on the editor thread, before
            // sending any message that could close or replace the drawing.
            let label = plan_length_text(unsafe { PlanRef::from_raw(plan()) }, self.position);
            let mut text = [0; 64];
            append_wide(&mut text, &label);
            window.child_text(30 + self.id, &text);
            window.mark_edited(30 + self.id, false);
            window.child_text(52, wide_str!(""));
        }
        patch.set_flag(self.plane, on);
        patch.set_number(self.distance, self.position);
        if let Some(key) = self.side {
            patch.set_number(key, if self.reverse { -1. } else { 1. });
        }
    }
    fn track<'a>(&self, window: DialogWindow<'a>) -> Option<DialogSlider<'a>> {
        // SAFETY: the section dialog provides a trackbar for each axis.
        // Attachment also checks its class and window registration.
        unsafe { DialogSlider::attach(window, 20 + self.id) }
    }
    fn load(&self, window: DialogWindow<'_>) {
        if let Some(track) = self.track(window) {
            track.range(0, 2000, 200);
        }
        window.edit_limit(30 + self.id, 127);
        window.check(10 + self.id, self.enabled);
        if self.side.is_some() {
            window.check(40 + self.id, self.reverse);
        }
    }
    fn reset(&mut self, window: DialogWindow<'_>) {
        self.position = 0.;
        self.manual = false;
        window.mark_edited(30 + self.id, false);
        window.check(10 + self.id, false);
        if self.side.is_some() {
            window.check(40 + self.id, self.from_eye);
        }
    }
    fn read(&mut self, window: DialogWindow<'_>) -> bool {
        let Some(distance) = window
            .read_exact_child(30 + self.id, &mut [0; 128])
            .and_then(|text| {
                // SAFETY: no message is dispatched during this read.
                slice_distance(&text, plan_units(unsafe { PlanRef::from_raw(plan()) }))
            })
        else {
            window.child_text(52, wide_str!("Enter a valid distance of zero or more."));
            return false;
        };
        self.position = distance;
        window.mark_edited(30 + self.id, false);
        window.check(10 + self.id, true);
        true
    }
}

fn slice_distance(text: &std::ffi::CStr, unit: i32) -> Option<f64> {
    length_inches(text.to_bytes(), unit).filter(|x| (0.0..=1_000_000.).contains(x))
}

struct Sliders {
    axes: [SliceAxis; 3],
    patch: json::Owned,
    preview: RenderPreview,
}

fn slice_axes(options: PlanRef<'_>, extent: ModelExtent, eye: PlanRef<'_>) -> [SliceAxis; 3] {
    let ModelExtent {
        bounds: b,
        low,
        high,
    } = extent;
    let near_x = b.valid && eye.num(c"x") > (b.hi.x + b.lo.x) * 0.5;
    let near_y = b.valid && eye.num(c"z") > (b.hi.y + b.lo.y) * 0.5;
    [
        (
            0,
            c"sliceX",
            c"sliceXPos",
            Some(c"sliceXFrom"),
            b.hi.x - b.lo.x,
            near_x,
        ),
        (
            1,
            c"sliceY",
            c"sliceYPos",
            Some(c"sliceYFrom"),
            b.hi.y - b.lo.y,
            near_y,
        ),
        (2, c"sliceZ", c"sliceZPos", None, high - low, false),
    ]
    .map(|(id, plane, distance, side, span, from_eye)| {
        let enabled = options.flag(plane);
        let reverse = if enabled {
            side.is_some_and(|key| options.num(key) < 0.)
        } else {
            from_eye
        };
        SliceAxis {
            id,
            plane,
            distance,
            side,
            extent: span.max(1.),
            enabled,
            position: options.num(distance),
            from_eye,
            reverse,
            manual: false,
        }
    })
}

impl Sliders {
    fn publish(&self, window: DialogWindow<'_>) {
        if !window.is_live() || !self.preview.current() {
            return;
        }
        if let Some(patch) = self.patch.view().duplicate() {
            self.preview.update(patch);
            app().rebuild.set(true);
            // SAFETY: this redraw is on the active view's editor thread.
            unsafe {
                redraw();
            }
        }
    }

    fn place(window: DialogWindow<'_>) {
        let mut parent = tagRECT::default();
        let mut r = tagRECT::default();
        // SAFETY: both output rectangles live through the calls. Only
        // reposition the bound dialog if it still belongs to this form.
        if window.is_live()
            && unsafe { GetWindowRect(app().main.get(), &mut parent) } != 0
            && unsafe { GetWindowRect(window.handle, &mut r) } != 0
            && window.is_live()
        {
            let left = parent
                .right
                .saturating_sub(r.right)
                .saturating_add(r.left)
                .saturating_sub(20);
            unsafe {
                SetWindowPos(
                    window.handle,
                    null_mut(),
                    parent.left.max(left),
                    parent.top.saturating_add(100),
                    0,
                    0,
                    4 | 1,
                );
            }
        }
    }

    /// # Safety
    /// Resource 209 dispatches only on the editor thread. The modal form
    /// owns this state and defers recursive notifications while it is in use.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !self.preview.current() {
            if matches!(msg, 272 | 273 | 276) {
                window.end(false);
                return 1;
            }
            return 0;
        }
        match msg {
            272 => {
                for axis in &mut self.axes {
                    axis.load(window);
                    axis.refresh(window, true, None, self.patch.edit());
                }
                self.publish(window);
                Self::place(window);
            }
            276 if lp != 0 => {
                for axis in &mut self.axes {
                    if let Some(value) = axis.track(window).and_then(|bar| bar.position_from(lp)) {
                        axis.refresh(window, false, Some(value), self.patch.edit());
                        self.publish(window);
                        break;
                    }
                }
            }
            273 => {
                let cmd = (wp & 0xffff) as i32;
                let lost_focus = (wp >> 16) & 0xffff == 512;
                match cmd {
                    2 => window.end(false),
                    1 | 51 => {
                        for axis in &mut self.axes {
                            if window.edit_modified(30 + axis.id) {
                                if !axis.read(window) {
                                    window.focus_edit(30 + axis.id, true);
                                    return 1;
                                }
                                axis.refresh(window, false, None, self.patch.edit());
                            }
                        }
                        self.publish(window);
                        window.end_with(i64::from(cmd));
                    }
                    50 => {
                        for axis in &mut self.axes {
                            axis.reset(window);
                            axis.refresh(window, false, None, self.patch.edit());
                        }
                        self.publish(window);
                    }
                    _ => {
                        let Some(axis) = self.axes.iter_mut().find(|a| {
                            cmd == 10 + a.id
                                || (a.side.is_some() && cmd == 40 + a.id)
                                || (lost_focus && cmd == 30 + a.id)
                        }) else {
                            return 0;
                        };
                        if cmd == 10 + axis.id {
                            if !window.checked(cmd) {
                                axis.manual = false;
                            }
                        } else if cmd == 40 + axis.id {
                            axis.manual = true;
                        } else if !window.edit_modified(cmd) || !axis.read(window) {
                            return 1;
                        }
                        axis.refresh(window, false, None, self.patch.edit());
                        self.publish(window);
                    }
                }
            }
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// On the editor thread with live drawing, catalog and camera state.
unsafe fn slide_view() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let extent = model_extent(unsafe { PlanRef::from_raw(scene_library().data) }, unsafe {
        PlanRef::from_raw(plan())
    });
    let options = unsafe { active_render_settings() };
    let lens = unsafe { captured_camera() };
    let axes = slice_axes(options.view(), extent, lens.view().field(c"position"));
    let sliders = Sliders {
        axes,
        patch: json::Owned::empty_object(),
        preview: unsafe { RenderPreview::begin() },
    };
    // SAFETY: this resource owns the three trackbars and their edits.
    let (answer, sliders) = unsafe { run_form(app().main.get(), 209, sliders, Sliders::message) };
    let patch = sliders.preview.finish();
    let accepted = matches!(answer, 1 | 51) && patch.is_some();
    if let Some(patch) = patch.filter(|_| accepted) {
        unsafe {
            change_render_settings(patch);
        }
    }
    app().rebuild.set(true);
    unsafe {
        redraw();
    }
    if answer == 51 && accepted && mark.same_drawing() && view.current() {
        unsafe {
            render_dialog(R_SLICE);
        }
    }
}

#[test]
fn section_input_accepts_plan_units_and_rejects_invalid_distances() {
    assert_eq!(slice_distance(c"2' 6 1/2\"", INCHES), Some(30.5));
    assert_eq!(slice_distance(c"254 mm", INCHES), Some(10.));
    assert_eq!(slice_distance(c"0", INCHES), Some(0.));
    assert_eq!(slice_distance(c"1000000 in", INCHES), Some(1_000_000.));
    for invalid in [c"-1", c"", c"NaN", c"1000001 in", c"4z"] {
        assert_eq!(slice_distance(invalid, INCHES), None);
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct PictureSize {
    width: i32,
    height: i32,
}

impl PictureSize {
    fn from_view(settings: PlanRef<'_>, width: i32, height: i32) -> Option<Self> {
        if width < 1 || height < 1 {
            return None;
        }
        let (w, h) = (f64::from(width), f64::from(height));
        let (w, h) = match settings.text(c"size").to_bytes() {
            b"view" => (w, h),
            b"double" => (w * 2., h * 2.),
            b"view4" => (w * 4., h * 4.),
            b"square" => (2048., 2048.),
            b"hd" => (1920., 1080.),
            b"qhd" => (2560., 1440.),
            b"4k" => (3840., 2160.),
            b"pixels" => (settings.num(c"w"), settings.num(c"h")),
            b"inches" => {
                let dpi = settings.number(c"dpi", 300.);
                if !(36.0..=1200.).contains(&dpi) {
                    return None;
                }
                (
                    (settings.num(c"inW") * dpi).round(),
                    (settings.num(c"inH") * dpi).round(),
                )
            }
            _ => return None,
        };
        let side = |v: f64| ((16.0..=8192.0).contains(&v) && v == v.round()).then_some(v as i32);
        let (width, height) = (side(w)?, side(h)?);
        (width.checked_mul(height)? <= 16_777_216).then_some(Self { width, height })
    }

    fn apply(mut settings: PlanEdit<'_>, width: i32, height: i32) -> Option<Self> {
        let size = Self::from_view(settings.view(), width, height)?;
        settings.set_number(c"width", f64::from(size.width));
        settings.set_number(c"height", f64::from(size.height));
        Some(size)
    }
}

/// # Safety
/// The settings pointer is null or a writable JSON object for this call.
#[no_mangle]
pub unsafe extern "C" fn picture_size(o: *mut Json, width: i32, height: i32) -> bool {
    PictureSize::apply(unsafe { PlanEdit::from_raw(o) }, width, height).is_some()
}

const PICTURE_DIMS: [&std::ffi::CStr; 4] = [c"w", c"h", c"inW", c"inH"];

fn picture_defaults(
    mut settings: PlanEdit<'_>,
    render: PlanRef<'_>,
    width: i32,
    height: i32,
    samples: i32,
) -> Option<f64> {
    if width < 1 || height < 1 {
        return None;
    }
    let aspect = f64::from(width) / f64::from(height);
    settings.set_text(c"size", c"view");
    settings.set_text(c"format", c"png");
    settings.set_number(c"quality", 92.);
    settings.set_number(c"dpi", 300.);
    settings.set_flag(c"lock", true);
    settings.set_number(c"w", clamp(f64::from(width) * 2., 16., 8192.));
    settings.set_number(c"h", clamp(f64::from(height) * 2., 16., 8192.));
    settings.set_number(c"inW", 10.);
    settings.set_number(c"inH", clamp((1000. / aspect).round() / 100., 0.5, 200.));
    settings.set_number(c"samples", render.num(c"ptMaxSamples").max(64.));
    settings.set_number(c"bounces", render.num(c"ptBounces"));
    settings.set_flag(c"current", samples > 0);
    Some(aspect)
}

struct PictureForm {
    aspect: f64,
    previous: std::cell::Cell<[f64; 4]>,
    options: RefCell<json::Owned>,
    samples: i32,
    refreshing: std::cell::Cell<bool>,
}

struct PictureUpdate {
    quality: bool,
    pixels: bool,
    inches: bool,
    changed: Vec<&'static std::ffi::CStr>,
    size: Option<PictureSize>,
}

impl PictureForm {
    fn adjust(&self, mut edits: PlanEdit<'_>, width: i32, height: i32) -> PictureUpdate {
        let options = self.options.borrow();
        let base = options.view();
        let choice = |key: &std::ffi::CStr| {
            if edits.view().has(key) {
                edits.view().text(key)
            } else {
                base.text(key)
            }
        };
        let pixels = choice(c"size") == c"pixels";
        let inches = choice(c"size") == c"inches";
        let quality = choice(c"format") != c"png";
        let lock = edits.view().option(c"lock", base.flag(c"lock"));
        let mut previous = self.previous.get();
        let mut changed = Vec::new();
        for (i, key) in PICTURE_DIMS.into_iter().enumerate() {
            let value = edits.view().number(key, base.num(key));
            if value == previous[i] {
                continue;
            }
            previous[i] = value;
            if !lock || !(if i < 2 { pixels } else { inches }) {
                continue;
            }
            let scaled = if i % 2 == 1 {
                value * self.aspect
            } else {
                value / self.aspect
            };
            let next = if i < 2 {
                clamp(scaled.round(), 16., 8192.)
            } else {
                clamp((scaled * 100.).round() / 100., 0.5, 200.)
            };
            // Dims are the two adjacent width and height pairs.
            let other = i ^ 1;
            previous[other] = next;
            edits.set_number(PICTURE_DIMS[other], next);
            changed.push(PICTURE_DIMS[other]);
        }
        self.previous.set(previous);
        let size = edited_draft(base, edits.view())
            .and_then(|draft| PictureSize::from_view(draft.view(), width, height));
        PictureUpdate {
            quality,
            pixels,
            inches,
            changed,
            size,
        }
    }
    fn tracing(&self, changes: PlanRef<'_>) -> (bool, bool) {
        let options = self.options.borrow();
        let base = options.view();
        let current = if changes.has(c"size") { changes } else { base };
        let live = current.is(c"size", c"view") && self.samples > 0;
        (
            live,
            !live || !changes.option(c"current", base.flag(c"current")),
        )
    }
}

unsafe extern "C" fn picture_edit(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(form) = InspectorContext::<PictureForm>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    if form.refreshing.get() {
        return;
    }
    let _guard = TemporaryCell::new(&form.refreshing, true);
    if ui.on_page(wide_str!("Physically Based")) {
        let Some((live, trace)) = ui.edit(|changes| form.tracing(changes.view())) else {
            return;
        };
        ui.enable_input(c"current", live);
        ui.enable_input(c"samples", trace);
        ui.enable_input(c"bounces", trace);
    } else if ui.on_page(wide_str!("Picture")) {
        let Some(update) =
            ui.edit(|changes| form.adjust(changes, app().width.get(), app().height.get()))
        else {
            return;
        };
        ui.enable_input(c"quality", update.quality);
        for key in [c"w", c"h"] {
            ui.enable_input(key, update.pixels);
        }
        for key in [c"inW", c"inH", c"dpi"] {
            ui.enable_input(key, update.inches);
        }
        ui.enable_input(c"lock", update.pixels || update.inches);
        for key in update.changed {
            ui.refresh(key);
        }
        if let Some(size) = update.size {
            let mut summary = [0; 96];
            append_wide(
                &mut summary,
                &format!("Output size   {} x {} pixels", size.width, size.height),
            );
            ui.hint(&summary);
        } else {
            ui.hint(wide_str!(
                "Use 16 to 8192 pixels per side and up to 16 megapixels."
            ));
        }
    }
}

fn picture_fields(traced: bool, live_samples: i32) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Picture"),
            c"format",
            wide_str!("File format"),
            CHOICE,
        )
        .options(c"png=PNG|jpg=JPEG|webp=WebP");
    fields
        .add(
            wide_str!("Picture"),
            c"quality",
            wide_str!("Quality (%)"),
            INTEGER,
        )
        .range(92., 10., 100.);
    fields.add(wide_str!("Picture"),c"size",wide_str!("Image size"),CHOICE).options(c"view=Current view|double=Double view size|view4=Current view 4x|square=Square 2048 x 2048|hd=HD 1920 x 1080|qhd=QHD 2560 x 1440|4k=4K UHD 3840 x 2160|pixels=Custom pixels|inches=Custom inches");
    fields
        .add(
            wide_str!("Picture"),
            c"w",
            wide_str!("Width (pixels)"),
            INTEGER,
        )
        .range(1280., 16., 8192.);
    fields
        .add(
            wide_str!("Picture"),
            c"h",
            wide_str!("Height (pixels)"),
            INTEGER,
        )
        .range(720., 16., 8192.);
    fields
        .add(
            wide_str!("Picture"),
            c"inW",
            wide_str!("Width (inches)"),
            REAL_VALUE,
        )
        .range(10., 0.5f64, 200.);
    fields
        .add(
            wide_str!("Picture"),
            c"inH",
            wide_str!("Height (inches)"),
            REAL_VALUE,
        )
        .range(7., 0.5f64, 200.);
    fields
        .add(
            wide_str!("Picture"),
            c"dpi",
            wide_str!("Resolution (DPI)"),
            INTEGER,
        )
        .range(300., 36., 1200.);
    fields
        .add(
            wide_str!("Picture"),
            c"lock",
            wide_str!("Lock aspect ratio"),
            CHECK_BOX,
        )
        .initial(1.);
    if traced {
        let mut current = [0; 100];
        append_wide(
            &mut current,
            &format!("Use current preview ({live_samples} samples)"),
        );
        fields.add(
            wide_str!("Physically Based"),
            c"current",
            &current,
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Physically Based"),
                c"samples",
                wide_str!("Ray tracing samples"),
                INTEGER,
            )
            .range(64., 1., 100000.);
        fields
            .add(
                wide_str!("Physically Based"),
                c"bounces",
                wide_str!("Light bounces"),
                INTEGER,
            )
            .range(6., 1., 20.);
    }
    fields
}

/// # Safety
/// Called on the editor thread with a live view and rendering resources.
unsafe fn choose_picture_settings(settings: &mut json::Owned, traced: bool) -> bool {
    let (width, height) = (app().width.get(), app().height.get());
    if width < 1 || height < 1 {
        return false;
    }
    let drawing = DrawingMark::capture();
    let view = ViewMark::capture();
    let render = unsafe { active_render_settings() };
    let samples = if traced {
        unsafe { trace_samples() }
    } else {
        0
    };
    let Some(aspect) = picture_defaults(settings.edit(), render.view(), width, height, samples)
    else {
        return false;
    };
    let previous = PICTURE_DIMS.map(|key| settings.view().num(key));
    let form = Rc::new(PictureForm {
        aspect,
        previous: std::cell::Cell::new(previous),
        samples,
        options: RefCell::new(settings.view().duplicate().expect("owned settings")),
        refreshing: std::cell::Cell::new(false),
    });
    let Some(ticket) = InspectorContext::register(Rc::clone(&form)) else {
        return false;
    };
    let mut fields = picture_fields(traced, samples);
    while view.current() && DrawingMark::capture() == drawing {
        let ui = Inspector {
            context: ticket.token(),
            on_edit: Some(picture_edit),
            ..Default::default()
        };
        // SAFETY: the detached options, ticket and fields remain live
        // until the inspector has closed and released all callbacks.
        if !unsafe { fields.edit_using(wide_str!("Export Picture"), settings, ui) }
            || !view.current()
            || DrawingMark::capture() != drawing
        {
            return false;
        }
        if PictureSize::apply(settings.edit(), app().width.get(), app().height.get()).is_some() {
            return true;
        }
        // Keep the accepted fields as the initial state for a retry.
        form.options
            .replace(settings.view().duplicate().expect("owned settings"));
        unsafe {
            notice(wide_ptr!(
                "Choose a size from 16 to 8192 pixels per side and up to 16 megapixels."
            ));
        }
    }
    false
}

/// # Safety
/// On the editor thread, lend a writable options root through the
/// synchronous modal call. The dialog edits an independent draft.
#[no_mangle]
pub unsafe extern "C" fn picture_options(o: *mut Json, traced: bool) -> bool {
    if !on_editor_thread() || app().width.get() < 1 || app().height.get() < 1 {
        return false;
    }
    let Some(mut draft) = unsafe { PlanRef::from_raw(o) }.duplicate() else {
        return false;
    };
    let accepted = unsafe { choose_picture_settings(&mut draft, traced) };
    // Preserve the native result, including the initialized defaults on
    // cancellation. Only the caller owns the original root.
    unsafe { PlanEdit::from_raw(o) }.replace_contents(draft) && accepted
}

/// # Safety
/// The editor and graphics resources must remain live on this thread.
/// Keep all paths and settings local through any native rendering work.
unsafe fn write_picture(
    path: &DrawingPath,
    mut options: json::Owned,
    size: PictureSize,
    traced: bool,
) -> bool {
    if !traced {
        unsafe { capture_picture(path.as_ptr(), size.width, size.height, options.as_mut_ptr()) }
    } else if options.view().is(c"size", c"view") && options.view().flag(c"current") {
        unsafe { save_live_preview(path.as_ptr(), options.as_mut_ptr()) }
    } else {
        unsafe { render_media(path.as_ptr(), R_EXPORT, options.as_mut_ptr(), null_mut()) }
    }
}

/// # Safety
/// On the editor thread supply a terminated path and writable options.
/// Only the initial copy and size update borrow native input.
#[no_mangle]
pub unsafe extern "C" fn export_picture(path: *mut u16, o: *mut Json, traced: bool) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(path) = (unsafe { DrawingPath::from_native(path) }) else {
        return false;
    };
    let mut settings = unsafe { PlanEdit::from_raw(o) };
    let Some(size) = PictureSize::apply(settings.reborrow(), app().width.get(), app().height.get())
    else {
        return false;
    };
    let Some(options) = settings.into_view().duplicate() else {
        return false;
    };
    unsafe { write_picture(&path, options, size, traced) }
}

/// # Safety
/// Run on the editor's window thread. View changes and both dialogs can
/// dispatch other commands before returning.
unsafe fn export_dialog() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    if app().view.get() == PLAN_VIEW {
        unsafe {
            show_view(ORBIT_VIEW);
        }
        if app().view.get() == PLAN_VIEW || !mark.current() {
            return;
        }
    }
    let view = ViewMark::capture();
    let render = unsafe { active_render_settings() };
    let traced = mode_command(render.view()) == R_PBR
        && !unsafe { orthographic_view() }
        && !study_running()
        && !walk_playing()
        && !app().mep_xray.get()
        && !recording_active();
    let mut options = json::Owned::empty_object();
    if !unsafe { choose_picture_settings(&mut options, traced) }
        || !mark.current()
        || !view.current()
    {
        return;
    }
    let title = unsafe { PlanRef::from_raw(app().lens.get()) }.text(c"name");
    let title = if title.is_empty() { c"3D View" } else { title };
    let Some(request) = PictureRequest::new(
        &DrawingPath::current(&app()),
        options.view(),
        Some(title),
        c"",
    ) else {
        return;
    };
    let Some(path) = (unsafe { request.choose() }) else {
        return;
    };
    if !mark.current() || !view.current() {
        return;
    }
    let ok = PictureSize::apply(options.edit(), app().width.get(), app().height.get())
        .is_some_and(|size| unsafe { write_picture(&path, options, size, traced) });
    if !ok {
        unsafe {
            notice(wide_ptr!(
                "Could not save the picture. Check the file location and image size."
            ));
        }
    }
}

#[test]
fn custom_pictures_check_each_side_and_the_total_before_recording_dimensions() {
    let mut draft =
        json::Owned::from_bytes(br#"{"size":"pixels","width":32,"height":18}"#).unwrap();
    for (w, h) in [
        (15., 1024.),
        (32.5, 400.),
        (8193., 16.),
        (8192., 2049.),
        (4097., 4096.),
    ] {
        draft.edit().set_number(c"w", w);
        draft.edit().set_number(c"h", h);
        let stamp = draft.view().stamp(0);
        assert!(PictureSize::apply(draft.edit(), 1280, 720).is_none());
        assert_eq!(draft.view().stamp(0), stamp);
    }
    draft.edit().set_text(c"size", c"view4");
    assert_eq!(
        PictureSize::apply(draft.edit(), 2048, 512),
        Some(PictureSize {
            width: 8192,
            height: 2048
        })
    );
    assert!(PictureSize::apply(draft.edit(), i32::MAX, i32::MAX).is_none());
}

#[test]
fn picture_aspect_updates_do_not_follow_disabled_dimensions() {
    let mut initial = json::Owned::empty_object();
    let aspect = picture_defaults(initial.edit(), PlanRef::empty(), 800, 600, 7).unwrap();
    let previous = PICTURE_DIMS.map(|key| initial.view().num(key));
    let form = PictureForm {
        aspect,
        previous: std::cell::Cell::new(previous),
        samples: 7,
        options: RefCell::new(initial),
        refreshing: std::cell::Cell::new(false),
    };
    assert_eq!(form.tracing(PlanRef::empty()), (true, false));
    let mut edits =
        json::Owned::from_bytes(br#"{"size":"inches","inW":4,"dpi":60,"w":400}"#).unwrap();
    let info = form.adjust(edits.edit(), 800, 600);
    assert_eq!(
        info.size,
        Some(PictureSize {
            width: 240,
            height: 180
        })
    );
    assert_eq!(info.changed, [c"inH"]);
    assert_eq!(form.tracing(edits.view()), (false, true));
    edits.edit().set_flag(c"lock", false);
    edits.edit().set_number(c"inH", 6.);
    let info = form.adjust(edits.edit(), 800, 600);
    assert!(info.changed.is_empty());
    assert_eq!(
        info.size,
        Some(PictureSize {
            width: 240,
            height: 360
        })
    );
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
