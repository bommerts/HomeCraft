//! The Windows desktop shell: the C entry points shared with the host and
//! the editor library, the main and canvas window procedures, and the
//! keyboard router.
//!
//! Three rules keep this file sound:
//!
//! * Only the registered editor thread reaches the editor. Every entry point
//!   checks that first and does nothing on any other thread.
//! * Almost every Win32 call and editor command can dispatch messages, so it
//!   can reenter this file, replace the drawing or close the desktop. Nothing
//!   borrowed from the editor survives such a call. Fields are read by copy
//!   through `state::Editor`, and liveness is checked again before the next
//!   step.
//! * A window message is decoded once into a typed value. A record lent by
//!   Windows is read or written one field at a time through a raw place,
//!   never through a Rust reference to the whole record.
#![deny(unsafe_op_in_unsafe_fn)]

use homecraft::*;
use state::{editor, Editor, Handle, Hwnd, SavedPlacement};
use std::cell::Cell;
use std::ptr::NonNull;

// Native callers rely on the exported editor state's field offsets.
// SAFETY: App contains only fields for which zero is a valid initial value.
#[export_name = "app"]
static mut DESKTOP: App = unsafe { zeroed() };

#[derive(Copy, Clone, PartialEq)]
enum Phase {
    New,
    Starting,
    Running,
    Closing,
    Disposing,
    Closed,
}

thread_local! {
    static DESKTOP_PHASE: Cell<Phase> = const { Cell::new(Phase::New) };
}

/// Window messages are handled while the desktop runs and while a close is
/// in progress. The phase is thread local, so it only ever leaves `New` on
/// the thread that started the desktop.
fn desktop_available() -> bool {
    on_editor_thread() && matches!(DESKTOP_PHASE.get(), Phase::Running | Phase::Closing)
}

/// Canvas and main window work waits while painting, a preview or a headset
/// driver depends on the current resources.
fn messages_ready() -> bool {
    desktop_available() && !editor_busy()
}

/// Commands, queued requests and routed keys also wait for a close prompt.
fn input_ready() -> bool {
    on_editor_thread() && !editor_busy() && DESKTOP_PHASE.get() == Phase::Running
}

// Window messages.
const WM_CREATE: u32 = 1;
const WM_DESTROY: u32 = 2;
const WM_SIZE: u32 = 5;
const WM_SETFOCUS: u32 = 7;
const WM_KILLFOCUS: u32 = 8;
const WM_PAINT: u32 = 15;
const WM_CLOSE: u32 = 16;
const WM_ERASEBKGND: u32 = 20;
const WM_ACTIVATEAPP: u32 = 28;
const WM_CANCELMODE: u32 = 31;
const WM_SETCURSOR: u32 = 32;
const WM_GETMINMAXINFO: u32 = 36;
const WM_DRAWITEM: u32 = 43;
const WM_SETFONT: u32 = 48;
const WM_GETFONT: u32 = 49;
const WM_COPYDATA: u32 = 74;
const WM_NOTIFY: u32 = 78;
const WM_INPUT: u32 = 255;
const WM_KEYDOWN: u32 = 256;
const WM_KEYUP: u32 = 257;
const WM_CHAR: u32 = 258;
const WM_SYSKEYDOWN: u32 = 260;
const WM_SYSKEYUP: u32 = 261;
const WM_INITDIALOG: u32 = 272;
const WM_COMMAND: u32 = 273;
const WM_TIMER: u32 = 275;
const WM_INITMENUPOPUP: u32 = 279;
const WM_MENUSELECT: u32 = 287;
const WM_CTLCOLOREDIT: u32 = 307;
const WM_MOUSEMOVE: u32 = 512;
const WM_LBUTTONDOWN: u32 = 513;
const WM_LBUTTONUP: u32 = 514;
const WM_LBUTTONDBLCLK: u32 = 515;
const WM_RBUTTONDOWN: u32 = 516;
const WM_RBUTTONUP: u32 = 517;
const WM_MBUTTONDOWN: u32 = 519;
const WM_MBUTTONUP: u32 = 520;
const WM_MOUSEWHEEL: u32 = 522;
const WM_ENTERMENULOOP: u32 = 529;
const WM_EXITMENULOOP: u32 = 530;
const WM_CAPTURECHANGED: u32 = 533;
const WM_DROPFILES: u32 = 563;
const WM_MOUSELEAVE: u32 = 675;
const WM_DPICHANGED: u32 = 736;
/// WM_APP + 52: a workspace editor asks to be closed after its own message.
const WORKSPACE_CLOSE: u32 = 32820;
/// WM_APP + 80: the toolbars changed height, so the desktop must rearrange.
const BAR_REARRANGE: u32 = 32848;

// Toolbar and tab control messages and notifications.
const TB_HIDEBUTTON: u32 = 1024 + 4;
const TB_BUTTONSTRUCTSIZE: u32 = 1024 + 30;
const TB_SETBUTTONSIZE: u32 = 1024 + 31;
const TB_SETMAXTEXTROWS: u32 = 1024 + 60;
const TB_ADDBUTTONSW: u32 = 1024 + 68;
const TB_GETMAXSIZE: u32 = 1024 + 83;
const TCM_GETCURSEL: u32 = 4864 + 11;
const TCN_SELCHANGE: u32 = -551i32 as u32;

// Virtual keys.
const VK_BACK: i32 = 8;
const VK_TAB: i32 = 9;
const VK_RETURN: i32 = 13;
const VK_SHIFT: i32 = 16;
const VK_CONTROL: i32 = 17;
const VK_MENU: i32 = 18;
const VK_ESCAPE: i32 = 27;
const VK_SPACE: i32 = 32;
const VK_DELETE: i32 = 46;
const VK_PROCESSKEY: i32 = 229;
const KEY_A: i32 = 65;
const KEY_C: i32 = 67;
const KEY_M: i32 = 77;
const KEY_R: i32 = 82;
const KEY_S: i32 = 83;
const KEY_W: i32 = 87;

// Timers owned by the main window.
const TIMER_RECOVERY: u64 = 1;
const TIMER_NAVIGATION: u64 = 2;
const TIMER_WALKTHROUGH: u64 = 3;
const TIMER_RECORDING: u64 = 4;
const TIMER_HEADSET: u64 = 5;
const TIMER_SUN: u64 = 6;
const TIMER_PREVIEW: u64 = 7;
const TIMER_PREFERENCES: u64 = 8;
const TIMER_WALKER: u64 = 10;
const TIMER_UPDATES: u64 = 11;
const TIMER_SEQUENCE: u64 = 12;

/// The zoom range shared by the plan view and its history.
const MIN_ZOOM: f64 = 0.002;
const MAX_ZOOM: f64 = 80.0;

mod state {
    //! The only code in this file that touches the shared editor record.
    //!
    //! `Editor` hands out copies of plain values and handles. Pointers into
    //! the drawing, preferences and catalog stay inside this module. Each
    //! one is read, used and forgotten within a single method, so nothing
    //! here can dangle after a nested message replaces the tree.
    //!
    //! Window and GDI handles are opaque tokens that Windows validates on
    //! every use, so storing or returning one is safe.
    use homecraft::*;
    use std::cell::Cell;
    use std::ffi::CStr;

    pub(super) type Hwnd = *mut c_void;
    pub(super) type Handle = *mut c_void;

    /// The main window position kept in the preferences between runs.
    #[derive(Copy, Clone, Debug, PartialEq)]
    pub(super) struct SavedPlacement {
        pub(super) x: i32,
        pub(super) y: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) dpi: i32,
        pub(super) maximized: bool,
    }

    /// The editor record, reachable only from the thread that owns it.
    #[cfg(not(test))]
    #[derive(Copy, Clone)]
    pub(super) struct Editor(&'static App);

    /// The editor record in library tests, backed by each test thread's `App`.
    #[cfg(test)]
    #[derive(Copy, Clone)]
    pub(super) struct Editor;

    /// The editor, or nothing on any thread but the registered one.
    pub(super) fn editor() -> Option<Editor> {
        if !on_editor_thread() {
            return None;
        }
        #[cfg(not(test))]
        {
            // SAFETY: this is the registered editor thread. Every field is a
            // Cell that the methods below read or replace by value, so no
            // borrow of the drawing, a buffer or the selection outlives a call.
            Some(Editor(unsafe { native_editor() }))
        }
        #[cfg(test)]
        {
            Some(Editor)
        }
    }

    /// Restores one copied editor field when dropped, including on unwind.
    pub(super) struct FieldGuard<T: Copy> {
        editor: Editor,
        previous: T,
        restore: fn(Editor, T),
    }

    impl<T: Copy> FieldGuard<T> {
        fn replace(editor: Editor, previous: T, next: T, set: fn(Editor, T)) -> Self {
            set(editor, next);
            Self {
                editor,
                previous,
                restore: set,
            }
        }
    }

    impl<T: Copy> Drop for FieldGuard<T> {
        fn drop(&mut self) {
            (self.restore)(self.editor, self.previous);
        }
    }

    fn name(text: &CStr) -> *mut i8 {
        text.as_ptr().cast_mut()
    }

    impl Editor {
        #[inline]
        fn with<R>(self, read: impl FnOnce(&App) -> R) -> R {
            #[cfg(not(test))]
            {
                read(self.0)
            }
            #[cfg(test)]
            {
                read(&crate::app())
            }
        }
    }

    macro_rules! read_by_copy {
        ($($field:ident: $ty:ty,)*) => {
            impl Editor {
                $(pub(super) fn $field(self) -> $ty {
                    self.with(|app| app.$field.get())
                })*
            }
        };
    }

    read_by_copy! {
        main: Hwnd,
        canvas: Hwnd,
        gl: Hwnd,
        tab: Hwnd,
        view_list: Hwnd,
        status: Hwnd,
        camera_bar: Hwnd,
        camera_title: Hwnd,
        render_bar: Hwnd,
        instance: Handle,
        font: Handle,
        tiled: bool,
        sync: bool,
        chorded: bool,
        chain: bool,
        model_hover: bool,
        corner_hover: bool,
        view: i32,
        tiled_view: i32,
        tool: i32,
        variant: i32,
        drag: i32,
        edit_mode: i32,
        level: i32,
        mouse_nav: i32,
        click_nav: i32,
        zoom_count: i32,
        width: i32,
        height: i32,
        zoom: f64,
    }

    macro_rules! store {
        ($($setter:ident => $field:ident: $ty:ty,)*) => {
            impl Editor {
                $(pub(super) fn $setter(self, value: $ty) {
                    self.with(|app| app.$field.set(value));
                })*
            }
        };
    }

    store! {
        set_main => main: Hwnd,
        set_canvas => canvas: Hwnd,
        set_gl => gl: Hwnd,
        set_tab => tab: Hwnd,
        set_view_list => view_list: Hwnd,
        set_status => status: Hwnd,
        set_camera_bar => camera_bar: Hwnd,
        set_camera_title => camera_title: Hwnd,
        set_render_bar => render_bar: Hwnd,
        set_font => font: Handle,
        set_dpi => dpi: i32,
        set_zoom => zoom: f64,
        set_chorded => chorded: bool,
        set_model_hover => model_hover: bool,
        set_corner_hover => corner_hover: bool,
        set_sync => sync: bool,
        set_width => width: i32,
        set_height => height: i32,
        set_view => view: i32,
    }

    impl Editor {
        /// The defaults a new desktop starts from.
        pub(super) fn begin_startup(self, instance: Handle) {
            self.with(|app| {
                app.instance.set(instance);
                app.side.set(true);
                app.grid.set(true);
                app.ghost.set(true);
                app.view.set(PLAN_VIEW);
                app.tool.set(SELECT_TOOL);
                app.zoom.set(1.0);
            });
        }

        pub(super) fn load_library(self) {
            self.with(|app| app.lib.set(embedded_library()));
        }

        /// Forget the roaming folder, then keep `folder` if it fits with
        /// its terminator.
        pub(super) fn store_roaming(self, folder: Option<&[u16]>) {
            self.with(|app| {
                let cells = app.roaming.as_array_of_cells();
                cells[0].set(0);
                let Some(folder) = folder.filter(|folder| folder.len() < cells.len()) else {
                    return;
                };
                for (cell, &unit) in cells.iter().zip(folder) {
                    cell.set(unit);
                }
                cells[folder.len()].set(0);
            });
        }

        pub(super) fn current_path(self) -> DrawingPath {
            self.with(DrawingPath::current)
        }

        pub(super) fn has_selection(self) -> bool {
            self.with(|app| !app.sel.get().is_null())
        }

        pub(super) fn has_sketch(self) -> bool {
            self.with(|app| !app.sketch.get().is_null())
        }

        /// True once a length is being typed for the active tool.
        pub(super) fn typing(self) -> bool {
            self.with(|app| app.typed.get()[0] != 0)
        }

        pub(super) fn push_typed(self, ch: i8) -> bool {
            self.with(|app| app.push_typed(ch))
        }

        pub(super) fn pop_typed(self) {
            self.with(|app| app.pop_typed());
        }

        pub(super) fn paste_placed(self) -> bool {
            self.with(|app| app.paste.get().placed)
        }

        /// The pointer left the canvas, so the pasted outline has no place.
        pub(super) fn clear_paste_placement(self) {
            self.with(|app| {
                app.snap_active.set(false);
                app.paste.update(|mut outline| {
                    outline.placed = false;
                    outline
                });
            });
        }

        /// Hold `sync` so control notifications raised by a refresh are not
        /// mistaken for commands. Dropping the guard restores the old value.
        pub(super) fn hold_sync(self) -> FieldGuard<bool> {
            FieldGuard::replace(self, self.sync(), true, Self::set_sync)
        }

        /// Lend the painted window's size to the renderer for one paint.
        pub(super) fn paint_extent(self, width: i32, height: i32) -> [FieldGuard<i32>; 2] {
            [
                FieldGuard::replace(self, self.width(), width, Self::set_width),
                FieldGuard::replace(self, self.height(), height, Self::set_height),
            ]
        }

        /// Show `view` as the active one for the duration of one paint.
        pub(super) fn paint_view(self, view: i32) -> FieldGuard<i32> {
            FieldGuard::replace(self, self.view(), view, Self::set_view)
        }

        /// Rescale the plan zoom and its history after a DPI change, so the
        /// drawing keeps its physical size.
        pub(super) fn scale_zooms(self, ratio: f64) {
            self.with(|app| {
                app.zoom.set(super::rescaled_zoom(app.zoom.get(), ratio));
                for entry in app.zoom_entries() {
                    let mut zoom = entry.get();
                    zoom.scale = super::rescaled_zoom(zoom.scale, ratio);
                    entry.set(zoom);
                }
            });
        }

        /// A boolean preference, or `fallback` when it is absent.
        pub(super) fn pref_option(self, key: &CStr, fallback: bool) -> bool {
            self.with(|app| {
                // SAFETY: prefs is null or the editor's live preference tree,
                // the key is terminated and the result is a copied value.
                unsafe { option(app.prefs.get(), name(key), fallback) }
            })
        }

        pub(super) fn pref_is(self, key: &CStr, value: &CStr) -> bool {
            self.with(|app| {
                // SAFETY: as for pref_option. The comparison copies nothing out.
                unsafe { is(app.prefs.get(), name(key), name(value)) }
            })
        }

        /// Compare one text field of the active camera.
        pub(super) fn lens_is(self, key: &CStr, value: &CStr) -> bool {
            self.with(|app| {
                // SAFETY: lens is null or the live camera owned by the editor,
                // and both texts are terminated. Nothing is kept from the read.
                unsafe { is(app.lens.get(), name(key), name(value)) }
            })
        }

        /// Record the main window position in the preferences.
        pub(super) fn store_placement(self, placement: SavedPlacement) {
            self.with(|app| {
                // SAFETY: prefs is null or the live preference tree. `put`
                // takes ownership of the new node and accepts a null parent,
                // and `place` is used only until the last write below, with no
                // call in between that could replace the preferences.
                unsafe {
                    let place = put(app.prefs.get(), name(c"mainWindow"), node(OBJECT));
                    setnum(place, name(c"x"), placement.x as f64);
                    setnum(place, name(c"y"), placement.y as f64);
                    setnum(place, name(c"width"), placement.width as f64);
                    setnum(place, name(c"height"), placement.height as f64);
                    setnum(place, name(c"dpi"), placement.dpi as f64);
                    setbool(place, name(c"maximized"), placement.maximized);
                }
            });
        }

        /// True for a command that names an object in the loaded catalog.
        pub(super) fn is_library_command(self, command: i32) -> bool {
            // SAFETY: the catalog is live on this thread and only counted.
            unsafe { is_library_command(command) }
        }

        /// Choose a catalog object for placement. False if there is none
        /// at `index`.
        pub(super) fn choose_library_item(self, index: i32) -> bool {
            self.with(|app| {
                // SAFETY: the catalog belongs to the editor until disposal and
                // `at` checks the index. The item stays owned by the catalog.
                let item = unsafe { at(get(app.lib.get().data, name(c"items")), index) };
                if item.is_null() {
                    return false;
                }
                app.item.set(item);
                true
            })
        }

        fn style_at(self, index: i32) -> *mut Json {
            self.with(|app| {
                // SAFETY: as for choose_library_item.
                unsafe { at(get(app.lib.get().data, name(c"styles")), index) }
            })
        }

        /// The tool that places a catalog style: a door, a window or a
        /// plain opening.
        pub(super) fn style_tool(self, index: i32) -> i32 {
            let style = self.style_at(index);
            // SAFETY: the style is null or a live catalog row, read here
            // before any other call can run.
            let kind_is = |kind: &CStr| unsafe { is(style, name(c"kind"), name(kind)) };
            if kind_is(c"door") {
                DOOR
            } else if kind_is(c"window") {
                WINDOW_TOOL
            } else {
                OPENING
            }
        }

        /// Make the catalog style at `index` the one the opening tools use.
        pub(super) fn choose_style(self, index: i32) {
            let style = self.style_at(index);
            self.with(|app| app.style.set(style));
        }

        /// The index of the level that holds the site.
        pub(super) fn site_level(self) -> Option<i32> {
            // SAFETY: the drawing is live on this thread. Every node read
            // here is dropped before the function returns an index.
            unsafe {
                let drawing = plan();
                let levels = get(drawing, name(c"levels"));
                let site = site_floor(drawing);
                (0..count(levels)).find(|&index| at(levels, index) == site)
            }
        }

        /// Step the undo history. True when the drawing changed.
        pub(super) fn step_history(self, delta: i32) -> bool {
            self.with(|app| {
                // SAFETY: the document lives in the editor record for the whole
                // process and is only touched on this thread. No reference into
                // it exists here while the history replaces the drawing.
                unsafe { travel(app.doc.as_ptr(), delta) }
            })
        }

        pub(super) fn release_document(self) {
            self.with(|app| {
                // SAFETY: as for step_history. Disposal is the last user.
                unsafe { release_doc(app.doc.as_ptr()) };
            });
        }

        /// Free a tree the editor owns. The field is emptied first, so a
        /// nested read during the release sees no tree at all.
        fn release(root: &Cell<*mut Json>) {
            let tree = root.take();
            // SAFETY: the field held the only owning pointer to this root
            // and no longer refers to it. Null is accepted.
            unsafe { drop(tree) };
        }

        pub(super) fn free_preferences(self) {
            self.with(|app| Self::release(&app.prefs));
        }

        pub(super) fn free_templates(self) {
            self.with(|app| Self::release(&app.templates));
        }

        pub(super) fn free_catalog(self) {
            self.with(|app| Self::release(&app.catalog));
        }

        pub(super) fn free_preview_member(self) {
            self.with(|app| Self::release(&app.preview_member));
        }

        pub(super) fn free_cad_points(self) {
            self.with(|app| Self::release(&app.cad_points));
        }

        pub(super) fn free_library(self) {
            self.with(|app| {
                let library = app.lib.take();
                // SAFETY: the editor owned the catalog tree and the emptied
                // field no longer refers to it. Null is accepted.
                unsafe { drop(library.data) };
            });
        }

        /// Take the interface font out of the editor for deletion.
        pub(super) fn take_font(self) -> Handle {
            self.with(|app| app.font.take())
        }
    }
}

