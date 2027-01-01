use crate::*;
fn view_aspect() -> f64 {
    return if app().width.get() != 0 && app().height.get() != 0 {
        ((app().width.get() as f64) / (app().height.get() as f64))
    } else {
        1.5f64
    };
}

/// # Safety
/// Called on the editor thread. A non-null initial panel name must
/// be terminated and readable until the initial copy.
#[no_mangle]
pub unsafe extern "C" fn camera_default_page(page: *mut u16) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let mut draft = unsafe { PlanRef::from_raw(plan()) }
        .settings()
        .field(c"cameraDefaults")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Camera"),
            c"bumpWalls",
            wide_str!("Stop at walls"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Camera"),
            c"alwaysShowActive",
            wide_str!("Show active view in plan"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Camera"),
            c"eyeHeight",
            wide_str!("Eye height"),
            DISTANCE,
        )
        .range(60., -12000., 12000.);
    fields
        .add(
            wide_str!("Camera"),
            c"fov",
            wide_str!("Field of view (degrees)"),
            REAL_VALUE,
        )
        .range(55., 5., 150.);
    fields
        .add(
            wide_str!("Camera"),
            c"pitch",
            wide_str!("Tilt (degrees)"),
            REAL_VALUE,
        )
        .range(0., -80., 80.);
    fields
        .add(
            wide_str!("Camera"),
            c"cameraShadows",
            wide_str!("Show shadows"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Overviews"),
            c"floorFov",
            wide_str!("Floor view angle (degrees)"),
            REAL_VALUE,
        )
        .range(50., 5., 150.);
    fields
        .add(
            wide_str!("Overviews"),
            c"floorLower",
            wide_str!("Show lower floors"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Overviews"),
            c"floorPoche",
            wide_str!("Fill cut surfaces"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Overviews"),
            c"orthoShadows",
            wide_str!("Orthographic shadows"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Overviews"),
            c"orthoFloorLower",
            wide_str!("Lower floors in ortho"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Overviews"),
            c"orthoFloorPoche",
            wide_str!("Fill cuts in ortho"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Sections"),
            c"sectionPoche",
            wide_str!("Fill cut surfaces"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Sections"),
            c"sectionBackClip",
            wide_str!("Back clip (0 for none)"),
            DISTANCE,
        )
        .range(0., 0., 1000000.);
    fields.add(
        wide_str!("Sections"),
        c"sectionClipSides",
        wide_str!("Clip at line ends"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Sections"),
            c"sectionBackdrop",
            wide_str!("Backdrop"),
            CHOICE,
        )
        .options(c"plan=Paper|custom=Custom color");
    fields
        .add(
            wide_str!("Sections"),
            c"sectionBackdropColor",
            wide_str!("Custom color"),
            HEX_COLOR,
        )
        .options(c"#ffffff");
    fields
        .add(
            wide_str!("Sections"),
            c"backClippedPoche",
            wide_str!("Fill back-clipped cuts"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Wall elevations"),
            c"wallPoche",
            wide_str!("Fill cut surfaces"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Wall elevations"),
            c"wallBackdrop",
            wide_str!("Backdrop"),
            CHOICE,
        )
        .options(c"plan=Paper|custom=Custom color");
    fields
        .add(
            wide_str!("Wall elevations"),
            c"wallBackdropColor",
            wide_str!("Custom color"),
            HEX_COLOR,
        )
        .options(c"#ffffff");
    fields
        .add(
            wide_str!("Walkthrough"),
            c"pathEyeHeight",
            wide_str!("Eye height"),
            DISTANCE,
        )
        .range(60., -12000., 12000.);
    fields
        .add(
            wide_str!("Walkthrough"),
            c"pathSpeed",
            wide_str!("Speed (inches per second)"),
            REAL_VALUE,
        )
        .range(36., 1., 2400.);
    let mut initial = (!page.is_null()).then(|| {
        let mut name = unsafe { crate::files::wide_units(page) }.to_vec();
        name.push(0);
        name
    });
    let options = Inspector {
        initial_page: initial.as_mut().map_or(null_mut(), Vec::as_mut_ptr),
        ..Default::default()
    };
    // SAFETY: all labels, choices, initial panel and draft are local.
    if unsafe { fields.edit_using(wide_str!("Camera and View Defaults"), &mut draft, options) }
        && mark.current()
    {
        unsafe { PlanEdit::from_raw(plan()) }
            .field(c"settings")
            .replace(c"cameraDefaults", draft);
        unsafe {
            changed(true);
        }
    }
}

struct CameraValues {
    eye_height: f64,
    run: f64,
    pitch: f64,
    angle: f64,
    width: f64,
    center: V,
    clip: Option<[f64; 2]>,
}

impl CameraValues {
    fn read(camera: PlanRef<'_>, levels: PlanRef<'_>) -> Self {
        let section = camera.field(c"section");
        let clip = section.field(c"clipY");
        let start = camera_plan_point(camera, c"position");
        let goal = camera_plan_point(camera, c"target");
        let delta = sub(goal, start);
        let eye = camera.field(c"position").num(c"y");
        let rise = camera.field(c"target").num(c"y") - eye;
        let level = levels.find_id(camera.text(c"levelId"));
        let direction = if section.is_null() {
            delta
        } else {
            mul(
                perp(section.direction()),
                if section.num(c"look") == -1. { -1. } else { 1. },
            )
        };
        let run = length(delta);
        Self {
            eye_height: eye - level.num(c"elevation"),
            run,
            pitch: atan2(rise, run),
            angle: atan2(-direction.y, direction.x),
            width: length(section.direction()),
            center: mul(add(section.point(c"a"), section.point(c"b")), 0.5),
            clip: (clip.count() == 2)
                .then(|| [clip.at(0).scalar_number(), clip.at(1).scalar_number()]),
        }
    }

    fn fill(&self, mut draft: PlanEdit<'_>) {
        draft.set_number(c"eyeHeight", self.eye_height);
        draft.set_number(c"_distance", self.run);
        draft.set_number(c"_pitch", self.pitch);
        draft.set_number(c"_angle", self.angle);
        draft.set_number(c"_width", self.width);
        draft.set_number(c"_centerX", self.center.x);
        draft.set_number(c"_centerY", self.center.y);
        draft.set_flag(c"_clipY", self.clip.is_some());
        let [bottom, top] = self.clip.unwrap_or([0., 96.]);
        draft.set_number(c"_minY", bottom);
        draft.set_number(c"_maxY", top);
    }
}

/// All geometry is computed in a detached camera. A rejected edit
/// cannot leave a half-updated position, section or clipping range.
fn edited_camera(
    source: PlanRef<'_>,
    edits: PlanRef<'_>,
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
    level: i32,
    aspect: f64,
) -> Option<json::Owned> {
    if source.kind() != OBJECT
        || edits.kind() != OBJECT
        || edits.text(c"name").is_empty()
        || !(edits.num(c"fov") > 0.)
        || !edits.num(c"fov").is_finite()
    {
        return None;
    }
    if source.has(c"section") && edits.flag(c"_clipY") && edits.num(c"_minY") >= edits.num(c"_maxY")
    {
        return None;
    }
    let old = camera_plan_point(source, c"position");
    let height = source.field(c"position").num(c"y");
    let levels = drawing.field(c"levels");
    let defaults = CameraValues::read(source, levels);
    let angle = edits.num(c"_angle");
    let rotate = (angle - defaults.angle).abs() > 1e-6;
    let direction = v(cos(angle), -sin(angle));
    let mut result = source.duplicate()?;
    let mut camera = result.edit();
    for field in edits.children() {
        let Some(key) = field.key() else {
            continue;
        };
        if !key.to_bytes().starts_with(b"_")
            && (key != c"eyeHeight" || camera.view().is(c"view", c"camera"))
        {
            camera.copy_value(key, field);
        }
    }
    if camera.view().has(c"allFloors")
        && !camera.view().flag(c"allFloors")
        && camera.view().text(c"levelId").is_empty()
    {
        camera.set_text(c"levelId", levels.at(level).id());
    }
    let section = camera.view().field(c"section");
    if !section.is_null() {
        let center = mul(add(section.point(c"a"), section.point(c"b")), 0.5);
        let mid = v(
            edits.number(c"_centerX", center.x),
            edits.number(c"_centerY", center.y),
        );
        let previous = length(section.direction());
        let width = edits.number(c"_width", previous);
        let axis = mul(
            perp(direction),
            if section.num(c"look") == -1. { 1. } else { -1. },
        );
        if source.option(c"fit", true)
            && (camera.view().num(c"fov") - source.num(c"fov")).abs() > 0.0001
        {
            camera.set_flag(c"fit", false);
        }
        if edits.flag(c"_clipY") {
            camera
                .field(c"section")
                .set_numbers(c"clipY", &[edits.num(c"_minY"), edits.num(c"_maxY")]);
        } else {
            camera.field(c"section").unset(c"clipY");
        }
        let extent = camera
            .view()
            .option(c"fit", true)
            .then(|| model_extent(library, drawing));
        if rotate || (previous - width).abs() > 0.0001 || dist(center, mid) > 0.0001 {
            move_section(camera, mid, axis, width.max(1.), aspect, extent);
        } else if let Some(extent) = extent {
            fit_section_view(camera, extent, aspect);
        }
    } else {
        let base = levels.find_id(camera.view().text(c"levelId"));
        let y = base.num(c"elevation") + edits.num(c"eyeHeight");
        let run = edits.num(c"_distance").max(0.0001);
        let q = camera_plan_point(camera.view(), c"position");
        set_camera_point(&mut camera, c"position", q, y);
        let pitch = edits.num(c"_pitch");
        if dist(old, q) > 1e-5
            || (pitch - defaults.pitch).abs() > 1e-6
            || rotate
            || (run - defaults.run).abs() > 0.0001
        {
            set_camera_point(
                &mut camera,
                c"target",
                add(q, mul(direction, run)),
                y + tan(clamp(pitch, -1.57079, 1.57079)) * run,
            );
        } else {
            let next_y = camera.view().field(c"target").num(c"y") + y - height;
            camera.field(c"target").set_number(c"y", next_y);
        }
    }
    Some(result)
}

/// # Safety
/// The editor lends a readable drawing and catalog. The camera is
/// writable after reading both input trees, which may overlap.
#[no_mangle]
pub unsafe extern "C" fn camera_edit_fields(cam: *mut Json, edits: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let result = edited_camera(
        unsafe { PlanRef::from_raw(cam) },
        unsafe { PlanRef::from_raw(edits) },
        unsafe { PlanRef::from_raw(plan()) },
        unsafe { PlanRef::from_raw(scene_library().data) },
        app().level.get(),
        view_aspect(),
    );
    result.is_some_and(|draft| unsafe { PlanEdit::from_raw(cam) }.replace_contents(draft))
}

#[test]
fn camera_elevation_changes_preserve_tilt_and_leave_private_fields_out() {
    let drawing =
        json::Owned::from_bytes(br#"{"levels":[{"id":"loft","elevation":112}]}"#).unwrap();
    let cam=json::Owned::from_bytes(br#"{"name":"hall","view":"camera","levelId":"loft","fov":57,"position":{"x":2,"y":171,"z":4},"target":{"x":5,"y":175,"z":8}}"#).unwrap();
    let mut patch = cam.view().duplicate().unwrap();
    let values = CameraValues::read(cam.view(), drawing.view().field(c"levels"));
    values.fill(patch.edit());
    assert_eq!(values.eye_height, 59.);
    assert_eq!(values.run, 5.);
    patch.edit().set_number(c"eyeHeight", 63.);
    let next = edited_camera(
        cam.view(),
        patch.view(),
        drawing.view(),
        PlanRef::empty(),
        0,
        1.5,
    )
    .unwrap();
    assert_eq!(next.view().field(c"position").num(c"y"), 175.);
    assert_eq!(next.view().field(c"target").num(c"y"), 179.);
    assert_eq!(next.view().field(c"target").num(c"x"), 5.);
    assert!(!next.view().has(c"_angle"));
    assert_eq!(cam.view().field(c"target").num(c"y"), 175.);
}

#[test]
fn rejected_camera_section_edits_leave_the_original_coordinates_intact() {
    let cam = json::Owned::from_bytes(
        br#"{"section":{"a":{"x":5},"b":{"x":15},"clipY":[12,48]},"fov":50}"#,
    )
    .unwrap();
    let values = CameraValues::read(cam.view(), PlanRef::empty());
    assert_eq!(values.clip, Some([12., 48.]));
    assert_eq!(values.center.x, 10.);
    let patch = json::Owned::from_bytes(
        br#"{"name":"Section","fov":35,"_clipY":true,"_minY":101,"_maxY":100}"#,
    )
    .unwrap();
    let before = cam.view().stamp(0);
    assert!(edited_camera(
        cam.view(),
        patch.view(),
        PlanRef::empty(),
        PlanRef::empty(),
        0,
        1.5
    )
    .is_none());
    assert_eq!(before, cam.view().stamp(0));
}

struct CameraForm {
    initial: json::Owned,
    height: std::cell::Cell<f64>,
    fit: std::cell::Cell<bool>,
    refreshing: std::cell::Cell<bool>,
}

impl CameraForm {
    fn sync_fit(&self, mut draft: PlanEdit<'_>) -> Option<&'static std::ffi::CStr> {
        let changed = if (draft.view().num(c"fov") - self.height.get()).abs() > 1e-6 {
            draft.set_flag(c"fit", false);
            Some(c"fit")
        } else if !self.fit.get() && draft.view().flag(c"fit") {
            draft.set_number(c"fov", self.initial.view().num(c"fov"));
            Some(c"fov")
        } else {
            None
        };
        self.height.set(draft.view().num(c"fov"));
        self.fit.set(draft.view().option(c"fit", true));
        changed
    }
}

unsafe extern "C" fn camera_controls(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(state) = InspectorContext::<CameraForm>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    if state.refreshing.get() {
        return;
    }
    let _guard = TemporaryCell::new(&state.refreshing, true);
    let Some(mut draft) = ui.draft(state.initial.view()) else {
        return;
    };
    let camera = draft.view();
    let section = camera.has(c"section");
    let clip = camera.flag(c"_clipY");
    let message: Option<&[u16]> = if section && clip && camera.num(c"_minY") >= camera.num(c"_maxY")
    {
        Some(wide_str!("Enter a top elevation above the bottom."))
    } else if trimmed_name(camera.text(c"name")).is_empty() {
        Some(wide_str!("Enter a view name."))
    } else {
        None
    };
    ui.validation(message);
    ui.enable(c"backdropColor", camera.is(c"backdrop", c"custom"));
    ui.enable(c"label", !camera.flag(c"noLabel"));
    if section {
        ui.enable(c"_minY", clip);
        ui.enable(c"_maxY", clip);
        if let Some(key) = state.sync_fit(draft.edit()) {
            ui.sync(state.initial.view(), draft.view(), key);
        }
    }
}

fn camera_fields(camera: PlanRef<'_>) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let section = camera.has(c"section");
    let walk = camera.is(c"view", c"camera");
    let ortho = camera.is(c"kind", c"orthographic");
    let floor = camera.is(c"view", c"floor-overview");
    fields.add(wide_str!("View"), c"name", wide_str!("Name"), LABEL);
    fields.add(wide_str!("View"), c"label", wide_str!("Plan label"), LABEL);
    fields.add(
        wide_str!("View"),
        c"noLabel",
        wide_str!("Hide label in plan"),
        CHECK_BOX,
    );
    if section || walk {
        fields
            .add(
                wide_str!("View"),
                c"allFloors",
                wide_str!("Marker on all floors"),
                CHECK_BOX,
            )
            .initial(f64::from(all_camera_floors(camera)));
    }
    fields
        .add(
            wide_str!("View"),
            c"shadows",
            wide_str!("Show shadows"),
            CHECK_BOX,
        )
        .initial(f64::from(!section));
    fields
        .add(
            wide_str!("View"),
            c"sunlight",
            wide_str!("Sunlight"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        wide_str!("View"),
        c"hideFacing",
        wide_str!("Hide facing exterior walls"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("View"),
            c"backdrop",
            wide_str!("Background"),
            CHOICE,
        )
        .options(if section {
            c"plan=Paper|custom=Custom color"
        } else {
            c"sky=Sky|plan=Paper|custom=Custom color"
        });
    fields
        .add(
            wide_str!("View"),
            c"backdropColor",
            wide_str!("Custom color"),
            HEX_COLOR,
        )
        .options(c"#ffffff");
    fields
        .add(
            wide_str!("Position"),
            c"_angle",
            wide_str!("Camera angle"),
            DEGREES,
        )
        .range(0., -360., 360.);
    if section {
        fields
            .add(
                wide_str!("Position"),
                c"_centerX",
                wide_str!("Cut midpoint X"),
                DISTANCE,
            )
            .range(0., -10000000., 10000000.);
        fields
            .add(
                wide_str!("Position"),
                c"_centerY",
                wide_str!("Cut midpoint Y"),
                DISTANCE,
            )
            .range(0., -10000000., 10000000.);
    }
    if !section {
        fields
            .add(
                wide_str!("Position"),
                c"position.x",
                wide_str!("Camera X"),
                DISTANCE,
            )
            .range(0., -10000000., 10000000.);
        fields
            .add(
                wide_str!("Position"),
                c"position.z",
                wide_str!("Camera Y in plan"),
                DISTANCE,
            )
            .range(0., -10000000., 10000000.);
        fields
            .add(
                wide_str!("Position"),
                c"eyeHeight",
                wide_str!("Height above floor"),
                DISTANCE,
            )
            .range(60., -1000000., 1000000.);
        fields
            .add(
                wide_str!("Position"),
                c"_distance",
                wide_str!("Look distance in plan"),
                POSITIVE,
            )
            .range(100., 1e-05f64, 10000000.);
        fields
            .add(wide_str!("Position"), c"_pitch", wide_str!("Tilt"), DEGREES)
            .range(0., -89.999f64, 89.999f64);
        if !ortho {
            fields
                .add(
                    wide_str!("Position"),
                    c"clipWithin",
                    wide_str!("Near clip distance"),
                    DISTANCE,
                )
                .range(2., 0.1f64, 12000.);
        }
    }
    if ortho {
        fields
            .add(
                wide_str!("Position"),
                c"fov",
                wide_str!("View height"),
                POSITIVE,
            )
            .range(480., 1., 10000000.);
    } else {
        fields
            .add(
                wide_str!("Position"),
                c"fov",
                wide_str!("Field of view (degrees)"),
                REAL_VALUE,
            )
            .range(55., 5., 150.);
    }
    if floor {
        fields
            .add(
                wide_str!("Position"),
                c"showLowerFloors",
                wide_str!("Show lower floors"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if section || floor {
        fields
            .add(
                wide_str!("Position"),
                c"poche",
                wide_str!("Fill cut surfaces"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    if section {
        fields
            .add(
                wide_str!("Clipping"),
                c"fit",
                wide_str!("Fit model to window"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Clipping"),
                c"section.backClip",
                wide_str!("Back clip (0 for none)"),
                DISTANCE,
            )
            .range(0., 0., 1000000.);
        fields.add(
            wide_str!("Clipping"),
            c"section.clipSides",
            wide_str!("Clip at line ends"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Clipping"),
                c"_width",
                wide_str!("Cut line length"),
                POSITIVE,
            )
            .range(240., 1., 1000000.);
        fields.add(
            wide_str!("Clipping"),
            c"_clipY",
            wide_str!("Limit elevation"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Clipping"),
                c"_minY",
                wide_str!("Bottom"),
                DISTANCE,
            )
            .range(0., -1000000., 1000000.);
        fields
            .add(wide_str!("Clipping"), c"_maxY", wide_str!("Top"), DISTANCE)
            .range(96., -1000000., 1000000.);
    }
    fields
        .add(
            wide_str!("Navigation"),
            c"moveStep",
            wide_str!("Move step (0 for automatic)"),
            DISTANCE,
        )
        .range(0., 0., 5000.);
    fields
        .add(
            wide_str!("Navigation"),
            c"rotateStep",
            wide_str!("Rotation step (degrees)"),
            REAL_VALUE,
        )
        .range(5., 0.01f64, 180.);
    fields
}

fn camera_draft(camera: PlanRef<'_>, levels: PlanRef<'_>) -> Option<json::Owned> {
    let mut draft = camera.duplicate()?;
    if camera.text(c"name").is_empty() {
        draft.edit().set_text(
            c"name",
            if camera.has(c"section") {
                c"Section"
            } else if camera.is(c"view", c"camera") {
                c"Camera"
            } else {
                c"Overview"
            },
        );
    }
    draft.edit().unset(c"notes");
    CameraValues::read(camera, levels).fill(draft.edit());
    Some(draft)
}

struct CameraUpdate {
    camera: json::Owned,
    changes: json::Owned,
}

/// # Safety
/// Called on the editor thread with the current drawing and catalog.
/// The camera and its effective lighting are independent snapshots.
unsafe fn camera_dialog(source: json::Owned, render: json::Owned) -> Option<CameraUpdate> {
    let mark = DrawingMark::capture();
    let view = ViewMark::capture();
    let mut draft = camera_draft(
        source.view(),
        unsafe { PlanRef::from_raw(plan()) }.field(c"levels"),
    )?;
    let mut look = draft.view().duplicate()?;
    fill_camera_look(look.edit(), render.view());
    let mut fields = camera_fields(source.view());
    let mut title = [0; 128];
    write_wide(&mut title, camera_name(source.view()));
    if !append_wide(&mut title, " Specification") {
        return None;
    }
    let state = std::rc::Rc::new(CameraForm {
        height: std::cell::Cell::new(look.view().num(c"fov")),
        fit: std::cell::Cell::new(look.view().option(c"fit", true)),
        initial: look.view().duplicate()?,
        refreshing: std::cell::Cell::new(false),
    });
    let ticket = InspectorContext::register(state)?;
    let mut changes = json::Owned::empty_object();
    while view.current() && mark == DrawingMark::capture() {
        let ui=Inspector{
            defaults:look.as_mut_ptr(),
            on_edit:Some(camera_controls),context:ticket.token(),
            help:wide_ptr!("Set the view direction and camera height under Position. The camera angle runs counterclockwise from the plan's X axis. Backdrop sets what appears behind the model. For elevations and sections, clipping controls which parts of the model are visible."),
            ..Default::default()
        };
        // SAFETY: the caption, fields, defaults, draft and callback
        // ticket remain live until the inspector has closed.
        if !unsafe { fields.edit_using(&title, &mut changes, ui) }
            || !view.current()
            || mark != DrawingMark::capture()
        {
            return None;
        }
        draft.edit().merge_from(changes.view());
        let name = trimmed_name(draft.view().text(c"name"));
        draft.edit().set_text(c"name", &name);
        // Read the document only after checking the original view, and
        // finish computing the new camera before any other messages.
        if let Some(camera) = edited_camera(
            source.view(),
            draft.view(),
            unsafe { PlanRef::from_raw(plan()) },
            unsafe { PlanRef::from_raw(scene_library().data) },
            app().level.get(),
            view_aspect(),
        ) {
            return Some(CameraUpdate { camera, changes });
        }
        unsafe {
            notice(wide_ptr!(
                "Enter a view name and make sure the top elevation is above the bottom."
            ));
        }
    }
    None
}

#[test]
fn section_height_and_fit_synchronize_in_both_directions() {
    let initial = json::Owned::from_bytes(br#"{"fit":true,"fov":225}"#).unwrap();
    let mut draft = initial.view().duplicate().unwrap();
    let state = CameraForm {
        initial,
        height: std::cell::Cell::new(225.),
        fit: std::cell::Cell::new(true),
        refreshing: std::cell::Cell::new(false),
    };
    assert_eq!(state.sync_fit(draft.edit()), None);
    draft.edit().set_number(c"fov", 118.);
    assert_eq!(state.sync_fit(draft.edit()), Some(c"fit"));
    assert!(!draft.view().flag(c"fit"));
    draft.edit().set_flag(c"fit", true);
    assert_eq!(state.sync_fit(draft.edit()), Some(c"fov"));
    assert_eq!(draft.view().num(c"fov"), 225.);
    assert_eq!(state.sync_fit(draft.edit()), None);
}

/// # Safety
/// The edited camera is part of the active drawing. Reacquire it after
/// the change notification, which can replace the current view.
unsafe fn store_view(key: std::ffi::CString) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let original = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .find_id(&key)
        .as_ptr();
    app().camera_moved.set(false);
    unsafe {
        changed(true);
    }
    if !mark.same_drawing() || !view.current() || app().view.get() <= PLAN_VIEW {
        return;
    }
    let saved = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .find_id(&key);
    if saved.as_ptr() != original {
        return;
    }
    let Some(lens) = saved.duplicate() else {
        return;
    };
    unsafe {
        use_lens(lens);
        update_ui();
        redraw();
    }
}

/// # Safety
/// On the editor thread lend a readable camera. A detached native
/// camera must stay writable for the duration of the modal call.
/// Drawing rows and the active lens are reacquired after the dialog.
#[no_mangle]
pub unsafe extern "C" fn camera_specification(o: *mut Json) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    let source = unsafe { PlanRef::from_raw(o) };
    if !source.has(c"position") || !source.has(c"target") {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = DrawingRow::capture(drawing, c"cameras", o);
    let active_lens = o == app().lens.get();
    let stamp = source.stamp(0);
    let render = unsafe { camera_form_lighting(source) };
    let Some(snapshot) = source.duplicate() else {
        return false;
    };
    let Some(update) = (unsafe { camera_dialog(snapshot, render) }) else {
        return true;
    };
    let key = update.camera.view().id().to_owned();
    let target = if let Some(row) = row {
        // SAFETY: membership and contents are checked on the live root.
        let Some(index) = row.locate(unsafe { PlanRef::from_raw(plan()) }) else {
            return true;
        };
        unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"cameras")
            .into_at(index)
    } else {
        if active_lens && app().lens.get() != o {
            return true;
        }
        // SAFETY: either this is still the live lens or the native
        // caller keeps a detached camera alive until we return.
        let target = unsafe { PlanEdit::from_raw(o) };
        if target.view().stamp(0) != stamp {
            return true;
        }
        target
    };
    let mut target = target;
    if !target.replace_contents(update.camera) {
        return true;
    }
    unsafe {
        apply_camera_lighting(&key, update.changes.view());
    }
    if app().view.get() > PLAN_VIEW && o == unsafe { current_camera() } {
        unsafe {
            store_view(key);
        }
    } else {
        unsafe {
            changed(true);
        }
    }
    true
}

/// # Safety
/// The camera belongs to the live editor drawing. Publishing a change
/// may switch documents, remove the camera or move the selection.
unsafe fn publish_camera(index: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let camera = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .at(index);
    if camera.is_null() {
        return;
    }
    let key = camera.id().to_owned();
    let identity = camera.as_ptr().cast_mut();
    unsafe {
        select_one(identity);
        changed(true);
    }
    if !mark.same_drawing() || app().sel.get() != identity {
        return;
    }
    let selected = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .resolve_child(identity);
    if !selected.is_null() && selected.id() == key.as_c_str() {
        if let Some(camera) = selected.duplicate() {
            unsafe {
                open_lens(camera);
            }
        }
    }
}

/// # Safety
/// Run on the editor thread with a live, editable drawing and room graph.
#[no_mangle]
pub unsafe extern "C" fn camera_draw(a: V, b: V) -> bool {
    if !editor_available() {
        return false;
    }
    let cmd = app().variant.get();
    if !(CAM_PLACE..=CAM_WALL).contains(&cmd) {
        return false;
    }
    if let Some(index) =
        unsafe { place_editor_camera(cmd, a, b, view_aspect(), app().alternate_camera.get()) }
    {
        unsafe { publish_camera(index) };
    } else if cmd == CAM_WALL {
        unsafe {
            notice(wide_ptr!(
                "Start inside a room and drag toward the wall to show."
            ));
        }
    }
    true
}

/// Snapshot everything needed from the camera before editing its drawing.
/// The source may be one of its children or a separate live lens.
struct OrbitPath {
    level: std::ffi::CString,
    center: V,
    start: f64,
    radius: f64,
    eye: f64,
    focus: f64,
    speed: f64,
    fov: f64,
}

impl OrbitPath {
    fn read(drawing: PlanRef<'_>, camera: PlanRef<'_>) -> Option<Self> {
        if !camera.is(c"kind", c"perspective") {
            return None;
        }
        let mut level = drawing.field(c"levels").find_id(camera.text(c"levelId"));
        if level.is_null() {
            level = first_site_floor(drawing);
        }
        if level.is_null() {
            return None;
        }
        let center = camera_plan_point(camera, c"target");
        let delta = sub(camera_plan_point(camera, c"position"), center);
        let radius = length(delta).max(24.);
        let base = level.num(c"elevation");
        let speed = drawing
            .settings()
            .field(c"cameraDefaults")
            .number(c"pathSpeed", 36.)
            .max(2. * std::f64::consts::PI * radius / 30.);
        let height = |key: &std::ffi::CStr| camera.field(key).num(c"y") - base;
        Some(Self {
            level: level.id().to_owned(),
            center,
            start: atan2(delta.y, delta.x),
            radius,
            eye: height(c"position"),
            focus: height(c"target"),
            speed,
            fov: camera.number(c"fov", 55.),
        })
    }

    fn points(&self) -> [V; 24] {
        std::array::from_fn(|i| {
            let angle = self.start + i as f64 * std::f64::consts::PI / 12.;
            let q = add(self.center, rotate(v(self.radius, 0.), angle));
            v((q.x * 100.).round() / 100., (q.y * 100.).round() / 100.)
        })
    }

    fn next_name(paths: PlanRef<'_>) -> std::ffi::CString {
        let used: std::collections::HashSet<_> =
            paths.children().map(|row| row.text(c"name")).collect();
        for i in 1..=used.len() + 1 {
            let name = std::ffi::CString::new(format!("Orbital Path {i}")).expect("numbered path");
            if !used.contains(name.as_c_str()) {
                return name;
            }
        }
        unreachable!("more unique names than existing paths")
    }

    fn append(self, mut drawing: PlanEdit<'_>) -> Option<i32> {
        let paths = drawing.view().field(c"walkPaths");
        let index = paths.count();
        let name = Self::next_name(paths);
        let hundredth = |n: f64| (n * 100. + 0.5).floor() / 100.;
        let mut path = drawing.append_entity(c"walkPaths", Some(&self.level));
        if path.view().is_null() {
            return None;
        }
        path.replace(c"points", owned_ring(self.points()));
        path.set_text(c"name", &name);
        path.set_number(c"eyeHeight", hundredth(self.eye));
        path.set_number(c"speed", hundredth(self.speed));
        path.set_number(c"fov", self.fov);
        path.set_flag(c"closed", true);
        path.set_point(c"focus", self.center);
        path.set_number(c"focusHeight", hundredth(self.focus));
        Some(index)
    }
}

/// # Safety
/// Supply a writable drawing and a readable camera. The result is
/// borrowed from the drawing until its path is removed.
#[no_mangle]
pub unsafe extern "C" fn orbital_path(p: *mut Json, cam: *mut Json) -> *mut Json {
    let Some(orbit) = OrbitPath::read(unsafe { PlanRef::from_raw(p) }, unsafe {
        PlanRef::from_raw(cam)
    }) else {
        return null_mut();
    };
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(index) = orbit.append(drawing.reborrow()) else {
        return null_mut();
    };
    drawing.field(c"walkPaths").at(index).as_mut_ptr()
}

#[test]
fn orbit_snapshots_the_camera_and_fills_the_first_name_gap() {
    let mut drawing=json::Owned::from_bytes(br#"{"levels":[{"kind":"floor","id":"ground","elevation":50}],"cameras":[{"kind":"perspective","target":{"x":2,"z":3,"y":44},"position":{"x":3,"y":80,"z":3}}],"walkPaths":[{"name":"Orbital Path 1"},{"name":"Orbital Path 3"}]}"#).unwrap();
    let orbit = OrbitPath::read(drawing.view(), drawing.view().field(c"cameras").at(0)).unwrap();
    drawing.edit().unset(c"cameras");
    assert_eq!(orbit.append(drawing.edit()), Some(2));
    let path = drawing.view().field(c"walkPaths").at(2);
    assert!(path.is(c"name", c"Orbital Path 2") && path.is(c"levelId", c"ground"));
    assert_eq!(
        (path.num(c"eyeHeight"), path.num(c"focusHeight")),
        (30., -6.)
    );
    let points = path.field(c"points");
    assert_eq!(points.count(), 24);
    assert_eq!((points.at(0).xy().x, points.at(0).xy().y), (26., 3.));
    assert_eq!((points.at(6).xy().x, points.at(6).xy().y), (2., 27.));
}

/// # Safety
/// Save the current editor view on its owner thread. The name form owns
/// its camera until it closes and the original tab is validated again.
unsafe fn save_view(new_view: bool) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    if app().view.get() == PLAN_VIEW {
        unsafe {
            show_view(ORBIT_VIEW);
        }
        if !mark.current() {
            return;
        }
    }
    let view = ViewMark::capture();
    if !new_view {
        let saved = unsafe { current_camera() };
        if !saved.is_null() {
            let pose = unsafe { CapturedView::for_target(saved) };
            let camera = unsafe { PlanEdit::from_raw(saved) };
            let key = camera.view().id().to_owned();
            pose.write_to(camera);
            unsafe {
                store_view(key);
            }
            return;
        }
    }
    let mut draft = unsafe { captured_camera() };
    label_camera_copy(
        unsafe { PlanRef::from_raw(plan()) }.field(c"cameras"),
        draft.edit(),
    );
    let mut f = PropertyForm::new(wide_str!("Save Camera"));
    f.add(
        PropertyTarget::Item,
        draft.view(),
        c"name",
        wide_str!("View name"),
        LABEL,
    );
    if !unsafe { f.edit_private(draft.edit()) } || !mark.current() || !view.current() {
        return;
    }
    let name = trimmed_name(draft.view().text(c"name"));
    if name.is_empty() {
        return;
    }
    draft.edit().set_text(c"name", &name);
    let key = {
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let mut camera = drawing.append_entity(c"cameras", None);
        if camera.view().is_null() {
            return;
        }
        camera.merge(draft);
        camera.view().id().to_owned()
    };
    unsafe {
        copy_active_camera_look(&key);
        store_view(key);
    }
}

/// # Safety
/// The editor owns the active camera, drawing and view resources.
#[no_mangle]
pub unsafe extern "C" fn fit_active() {
    if !editor_available() {
        return;
    }
    let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
    let saved = saved_lens(unsafe { PlanRef::from_raw(plan()) }, lens);
    let fit = if lens.has(c"section") {
        let mut current = unsafe { PlanEdit::from_raw(app().lens.get()) };
        current.set_flag(c"fit", true);
        current.view().duplicate()
    } else {
        saved.duplicate()
    };
    if let Some(fit) = fit {
        unsafe {
            use_lens(fit);
        }
    } else if app().view.get() == WALK_VIEW {
        unsafe {
            frame_view();
        }
    } else {
        unsafe {
            fit_overview();
            nav_reset();
        }
    }
    app().rebuild.set(true);
    unsafe {
        redraw();
    }
}

/// # Safety
/// Resolve the result only in the original drawing and camera list.
/// No borrow into the drawing may be carried through the modal chooser.
unsafe fn pick_camera() -> Option<i32> {
    let mark = DrawingMark::capture()?;
    let view = ViewMark::capture();
    let cameras = unsafe { PlanRef::from_raw(plan()) }.field(c"cameras");
    if cameras.count() == 0 {
        unsafe {
            notice(wide_ptr!(
                "Place a camera on the plan or save a 3D view first."
            ));
        }
        return None;
    }
    let list = cameras.as_ptr();
    let stamp = cameras.stamp(0);
    let choices = cameras
        .children()
        .enumerate()
        .map(|(i, camera)| {
            ListChoice::new(camera.text(c"name"), camera_name(camera), i as i32, true)
        })
        .collect();
    let prompt = ChoicePrompt::new(
        wide_str!("Saved Cameras"),
        choices,
        0,
        wide_str!("Open View"),
    );
    let index = unsafe { prompt.show(null_mut()) };
    if index < 0 || !mark.current() || !view.current() {
        return None;
    }
    let cameras = unsafe { PlanRef::from_raw(plan()) }.field(c"cameras");
    (cameras.as_ptr() == list && cameras.stamp(0) == stamp && !cameras.at(index).is_null())
        .then_some(index)
}

fn orbit_selection(drawing: PlanRef<'_>, selection: *mut Json, count: usize) -> PlanRef<'_> {
    if count != 1 {
        return PlanRef::empty();
    }
    let cameras = drawing.field(c"cameras");
    let camera = cameras.resolve_child(selection);
    if camera.is(c"kind", c"perspective") && cameras.find_id(camera.id()).same_node(camera) {
        camera
    } else {
        PlanRef::empty()
    }
}

fn orbit_view(view: i32, lens: PlanRef<'_>) -> bool {
    view > PLAN_VIEW
        && !orthographic(view, lens)
        && !walker_view()
        && !walk_playing()
        && !vr_active()
}

/// # Safety
/// Change tools on the editor thread, then publish the complete path
/// only if those callbacks left the original drawing and floor in place.
unsafe fn create_orbit() {
    let Some(mut mark) = DrawingMark::capture() else {
        return;
    };
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let selected = orbit_selection(drawing, editor.sel.get(), editor.selection_len());
    let orbit = if selected.is_null() {
        if !orbit_view(editor.view.get(), unsafe {
            PlanRef::from_raw(editor.lens.get())
        }) {
            return;
        }
        let camera = unsafe { captured_camera() };
        OrbitPath::read(drawing, camera.view())
    } else {
        OrbitPath::read(drawing, selected)
    };
    let Some(orbit) = orbit else {
        return;
    };
    unsafe {
        show_view(PLAN_VIEW);
    }
    if !mark.current() || editor.view.get() != PLAN_VIEW {
        return;
    }
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    let Some(index) = levels.id_index(&orbit.level) else {
        return;
    };
    if index != editor.level.get() {
        mark = mark.on_floor(index);
        unsafe {
            change_floor(index);
        }
        if !mark.current() {
            return;
        }
    }
    unsafe {
        set_tool(SELECT_TOOL);
    }
    if !mark.current() || editor.view.get() != PLAN_VIEW {
        return;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    if drawing.view().field(c"levels").at(index).id() != orbit.level.as_c_str() {
        return;
    }
    let Some(row) = orbit.append(drawing.reborrow()) else {
        return;
    };
    let path = drawing.field(c"walkPaths").at(row).as_mut_ptr();
    unsafe {
        select_one(path);
        changed(true);
    }
}

#[derive(Clone, Copy)]
struct CameraButton {
    command: i32,
    enabled: bool,
    checked: Option<bool>,
    menu: bool,
    bar: bool,
}

impl CameraButton {
    fn control(command: i32, enabled: bool) -> Self {
        let bar = matches!(
            command,
            CAM_EDIT
                | CAM_SAVE
                | CAM_RESET
                | RESET_HOUSE
                | ORBIT_ABOVE_GROUND
                | NAV_HIDE
                | NAV_SPIN
                | NAV_ORBIT..=NAV_FOCUS
        );
        Self {
            command,
            enabled,
            checked: None,
            menu: true,
            bar,
        }
    }

    fn toolbar(command: i32, enabled: bool, checked: Option<bool>) -> Self {
        Self {
            command,
            enabled,
            checked,
            menu: false,
            bar: true,
        }
    }

    fn queue(self, commands: &mut CommandState) {
        if self.menu {
            commands.enabled.push((self.command, self.enabled));
            if let Some(on) = self.checked {
                commands.checked.push((self.command, on));
            }
        }
        if self.bar {
            commands.enable_button(ButtonBar::Camera, self.command, self.enabled);
        }
        if let Some(on) = self.checked {
            commands.check_button(ButtonBar::Camera, self.command, on);
        }
    }
}

fn camera_buttons(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    lens: PlanRef<'_>,
    panel: *mut Json,
) -> Vec<CameraButton> {
    let editor = app();
    let view = editor.view.get();
    let selected = editor.sel.get();
    let active = view > PLAN_VIEW && !walk_playing() && !vr_active();
    let camera = saved_lens(drawing, lens);
    let saved = active && !camera.is_null();
    let nav = active && !walker_view();
    let perspective = nav && !orthographic(view, lens);
    let orbit = nav && !lens.has(c"section") && !matches!(view, FRONT_VIEW | SIDE_VIEW);
    let iso = active && lens.is(c"view", c"isometric");
    let floor = active
        && lens.is(c"view", c"floor-overview")
        && (!saved || !group_locked(library, drawing, c"cameras", camera));
    let has_camera = !orbit_selection(drawing, selected, editor.selection_len()).is_null();
    let paths = drawing.field(c"walkPaths");
    let picked = paths.resolve_child(selected);
    let path = if !picked.has(c"points") {
        paths.resolve_child(panel)
    } else {
        picked
    };
    let editable = paths.count() > 0 && !group_locked(library, drawing, c"walkPaths", path);
    let frame = editor.picked_frame.get();
    let key = path.field(c"points").at(frame).field(c"key");
    let can_delete = editable && (picked.is_null() || frame < 0 || key.count() > 0);
    let mut buttons = vec![
        CameraButton::control(RESET_HOUSE, orbit),
        CameraButton {
            checked: Some(orbit && above_ground_enabled()),
            ..CameraButton::control(ORBIT_ABOVE_GROUND, orbit)
        },
        CameraButton::toolbar(CAM_ISO_PREV, iso, None),
        CameraButton::toolbar(CAM_ISO_NEXT, iso, None),
        CameraButton::toolbar(
            CAM_LOWER,
            floor,
            Some(lens.option(c"showLowerFloors", true)),
        ),
    ];
    buttons.extend(
        [
            (CAM_RESET, saved),
            (CAM_POSITION, saved),
            (CAM_SAVE, active),
            (CAM_EDIT, active),
            (EXIT_CAMERA, view > PLAN_VIEW && !vr_active()),
            (CAM_PATH, has_camera || perspective),
            (WALK_FILE, paths.count() > 0),
            (WALK_KEY_ADD, editable),
            (WALK_KEY_DELETE, can_delete),
            (NAV_HIDE, perspective),
        ]
        .into_iter()
        .map(|(command, enabled)| CameraButton::control(command, enabled)),
    );
    let mouse = if editor.click_nav.get() != 0 {
        editor.click_nav.get()
    } else {
        editor.mouse_nav.get()
    };
    let keyboard = editor.key_nav.get();
    for command in NAV_ORBIT..=NAV_SPIN {
        let enabled = match command {
            NAV_PAN | NAV_CENTER | NAV_FOCUS | NAV_SELECTION | KEY_PAN => nav,
            NAV_ORBIT | KEY_ORBIT | NAV_SPIN | NAV_IN..=NAV_ORBIT_RIGHT => orbit,
            _ => perspective,
        };
        let mut button = CameraButton::control(command, enabled);
        if command <= KEY_TILT {
            button.checked = Some(enabled && (command == keyboard || command == mouse));
        }
        buttons.push(button);
    }
    buttons
}

pub(crate) fn camera_actions(
    commands: &mut CommandState,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    lens: PlanRef<'_>,
    panel: *mut Json,
) {
    for button in camera_buttons(library, drawing, lens, panel) {
        button.queue(commands);
    }
}

/// # Safety
/// Called for the editor's current menu. Snapshot all drawing-derived
/// choices before sending any synchronous toolbar messages.
#[no_mangle]
pub unsafe extern "C" fn camera_checks(menu: *mut c_void) {
    if !on_editor_thread() {
        return;
    }
    let mut commands = CommandState::default();
    let panel = unsafe { walk_panel_path() };
    let (library, drawing, lens) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    };
    camera_actions(&mut commands, library, drawing, lens, panel);
    unsafe { commands.apply(menu) };
}

fn reset_lens(saved: PlanRef<'_>, lens: PlanRef<'_>, position_only: bool) -> Option<json::Owned> {
    let mut draft = saved.duplicate()?;
    if position_only {
        for name in [
            c"shadows",
            c"backdrop",
            c"backdropColor",
            c"hideFacing",
            c"sunlight",
            c"poche",
            c"showLowerFloors",
        ] {
            if let Some(value) = lens.field(name).duplicate() {
                draft.edit().replace(name, value);
            }
        }
    }
    Some(draft)
}

/// # Safety
/// Both the active lens and drawing must belong to this editor.
unsafe fn toggle_camera_floors() {
    if app().view.get() != FLOOR_VIEW || walk_playing() || vr_active() {
        return;
    }
    let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
    if !lens.is(c"view", c"floor-overview") {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let saved = saved_lens(drawing, lens);
    if group_locked(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        c"cameras",
        saved,
    ) {
        return;
    }
    let index = drawing
        .field(c"cameras")
        .child_index(saved.as_ptr().cast_mut());
    let lower = !lens.option(c"showLowerFloors", true);
    unsafe { PlanEdit::from_raw(app().lens.get()) }.set_flag(c"showLowerFloors", lower);
    app().rebuild.set(true);
    if let Some(index) = index {
        let mut camera = unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"cameras")
            .into_at(index);
        if lower {
            camera.unset(c"showLowerFloors");
        } else {
            camera.set_flag(c"showLowerFloors", false);
        }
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
/// Run on the editor thread with its current drawing and library.
/// Copy active lens data before switching tools or entering dialogs.
#[no_mangle]
pub unsafe extern "C" fn camera_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    match cmd {
        CAM_PLACE..=CAM_WALL => unsafe {
            begin_variant(LINE_TOOL, cmd, None);
        },
        FRONT_VIEW | SIDE_VIEW | CAM_LEFT | CAM_BACK | CAM_ALL => {
            let side = match cmd {
                CAM_LEFT => 3,
                CAM_BACK => 2,
                SIDE_VIEW => 1,
                _ => 0,
            };
            if unsafe { PlanRef::from_raw(plan()) }.field(c"walls").count() == 0 {
                if matches!(cmd, FRONT_VIEW | SIDE_VIEW) {
                    return false;
                }
                unsafe {
                    notice(wide_ptr!("Draw walls before creating exterior elevations."));
                }
                return true;
            }
            let lib = unsafe { PlanRef::from_raw(scene_library().data) };
            let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
            let aspect = view_aspect();
            if let Some(index) = elevation(lib, drawing.reborrow(), side, aspect) {
                if cmd == CAM_ALL {
                    for other in 1..=3 {
                        elevation(lib, drawing.reborrow(), other, aspect);
                    }
                }
                unsafe {
                    publish_camera(index);
                }
            }
        }
        ISO_VIEW | CAM_ISO_PREV | CAM_ISO_NEXT => {
            if cmd == ISO_VIEW
                || (app().view.get() == ISO_VIEW
                    && unsafe { PlanRef::from_raw(app().lens.get()) }.is(c"view", c"isometric")
                    && !walk_playing()
                    && !vr_active())
            {
                unsafe {
                    view_isometric(if cmd == CAM_ISO_PREV { -1 } else { 1 });
                }
            }
        }
        CAM_LOWER => unsafe { toggle_camera_floors() },
        CAM_DEFAULTS => unsafe {
            camera_default_page(null_mut());
        },
        CAM_PATH => unsafe { create_orbit() },
        CAM_OPEN => {
            let cameras = unsafe { PlanRef::from_raw(plan()) }.field(c"cameras");
            let selected = cameras.resolve_child(app().sel.get());
            let camera = if selected.has(c"position") {
                selected.duplicate()
            } else if let Some(index) = unsafe { pick_camera() } {
                unsafe { PlanRef::from_raw(plan()) }
                    .field(c"cameras")
                    .at(index)
                    .duplicate()
            } else {
                None
            };
            if let Some(camera) = camera {
                if !unsafe { open_lens(camera) } {
                    unsafe {
                        notice(wide_ptr!("The camera has no valid viewing direction."));
                    }
                }
            }
        }
        CAM_ORTHO | CAM_ORTHO_FLOOR => unsafe {
            open_overview(
                if cmd == CAM_ORTHO {
                    ISO_VIEW
                } else {
                    FLOOR_VIEW
                },
                true,
            );
        },
        CAM_RESET | CAM_POSITION => {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
            let Some(draft) = reset_lens(saved_lens(drawing, lens), lens, cmd == CAM_POSITION)
            else {
                unsafe {
                    notice(wide_ptr!("Open a saved camera first."));
                }
                return true;
            };
            let level = app().level.get();
            if unsafe { use_lens(draft) } {
                if app().level.get() != level {
                    unsafe {
                        select_one(null_mut());
                        refresh();
                    }
                }
                unsafe {
                    update_ui();
                    redraw();
                }
            }
        }
        CAM_EDIT => {
            if app().view.get() == PLAN_VIEW {
                if !unsafe { camera_specification(app().sel.get()) } {
                    unsafe {
                        notice(wide_ptr!("Open a 3D view or select a camera first."));
                    }
                }
                return true;
            }
            let current = unsafe { current_camera() };
            if !current.is_null() {
                unsafe {
                    camera_specification(current);
                }
                return true;
            }
            let Some(mark) = DrawingMark::capture() else {
                return true;
            };
            let view = ViewMark::capture();
            let mut draft = unsafe { PlanRef::from_raw(app().lens.get()) }
                .duplicate()
                .unwrap_or_else(json::Owned::empty_object);
            unsafe { CapturedView::capture() }.write_to(draft.edit());
            let render = unsafe { camera_form_lighting(draft.view()) };
            let Some(update) = (unsafe { camera_dialog(draft, render) }) else {
                return true;
            };
            if !mark.current() || !view.current() {
                return true;
            }
            unsafe {
                apply_camera_lighting(update.camera.view().id(), update.changes.view());
            }
            if mark.same_drawing() && view.current() && unsafe { use_lens(update.camera) } {
                app().camera_moved.set(true);
                unsafe {
                    update_ui();
                    redraw();
                }
            }
        }
        CAM_SAVE | SAVE_CAMERA => unsafe { save_view(cmd == SAVE_CAMERA) },
        CAM_BAR => {
            let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
            prefs.set_flag(c"cameraBar", !prefs.view().option(c"cameraBar", true));
            unsafe {
                preferences_save();
                update_ui();
                arrange_windows();
                redraw();
            }
        }
        _ => return false,
    }
    true
}

#[test]
fn position_reset_copies_only_the_seven_live_display_settings() {
    let mut saved =
        json::Owned::from_bytes(br##"{"id":"c","fov":33,"backdrop":"sky","poche":true}"##).unwrap();
    let mut lens = json::Owned::from_bytes(
        br##"{"id":"c","fov":60,"backdrop":"color","shadows":false,"sunlight":true}"##,
    )
    .unwrap();
    let position = reset_lens(saved.view(), lens.view(), true).unwrap();
    let reset = reset_lens(saved.view(), lens.view(), false).unwrap();
    lens.edit().unset(c"backdrop");
    saved.edit().unset(c"poche");
    assert!(position.view().is(c"backdrop", c"color") && position.view().flag(c"poche"));
    assert_eq!(position.view().num(c"fov"), 33.);
    assert!(reset.view().is(c"backdrop", c"sky") && !reset.view().has(c"sunlight"));
}
