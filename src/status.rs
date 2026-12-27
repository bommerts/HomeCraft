//! The status bar copies the current editor values before any window
//! message can change the document, selection or workspace.
use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    rc::Rc,
};

const TOOL_NAMES: [&[u16]; 37] = [
    wide_str!("Select Objects"),
    wide_str!("Straight Exterior Wall"),
    wide_str!("Straight Interior Wall"),
    wide_str!("Room Divider"),
    wide_str!("Half Wall"),
    wide_str!("Foundation Wall"),
    wide_str!("Rectangular Room"),
    wide_str!("Hinged Door"),
    wide_str!("Window"),
    wide_str!("Cased Opening"),
    wide_str!("Stairs"),
    wide_str!("Beam"),
    wide_str!("Draw Line"),
    wide_str!("Rectangle"),
    wide_str!("Circle"),
    wide_str!("Draw Arc"),
    wide_str!("Text"),
    wide_str!("Manual Dimension"),
    wide_str!("Arrow"),
    wide_str!("Place Library Object"),
    wide_str!("Material Painter"),
    wide_str!("Patio"),
    wide_str!("Driveway"),
    wide_str!("Sidewalk"),
    wide_str!("Deck"),
    wide_str!("Cold Water"),
    wide_str!("Hot Water"),
    wide_str!("Drain"),
    wide_str!("Supply Duct"),
    wide_str!("Connect Electrical"),
    wide_str!("Break Wall"),
    wide_str!("Terrain Perimeter"),
    wide_str!("Elevation Point"),
    wide_str!("Elevation Line"),
    wide_str!("Hill"),
    wide_str!("Valley"),
    wide_str!("Walkthrough Path"),
];
#[derive(Copy, Clone)]
struct StatusField {
    key: &'static CStr,
    label: &'static [u16],
    width: i32,
    show: bool,
}
const FIELDS: [StatusField; 6] = [
    StatusField {
        key: c"floor",
        label: wide_str!("Floor Level / Layout Page"),
        width: 102,
        show: true,
    },
    StatusField {
        key: c"layer",
        label: wide_str!("Object Layer"),
        width: 205,
        show: true,
    },
    StatusField {
        key: c"group",
        label: wide_str!("Object Drawing Group"),
        width: 85,
        show: false,
    },
    StatusField {
        key: c"coords",
        label: wide_str!("Coordinates"),
        width: 247,
        show: true,
    },
    StatusField {
        key: c"size",
        label: wide_str!("View Window Size"),
        width: 112,
        show: false,
    },
    StatusField {
        key: c"render",
        label: wide_str!("Render Status"),
        width: 157,
        show: true,
    },
];

const SET_PARTS: u32 = 1028;
const SET_TEXT: u32 = 1035;
const SET_TIP: u32 = 1041;

thread_local! {
    static BAR:RefCell<Option<Rc<StatusBar>>>=const{RefCell::new(None)};
    static SELECTION_LAYER:Cell<[u16;192]>=const{Cell::new([0;192])};
}

#[derive(Default)]
struct StatusBar {
    handle: *mut c_void,
    updating: Cell<bool>,
    pending: Cell<bool>,
    positions: RefCell<Vec<i32>>,
    // SB_GETTEXTW has no capacity parameter. Keep at most seven local
    // labels and invalidate them on writes from outside this renderer.
    labels: RefCell<[Option<Vec<u16>>; 7]>,
    writing: Cell<Option<(u32, u64, i64)>>,
}

struct Part<'a> {
    label: &'a [u16],
    tip: &'a [u16],
    width: i32,
}

fn part_positions(parts: &[Part<'_>], right: i32, scale: impl Fn(i32) -> i32) -> Vec<i32> {
    let total: i32 = parts.iter().map(|p| p.width).sum();
    let width = scale(total).min((right - scale(160)).max(0));
    let mut offset = 0;
    let mut positions = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        offset += part.width;
        let end = if i + 1 == parts.len() {
            -1
        } else if total > 0 {
            right - width + MulDiv(width, offset, total)
        } else {
            right
        };
        positions.push(end);
    }
    positions
}