// Narrow Win32 calls. Each wrapper passes only handles, which Windows
// validates, plain values, and pointers to locals it owns, so it is sound
// for any argument. Most of them dispatch messages before they return.

fn show_window(window: Hwnd, visible: bool) {
    // SAFETY: a handle and a plain show command (SW_SHOW or SW_HIDE).
    unsafe { ShowWindow(window, if visible { 5 } else { 0 }) };
}

fn move_window(window: Hwnd, frame: Frame) {
    // SAFETY: a handle and plain coordinates, with a repaint requested.
    unsafe { MoveWindow(window, frame.x, frame.y, frame.width, frame.height, 1) };
}

fn client_rect(window: Hwnd) -> Option<tagRECT> {
    let mut rect = tagRECT::default();
    // SAFETY: the output is a local record that outlives the call.
    (unsafe { GetClientRect(window, &raw mut rect) } != 0).then_some(rect)
}

/// The work area of the monitor nearest to a window.
fn work_area(window: Hwnd) -> Option<tagRECT> {
    let mut info = tagMONITORINFO {
        cbSize: size_of::<tagMONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: handles only, and a correctly sized local record for output.
    // MONITOR_DEFAULTTONEAREST always names some monitor.
    let found = unsafe { GetMonitorInfoW(MonitorFromWindow(window, 2), &raw mut info) };
    (found != 0).then_some(info.rcWork)
}

fn set_focus(window: Hwnd) {
    // SAFETY: a handle only. Windows ignores a window it cannot focus.
    unsafe { SetFocus(window) };
}

fn focused_window() -> Hwnd {
    // SAFETY: reads this thread's focus window and takes no arguments.
    unsafe { GetFocus() }
}

fn captured_window() -> Hwnd {
    // SAFETY: reads this thread's capture window and takes no arguments.
    unsafe { GetCapture() }
}

fn stop_timer(window: Hwnd, id: u64) {
    // SAFETY: a handle and a timer number. A missing timer is ignored.
    unsafe { KillTimer(window, id) };
}

/// Set a window's text. The text must hold a terminator, so Windows never
/// reads past the slice.
fn set_window_text(window: Hwnd, text: &[u16]) {
    if !text.contains(&0) {
        return;
    }
    // SAFETY: the slice is readable up to the terminator found above and
    // the control copies it before the call returns.
    unsafe { SetWindowTextW(window, text.as_ptr().cast_mut()) };
}

fn window_font(window: Hwnd) -> Handle {
    // SAFETY: WM_GETFONT carries no pointer and every window accepts it.
    (unsafe { SendMessageW(window, WM_GETFONT, 0, 0) }) as Handle
}

fn set_window_font(window: Hwnd, font: Handle) {
    // SAFETY: WM_SETFONT carries a font handle that the control validates
    // when it draws, and no pointer.
    unsafe { SendMessageW(window, WM_SETFONT, font as u64, 0) };
}

/// The low and high words of a message parameter.
fn low_word(value: u64) -> u16 {
    (value & 65535) as u16
}

fn high_word(value: u64) -> u16 {
    ((value >> 16) & 65535) as u16
}

/// Pack two 16 bit values the way MAKELONG does for an LPARAM.
fn make_long(low: i32, high: i32) -> i64 {
    ((low as u16 as u32) | ((high as u16 as u32) << 16)) as i64
}

/// A window position and size in its parent's client pixels.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Frame {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Frame {
    fn of(rect: tagRECT) -> Self {
        Self {
            x: rect.left,
            y: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        }
    }
}

/// The lifetime of one window procedure call. Records Windows lends with a
/// message are valid for as long as this value is borrowed.
struct Delivery;

/// A record Windows lends with a message. It may be larger than `T`
/// suggests, so it is never turned into a reference. Guaranteed fields are
/// copied in or out through raw places instead.
struct Lent<'m, T> {
    record: NonNull<T>,
    delivery: std::marker::PhantomData<&'m Delivery>,
}

impl<T> Clone for Lent<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Lent<'_, T> {}

impl<'m, T> Lent<'m, T> {
    /// # Safety
    /// `lp` is null or the address of a `T` that Windows keeps readable
    /// and, where the message says so, writable for as long as `delivery`
    /// is borrowed.
    unsafe fn new(_delivery: &'m Delivery, lp: i64) -> Option<Self> {
        NonNull::new(lp as *mut T).map(|record| Self {
            record,
            delivery: std::marker::PhantomData,
        })
    }

    /// The address, for a library handler that takes the native record.
    fn as_ptr(self) -> *mut T {
        self.record.as_ptr()
    }
}

impl Lent<'_, tagNMHDR> {
    fn sender(self) -> Hwnd {
        // SAFETY: every notification starts with a readable NMHDR while it
        // is being delivered. Only this field is read, by value.
        unsafe { (&raw const (*self.as_ptr()).hwndFrom).read_unaligned() }
    }

    fn code(self) -> u32 {
        // SAFETY: as for sender.
        unsafe { (&raw const (*self.as_ptr()).code).read_unaligned() }
    }
}

impl Lent<'_, tagDRAWITEMSTRUCT> {
    fn control(self) -> Hwnd {
        // SAFETY: WM_DRAWITEM lends a complete record for the delivery.
        // Only this field is read, by value.
        unsafe { (&raw const (*self.as_ptr()).hwndItem).read_unaligned() }
    }
}

impl Lent<'_, tagMINMAXINFO> {
    fn set_minimum_track_size(self, size: tagPOINT) {
        // SAFETY: WM_GETMINMAXINFO lends a writable record for the
        // delivery. Only this field is replaced, by value.
        unsafe { (&raw mut (*self.as_ptr()).ptMinTrackSize).write_unaligned(size) };
    }
}

impl Lent<'_, tagRECT> {
    fn read(self) -> tagRECT {
        // SAFETY: WM_DPICHANGED lends a complete RECT for the delivery,
        // and it is copied out without forming a reference.
        unsafe { self.as_ptr().read_unaligned() }
    }
}

/// One slot of a toolbar: a labelled command or a gap.
#[derive(Copy, Clone)]
enum BarEntry {
    Command { id: i32, label: &'static [u16] },
    Gap,
}

const fn bar_command(id: i32, label: &'static [u16]) -> BarEntry {
    BarEntry::Command { id, label }
}

static RENDER_BUTTONS: [BarEntry; 17] = [
    bar_command(SHADED, wide_str!("Standard")),
    bar_command(LINE_MODE, wide_str!("Vector")),
    bar_command(R_PBR, wide_str!("Physically Based")),
    bar_command(CLAY, wide_str!("Clay")),
    bar_command(R_GLASS, wide_str!("Glass")),
    bar_command(R_TECH, wide_str!("Technical")),
    bar_command(R_WATER, wide_str!("Watercolor")),
    bar_command(R_HAND, wide_str!("Hand Drawn")),
    bar_command(R_DUO, wide_str!("Duotone")),
    BarEntry::Gap,
    bar_command(SUN_ON, wide_str!("Sun")),
    bar_command(R_AO, wide_str!("Occlusion")),
    bar_command(R_BLOOM, wide_str!("Bloom")),
    bar_command(R_OPTIONS, wide_str!("Options")),
    bar_command(SUN_DATE, wide_str!("Sun Time")),
    bar_command(SUN_STUDY, wide_str!("Sun Study")),
    bar_command(R_EXPORT, wide_str!("Picture")),
];

static CAMERA_BUTTONS: [BarEntry; 19] = [
    bar_command(CAM_EDIT, wide_str!("Edit")),
    bar_command(CAM_SAVE, wide_str!("Save")),
    bar_command(CAM_RESET, wide_str!("Reset Saved")),
    bar_command(RESET_HOUSE, wide_str!("Reset to House")),
    bar_command(ORBIT_ABOVE_GROUND, wide_str!("Above Ground")),
    bar_command(FIT, wide_str!("Fit")),
    bar_command(CAM_ISO_PREV, wide_str!("Previous Corner")),
    bar_command(CAM_ISO_NEXT, wide_str!("Next Corner")),
    bar_command(CAM_LOWER, wide_str!("Lower Floors")),
    BarEntry::Gap,
    bar_command(NAV_ORBIT, wide_str!("Orbit")),
    bar_command(NAV_PAN, wide_str!("Pan")),
    bar_command(NAV_DOLLY, wide_str!("Dolly")),
    bar_command(NAV_TILT, wide_str!("Tilt")),
    bar_command(NAV_CENTER, wide_str!("Center")),
    bar_command(NAV_FOCUS, wide_str!("Focus")),
    BarEntry::Gap,
    bar_command(NAV_HIDE, wide_str!("Hide Walls")),
    bar_command(NAV_SPIN, wide_str!("Spin")),
];

/// The native button for one slot. A gap is a separator `gap` pixels wide.
/// A command shows its text and no image. None if a label has no
/// terminator, because the toolbar reads the text up to one.
fn bar_button(entry: BarEntry, gap: i32) -> Option<_TBBUTTON> {
    let mut button = _TBBUTTON::default();
    match entry {
        BarEntry::Gap => {
            // BTNS_SEP
            button.fsStyle = 1;
            button.iBitmap = gap;
        }
        BarEntry::Command { id, label } => {
            if label.last() != Some(&0) {
                return None;
            }
            button.idCommand = id;
            // TBSTATE_ENABLED
            button.fsState = 4;
            // I_IMAGENONE
            button.iBitmap = -2;
            // BTNS_AUTOSIZE | BTNS_SHOWTEXT
            button.fsStyle = 16 | 64;
            button.iString = label.as_ptr() as i64;
        }
    }
    Some(button)
}

/// Create a visible child control of the main window with the shared font.
/// The class name must hold a terminator.
fn child(ed: Editor, class: &'static [u16], style: u32, id: i32) -> Hwnd {
    if class.last() != Some(&0) {
        return null_mut();
    }
    // WS_CHILD | WS_VISIBLE
    let style = 1073741824 | 268435456 | style;
    // SAFETY: the class and the empty title are static terminated text, the
    // parent and instance are this desktop's handles, a child's menu
    // argument is its control number, and no creation data is passed.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr().cast_mut(),
            wide_ptr!(""),
            style,
            0,
            0,
            0,
            0,
            ed.main(),
            id as i64 as Handle,
            ed.instance(),
            null_mut(),
        )
    };
    set_window_font(window, ed.font());
    window
}

/// Create a flat text toolbar. Callers store the handle in the editor and
/// send it only toolbar messages.
fn toolbar(ed: Editor, id: i32, entries: &[BarEntry]) -> Hwnd {
    // CCS_NODIVIDER | CCS_NORESIZE | CCS_NOPARENTALIGN | TBSTYLE_TOOLTIPS
    // | TBSTYLE_FLAT
    let bar = child(
        ed,
        wide_str!("ToolbarWindow32"),
        64 | 4 | 8 | 256 | 2048,
        id,
    );
    // SAFETY: `bar` is null or the toolbar just created, and neither
    // message carries a pointer.
    unsafe {
        SendMessageW(bar, TB_BUTTONSTRUCTSIZE, size_of::<_TBBUTTON>() as u64, 0);
    }
    set_bar_button_size(bar, ui_px(30));
    for &entry in entries {
        let Some(mut button) = bar_button(entry, ui_px(7)) else {
            continue;
        };
        // SAFETY: `bar` is the new toolbar. It copies the one button lent
        // here, and its label is static terminated text.
        unsafe { SendMessageW(bar, TB_ADDBUTTONSW, 1, &raw mut button as i64) };
    }
    // SAFETY: `bar` is the new toolbar and the message carries no pointer.
    unsafe { SendMessageW(bar, TB_SETMAXTEXTROWS, 1, 0) };
    bar
}

/// Give every button of a toolbar the same square size.
fn set_bar_button_size(bar: Hwnd, side: i32) {
    // SAFETY: callers pass null or a toolbar created by `toolbar`. The size
    // is packed into the parameter and no pointer is passed.
    unsafe { SendMessageW(bar, TB_SETBUTTONSIZE, 0, make_long(side, side)) };
}

/// Hide or show one button of a toolbar.
fn hide_bar_button(bar: Hwnd, command: i32, hidden: bool) {
    // SAFETY: callers pass null or a toolbar created by `toolbar`. The
    // message carries a command number and a flag, no pointer.
    unsafe { SendMessageW(bar, TB_HIDEBUTTON, command as u64, hidden as i64) };
}

/// The total size of a toolbar's visible buttons.
fn bar_size(bar: Hwnd) -> tagSIZE {
    let mut size = tagSIZE::default();
    // SAFETY: callers pass null or a toolbar created by `toolbar`, which
    // writes one SIZE into the local lent for the call.
    unsafe { SendMessageW(bar, TB_GETMAXSIZE, 0, &raw mut size as i64) };
    size
}

fn desktop_font() -> Handle {
    // SAFETY: plain metrics and a static terminated face name. The height
    // is 14 units at the current DPI, with ClearType quality.
    unsafe {
        CreateFontW(
            -ui_px(14),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide_ptr!("Segoe UI"),
        )
    }
}

/// Show a message in the status bar until the next status refresh.
fn status_text(ed: Editor, text: &'static [u16]) {
    set_window_text(ed.status(), text);
}

fn auto_save_failed(ed: Editor) {
    status_text(
        ed,
        wide_str!("Auto Save could not finish. Save a copy of the plan."),
    );
}

/// Show an informational message box owned by the main window.
fn show_notice(text: &'static [u16]) {
    if text.last() != Some(&0) {
        return;
    }
    // SAFETY: the text is static and terminated, as checked above.
    unsafe { notice(text.as_ptr().cast_mut()) };
}

// The editor entry points this file calls from more than one place. Each
// runs only on the editor thread and may pump messages, so callers hold
// nothing from the editor across it.

fn show_status() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: the editor thread is running and no drawing or selection
    // borrow exists here, so a control notification may reenter freely.
    unsafe { refresh_status() };
}

fn redraw_views() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: on the editor thread this only invalidates the live views.
    unsafe { redraw() };
}

fn rebuild() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: the editor thread owns the drawing and its room graph, and
    // nothing here refers into either while they are rebuilt.
    unsafe { refresh_editor() };
}

fn publish(ok: bool) {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: the editor thread owns the drawing being committed and no
    // reference into it is held here.
    unsafe { publish_edit(ok) };
}

