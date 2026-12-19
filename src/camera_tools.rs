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
        unsafe {
            open_camera(selected.as_ptr().cast_mut());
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

#[no_mangle]
pub unsafe extern "C" fn orbital_path(p: *mut Json, cam: *mut Json) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut l: *mut Json = find_id(levels, text(cam, c"levelId".as_ptr().cast_mut()));
    if l.is_null() {
        l = site_floor(p);
    }
    if l.is_null()
        || !is(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"perspective".as_ptr().cast_mut(),
        )
    {
        return null_mut::<Json>();
    }
    let center: V = camera_xz(cam, c"target".as_ptr().cast_mut());
    let delta: V = sub(camera_xz(cam, c"position".as_ptr().cast_mut()), center);
    let radius: f64 = fmax(length(delta), 24.0f64);
    let base: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let start: f64 = atan2(delta.y, delta.x);
    let path0: *mut Json = create(p, c"walkPaths".as_ptr().cast_mut(), id(l));
    let points: *mut Json = put(path0, c"points".as_ptr().cast_mut(), node(ARRAY));
    let mut name: [i8; 80] = [0; 80];
    let paths: *mut Json = get(p, c"walkPaths".as_ptr().cast_mut());
    {
        let mut n: i32 = 1;
        'cycle1: while n <= count(paths) {
            {
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 80]>(),
                    c"Orbital Path %d".as_ptr().cast_mut(),
                    n,
                );
                let mut used: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(paths) {
                        if is(
                            at(paths, i),
                            c"name".as_ptr().cast_mut(),
                            &raw mut name as *mut i8,
                        ) {
                            used = true;
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
                if !used {
                    break 'cycle1;
                }
            }
            n += 1;
        }
    }
    setstr(path0, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    {
        let mut i: i32 = 0;
        while i < 24 {
            {
                let q: V = add(
                    center,
                    rotate(
                        v(radius, 0.0f64),
                        start + ((i as f64) * 3.141592653589793f64) / 12.0f64,
                    ),
                );
                push(
                    points,
                    point(v(
                        round(q.x * 100.0f64) / 100.0f64,
                        round(q.y * 100.0f64) / 100.0f64,
                    )),
                );
            }
            i += 1;
        }
    }
    let speed: f64 = fmax(
        number(
            camera_defaults(p),
            c"pathSpeed".as_ptr().cast_mut(),
            36.0f64,
        ),
        (2.0f64 * 3.141592653589793f64 * radius) / 30.0f64,
    );
    setnum(
        path0,
        c"eyeHeight".as_ptr().cast_mut(),
        floor(
            (num(
                get(cam, c"position".as_ptr().cast_mut()),
                c"y".as_ptr().cast_mut(),
            ) - base)
                * 100.0f64
                + 0.5f64,
        ) / 100.0f64,
    );
    setnum(
        path0,
        c"speed".as_ptr().cast_mut(),
        floor(speed * 100.0f64 + 0.5f64) / 100.0f64,
    );
    setnum(
        path0,
        c"fov".as_ptr().cast_mut(),
        number(cam, c"fov".as_ptr().cast_mut(), 55.0f64),
    );
    setbool(path0, c"closed".as_ptr().cast_mut(), true);
    setpt(path0, c"focus".as_ptr().cast_mut(), center);
    setnum(
        path0,
        c"focusHeight".as_ptr().cast_mut(),
        floor(
            (num(
                get(cam, c"target".as_ptr().cast_mut()),
                c"y".as_ptr().cast_mut(),
            ) - base)
                * 100.0f64
                + 0.5f64,
        ) / 100.0f64,
    );
    return path0;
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

#[no_mangle]
pub unsafe extern "C" fn fit_active() {
    if !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null() {
        setbool(app().lens.get(), c"fit".as_ptr().cast_mut(), true);
        apply_camera(app().lens.get());
    } else if !current_camera().is_null() {
        apply_camera(current_camera());
    } else if app().view.get() == WALK_VIEW {
        frame_view();
    } else {
        fit_overview();
        nav_reset();
    }
    app().rebuild.set(true);
    redraw();
}

unsafe fn pick_camera() -> *mut Json {
    let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
    if count(cams) == 0 {
        notice(wide_ptr!(
            "Place a camera on the plan or save a 3D view first."
        ));
        return null_mut::<Json>();
    }
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(cams) {
            list_row(
                rows,
                text(at(cams, i), c"name".as_ptr().cast_mut()),
                camera_type_name(at(cams, i)),
            );
            i += 1;
        }
    }
    let k: i32 = ChoicePrompt::read(
        wide_str!("Saved Cameras"),
        PlanRef::from_raw(rows),
        0,
        wide_str!("Open View"),
    )
    .show(null_mut::<c_void>());
    drop(rows);
    return at(cams, k);
}