impl StatusBar {
    fn active(&self) -> bool {
        editor_available()
            && app().status.get() == self.handle
            && BAR.with_borrow(|slot| slot.as_deref().is_some_and(|bar| std::ptr::eq(bar, self)))
    }

    fn changed(&self, msg: u32, wp: u64, lp: i64) {
        match msg {
            SET_PARTS => {
                if self.writing.get() != Some((msg, wp, lp)) {
                    self.positions.borrow_mut().clear();
                }
                self.labels.borrow_mut().fill(None);
            }
            12 => self.labels.borrow_mut()[0] = None,
            1025 | SET_TEXT if msg != SET_TEXT || self.writing.get() != Some((msg, wp, lp)) => {
                if let Some(label) = self.labels.borrow_mut().get_mut((wp & 255) as usize) {
                    *label = None;
                }
            }
            _ => {}
        }
    }

    fn display(&self, parts: &[Part<'_>]) {
        if !self.active() || !(1..=7).contains(&parts.len()) {
            return;
        }
        let mut bounds = tagRECT::default();
        // SAFETY: a live subclass owns this registration. All message data
        // stays in local buffers through synchronous control processing.
        if unsafe { GetClientRect(self.handle, &mut bounds) } == 0 {
            return;
        }
        let positions = part_positions(parts, bounds.right, |n| ui_px(n));
        if *self.positions.borrow() != positions {
            let wp = positions.len() as u64;
            let lp = positions.as_ptr() as i64;
            let _writing = TemporaryCell::new(&self.writing, Some((SET_PARTS, wp, lp)));
            self.positions.replace(positions.clone());
            if unsafe { SendMessageW(self.handle, SET_PARTS, wp, lp) } == 0 || !self.active() {
                self.positions.borrow_mut().clear();
                return;
            }
        }
        for (i, part) in parts.iter().enumerate() {
            if !self.active() || !part.label.contains(&0) || !part.tip.contains(&0) {
                return;
            }
            let wp = i as u64;
            let lp = part.label.as_ptr() as i64;
            let label = wide_content(part.label);
            if self.labels.borrow()[i].as_deref() != Some(label) {
                self.labels.borrow_mut()[i] = Some(label.to_vec());
                let _writing = TemporaryCell::new(&self.writing, Some((SET_TEXT, wp, lp)));
                // SAFETY: the control copies the terminated string. No
                // cache borrow crosses dispatch, even if it closes the bar.
                if unsafe { SendMessageW(self.handle, SET_TEXT, wp, lp) } == 0 {
                    self.labels.borrow_mut()[i] = None;
                }
            }
            if !self.active() {
                return;
            }
            // SAFETY: SB_SETTIPTEXTW copies the terminated tip.
            unsafe {
                SendMessageW(self.handle, SET_TIP, wp, part.tip.as_ptr() as i64);
            }
        }
    }

    unsafe fn context(&self, lp: i64) {
        let mut point = tagPOINT {
            x: lp as i16 as i32,
            y: (lp >> 16) as i16 as i32,
        };
        if point.x == -1 && point.y == -1 {
            point = tagPOINT { x: 5, y: 0 };
            if unsafe { ClientToScreen(self.handle, &mut point) } == 0 {
                return;
            }
        }
        let Some(menu) = ToolMenu::new() else {
            return;
        };
        let visible = unsafe { visible_fields() };
        for (i, (field, checked)) in FIELDS.iter().zip(visible).enumerate() {
            menu.checked_command(i as i32 + 1, field.label, true, checked);
        }
        if !self.active() {
            return;
        }
        let owner = app().main.get();
        let choice = unsafe { menu.choose(owner, point) };
        if !self.active() || owner != app().main.get() {
            return;
        }
        if let Some(index) = choice
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < FIELDS.len())
        {
            let field = &FIELDS[index];
            let show = unsafe { visible_fields() }[index];
            // Do not undo a newer preference applied during the popup.
            if show == visible[index] {
                unsafe { PlanEdit::from_raw(app().prefs.get()) }
                    .ensure_object(c"statusFields")
                    .set_flag(field.key, !show);
                unsafe {
                    SetTimer(owner, 8, 300, None);
                }
            }
        }
        unsafe {
            refresh_status();
        }
    }
}