fn open_view(view: i32) {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: a view switch on the editor thread. It may pump messages and
    // nothing borrowed from the editor is held across it.
    unsafe { show_desktop_view(view) };
}

fn select_tool(command: i32) {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: a tool change on the editor thread, with no editor borrow
    // held while it refreshes the controls.
    unsafe { select_desktop_tool(command) };
}

fn switch_floor(index: i32) {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: a floor change on the editor thread. The library checks the
    // index, and no drawing node is held here while it rebuilds.
    unsafe { switch_editor_floor(index) };
}

fn update_pointer_modifiers() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: on the editor thread this rereads the modifier keys for the
    // gesture in progress. No editor borrow is held across it.
    unsafe { pointer_modifiers() };
}

fn stop_walker() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: releasing the walk pointer on the editor thread, with no
    // editor borrow held while capture and the cursor are restored.
    unsafe { walker_stop() };
}

/// # Safety
/// `message` is a readable terminated string for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn notice(message: *mut u16) {
    if spec_result(false) {
        return;
    }
    let Some(ed) = editor() else {
        return;
    };
    // SAFETY: the caller lends terminated text, the title is static and
    // the owner is this desktop's main window or null. MB_ICONINFORMATION.
    unsafe { native_prompt(ed.main(), message, wide_ptr!("HomeCraft"), 64) };
}

/// Pixel sizes of the fixed desktop bands at one DPI.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Metrics {
    tab: i32,
    bar: i32,
    status: i32,
    title_inset: i32,
    title_gap: i32,
    title_limit: i32,
    title_minimum: i32,
}

impl Metrics {
    fn at(dpi: i32) -> Self {
        let px = |units| MulDiv(units, dpi, 96);
        Self {
            tab: px(27),
            bar: px(32),
            status: px(24),
            title_inset: px(6),
            title_gap: px(8),
            title_limit: px(240),
            title_minimum: px(10),
        }
    }
}

/// The band between the docks that holds the view tabs, the camera and
/// rendering bars and the views themselves.
#[derive(Copy, Clone, Debug, PartialEq)]
struct ViewBand {
    x: i32,
    y: i32,
    span: i32,
    bottom: i32,
}

impl ViewBand {
    /// `work` is what the docks leave free, `top` is the bottom edge of the
    /// toolbars and `bottom` the top edge of the edit and status bars.
    fn new(work: tagRECT, top: i32, bottom: i32) -> Self {
        Self {
            x: work.left,
            y: top,
            span: (work.right - work.left).max(1),
            bottom,
        }
    }
}

/// Where the camera title, the camera bar, the rendering bar and the views
/// go within the view band.
#[derive(Copy, Clone)]
struct BarLayout {
    title: Frame,
    title_visible: bool,
    camera: Frame,
    render: Frame,
    viewport: tagRECT,
}