unsafe fn orbit_selection() -> *mut Json {
    return (if selection_count() == 1
        && (is(
            app().sel.get(),
            c"kind".as_ptr().cast_mut(),
            c"perspective".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && find_id(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            id(app().sel.get()),
        ) == app().sel.get()
    {
        app().sel.get()
    } else {
        null_mut::<Json>()
    });
}

unsafe fn orbit_view() -> bool {
    return app().view.get() > PLAN_VIEW
        && !orthographic_view()
        && !walker_view()
        && !walk_playing()
        && !vr_active();
}

unsafe fn create_orbit() {
    let selected = unsafe { orbit_selection() };
    let path0 = if selected.is_null() {
        if !unsafe { orbit_view() } {
            return;
        }
        let mut camera = unsafe { captured_camera() };
        unsafe { orbital_path(plan(), camera.as_mut_ptr()) }
    } else {
        unsafe { orbital_path(plan(), selected) }
    };
    if path0.is_null() {
        return;
    }
    show_view(PLAN_VIEW);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if i != app().level.get()
                && (is(path0, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) as i32) != 0
            {
                change_floor(i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    set_tool(SELECT_TOOL);
    select_one(path0);
    changed(true);
}

unsafe fn enable_camera(menu: *mut c_void, cmd: i32, enabled: bool) {
    EnableMenuItem(
        menu,
        cmd as u32,
        (0 | (if (enabled as i32) != 0 { 0 } else { 1 })) as u32,
    );
    if cmd == CAM_EDIT
        || cmd == CAM_SAVE
        || cmd == CAM_RESET
        || cmd == NAV_HIDE
        || cmd == NAV_SPIN
        || (cmd >= NAV_ORBIT && cmd <= NAV_FOCUS)
    {
        SendMessageW(
            app().camera_bar.get(),
            (1024 + 1) as u32,
            cmd as u64,
            enabled as i64,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_checks(menu: *mut c_void) {
    let active: bool = app().view.get() > PLAN_VIEW && !walk_playing() && !vr_active();
    let saved: bool = (active as i32) != 0 && !current_camera().is_null();
    let nav: bool = (active as i32) != 0 && !walker_view();
    let perspective: bool = (nav as i32) != 0 && !orthographic_view();
    let orbit: bool = (nav as i32) != 0
        && get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
        && app().view.get() != FRONT_VIEW
        && app().view.get() != SIDE_VIEW;
    let iso: bool = (active as i32) != 0
        && (is(
            app().lens.get(),
            c"view".as_ptr().cast_mut(),
            c"isometric".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let floor0: bool = (active as i32) != 0
        && (is(
            app().lens.get(),
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (!saved || !item_locked(current_camera()));
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 1) as u32,
        CAM_ISO_PREV as u64,
        iso as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 1) as u32,
        CAM_ISO_NEXT as u64,
        iso as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 1) as u32,
        CAM_LOWER as u64,
        floor0 as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 2) as u32,
        CAM_LOWER as u64,
        option(
            app().lens.get(),
            c"showLowerFloors".as_ptr().cast_mut(),
            true,
        ) as i64,
    );
    enable_camera(menu, CAM_RESET, saved);
    enable_camera(menu, CAM_POSITION, saved);
    enable_camera(menu, CAM_SAVE, active);
    enable_camera(menu, CAM_EDIT, active);
    enable_camera(
        menu,
        EXIT_CAMERA,
        app().view.get() > PLAN_VIEW && !vr_active(),
    );
    enable_camera(
        menu,
        CAM_PATH,
        !orbit_selection().is_null() || (orbit_view() as i32) != 0,
    );
    let paths: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    let selected_path: *mut Json = if !get(app().sel.get(), c"points".as_ptr().cast_mut()).is_null()
    {
        find_id(paths, id(app().sel.get()))
    } else {
        null_mut::<Json>()
    };
    let path0: *mut Json = if !selected_path.is_null() {
        selected_path
    } else {
        walk_panel_path()
    };
    let editable: bool = count(paths) > 0 && (path0.is_null() || !item_locked(path0));
    let picked: bool = !app().sel.get().is_null()
        && selected_path == app().sel.get()
        && app().picked_frame.get() >= 0;
    enable_camera(menu, WALK_FILE, count(paths) > 0);
    enable_camera(menu, WALK_KEY_ADD, editable);
    enable_camera(
        menu,
        WALK_KEY_DELETE,
        (editable as i32) != 0
            && (!picked
                || count(get(
                    at(
                        get(path0, c"points".as_ptr().cast_mut()),
                        app().picked_frame.get(),
                    ),
                    c"key".as_ptr().cast_mut(),
                )) > 0),
    );
    enable_camera(menu, NAV_HIDE, perspective);
    {
        let mut cmd: i32 = NAV_ORBIT;
        while cmd <= NAV_SPIN {
            {
                let mut enabled: bool = perspective;
                if cmd == NAV_PAN
                    || cmd == NAV_CENTER
                    || cmd == NAV_FOCUS
                    || cmd == NAV_SELECTION
                    || cmd == KEY_PAN
                {
                    enabled = nav;
                } else if cmd == NAV_ORBIT
                    || cmd == KEY_ORBIT
                    || cmd == NAV_SPIN
                    || (cmd >= NAV_IN && cmd <= NAV_ORBIT_RIGHT)
                {
                    enabled = orbit;
                }
                enable_camera(menu, cmd, enabled);
                if cmd <= KEY_TILT {
                    let on: bool = (enabled as i32) != 0
                        && (cmd == app().key_nav.get()
                            || cmd
                                == (if app().click_nav.get() != 0 {
                                    app().click_nav.get()
                                } else {
                                    app().mouse_nav.get()
                                }));
                    CheckMenuItem(
                        menu,
                        cmd as u32,
                        (if (on as i32) != 0 { 8 } else { 0 }) as u32,
                    );
                    SendMessageW(
                        app().camera_bar.get(),
                        (1024 + 2) as u32,
                        cmd as u64,
                        on as i64,
                    );
                }
            }
            cmd += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn camera_command(cmd: i32) -> bool {
    if cmd >= CAM_PLACE && cmd <= CAM_WALL {
        start_variant(LINE_TOOL, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == FRONT_VIEW || cmd == SIDE_VIEW || cmd == CAM_LEFT || cmd == CAM_BACK || cmd == CAM_ALL
    {
        let k: i32 = if cmd == CAM_LEFT {
            3
        } else {
            (if cmd == CAM_BACK {
                2
            } else {
                (if cmd == SIDE_VIEW { 1 } else { 0 })
            })
        };
        if count(get(plan(), c"walls".as_ptr().cast_mut())) == 0 {
            if cmd == FRONT_VIEW || cmd == SIDE_VIEW {
                return false;
            }
            notice(wide_ptr!("Draw walls before creating exterior elevations."));
            return true;
        }
        let lib = PlanRef::from_raw(scene_library().data);
        let mut drawing = PlanEdit::from_raw(plan());
        let aspect = view_aspect();
        if let Some(index) = elevation(lib, drawing.reborrow(), k, aspect) {
            if cmd == CAM_ALL {
                for side in 1..=3 {
                    elevation(lib, drawing.reborrow(), side, aspect);
                }
            }
            publish_camera(index);
        }
        return true;
    }
    'cases2: {
        match cmd {
            ISO_VIEW | CAM_ISO_PREV | CAM_ISO_NEXT => {
                if cmd == ISO_VIEW
                    || (app().view.get() == ISO_VIEW
                        && (is(
                            app().lens.get(),
                            c"view".as_ptr().cast_mut(),
                            c"isometric".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        && !walk_playing()
                        && !vr_active())
                {
                    view_isometric(if cmd == CAM_ISO_PREV { (-1i32) } else { 1 });
                }
            }
            CAM_LOWER => {
                if app().view.get() != FLOOR_VIEW
                    || !is(
                        app().lens.get(),
                        c"view".as_ptr().cast_mut(),
                        c"floor-overview".as_ptr().cast_mut(),
                    )
                    || (walk_playing() as i32) != 0
                    || (vr_active() as i32) != 0
                {
                    break 'cases2;
                }
                let c: *mut Json = current_camera();
                if !c.is_null() && (item_locked(c) as i32) != 0 {
                    break 'cases2;
                }
                let lower: bool = !option(
                    app().lens.get(),
                    c"showLowerFloors".as_ptr().cast_mut(),
                    true,
                );
                setbool(
                    app().lens.get(),
                    c"showLowerFloors".as_ptr().cast_mut(),
                    lower,
                );
                app().rebuild.set(true);
                if !c.is_null() {
                    if lower {
                        unset(c, c"showLowerFloors".as_ptr().cast_mut());
                    } else {
                        setbool(c, c"showLowerFloors".as_ptr().cast_mut(), false);
                    }
                    changed(true);
                } else {
                    update_ui();
                    redraw();
                }
                break 'cases2;
            }
            CAM_DEFAULTS => {
                camera_default_page(null_mut::<u16>());
            }
            CAM_PATH => {
                create_orbit();
            }
            CAM_OPEN => {
                let c: *mut Json =
                    if !get(app().sel.get(), c"position".as_ptr().cast_mut()).is_null() {
                        app().sel.get()
                    } else {
                        pick_camera()
                    };
                if !c.is_null() && !open_camera(c) {
                    notice(wide_ptr!("The camera has no valid viewing direction."));
                }
                break 'cases2;
            }
            CAM_ORTHO | CAM_ORTHO_FLOOR => {
                open_overview(
                    if cmd == CAM_ORTHO {
                        ISO_VIEW
                    } else {
                        FLOOR_VIEW
                    },
                    true,
                );
            }
            CAM_RESET | CAM_POSITION => {
                let c: *mut Json = current_camera();
                if c.is_null() {
                    notice(wide_ptr!("Open a saved camera first."));
                } else {
                    let draft: *mut Json = copy(c);
                    if cmd == CAM_POSITION {
                        let mut fields: [*mut i8; 7] = [
                            c"shadows".as_ptr().cast_mut(),
                            c"backdrop".as_ptr().cast_mut(),
                            c"backdropColor".as_ptr().cast_mut(),
                            c"hideFacing".as_ptr().cast_mut(),
                            c"sunlight".as_ptr().cast_mut(),
                            c"poche".as_ptr().cast_mut(),
                            c"showLowerFloors".as_ptr().cast_mut(),
                        ];
                        {
                            let mut i: i32 = 0;
                            while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32))
                            {
                                {
                                    let value: *mut Json =
                                        get(app().lens.get(), fields[i as usize]);
                                    if !value.is_null() {
                                        put(draft, fields[i as usize], copy(value));
                                    }
                                }
                                i += 1;
                            }
                        }
                    }
                    let level: i32 = app().level.get();
                    if apply_camera(draft) {
                        if app().level.get() != level {
                            select_one(null_mut::<Json>());
                            refresh();
                        }
                        update_ui();
                        redraw();
                    }
                    drop(draft);
                }
                break 'cases2;
            }
            CAM_EDIT => {
                if app().view.get() == PLAN_VIEW {
                    if !camera_specification(app().sel.get()) {
                        notice(wide_ptr!("Open a 3D view or select a camera first."));
                    }
                    break 'cases2;
                }
                if !current_camera().is_null() {
                    camera_specification(current_camera());
                    break 'cases2;
                }
                let mark = DrawingMark::capture();
                let view = ViewMark::capture();
                let mut draft = unsafe { PlanRef::from_raw(app().lens.get()) }
                    .duplicate()
                    .unwrap_or_else(json::Owned::empty_object);
                unsafe { CapturedView::capture() }.write_to(draft.edit());
                let render = unsafe { camera_form_lighting(draft.view()) };
                let Some(update) = (unsafe { camera_dialog(draft, render) }) else {
                    break 'cases2;
                };
                if mark != DrawingMark::capture() || !view.current() {
                    break 'cases2;
                }
                unsafe {
                    apply_camera_lighting(update.camera.view().id(), update.changes.view());
                }
                if unsafe { use_lens(update.camera) } {
                    app().camera_moved.set(true);
                    update_ui();
                    redraw();
                }
                break 'cases2;
            }
            CAM_SAVE | SAVE_CAMERA => {
                save_view(cmd == SAVE_CAMERA);
            }
            CAM_BAR => {
                setbool(
                    app().prefs.get(),
                    c"cameraBar".as_ptr().cast_mut(),
                    !option(app().prefs.get(), c"cameraBar".as_ptr().cast_mut(), true),
                );
                preferences_save();
                update_ui();
                arrange_windows();
                redraw();
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}