/// # Safety
/// Call during control creation on the editor thread after setting
/// app.status to a new live status bar.
pub unsafe fn attach_status() {
    let handle = app().status.get();
    if handle.is_null() {
        return;
    }
    let bar = Rc::new(StatusBar {
        handle,
        ..Default::default()
    });
    if unsafe { SetWindowSubclass(handle, status_proc, 1, 0) } != 0 {
        BAR.set(Some(bar));
    }
}

unsafe extern "C" fn status_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    id: u64,
    _data: u64,
) -> i64 {
    let bar = BAR.with_borrow(Clone::clone).filter(|bar| bar.handle == h);
    if msg == 130 {
        unsafe {
            RemoveWindowSubclass(h, status_proc, id);
        }
        if bar.is_some() {
            BAR.take();
            if editor_available() && app().status.get() == h {
                app().status.set(null_mut());
            }
        }
    } else if let Some(bar) = bar.filter(|bar| bar.active()) {
        if msg == 123 {
            unsafe {
                bar.context(lp);
            }
            return 0;
        }
        bar.changed(msg, wp, lp);
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// # Safety
/// Read preferences on their owning thread before any control messages.
unsafe fn visible_fields() -> [bool; 6] {
    let settings = unsafe { PlanRef::from_raw(app().prefs.get()) }.field(c"statusFields");
    FIELDS.map(|f| settings.option(f.key, f.show))
}

fn selection_layer(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    items: &[SelectedRow<'_>],
) -> [u16; 192] {
    let mut layer = None;
    for selected in items {
        let item = selected.row;
        let group = selected.group;
        let fallback = if selected.source == SelectionOrigin::FramingPreview {
            c"framing"
        } else {
            group_layer_name(library, drawing, group, item)
        };
        let key = assigned_layer(drawing, group, item, Some(fallback)).unwrap_or(fallback);
        if key.is_empty() {
            continue;
        }
        if layer.is_some_and(|old| old != key) {
            return utf16("Layer: Multiple Values");
        }
        layer = Some(key);
    }
    let Some(key) = layer else {
        return [0; 192];
    };
    let mut label = utf16("Layer: ");
    write_wide(&mut label[7..], layer_caption(library, drawing, key));
    label
}

/// # Safety
/// Read the live drawing, preview and catalog on the editor thread.
pub unsafe fn refresh_selection_layer() {
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let rows = unsafe { selected_items(drawing, &editor) }.unwrap_or_default();
    SELECTION_LAYER.set(selection_layer(library, drawing, &rows));
}

fn floor_number(drawing: PlanRef<'_>, level: i32) -> i32 {
    let first = drawing
        .field(c"levels")
        .children()
        .position(|l| l.is(c"kind", c"floor"))
        .unwrap_or(0) as i32;
    level.saturating_sub(first).saturating_add(1)
}

fn status_string<const N: usize>(text: &str) -> [u16; N] {
    let mut out = [0; N];
    append_wide(&mut out, text);
    out
}

// Read every model value before asking a control for its current page.
// A page query can synchronously replace the drawing and close its tab.
struct StatusText {
    message: [u16; 1024],
    floor_name: [u16; 128],
    number: i32,
    coordinates: [u16; 160],
    layer: [u16; 192],
    group: bool,
    render: [u16; 80],
    visible: [bool; 6],
    workspace: *mut c_void,
    view: *mut c_void,
    sheet: bool,
}

struct ToolHint<'a> {
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    item: PlanRef<'a>,
    style: PlanRef<'a>,
    options: PlanRef<'a>,
    material: PlanRef<'a>,
    prefs: PlanRef<'a>,
    cad: Option<&'static [u16]>,
    section: i32,
    dimension: Option<[u16; 384]>,
    edit: Option<[u16; 384]>,
}

fn join_text<const N: usize>(parts: &[&[u16]]) -> [u16; N] {
    let mut result = [0; N];
    let mut length = 0;
    for part in parts {
        let units = wide_content(part);
        if units.len() >= N - length {
            break;
        }
        result[length..length + units.len()].copy_from_slice(units);
        length += units.len();
    }
    result
}

impl ToolHint<'_> {
    fn message(&self, workspace: bool, sheet: bool) -> [u16; 1024] {
        if workspace {
            let hint: &[u16] = if sheet {
                wide_str!("Send views to the layout. Page Up and Page Down change pages.")
            } else {
                wide_str!("Edit unit costs, markup and notes in the table. Use Export to save a spreadsheet.")
            };
            return join_text(&[wide_str!(" "), hint]);
        }
        let editor = app();
        let tool = editor.tool.get();
        let variant = editor.variant.get();
        let in_plan = editor.view.get() == PLAN_VIEW;
        let locks = self.drawing.field(c"layerLocks");
        let locked = |key: &CStr| !key.is_empty() && locks.flag(key);
        let mut typed = [0; 96];
        write_wide(&mut typed, fixed_cstr(&editor.typed.get()));
        let mut hint: &[u16] = if walker_locked() {
            wide_str!("W A S D or arrows to walk, Shift to run, Esc to release the mouse")
        } else {
            if walker_view() {
                wide_str!("W A S D or arrows to walk, Shift to run. Click to capture the mouse or drag to look")
            } else {
                if !in_plan {
                    wide_str!("Drag to orbit, middle-drag to pan, wheel to zoom")
                } else {
                    if tool == WALK_PATH {
                        wide_str!(
                            "Click path points. Enter to finish, Backspace to undo, Esc to cancel"
                        )
                    } else {
                        TOOL_NAMES[(tool - SELECT_TOOL) as usize]
                    }
                }
            }
        };
        let mut variant_name = [0; 256];
        if tool == BEAM && in_plan {
            hint = if editor.chain.get() {
                wide_str!("Click the other end or type a length and press Enter. Esc cancels")
            } else {
                wide_str!("Drag a beam or click both ends. Change its size in Properties")
            };
        }
        if variant != 0 {
            write_wide(&mut variant_name, action_label(self.library, variant));
            hint = &variant_name;
            if variant >= CURVE_EXT && variant <= CURVE_PONY {
                hint = if editor.bending.get() {
                    wide_str!("Click a point on the curved wall")
                } else {
                    wide_str!("Drag from the start to the end, then click to bend the wall")
                };
            } else if variant == EL_AUTO_OUTLET {
                hint = if locked(c"electrical") {
                    wide_str!("Unlock the Electrical layer to place outlets")
                } else {
                    wide_str!("Click a room to place outlets along its walls and lights above sinks. Esc ends")
                };
            } else if tool == PLACE
                && self.item.has(c"electrical")
                && locked(self.item.text(c"layer"))
            {
                hint = wide_str!("Unlock the device layer before placing electrical items");
            } else if corner_tool() {
                hint = if locked(c"corner-trim") {
                    wide_str!("Unlock the Corner Trim layer to place trim")
                } else {
                    wide_str!("Click where two wall faces meet. Choose the inside or outside corner. Esc ends")
                };
            } else if variant == MOLD_REPLACE {
                hint = if in_plan {
                    wide_str!("Click a room or molding path to replace matching profiles. Shift-click to choose one. Esc ends")
                } else {
                    wide_str!("Click a molding to replace its profile. Esc ends")
                };
            } else if variant == FRAME_REF {
                hint = wide_str!("Click to set the framing reference point");
            } else if variant == CAM_PLACE {
                hint = wide_str!("Drag from the camera to the focal point. Shift allows any angle");
            } else if variant == CAM_SECTION {
                hint = wide_str!("Drag along the cut line. Shift allows any angle");
            } else if variant == CAM_BACK_CLIP {
                hint = wide_str!("Drag from the cut to the back limit of the view");
            } else if variant == CAM_WALL {
                hint =
                    wide_str!("Click inside a room near a wall, or drag toward the wall to show");
            } else if frame_tool() {
                hint = if editor.chain.get() || editor.drag.get() == 1 {
                    wide_str!("Click the end or type a length and press Enter. Ctrl allows any angle. Esc cancels")
                } else {
                    wide_str!("Click both ends or drag to draw a framing member or line")
                };
            } else if variant == GABLE_LINE {
                hint = if self.options.has(c"a") || self.options.has(c"firstPt") {
                    wide_str!("Click the end of the gable line. Ctrl allows any angle. Esc cancels")
                } else {
                    wide_str!("Click both ends or drag a line outside an exterior wall")
                };
            } else if variant == ROOF_PLANE || variant == CEILING_PLANE {
                hint = if self.options.has(c"a") {
                    wide_str!("Click on the uphill side to set the depth of the plane")
                } else {
                    if self.options.has(c"firstPt") {
                        wide_str!("Click the end of the baseline")
                    } else {
                        wide_str!("Click or drag the baseline, then click on the uphill side")
                    }
                };
            } else if variant == ROOF_JOIN_TOOL || variant == JOIN_ROOFS {
                hint = if self.options.flag(c"selected") {
                    wide_str!(
                        "Click inside the other roof plane near the edge to join. Esc cancels"
                    )
                } else {
                    if self.options.has(c"first") {
                        wide_str!("Click the edge of the second plane to join")
                    } else {
                        wide_str!("Click an edge on the first roof plane")
                    }
                };
            } else if run_drawing() {
                hint = if !editor.sketch.get().is_null() {
                    wide_str!("Click or type a length. Shift for 45 degrees, Ctrl for any angle. Esc finishes")
                } else {
                    wide_str!("Click or drag to start a run. Click a matching end to continue it")
                };
            } else if site_sketch() {
                hint = if editor.sketch.get().is_null() {
                    wide_str!("Click points or drag a section. Hold Ctrl for any angle")
                } else {
                    if site_closes() {
                        wide_str!("Click or type a length. Click the first point to close. Enter or Esc finishes")
                    } else {
                        wide_str!(
                        "Click or type a length. Backspace removes a point. Enter or Esc finishes"
                    )
                    }
                };
            } else if site_shape_tool(variant) {
                hint = wide_str!("Click for a default size or drag between opposite corners");
            } else if !editor.sketch.get().is_null() {
                hint = if editor.sketch_closed.get() {
                    wide_str!("Click corners or drag a rectangle. Enter to close, Backspace to undo, Esc to cancel")
                } else {
                    wide_str!("Click points. Enter to finish, Backspace to undo, Esc to cancel")
                };
            } else if variant == WALL_REGION {
                hint = if self.options.flag(c"wallBand") {
                    wide_str!(
                        "Click wall faces to paste the copied finish and heights. Esc to finish"
                    )
                } else {
                    wide_str!("Click a wall face to cover it or drag along the wall to add a band")
                };
            }
        }
        if let Some(cad) = self.cad {
            hint = cad;
        }
        if in_plan && tool == STAIR {
            hint = if editor.stair_kind.get() == 7 {
                wide_str!("Click for a square landing or drag opposite corners. R rotates")
            } else {
                if variant == STAIR_KIND {
                    wide_str!(
                        "Click near a landing to climb to it. R rotates, Ctrl skips alignment"
                    )
                } else {
                    if editor.stair_kind.get() == 0 || editor.stair_kind.get() == 6 {
                        wide_str!(
                            "Click or drag a run. R rotates, Alt draws down, Ctrl skips alignment"
                        )
                    } else {
                        wide_str!(
                            "Click to place or drag to orient. R rotates, Ctrl skips alignment"
                        )
                    }
                }
            };
        }
        if let Some(detail) = &self.dimension {
            hint = detail;
        }
        let selected = self
            .drawing
            .field(c"dimensions")
            .resolve_child(editor.sel.get());
        if in_plan
            && tool == SELECT_TOOL
            && editor.selection_len() == 1
            && selected.has(c"a")
            && !selected.is(c"kind", c"angular")
        {
            hint = if editor.dim_extensions.get() {
                wide_str!("Drag the ends of extension lines. Double-click the dimension for exact lengths. Edit Extensions exits this mode")
            } else {
                wide_str!("Drag a circle to rotate a label, a diamond at either end to extend, or the + to add a point")
            };
        }
        if variant == WALK_KEY_ADD {
            hint = wide_str!("Click the path to add a key frame. Ctrl+E edits the selected frame");
        }
        if variant == WALK_KEY_DELETE {
            hint = wide_str!("Click a key frame on the selected path to remove it");
        }
        if walk_playing() {
            hint = wide_str!("Playing walkthrough. Press Esc to stop");
        }
        if variant == CAM_WALL {
            hint = wide_str!("Click in a room near a wall or drag toward it");
        }
        if variant == CAM_PLACE {
            hint = wide_str!("Drag from the camera to its target");
        }
        if variant == SUN_ANGLE {
            hint = wide_str!("Click to place a Sun Angle arrow");
        }
        if variant == CAM_SECTION {
            hint = wide_str!("Drag along the cut line");
        }
        if variant == CAM_BACK_CLIP {
            hint = wide_str!("Drag from the cut line to the back of the section");
        }
        if !in_plan {
            if editor.mouse_nav.get() == R_ROTATE {
                hint = wide_str!(
                    "Drag left or right to rotate the backdrop. Esc returns to the camera."
                );
            } else if solar_drag(editor.mouse_nav.get()) {
                hint = if editor.mouse_nav.get() == MOON_MOVE {
                    wide_str!("Drag or Ctrl+click to place the moon. Esc returns to the camera.")
                } else {
                    wide_str!("Drag or Ctrl+click to place the sun. Esc returns to the camera.")
                };
            } else if editor.click_nav.get() == NAV_CENTER {
                hint = wide_str!("Click a surface to center the camera");
            } else if editor.click_nav.get() == NAV_FOCUS {
                hint = wide_str!("Click an object to fill the view");
            } else if editor.spin.get() != 0.0 {
                hint = wide_str!("Press Esc to stop spinning");
            } else if editor.mouse_nav.get() == NAV_PAN {
                hint = wide_str!("Drag to pan, wheel to zoom");
            } else if editor.mouse_nav.get() == NAV_DOLLY {
                hint = wide_str!("Drag to move and turn, right-drag to tilt");
            } else if editor.mouse_nav.get() == NAV_TILT {
                hint = wide_str!("Drag to look, right-drag to orbit");
            }
        }
        if self.section != 0 {
            hint = if self.section == TEXT_TOOL {
                wide_str!("Click to add text to the section. Esc to finish")
            } else {
                wide_str!(
                    "Drag or click two points in the section. Shift for any angle. Esc to finish"
                )
            };
        }
        if editor.copy_mode.get() != 0 {
            hint = if editor.copy_mode.get() == MULTIPLE_COPY {
                wide_str!("Drag to place each copy. Esc finishes")
            } else {
                wide_str!("Drag the selection to place a copy. Esc cancels")
            };
        }
        if let Some(edit) = &self.edit {
            hint = edit;
        }

        if variant == DRAW_RAILING && in_plan {
            hint = wide_str!(
                "Click to start a railing. Click each corner or type a length. Esc finishes"
            );
        }
        let wall_hint: [u16; 256];
        if in_plan
            && (EXTERIOR..=FOUNDATION).contains(&tool)
            && (editor.drag.get() == 1 || editor.chain.get())
            && variant != WALL_REGION
        {
            let a = editor.start.get();
            let b = editor.end.get();
            let length = dist(a, b);
            if length > 0.001 {
                let measure = plan_length_text(self.drawing, length);
                let angle = screen_angle(a, b);
                wall_hint = status_string(&format!(
                    "Length {measure}, Angle {angle:.2}°   Tab for coordinates"
                ));
                hint = &wall_hint;
            } else if editor.chain.get() {
                hint = wide_str!(
                    "Click the next corner or enter a length. Double-click or Esc finishes"
                );
            }
        }
        let mut selection = [0; 256];
        let mut picked = [0; 256];
        if tool == STAIR && editor.stair_kind.get() != 0 {
            let kind = stair_types
                .get(editor.stair_kind.get() as usize)
                .unwrap_or(&stair_types[0])
                .text();
            selection = status_string(&format!("({})", kind.to_string_lossy()));
        } else if editor.selection_len() > 1 {
            selection = status_string(&format!("{} selected", editor.selection_len()));
        } else if tool == PAINT_TOOL {
            let adjusting = variant == PAINT_EDIT;
            let scope = self.prefs.field(c"materials").text(if adjusting {
                c"adjustScope"
            } else {
                c"scope"
            });
            let scope = if !scope.is_empty() {
                scope
            } else if adjusting {
                c"plan"
            } else {
                c"component"
            };
            let mut label = [0; 190];
            write_wide(
                &mut label,
                if self.material.is_null() {
                    c"Default finish"
                } else {
                    self.material.text(c"name")
                },
            );
            let suffix = status_string::<256>(&format!(" ({})", scope.to_string_lossy()));
            selection = join_text(&[&label, &suffix]);
            hint = match variant {
                PAINT_PICK => wide_str!("Click a surface to sample its material"),
                PAINT_EDIT => wide_str!("Click to edit a material"),
                _ => wide_str!("Click to paint. Alt+click to sample"),
            };
            let readout = paint_label();
            if readout[0] != 0 {
                write_wide(&mut picked, fixed_cstr(&readout));
                hint = &picked;
            }
        } else if tool == PLACE {
            write_wide(&mut selection, self.item.text(c"name"));
        } else if !self.style.is_null() {
            write_wide(&mut selection, self.style.text(c"label"));
        } else if editor.faces.get().limited {
            selection = utf16("Room detection limit reached");
        }
        if in_plan {
            let rooms = editor.faces.get().n;
            let suffix = status_string::<48>(&format!(
                "    {rooms} room{}",
                if rooms == 1 { "" } else { "s" }
            ));
            join_text(&[
                wide_str!(" "),
                hint,
                wide_str!("  "),
                &selection,
                wide_str!("  "),
                &typed,
                &suffix,
            ])
        } else {
            join_text(&[wide_str!(" "), hint, wide_str!("  "), &selection])
        }
    }
}

impl StatusText {
    /// # Safety
    /// The editor holds the active catalog, drawing, preferences and
    /// temporary tool trees. This read finishes before sending messages.
    unsafe fn read() -> Self {
        let editor = app();
        let workspace = workspace_active();
        let sheet = !workspace.is_null() && workspace == workspace_find(SHEETS);
        let drawing = workspace.is_null() && editor.view.get() == PLAN_VIEW;
        let view = if !workspace.is_null() {
            workspace
        } else if drawing {
            editor.canvas.get()
        } else {
            editor.gl.get()
        };
        let material = if editor.tool.get() == PAINT_TOOL && editor.selection_len() <= 1 {
            unsafe { paint_current() }
        } else {
            null_mut()
        };
        let plan = unsafe { PlanRef::from_raw(plan()) };
        let mut floor_name = [0; 128];
        write_wide(
            &mut floor_name,
            plan.field(c"levels").at(editor.level.get()).text(c"name"),
        );
        let number = floor_number(plan, editor.level.get());
        let coordinates = if drawing {
            let units = LengthFormat::of(plan);
            let mouse = editor.mouse.get();
            status_string(&format!(
                "X  {}    Y  {}",
                units.text(mouse.x),
                units.text(mouse.y)
            ))
        } else {
            [0; 160]
        };
        let render = if drawing || !workspace.is_null() {
            [0; 80]
        } else {
            match trace_progress() {
                0 if walker_view() => utf16("Walkthrough"),
                0 => utf16("Finished Rendering"),
                n => status_string(&format!(
                    "{n} rendering sample{}",
                    if n == 1 { "" } else { "s" }
                )),
            }
        };
        let group = !editor.sel.get().is_null();
        let layer = if group {
            SELECTION_LAYER.get()
        } else {
            [0; 192]
        };
        let hint = unsafe {
            ToolHint {
                library: PlanRef::from_raw(scene_library().data),
                drawing: plan,
                material: PlanRef::from_raw(material),
                item: PlanRef::from_raw(editor.item.get()),
                style: PlanRef::from_raw(editor.style.get()),
                options: PlanRef::from_raw(editor.tool_options.get()),
                prefs: PlanRef::from_raw(editor.prefs.get()),
                cad: if drawing { current_cad_hint() } else { None },
                section: section_tool(),
                dimension: if drawing && dim_tool(editor.variant.get()) {
                    current_dimension_hint()
                } else {
                    None
                },
                edit: if editor.edit_mode.get() != 0 {
                    Some(current_edit_hint())
                } else {
                    None
                },
            }
        };
        let message = hint.message(!workspace.is_null(), sheet);
        Self {
            message,
            floor_name,
            number,
            coordinates,
            layer,
            group,
            render,
            visible: unsafe { visible_fields() },
            workspace,
            view,
            sheet,
        }
    }

    fn show(&self, bar: &StatusBar) {
        let mut bounds = tagRECT::default();
        let size = if !self.view.is_null()
            && unsafe { GetClientRect(self.view, &mut bounds) } != 0
            && bounds.right > 0
        {
            status_string(&format!("{} × {}", bounds.right, bounds.bottom))
        } else {
            [0; 64]
        };
        let mut page = utf16::<80>("Page");
        if self.sheet {
            // SAFETY: LB_GETCURSEL sends no pointer data and ownership
            // of the tab is checked again before using its reply.
            let selected =
                unsafe { SendMessageW(GetDlgItem(self.workspace, 10), 392, 0, 0) } as i32;
            if !bar.active()
                || workspace_active() != self.workspace
                || workspace_find(SHEETS) != self.workspace
            {
                return;
            }
            if selected >= 0 {
                page = status_string(&format!("Page {selected}"));
            }
        } else {
            page = status_string(&format!("Floor {}", self.number));
        }
        let values: [&[u16]; 6] = [
            &page,
            &self.layer,
            if self.group {
                wide_str!("Group: 0")
            } else {
                wide_str!("")
            },
            &self.coordinates,
            &size,
            &self.render,
        ];
        let mut parts = Vec::with_capacity(7);
        parts.push(Part {
            label: &self.message,
            tip: &self.message,
            width: 0,
        });
        for (i, field) in FIELDS.iter().enumerate() {
            if self.visible[i] && values[i].first().is_some_and(|&u| u != 0) {
                let tip = if i == 0 && !self.sheet {
                    &self.floor_name
                } else {
                    field.label
                };
                parts.push(Part {
                    label: values[i],
                    tip,
                    width: field.width,
                });
            }
        }
        bar.display(&parts);
    }
}

/// # Safety
/// Run on the editor thread with the current control and drawing live.
/// No drawing or selection borrow may span a control notification.
pub unsafe fn refresh_status() {
    let Some(bar) = BAR.with_borrow(Clone::clone) else {
        return;
    };
    if bar.updating.get() {
        bar.pending.set(true);
        return;
    }
    let _updating = TemporaryCell::new(&bar.updating, true);
    // Coalesce callbacks. A subclass requesting another refresh on
    // every write cannot recursively spin the UI thread.
    for _ in 0..2 {
        if !bar.active()
            || plan().is_null()
            || !(SELECT_TOOL..END_TOOLS).contains(&app().tool.get())
        {
            return;
        }
        bar.pending.set(false);
        let text = unsafe { StatusText::read() };
        text.show(&bar);
        if !bar.pending.get() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_layout_keeps_the_message_and_collapses_short_windows() {
        let message = Part {
            label: wide_str!("Message"),
            tip: wide_str!(""),
            width: 0,
        };
        let field = |width| Part {
            label: wide_str!("A"),
            tip: wide_str!("Field"),
            width,
        };
        let parts = [message, field(100), field(200)];
        assert_eq!(part_positions(&parts[..1], 500, |w| w), [-1]);
        assert_eq!(part_positions(&parts, 500, |w| w), [200, 300, -1]);
        assert_eq!(part_positions(&parts, 220, |w| w), [160, 180, -1]);
        assert_eq!(part_positions(&parts, 100, |w| 2 * w), [100, 100, -1]);
    }

    #[test]
    fn external_writes_invalidate_cached_status_parts() {
        let bar = StatusBar::default();
        bar.labels.borrow_mut()[1] = Some(vec![65]);
        bar.labels.borrow_mut()[0] = Some(vec![66]);
        bar.writing.set(Some((SET_TEXT, 1, 123)));
        bar.changed(SET_TEXT, 1, 123);
        assert!(bar.labels.borrow()[1].is_some());
        bar.changed(SET_TEXT, 1, 126);
        assert!(bar.labels.borrow()[1].is_none());
        assert!(bar.labels.borrow()[0].is_some());
        bar.changed(12, 0, 0);
        assert!(bar.labels.borrow()[0].is_none());
        bar.positions.replace(vec![-1]);
        bar.changed(SET_PARTS, 2, 0);
        assert!(bar.positions.borrow().is_empty());
    }
}