/// The camera title takes what the camera bar leaves free, up to a limit.
/// A hidden bar keeps its frame and gives its height to the views.
fn bar_layout(
    m: Metrics,
    band: ViewBand,
    camera_width: i32,
    camera: bool,
    render: bool,
) -> BarLayout {
    let title_width = (band.span - camera_width - m.title_gap)
        .max(0)
        .min(m.title_limit);
    let top = band.y + m.tab;
    let camera_height = if camera { m.bar } else { 0 };
    let render_height = if render { m.bar } else { 0 };
    BarLayout {
        title: Frame {
            x: band.x + m.title_inset,
            y: top,
            width: (title_width - m.title_gap).max(1),
            height: m.bar,
        },
        title_visible: camera && title_width > m.title_minimum,
        camera: Frame {
            x: band.x + title_width,
            y: top,
            width: band.span - title_width,
            height: m.bar,
        },
        render: Frame {
            x: band.x,
            y: top + camera_height,
            width: band.span,
            height: m.bar,
        },
        viewport: tagRECT {
            left: band.x,
            top: top + camera_height + render_height,
            right: band.x + band.span,
            bottom: band.bottom,
        },
    }
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn arrange_windows() {
    layout_desktop();
}

/// Place every control of the main window. Each step moves or shows
/// windows, and those sends can reenter, so the pass stops as soon as the
/// desktop or its controls are gone.
fn layout_desktop() {
    let Some(ed) = editor() else {
        return;
    };
    let live = || desktop_available() && !ed.status().is_null();
    if !live() {
        return;
    }
    let client = client_rect(ed.main()).unwrap_or_default();
    let (width, height) = (client.right, client.bottom);
    let status_shown = ed.pref_option(c"showStatusBar", true);
    let m = Metrics::at(ui_dpi());
    // SAFETY: the toolbars belong to this live desktop on its own thread,
    // and nothing borrowed from the editor is held while they move.
    let top = unsafe { tools_arrange(width) };
    if !live() {
        return;
    }
    let mut bottom = if status_shown { m.status } else { 0 };
    // SAFETY: as for the toolbars, for the edit bar above the status bar.
    bottom += unsafe { edit_arrange(width, height - bottom) };
    if !live() {
        return;
    }
    let free = tagRECT {
        left: 0,
        top,
        right: width,
        bottom: height - bottom,
    };
    // SAFETY: as for the toolbars, for the docked panels.
    let work = unsafe { dock_arrange(free) };
    if !live() {
        return;
    }
    let band = ViewBand::new(work, top, height - bottom);
    let in_model = ed.tiled() || ed.view() != PLAN_VIEW;
    let camera_shown = in_model && ed.pref_option(c"cameraBar", true);
    let render_shown = in_model && ed.pref_option(c"renderingBar", false);
    show_window(ed.status(), status_shown);
    // SAFETY: as for the toolbars, for the view tabs.
    unsafe { view_tabs_arrange(band.x, top, band.span) };
    if !live() {
        return;
    }
    let isometric = ed.lens_is(c"view", c"isometric");
    let overview = matches!(ed.view(), ORBIT_VIEW | ISO_VIEW | FLOOR_VIEW | FRAME_VIEW);
    hide_bar_button(ed.camera_bar(), RESET_HOUSE, !overview);
    hide_bar_button(ed.camera_bar(), ORBIT_ABOVE_GROUND, !overview);
    hide_bar_button(ed.camera_bar(), CAM_ISO_PREV, !isometric);
    hide_bar_button(ed.camera_bar(), CAM_ISO_NEXT, !isometric);
    hide_bar_button(
        ed.camera_bar(),
        CAM_LOWER,
        !ed.lens_is(c"view", c"floor-overview"),
    );
    let camera_width = bar_size(ed.camera_bar()).cx;
    let layout = bar_layout(m, band, camera_width, camera_shown, render_shown);
    move_window(ed.camera_title(), layout.title);
    move_window(ed.camera_bar(), layout.camera);
    show_window(ed.camera_title(), layout.title_visible);
    show_window(ed.camera_bar(), camera_shown);
    move_window(ed.render_bar(), layout.render);
    show_window(ed.render_bar(), render_shown);
    if !live() {
        return;
    }
    let mut viewport = layout.viewport;
    // SAFETY: as for the toolbars, for the sun study strip under the views.
    viewport.bottom -= unsafe { solar_arrange(viewport) };
    if !live() {
        return;
    }
    // SAFETY: as for the toolbars, for the plan and model views.
    unsafe { view_arrange(viewport) };
    if !live() {
        return;
    }
    move_window(
        ed.status(),
        Frame {
            x: 0,
            y: height - m.status,
            width,
            height: m.status,
        },
    );
    show_status();
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn status() {
    show_status();
}

thread_local! {
    static UPDATING_UI: Cell<bool> = const { Cell::new(false) };
    static UPDATE_PENDING: Cell<bool> = const { Cell::new(false) };
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn update_ui() {
    refresh_ui();
}

/// Bring the title, command states, toolbars, panels and status bar in line
/// with the editor. Every control write may dispatch another edit.
fn refresh_ui() {
    if !on_editor_thread() || visiting_specs() {
        return;
    }
    if UPDATING_UI.get() {
        UPDATE_PENDING.set(true);
        return;
    }
    UPDATING_UI.with(|updating| {
        let _guard = TemporaryCell::new(updating, true);
        // A nested refresh requests one fresh pass. A control that requests
        // updates on every write cannot grow the stack or spin the editor.
        for _ in 0..2 {
            UPDATE_PENDING.set(false);
            if !refresh_pass() || !UPDATE_PENDING.get() {
                break;
            }
        }
    });
}

/// The desktop one refresh pass started for.
#[derive(Copy, Clone)]
struct RefreshTarget {
    ed: Editor,
    main: Hwnd,
}

impl RefreshTarget {
    /// False once the main window was replaced or the desktop is going
    /// away, so a pass never writes to controls it did not start with.
    fn live(self) -> bool {
        !self.main.is_null()
            && self.ed.main() == self.main
            && on_editor_thread()
            && !matches!(DESKTOP_PHASE.get(), Phase::Closed | Phase::Disposing)
    }
}

/// One pass over the controls. False if the desktop went away part way.
fn refresh_pass() -> bool {
    let Some(ed) = editor() else {
        return false;
    };
    let target = RefreshTarget {
        ed,
        main: ed.main(),
    };
    if !target.live() || visiting_specs() {
        return false;
    }
    // SAFETY: the drawing, preview and catalog are live on this thread and
    // read without keeping a borrow.
    unsafe { refresh_selection_layer() };
    let syncing = ed.sync();
    {
        let _sync = ed.hold_sync();
        // SAFETY: the views belong to this live desktop. Nothing borrowed
        // from the editor is held while their controls are written.
        unsafe { view_sync() };
        if !target.live() {
            return false;
        }
        // SAFETY: the title is built from the live drawing and returned
        // as an owned string before any control is written.
        let title = unsafe { desktop_title() };
        set_window_text(target.main, &title);
        if !target.live() {
            return false;
        }
        // SAFETY: the model and the toolbar owners are live on this
        // thread, and no drawing borrow is held here across the writes.
        unsafe { refresh_commands() };
        if !target.live() {
            return false;
        }
        // SAFETY: as for the views, for the toolbars.
        unsafe { tools_refresh() };
    }
    if !syncing && target.live() {
        // SAFETY: as for the views, for the docked panels.
        unsafe { dock_refresh(false) };
    }
    if !target.live() {
        return false;
    }
    show_status();
    true
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn refresh() {
    rebuild();
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn changed(ok: bool) {
    publish(ok);
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn show_view(view: i32) {
    open_view(view);
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn set_tool(command: i32) {
    select_tool(command);
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn change_floor(index: i32) {
    switch_floor(index);
}

/// # Safety
/// The host transfers a detached tree and lends a terminated name. The
/// registered desktop thread owns the current document and UI services.
#[no_mangle]
pub unsafe extern "C" fn install_plan(p: *mut Json, path: *mut u16, recovered: bool) -> bool {
    // No thread check here on purpose: the library takes ownership of the
    // tree on every path, including refusal, and checks the thread itself.
    // Returning early would leak the tree the host has already given up.
    //
    // SAFETY: the caller's contract is the library's: an owned detached
    // tree and a terminated name, on the thread that owns the document.
    unsafe { receive_drawing(p, path, recovered) }
}

/// The help dialog's messages, reduced to what it acts on.
enum HelpMessage {
    Opened,
    /// OK, Cancel or the button that opens the shortcut editor.
    Choice(u16),
    Other,
}

impl HelpMessage {
    fn decode(msg: u32, wp: u64) -> Self {
        match (msg, low_word(wp)) {
            (WM_INITDIALOG, _) => Self::Opened,
            (WM_COMMAND, id @ (1 | 2 | 10)) => Self::Choice(id),
            _ => Self::Other,
        }
    }
}

extern "C" fn help_proc(dialog: Hwnd, msg: u32, wp: u64, _lp: i64) -> i64 {
    match HelpMessage::decode(msg, wp) {
        HelpMessage::Opened => 1,
        HelpMessage::Choice(id) => {
            // SAFETY: a handle and a plain result. Windows rejects a
            // window that is not a modal dialog.
            unsafe { EndDialog(dialog, id as i64) };
            1
        }
        HelpMessage::Other => 0,
    }
}

/// Where a command goes once the views, toolbars, panels, section notes,
/// settings and selection have declined it.
#[derive(Copy, Clone, Debug, PartialEq)]
enum CommandRoute {
    /// Open a recent drawing by its position in the list.
    Recent(i32),
    /// Place a catalog object by its position in the catalog.
    LibraryItem(i32),
    Tool(i32),
    View(i32),
    /// Start a drawing from a template by its position in the list.
    Template(i32),
    /// Place a catalog door, window or opening style by its position.
    Style(i32),
    Named(i32),
}

/// Sort a command into its range. `library_item` says whether the loaded
/// catalog has an object for it.
fn classify_command(command: i32, library_item: bool) -> CommandRoute {
    if (RECENT_PLAN..CLEAR_RECENT).contains(&command) {
        CommandRoute::Recent(command - RECENT_PLAN)
    } else if library_item {
        CommandRoute::LibraryItem(command - LIBRARY_ITEM)
    } else if (SELECT_TOOL..END_TOOLS).contains(&command) {
        CommandRoute::Tool(command)
    } else if (PLAN_VIEW..=FLOOR_VIEW).contains(&command) {
        CommandRoute::View(command)
    } else if (TEMPLATES..STYLES).contains(&command) {
        CommandRoute::Template(command - TEMPLATES)
    } else if (STYLES..UNITS_MENU).contains(&command) {
        CommandRoute::Style(command - STYLES)
    } else {
        CommandRoute::Named(command)
    }
}

/// Plan tools and edits that only make sense in the plan view.
fn needs_plan_view(command: i32) -> bool {
    (PASTE_HOLD..=PAN_TOOL).contains(&command)
}

/// Option commands whose result the properties panel displays.
fn changes_tool_options(command: i32) -> bool {
    (NEW_WALL_OPTIONS..=RESET_SITE_OPTIONS).contains(&command) || command == MAT_OPTIONS
}

/// Commands that write a picture, model or drawing file.
fn is_export_command(command: i32) -> bool {
    matches!(
        command,
        PNG_FILE
            | IMAGE_PLAN
            | IMAGE_3D
            | MODEL_EXPORT
            | IFC_FILE
            | GLB_FILE
            | GLTF_FILE
            | USDZ_FILE
            | DAE_FILE
            | STUDIO_FILE
            | DXF3D_FILE
            | OBJ_FILE
            | CSV_FILE
            | DXF_FILE
            | DXF_ALL_FILE
            | DWG_FILE
            | DWG_ALL_FILE
            | STL_FILE
    )
}

/// # Safety
/// Call on the editor thread. On any other thread, or while the editor is
/// busy or not running, this does nothing.
#[no_mangle]
pub unsafe extern "C" fn dispatch(cmd: i32) {
    run_command(cmd);
}

/// Run one command. Every handler may open a dialog or pump messages, so
/// the desktop is checked again before the command is offered to the next.
fn run_command(command: i32) {
    if !input_ready() {
        return;
    }
    let Some(ed) = editor() else {
        return;
    };
    let main = ed.main();
    if command == CHECK_UPDATES {
        manual_update(ed);
        return;
    }
    let live = || input_ready() && ed.main() == main;
    // SAFETY: the desktop is running on its own thread. Like every editor
    // command below, this may pump messages, and nothing borrowed from the
    // editor is held across it.
    unsafe { finish_cost_edit() };
    if !live() {
        return;
    }
    // SAFETY: the command tables are live and only read for the name.
    unsafe { remember_action(command) };
    let owners: [unsafe extern "C" fn(i32) -> bool; 4] =
        [view_command, tools_command, dock_command, workspace_command];
    for owner in owners {
        // SAFETY: as for finish_cost_edit.
        if unsafe { owner(command) } || !live() {
            return;
        }
    }
    // SAFETY: as for finish_cost_edit.
    unsafe { panel_toolbar(command) };
    if !live() {
        return;
    }
    // SAFETY: as for finish_cost_edit.
    if unsafe { section_command(command) } || !live() {
        return;
    }
    if needs_plan_view(command) && ed.view() != PLAN_VIEW {
        open_view(PLAN_VIEW);
        if !live() {
            return;
        }
    }
    let editors: [unsafe extern "C" fn(i32) -> bool; 3] =
        [settings_action, selection_command, extra_command];
    for handler in editors {
        // SAFETY: as for finish_cost_edit.
        let handled = unsafe { handler(command) };
        if !live() {
            return;
        }
        if handled {
            if command == PREFERENCES {
                let state = UPDATE_STATE.take();
                match state {
                    UpdateState::Idle => schedule_daily_update(ed),
                    UpdateState::Waiting(source) if !source.enabled(ed) => {
                        stop_timer(main, TIMER_UPDATES);
                        schedule_daily_update(ed);
                    }
                    _ => UPDATE_STATE.set(state),
                }
            }
            if changes_tool_options(command) {
                // SAFETY: as for finish_cost_edit.
                unsafe { browser_refresh(P_PROPERTIES, true) };
            }
            return;
        }
    }
    let refresh = match classify_command(command, ed.is_library_command(command)) {
        CommandRoute::Recent(index) => {
            // SAFETY: the preferences are live on this thread and the path
            // is copied out of them before it is returned.
            if let Some(path) = unsafe { recent_drawing(index) } {
                open_drawing(&path);
            }
            false
        }
        CommandRoute::LibraryItem(index) => {
            if ed.choose_library_item(index) {
                select_tool(PLACE);
            }
            false
        }
        CommandRoute::Tool(tool) => {
            tool_command(ed, tool, live);
            false
        }
        CommandRoute::View(view) => {
            open_view(view);
            false
        }
        CommandRoute::Template(index) => {
            start_from(DrawingSource::Template(index));
            false
        }
        CommandRoute::Style(index) => {
            style_command(ed, index, live);
            false
        }
        CommandRoute::Named(command) => named_command(ed, command, live),
    };
    if refresh && live() {
        refresh_ui();
        redraw_views();
    }
}

/// Open a drawing, asking about unsaved work first. False if it stays
/// closed.
fn open_drawing(path: &DrawingPath) -> bool {
    if !messages_ready() {
        return false;
    }
    // SAFETY: the desktop is live on its own thread and the path is owned
    // apart from the editor, so it may name the current drawing.
    unsafe { open_path(path) }
}

fn start_from(source: DrawingSource) {
    if !input_ready() {
        return;
    }
    // SAFETY: the running desktop owns its catalog, profiles and drawing,
    // and nothing borrowed from them is held across the save prompt.
    unsafe { start_drawing(source) };
}

/// Show a panel, opened at a catalog folder.
fn reveal(panel: i32, folder: &std::ffi::CStr) {
    if !input_ready() {
        return;
    }
    // SAFETY: the running desktop owns the docks. The folder name is
    // static, so a refresh cannot invalidate it.
    unsafe { reveal_panel(panel, folder) };
}

/// Choose a drawing tool. The site tools first switch to the site's floor.
fn tool_command(ed: Editor, tool: i32, live: impl Fn() -> bool) {
    if (SITE_BOUNDARY..=SITE_VALLEY).contains(&tool) {
        // The level is found by position before the floor changes, because
        // the change may rebuild the drawing.
        if let Some(index) = ed.site_level().filter(|&index| index != ed.level()) {
            switch_floor(index);
            if !live() {
                return;
            }
        }
    }
    select_tool(tool);
    if tool == PAINT_TOOL && live() {
        reveal(P_BROWSER, c"core/Materials");
    }
}

/// Place a catalog door, window or opening style.
fn style_command(ed: Editor, index: i32, live: impl Fn() -> bool) {
    select_tool(ed.style_tool(index));
    if !live() {
        return;
    }
    // The style is looked up again here. Choosing the tool refreshes the
    // controls, so nothing from the catalog is held across it.
    ed.choose_style(index);
    refresh_ui();
    show_status();
}

/// Run a command known by its own number. True if the controls and views
/// need a refresh afterwards.
fn named_command(ed: Editor, command: i32, live: impl Fn() -> bool) -> bool {
    match command {
        SAMPLE_HOUSE => {
            start_from(DrawingSource::Sample);
            return true;
        }
        NEW_PLAN => start_from(DrawingSource::Default),
        OPEN_PLAN | BINARY_PLAN_OPEN | IFC_OPEN | DXF_OPEN => {
            // SAFETY: an open command on the running desktop's thread. The
            // file dialog pumps messages and no editor borrow is held.
            unsafe { choose_and_open_drawing(command) };
        }
        SAVE_PLAN | SAVE_AS => {
            // SAFETY: a save command on the running desktop's thread, with
            // no editor borrow held across its dialog.
            unsafe { save_drawing(command == SAVE_AS) };
        }
        RECOVER => {
            // SAFETY: a modal dialog on the running desktop's thread, with
            // no editor borrow held across it.
            unsafe { recovery_dialog(false) };
        }
        AUTO_ARCHIVES => {
            // SAFETY: as for the recovery dialog.
            unsafe { manage_archives() };
        }
        SHEETS => {
            // SAFETY: opens the sheet editor on the running desktop's
            // thread, with no editor borrow held.
            unsafe { sheet_editor() };
        }
        PDF_FILE => {
            // SAFETY: as for the sheet editor.
            unsafe { open_sheets(command) };
        }
        _ if is_export_command(command) => {
            // SAFETY: an export on the running desktop's thread. Its file
            // dialog pumps messages and no editor borrow is held.
            let saved = unsafe { export_file(command) };
            if !saved && live() {
                show_notice(wide_str!("The export could not be saved."));
            }
        }
        PRINT_PLAN => {
            // SAFETY: as for the recovery dialog, for the print dialog.
            unsafe { printing() };
        }
        EXIT_APP => {
            // SAFETY: WM_CLOSE carries no pointer and is sent to this
            // desktop's own main window.
            unsafe { SendMessageW(ed.main(), WM_CLOSE, 0, 0) };
        }
        UNDO | REDO => {
            // SAFETY: ends the gesture in progress on the editor thread,
            // with no editor borrow held.
            unsafe { cancel_drag() };
            if live() && ed.step_history(if command == UNDO { -1 } else { 1 }) {
                // SAFETY: clearing the selection on the editor thread. Null
                // means no object, so no drawing node is passed.
                unsafe { select_one(null_mut()) };
                rebuild();
            }
        }
        TOOL_SEARCH | EDIT_SEARCH => {
            // SAFETY: focuses the toolbar search box on the editor thread.
            if command == TOOL_SEARCH && unsafe { tools_focus_search() } {
                return false;
            }
            if !live() {
                return false;
            }
            // SAFETY: a modal search on the running desktop's thread, with
            // no editor borrow held across it.
            let action = unsafe { search_action(command == EDIT_SEARCH) };
            if action != 0 {
                run_command(action);
            }
        }
        WALL_DEFAULTS => {
            // SAFETY: a modal dialog on the running desktop's thread. The
            // page name is static terminated text.
            unsafe { plan_defaults(wide_ptr!("Walls")) };
        }
        ELECTRICAL_DEFAULTS => {
            // SAFETY: as for the wall defaults.
            unsafe { plan_defaults(wide_ptr!("Electrical")) };
        }
        REBUILD => rebuild(),
        STYLE_LIBRARY => reveal(P_BROWSER, c"core/Architectural/Doors"),
        ZOOM_BACK => {
            if ed.zoom_count() > 0 {
                open_view(PLAN_VIEW);
                if live() {
                    // SAFETY: restores a saved plan zoom on the editor
                    // thread. Only plain view values change.
                    unsafe { previous_zoom() };
                }
            }
            return true;
        }
        ZOOM_SELECTION => {
            if ed.has_selection() {
                open_view(PLAN_VIEW);
                if live() {
                    // SAFETY: the selection is read on the editor thread
                    // and no borrow of it is kept.
                    unsafe { zoom_to_selection() };
                }
            }
            return true;
        }
        REPLACE_LIBRARY => reveal(P_BROWSER, c""),
        PROJECT_PANEL => reveal(P_PROJECT, c"doc/cameras"),
        MATERIAL_PANEL => reveal(P_BROWSER, c"core/Materials"),
        EXIT_CAMERA => {
            if walk_playing() {
                // SAFETY: stops the walkthrough on the editor thread.
                unsafe { walk_stop() };
            } else if view_active() != 0 {
                // SAFETY: closes the active view on the running desktop's
                // thread, with no editor borrow held.
                unsafe { view_command(VIEW_CLOSE) };
            }
        }
        FIT_MODEL => {
            if ed.view() == PLAN_VIEW {
                open_view(ORBIT_VIEW);
            }
            if live() && ed.view() != PLAN_VIEW {
                fit_model_view();
            }
            return true;
        }
        FIT | FIT_BUILDING => {
            if ed.view() == PLAN_VIEW {
                // SAFETY: plan zoom changes on the editor thread. They
                // read the drawing without keeping a borrow.
                unsafe {
                    remember_zoom();
                    if command == FIT_BUILDING {
                        fit_building();
                    } else {
                        fit_plan();
                    }
                }
            } else {
                fit_model_view();
            }
            return true;
        }
        ZOOM_IN | ZOOM_OUT => {
            if ed.view() == PLAN_VIEW {
                // Zoom changes only the transform. remember_zoom enables
                // Undo Zoom.
                // SAFETY: records the current plan zoom on the editor
                // thread. Only plain view values change.
                unsafe { remember_zoom() };
                let ratio = if command == ZOOM_IN { 1.2 } else { 1.0 / 1.2 };
                ed.set_zoom((ed.zoom() * ratio).clamp(MIN_ZOOM, MAX_ZOOM));
                show_status();
                redraw_views();
                return false;
            }
            let key = if command == ZOOM_IN { b'I' } else { b'O' };
            // SAFETY: moves the model camera on the editor thread, with
            // no editor borrow held.
            unsafe { move_camera(key as i32) };
            return true;
        }
        UP_FLOOR | DOWN_FLOOR => {
            switch_floor(ed.level() + if command == UP_FLOOR { 1 } else { -1 });
        }
        LIBRARY_PANEL | LAYERS_PANEL => {
            let index = if command == LIBRARY_PANEL {
                P_BROWSER
            } else {
                P_LAYERS
            };
            // SAFETY: shows a docked panel on the running desktop's
            // thread, with no editor borrow held while it refreshes.
            unsafe { panel(index) };
            return true;
        }
        LOAD_CAMERA => {
            // SAFETY: restores the last camera on the editor thread. The
            // camera is copied from the drawing before any view changes.
            unsafe { restore_last_camera() };
            return true;
        }
        TRACE_FILE | PANORAMA_FILE | WALK_FILE | WALK_SELECTED_FILE | WALK_PLAY | ORBIT_FILE
        | PATH_FROM_CAD => {
            // SAFETY: a picture or walkthrough command on the running
            // desktop's thread, with no editor borrow held.
            unsafe { media_command(command) };
        }
        AREA_LIST => {
            // SAFETY: as for the recovery dialog.
            unsafe { show_area_summary() };
        }
        KEY_EDITOR => edit_shortcuts(),
        HELP_KEYS => {
            // SAFETY: the dialog resource is number 236, the owner and
            // instance are this desktop's handles, and the handler is a
            // function that needs no argument.
            let choice = unsafe {
                native_dialog(ed.instance(), 236usize as *mut u16, ed.main(), help_proc, 0)
            };
            if choice == 10 && live() {
                edit_shortcuts();
            }
        }
        ABOUT => show_notice(wide_str!(
            "HomeCraft 0.2.4\nWindows Rust edition\nCopyright (C) 2026 the HomeCraft authors\nGNU General Public License v3 or later"
        )),
        _ => {
            // SAFETY: an edit command on the editor thread. It reads the
            // selection itself and no borrow of it is held here.
            unsafe { edit_command(command) };
            return true;
        }
    }
    false
}

fn fit_model_view() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: frames the model in the active view on the editor thread.
    // The drawing is read without keeping a borrow.
    unsafe { fit_active() };
}

fn edit_shortcuts() {
    if !input_ready() {
        return;
    }
    // SAFETY: a modal dialog on the running desktop's thread, with no
    // editor borrow held across it.
    unsafe { shortcut_editor() };
}

/// Bit 30 of a key message's LPARAM: the key was already down.
fn key_repeated(lp: i64) -> bool {
    lp & (1 << 30) != 0
}

fn is_arrow_key(key: i32) -> bool {
    (37..=40).contains(&key)
}

/// F1 to F24.
fn is_function_key(key: i32) -> bool {
    (112..=135).contains(&key)
}

fn is_erase_key(key: i32) -> bool {
    key == VK_BACK || key == VK_DELETE
}

/// Keys that edit a length typed for a drafting tool: erase, space, digits,
/// the number pad, slash, quote, period and minus. The unit letters M and C
/// count only once something has been typed.
fn is_length_key(key: i32, typing: bool) -> bool {
    is_erase_key(key)
        || key == VK_SPACE
        || (48..=57).contains(&key)
        || (96..=111).contains(&key)
        || matches!(key, 191 | 222 | 190 | 189)
        || (typing && (key == KEY_M || key == KEY_C))
}

/// Characters accepted into a typed length. A length cannot start with a
/// space or a unit letter.
fn is_length_char(ch: u64, typing: bool) -> bool {
    let Some(ch) = u8::try_from(ch).ok().filter(|ch| (32..127).contains(ch)) else {
        return false;
    };
    b"0123456789.'\"/ -mcMC".contains(&ch) && (typing || !b" mMcC".contains(&ch))
}

/// One key press with the modifiers held when it arrived.
#[derive(Copy, Clone, Debug, PartialEq)]
struct KeyPress {
    key: i32,
    repeat: bool,
    ctrl: bool,
    shift: bool,
    alt: bool,
}

impl KeyPress {
    fn current(key: i32, repeat: bool) -> Self {
        Self {
            key,
            repeat,
            ctrl: keydown(VK_CONTROL),
            shift: keydown(VK_SHIFT),
            alt: keydown(VK_MENU),
        }
    }

    /// Neither Ctrl nor Alt is held.
    fn plain(self) -> bool {
        !self.ctrl && !self.alt
    }

    fn is(self, key: i32) -> bool {
        self.key == key
    }
}

/// The command bound to a key in the active view, or zero.
fn bound_command(press: KeyPress) -> i32 {
    if !on_editor_thread() {
        return 0;
    }
    // SAFETY: the key tables and preferences are live on this thread and
    // only read. The result is a plain command number.
    unsafe { shortcut_command(press.key, press.ctrl, press.shift, press.alt) }
}

/// A stage of key handling. True if it consumed the key.
type ShortcutStage = fn(Editor, KeyPress) -> bool;

/// The owners of a key press, in order of precedence.
const SHORTCUT_STAGES: [ShortcutStage; 18] = [
    walker_escape,
    ignored_key,
    sequence_key,
    plan_modifier_key,
    chord_pending,
    rotate_stairs_key,
    stop_playback_key,
    drafting_key,
    walk_draft_stage,
    section_note_delete_key,
    escape_key,
    length_entry_key,
    drag_gesture_key,
    command_key,
    modified_key,
    model_view_key,
    delete_selection_key,
    classic_rotate_key,
];

/// Handle a key press that no control consumed.
fn shortcut(ed: Editor, key: i32, repeat: bool) {
    let press = KeyPress::current(key, repeat);
    for stage in SHORTCUT_STAGES {
        // A stage that declines the key may still have pumped messages.
        // Stop if that closed the desktop.
        if stage(ed, press) || !messages_ready() {
            return;
        }
    }
    if is_arrow_key(key) {
        // SAFETY: nudges the selection on the editor thread. The command
        // reads the selection itself and no borrow of it is held here.
        unsafe { edit_command(key) };
    }
    if key == VK_RETURN && !repeat {
        run_command(SPEC);
    }
}

/// Escape first releases a pointer locked to a walk.
fn walker_escape(_: Editor, press: KeyPress) -> bool {
    if !(press.is(VK_ESCAPE) && walker_locked()) {
        return false;
    }
    stop_walker();
    true
}

/// AltGr characters, keys an input method is composing and a held Escape
/// are not shortcuts.
fn ignored_key(_: Editor, press: KeyPress) -> bool {
    alt_graph() || press.is(VK_PROCESSKEY) || (press.repeat && press.is(VK_ESCAPE))
}

/// Ctrl, Shift and S change how the pointer snaps in the plan. Only a
/// first press of S with the select tool idle goes on to its shortcut.
fn plan_modifier_key(ed: Editor, press: KeyPress) -> bool {
    let snap_key = press.is(KEY_S) && press.plain();
    if ed.view() != PLAN_VIEW || !(press.is(VK_CONTROL) || press.is(VK_SHIFT) || snap_key) {
        return false;
    }
    if !press.repeat {
        update_pointer_modifiers();
    }
    !press.is(KEY_S) || ed.tool() != SELECT_TOOL || ed.drag() != 0 || press.repeat
}

#[derive(Clone, Copy, Default)]
struct Sequence {
    bytes: [u8; 7],
    used: usize,
    fallback: i32,
    expires: u64,
    view: i32,
}

thread_local! {static SEQUENCE: Cell<Sequence> = Cell::new(Sequence::default());}

fn cancel_sequence(ed: Editor) {
    if SEQUENCE.take().used != 0 {
        stop_timer(ed.main(), TIMER_SEQUENCE)
    }
}

// Only custom sequences delay the underlying single-key command.
fn sequence_key(ed: Editor, press: KeyPress) -> bool {
    let mut seq = SEQUENCE.get();
    if !press.plain()
        || press.shift
        || walker_view()
        || ed.typing()
        || ed.drag() != 0
        || ed.chorded()
        || !matches!(press.key,65..=90|48..=57)
    {
        cancel_sequence(ed);
        return false;
    }
    if press.repeat {
        return seq.used != 0;
    }
    let now = GetTickCount64();
    if seq.view != ed.view() || now >= seq.expires {
        cancel_sequence(ed);
        seq = Sequence::default();
    }
    if seq.used != 0 {
        seq.bytes[seq.used..seq.used + 2].copy_from_slice(b", ");
        seq.used += 2;
    }
    seq.bytes[seq.used] = press.key as u8;
    seq.used += 1;
    let (more, command) = shortcut_sequence(&seq.bytes[..seq.used]);
    if more && seq.used < 7 && unsafe { SetTimer(ed.main(), TIMER_SEQUENCE, 900, None) } != 0 {
        seq.fallback = if seq.used == 1 {
            bound_command(press)
        } else {
            command
        };
        seq.view = ed.view();
        seq.expires = now + 900;
        SEQUENCE.set(seq);
        return true;
    }
    cancel_sequence(ed);
    if command != 0 {
        run_command(command);
        return true;
    }
    if seq.used > 1 {
        // This key does not continue the sequence. Finish the shorter
        // shortcut that was waiting, then start again from this key.
        if seq.fallback != 0 {
            run_command(seq.fallback);
        }
        return !messages_ready() || !input_ready() || sequence_key(ed, press);
    }
    false
}

/// A mouse chord owns the keyboard until its buttons are released.
fn chord_pending(ed: Editor, _: KeyPress) -> bool {
    ed.chorded()
}

fn rotate_stairs_key(_: Editor, press: KeyPress) -> bool {
    // SAFETY: turns the stair being placed on the editor thread, with no
    // editor borrow held.
    press.is(KEY_R) && press.plain() && unsafe { rotate_stair_tool(press.shift) }
}

/// Escape stops a running sun study, then a headset session.
fn stop_playback_key(_: Editor, press: KeyPress) -> bool {
    if !press.is(VK_ESCAPE) {
        return false;
    }
    // SAFETY: stops the sun study on the editor thread, with no editor
    // borrow held while its controls are restored.
    if unsafe { solar_stop() } {
        return true;
    }
    // SAFETY: ends the headset session on the editor thread, with no
    // editor borrow held while the driver shuts down.
    messages_ready() && unsafe { vr_stop() }
}

/// The dimension, CAD and sketch tools take their own keys in the plan.
fn drafting_key(ed: Editor, press: KeyPress) -> bool {
    if ed.view() != PLAN_VIEW {
        return false;
    }
    let tools: [unsafe extern "C" fn(i32) -> bool; 3] = [dim_key, cad_key, sketch_key];
    // SAFETY: each tool handles the key on the editor thread and reads the
    // drawing without a borrow being held here.
    tools.into_iter().any(|tool| unsafe { tool(press.key) })
}

fn walk_draft_stage(_: Editor, press: KeyPress) -> bool {
    // SAFETY: edits the walkthrough being recorded on the editor thread,
    // with no editor borrow held.
    unsafe { walk_draft_key(press.key) }
}

/// Backspace and Delete remove a selected section note.
fn section_note_delete_key(_: Editor, press: KeyPress) -> bool {
    // SAFETY: reads the section note tool on the editor thread.
    if !press.plain() || unsafe { section_tool() } != 0 || !is_erase_key(press.key) {
        return false;
    }
    // SAFETY: reads the section note selection on the editor thread.
    if !unsafe { section_selected() } {
        return false;
    }
    // SAFETY: deletes the selected note on the editor thread, with no
    // editor borrow held across the command.
    unsafe { section_command(DELETE_ITEM) }
}

/// Escape backs out of the innermost mode that is active.
fn escape_key(ed: Editor, press: KeyPress) -> bool {
    if !press.is(VK_ESCAPE) {
        return false;
    }
    // SAFETY: cancels a section note edit on the editor thread, with no
    // editor borrow held.
    if unsafe { section_escape() } || !messages_ready() {
        return true;
    }
    if walk_playing() {
        // SAFETY: stops the walkthrough on the editor thread.
        unsafe { walk_stop() };
        return true;
    }
    if matches!(ed.variant(), WALK_KEY_ADD | WALK_KEY_DELETE) {
        select_tool(SELECT_TOOL);
        return true;
    }
    // SAFETY: ends a navigation mode on the editor thread, with no editor
    // borrow held.
    if unsafe { nav_escape() } {
        refresh_ui();
        return true;
    }
    // SAFETY: backs out of the active tool on the editor thread, with no
    // editor borrow held while the controls refresh.
    if unsafe { tool_escape(press.shift) } || !messages_ready() {
        return true;
    }
    if walker_view() {
        // SAFETY: closes the walk view on the live desktop's thread, with
        // no editor borrow held.
        unsafe { view_command(VIEW_CLOSE) };
    }
    true
}

/// True while a drafting tool takes typed lengths from the keyboard.
fn length_entry_active(ed: Editor, press: KeyPress) -> bool {
    if (ed.drag() == 1 && ed.tool() != SELECT_TOOL) || ed.chain() {
        return true;
    }
    // SAFETY: reads the CAD tool state on the editor thread.
    if unsafe { cad_length_entry() } && press.plain() && is_length_key(press.key, ed.typing()) {
        return true;
    }
    (run_drawing() || site_sketch()) && ed.has_sketch() && press.plain()
}

/// While a wall, chain or run is being drawn the keyboard edits its typed
/// length and nothing else.
fn length_entry_key(ed: Editor, press: KeyPress) -> bool {
    if !length_entry_active(ed, press) {
        return false;
    }
    let advance = press.is(VK_TAB) || (press.is(VK_RETURN) && !ed.typing());
    // SAFETY: opens the coordinate entry for the wall being drawn on the
    // editor thread, with no editor borrow held across its dialog.
    if advance && press.plain() && unsafe { wall_coordinates() } {
        return true;
    }
    if !messages_ready() {
        return true;
    }
    if press.is(VK_RETURN) && ed.typing() {
        // SAFETY: applies the typed length on the editor thread. The
        // buffer is read by copy and no editor borrow is held.
        unsafe { typed_length() };
    }
    if is_erase_key(press.key) && ed.typing() {
        ed.pop_typed();
    }
    if press.is(VK_SPACE) && !ed.typing() && ed.drag() == 0 {
        select_tool(SELECT_TOOL);
    }
    show_status();
    true
}

/// A drag in progress keeps the keys that modify it.
fn drag_gesture_key(ed: Editor, press: KeyPress) -> bool {
    ed.drag() != 0 && (gesture_key(press.key, press.ctrl, press.alt) || is_arrow_key(press.key))
}

/// Run the command bound to the key. A walk view keeps every key except
/// the view switching shortcuts for moving the camera.
fn command_key(ed: Editor, press: KeyPress) -> bool {
    let command = bound_command(press);
    if walker_view() {
        let view_shortcut = (press.ctrl || is_function_key(press.key))
            && (VIEW_SWAP..=VIEW_CLOSE_ALL).contains(&command);
        if view_shortcut {
            if !press.repeat {
                run_command(command);
            }
        } else if press.plain() && !walk_playing() {
            // SAFETY: both calls steer the walk camera during input on the
            // editor thread and hold nothing from the scene afterwards.
            unsafe {
                if !walker_key(press.key, true, GetTickCount64()) {
                    move_camera(press.key);
                }
            }
        }
        return true;
    }
    if command == 0 {
        return false;
    }
    let repeats = !press.repeat || hotkey_repeat(command);
    if repeats && (command != ADD_BREAK || ed.has_selection()) {
        run_command(command);
    }
    true
}

/// An unbound key with Ctrl or Alt does nothing.
fn modified_key(_: Editor, press: KeyPress) -> bool {
    !press.plain()
}

/// Outside the plan the arrows nudge the selection or move the camera, and
/// W, S and A move the camera.
fn model_view_key(ed: Editor, press: KeyPress) -> bool {
    if ed.view() == PLAN_VIEW {
        return false;
    }
    let key = press.key;
    if is_arrow_key(key) && ed.has_selection() {
        // SAFETY: nudges the selection on the editor thread. The command
        // reads the selection itself and no borrow of it is held here.
        unsafe { edit_command(key) };
    } else if is_arrow_key(key) || matches!(key, KEY_W | KEY_S | KEY_A) {
        // SAFETY: moves the model camera on the editor thread, with no
        // editor borrow held.
        unsafe { move_camera(key) };
    }
    true
}

fn delete_selection_key(ed: Editor, press: KeyPress) -> bool {
    if !(press.is(VK_BACK) && !press.repeat && ed.has_selection()) {
        return false;
    }
    run_command(DELETE_ITEM);
    true
}

/// The classic preset turns the object being placed, or else the
/// selection, a quarter turn with R.
fn classic_rotate_key(ed: Editor, press: KeyPress) -> bool {
    if !(press.is(KEY_R) && ed.pref_is(c"hotkeyPreset", c"classic")) {
        return false;
    }
    if press.repeat {
        return true;
    }
    // SAFETY: turns the object being placed on the editor thread, with no
    // editor borrow held.
    if unsafe { rotate_placement(press.shift) } || !messages_ready() {
        return true;
    }
    if ed.has_selection() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let angle = if press.shift { -quarter } else { quarter };
        // SAFETY: rotates the selection in place on the editor thread. The
        // edit reads the selection itself and no borrow is held here.
        let turned = unsafe { apply_transform(v(0.0, 0.0), angle, 0) };
        publish(turned);
    }
    true
}

/// A key message from the queue, reduced to what the routers act on.
#[derive(Copy, Clone, Debug, PartialEq)]
struct KeyStroke {
    window: Hwnd,
    key: i32,
    down: bool,
    repeat: bool,
}

impl KeyStroke {
    fn decode(event: &tagMSG) -> Option<Self> {
        let down = match event.message {
            WM_KEYDOWN | WM_SYSKEYDOWN => true,
            WM_KEYUP | WM_SYSKEYUP => false,
            _ => return None,
        };
        Some(Self {
            window: event.hwnd,
            key: event.wParam as i32,
            down,
            repeat: key_repeated(event.lParam),
        })
    }
}

thread_local! {
    static USED_ALT: Cell<bool> = const { Cell::new(false) };
}

/// DefWindowProc turns an unhandled Alt tap into menu focus. A drag or a
/// shortcut using Alt consumes the release along with the press.
fn system_key(ed: Editor, stroke: KeyStroke) -> bool {
    if !stroke.down {
        if stroke.key != VK_MENU {
            return false;
        }
        let dragging = ed.drag() != 0;
        let stop = USED_ALT.get() || dragging;
        if dragging {
            update_pointer_modifiers();
        }
        USED_ALT.set(false);
        return stop;
    }
    if stroke.key == VK_MENU {
        if !stroke.repeat {
            USED_ALT.set(ed.drag() != 0);
            if USED_ALT.get() {
                update_pointer_modifiers();
            }
        }
        return USED_ALT.get();
    }
    if !keydown(VK_MENU) || alt_graph() {
        return false;
    }
    USED_ALT.set(true);
    if ed.drag() != 0 && gesture_key(stroke.key, keydown(VK_CONTROL), true) {
        return true;
    }
    if ![ed.gl(), ed.canvas(), ed.main()].contains(&stroke.window) {
        return false;
    }
    let command = bound_command(KeyPress {
        key: stroke.key,
        repeat: stroke.repeat,
        ctrl: keydown(VK_CONTROL),
        shift: keydown(VK_SHIFT),
        alt: true,
    });
    if command == 0 || walker_view() {
        return false;
    }
    if !stroke.repeat || hotkey_repeat(command) {
        run_command(command);
    }
    true
}

/// The owners offered each queued message before the canvas shortcuts.
#[derive(Copy, Clone)]
enum InputRoute {
    /// A library control that examines the native message itself.
    Control(unsafe fn(tagMSG) -> bool),
    SystemKey,
}

const INPUT_ROUTES: [InputRoute; 6] = [
    InputRoute::Control(route_materials_input),
    InputRoute::Control(route_measure_input),
    InputRoute::SystemKey,
    InputRoute::Control(route_toolbar_input),
    InputRoute::Control(route_workspace_input),
    InputRoute::Control(route_dock_input),
];

/// # Safety
/// Native hosts lend a queue message until it has been copied. Any
/// message-specific pointers are valid for synchronous dispatch.
#[no_mangle]
pub unsafe extern "C" fn desktop_input(m: *mut tagMSG) -> bool {
    if m.is_null() || !input_ready() {
        return false;
    }
    // SAFETY: the host lends a readable message, which is copied here
    // before anything can dispatch. The caller's promise about its payload
    // is the one route_desktop_input needs.
    unsafe { route_desktop_input(m.read_unaligned()) }
}

/// # Safety
/// This is an unmodified message retrieved on the editor thread, with
/// any native payload still live. The original MSG is never borrowed
/// across a send, including when a dialog pumps another message loop.
pub(super) unsafe fn route_desktop_input(mut event: tagMSG) -> bool {
    if !input_ready() {
        return false;
    }
    let Some(ed) = editor() else {
        return false;
    };
    let key_down = event.message == WM_KEYDOWN;
    let escape = key_down && event.wParam == VK_ESCAPE as u64;
    if let Some(handled) = unsafe { detail_browser_input(event) } {
        return handled;
    }
    if study_running() {
        // SAFETY: handles only. The sun study is a child dialog of the
        // main window and either handle may be stale or null.
        let sun = unsafe { GetDlgItem(ed.main(), SUN_STUDY) };
        // SAFETY: as above, for the test of the message's target.
        if !sun.is_null() && (event.hwnd == sun || unsafe { IsChild(sun, event.hwnd) } != 0) {
            if escape {
                // SAFETY: WM_CLOSE carries no pointer.
                unsafe { SendMessageW(sun, WM_CLOSE, 0, 0) };
                return true;
            }
            // SAFETY: the caller's genuine queued message is lent to the
            // dialog manager for this synchronous call only.
            return unsafe { IsDialogMessageW(sun, &raw mut event) } != 0;
        }
    }
    let tab = ed.tab();
    if escape && !tab.is_null() && captured_window() == tab {
        // SAFETY: WM_CANCELMODE carries no pointer.
        unsafe { SendMessageW(tab, WM_CANCELMODE, 0, 0) };
        return true;
    }
    let prior = key_down.then(focused_window);
    let stroke = KeyStroke::decode(&event);
    // A handler can synchronously close the desktop without consuming
    // the original key. Stop before consulting another control in that case.
    for route in INPUT_ROUTES {
        let consumed = match route {
            // SAFETY: `event` is the caller's genuine queued message, and
            // its payload stays live for this synchronous call.
            InputRoute::Control(control) => unsafe { control(event) },
            InputRoute::SystemKey => stroke.is_some_and(|stroke| system_key(ed, stroke)),
        };
        if !input_ready() {
            return true;
        }
        if consumed {
            if let Some(before) = prior {
                let current = focused_window();
                if current != before {
                    // SAFETY: tells the workspace which control now has
                    // the focus. A handle is all that is passed.
                    unsafe { workspace_focus(current) };
                }
            }
            return true;
        }
    }
    let plan = ed.canvas();
    let model = ed.gl();
    if !key_down || event.hwnd == plan || event.hwnd == model || event.wParam == VK_RETURN as u64 {
        return false;
    }
    if escape {
        set_focus(if ed.view() == PLAN_VIEW { plan } else { model });
    } else {
        shortcut(ed, event.wParam as i32, key_repeated(event.lParam));
    }
    true
}

/// A mouse message for the plan or model canvas.
#[derive(Copy, Clone, Debug, PartialEq)]
struct PointerEvent {
    message: u32,
    keys: u64,
    position: i64,
}

impl PointerEvent {
    fn is(self, message: u32) -> bool {
        self.message == message
    }
}

/// Why a canvas lost the pointer or the keyboard.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Interruption {
    CaptureChanged,
    CancelMode,
    FocusLost,
}

/// A canvas message, reduced to what the canvas acts on.
#[derive(Copy, Clone, Debug, PartialEq)]
enum CanvasMessage {
    RawInput,
    /// The device context of an inline edit box about to be drawn.
    EditColors(Handle),
    EraseBackground,
    Paint,
    /// The pointer moved, over the client area or over something else.
    SetCursor {
        client: bool,
    },
    Pointer(PointerEvent),
    PointerLeft,
    Interrupted(Interruption),
    KeyUp(u64),
    KeyDown {
        key: i32,
        repeat: bool,
    },
    Char(u64),
    Other,
}

impl CanvasMessage {
    fn decode(msg: u32, wp: u64, lp: i64) -> Self {
        match msg {
            WM_INPUT => Self::RawInput,
            WM_CTLCOLOREDIT => Self::EditColors(wp as Handle),
            WM_ERASEBKGND => Self::EraseBackground,
            WM_PAINT => Self::Paint,
            // HTCLIENT
            WM_SETCURSOR => Self::SetCursor {
                client: low_word(lp as u64) == 1,
            },
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MBUTTONDOWN | WM_MBUTTONUP
            | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_LBUTTONDBLCLK | WM_MOUSEWHEEL => {
                Self::Pointer(PointerEvent {
                    message: msg,
                    keys: wp,
                    position: lp,
                })
            }
            WM_MOUSELEAVE => Self::PointerLeft,
            WM_CAPTURECHANGED => Self::Interrupted(Interruption::CaptureChanged),
            WM_CANCELMODE => Self::Interrupted(Interruption::CancelMode),
            WM_KILLFOCUS => Self::Interrupted(Interruption::FocusLost),
            WM_KEYUP => Self::KeyUp(wp),
            WM_KEYDOWN => Self::KeyDown {
                key: wp as i32,
                repeat: key_repeated(lp),
            },
            WM_CHAR => Self::Char(wp),
            _ => Self::Other,
        }
    }
}

/// # Safety
/// Windows calls this with a message for a canvas window. The arguments
/// are passed on unchanged, so a paint request, a raw input handle or a
/// record behind `lp` is the one Windows supplied for this delivery.
unsafe extern "C" fn canvas_proc(h: Hwnd, msg: u32, wp: u64, lp: i64) -> i64 {
    let ed = if messages_ready() { editor() } else { None };
    let Some(ed) = ed else {
        // DefWindowProc validates nested paints and releases raw input.
        // SAFETY: the unmodified message goes to the default procedure.
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    };
    let handled = match CanvasMessage::decode(msg, wp, lp) {
        CanvasMessage::RawInput => {
            // SAFETY: this is the WM_INPUT being delivered. Its handle
            // remains live until the default window procedure runs at the
            // end of this dispatch.
            unsafe { walk_input(h, lp) };
            None
        }
        CanvasMessage::Paint => {
            let _busy = EditorGuard::enter();
            // SAFETY: this is the WM_PAINT being delivered on the window's
            // own thread, and the session ends before this arm returns.
            if let Some(paint) = unsafe { PaintSession::begin(h, msg, wp) } {
                paint_canvas(ed, h, &paint);
            }
            Some(0)
        }
        message => canvas_message(ed, h, message),
    };
    match handled {
        Some(result) => result,
        // SAFETY: the unmodified message goes to the default procedure.
        None => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

/// Handle a decoded canvas message. None leaves it to the default window
/// procedure.
fn canvas_message(ed: Editor, window: Hwnd, message: CanvasMessage) -> Option<i64> {
    match message {
        CanvasMessage::EditColors(dc) => Some(edit_colors(dc)),
        CanvasMessage::EraseBackground => Some(1),
        CanvasMessage::SetCursor { client } => {
            if !client {
                return None;
            }
            canvas_cursor(ed, window);
            Some(1)
        }
        CanvasMessage::Pointer(event) => {
            canvas_pointer(ed, window, event);
            Some(0)
        }
        CanvasMessage::PointerLeft => {
            pointer_left(ed, window);
            Some(0)
        }
        CanvasMessage::Interrupted(cause) => {
            canvas_interrupted(ed, window, cause);
            Some(0)
        }
        CanvasMessage::KeyUp(key) => {
            canvas_key_up(ed, window, key);
            Some(0)
        }
        CanvasMessage::KeyDown { key, repeat } => {
            shortcut(ed, key, repeat);
            Some(0)
        }
        CanvasMessage::Char(ch) => {
            canvas_char(ed, ch);
            Some(0)
        }
        // The window procedure handles these two itself, because they
        // depend on the message being the one Windows is delivering.
        CanvasMessage::RawInput | CanvasMessage::Paint | CanvasMessage::Other => None,
    }
}

/// Color an inline edit box like the other fields and return its brush.
fn edit_colors(dc: Handle) -> i64 {
    let colors = ui_colors();
    // SAFETY: only a device context handle, which GDI validates, and
    // plain colors are passed. The stock DC brush (18) is never freed.
    unsafe {
        SetTextColor(dc, colors.text);
        SetBkColor(dc, colors.field);
        SetDCBrushColor(dc, colors.field);
        GetStockObject(18) as i64
    }
}

/// Paint one canvas: the model view through OpenGL, the plan through an
/// off-screen surface. The caller keeps the editor busy for the duration.
fn paint_canvas(ed: Editor, window: Hwnd, paint: &PaintSession) {
    let Some(viewport) = client_rect(window) else {
        return;
    };
    let _extent = ed.paint_extent(viewport.right, viewport.bottom);
    if window == ed.gl() {
        let active = ed.view();
        let view = if ed.tiled() && active == PLAN_VIEW {
            ed.tiled_view()
        } else {
            active
        };
        let _view = ed.paint_view(view);
        // SAFETY: the model view paints on its own thread while the busy
        // guard keeps the scene and the context from being edited.
        unsafe { paint_gl() };
        return;
    }
    // SAFETY: the session's device context is live until `paint` drops.
    let surface = unsafe { MemorySurface::compatible(paint.dc(), viewport.right, viewport.bottom) };
    let Some(buffer) = surface else {
        return;
    };
    // SAFETY: the plan draws into the live surface on the editor thread
    // while the busy guard defers every edit. The copy to the window uses
    // two live device contexts and plain coordinates, with SRCCOPY.
    unsafe {
        render_plan(buffer.dc());
        position_measure();
        BitBlt(
            paint.dc(),
            0,
            0,
            viewport.right,
            viewport.bottom,
            buffer.dc(),
            0,
            0,
            13369376,
        );
    }
}

/// Choose the pointer shape over a canvas.
fn canvas_cursor(ed: Editor, window: Hwnd) {
    let model = window == ed.gl();
    if model && walker_locked() {
        SystemCursor::hide();
        return;
    }
    if let Some(cursor) = selection_grip_cursor(ed, window) {
        cursor.show();
        return;
    }
    let tool = ed.tool();
    let variant = ed.variant();
    let cursor = if model && solar_drag(ed.mouse_nav()) {
        if ed.mouse_nav() == R_ROTATE {
            SystemCursor::Horizontal
        } else {
            SystemCursor::Cross
        }
    } else if model && model_picking(ed, tool, variant) {
        // SAFETY: reads the section note tool on the editor thread.
        if unsafe { section_tool() } == TEXT_TOOL {
            SystemCursor::Text
        } else {
            SystemCursor::Cross
        }
    } else if tool == SELECT_TOOL
        || (model && tool != PAINT_TOOL && !(EL_OUTLET..=EL_ADD_LIGHT).contains(&variant))
    {
        SystemCursor::Arrow
    } else {
        SystemCursor::Cross
    };
    cursor.show();
}

/// True while a click in the model picks a point rather than an object.
fn model_picking(ed: Editor, tool: i32, variant: i32) -> bool {
    // SAFETY: reads the section note tool on the editor thread.
    let section = unsafe { section_tool() };
    section != 0
        || ed.click_nav() != 0
        || camera_placement(tool)
        || matches!(variant, WALL_REGION | MOLD_REPLACE)
}

/// The resize or move cursor for a grip of the selection under the pointer
/// in the plan, while the select tool is idle.
fn selection_grip_cursor(ed: Editor, window: Hwnd) -> Option<SystemCursor> {
    if window != ed.canvas()
        || ed.tool() != SELECT_TOOL
        || !ed.has_selection()
        || ed.edit_mode() != 0
    {
        return None;
    }
    let mut at = tagPOINT::default();
    // SAFETY: both calls write one POINT into the local lent to them and
    // otherwise take a handle.
    let found =
        unsafe { GetCursorPos(&raw mut at) != 0 && ScreenToClient(window, &raw mut at) != 0 };
    if !found {
        return None;
    }
    let point = world(v(at.x as f64, at.y as f64));
    // SAFETY: the selection, drawing, catalog and preferences are live on
    // the editor thread for this input event, and only a cursor is
    // returned.
    unsafe { selection_cursor(point) }
}

/// Route a mouse message to the walker, the tiled views or the editor.
fn canvas_pointer(ed: Editor, window: Hwnd, event: PointerEvent) {
    if !event.is(WM_MOUSEMOVE) {
        cancel_sequence(ed);
    }
    let model = window == ed.gl();
    if model && walker_locked() && !event.is(WM_MOUSEWHEEL) {
        if event.is(WM_RBUTTONDOWN) {
            stop_walker();
        } else if event.is(WM_LBUTTONDOWN) {
            // SAFETY: a click at the center of the walk view on the editor
            // thread, with no editor borrow held.
            unsafe { device_3d(ed.width() / 2, ed.height() / 2, true) };
        }
        return;
    }
    let other_tile = if model {
        ed.view() == PLAN_VIEW
    } else {
        view_active() != 0
    };
    if ed.tiled() && other_tile {
        // The pointer is over the tile that is not active. Moving over it
        // does nothing, and a click first makes it the active one.
        if event.is(WM_MOUSEMOVE) || ed.drag() != 0 {
            return;
        }
        // SAFETY: activates the view shown in this canvas on the live
        // desktop's thread, with no editor borrow held.
        unsafe { view_canvas(window) };
        if !messages_ready() {
            return;
        }
    }
    if event.is(WM_MOUSEMOVE) && wants_leave_notice(ed, window) {
        let mut track = tagTRACKMOUSEEVENT {
            cbSize: size_of::<tagTRACKMOUSEEVENT>() as u32,
            // TME_LEAVE
            dwFlags: 2,
            hwndTrack: window,
            dwHoverTime: 0,
        };
        // SAFETY: a correctly sized local request for one WM_MOUSELEAVE.
        unsafe { TrackMouseEvent(&raw mut track) };
    }
    if ed.edit_mode() == 0 && (event.is(WM_LBUTTONDOWN) || event.is(WM_LBUTTONDBLCLK)) {
        if ed.tool() == SELECT_TOOL {
            remember_selection_action(event.is(WM_LBUTTONDBLCLK));
        } else {
            let variant = ed.variant();
            let action = if variant != 0 { variant } else { ed.tool() };
            // SAFETY: the command tables are live and only read for the
            // name of the action.
            unsafe { remember_action(action) };
        }
    }
    // SAFETY: the mouse message is forwarded with its own parameters on
    // the editor thread, and no editor borrow is held across the gesture.
    unsafe { process_pointer(event.message, event.keys, event.position) };
}

/// True when hover feedback must be cleared once the pointer leaves.
fn wants_leave_notice(ed: Editor, window: Hwnd) -> bool {
    ed.edit_mode() == POSITION_PASTE
        || ed.tool() == PAINT_TOOL
        || corner_tool()
        || (window == ed.gl() && !ed.model_hover() && camera_placement(ed.tool()))
}

/// The pointer left a canvas: drop every hover highlight.
fn pointer_left(ed: Editor, window: Hwnd) {
    if ed.corner_hover() && window == ed.canvas() {
        ed.set_corner_hover(false);
        redraw_views();
    }
    if ed.edit_mode() == POSITION_PASTE && ed.paste_placed() {
        ed.clear_paste_placement();
        redraw_views();
    }
    if ed.tool() == PAINT_TOOL {
        // SAFETY: clears the paint preview on the editor thread, with no
        // editor borrow held.
        unsafe { clear_paint_hover() };
        redraw_views();
        show_status();
    }
    if window == ed.gl() && ed.model_hover() {
        ed.set_model_hover(false);
        redraw_views();
    }
}

/// A canvas lost capture or focus: end whatever gesture depended on it.
fn canvas_interrupted(ed: Editor, window: Hwnd, cause: Interruption) {
    cancel_sequence(ed);
    let model = window == ed.gl();
    let capture_changed = cause == Interruption::CaptureChanged;
    if model && section_capture_lost(window) {
        if !capture_changed && captured_window() == window {
            // SAFETY: takes no arguments and releases this thread's capture.
            unsafe { ReleaseCapture() };
        }
        redraw_views();
    }
    if model && (!capture_changed || walker_locked()) {
        stop_walker();
    }
    if ed.drag() != 0 {
        // SAFETY: cancels the gesture in progress on the editor thread,
        // with no editor borrow held.
        unsafe { abort_pointer() };
    }
    if !capture_changed {
        ed.set_chorded(false);
    }
}

fn canvas_key_up(ed: Editor, window: Hwnd, key: u64) {
    // SAFETY: steers the walk camera during input on the editor thread and
    // holds nothing from the scene afterwards.
    if window == ed.gl() && unsafe { walker_key(key as i32, false, GetTickCount64()) } {
        return;
    }
    if [VK_SHIFT as u64, VK_CONTROL as u64, KEY_S as u64].contains(&key) {
        update_pointer_modifiers();
    }
}

/// True while a drafting tool collects typed characters.
fn typing_target(ed: Editor) -> bool {
    if (ed.drag() == 1 && ed.tool() != SELECT_TOOL) || ed.chain() {
        return true;
    }
    // SAFETY: reads the CAD tool state on the editor thread.
    if unsafe { cad_length_entry() } {
        return true;
    }
    (run_drawing() || site_sketch()) && ed.has_sketch()
}

/// Add a typed character to the length of the wall, line or run in
/// progress.
fn canvas_char(ed: Editor, ch: u64) {
    let accepted = typing_target(ed)
        && !keydown(VK_CONTROL)
        && !keydown(VK_MENU)
        && is_length_char(ch, ed.typing())
        && ed.push_typed(ch as i8);
    if accepted {
        show_status();
    }
}

/// The interface supports display scales from 100% to 800%.
fn dpi_supported(dpi: i32) -> bool {
    (96..=768).contains(&dpi)
}

/// A plan zoom after the display scale changed by `ratio`.
fn rescaled_zoom(scale: f64, ratio: f64) -> f64 {
    clamp(scale * ratio, MIN_ZOOM, MAX_ZOOM)
}

/// The smallest size the main window can be dragged to: the design minimum
/// at this DPI, but never more than the monitor's work area.
fn minimum_track_size(dpi: i32, work: Option<tagRECT>) -> tagPOINT {
    let mut minimum = tagPOINT {
        x: MulDiv(MIN_DESKTOP_WIDTH, dpi, 96),
        y: MulDiv(MIN_DESKTOP_HEIGHT, dpi, 96),
    };
    if let Some(work) = work {
        minimum.x = minimum.x.min(work.right - work.left);
        minimum.y = minimum.y.min(work.bottom - work.top);
    }
    minimum
}

/// What to remember of a window placement: its restored frame, the DPI it
/// was measured at and whether it is, or will reopen, maximized.
fn saved_placement(placement: &tagWINDOWPLACEMENT, dpi: i32) -> SavedPlacement {
    let frame = Frame::of(placement.rcNormalPosition);
    SavedPlacement {
        x: frame.x,
        y: frame.y,
        width: frame.width,
        height: frame.height,
        dpi,
        // SW_SHOWMAXIMIZED, or WPF_RESTORETOMAXIMIZED while minimized.
        maximized: placement.showCmd == 3 || placement.flags & 2 != 0,
    }
}

/// Write the main window's placement to the preferences file.
fn save_position(ed: Editor, window: Hwnd) {
    let mut placement = tagWINDOWPLACEMENT {
        length: size_of::<tagWINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: a handle and a correctly sized local record for output.
    if unsafe { GetWindowPlacement(window, &raw mut placement) } == 0 {
        return;
    }
    ed.store_placement(saved_placement(&placement, ui_dpi()));
    save_preferences();
}

extern "C" fn replace_font(window: Hwnd, old: i64) -> i32 {
    if let Some(ed) = editor() {
        if window_font(window) == old as Handle {
            set_window_font(window, ed.font());
        }
    }
    1
}

/// Apply a new display scale: replace the font, resize the toolbar
/// buttons, keep the plan at its physical size and take the frame Windows
/// suggests.
fn resize_desktop(ed: Editor, window: Hwnd, dpi: i32, suggested: Option<tagRECT>) {
    let old_dpi = ui_dpi();
    if !dpi_supported(dpi) {
        return;
    }
    {
        // Moving and restyling the controls must not look like commands.
        let _sync = ed.hold_sync();
        ed.set_dpi(dpi);
        if dpi != old_dpi && !ed.status().is_null() {
            let font = desktop_font();
            if !font.is_null() {
                let previous = ed.font();
                ed.set_font(font);
                if !previous.is_null() {
                    // SAFETY: the callback is a plain function that takes
                    // the old font handle as its argument, and the old font
                    // is deleted only after every child has let go of it.
                    unsafe {
                        EnumChildWindows(window, replace_font, previous as i64);
                        DeleteObject(previous);
                    }
                }
            }
            let side = ui_px(30);
            set_bar_button_size(ed.camera_bar(), side);
            set_bar_button_size(ed.render_bar(), side);
            ed.scale_zooms(dpi as f64 / old_dpi as f64);
        }
        if let Some(frame) = suggested.map(Frame::of) {
            // SAFETY: a handle and plain coordinates, with
            // SWP_NOACTIVATE | SWP_NOZORDER and no insert-after window.
            unsafe {
                SetWindowPos(
                    window,
                    null_mut(),
                    frame.x,
                    frame.y,
                    frame.width,
                    frame.height,
                    16 | 4,
                );
            }
        }
    }
    if !desktop_available() || ed.status().is_null() {
        return;
    }
    layout_desktop();
    if !desktop_available() {
        return;
    }
    // SAFETY: moves the measure panel with its view on the live desktop's
    // thread, with no editor borrow held.
    unsafe { position_measure() };
    refresh_ui();
    // SAFETY: a handle and null regions, with
    // RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN.
    unsafe { RedrawWindow(window, null_mut(), null_mut(), 1 | 4 | 128) };
}

/// Create the controls of a new main window.
fn create_controls(ed: Editor) {
    let main = ed.main();
    let live = || desktop_available() && ed.main() == main;
    // SAFETY: a handle only. An unknown window reports the current DPI.
    ed.set_dpi(unsafe { window_dpi(main) });
    ed.set_font(desktop_font());
    // SAFETY: the main window is live, is being created on this thread and
    // has no menu yet.
    unsafe { install_main_menu() };
    if !live() {
        return;
    }
    // SAFETY: creates the toolbars as children of the live main window.
    unsafe { tools_init() };
    if !live() {
        return;
    }
    ed.set_render_bar(toolbar(ed, 0, &RENDER_BUTTONS));
    ed.set_camera_bar(toolbar(ed, 0, &CAMERA_BUTTONS));
    // SS_CENTERIMAGE | SS_LEFTNOWORDWRAP | SS_NOPREFIX | SS_ENDELLIPSIS
    ed.set_camera_title(child(ed, wide_str!("STATIC"), 512 | 12 | 128 | 16384, 0));
    // TCS_FOCUSNEVER | TCS_OWNERDRAWFIXED | TCS_FIXEDWIDTH | TCS_TOOLTIPS
    ed.set_tab(child(
        ed,
        wide_str!("SysTabControl32"),
        32768 | 8192 | 1024 | 16384,
        TABS,
    ));
    ed.set_view_list(child(ed, wide_str!("BUTTON"), 0, VIEW_TAB_PICKER));
    set_window_text(ed.view_list(), wide_str!("▾"));
    // SAFETY: a tooltip popup owned by the main window. The class is
    // static terminated text and it has no title, menu or creation data.
    // WS_POPUP | TTS_ALWAYSTIP at CW_USEDEFAULT.
    let tips = unsafe {
        CreateWindowExW(
            0,
            wide_ptr!("tooltips_class32"),
            null_mut(),
            2147483648 | 1,
            i32::MIN,
            i32::MIN,
            i32::MIN,
            i32::MIN,
            main,
            null_mut(),
            ed.instance(),
            null_mut(),
        )
    };
    // SAFETY: the tooltip, its parent and the button are this desktop's
    // windows, and the label is static terminated text.
    unsafe { control_tip(tips, main, ed.view_list(), wide_ptr!("Open views")) };
    // SAFETY: creates the view book for the live main window.
    unsafe { views_init() };
    if !live() {
        return;
    }
    // SAFETY: creates the docked panels for the live main window.
    unsafe { dock_init() };
    if !live() {
        return;
    }
    // WS_CLIPCHILDREN for the plan, WS_CLIPSIBLINGS for the model.
    ed.set_canvas(child(ed, wide_str!("ArchitectCanvas"), 33554432, 0));
    ed.set_gl(child(ed, wide_str!("ArchitectCanvas"), 67108864, 0));
    show_window(ed.gl(), false);
    // CCS_NORESIZE | CCS_NOPARENTALIGN | CCS_NODIVIDER | SBT_TOOLTIPS
    ed.set_status(child(
        ed,
        wide_str!("msctls_statusbar32"),
        4 | 8 | 64 | 2048,
        0,
    ));
    // SAFETY: the status field was just set to a new live status bar,
    // during control creation on the editor thread.
    unsafe { attach_status() };
    // SAFETY: applies the current theme to the new controls.
    unsafe { theme_update() };
    if !live() {
        return;
    }
    layout_desktop();
    rebuild();
    if !live() {
        return;
    }
    // SAFETY: frames the drawing in the new plan view. The drawing is read
    // without keeping a borrow.
    unsafe { fit_plan() };
    // SAFETY: handles and plain values. The recovery timer posts to the
    // window and has no callback.
    unsafe {
        DragAcceptFiles(main, 1);
        SetTimer(main, TIMER_RECOVERY, 60000, None);
    }
}

/// A WM_NOTIFY from a child control.
#[derive(Copy, Clone)]
struct Notification<'m> {
    header: Lent<'m, tagNMHDR>,
    sender: Hwnd,
    code: u32,
}

/// A main window message, reduced to what the desktop acts on. Records
/// lent by Windows stay behind `Lent`, and a null one decodes as None.
#[derive(Copy, Clone)]
enum MainMessage<'m> {
    Create,
    Destroy,
    Close,
    Resized {
        minimized: bool,
    },
    FocusGained,
    AppActivation {
        active: bool,
    },
    MinimumSize(Option<Lent<'m, tagMINMAXINFO>>),
    DrawItem(Option<Lent<'m, tagDRAWITEMSTRUCT>>),
    CopyData {
        sender: Hwnd,
        request: Option<Lent<'m, tagCOPYDATASTRUCT>>,
    },
    Notify(Option<Notification<'m>>),
    Command(i32),
    Timer(u64),
    MenuOpening {
        menu: Handle,
        window_menu: bool,
    },
    MenuSelect {
        menu: Handle,
        item: i32,
        flags: i32,
    },
    MenuLoopEntered,
    MenuLoopExited,
    FilesDropped(Handle),
    DpiChanged {
        dpi: i32,
        suggested: Option<tagRECT>,
    },
    WorkspaceClose(Hwnd),
    BarsRearranged,
    Other,
}

impl<'m> MainMessage<'m> {
    /// # Safety
    /// `msg`, `wp` and `lp` are the unmodified arguments of a message that
    /// Windows is delivering to the main window, and `delivery` does not
    /// outlive that window procedure call.
    unsafe fn decode(delivery: &'m Delivery, msg: u32, wp: u64, lp: i64) -> Self {
        match msg {
            WM_CREATE => Self::Create,
            WM_DESTROY => Self::Destroy,
            WM_CLOSE => Self::Close,
            // SIZE_MINIMIZED
            WM_SIZE => Self::Resized { minimized: wp == 1 },
            WM_SETFOCUS => Self::FocusGained,
            WM_ACTIVATEAPP => Self::AppActivation { active: wp != 0 },
            // SAFETY: for each of these messages `lp` is null or the
            // record named in the variant, lent for this delivery.
            WM_GETMINMAXINFO => Self::MinimumSize(unsafe { Lent::new(delivery, lp) }),
            // SAFETY: as above.
            WM_DRAWITEM => Self::DrawItem(unsafe { Lent::new(delivery, lp) }),
            WM_COPYDATA => Self::CopyData {
                sender: wp as Hwnd,
                // SAFETY: as above.
                request: unsafe { Lent::new(delivery, lp) },
            },
            WM_NOTIFY => {
                // SAFETY: as above.
                let header: Option<Lent<'m, tagNMHDR>> = unsafe { Lent::new(delivery, lp) };
                Self::Notify(header.map(|header| Notification {
                    header,
                    sender: header.sender(),
                    code: header.code(),
                }))
            }
            WM_COMMAND => Self::Command(low_word(wp) as i32),
            WM_TIMER => Self::Timer(wp),
            WM_INITMENUPOPUP => Self::MenuOpening {
                menu: wp as Handle,
                window_menu: high_word(lp as u64) != 0,
            },
            WM_MENUSELECT => Self::MenuSelect {
                menu: lp as Handle,
                item: low_word(wp) as i32,
                flags: high_word(wp) as i32,
            },
            WM_ENTERMENULOOP => Self::MenuLoopEntered,
            WM_EXITMENULOOP => Self::MenuLoopExited,
            WM_DROPFILES => Self::FilesDropped(wp as Handle),
            WM_DPICHANGED => {
                // SAFETY: as above, for the suggested window rectangle.
                let suggested: Option<Lent<'m, tagRECT>> = unsafe { Lent::new(delivery, lp) };
                Self::DpiChanged {
                    dpi: high_word(wp) as i32,
                    suggested: suggested.map(|rect| rect.read()),
                }
            }
            WORKSPACE_CLOSE => Self::WorkspaceClose(wp as Hwnd),
            BAR_REARRANGE => Self::BarsRearranged,
            _ => Self::Other,
        }
    }

    /// No document, selection, tool or layout changes while painting,
    /// substituting a preview or calling a VR driver.
    fn waits_while_busy(self) -> bool {
        matches!(
            self,
            Self::Resized { .. }
                | Self::FocusGained
                | Self::Close
                | Self::AppActivation { .. }
                | Self::DrawItem(_)
                | Self::Notify(_)
                | Self::Command(_)
                | Self::Timer(_)
                | Self::MenuOpening { .. }
                | Self::MenuSelect { .. }
                | Self::MenuLoopEntered
                | Self::MenuLoopExited
                | Self::DpiChanged { .. }
                | Self::WorkspaceClose(_)
                | Self::BarsRearranged
        )
    }
}

/// # Safety
/// Windows calls this with a message for the main window. The arguments
/// are decoded and passed on unchanged, so a record behind `lp` is the one
/// Windows lends for this delivery.
unsafe extern "C" fn main_proc(h: Hwnd, msg: u32, wp: u64, lp: i64) -> i64 {
    let ed = if desktop_available() { editor() } else { None };
    let Some(ed) = ed else {
        // SAFETY: the unmodified message goes to the default procedure.
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    };
    let delivery = Delivery;
    // SAFETY: these are the arguments Windows passed for this delivery,
    // and `delivery` is dropped before this call returns.
    let message = unsafe { MainMessage::decode(&delivery, msg, wp, lp) };
    if editor_busy() {
        // Preferences holds the editor guard for the entire dialog. Only the
        // updater may respond here, without editing or closing the drawing.
        if preferences_active() && DESKTOP_PHASE.get() == Phase::Running {
            match message {
                MainMessage::Command(CHECK_UPDATES) => {
                    manual_update(ed);
                    return 0;
                }
                MainMessage::Timer(TIMER_UPDATES) => {
                    update_timer(ed, h);
                    return 0;
                }
                _ => {}
            }
        }
        if let MainMessage::FilesDropped(files) = message {
            // SAFETY: this WM_DROPFILES owns its drop handle, and nothing
            // else will release it.
            unsafe { DragFinish(files) };
            return 0;
        }
        if message.waits_while_busy() {
            return 0;
        }
    }
    match main_message(ed, h, message) {
        Some(result) => result,
        // SAFETY: the unmodified message goes to the default procedure.
        None => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

/// Handle a decoded main window message. None leaves it to the default
/// window procedure.
fn main_message(ed: Editor, window: Hwnd, message: MainMessage<'_>) -> Option<i64> {
    match message {
        MainMessage::Create => {
            ed.set_main(window);
            create_controls(ed);
            Some(0)
        }
        MainMessage::CopyData { sender, request } => {
            let request = request.map_or(null_mut(), |request| request.as_ptr());
            // SAFETY: the request is null or the record lent with this
            // WM_COPYDATA, whose data stays readable while it is handled.
            let accepted = unsafe { request_drawing(sender, request) };
            Some(accepted as i64)
        }
        MainMessage::BarsRearranged => {
            layout_desktop();
            refresh_ui();
            Some(0)
        }
        MainMessage::WorkspaceClose(editor_window) => {
            // SAFETY: closes a workspace editor by its handle on the live
            // desktop's thread. A stale handle matches no editor.
            unsafe { workspace_close(editor_window) };
            Some(0)
        }
        MainMessage::MenuOpening { menu, window_menu } => {
            // SAFETY: fills the menu Windows is about to show. Only its
            // handle is passed, and no editor borrow is held.
            let filled = !window_menu && unsafe { main_menu_popup(menu, shortcut_context()) };
            filled.then_some(0)
        }
        MainMessage::Resized { minimized } => {
            if !minimized {
                layout_desktop();
            }
            Some(0)
        }
        MainMessage::DpiChanged { dpi, suggested } => {
            resize_desktop(ed, window, dpi, suggested);
            Some(0)
        }
        MainMessage::MinimumSize(info) => {
            if let Some(info) = info {
                let dpi = if ed.main().is_null() {
                    // SAFETY: a handle only, before the window is stored.
                    unsafe { window_dpi(window) }
                } else {
                    ui_dpi()
                };
                info.set_minimum_track_size(minimum_track_size(dpi, work_area(window)));
            }
            Some(0)
        }
        MainMessage::FocusGained => {
            if !ed.canvas().is_null() {
                set_focus(if ed.view() == PLAN_VIEW {
                    ed.canvas()
                } else {
                    ed.gl()
                });
            }
            Some(0)
        }
        MainMessage::Command(command) => {
            if ed.sync() {
                return Some(0);
            }
            if command < SELECT_TOOL {
                return None;
            }
            run_command(command);
            Some(0)
        }
        MainMessage::DrawItem(item) => {
            let item = item.filter(|item| item.control() == ed.tab())?;
            // SAFETY: the owner draw record and its device context are
            // lent by the tab control for this delivery.
            unsafe { draw_view_tab(item.as_ptr()) };
            Some(1)
        }
        MainMessage::Notify(notification) => control_notification(ed, notification),
        MainMessage::MenuLoopEntered => {
            stop_walker();
            None
        }
        MainMessage::MenuSelect { menu, item, flags } => {
            // MF_POPUP | MF_SEPARATOR | MF_SYSMENU have no command to
            // describe.
            // SAFETY: describes a command of the menu being tracked. Only
            // its handle is passed, and no editor borrow is held.
            let described = !menu.is_null()
                && flags & (16 | 2048 | 8192) == 0
                && unsafe { menu_help(menu, item, shortcut_context()) };
            if !described {
                show_status();
            }
            Some(0)
        }
        MainMessage::MenuLoopExited => {
            show_status();
            None
        }
        MainMessage::Timer(id) => {
            timer_elapsed(ed, window, id);
            Some(0)
        }
        MainMessage::AppActivation { active } => {
            if !active {
                app_deactivated(ed);
            }
            None
        }
        MainMessage::FilesDropped(files) => {
            // SAFETY: this WM_DROPFILES owns its drop handle. The path is
            // copied out before the handle is released, exactly once.
            let path = unsafe {
                let path = drawing_from_drop(files);
                DragFinish(files);
                path
            };
            match path {
                Some(path) => {
                    open_drawing(&path);
                }
                None => status_text(
                    ed,
                    wide_str!(
                        "Drop a .house, .plan, .caproj, .json, .dxf, .dwg or .ifc drawing to open it."
                    ),
                ),
            }
            Some(0)
        }
        MainMessage::Close => {
            close_desktop(ed, window, None);
            Some(0)
        }
        MainMessage::Destroy => {
            // SAFETY: both release resources the editor thread owns, and
            // PostQuitMessage takes a plain exit code.
            unsafe {
                clear_paint_hover();
                dispose_menu_icons();
                PostQuitMessage(0);
            }
            Some(0)
        }
        MainMessage::Other => None,
    }
}

/// Offer a notification to the view tabs and the toolbars, then handle a
/// change of the selected view tab. None leaves it to the default
/// procedure.
fn control_notification(ed: Editor, notification: Option<Notification<'_>>) -> Option<i64> {
    if let Some(notification) = notification {
        let header = notification.header.as_ptr();
        // SAFETY: the notification is lent for this delivery and sized by
        // its sender for its code, including a writable tooltip record.
        if unsafe { view_tip(header) } {
            return Some(0);
        }
        // SAFETY: as for the view tabs.
        if unsafe { tools_notify(header) } {
            return Some(0);
        }
    }
    if ed.sync() {
        return Some(0);
    }
    let notification = notification.filter(|n| n.code == TCN_SELCHANGE)?;
    let tab = ed.tab();
    if notification.sender == tab && desktop_available() {
        // SAFETY: `tab` is the tab control this desktop created, and the
        // message carries no pointer.
        let selected = unsafe { SendMessageW(tab, TCM_GETCURSEL, 0, 0) } as i32;
        // SAFETY: shows the selected view on the live desktop's thread.
        // The library checks the index, and no editor borrow is held.
        unsafe { view_select(selected) };
    }
    Some(0)
}

/// A library routine driven by one of the main window's timers.
#[derive(Copy, Clone)]
enum TimerOwner {
    /// Takes the current tick count.
    Clock(unsafe extern "C" fn(u64)),
    Plain(unsafe extern "C" fn()),
}

fn timer_owner(id: u64) -> Option<TimerOwner> {
    Some(match id {
        TIMER_WALKER => TimerOwner::Clock(walker_tick),
        TIMER_SUN => TimerOwner::Clock(solar_tick),
        TIMER_WALKTHROUGH => TimerOwner::Clock(walk_tick),
        TIMER_RECORDING => TimerOwner::Clock(recording_clock),
        TIMER_NAVIGATION => TimerOwner::Clock(nav_tick),
        TIMER_PREVIEW => TimerOwner::Plain(preview_timer),
        TIMER_HEADSET => TimerOwner::Plain(vr_tick),
        _ => return None,
    })
}

// Only the UI thread remembers which window requested a result. Workers own
// their data and never touch a window or the editor.
#[derive(Clone, Copy)]
enum CheckSource {
    Startup,
    Daily,
    Manual(Hwnd),
}

impl CheckSource {
    fn enabled(self, ed: Editor) -> bool {
        match self {
            Self::Startup => ed.pref_option(c"checkUpdatesOnStartup", true),
            Self::Daily => ed.pref_option(c"checkForUpdates", true),
            Self::Manual(_) => true,
        }
    }
}

#[derive(Default)]
enum UpdateState {
    #[default]
    Idle,
    Waiting(CheckSource),
    Checking(
        CheckSource,
        std::thread::JoinHandle<Option<updates::CheckResult>>,
    ),
    Downloading(std::thread::JoinHandle<Option<updates::Installer>>),
}

thread_local! {
    static UPDATE_STATE: Cell<UpdateState> = const { Cell::new(UpdateState::Idle) };
}

fn schedule_update(window: Hwnd, state: UpdateState, delay: u32) {
    if DESKTOP_PHASE.get() == Phase::Running {
        UPDATE_STATE.set(state);
        // SAFETY: the main window owns the timer. No pointers or callbacks.
        unsafe { SetTimer(window, TIMER_UPDATES, delay, None) };
    }
}

fn schedule_daily_update(ed: Editor) {
    // Preferences may still be previewing unsaved choices. Its command
    // handler schedules the next check once OK or Cancel has taken effect.
    if input_ready() && CheckSource::Daily.enabled(ed) {
        schedule_update(
            ed.main(),
            UpdateState::Waiting(CheckSource::Daily),
            86_400_000,
        );
    }
}

fn start_update_job<T: Send + 'static>(
    ed: Editor,
    work: impl FnOnce() -> Option<T> + Send + 'static,
    state: impl FnOnce(std::thread::JoinHandle<Option<T>>) -> UpdateState,
) {
    match std::thread::Builder::new()
        .name("HomeCraft update".into())
        .spawn(work)
    {
        Ok(worker) => schedule_update(ed.main(), state(worker), 250),
        Err(_) => {
            schedule_daily_update(ed);
            show_status();
            show_notice(wide_str!(
                "Windows could not start the HomeCraft update check or download."
            ));
        }
    }
}

fn manual_update(ed: Editor) {
    // SAFETY: used only for comparison while polling, never dereferenced.
    let source = CheckSource::Manual(unsafe { GetActiveWindow() });
    match UPDATE_STATE.take() {
        job @ UpdateState::Downloading(_) => {
            UPDATE_STATE.set(job);
            show_notice(wide_str!("A HomeCraft update is already downloading."));
            return;
        }
        // Reuse a startup or daily check that is already in flight.
        UpdateState::Checking(_, worker) => UPDATE_STATE.set(UpdateState::Checking(source, worker)),
        _ => schedule_update(ed.main(), UpdateState::Waiting(source), 50),
    }
    status_text(ed, wide_str!("Checking for HomeCraft updates..."));
}

fn update_timer(ed: Editor, window: Hwnd) {
    if DESKTOP_PHASE.get() != Phase::Running || !captured_window().is_null() {
        return;
    }
    // SAFETY: these queries refer to this thread's active window.
    let active = unsafe { GetActiveWindow() };
    let state = UPDATE_STATE.take();
    // Only a manual check may show its result inside Preferences. Always wait
    // for the main window before running the normal save and close sequence.
    let requested_here = matches!(&state,
        UpdateState::Waiting(CheckSource::Manual(owner))
        | UpdateState::Checking(CheckSource::Manual(owner), _) if *owner == active
    );
    if editor_busy() && (!requested_here || active == window) {
        UPDATE_STATE.set(state);
        return;
    }
    if active.is_null()
        || (active != window && !requested_here)
        || unsafe { IsWindowEnabled(active) == 0 || IsIconic(active) != 0 }
    {
        // Retry a due daily check soon after the user returns.
        schedule_update(window, state, 1000);
        return;
    }
    let ready = match &state {
        UpdateState::Checking(_, worker) => worker.is_finished(),
        UpdateState::Downloading(worker) => worker.is_finished(),
        _ => true,
    };
    if !ready {
        UPDATE_STATE.set(state);
        return;
    }
    stop_timer(window, TIMER_UPDATES);
    match state {
        UpdateState::Idle => return,
        UpdateState::Waiting(source) if source.enabled(ed) => {
            start_update_job(ed, updates::check, |worker| {
                UpdateState::Checking(source, worker)
            });
            return;
        }
        UpdateState::Checking(source, worker) if source.enabled(ed) => {
            let manual = matches!(source, CheckSource::Manual(_));
            if manual {
                show_status();
            }
            match worker.join().ok().flatten() {
                Some(updates::CheckResult::Available(update)) => {
                    let mut prompt = update.offer(active != window);
                    // SAFETY: the strings outlive the modal Yes/No prompt. Default to No.
                    let yes = unsafe {
                        native_prompt(window, prompt.as_mut_ptr(), wide_ptr!("HomeCraft Update"), 4 | 64 | 256)
                    } == 6;
                    if yes && DESKTOP_PHASE.get() == Phase::Running {
                        status_text(ed, wide_str!("Downloading the HomeCraft update..."));
                        start_update_job(ed, move || update.download(), UpdateState::Downloading);
                        return;
                    }
                }
                Some(updates::CheckResult::Current) if manual => {
                    show_notice(wide_str!("HomeCraft is up to date."));
                }
                None if manual => show_notice(wide_str!(
                    "HomeCraft could not check for updates. Check your internet connection and try again."
                )),
                _ => {}
            }
        }
        UpdateState::Downloading(worker) => {
            show_status();
            if let Some(setup) = worker.join().ok().flatten() {
                schedule_daily_update(ed);
                close_desktop(ed, window, Some(setup));
                return;
            }
            show_notice(wide_str!("HomeCraft could not download or verify the update. No changes were made. Use Check for Updates to try again."));
        }
        _ => {}
    }
    schedule_daily_update(ed);
}

/// Run the owner of a main window timer.
fn timer_elapsed(ed: Editor, window: Hwnd, id: u64) {
    let now = GetTickCount64();
    match id {
        TIMER_SEQUENCE => {
            let pending = SEQUENCE.get();
            if now < pending.expires {
                return;
            }
            cancel_sequence(ed);
            if pending.fallback != 0
                && ed.view() == pending.view
                && ed.drag() == 0
                && input_ready()
                && [ed.main(), ed.canvas(), ed.gl()].contains(&focused_window())
                && !walker_view()
            {
                run_command(pending.fallback);
            }
        }
        TIMER_UPDATES => update_timer(ed, window),
        TIMER_PREFERENCES => {
            // The timer only delays a save, so it runs once.
            stop_timer(window, TIMER_PREFERENCES);
            save_preferences();
        }
        TIMER_RECOVERY => {
            if !update_recovery(now, false) {
                auto_save_failed(ed);
            }
        }
        _ => match timer_owner(id) {
            // SAFETY: the owner runs on the live desktop's thread with a
            // plain time, and no editor borrow is held across it.
            Some(TimerOwner::Clock(tick)) => unsafe { tick(now) },
            // SAFETY: as above, without an argument.
            Some(TimerOwner::Plain(tick)) => unsafe { tick() },
            None => {}
        },
    }
}

/// Write the preferences file. False if it could not be written.
fn save_preferences() -> bool {
    if !on_editor_thread() {
        return false;
    }
    // SAFETY: writes the live preferences to disk on the editor thread.
    unsafe { preferences_save() }
}

/// Write recovery data if it is due, or at once when the application
/// loses the foreground. False if the write failed.
fn update_recovery(now: u64, blur: bool) -> bool {
    if !on_editor_thread() {
        return true;
    }
    // SAFETY: writes the recovery file from the live drawing on the editor
    // thread. The drawing is read without keeping a borrow.
    unsafe { recovery_update(now, blur) }
}

/// Another application came to the front: let go of the pointer and save
/// recovery data now.
fn app_deactivated(ed: Editor) {
    stop_walker();
    // SAFETY: cancels the gesture in progress on the editor thread, with
    // no editor borrow held.
    unsafe { abort_pointer() };
    if !update_recovery(GetTickCount64(), true) {
        auto_save_failed(ed);
    }
}

/// Close the desktop if the drawing can be closed. Save prompts dispatch
/// nested messages. A second WM_CLOSE cannot dispose the windows while the
/// first is still using them.
fn close_desktop(ed: Editor, window: Hwnd, setup: Option<updates::Installer>) {
    if DESKTOP_PHASE.get() != Phase::Running {
        return;
    }
    DESKTOP_PHASE.with(|phase| {
        let _closing = TemporaryCell::new(phase, Phase::Closing);
        // SAFETY: the live desktop asks about unsaved work on its own
        // thread, with no editor borrow held across the prompt.
        if !unsafe { prepare_to_close_drawing() } {
            return;
        }
        if !on_editor_thread() || phase.get() != Phase::Closing {
            return;
        }
        // Do not launch Setup until the normal save and cancel checks pass.
        if let Some(setup) = setup {
            if !setup.launch() {
                show_notice(wide_str!(
                    "Windows could not start the HomeCraft installer. HomeCraft will stay open."
                ));
                return;
            }
        }
        save_position(ed, window);
        // SAFETY: the desktop is closing on its own thread and nothing
        // borrowed from the editor is held. Recovery data is discarded and
        // its timer stopped, input, recording, toolbars, panels and views
        // are released in that order, and the window is destroyed last.
        // Only handles and plain values are passed.
        unsafe {
            recovery_close(true);
            KillTimer(window, TIMER_RECOVERY);
            KillTimer(window, TIMER_UPDATES);
            stop_navigation_input();
            recording_finish();
            tools_dispose();
            dock_dispose();
            views_dispose();
            release_gl();
            DestroyWindow(window);
        }
    });
}

/// Host text copied for the duration of startup. Always terminated.
struct HostText(Vec<u16>);

impl HostText {
    /// # Safety
    /// `text` is null or a readable terminated string.
    unsafe fn copy(text: *const u16) -> Option<Self> {
        if text.is_null() {
            return None;
        }
        // SAFETY: the caller's string is readable up to its terminator.
        let units = unsafe { std::slice::from_raw_parts(text, wcslen(text.cast_mut())) };
        let mut owned = Vec::with_capacity(units.len() + 1);
        owned.extend_from_slice(units);
        owned.push(0);
        Some(Self(owned))
    }

    /// The text without its terminator.
    fn units(&self) -> &[u16] {
        &self.0[..self.0.len() - 1]
    }

    /// Read-only pointer for APIs whose declaration omits const.
    fn as_ptr(&self) -> *mut u16 {
        self.0.as_ptr().cast_mut()
    }
}

fn text_ptr(text: Option<&HostText>) -> *mut u16 {
    text.map_or(null_mut(), HostText::as_ptr)
}

/// # Safety
/// Called once by the host on the thread that will own the desktop, with
/// a process instance handle and null or terminated strings. The editor
/// record must be zero-initialized storage that only this thread uses.
#[no_mangle]
pub unsafe extern "C" fn desktop_init(
    instance: *mut c_void,
    window_class: *mut u16,
    local: *mut u16,
    roaming: *mut u16,
) -> bool {
    // SAFETY: the host provides the zeroed editor record for the whole
    // process and keeps its own use of it to this thread.
    if !unsafe { bind_editor_thread() } || DESKTOP_PHASE.get() != Phase::New {
        return false;
    }
    let Some(ed) = editor() else {
        return false;
    };
    DESKTOP_PHASE.set(Phase::Starting);
    // SAFETY: the host lends null or terminated strings for this call.
    // They are copied here, before any library code can run.
    let (class, local, roaming) = unsafe {
        (
            HostText::copy(window_class),
            HostText::copy(local),
            HostText::copy(roaming),
        )
    };
    if !init_desktop(
        ed,
        instance,
        class.as_ref(),
        local.as_ref(),
        roaming.as_ref(),
    ) {
        DESKTOP_PHASE.set(Phase::Disposing);
        dispose_desktop(ed);
        DESKTOP_PHASE.set(Phase::Closed);
        return false;
    }
    DESKTOP_PHASE.set(Phase::Running);
    true
}

/// Load the catalog, preferences and first drawing, then register the
/// canvas and main window classes. False if any of that fails.
fn init_desktop(
    ed: Editor,
    instance: Handle,
    class: Option<&HostText>,
    local: Option<&HostText>,
    roaming: Option<&HostText>,
) -> bool {
    ed.begin_startup(instance);
    let mut init = tagINITCOMMONCONTROLSEX {
        dwSize: size_of::<tagINITCOMMONCONTROLSEX>() as u32,
        dwICC: 255 | 256,
    };
    // SAFETY: a correctly sized local request for the standard classes.
    unsafe { InitCommonControlsEx(&raw mut init) };
    ed.load_library();
    ed.store_roaming(roaming.map(HostText::units));
    // SAFETY: both folders are null or owned terminated copies that
    // outlive the calls, and the editor record is only used on this
    // thread while it starts.
    unsafe {
        recovery_init(text_ptr(local), text_ptr(roaming));
        preferences_init(text_ptr(local));
    }
    // SAFETY: the starting desktop owns the catalog just loaded and an
    // empty document.
    if !unsafe { initial_drawing() } {
        return false;
    }
    let mut class_info = tagWNDCLASSW {
        hInstance: instance,
        hCursor: SystemCursor::Arrow.load(),
        lpszClassName: wide_ptr!("ArchitectCanvas"),
        // CS_DBLCLKS | CS_OWNDC
        style: 8 | 32,
        lpfnWndProc: Some(canvas_proc),
        ..Default::default()
    };
    // SAFETY: a complete local class description with a static name and a
    // window procedure that lives for the whole process.
    if unsafe { RegisterClassW(&raw mut class_info) } == 0 {
        return false;
    }
    class_info.lpszClassName = text_ptr(class);
    class_info.lpfnWndProc = Some(main_proc);
    class_info.style = 0;
    // SAFETY: COLOR_BTNFACE and the shared HomeCraft icon from this module.
    unsafe {
        class_info.hbrBackground = GetSysColorBrush(15);
        class_info.hIcon = LoadIconW(instance, 104usize as *mut u16);
    }
    // SAFETY: as for the canvas class. The name is null or an owned
    // terminated copy that Windows copies during the call.
    if unsafe { RegisterClassW(&raw mut class_info) } == 0 {
        // SAFETY: the class name is static terminated text.
        unsafe { UnregisterClassW(wide_ptr!("ArchitectCanvas"), instance) };
        return false;
    }
    true
}

/// # Safety
/// `path` is null or a readable terminated string.
#[no_mangle]
pub unsafe extern "C" fn desktop_start(path: *mut u16) {
    if path.is_null() || !input_ready() {
        return;
    }
    // SAFETY: the host lends a terminated string, which is copied here
    // before any prompt can run.
    let path = unsafe { DrawingPath::from_native(path) }.unwrap_or_default();
    start_desktop(&path);
}

/// Open the drawing named on the command line, or else the last one if the
/// user asked for that, then offer any recovered work.
fn start_desktop(path: &DrawingPath) {
    let Some(ed) = editor() else {
        return;
    };
    let opened = open_drawing(path);
    if !input_ready() {
        return;
    }
    if !opened && ed.pref_is(c"startup", c"last") {
        // SAFETY: the preferences are live on this thread and the path is
        // copied out of them before it is returned.
        let last = unsafe { recent_drawing(0) };
        if let Some(last) = last.filter(|last| !last.matches(path) && last.exists()) {
            open_drawing(&last);
            if !input_ready() {
                return;
            }
        }
    }
    // SAFETY: a modal dialog on the running desktop's thread, with no
    // editor borrow held across it.
    unsafe { recovery_dialog(true) };
    if input_ready() {
        updates::clear_installer_on_startup();
        if CheckSource::Startup.enabled(ed) {
            schedule_update(ed.main(), UpdateState::Waiting(CheckSource::Startup), 3000);
        } else {
            schedule_daily_update(ed);
        }
    }
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn desktop_requests() {
    open_requested_drawings();
}

/// Open the drawings other instances forwarded, unless a dialog or a drag
/// is in the way.
fn open_requested_drawings() {
    let Some(ed) = editor() else {
        return;
    };
    // SAFETY: a handle only. A stale handle reports a disabled window.
    let idle = || unsafe { IsWindowEnabled(ed.main()) } != 0 && captured_window().is_null();
    while input_ready() && idle() {
        let Some(path) = take_drawing() else {
            break;
        };
        if !path.matches(&ed.current_path()) {
            open_drawing(&path);
        }
    }
}

/// # Safety
/// Call on the editor thread. On any other thread, or unless the desktop
/// is running and idle, this does nothing.
#[no_mangle]
pub unsafe extern "C" fn desktop_dispose() {
    if !input_ready() {
        return;
    }
    let Some(ed) = editor() else {
        return;
    };
    DESKTOP_PHASE.set(Phase::Disposing);
    dispose_desktop(ed);
    DESKTOP_PHASE.set(Phase::Closed);
}

/// Release everything the editor owns. The same path handles partial
/// startup and normal shutdown. Join the preview worker and stop the viewer
/// before freeing graphics or catalog data.
fn dispose_desktop(ed: Editor) {
    // SAFETY: the desktop is disposing on its own thread, so window
    // procedures no longer reach the editor and nothing here holds a
    // borrow of it. Each call releases a resource the editor owns and
    // accepts one that was never created.
    unsafe {
        stop_navigation_input();
        preview_stop();
        vr_stop();
    }
    release_gl();
    clear_walk_world();
    clear_drawing_requests();
    // SAFETY: as above, for the cached faces and the render settings.
    unsafe {
        release_editor_faces();
        render_reset();
    }
    dispose_plots();
    clear_plant_models();
    reset_plant_search();
    // SAFETY: as above.
    unsafe { clear_room_references() };
    clear_plan_pictures();
    ed.release_document();
    // SAFETY: as above.
    unsafe { reset_variant() };
    reset_tool_history();
    // SAFETY: as above.
    unsafe { clear_camera() };
    ed.free_preferences();
    // SAFETY: as above, for the theme's brushes and fonts.
    unsafe { theme_dispose() };
    ed.free_templates();
    ed.free_catalog();
    ed.free_library();
    ed.free_preview_member();
    // SAFETY: as above, for the clipboard copy and the walk draft.
    unsafe {
        clear_clipboard();
        discard_walk_draft();
    }
    ed.free_cad_points();
    let font = ed.take_font();
    if !font.is_null() {
        // SAFETY: the editor owned this font and no longer refers to it.
        unsafe { DeleteObject(font) };
    }
}
