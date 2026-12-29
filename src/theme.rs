//! Colors, dialogs, reports and dialog layout for the desktop interface.
//!
//! Windows can call back into this file from almost every call it makes
//! to a window. The window calls live in one module with plain arguments,
//! records lent with a message are copied one field at a time, and no
//! view of the preferences is open while Windows is in control.
#![deny(unsafe_op_in_unsafe_fn)]

use crate::*;
use std::ffi::{CStr, CString};

/// The window, drawing and settings calls used in this file.
///
/// Windows looks every handle up in its own tables, so a window that has
/// closed only makes a call fail. Each safe function passes plain numbers,
/// or storage that it keeps in place until the synchronous call returns.
/// Nearly all of them can dispatch messages back into the editor. Callers
/// hold no view of the preferences and no RefCell borrow across one, and
/// look a child window up again before the next step that needs it.
mod windowing {
    use super::*;
    use std::ptr::NonNull;

    /// UTF-16 text that holds a terminator, so a call that is given only
    /// its address stops inside the borrowed units.
    #[derive(Clone, Copy)]
    pub(super) struct WideText<'a>(&'a [u16]);

    impl<'a> WideText<'a> {
        pub(super) fn new(units: &'a [u16]) -> Option<Self> {
            units.contains(&0).then_some(Self(units))
        }

        /// Borrow a string from a native caller. Null is an empty one.
        ///
        /// # Safety
        /// The pointer is null or names a terminated string, which stays
        /// readable and unchanged while the result is in use.
        pub(super) unsafe fn lent(text: *const u16) -> Self {
            if text.is_null() {
                return Self(&[0]);
            }
            // SAFETY: the caller vouches for the string and its terminator.
            unsafe {
                let count = wide_units(text).len();
                Self(std::slice::from_raw_parts(text, count + 1))
            }
        }

        /// For parameters that Windows declares writable but only reads.
        pub(super) fn input(self) -> *mut u16 {
            self.0.as_ptr().cast_mut()
        }

        pub(super) fn address(self) -> i64 {
            self.0.as_ptr().expose_provenance() as i64
        }
    }

    /// A handle that Windows packed into a message parameter.
    pub(super) fn handle(value: i64) -> *mut c_void {
        std::ptr::without_provenance_mut(value as usize)
    }

    /// The address of a local record, as a message parameter carries it.
    pub(super) fn record_address<T>(record: &mut T) -> i64 {
        std::ptr::from_mut(record).expose_provenance() as i64
    }

    /// A message that Windows defines for every class of window, or that
    /// this editor defines for its own. It carries only numbers.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Ask {
        Redraw(bool),
        Font,
        SetFont(i64),
        /// Press one button of a dialog, named by its number and handle.
        Press(i32, Window),
        LimitText(u16),
        /// Select all of the text in an edit control.
        SelectText,
        TextChanged,
        MarkText(bool),
        ClearChoices,
        Choose(i32),
        ChoiceIndex,
        ChoicesOpen,
        ChoiceTag(i64),
        TagChoice(i64, i64),
        /// Finish the cell edit with this ticket, because of this key.
        FinishCell(u64, i64),
    }

    impl Ask {
        pub(super) fn parts(self) -> (u32, u64, i64) {
            match self {
                Self::Redraw(on) => (11, u64::from(on), 0),
                Self::Font => (49, 0, 0),
                Self::SetFont(font) => (48, font as u64, 0),
                Self::Press(id, button) => (273, id as u64, button.number()),
                Self::LimitText(units) => (197, u64::from(units), 0),
                Self::SelectText => (177, 0, -1),
                Self::TextChanged => (184, 0, 0),
                Self::MarkText(changed) => (185, u64::from(changed), 0),
                Self::ClearChoices => (331, 0, 0),
                Self::Choose(index) => (334, index as u64, 0),
                Self::ChoiceIndex => (327, 0, 0),
                Self::ChoicesOpen => (343, 0, 0),
                Self::ChoiceTag(index) => (336, index as u64, 0),
                Self::TagChoice(index, tag) => (337, index as u64, tag),
                Self::FinishCell(key, ticket) => (REPORT_FINISH, key, ticket),
            }
        }
    }

    /// Where a control copies one terminated string.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Put {
        Choice,
        FirstChoice,
        ListRow,
        /// Replace the selected text in an edit control.
        Insertion,
    }

    /// The standard controls that this file treats differently.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Class {
        Tree,
        Report,
        Toolbar,
        StatusBar,
        Tabs,
        Slider,
        Text,
        List,
        Button,
        Choice,
        Other,
    }

    impl Class {
        pub(super) fn named(name: &[u16]) -> Self {
            [
                ("SysTreeView32", Self::Tree),
                ("SysListView32", Self::Report),
                ("ToolbarWindow32", Self::Toolbar),
                ("msctls_statusbar32", Self::StatusBar),
                ("SysTabControl32", Self::Tabs),
                ("msctls_trackbar32", Self::Slider),
                ("Edit", Self::Text),
                ("ListBox", Self::List),
                ("Button", Self::Button),
                ("ComboBox", Self::Choice),
            ]
            .into_iter()
            .find(|(known, _)| same_name(name, known))
            .map_or(Self::Other, |(_, class)| class)
        }
    }

    /// Class names are ASCII and Windows ignores their case.
    fn same_name(units: &[u16], name: &str) -> bool {
        let same = |unit: u16, byte: u8| {
            u8::try_from(unit).is_ok_and(|known| known.eq_ignore_ascii_case(&byte))
        };
        units.len() == name.len() && units.iter().zip(name.bytes()).all(|(&u, b)| same(u, b))
    }

    /// A color or a query that only one class of control understands.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum ClassAsk {
        TreeBack(u32),
        TreeText(u32),
        TreeLines(u32),
        ReportBack(u32),
        ReportTextBack(u32),
        ReportText(u32),
        ReportHeader,
        ToolbarTips,
    }

    impl ClassAsk {
        fn class(self) -> Class {
            match self {
                Self::TreeBack(_) | Self::TreeText(_) | Self::TreeLines(_) => Class::Tree,
                Self::ReportBack(_)
                | Self::ReportTextBack(_)
                | Self::ReportText(_)
                | Self::ReportHeader => Class::Report,
                Self::ToolbarTips => Class::Toolbar,
            }
        }

        fn parts(self) -> (u32, i64) {
            match self {
                Self::TreeBack(color) => (4352 + 29, i64::from(color)),
                Self::TreeText(color) => (4352 + 30, i64::from(color)),
                Self::TreeLines(color) => (4352 + 40, i64::from(color)),
                Self::ReportBack(color) => (4096 + 1, i64::from(color)),
                Self::ReportTextBack(color) => (4096 + 38, i64::from(color)),
                Self::ReportText(color) => (4096 + 36, i64::from(color)),
                Self::ReportHeader => (4096 + 31, 0),
                Self::ToolbarTips => (1024 + 35, 0),
            }
        }
    }

    /// The window procedures this file adds. Each is given at most a
    /// number, which it has to look up again for every message.
    #[derive(Clone, Copy)]
    pub(super) enum Hook {
        Palette,
        BarBackground,
        CellKeys(i64),
    }

    impl Hook {
        fn parts(self) -> (SubclassProc, u64, u64) {
            match self {
                Self::Palette => (palette_proc, 30, 0),
                Self::BarBackground => (bar_background, 30, 0),
                Self::CellKeys(ticket) => (report_keys, 1, ticket as u64),
            }
        }
    }

    /// A top-level window, a dialog or one of its child controls.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Window(NonNull<c_void>);

    impl Window {
        pub(super) fn new(h: *mut c_void) -> Option<Self> {
            NonNull::new(h).map(Self)
        }

        /// A handle that came back as the answer to a message.
        pub(super) fn from_number(value: i64) -> Option<Self> {
            Self::new(handle(value))
        }

        pub(super) fn raw(self) -> *mut c_void {
            self.0.as_ptr()
        }

        pub(super) fn number(self) -> i64 {
            self.0.addr().get() as i64
        }

        /// # Safety
        /// The class of this window gives the message this meaning. If a
        /// parameter is an address, the window stops using it before the
        /// message returns, and everything it can reach from there stays
        /// valid for that long.
        pub(super) unsafe fn send(self, msg: u32, wp: u64, lp: i64) -> i64 {
            // SAFETY: the caller vouches for both parameters.
            unsafe { SendMessageW(self.raw(), msg, wp, lp) }
        }

        pub(super) fn ask(self, question: Ask) -> i64 {
            let (msg, wp, lp) = question.parts();
            // SAFETY: none of these messages takes an address that either
            // side follows, whatever the class of the window.
            unsafe { self.send(msg, wp, lp) }
        }

        /// Put a message in the queue of this window's thread.
        pub(super) fn post(self, question: Ask) {
            let (msg, wp, lp) = question.parts();
            // SAFETY: only numbers stay in the queue.
            unsafe { PostMessageW(self.raw(), msg, wp, lp) };
        }

        pub(super) fn put(self, place: Put, text: WideText<'_>) -> i64 {
            let (msg, wp) = match place {
                Put::Choice => (323, 0),
                Put::FirstChoice => (330, 0),
                Put::ListRow => (384, 0),
                Put::Insertion => (194, 1),
            };
            // SAFETY: Windows defines these messages for every class. The
            // text is terminated and stays borrowed until they return.
            unsafe { self.send(msg, wp, text.address()) }
        }

        /// Ask only while the window is a control of the right class. The
        /// answer to the previous question may have closed it.
        pub(super) fn ask_class(self, question: ClassAsk) -> Option<i64> {
            if self.class() != question.class() {
                return None;
            }
            let (msg, lp) = question.parts();
            // SAFETY: the class was just checked, and it takes a number.
            Some(unsafe { self.send(msg, 0, lp) })
        }

        pub(super) fn exists(self) -> bool {
            // SAFETY: the window is only looked up by its handle.
            unsafe { IsWindow(self.raw()) != 0 }
        }

        pub(super) fn child(self, id: i32) -> Option<Self> {
            // SAFETY: the dialog is only looked up by its handle.
            Self::new(unsafe { GetDlgItem(self.raw(), id) })
        }

        pub(super) fn parent(self) -> Option<Self> {
            // SAFETY: the child is only looked up by its handle.
            Self::new(unsafe { GetParent(self.raw()) })
        }

        pub(super) fn class(self) -> Class {
            let mut name = [0u16; 64];
            // SAFETY: Windows writes a terminated name into local units.
            let count = unsafe { GetClassNameW(self.raw(), name.as_mut_ptr(), name.len() as i32) };
            let count = usize::try_from(count).unwrap_or(0).min(name.len());
            Class::named(wide_content(&name[..count]))
        }

        pub(super) fn style(self) -> i64 {
            // SAFETY: GWL_STYLE is a number that Windows keeps.
            unsafe { GetWindowLongPtrW(self.raw(), -16) }
        }

        pub(super) fn extended_style(self) -> i64 {
            // SAFETY: GWL_EXSTYLE is a number that Windows keeps.
            unsafe { GetWindowLongPtrW(self.raw(), -20) }
        }

        pub(super) fn set_style(self, style: i64) {
            // SAFETY: GWL_STYLE is a number that Windows keeps.
            unsafe { SetWindowLongPtrW(self.raw(), -16, style) };
        }

        pub(super) fn dpi(self) -> i32 {
            // SAFETY: the window is only looked up by its handle.
            unsafe { window_dpi(self.raw()) }
        }

        pub(super) fn is_enabled(self) -> bool {
            // SAFETY: the window is only looked up by its handle.
            unsafe { IsWindowEnabled(self.raw()) != 0 }
        }

        pub(super) fn is_visible(self) -> bool {
            // SAFETY: the window is only looked up by its handle.
            unsafe { IsWindowVisible(self.raw()) != 0 }
        }

        /// Minimized or maximized, so its bounds are not its own.
        pub(super) fn is_arranged(self) -> bool {
            // SAFETY: the window is only looked up by its handle.
            unsafe { IsIconic(self.raw()) != 0 || IsZoomed(self.raw()) != 0 }
        }

        pub(super) fn client(self) -> Option<tagRECT> {
            let mut rect = tagRECT::default();
            // SAFETY: Windows writes one local rectangle.
            (unsafe { GetClientRect(self.raw(), &mut rect) } != 0).then_some(rect)
        }

        pub(super) fn bounds(self) -> Option<tagRECT> {
            let mut rect = tagRECT::default();
            // SAFETY: Windows writes one local rectangle.
            (unsafe { GetWindowRect(self.raw(), &mut rect) } != 0).then_some(rect)
        }

        /// Copy the text into a buffer and count its units, without the
        /// terminator. Text that does not fit is cut off.
        pub(super) fn read_text(self, out: &mut [u16]) -> Option<usize> {
            let capacity = i32::try_from(out.len()).ok()?;
            // SAFETY: the whole buffer is initialized and writable.
            let count = unsafe { GetWindowTextW(self.raw(), out.as_mut_ptr(), capacity) };
            usize::try_from(count).ok()
        }

        pub(super) fn text_length(self) -> Option<usize> {
            // SAFETY: the window is only looked up by its handle.
            usize::try_from(unsafe { GetWindowTextLengthW(self.raw()) }).ok()
        }

        pub(super) fn set_text(self, text: WideText<'_>) -> bool {
            // SAFETY: the text is terminated and copied by this call.
            unsafe { SetWindowTextW(self.raw(), text.input()) != 0 }
        }

        pub(super) fn read_child_text(self, id: i32, out: &mut [u16]) -> Option<usize> {
            let capacity = i32::try_from(out.len()).ok()?;
            // SAFETY: the whole buffer is initialized and writable.
            let count = unsafe { GetDlgItemTextW(self.raw(), id, out.as_mut_ptr(), capacity) };
            usize::try_from(count).ok()
        }

        pub(super) fn set_child_text(self, id: i32, text: WideText<'_>) -> bool {
            // SAFETY: the text is terminated and copied by this call.
            unsafe { SetDlgItemTextW(self.raw(), id, text.input()) != 0 }
        }

        pub(super) fn child_number(self, id: i32) -> Option<u32> {
            let mut valid = 0;
            // SAFETY: Windows writes one local flag.
            let value = unsafe { GetDlgItemInt(self.raw(), id, &mut valid, 0) };
            (valid != 0).then_some(value)
        }

        pub(super) fn set_child_number(self, id: i32, value: u32) {
            // SAFETY: the call carries a handle and numbers.
            unsafe { SetDlgItemInt(self.raw(), id, value, 0) };
        }

        pub(super) fn child_checked(self, id: i32) -> bool {
            // SAFETY: the call carries a handle and a number.
            unsafe { IsDlgButtonChecked(self.raw(), id) == 1 }
        }

        pub(super) fn check_child(self, id: i32, on: bool) {
            // SAFETY: the call carries a handle and numbers.
            unsafe { CheckDlgButton(self.raw(), id, u32::from(on)) };
        }

        pub(super) fn enable(self, on: bool) {
            // SAFETY: the call carries a handle and a flag.
            unsafe { EnableWindow(self.raw(), i32::from(on)) };
        }

        /// Show the window without activating it, or hide it.
        pub(super) fn show(self, on: bool) {
            // SAFETY: the call carries a handle and a number.
            unsafe { ShowWindow(self.raw(), if on { 8 } else { 0 }) };
        }

        pub(super) fn focus(self) {
            // SAFETY: the window is only looked up by its handle.
            unsafe { SetFocus(self.raw()) };
        }

        pub(super) fn capture(self) {
            // SAFETY: the window is only looked up by its handle.
            unsafe { SetCapture(self.raw()) };
        }

        pub(super) fn has_capture(self) -> bool {
            // SAFETY: GetCapture takes nothing and returns a handle.
            unsafe { GetCapture() == self.raw() }
        }

        /// Give up the mouse if this window has it.
        pub(super) fn release(self) {
            if self.has_capture() {
                // SAFETY: the thread that runs this window has the capture.
                unsafe { ReleaseCapture() };
            }
        }

        pub(super) fn redraw(self, erase: bool) {
            // SAFETY: a null rectangle stands for the whole window.
            unsafe { InvalidateRect(self.raw(), null_mut(), i32::from(erase)) };
        }

        /// Erase and repaint the window, its frame and all its children.
        pub(super) fn redraw_all(self) {
            // SAFETY: null stands for the whole window in both places.
            unsafe { RedrawWindow(self.raw(), null_mut(), null_mut(), 1 | 4 | 128 | 1024) };
        }

        /// Move, size or restack the window. The flags say which numbers
        /// count, and that the window is not activated.
        pub(super) fn arrange(self, at: tagRECT, flags: u32) {
            let (x, y, (w, h)) = (at.left, at.top, extent(at));
            // SAFETY: the call carries handles and numbers. A null second
            // window is the top of the stack.
            unsafe { SetWindowPos(self.raw(), null_mut(), x, y, w, h, flags) };
        }

        pub(super) fn place(self, at: tagRECT) {
            let (width, height) = extent(at);
            // SAFETY: the call carries a handle and numbers.
            unsafe { MoveWindow(self.raw(), at.left, at.top, width, height, 1) };
        }

        pub(super) fn to_screen(self, mut at: tagPOINT) -> Option<tagPOINT> {
            // SAFETY: Windows rewrites one local point.
            (unsafe { ClientToScreen(self.raw(), &mut at) } != 0).then_some(at)
        }

        pub(super) fn to_client(self, mut at: tagPOINT) -> Option<tagPOINT> {
            // SAFETY: Windows rewrites one local point.
            (unsafe { ScreenToClient(self.raw(), &mut at) } != 0).then_some(at)
        }

        /// Convert a rectangle from dialog units to pixels.
        pub(super) fn pixels(self, mut rect: tagRECT) -> Option<tagRECT> {
            // SAFETY: Windows rewrites one local rectangle.
            (unsafe { MapDialogRect(self.raw(), &mut rect) } != 0).then_some(rect)
        }

        /// The outer size of a window with this style around a client
        /// area, or the area itself if Windows cannot tell.
        pub(super) fn outer_size(self, width: i32, height: i32, dpi: i32) -> tagPOINT {
            let mut rect = tagRECT {
                right: width,
                bottom: height,
                ..Default::default()
            };
            let (style, extended) = (self.style() as u32, self.extended_style() as u32);
            // SAFETY: Windows rewrites one local rectangle.
            unsafe { AdjustWindowRectExForDpi(&mut rect, style, 0, extended, dpi as u32) };
            let (x, y) = extent(rect);
            tagPOINT { x, y }
        }

        pub(super) fn start_timer(self, id: u64, delay: u32) -> bool {
            // SAFETY: without a callback, the timer posts plain messages.
            unsafe { SetTimer(self.raw(), id, delay, None) != 0 }
        }

        pub(super) fn stop_timer(self, id: u64) {
            // SAFETY: the call carries a handle and a number.
            unsafe { KillTimer(self.raw(), id) };
        }

        /// Keep the answer to a message that a dialog procedure handled.
        ///
        /// # Safety
        /// This window is a dialog. Another class can keep a pointer of its
        /// own in the same place.
        pub(super) unsafe fn set_reply(self, result: i64) {
            // SAFETY: DWLP_MSGRESULT is a number kept with every dialog.
            unsafe { SetWindowLongPtrW(self.raw(), 0, result) };
        }

        /// Close a modal dialog once its current message has returned.
        pub(super) fn end(self, result: i64) {
            // SAFETY: the dialog is only looked up by its handle.
            unsafe { EndDialog(self.raw(), result) };
        }

        pub(super) fn destroy(self) {
            // SAFETY: the window is only looked up by its handle.
            unsafe { DestroyWindow(self.raw()) };
        }

        pub(super) fn hook(self, hook: Hook) -> bool {
            let (procedure, id, data) = hook.parts();
            // SAFETY: each procedure accepts any message for its window.
            // Windows drops the entry when that window is destroyed.
            unsafe { SetWindowSubclass(self.raw(), procedure, id, data) != 0 }
        }

        /// Use a named set of control images, or the plain ones.
        pub(super) fn set_theme(self, name: Option<WideText<'_>>) {
            let name = name.map_or(null_mut(), WideText::input);
            // SAFETY: the name is null or terminated and copied. A null
            // list of classes means all of them.
            unsafe { SetWindowTheme(self.raw(), name, null_mut()) };
        }

        pub(super) fn darken_frame(self, dark: bool) {
            let mut value = i32::from(dark);
            let size = size_of::<i32>() as u32;
            // SAFETY: attribute 20 is one local flag with this exact size.
            unsafe { DwmSetWindowAttribute(self.raw(), 20, (&raw mut value).cast(), size) };
        }

        /// Apply the current colors to every child, however deep.
        pub(super) fn theme_children(self) {
            // SAFETY: the callback takes one handle and no other state.
            unsafe { EnumChildWindows(self.raw(), include_control, 0) };
        }

        /// The caption that a tab control keeps for one of its tabs.
        pub(super) fn tab_label(self, index: u32) -> [u16; 256] {
            let mut title = [0u16; 256];
            if self.class() != Class::Tabs {
                return title;
            }
            let mut item = tagTCITEMW {
                mask: 1,
                pszText: title.as_mut_ptr(),
                cchTextMax: title.len() as i32,
                ..Default::default()
            };
            // SAFETY: the class was just checked. TCM_GETITEMW copies at
            // most the given number of units into the local buffer.
            unsafe { self.send(4864 + 60, u64::from(index), record_address(&mut item)) };
            title[255] = 0;
            title
        }

        /// The heading that a list view keeps for one of its groups.
        pub(super) fn group_label(self, id: i32) -> [u16; 256] {
            let mut title = [0u16; 256];
            if self.class() != Class::Report {
                return title;
            }
            let mut group = tagLVGROUP {
                cbSize: size_of::<tagLVGROUP>() as u32,
                mask: 1,
                pszHeader: title.as_mut_ptr(),
                cchHeader: title.len() as i32,
                ..Default::default()
            };
            // SAFETY: the class was just checked. LVM_GETGROUPINFO copies at
            // most the given number of units into the local buffer.
            unsafe { self.send(4096 + 149, id as u64, record_address(&mut group)) };
            title[255] = 0;
            title
        }

        /// Create the edit or the choice list of one report cell.
        pub(super) fn create_cell(self, combo: bool, at: tagRECT) -> Option<Self> {
            let (more, class, style) = if combo {
                (0, wide_ptr!("COMBOBOX"), 3 | 2097152)
            } else {
                (512, wide_ptr!("EDIT"), 128)
            };
            let (x, y, (w, h)) = (at.left, at.top, extent(at));
            let (text, style) = (wide_ptr!(""), 1073741824 | style);
            let (id, code) = (handle(CELL_ID.into()), app().instance.get());
            let (owner, data) = (self.raw(), null_mut());
            // SAFETY: standard child classes with static names. Windows
            // owns the child and keeps its id as a number.
            Self::new(unsafe {
                CreateWindowExW(more, class, text, style, x, y, w, h, owner, id, code, data)
            })
        }

        /// Whether another window is the drop-down list of this combo box.
        pub(super) fn drops_down(self, list: *mut c_void) -> bool {
            let mut info = tagCOMBOBOXINFO {
                cbSize: size_of::<tagCOMBOBOXINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: Windows fills a local record that names its size.
            (unsafe { GetComboBoxInfo(self.raw(), &mut info) } != 0) && info.hwndList == list
        }
    }

    /// The width and height between two corners.
    pub(super) fn extent(rect: tagRECT) -> (i32, i32) {
        (
            rect.right.saturating_sub(rect.left),
            rect.bottom.saturating_sub(rect.top),
        )
    }

    /// Convert a rectangle between two windows. None is the screen.
    pub(super) fn map_rect(from: Option<Window>, to: Option<Window>, mut rect: tagRECT) -> tagRECT {
        let from = from.map_or(null_mut(), Window::raw);
        let to = to.map_or(null_mut(), Window::raw);
        // SAFETY: a RECT is two POINTs. Windows rewrites this local one.
        unsafe { MapWindowPoints(from, to, (&raw mut rect).cast(), 2) };
        rect
    }

    /// The working area of the monitor that shows most of a rectangle.
    pub(super) fn work_area(mut rect: tagRECT) -> Option<tagRECT> {
        let mut info = tagMONITORINFO {
            cbSize: size_of::<tagMONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: one rectangle is read and one record, which names its
        // own size, is written. Without a monitor the second call fails.
        let found = unsafe { GetMonitorInfoW(MonitorFromRect(&mut rect, 0), &mut info) };
        (found != 0).then_some(info.rcWork)
    }

    /// Fill an area of a drawing context and put its brush color back.
    pub(super) fn fill(dc: *mut c_void, mut area: tagRECT, color: u32) {
        // SAFETY: GDI looks the context up by its handle and reads one
        // local rectangle. The brush is a stock object.
        unsafe {
            let old = SetDCBrushColor(dc, color);
            FillRect(dc, &mut area, GetStockObject(18));
            SetDCBrushColor(dc, old);
        }
    }

    /// Set the colors of a control that is about to paint, and return the
    /// brush for its background.
    pub(super) fn control_brush(dc: *mut c_void, ink: u32, back: u32) -> i64 {
        // SAFETY: GDI looks the context up by its handle. The brush is a
        // stock object that nobody has to release.
        let brush = unsafe {
            SetTextColor(dc, ink);
            SetBkColor(dc, back);
            SetDCBrushColor(dc, back);
            GetStockObject(18)
        };
        brush.addr() as i64
    }

    /// Draw one centered line, cut with an ellipsis if it does not fit.
    pub(super) fn center_label(dc: *mut c_void, mut area: tagRECT, text: WideText<'_>, ink: u32) {
        // SAFETY: GDI looks the context up by its handle, reads terminated
        // text and may rewrite one local rectangle.
        unsafe {
            SetBkMode(dc, 1);
            SetTextColor(dc, ink);
            DrawTextW(dc, text.input(), -1, &mut area, 1 | 4 | 32 | 32768 | 2048);
        }
    }

    /// Write a label over the same words in another color. The caller has
    /// saved the context, so its font comes back later.
    pub(super) fn relabel(
        dc: *mut c_void,
        area: tagRECT,
        margin: i32,
        text: WideText<'_>,
        font: i64,
        colors: InterfacePalette,
    ) {
        let mut words = tagRECT { left: area.left + margin, ..area };
        // SAFETY: GDI looks the handles up, reads terminated text and may
        // rewrite one local rectangle.
        unsafe {
            SelectObject(dc, handle(font));
            DrawTextW(dc, text.input(), -1, &mut words, 32 | 1024 | 2048);
            words = tagRECT { right: (words.right + 2).min(area.right), ..area };
            fill(dc, words, colors.field);
            words.left += margin;
            SetBkMode(dc, 1);
            SetTextColor(dc, colors.text);
            DrawTextW(dc, text.input(), -1, &mut words, 4 | 32 | 256 | 2048);
        }
    }

    /// The size and shape of the font that a window has just named.
    pub(super) fn font_shape(font: i64) -> Option<tagLOGFONTW> {
        let mut shape = tagLOGFONTW::default();
        let size = size_of::<tagLOGFONTW>() as i32;
        // SAFETY: GDI looks the font up by its handle and writes at most
        // one local record. Any bytes are valid in its fields.
        let count = unsafe { GetObjectW(handle(font), size, (&raw mut shape).cast()) };
        (count != 0).then_some(shape)
    }

    /// Whether Windows is set to use dark colors in applications.
    pub(super) fn apps_use_dark() -> bool {
        // HKEY_CURRENT_USER, sign extended as in the Windows headers.
        let user = handle(i64::from(0x8000_0001u32 as i32));
        let key = wide_ptr!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let name = wide_ptr!("AppsUseLightTheme");
        let mut light = 1u32;
        let mut size = size_of::<u32>() as u32;
        let value = (&raw mut light).cast();
        // SAFETY: both names are static. Only a DWORD is accepted, and it
        // is written to a local with that size.
        unsafe { RegGetValueW(user, key, name, 16, null_mut(), value, &mut size) };
        light == 0
    }

    pub(super) fn high_contrast() -> bool {
        let size = size_of::<tagHIGHCONTRASTW>() as u32;
        let mut contrast = tagHIGHCONTRASTW {
            cbSize: size,
            ..Default::default()
        };
        // SAFETY: SPI_GETHIGHCONTRAST fills a local record that names its
        // own size. The scheme name it points to is never read.
        let known = unsafe { SystemParametersInfoW(66, size, (&raw mut contrast).cast(), 0) };
        known != 0 && contrast.dwFlags & 1 != 0
    }
}
use windowing::{Ask, Class, ClassAsk, Hook, Put, WideText, Window};

/// Copies of the records that Windows lends with a message.
///
/// The sender owns each record and fills in only the part that its class
/// documents for the code or the stage. No reference to a record is made.
/// Each field is copied or stored by address, which needs no alignment.
mod lent {
    use super::*;
    use std::ptr::NonNull;

    /// The address in a message parameter, if there is one.
    fn record<T>(lp: i64) -> Option<*mut T> {
        let address = std::ptr::with_exposed_provenance_mut::<T>(lp as usize);
        NonNull::new(address).map(NonNull::as_ptr)
    }

    /// The header that begins every notification.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) struct Notice {
        pub(super) from: *mut c_void,
        pub(super) id: u64,
        pub(super) code: i32,
    }

    /// # Safety
    /// `lp` is zero or the parameter of the WM_NOTIFY being dispatched.
    pub(super) unsafe fn notice(lp: i64) -> Option<Notice> {
        let header = record::<tagNMHDR>(lp)?;
        // SAFETY: every sender fills in the header of its record.
        unsafe {
            Some(Notice {
                from: (&raw const (*header).hwndFrom).read_unaligned(),
                id: (&raw const (*header).idFrom).read_unaligned(),
                code: (&raw const (*header).code).read_unaligned() as i32,
            })
        }
    }

    /// The row and column of a click in a list view or its header.
    ///
    /// # Safety
    /// `lp` is zero or lent by a list view with LVN_COLUMNCLICK, NM_CLICK
    /// or NM_DBLCLK. All three records keep these fields in one place.
    pub(super) unsafe fn cell(lp: i64) -> Option<(i32, i32)> {
        let list = record::<tagNMLISTVIEW>(lp)?;
        // SAFETY: each of these codes fills in both numbers.
        unsafe {
            Some((
                (&raw const (*list).iItem).read_unaligned(),
                (&raw const (*list).iSubItem).read_unaligned(),
            ))
        }
    }

    /// One stage of drawing a group heading in a list view.
    #[derive(Clone, Copy)]
    pub(super) struct Heading {
        pub(super) stage: u32,
        pub(super) dc: *mut c_void,
        pub(super) group: i32,
        pub(super) text: tagRECT,
    }

    /// # Safety
    /// `lp` is zero or lent by a list view with NM_CUSTOMDRAW.
    pub(super) unsafe fn heading(lp: i64) -> Option<Heading> {
        let draw = record::<tagNMLVCUSTOMDRAW>(lp)?;
        // SAFETY: the list view fills in its record for every stage.
        unsafe {
            ((&raw const (*draw).dwItemType).read_unaligned() == 1).then(|| Heading {
                stage: (&raw const (*draw).nmcd.dwDrawStage).read_unaligned(),
                dc: (&raw const (*draw).nmcd.hdc).read_unaligned(),
                group: (&raw const (*draw).nmcd.dwItemSpec).read_unaligned() as i32,
                text: (&raw const (*draw).rcText).read_unaligned(),
            })
        }
    }

    /// A row of a list view, with the state bits that were turned on or
    /// off. They are read only if the state is what changed.
    ///
    /// # Safety
    /// `lp` is zero or lent by a list view with LVN_ITEMCHANGED.
    pub(super) unsafe fn changed_state(lp: i64) -> Option<(i32, u32)> {
        let list = record::<tagNMLISTVIEW>(lp)?;
        // SAFETY: the code always names the row and what changed.
        let (row, what) = unsafe {
            (
                (&raw const (*list).iItem).read_unaligned(),
                (&raw const (*list).uChanged).read_unaligned(),
            )
        };
        if what & 8 == 0 {
            return Some((row, 0));
        }
        // SAFETY: LVIF_STATE says that both states are filled in.
        let (old, new) = unsafe {
            (
                (&raw const (*list).uOldState).read_unaligned(),
                (&raw const (*list).uNewState).read_unaligned(),
            )
        };
        Some((row, old ^ new))
    }

    /// # Safety
    /// `lp` is zero or lent by a list view with LVN_KEYDOWN.
    pub(super) unsafe fn key(lp: i64) -> Option<u16> {
        let press = record::<tagLVKEYDOWN>(lp)?;
        // SAFETY: the code fills in the key. The record is packed.
        Some(unsafe { (&raw const (*press).wVKey).read_unaligned() })
    }

    /// The custom draw stage that a toolbar has reached.
    ///
    /// # Safety
    /// `lp` is zero or lent by a toolbar with NM_CUSTOMDRAW.
    pub(super) unsafe fn bar_stage(lp: i64) -> Option<u32> {
        let draw = record::<_NMTBCUSTOMDRAW>(lp)?;
        // SAFETY: every stage says which one it is.
        Some(unsafe { (&raw const (*draw).nmcd.dwDrawStage).read_unaligned() })
    }

    /// Choose the colors of the toolbar button that is about to paint.
    ///
    /// # Safety
    /// `lp` is zero or lent by a toolbar with NM_CUSTOMDRAW, in the stage
    /// before one button is painted.
    pub(super) unsafe fn color_button(lp: i64, colors: &InterfacePalette) {
        let Some(draw) = record::<_NMTBCUSTOMDRAW>(lp) else {
            return;
        };
        // SAFETY: in this stage the toolbar reads these five colors back.
        unsafe {
            (&raw mut (*draw).clrText).write_unaligned(colors.text);
            (&raw mut (*draw).clrTextHighlight).write_unaligned(colors.text);
            (&raw mut (*draw).clrBtnHighlight).write_unaligned(colors.hover);
            (&raw mut (*draw).clrBtnFace).write_unaligned(colors.chrome);
            (&raw mut (*draw).clrHighlightHotTrack).write_unaligned(colors.hover);
        }
    }

    /// What an owner-drawn control is asked to paint. A button or a label
    /// has no items and leaves their two fields unset, so those are zero.
    ///
    /// # Safety
    /// `lp` is zero or the parameter of the WM_DRAWITEM being dispatched.
    pub(super) unsafe fn drawing(lp: i64) -> Option<tagDRAWITEMSTRUCT> {
        let draw = record::<tagDRAWITEMSTRUCT>(lp)?;
        // SAFETY: every owner-drawn control fills in the kind of control.
        let kind = unsafe { (&raw const (*draw).CtlType).read_unaligned() };
        let (item, data) = if matches!(kind, 4 | 5) {
            // ODT_BUTTON and ODT_STATIC.
            (0, 0)
        } else {
            // SAFETY: a control with items names the one to paint.
            unsafe { drawn_item(draw) }
        };
        // SAFETY: the remaining fields are filled in for every control.
        let (id, action, state) = unsafe {
            (
                (&raw const (*draw).CtlID).read_unaligned(),
                (&raw const (*draw).itemAction).read_unaligned(),
                (&raw const (*draw).itemState).read_unaligned(),
            )
        };
        // SAFETY: as above.
        let (control, dc, area) = unsafe {
            (
                (&raw const (*draw).hwndItem).read_unaligned(),
                (&raw const (*draw).hDC).read_unaligned(),
                (&raw const (*draw).rcItem).read_unaligned(),
            )
        };
        Some(tagDRAWITEMSTRUCT {
            CtlType: kind,
            CtlID: id,
            itemID: item,
            itemAction: action,
            itemState: state,
            hwndItem: control,
            hDC: dc,
            rcItem: area,
            itemData: data,
        })
    }

    /// # Safety
    /// The record was lent by a control that has items.
    unsafe fn drawn_item(draw: *const tagDRAWITEMSTRUCT) -> (u32, u64) {
        // SAFETY: such a control fills in the item and its data.
        unsafe {
            (
                (&raw const (*draw).itemID).read_unaligned(),
                (&raw const (*draw).itemData).read_unaligned(),
            )
        }
    }

    /// Store the smallest size that the user may give a window.
    ///
    /// # Safety
    /// `lp` is zero or the parameter of the WM_GETMINMAXINFO being
    /// dispatched.
    pub(super) unsafe fn set_least_size(lp: i64, size: tagPOINT) -> bool {
        let Some(limits) = record::<tagMINMAXINFO>(lp) else {
            return false;
        };
        // SAFETY: Windows lends the record for the answer.
        unsafe { (&raw mut (*limits).ptMinTrackSize).write_unaligned(size) };
        true
    }
}

/// Stock cursors are shared Windows resources. The resource numbers are
/// also the values required by the native grip_cursor interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum SystemCursor {
    Arrow = 32512,
    Text = 32513,
    Wait = 32514,
    Cross = 32515,
    NorthWest = 32642,
    NorthEast = 32643,
    Horizontal = 32644,
    Vertical = 32645,
    Move = 32646,
    Forbidden = 32648,
    Hand = 32649,
}
impl SystemCursor {
    pub(crate) fn resource(self) -> *mut u16 {
        std::ptr::without_provenance_mut(self as usize)
    }

    pub fn load(self) -> *mut c_void {
        // SAFETY: the null module accepts these shared system identifiers.
        // Windows owns the returned cursor, including while a class uses it.
        unsafe { LoadCursorW(null_mut(), self.resource()) }
    }
    pub fn show(self) {
        if on_editor_thread() {
            let handle = self.load();
            if !handle.is_null() {
                // SAFETY: this is the system cursor just loaded on this thread.
                unsafe { SetCursor(handle) };
            }
        }
    }
    pub fn hide() {
        if on_editor_thread() {
            // SAFETY: a null cursor temporarily hides the pointer during a walk.
            unsafe { SetCursor(null_mut()) };
        }
    }
}

/// Keep changes local to the editor thread, including a nested save. If
/// a nested window has installed its own cursor, leave that choice intact.
#[must_use]
pub struct WaitCursor {
    active: *mut c_void,
    previous: *mut c_void,
}
impl WaitCursor {
    pub fn enter() -> Self {
        let active = if on_editor_thread() {
            SystemCursor::Wait.load()
        } else {
            null_mut()
        };
        let previous = if active.is_null() {
            null_mut()
        } else {
            // SAFETY: shared system cursor. The previous cursor may be hidden.
            unsafe { SetCursor(active) }
        };
        Self { active, previous }
    }
}
impl Drop for WaitCursor {
    fn drop(&mut self) {
        if self.active.is_null() {
            return;
        }
        // SAFETY: the handles keep the guard on the original thread. The
        // editor installs only system cursors or the hidden cursor.
        unsafe {
            if GetCursor() == self.active {
                SetCursor(self.previous);
            }
        }
    }
}

#[test]
fn cursor_changes_do_nothing_off_the_editor_thread() {
    std::thread::spawn(|| {
        assert!(!on_editor_thread());
        let guard = WaitCursor::enter();
        assert!(guard.active.is_null() && guard.previous.is_null());
        SystemCursor::Cross.show();
        SystemCursor::hide();
    })
    .join()
    .unwrap();
}

/// Text lent by a native caller. Null is the empty string.
///
/// # Safety
/// The text is null, or terminated and unchanged for as long as the caller
/// of this function uses the result.
unsafe fn lent_text<'a>(text: *const i8) -> &'a CStr {
    if text.is_null() {
        return c"";
    }
    // SAFETY: the caller vouches for a terminated string.
    unsafe { CStr::from_ptr(text) }
}

/// # Safety
/// The owner belongs to this thread. The text must be terminated and
/// readable until copied, before clipboard callbacks begin.
#[no_mangle]
pub unsafe extern "C" fn copy_text(owner: *mut c_void, s: *mut i8) -> bool {
    if s.is_null() {
        return false;
    }
    // SAFETY: the block owns a copy before any clipboard callback runs.
    let block = ClipboardBlock::text(unsafe { lent_text(s) });
    // SAFETY: the owner is a window of this thread.
    block.is_some_and(|data| unsafe { data.give_to(owner) })
}

// The native host starts with zeroed palette storage. theme_update
// publishes the light, dark or high-contrast colors at desktop startup.
// Offscreen drawings can run before any desktop exists.
const STARTUP_UI: InterfacePalette = InterfacePalette {
    chrome: 0,
    raised: 0,
    border: 0,
    text: 0,
    muted: 0,
    hover: 0,
    pressed: 0,
    accent: 0,
    active: 0,
    inactive: 0,
    field: 0,
    menu: 0,
    dark: false,
};

/// Windows keeps red in the low byte of a color, not in the high one.
const fn web_color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

const LIGHT_UI: InterfacePalette = InterfacePalette {
    chrome: web_color(0xf0f0f0),
    raised: web_color(0xffffff),
    border: web_color(0xc8c8c8),
    text: web_color(0x1a1a1a),
    muted: web_color(0x6b6b6b),
    hover: web_color(0xe5f1fb),
    pressed: web_color(0xcce4f7),
    accent: web_color(0x0a64ff),
    active: web_color(0xffffff),
    inactive: web_color(0xe1e1e1),
    field: web_color(0xffffff),
    menu: web_color(0xf9f9f9),
    dark: false,
};
const DARK_UI: InterfacePalette = InterfacePalette {
    chrome: web_color(0x2b2b2b),
    raised: web_color(0x333333),
    border: web_color(0x3f3f3f),
    text: web_color(0xe6e6e6),
    muted: web_color(0xa0a0a0),
    hover: web_color(0x3a4a5a),
    pressed: web_color(0x2f4f6f),
    accent: web_color(0x4c9bff),
    active: web_color(0x1e1e1e),
    inactive: web_color(0x2b2b2b),
    field: web_color(0x262626),
    menu: web_color(0x2b2b2b),
    dark: true,
};
// Native hosts read and restore this value directly. The exported storage
// belongs to the editor thread, just like the desktop fields.
#[cfg(not(test))]
#[export_name = "ui_palette"]
static mut NATIVE_COLORS: InterfacePalette = STARTUP_UI;

thread_local! {
    static HIGH_CONTRAST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SESSION: std::cell::RefCell<Option<json::Owned>> = const { std::cell::RefCell::new(None) };
    #[cfg(test)]
    static TEST_COLORS: std::cell::Cell<InterfacePalette> = const { std::cell::Cell::new(STARTUP_UI) };
}

pub fn ui_colors() -> InterfacePalette {
    #[cfg(test)]
    {
        TEST_COLORS.get()
    }
    #[cfg(not(test))]
    {
        if !on_editor_thread() {
            return LIGHT_UI;
        }
        // SAFETY: a copy on the single registered thread. No calls to the
        // host and no borrow of the native storage escape this operation.
        unsafe { NATIVE_COLORS }
    }
}

fn set_ui_colors(colors: InterfacePalette) {
    #[cfg(test)]
    TEST_COLORS.set(colors);
    #[cfg(not(test))]
    if on_editor_thread() {
        // SAFETY: same ownership as ui_colors. Publish a complete palette.
        unsafe {
            NATIVE_COLORS = colors;
        }
    }
}

/// Only "dark" and "light" override the setting in Windows.
fn prefers_dark(mode: &CStr, system_dark: bool) -> bool {
    match mode.to_bytes() {
        b"dark" => true,
        b"light" => false,
        _ => system_dark,
    }
}

/// High contrast always starts from the light palette. The colors that
/// carry text come from the scheme the user has chosen in Windows.
fn interface_colors(
    mode: &CStr,
    system_dark: bool,
    contrast: bool,
    system_color: impl Fn(i32) -> u32,
) -> InterfacePalette {
    if contrast {
        return InterfacePalette {
            field: system_color(5),
            text: system_color(8),
            chrome: system_color(15),
            muted: system_color(17),
            ..LIGHT_UI
        };
    }
    if prefers_dark(mode, system_dark) {
        DARK_UI
    } else {
        LIGHT_UI
    }
}

/// # Safety
/// The mode is null, or terminated and readable for this call.
#[no_mangle]
pub unsafe extern "C" fn dark_theme(mode: *mut i8, system_dark: bool) -> bool {
    // SAFETY: the borrow of the native text ends with this comparison.
    prefers_dark(unsafe { lent_text(mode) }, system_dark)
}

#[test]
fn a_chosen_theme_overrides_windows_but_not_high_contrast() {
    for system in [false, true] {
        assert!(prefers_dark(c"dark", system));
        assert!(!prefers_dark(c"light", system));
        for mode in [c"system", c"", c"Dark", c"dark ", c"lights"] {
            assert_eq!(prefers_dark(mode, system), system);
        }
        // SAFETY: null stands for a missing setting.
        assert_eq!(unsafe { dark_theme(null_mut(), system) }, system);
    }
    let unused = |_: i32| -> u32 { unreachable!("system colors are for high contrast") };
    let dark = interface_colors(c"dark", false, false, unused);
    assert!(dark.dark);
    assert_eq!((dark.chrome, dark.accent), (0x2b2b2b, 0xff9b4c));
    let light = interface_colors(c"system", false, false, unused);
    assert!(!light.dark);
    assert_eq!((light.hover, light.accent), (0xfbf1e5, 0xff640a));
    let high = interface_colors(c"dark", true, true, |index| index as u32);
    assert!(!high.dark);
    assert_eq!((high.field, high.text), (5, 8));
    assert_eq!((high.chrome, high.muted), (15, 17));
    assert_eq!((high.accent, high.menu), (light.accent, light.menu));
}

#[test]
fn published_colors_are_read_back_whole() {
    let before = ui_colors();
    set_ui_colors(DARK_UI);
    let colors = ui_colors();
    assert!(colors.dark);
    assert_eq!((colors.field, colors.pressed), (0x262626, 0x6f4f2f));
    set_ui_colors(before);
    assert_eq!(ui_colors().dark, before.dark);
}

fn linear_byte(value: u8) -> f64 {
    let c = f64::from(value) / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        pow((c + 0.055) / 1.055, 2.4)
    }
}

fn color_field(o: PlanRef<'_>, key: &CStr, fallback: u32) -> u32 {
    web_color(parse_color(o.text(key).to_bytes(), true).unwrap_or(fallback))
}

/// The red, green and blue of a Windows color.
fn channels(color: u32) -> [u8; 3] {
    let [r, g, b, _] = color.to_le_bytes();
    [r, g, b]
}

fn from_channels([r, g, b]: [u8; 3]) -> u32 {
    u32::from_le_bytes([r, g, b, 0])
}

#[no_mangle]
pub extern "C" fn blend_color(a: u32, b: u32, opacity: f64) -> u32 {
    let u = clamp(opacity, 0.0, 1.0);
    let (from, to) = (channels(a), channels(b));
    from_channels(std::array::from_fn(|i| {
        round(f64::from(from[i]) * (1.0 - u) + f64::from(to[i]) * u) as u8
    }))
}

#[no_mangle]
pub extern "C" fn grayscale(c: u32) -> u32 {
    if c == u32::MAX {
        return c;
    }
    let [r, g, b] = channels(c).map(f64::from);
    from_channels([round(0.299 * r + 0.587 * g + 0.114 * b) as u8; 3])
}

/// # Safety
/// The palette is null, or complete and readable for this call.
#[no_mangle]
pub unsafe extern "C" fn plan_ink(base: u32, p: *mut PlanPalette) -> u32 {
    // SAFETY: the legacy caller supplies a readable palette for this call.
    unsafe { p.as_ref() }.map_or(base, |colors| palette_ink(base, colors))
}

pub(crate) fn palette_ink(base: u32, colors: &PlanPalette) -> u32 {
    if !colors.dark || base == u32::MAX {
        return base;
    }
    let rgb = channels(base).map(|value| f64::from(value) / 255.0);
    let [r, g, b] = rgb;
    let hi = fmax(r, fmax(g, b));
    let lo = fmin(r, fmin(g, b));
    let l = (hi + lo) / 2.0;
    let s = if hi == lo {
        0.0
    } else {
        (hi - lo) / (1.0 - fabs(2.0 * l - 1.0))
    };
    if s < 0.22 && l > 0.97 {
        return colors.background;
    }
    let target = if s < 0.22 {
        1.0 - 0.92 * l
    } else if l < 0.5 {
        fmin(0.78, 1.0 - 0.85 * l)
    } else {
        fmax(0.55, l)
    };
    let scale = if hi == lo {
        0.0
    } else {
        (s * (1.0 - fabs(2.0 * target - 1.0))) / (hi - lo)
    };
    from_channels(rgb.map(|c| round(255.0 * (target + (c - l) * scale)) as u8))
}

/// # Safety
/// The preferences must be readable for the palette lookup.
#[no_mangle]
pub unsafe extern "C" fn drawing_colors(prefs: *mut Json) -> PlanPalette {
    // SAFETY: the result contains only copied colors and dimensions.
    plan_palette(unsafe { PlanRef::from_raw(prefs) })
}

pub(crate) fn plan_palette(prefs: PlanRef<'_>) -> PlanPalette {
    let o = prefs.field(c"viewColors");
    let background = color_field(o, c"planBackground", 0xffffff);
    let [r, g, b] = channels(background).map(linear_byte);
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    PlanPalette {
        background,
        line: blend_color(
            background,
            color_field(o, c"selectionLine", 0x0a64ff),
            o.number(c"selectionLineOpacity", 100.0) / 100.0,
        ),
        fill: color_field(o, c"selectionFill", 0x0a64ff),
        handle: color_field(o, c"handleFill", 0xffffff),
        secondary: color_field(o, c"secondaryHandleFill", 0x00b050),
        selected_edge: color_field(o, c"selectedEdgeHandleFill", 0xff8c00),
        grid: color_field(o, c"referenceGrid", 0xe6e6e6),
        grid_major: color_field(o, c"referenceGridMajor", 0xd0d0d0),
        snap: color_field(o, c"snap", 0xff00ff),
        extension: color_field(o, c"extension", 0x1e78ff),
        crosshair: color_field(o, c"crosshair", 0x3c78ff),
        reference: color_field(o, c"reference", 0xe05050),
        dark: luminance < 0.18,
        handle_size: grip_radius(prefs),
        fill_alpha: clamp(o.number(c"selectionFillOpacity", 12.0) / 100.0, 0.0, 1.0),
    }
}

pub(crate) fn apply_preset(mut prefs: PlanEdit<'_>, dark: bool) {
    prefs.unset(c"viewColors");
    if !dark {
        return;
    }
    prefs.replace_object(c"viewColors");
    let mut colors = prefs.field(c"viewColors");
    for (name, color) in [
        (c"planBackground", c"#1e1e1e"),
        (c"referenceGrid", c"#2c2c2c"),
        (c"referenceGridMajor", c"#3a3a3a"),
        (c"handleFill", c"#1e1e1e"),
        (c"selectionLine", c"#4c9bff"),
        (c"selectionFill", c"#4c9bff"),
        (c"crosshair", c"#5a8cff"),
    ] {
        colors.set_text(name, color);
    }
    colors.set_number(c"selectionFillOpacity", 18.);
}

/// # Safety
/// The caller has exclusive access to this preferences tree.
#[no_mangle]
pub unsafe extern "C" fn drawing_preset(prefs: *mut Json, dark: bool) {
    // SAFETY: all writes end with this call.
    apply_preset(unsafe { PlanEdit::from_raw(prefs) }, dark)
}

#[test]
fn plan_colors_resolve_short_rgb_and_preserve_unrelated_preferences() {
    let mut prefs =
        json::Owned::from_bytes(br##"{"handleSize":5,"viewColors":{"selectionLine":"#abc"}}"##)
            .unwrap();
    let palette = plan_palette(prefs.view());
    assert_eq!(palette.line, 0xccbbaa);
    apply_preset(prefs.edit(), true);
    let dark = plan_palette(prefs.view());
    assert!(dark.dark);
    assert_eq!(dark.line, 0xff9b4c);
    assert_eq!(dark.handle_size, 5);
    apply_preset(prefs.edit(), false);
    assert!(prefs.view().field(c"viewColors").is_null());
    assert_eq!(plan_palette(prefs.view()).background, 0xffffff);
}

#[test]
fn dark_plans_lift_dark_ink_and_leave_light_plans_alone() {
    let light = PlanPalette {
        background: 0xffffff,
        ..Default::default()
    };
    let dark = PlanPalette {
        background: 0x1e1e1e,
        dark: true,
        ..Default::default()
    };
    for ink in [0, 0x123456, 0xffffff, u32::MAX] {
        assert_eq!(palette_ink(ink, &light), ink);
        // SAFETY: no palette stands for the plain colors.
        assert_eq!(unsafe { plan_ink(ink, null_mut()) }, ink);
    }
    assert_eq!(palette_ink(0, &dark), 0xffffff);
    assert_eq!(palette_ink(0xffffff, &dark), 0x1e1e1e);
    assert_eq!(palette_ink(u32::MAX, &dark), u32::MAX);
    // A saturated blue keeps its hue. Only its lightness changes.
    let [r, g, b] = channels(palette_ink(0x5a3c13, &dark));
    assert!(b > 190 && r < g && g < b);
    assert_eq!(grayscale(0x0000ff), 0x4c4c4c);
    assert_eq!(blend_color(0x00010203, 0xff0a0b0c, 2.0), 0x0a0b0c);
    assert_eq!(blend_color(0x00010203, 0xff0a0b0c, f64::NAN), 0x010203);
}

/// How a dragged selection box treats an item on its edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marquee {
    Contained,
    Center,
    Intersected,
}

impl Marquee {
    fn named(mode: &CStr) -> Self {
        match mode.to_bytes() {
            b"intersected" => Self::Intersected,
            b"center" => Self::Center,
            _ => Self::Contained,
        }
    }

    fn selects(self, region: Bounds, item: Bounds) -> bool {
        if !region.valid || !item.valid {
            return false;
        }
        let holds = |lo: V, hi: V| {
            lo.x >= region.lo.x && lo.y >= region.lo.y && hi.x <= region.hi.x && hi.y <= region.hi.y
        };
        match self {
            Self::Contained => holds(item.lo, item.hi),
            Self::Center => {
                let middle = mul(add(item.lo, item.hi), 0.5);
                holds(middle, middle)
            }
            Self::Intersected => {
                item.hi.x >= region.lo.x
                    && item.lo.x <= region.hi.x
                    && item.hi.y >= region.lo.y
                    && item.lo.y <= region.hi.y
            }
        }
    }
}

/// # Safety
/// The mode is null, or terminated and readable for this call.
#[no_mangle]
pub unsafe extern "C" fn marquee_match(r: Bounds, b: Bounds, mode: *mut i8) -> bool {
    // SAFETY: the borrow of the native text ends with this comparison.
    Marquee::named(unsafe { lent_text(mode) }).selects(r, b)
}

#[test]
fn selection_boxes_honor_the_edge_preference() {
    let bounds = |x0, y0, x1, y1| Bounds {
        lo: v(x0, y0),
        hi: v(x1, y1),
        valid: true,
    };
    let region = bounds(0., 0., 15., 18.);
    let item = bounds(-2., 10., 12., 20.);
    assert!(!Marquee::Contained.selects(region, item));
    assert!(Marquee::Center.selects(region, item));
    assert!(Marquee::Intersected.selects(region, item));
    assert!(Marquee::Contained.selects(region, region));
    assert!(Marquee::Intersected.selects(region, bounds(15., 18., 30., 30.)));
    assert!(!Marquee::Intersected.selects(region, bounds(15.5, 0., 30., 30.)));
    let invalid = Bounds {
        valid: false,
        ..region
    };
    for (name, mode) in [
        (c"intersected", Marquee::Intersected),
        (c"center", Marquee::Center),
        (c"contained", Marquee::Contained),
        (c"", Marquee::Contained),
        (c"Center", Marquee::Contained),
    ] {
        assert_eq!(Marquee::named(name), mode);
        assert!(!mode.selects(invalid, region) && !mode.selects(region, invalid));
    }
    // SAFETY: null stands for a missing preference.
    assert!(!unsafe { marquee_match(region, item, null_mut()) });
}

pub(crate) fn grip_radius(preferences: PlanRef<'_>) -> i32 {
    clamp(round(preferences.number(c"handleSize", 4.)), 1., 12.) as i32
}

/// # Safety
/// The editor preferences are readable on this thread.
#[no_mangle]
pub unsafe extern "C" fn handle_radius() -> i32 {
    if !editor_available() {
        return grip_radius(PlanRef::empty());
    }
    // SAFETY: the view of the preferences ends before this returns.
    grip_radius(unsafe { PlanRef::from_raw(app().prefs.get()) })
}

/// # Safety
/// The context is live on this thread. The area is null, or readable for
/// this call.
#[no_mangle]
pub unsafe extern "C" fn theme_fill(dc: *mut c_void, r: *mut tagRECT, color0: u32) {
    if !r.is_null() {
        // SAFETY: the caller lends a complete rectangle.
        windowing::fill(dc, unsafe { r.read() }, color0);
    }
}

/// # Safety
/// Windows calls this for a toolbar, with the arguments of one message.
unsafe extern "C" fn bar_background(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _id: u64,
    _data: u64,
) -> i64 {
    if msg == 20 && erase_dark(h, wp) {
        return 1;
    }
    // SAFETY: forward the original arguments unchanged.
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// Answer WM_ERASEBKGND with the window color of the dark palette.
fn erase_dark(h: *mut c_void, wp: u64) -> bool {
    let colors = ui_colors();
    if !colors.dark {
        return false;
    }
    let area = Window::new(h).and_then(Window::client).unwrap_or_default();
    windowing::fill(windowing::handle(wp as i64), area, colors.chrome);
    true
}

/// # Safety
/// The windows are null or belong to this thread, and the tooltip is a
/// standard one. The label is terminated and readable for this call.
#[no_mangle]
pub unsafe extern "C" fn control_tip(
    tips: *mut c_void,
    parent: *mut c_void,
    h: *mut c_void,
    label: *mut u16,
) {
    let (Some(tips), Some(control)) = (Window::new(tips), Window::new(h)) else {
        return;
    };
    let mut tool = tagTOOLINFOW {
        cbSize: size_of::<tagTOOLINFOW>() as u32,
        uFlags: 1 | 16,
        hwnd: parent,
        uId: control.number() as u64,
        lpszText: label,
        ..Default::default()
    };
    // SAFETY: TTM_ADDTOOLW reads one local record and copies the label
    // before it returns. The tool is identified by its window handle.
    unsafe { tips.send(1024 + 50, 0, windowing::record_address(&mut tool)) };
}

/// The Windows control images that suit the current palette. A tree or a
/// report keeps its modern selection when the light palette is in use.
fn control_images(rows: bool) -> Option<WideText<'static>> {
    if ui_colors().dark {
        WideText::new(wide_str!("DarkMode_Explorer"))
    } else if rows {
        WideText::new(wide_str!("Explorer"))
    } else {
        None
    }
}

/// Give one control the current colors. Every step can dispatch a message
/// that closes the control or publishes another palette, so each one reads
/// the palette and checks the class again.
fn color_control(h: Window) {
    match h.class() {
        Class::Tree => {
            h.set_theme(control_images(true));
            h.ask_class(ClassAsk::TreeBack(ui_colors().field));
            h.ask_class(ClassAsk::TreeText(ui_colors().text));
            h.ask_class(ClassAsk::TreeLines(ui_colors().muted));
        }
        Class::Report => {
            h.set_theme(control_images(true));
            h.ask_class(ClassAsk::ReportBack(ui_colors().field));
            h.ask_class(ClassAsk::ReportTextBack(ui_colors().field));
            h.ask_class(ClassAsk::ReportText(ui_colors().text));
            let header = h.ask_class(ClassAsk::ReportHeader);
            if let Some(header) = header.and_then(Window::from_number) {
                header.set_theme(control_images(false));
            }
        }
        Class::Toolbar => {
            h.set_theme(control_images(false));
            h.hook(Hook::BarBackground);
            let tips = h.ask_class(ClassAsk::ToolbarTips);
            if let Some(tips) = tips.and_then(Window::from_number) {
                tips.set_theme(control_images(false));
            }
        }
        Class::Tabs => {
            // The document tabs always draw themselves.
            let drawn = ui_colors().dark || h.raw() == app().tab.get();
            let style = h.style();
            h.set_style(if drawn { style | 8192 } else { style & !8192 });
            h.set_theme(control_images(false));
        }
        Class::StatusBar | Class::Text | Class::List | Class::Button | Class::Choice => {
            h.set_theme(control_images(false));
        }
        Class::Slider | Class::Other => {}
    }
}

/// # Safety
/// The control is null or belongs to this thread. Its messages can run any
/// code of the editor, so no view of the preferences may be open.
#[no_mangle]
pub unsafe extern "C" fn theme_control(h: *mut c_void) {
    include_control(h, 0);
}

extern "C" fn include_control(h: *mut c_void, _: i64) -> i32 {
    if let Some(control) = Window::new(h).filter(|_| editor_available()) {
        color_control(control);
    }
    1
}

/// Answer a control that asks its parent for colors. Fields and lists use
/// the field color, and so does a read-only edit that asks as a label.
fn color_reply(msg: u32, dc: *mut c_void, control: Option<Window>) -> i64 {
    let is_field = match msg {
        307 | 308 => true,
        312 => control.is_some_and(|h| h.class() == Class::Text),
        _ => false,
    };
    let colors = ui_colors();
    let ink = if control.is_some_and(|h| !h.is_enabled()) {
        colors.muted
    } else {
        colors.text
    };
    let back = if is_field {
        colors.field
    } else {
        colors.chrome
    };
    windowing::control_brush(dc, ink, back)
}

/// Paint one tab of a dark tab control, with a line above the open one.
///
/// # Safety
/// The context was lent with the message being dispatched.
unsafe fn paint_tab(item: tagDRAWITEMSTRUCT) {
    let open = item.itemState & 1 != 0;
    let title = Window::new(item.hwndItem).map_or([0; 256], |tabs| tabs.tab_label(item.itemID));
    let colors = ui_colors();
    let back = if open { colors.active } else { colors.inactive };
    windowing::fill(item.hDC, item.rcItem, back);
    // SAFETY: the context is still lent, and nothing else saves it here.
    let Some(_saved) = (unsafe { SavedDc::save(item.hDC) }) else {
        return;
    };
    if let Some(title) = WideText::new(&title) {
        windowing::center_label(item.hDC, item.rcItem, title, colors.text);
    }
    if open {
        let line = tagRECT {
            bottom: item.rcItem.top.saturating_add(2),
            ..item.rcItem
        };
        windowing::fill(item.hDC, line, colors.accent);
    }
}

/// What to answer a toolbar that reports a custom draw stage. The first
/// answer asks to be told before each button is painted. The second says
/// that the colors of that button have been stored in the record.
///
/// # Safety
/// `lp` was lent by a toolbar with NM_CUSTOMDRAW.
unsafe fn bar_reply(lp: i64, colors: &InterfacePalette) -> Option<i64> {
    // SAFETY: the caller names the kind of record.
    match unsafe { lent::bar_stage(lp) }? {
        1 => Some(32),
        65537 => {
            // SAFETY: this is the stage before one button.
            unsafe { lent::color_button(lp, colors) };
            Some(8388608 | 131072)
        }
        _ => None,
    }
}

/// Windows always writes the headings of list groups in dark blue. Ask to
/// be told when one is done, and write it again in the text color.
fn heading_reply(list: *mut c_void, heading: lent::Heading) -> Option<i64> {
    match heading.stage {
        1 => Some(16),
        2 => {
            let list = Window::new(list)?;
            let title = list.group_label(heading.group);
            let font = list.ask(Ask::Font);
            let colors = ui_colors();
            // The line and the arrow after the words stay as they are.
            let margin = MulDiv(12, list.dpi(), 96);
            // SAFETY: the context is lent until this message returns, and
            // nothing else saves it here.
            let _saved = unsafe { SavedDc::save(heading.dc) }?;
            let text = WideText::new(&title)?;
            windowing::relabel(heading.dc, heading.text, margin, text, font, colors);
            Some(0)
        }
        _ => None,
    }
}

/// The answer of the dark palette to one message, if it has one.
///
/// # Safety
/// The arguments are those of the message being dispatched to this window.
unsafe fn dark_reply(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> Option<i64> {
    match msg {
        307..=310 | 312 => {
            let dc = windowing::handle(wp as i64);
            Some(color_reply(msg, dc, Window::from_number(lp)))
        }
        20 => erase_dark(h, wp).then_some(1),
        78 => {
            // SAFETY: WM_NOTIFY lends a record that begins with a header.
            let notice = unsafe { lent::notice(lp) }.filter(|notice| notice.code == -12)?;
            match Window::new(notice.from)?.class() {
                // SAFETY: a toolbar sent this record for custom drawing.
                Class::Toolbar => unsafe { bar_reply(lp, &ui_colors()) },
                // SAFETY: a list view sent this record for custom drawing.
                Class::Report => heading_reply(notice.from, unsafe { lent::heading(lp) }?),
                _ => None,
            }
        }
        43 => {
            // SAFETY: WM_DRAWITEM lends one drawing record.
            let item = unsafe { lent::drawing(lp) }?;
            if item.CtlType != 101 || item.hwndItem == app().tab.get() {
                return None;
            }
            // SAFETY: the context is lent until this message returns.
            unsafe { paint_tab(item) };
            Some(1)
        }
        _ => None,
    }
}

/// # Safety
/// Windows calls this for a themed window, with the arguments of one
/// message.
unsafe extern "C" fn palette_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _id: u64,
    _data: u64,
) -> i64 {
    if editor_available() {
        // Windows reports new system colors and settings to the main window.
        if matches!(msg, 21 | 26) && h == app().main.get() {
            // SAFETY: the editor closes every view of the preferences
            // before it lets Windows dispatch a message.
            unsafe { theme_update() };
        }
        if !HIGH_CONTRAST.get() && ui_colors().dark {
            // SAFETY: these are the arguments of the current message.
            if let Some(reply) = unsafe { dark_reply(h, msg, wp, lp) } {
                return reply;
            }
        }
    }
    // SAFETY: forward the original arguments unchanged.
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// Give a window, its frame and all its controls the current colors. Any
/// step can close the window.
fn color_window(h: Window) {
    h.darken_frame(ui_colors().dark);
    h.hook(Hook::Palette);
    h.theme_children();
    if h.exists() {
        h.redraw_all();
    }
}

/// # Safety
/// The window is null or belongs to this thread. Its messages can run any
/// code of the editor, so no view of the preferences may be open.
#[no_mangle]
pub unsafe extern "C" fn theme_apply(h: *mut c_void) {
    if let Some(window) = Window::new(h).filter(|_| editor_available()) {
        color_window(window);
    }
}

/// # Safety
/// No edit of the preferences may be open on this thread. Repainting can
/// run any code of the editor.
#[no_mangle]
pub unsafe extern "C" fn theme_update() {
    if !editor_available() {
        return;
    }
    let (system_dark, contrast) = (windowing::apps_use_dark(), windowing::high_contrast());
    let editor = app();
    let colors = {
        // SAFETY: the view ends with the choice of a palette, before any
        // window hears about it.
        let prefs = unsafe { PlanRef::from_raw(editor.prefs.get()) };
        let mode = prefs.text(c"interfaceTheme");
        interface_colors(mode, system_dark, contrast, |index| GetSysColor(index))
    };
    HIGH_CONTRAST.set(contrast);
    set_ui_colors(colors);
    if let Some(main) = Window::new(editor.main.get()) {
        color_window(main);
    }
}

/// # Safety
/// Forward a message of a live window of this thread, unchanged.
#[no_mangle]
pub unsafe extern "C" fn sash_default(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    width: bool,
) -> i64 {
    match msg {
        32 => {
            if width {
                SystemCursor::Horizontal
            } else {
                SystemCursor::Vertical
            }
            .show();
            1
        }
        15 => {
            // SAFETY: this is the window's own WM_PAINT. The session ends
            // before this message returns.
            if let Some(paint) = unsafe { PaintSession::begin(h, msg, wp) } {
                if let Some(area) = paint.update_rect() {
                    windowing::fill(paint.dc(), area, ui_colors().border);
                }
            }
            0
        }
        // SAFETY: forward the original arguments unchanged.
        _ => unsafe { DefSubclassProc(h, msg, wp, lp) },
    }
}

// Keep the last position and page of each distinct dialog. Limit retained
// entries, including dialogs whose title comes from a plan or a catalog.
const DIALOG_LIMIT: i32 = 128;

/// Where dialogs are remembered, from the dialogMemory preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DialogStore {
    Saved,
    Session,
    Never,
}

impl DialogStore {
    fn chosen(prefs: PlanRef<'_>) -> Self {
        match prefs.text(c"dialogMemory").to_bytes() {
            b"session" => Self::Session,
            b"never" => Self::Never,
            _ => Self::Saved,
        }
    }
}

/// Titles can hold any text, so each entry is named by a hash of it.
fn dialog_key(title: &[u16]) -> CString {
    let hash = fnv64(14695981039346656037, title.iter().copied());
    CString::new(format!("{hash:016x}")).unwrap_or_default()
}

/// Find the entry of one dialog, or create it and forget the oldest.
fn dialog_node(mut store: PlanEdit<'_>, key: &CStr, create: bool) -> *mut Json {
    if store.view().kind() != OBJECT {
        return null_mut();
    }
    if !create {
        return store.field(key).as_mut_ptr();
    }
    if !store.view().has(key) {
        for _ in DIALOG_LIMIT..=store.view().count() {
            store.remove(0);
        }
    }
    store.ensure_object(key).as_mut_ptr()
}

/// The result stays valid until its store is cleared, replaced or pruned.
///
/// # Safety
/// No view or edit of the preferences or the session store is open on
/// this thread.
unsafe fn dialog_lookup(title: &[u16], create: bool) -> *mut Json {
    if title.is_empty() || !editor_available() {
        return null_mut();
    }
    let key = dialog_key(title);
    let editor = app();
    // SAFETY: this edit is the only access to the preferences. It ends
    // here, and nothing below calls Windows.
    let mut prefs = unsafe { PlanEdit::from_raw(editor.prefs.get()) };
    if DialogStore::chosen(prefs.view()) == DialogStore::Saved {
        let positions = if create {
            prefs.ensure_object(c"dialogPositions")
        } else {
            prefs.field(c"dialogPositions")
        };
        return dialog_node(positions, &key, create);
    }
    SESSION.with_borrow_mut(|session| {
        if create {
            session.get_or_insert_with(json::Owned::empty_object);
        }
        let store = session.as_mut();
        store.map_or(null_mut(), |s| dialog_node(s.edit(), &key, create))
    })
}

/// As above, but nothing is kept or found if positions are turned off.
///
/// # Safety
/// The same as for dialog_lookup.
unsafe fn dialog_place_entry(title: &[u16], create: bool) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    // SAFETY: the view ends with this comparison.
    let store = DialogStore::chosen(unsafe { PlanRef::from_raw(app().prefs.get()) });
    if store == DialogStore::Never {
        return null_mut();
    }
    // SAFETY: the caller vouches for the stores.
    unsafe { dialog_lookup(title, create) }
}

/// # Safety
/// The title is null, or terminated and readable for this call. No view or
/// edit of the preferences is open. The caller uses the entry before it
/// asks for another one or lets Windows dispatch a message.
#[no_mangle]
pub unsafe extern "C" fn dialog_details(title: *mut u16, create: bool) -> *mut Json {
    // SAFETY: the title is only read during this call.
    unsafe { dialog_lookup(wide_units(title), create) }
}

/// # Safety
/// The same as for dialog_details.
#[no_mangle]
pub unsafe extern "C" fn dialog_entry(title: *mut u16, create: bool) -> *mut Json {
    // SAFETY: the title is only read during this call.
    unsafe { dialog_place_entry(wide_units(title), create) }
}

/// # Safety
/// No entry of the session store may still be in use.
#[no_mangle]
pub unsafe extern "C" fn theme_dispose() {
    SESSION.set(None);
}

/// # Safety
/// No entry of either store and no view of the preferences is in use.
#[no_mangle]
pub unsafe extern "C" fn reset_dialog_memory() {
    SESSION.set(None);
    if editor_available() {
        // SAFETY: this edit is the only access to the preferences.
        unsafe { PlanEdit::from_raw(app().prefs.get()) }.unset(c"dialogPositions");
    }
}

/// The saved bounds of a dialog, and the density they were measured at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DialogPlace {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    dpi: f64,
}

impl DialogPlace {
    fn measured(bounds: tagRECT, dpi: i32) -> Self {
        let (width, height) = windowing::extent(bounds);
        Self {
            x: bounds.left.into(),
            y: bounds.top.into(),
            width: width.into(),
            height: height.into(),
            dpi: dpi.into(),
        }
    }

    /// An entry can hold other details of a dialog without its position.
    fn read(entry: PlanRef<'_>) -> Option<Self> {
        if !entry.has(c"x") || !entry.has(c"y") {
            return None;
        }
        Some(Self {
            x: entry.num(c"x"),
            y: entry.num(c"y"),
            width: entry.num(c"width"),
            height: entry.num(c"height"),
            dpi: entry.number(c"dpi", 96.0),
        })
    }

    fn write(self, mut entry: PlanEdit<'_>) {
        for (name, value) in [
            (c"x", self.x),
            (c"y", self.y),
            (c"width", self.width),
            (c"height", self.height),
            (c"dpi", self.dpi),
        ] {
            entry.set_number(name, value);
        }
    }

    /// The bounds to ask for. A dialog that cannot be resized keeps its
    /// current size, and any other is never made smaller than that.
    fn bounds(self, current: tagRECT, dpi: i32, sizeable: bool) -> tagRECT {
        let (mut width, mut height) = windowing::extent(current);
        if sizeable {
            let ratio = f64::from(dpi) / clamp(self.dpi, 96.0, 768.0);
            let scale = |saved: f64, least: i32| {
                clamp(round(saved * ratio), f64::from(least), 32768.0) as i32
            };
            width = scale(self.width, width);
            height = scale(self.height, height);
        }
        let corner = |value| clamp(value, -1000000.0, 1000000.0) as i32;
        let (left, top) = (corner(self.x), corner(self.y));
        tagRECT {
            left,
            top,
            right: left.saturating_add(width),
            bottom: top.saturating_add(height),
        }
    }
}

/// Keep a dialog on its monitor. The top left corner wins if a dialog
/// with a fixed size is larger than the working area.
fn fit_work_area(bounds: tagRECT, work: tagRECT, sizeable: bool) -> tagRECT {
    let (mut width, mut height) = windowing::extent(bounds);
    if sizeable {
        let (widest, tallest) = windowing::extent(work);
        width = width.min(widest);
        height = height.min(tallest);
    }
    let left = bounds.left.min(work.right.saturating_sub(width));
    let top = bounds.top.min(work.bottom.saturating_sub(height));
    let (left, top) = (left.max(work.left), top.max(work.top));
    tagRECT {
        left,
        top,
        right: left.saturating_add(width),
        bottom: top.saturating_add(height),
    }
}

/// What Windows knows about a dialog that can be remembered.
struct OpenDialog {
    title: Vec<u16>,
    bounds: tagRECT,
    dpi: i32,
}

impl OpenDialog {
    /// None if the dialog has no title or no bounds of its own. Reading
    /// the title sends a message, so the bounds are taken after it.
    fn measure(window: Window, chooser: bool) -> Option<Self> {
        if window.is_arranged() {
            return None;
        }
        let mut text = [0u16; 256];
        window.read_text(&mut text).filter(|&count| count > 0)?;
        let prefix = if chooser { "List/" } else { "" };
        let mut title: Vec<u16> = prefix.encode_utf16().collect();
        title.extend_from_slice(wide_content(&text));
        Some(Self {
            title,
            bounds: window.bounds()?,
            dpi: window.dpi(),
        })
    }
}

/// # Safety
/// No view or edit of the preferences or the session store is open.
unsafe fn store_dialog_place(window: Window, chooser: bool) {
    let Some(dialog) = OpenDialog::measure(window, chooser) else {
        return;
    };
    let place = DialogPlace::measured(dialog.bounds, dialog.dpi);
    // SAFETY: Windows is not called again while the entry is written. A
    // missing entry ignores the edit.
    place.write(unsafe { PlanEdit::from_raw(dialog_place_entry(&dialog.title, true)) });
}

/// # Safety
/// No view or edit of the preferences or the session store is open.
unsafe fn restore_dialog_place(window: Window, chooser: bool) {
    let owner = FrameOwner::capture(window.raw());
    let Some(dialog) = OpenDialog::measure(window, chooser) else {
        return;
    };
    // SAFETY: the numbers are copied before Windows is called again.
    let entry = unsafe { PlanRef::from_raw(dialog_place_entry(&dialog.title, false)) };
    let Some(place) = DialogPlace::read(entry) else {
        return;
    };
    let sizeable = window.style() & 262144 != 0;
    let wanted = place.bounds(dialog.bounds, dialog.dpi, sizeable);
    if let Some(work) = windowing::work_area(wanted).filter(|_| owner.current()) {
        window.arrange(fit_work_area(wanted, work, sizeable), 4 | 16);
    }
}

#[cfg(test)]
fn with_preferences<R>(text: &str, run: impl FnOnce(&app_preferences::Guard) -> R) -> R {
    run(&app_preferences::Guard::install(text))
}

/// Give one test its own preferences and an empty session store.
#[cfg(test)]
mod app_preferences {
    use super::*;

    pub(super) struct Guard(*mut Json);

    impl Guard {
        pub(super) fn install(text: &str) -> Self {
            SESSION.set(None);
            let prefs = json::Owned::from_bytes(text.as_bytes()).unwrap();
            Self(app().prefs.replace(prefs.into_raw()))
        }

        pub(super) fn positions(&self) -> i32 {
            // SAFETY: the test thread has no other view of its preferences.
            let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
            prefs.field(c"dialogPositions").count()
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            SESSION.set(None);
            // SAFETY: install handed this thread the only owner.
            let prefs = unsafe { json::Owned::take_root(app().prefs.replace(self.0)) };
            std::mem::drop(prefs);
        }
    }
}

#[test]
fn dialog_memory_is_bounded_and_drops_the_oldest_entry() {
    assert_eq!(&*dialog_key(&[]), c"cbf29ce484222325");
    assert_ne!(dialog_key(&[65]), dialog_key(&[66]));
    with_preferences("{}", |prefs| {
        let title = |i: u16| [68, 105, 32, i + 1, 0];
        for i in 0..140 {
            // SAFETY: each terminated title and entry is used at once.
            let mut entry = unsafe {
                let title = title(i);
                PlanEdit::from_raw(dialog_entry(title.as_ptr().cast_mut(), true))
            };
            assert_eq!(entry.view().kind(), OBJECT);
            entry.set_number(c"id", i.into());
        }
        assert_eq!(prefs.positions(), DIALOG_LIMIT);
        let id = |i: u16| {
            // SAFETY: as above.
            let entry = unsafe {
                let title = title(i);
                PlanRef::from_raw(dialog_entry(title.as_ptr().cast_mut(), false))
            };
            entry.number(c"id", -1.0)
        };
        assert_eq!((id(0), id(11)), (-1.0, -1.0));
        assert_eq!((id(12), id(139)), (12.0, 139.0));
        // SAFETY: neither an empty nor a missing title names a dialog.
        unsafe {
            assert!(dialog_entry(null_mut(), true).is_null());
            assert!(dialog_details([0u16].as_ptr().cast_mut(), true).is_null());
        }
        assert_eq!(prefs.positions(), DIALOG_LIMIT);
    });
}

#[test]
fn dialog_memory_follows_the_preference() {
    let title = wide_str!("Object").as_ptr().cast_mut();
    for (mode, saved, entry, details) in [
        (r#"{"dialogMemory":"always"}"#, 1, true, true),
        (r#"{"dialogMemory":"session"}"#, 0, true, true),
        (r#"{"dialogMemory":"never"}"#, 0, false, true),
    ] {
        with_preferences(mode, |prefs| {
            // SAFETY: the title is static and each entry is only compared.
            let found =
                |create| unsafe { [dialog_entry(title, create), dialog_details(title, create)] };
            assert_eq!(found(false), [null_mut(); 2]);
            assert_eq!(found(true).map(|e| !e.is_null()), [entry, details]);
            assert_eq!(found(false), found(true));
            assert_eq!(prefs.positions(), saved);
            // SAFETY: no entry is used again.
            unsafe { reset_dialog_memory() };
            assert_eq!(found(false), [null_mut(); 2]);
            assert_eq!(prefs.positions(), 0);
        });
    }
    // A damaged store is left alone instead of being replaced.
    with_preferences(r#"{"dialogPositions":[1,2]}"#, |prefs| {
        // SAFETY: as above.
        assert!(unsafe { dialog_entry(title, true) }.is_null());
        assert_eq!(prefs.positions(), 2);
    });
}

#[cfg(test)]
fn corners(r: tagRECT) -> (i32, i32, i32, i32) {
    (r.left, r.top, r.right, r.bottom)
}

#[test]
fn restored_dialogs_scale_with_density_and_stay_on_their_monitor() {
    let rect = |left, top, right, bottom| tagRECT {
        left,
        top,
        right,
        bottom,
    };
    let current = rect(16, 24, 302, 206);
    let place = DialogPlace::measured(rect(10, 12, 342, 226), 96);
    let mut entry = json::Owned::empty_object();
    assert_eq!(DialogPlace::read(entry.view()), None);
    place.write(entry.edit());
    assert_eq!(DialogPlace::read(entry.view()), Some(place));

    let same = place.bounds(current, 96, true);
    assert_eq!(corners(same), (10, 12, 342, 226));
    let dense = place.bounds(current, 144, true);
    assert_eq!(corners(dense), (10, 12, 508, 333));
    let fixed = place.bounds(current, 144, false);
    assert_eq!(corners(fixed), (10, 12, 296, 194));
    let small = DialogPlace {
        width: 1.0,
        height: f64::MAX,
        x: -1e9,
        y: 9.9,
        dpi: 0.0,
    };
    let limited = small.bounds(current, 96, true);
    assert_eq!(corners(limited), (-1000000, 9, -999714, 32777));

    let work = rect(-1920, 40, 0, 1040);
    let fit = |r, sizeable| corners(fit_work_area(r, work, sizeable));
    assert_eq!(
        fit(rect(-1800, 100, -1500, 300), true),
        (-1800, 100, -1500, 300)
    );
    assert_eq!(fit(rect(-100, 900, 200, 1100), true), (-300, 840, 0, 1040));
    assert_eq!(fit(rect(-5000, -50, 0, 5000), true), (-1920, 40, 0, 1040));
    // A fixed size can stick out, but its title bar stays in reach.
    assert_eq!(
        fit(rect(-100, 900, 2400, 2500), false),
        (-1920, 40, 580, 1640)
    );
}

// DialogBoxParamW is synchronous, but any handler can open another dialog
// or destroy this one before returning. Only a numeric ticket goes to Windows.
// The procedure and its original argument stay on the registering thread.
mod dialogs {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    #[derive(Clone, Copy, PartialEq)]
    enum Binding {
        Pending,
        Open(*mut c_void),
        Closed,
    }

    /// An HWND may be reused while a nested dialog is closing. This borrow
    /// identifies one registration and cannot outlive the current callback.
    #[derive(Copy, Clone)]
    pub(crate) struct DialogWindow<'a> {
        pub(crate) handle: *mut c_void,
        binding: &'a Rc<Cell<Binding>>,
    }

    impl DialogWindow<'_> {
        pub(crate) fn is_live(self) -> bool {
            self.binding.get() == Binding::Open(self.handle)
        }
    }

    /// Retain only the registration identity between messages. The
    /// handler and its state are never kept alive by this link.
    #[derive(Clone)]
    pub(crate) struct DialogLink {
        handle: *mut c_void,
        binding: Rc<Cell<Binding>>,
    }

    impl DialogLink {
        pub(crate) fn window(&self) -> Option<DialogWindow<'_>> {
            let window = DialogWindow {
                handle: self.handle,
                binding: &self.binding,
            };
            window.is_live().then_some(window)
        }
    }
    impl DialogWindow<'_> {
        pub(crate) fn link(self) -> DialogLink {
            DialogLink {
                handle: self.handle,
                binding: self.binding.clone(),
            }
        }
    }

    enum Handler {
        Native(DialogProc),
        Owned(Box<dyn Fn(DialogWindow<'_>, u32, u64, i64) -> i64>),
    }

    struct Dialog {
        ticket: i64,
        binding: Rc<Cell<Binding>>,
        proc: Handler,
        arg: i64,
        resource: i32,
    }

    thread_local! {
        static STACK: RefCell<Vec<Rc<Dialog>>> = const { RefCell::new(Vec::new()) };
        static LAST: Cell<i64> = const { Cell::new(0) };
    }

    impl Dialog {
        /// Whether this registration still has the window. Windows can
        /// reuse the same numeric handle as soon as a dialog has closed.
        fn owns(&self, h: *mut c_void) -> bool {
            self.binding.get() == Binding::Open(h)
        }

        /// The progress window is always placed by its own procedure.
        fn is_remembered(&self) -> bool {
            self.resource != 204
        }

        /// The chooser shares its titles with other dialogs.
        fn is_chooser(&self) -> bool {
            self.resource == 206
        }

        /// # Safety
        /// The system supplied this window and the arguments for this message.
        unsafe fn dispatch(&self, h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
            match &self.proc {
                // SAFETY: the native callback and argument remain registered until
                // the modal call returns, including during nested messages.
                Handler::Native(proc) => unsafe { proc(h, msg, wp, lp) },
                Handler::Owned(handler) => handler(
                    DialogWindow {
                        handle: h,
                        binding: &self.binding,
                    },
                    msg,
                    wp,
                    lp,
                ),
            }
        }

        /// Color the dialog and put it back where it was last closed.
        fn present(&self, h: *mut c_void) {
            let Some(window) = Window::new(h).filter(|w| self.owns(h) && w.exists()) else {
                return;
            };
            color_window(window);
            if self.owns(h) && self.is_remembered() {
                // SAFETY: Windows is dispatching a message, so the editor
                // has no view of the preferences open.
                unsafe { restore_dialog_place(window, self.is_chooser()) };
            }
        }

        fn remember(&self, h: *mut c_void) {
            if let Some(window) = Window::new(h).filter(|_| self.is_remembered()) {
                // SAFETY: as in present.
                unsafe { store_dialog_place(window, self.is_chooser()) };
            }
        }

        /// F1 presses the Help button, if the dialog has one.
        fn press_help(&self, h: *mut c_void) -> bool {
            let id = if self.resource == 222 { 13 } else { 9 };
            let Some(window) = Window::new(h) else {
                return false;
            };
            let Some(button) = window.child(id).filter(|_| self.owns(h)) else {
                return false;
            };
            window.ask(Ask::Press(id, button));
            true
        }
    }

    struct Registration(Rc<Dialog>);

    impl Registration {
        fn push(proc: DialogProc, arg: i64, resource: i32) -> Option<Self> {
            Self::register(Handler::Native(proc), arg, resource)
        }

        fn register(proc: Handler, arg: i64, resource: i32) -> Option<Self> {
            let ticket = LAST.get().checked_add(1)?;
            LAST.set(ticket);
            let dialog = Rc::new(Dialog {
                ticket,
                binding: Rc::new(Cell::new(Binding::Pending)),
                proc,
                arg,
                resource,
            });
            STACK.with_borrow_mut(|stack| stack.push(dialog.clone()));
            Some(Self(dialog))
        }
    }

    impl Drop for Registration {
        fn drop(&mut self) {
            self.0.binding.set(Binding::Closed);
            let _ = STACK.try_with(|stack| stack.borrow_mut().retain(|d| !Rc::ptr_eq(d, &self.0)));
        }
    }

    pub(super) fn ticket(h: *mut c_void) -> Option<i64> {
        lookup(h, 0, 0).map(|entry| entry.ticket)
    }

    // Never hold a borrow of the stack over a system call or client handler.
    fn lookup(h: *mut c_void, msg: u32, arg: i64) -> Option<Rc<Dialog>> {
        if h.is_null() {
            return None;
        }
        STACK.with_borrow(|stack| {
            let target = Binding::Open(h);
            let current = stack.iter().rev().find(|d| d.binding.get() == target);
            if msg == 272 {
                // WM_INITDIALOG
                let top = stack.last()?;
                if current.is_some() || top.ticket != arg || top.binding.get() != Binding::Pending {
                    return None;
                }
                top.binding.set(target);
                return Some(top.clone());
            }
            let dialog = current?;
            if msg == 130 {
                // WM_NCDESTROY
                dialog.binding.set(Binding::Closed);
            }
            Some(dialog.clone())
        })
    }

    /// # Safety
    /// The modal host supplies this window and the arguments of one
    /// message. The registration is alive for the whole modal call.
    unsafe extern "C" fn route_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
        let Some(d) = lookup(h, msg, lp) else {
            return 0;
        };
        match msg {
            272 => {
                // SAFETY: WM_INITDIALOG brought the ticket. The procedure
                // gets the argument it was registered with instead.
                let handled = unsafe { d.dispatch(h, msg, wp, d.arg) };
                d.present(h);
                return handled;
            }
            // WM_HELP
            83 if d.press_help(h) => return 1,
            2 => d.remember(h),
            _ => {}
        }
        // Check this binding again after the synchronous calls above. The
        // last message of a window arrives once it is already closed.
        if msg != 130 && !d.owns(h) {
            return 0;
        }
        // SAFETY: these are the original arguments of the message.
        unsafe { d.dispatch(h, msg, wp, lp) }
    }

    /// A modeless control strip lives beyond CreateDialogParamW. Keep the
    /// registration with its owner and pin the callback during dispatch.
    /// Capture a Weak handle when the owner also needs to reach this window.
    pub(crate) struct ModelessDialog {
        registration: Registration,
        closing: Cell<bool>,
    }

    impl ModelessDialog {
        pub(crate) fn new(
            resource: u16,
            handler: impl Fn(DialogWindow<'_>, u32, u64, i64) -> i64 + 'static,
        ) -> Option<Self> {
            if !on_editor_thread() {
                return None;
            }
            Some(Self {
                registration: Registration::register(
                    Handler::Owned(Box::new(handler)),
                    0,
                    i32::from(resource),
                )?,
                closing: Cell::new(false),
            })
        }

        /// # Safety
        /// Use a live editor owner and the resource expected by the handler.
        /// The resource and callback must support modeless dispatch.
        pub(crate) unsafe fn open(&self, owner: *mut c_void) -> bool {
            let d = &self.registration.0;
            if d.binding.get() != Binding::Pending {
                return false;
            }
            let instance = app().instance.get();
            let resource = std::ptr::without_provenance_mut(d.resource as usize);
            // SAFETY: only the single-use ticket crosses into Windows.
            let h =
                unsafe { native_modeless(instance, resource, owner, route_modeless, d.ticket) };
            if h.is_null() {
                d.binding.set(Binding::Closed);
                return false;
            }
            self.window().is_some_and(|w| w.handle == h)
        }

        pub(crate) fn window(&self) -> Option<DialogWindow<'_>> {
            let binding = &self.registration.0.binding;
            let Binding::Open(handle) = binding.get() else {
                return None;
            };
            Some(DialogWindow { handle, binding })
        }

        /// Only the creating thread can hold the registration. Windows
        /// retires this binding before its callback sees WM_NCDESTROY.
        pub(crate) fn close(&self) {
            let Some(window) = self.window().and_then(|w| Window::new(w.handle)) else {
                return;
            };
            if self.closing.replace(true) {
                return;
            }
            window.destroy();
            self.closing.set(false);
        }
    }

    impl Drop for ModelessDialog {
        fn drop(&mut self) {
            // At thread exit the window manager retires this thread's
            // windows. Never dispatch back into a destroyed TLS registry.
            if STACK.try_with(|_| ()).is_ok() {
                self.close();
            }
        }
    }

    /// # Safety
    /// Windows supplies this window and the arguments of one message.
    unsafe extern "C" fn route_modeless(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
        let Some(d) = lookup(h, msg, lp) else {
            return 0;
        };
        // SAFETY: Windows supplies the message. No registry borrow crosses
        // the call. Child strips keep their resource layout and positioning.
        unsafe { d.dispatch(h, msg, wp, if msg == 272 { d.arg } else { lp }) }
    }

    #[test]
    fn modeless_window_loses_its_binding_before_a_handle_can_be_reused() {
        with_test_editor(|| {
            let h = std::ptr::dangling_mut::<u8>().cast();
            let first = ModelessDialog::new(234, |_, _, _, _| 0).unwrap();
            assert!(first.window().is_none());
            let held = lookup(h, 272, first.registration.0.ticket).unwrap();
            let old = first.window().unwrap();
            let frame = FrameOwner::capture(h);
            assert!(frame.current());
            assert!(old.is_live());
            lookup(h, 130, 0).unwrap();
            let second = ModelessDialog::new(234, |_, _, _, _| 0).unwrap();
            lookup(h, 272, second.registration.0.ticket).unwrap();
            assert!(second.window().unwrap().is_live());
            assert!(FrameOwner::capture(h).current());
            assert!(!frame.current());
            assert!(!old.is_live());
            assert!(first.window().is_none() && held.binding.get() == Binding::Closed);
            lookup(h, 130, 0).unwrap();
        });
    }

    /// # Safety
    /// Pass valid host handles and a resource ID or terminated name. The
    /// handler and anything referenced by arg must outlive the modal call.
    #[no_mangle]
    pub unsafe extern "C" fn native_dialog(
        instance: *mut c_void,
        resource: *mut u16,
        owner: *mut c_void,
        proc: DialogProc,
        arg: i64,
    ) -> i64 {
        if !on_editor_thread() {
            return -1;
        }
        let id = u16::try_from(resource.addr()).unwrap_or(0);
        let Some(registration) = Registration::push(proc, arg, id.into()) else {
            return -1;
        };
        let ticket = registration.0.ticket;
        // SAFETY: native_modal returns after closing its modal window.
        unsafe { native_modal(instance, resource, owner, route_dialog, ticket) }
    }

    /// # Safety
    /// The owner must be a live window or null. Use a dialog resource from
    /// this module and handle only messages supported by that resource.
    pub(crate) unsafe fn run_dialog(
        owner: *mut c_void,
        resource: u16,
        handler: impl Fn(DialogWindow<'_>, u32, u64, i64) -> i64 + 'static,
    ) -> i64 {
        if !on_editor_thread() {
            return -1;
        }
        let Some(registration) =
            Registration::register(Handler::Owned(Box::new(handler)), 0, i32::from(resource))
        else {
            return -1;
        };
        let (instance, ticket) = (app().instance.get(), registration.0.ticket);
        let resource = std::ptr::without_provenance_mut(usize::from(resource));
        // SAFETY: only a ticket crosses into Windows. The callback owns its
        // captures and any in-flight dispatch pins the registration.
        unsafe { native_modal(instance, resource, owner, route_dialog, ticket) }
    }

    /// Lend a single modal form to one callback at a time. Nested sends
    /// can still close the window but cannot borrow an in-progress edit.
    /// The form is returned on cancellation and creation failure as well.
    ///
    /// # Safety
    /// Use a live owner or null and a resource matching the handler. Use
    /// only for handlers that may ignore recursive notifications. A
    /// callback must check the window after calls that can destroy it.
    pub(crate) unsafe fn run_form<T: 'static>(
        owner: *mut c_void,
        resource: u16,
        state: T,
        dispatch: unsafe fn(&mut T, DialogWindow<'_>, u32, u64, i64) -> i64,
    ) -> (i64, T) {
        let slot = Rc::new(Cell::new(Some(state)));
        let callback = slot.clone();
        let handler = move |window: DialogWindow<'_>, msg, wp, lp| {
            let Some(mut state) = callback.take() else {
                return 0;
            };
            // SAFETY: the registered dialog is dispatching this message.
            let handled = unsafe { dispatch(&mut state, window, msg, wp, lp) };
            callback.set(Some(state));
            handled
        };
        // SAFETY: the caller vouches for the owner and the resource.
        let result = unsafe { run_dialog(owner, resource, handler) };
        // DialogBox returns only after all synchronous callbacks unwind.
        (
            result,
            slot.take().expect("modal callback returned its state"),
        )
    }

    #[test]
    fn owned_dialog_survives_close_during_a_callback() {
        let window = std::ptr::dangling_mut::<u8>().cast();
        let held = Rc::new(Cell::new(false));
        let marker = held.clone();
        let owner = Registration::register(
            Handler::Owned(Box::new(move |bound, _, _, _| {
                assert!(bound.is_live());
                let closed = lookup(bound.handle, 130, 0).unwrap();
                assert!(!bound.is_live());
                assert!(closed.binding.get() == Binding::Closed);
                marker.set(true);
                1
            })),
            0,
            208,
        )
        .unwrap();
        let callback = lookup(window, 272, owner.0.ticket).unwrap();
        // SAFETY: the test handler only compares handles. No native calls.
        assert_eq!(unsafe { callback.dispatch(window, 273, 1, 0) }, 1);
        assert!(held.get());
        assert!(lookup(window, 273, 0).is_none());
        std::mem::drop(owner);
        assert_eq!(Rc::strong_count(&held), 2);
        std::mem::drop(callback);
        assert_eq!(Rc::strong_count(&held), 1);
    }

    #[test]
    fn nested_dialogs_reject_stale_tickets_and_reused_handles() {
        let first = std::ptr::dangling_mut::<u8>().cast();
        let second = std::ptr::dangling_mut::<u16>().cast();
        let outer = Registration::push(route_dialog, 11, 203).unwrap();
        let key = outer.0.ticket;
        assert!(lookup(first, 272, 0).is_none());
        assert_eq!(lookup(first, 272, key).unwrap().arg, 11);
        assert!(lookup(first, 272, key).is_none());
        {
            let nested = Registration::push(route_dialog, 22, 204).unwrap();
            let ticket = nested.0.ticket;
            assert!(lookup(first, 272, ticket).is_none());
            assert_eq!(lookup(second, 272, ticket).unwrap().arg, 22);
            assert_eq!(lookup(first, 273, 0).unwrap().arg, 11);
            let held = lookup(second, 130, 0).unwrap();
            assert!(held.binding.get() == Binding::Closed);
            assert!(lookup(second, 273, 0).is_none());
            assert!(lookup(second, 272, ticket).is_none());
            let reused = Registration::push(route_dialog, 33, 204).unwrap();
            assert_eq!(lookup(second, 272, reused.0.ticket).unwrap().arg, 33);
            assert!(held.binding.get() == Binding::Closed);
        }
        assert!(lookup(second, 275, 0).is_none());
        assert!(std::thread::spawn(
            || lookup(std::ptr::dangling_mut::<u8>().cast(), 273, 0).is_none()
        )
        .join()
        .unwrap());
        std::mem::drop(outer);
        assert!(lookup(first, 273, 0).is_none());
        assert!(STACK.with_borrow(Vec::is_empty));
    }

    /// Open a registration for a window that is not a real dialog.
    #[cfg(test)]
    pub(super) fn with_dialog<R>(h: *mut c_void, run: impl FnOnce(DialogWindow<'_>) -> R) -> R {
        let held = Registration::register(Handler::Owned(Box::new(|_, _, _, _| 0)), 0, 208);
        let held = held.unwrap();
        let dialog = lookup(h, 272, held.0.ticket).unwrap();
        run(DialogWindow {
            handle: h,
            binding: &dialog.binding,
        })
    }

    /// Close that window's registration, as WM_NCDESTROY does.
    #[cfg(test)]
    pub(super) fn close_dialog(h: *mut c_void) {
        lookup(h, 130, 0).unwrap();
    }
}
pub use dialogs::native_dialog;
pub(crate) use dialogs::{run_dialog, run_form, DialogLink, DialogWindow, ModelessDialog};

/// The messages of a list view and of its header.
///
/// A list view copies each text and record before the message returns. It
/// can also notify its owner during nearly all of them, and the owner can
/// close the dialog. A Grid checks for its window before every message and
/// answers None once the window has gone.
mod grid {
    use super::*;

    /// The messages that carry only numbers.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum GridAsk {
        /// The image list in one slot.
        Images(u64),
        Count,
        Clear,
        /// The next row after this one that has all of these states.
        Next(i32, i64),
        Show(i32),
        /// Scroll by a horizontal and a vertical distance in pixels.
        Scroll(i32, i32),
        DropFirstColumn,
        ColumnWidth(usize, u16),
        Header,
        TopRow,
        /// The states of a row that are part of this mask.
        State(i32, u32),
        IconSpacing(i64),
        Extended(i64),
        SelectionMark(i32),
        Groups(bool),
        ClearGroups,
    }

    impl GridAsk {
        pub(super) fn parts(self) -> (u32, u64, i64) {
            match self {
                Self::Images(slot) => (2, slot, 0),
                Self::Count => (4, 0, 0),
                Self::Clear => (9, 0, 0),
                Self::Next(row, states) => (12, row as u64, states),
                Self::Show(row) => (19, row as u64, 0),
                Self::Scroll(x, y) => (20, x as u64, y.into()),
                Self::DropFirstColumn => (28, 0, 0),
                Self::ColumnWidth(index, width) => (30, index as u64, width.into()),
                Self::Header => (31, 0, 0),
                Self::TopRow => (39, 0, 0),
                Self::State(row, mask) => (44, row as u64, mask.into()),
                Self::IconSpacing(packed) => (53, 0, packed),
                Self::Extended(styles) => (54, 0, styles),
                Self::SelectionMark(row) => (67, 0, row.into()),
                Self::Groups(on) => (157, u64::from(on), 0),
                Self::ClearGroups => (160, 0, 0),
            }
        }
    }

    /// The parts of a column that a message sets.
    #[derive(Clone, Copy, Default)]
    pub(super) struct ColumnSpec<'a> {
        pub(super) title: Option<WideText<'a>>,
        pub(super) width: Option<i32>,
        pub(super) align: Option<ColumnAlign>,
    }

    impl ColumnSpec<'_> {
        /// Only the fields named by the mask are read by the list.
        pub(super) fn record(self) -> tagLVCOLUMNW {
            let mut column = tagLVCOLUMNW::default();
            if let Some(align) = self.align {
                column.mask |= 1;
                column.fmt = match align {
                    ColumnAlign::Left => 0,
                    ColumnAlign::Right => 1,
                    ColumnAlign::Center => 2,
                };
            }
            if let Some(width) = self.width {
                column.mask |= 2;
                column.cx = width;
            }
            if let Some(title) = self.title {
                column.mask |= 4;
                column.pszText = title.input();
            }
            column
        }
    }

    /// A new row, with the optional parts that it starts with.
    #[derive(Clone, Copy)]
    pub(super) struct RowSpec<'a> {
        pub(super) row: i32,
        pub(super) text: WideText<'a>,
        pub(super) image: Option<i32>,
        pub(super) tag: Option<i64>,
        pub(super) group: Option<i32>,
    }

    impl<'a> RowSpec<'a> {
        pub(super) fn new(row: i32, text: WideText<'a>) -> Self {
            Self {
                row,
                text,
                image: None,
                tag: None,
                group: None,
            }
        }

        /// Only the fields named by the mask are read by the list.
        pub(super) fn record(self) -> tagLVITEMW {
            let mut item = tagLVITEMW {
                mask: 1,
                iItem: self.row,
                pszText: self.text.input(),
                ..Default::default()
            };
            if let Some(image) = self.image {
                item.mask |= 2;
                item.iImage = image;
            }
            if let Some(tag) = self.tag {
                item.mask |= 4;
                item.lParam = tag;
            }
            if let Some(group) = self.group {
                item.mask |= 256;
                item.iGroupId = group;
            }
            item
        }
    }

    /// The header control that a list view has just named.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Header(Window);

    impl Header {
        pub(super) fn window(self) -> Window {
            self.0
        }

        pub(super) fn count(self) -> i64 {
            // SAFETY: HDM_GETITEMCOUNT takes no parameters.
            unsafe { self.0.send(4608, 0, 0) }
        }

        /// The bounds of one title, in the coordinates of the header.
        pub(super) fn bounds(self, column: usize) -> Option<tagRECT> {
            let mut rect = tagRECT::default();
            let lp = windowing::record_address(&mut rect);
            // SAFETY: HDM_GETITEMRECT writes one local rectangle.
            (unsafe { self.0.send(4608 + 7, column as u64, lp) } != 0).then_some(rect)
        }

        pub(super) fn format(self, column: usize) -> Option<i32> {
            let mut item = Self::format_record(0);
            let lp = windowing::record_address(&mut item);
            // SAFETY: HDM_GETITEMW writes the one field named by the mask
            // of this local record.
            (unsafe { self.0.send(4608 + 11, column as u64, lp) } != 0).then_some(item.fmt)
        }

        pub(super) fn set_format(self, column: usize, format: i32) {
            let mut item = Self::format_record(format);
            let lp = windowing::record_address(&mut item);
            // SAFETY: HDM_SETITEMW reads the one field named by the mask.
            unsafe { self.0.send(4608 + 12, column as u64, lp) };
        }

        fn format_record(format: i32) -> _HD_ITEMW {
            _HD_ITEMW {
                mask: 4,
                fmt: format,
                ..Default::default()
            }
        }
    }

    /// A list view, with the check that says whether it is still there.
    #[derive(Clone, Copy)]
    pub(super) struct Grid<L> {
        window: Window,
        is_open: L,
    }

    impl<L: Fn() -> bool> Grid<L> {
        /// # Safety
        /// The window is a standard Unicode list view of this thread for as
        /// long as the check answers true. It copies every text and record
        /// before a message returns, and no subclass changes that.
        pub(super) unsafe fn new(window: Window, is_open: L) -> Self {
            Self { window, is_open }
        }

        pub(super) fn window(&self) -> Window {
            self.window
        }

        pub(super) fn live(&self) -> bool {
            (self.is_open)()
        }

        pub(super) fn ask(&self, question: GridAsk) -> Option<i64> {
            let (msg, wp, lp) = question.parts();
            // SAFETY: the window is a list view while the check holds, and
            // the parameters of these messages are numbers.
            self.live()
                .then(|| unsafe { self.window.send(4096 + msg, wp, lp) })
        }

        /// An answer that only counts if the list is still there.
        pub(super) fn answer(&self, question: GridAsk) -> Option<i32> {
            let answer = self.ask(question)? as i32;
            self.live().then_some(answer)
        }

        /// Lend one record for the length of a message.
        ///
        /// # Safety
        /// The message takes a record of this type. Each address in a field
        /// that the message reads is valid until it returns.
        unsafe fn lend<T>(&self, msg: u32, wp: u64, record: &mut T) -> Option<i64> {
            let lp = windowing::record_address(record);
            // SAFETY: the window is a list view while the check holds. The
            // record stays borrowed until the message has returned.
            self.live()
                .then(|| unsafe { self.window.send(4096 + msg, wp, lp) })
        }

        pub(super) fn header(&self) -> Option<Header> {
            let header = Window::from_number(self.ask(GridAsk::Header)?)?;
            self.live().then_some(Header(header))
        }

        /// The bounds of a whole row (0), its icon (1) or its label (2).
        pub(super) fn row_bounds(&self, row: i32, part: i32) -> Option<tagRECT> {
            let mut rect = tagRECT {
                left: part,
                ..Default::default()
            };
            // SAFETY: LVM_GETITEMRECT rewrites one rectangle.
            let found = unsafe { self.lend(14, row as u64, &mut rect) }?;
            (found != 0 && self.live()).then_some(rect)
        }

        pub(super) fn cell_bounds(&self, row: i32, column: i32) -> Option<tagRECT> {
            let mut rect = tagRECT {
                top: column,
                ..Default::default()
            };
            // SAFETY: LVM_GETSUBITEMRECT rewrites one rectangle.
            let found = unsafe { self.lend(56, row as u64, &mut rect) }?;
            (found != 0 && self.live()).then_some(rect)
        }

        pub(super) fn tag(&self, row: i32) -> Option<i64> {
            let mut item = tagLVITEMW {
                mask: 4,
                iItem: row,
                ..Default::default()
            };
            // SAFETY: LVM_GETITEMW writes the number named by the mask.
            let found = unsafe { self.lend(75, 0, &mut item) }?;
            (row >= 0 && found != 0).then_some(item.lParam)
        }

        pub(super) fn set_tag(&self, row: i32, tag: i64) -> Option<i64> {
            let mut item = tagLVITEMW {
                mask: 4,
                iItem: row,
                lParam: tag,
                ..Default::default()
            };
            // SAFETY: LVM_SETITEMW reads the number named by the mask.
            unsafe { self.lend(76, 0, &mut item) }
        }

        /// Change the masked states of one row, or of all rows for -1.
        pub(super) fn set_state(&self, row: i32, mask: u32, state: u32) -> Option<i64> {
            let mut item = tagLVITEMW {
                stateMask: mask,
                state,
                ..Default::default()
            };
            // SAFETY: LVM_SETITEMSTATE reads only the two state fields.
            unsafe { self.lend(43, row as u64, &mut item) }
        }

        pub(super) fn insert(&self, row: RowSpec<'_>) -> Option<i32> {
            let mut item = row.record();
            // SAFETY: LVM_INSERTITEMW reads the fields named by the mask.
            // The text is terminated and stays borrowed.
            let added = unsafe { self.lend(77, 0, &mut item) }? as i32;
            (added >= 0).then_some(added)
        }

        pub(super) fn set_cell(&self, row: i32, column: i32, text: WideText<'_>) -> Option<i64> {
            let mut cell = tagLVITEMW {
                iSubItem: column,
                pszText: text.input(),
                ..Default::default()
            };
            // SAFETY: LVM_SETITEMTEXTW reads the column and its text, which
            // is terminated and stays borrowed.
            unsafe { self.lend(116, row as u64, &mut cell) }
        }

        pub(super) fn insert_column(&self, index: usize, column: ColumnSpec<'_>) -> Option<i64> {
            let mut column = column.record();
            // SAFETY: LVM_INSERTCOLUMNW reads the fields named by the mask.
            // The title is terminated and stays borrowed.
            unsafe { self.lend(97, index as u64, &mut column) }
        }

        pub(super) fn set_column(&self, index: usize, column: ColumnSpec<'_>) -> Option<i64> {
            let mut column = column.record();
            // SAFETY: as for insert_column, with LVM_SETCOLUMNW.
            unsafe { self.lend(96, index as u64, &mut column) }
        }

        pub(super) fn add_group(&self, id: i32, caption: WideText<'_>) -> Option<i64> {
            let mut group = tagLVGROUP {
                cbSize: size_of::<tagLVGROUP>() as u32,
                mask: 1 | 16 | 4,
                pszHeader: caption.input(),
                iGroupId: id,
                stateMask: 8,
                state: 8,
                ..Default::default()
            };
            // SAFETY: LVM_INSERTGROUP reads a record that names its size.
            // The caption is terminated and stays borrowed.
            unsafe { self.lend(145, u64::MAX, &mut group) }
        }

        /// The columns from left to right, if there are exactly this many.
        pub(super) fn column_order(&self, count: usize) -> Option<Vec<i32>> {
            if self.header()?.count() != count as i64 {
                return None;
            }
            let mut order = vec![-1i32; count];
            let lp = order.as_mut_ptr().expose_provenance() as i64;
            if !self.live() {
                return None;
            }
            // SAFETY: LVM_GETCOLUMNORDERARRAY writes at most this many
            // numbers into the new vector.
            let copied = unsafe { self.window.send(4096 + 59, count as u64, lp) };
            (copied != 0 && self.live()).then_some(order)
        }

        /// Give a list its images. It destroys them when it closes, so the
        /// slot has to be empty and the images must not be shared.
        pub(super) fn give_images(&self, images: ReportImages, slot: u64) -> bool {
            if !self.live()
                || self.window.style() & 0x40 != 0
                || self.ask(GridAsk::Images(slot)) != Some(0)
                || !self.live()
            {
                return false;
            }
            let images = images.release().expose_provenance() as i64;
            // SAFETY: the list owns the images from here on, even if this
            // message closes it before returning.
            unsafe { self.window.send(4096 + 3, slot, images) };
            self.live()
        }

        /// Append a row and fill in its cells from left to right.
        pub(super) fn add_row(&self, cells: &[WideText<'_>], tag: Option<i64>) -> Option<i32> {
            let (&first, others) = cells.split_first()?;
            let row = self.ask(GridAsk::Count)? as i32;
            let row = self.insert(RowSpec {
                tag,
                ..RowSpec::new(row, first)
            })?;
            for (column, &text) in (1..).zip(others) {
                self.set_cell(row, column, text)?;
            }
            Some(row)
        }

        /// Share the width of the list between the columns, and add the
        /// ones that it does not have yet. None if it closes meanwhile.
        pub(super) fn fit_columns(&self, titles: &[WideText<'_>], weights: &[i32]) -> Option<()> {
            if titles.len() != weights.len() {
                return None;
            }
            let client = self.window.client()?;
            let scrollbar = GetSystemMetricsForDpi(2, self.window.dpi() as u32);
            let width = client.right.saturating_sub(scrollbar).saturating_sub(2);
            let widths = column_widths(width, weights)?;
            let existing = self.header().map_or(0, |header| header.count().max(0));
            for (index, (&title, width)) in titles.iter().zip(widths).enumerate() {
                if (index as i64) < existing {
                    self.ask(GridAsk::ColumnWidth(index, width as u16))?;
                } else {
                    let column = ColumnSpec {
                        title: Some(title),
                        width: Some(width),
                        align: None,
                    };
                    self.insert_column(index, column)?;
                }
            }
            Some(())
        }

        /// Sort by tag, after giving the rows new tags if there are any.
        pub(super) fn sort(&self, tags: Option<&[i64]>) -> Option<()> {
            if let Some(tags) = tags {
                for row in 0..self.ask(GridAsk::Count)? as i32 {
                    if !self.live() {
                        return None;
                    }
                    let index = self.tag(row).and_then(|t| list_tag_index(t, tags.len()));
                    if let Some(index) = index {
                        self.set_tag(row, tags[index])?;
                    }
                }
            }
            let compare = compare_list_tags as *const () as i64;
            if self.live() {
                // SAFETY: LVM_SORTITEMS calls a function that compares two
                // numbers and keeps no state.
                unsafe { self.window.send(4096 + 48, 0, compare) };
            }
            Some(())
        }
    }
}
use grid::{ColumnSpec, Grid, GridAsk, Header, RowSpec};

/// One list view in a registered dialog. The borrow ends with the current
/// message. Check both its registration and its child identity whenever a
/// synchronous message could have destroyed the parent or the control.
#[derive(Clone, Copy)]
pub(crate) struct ReportList<'a> {
    window: DialogWindow<'a>,
    id: i32,
    list: Window,
}

/// Width at the dialog's original 96 DPI.
pub(crate) struct ReportColumn<'a> {
    pub(crate) title: &'a std::ffi::CStr,
    pub(crate) width: i32,
    pub(crate) align: ColumnAlign,
}

#[derive(Clone, Copy)]
pub(crate) enum ColumnAlign {
    Left,
    Right,
    Center,
}

impl ReportList<'_> {
    fn header(self) -> Option<Header> {
        self.grid().header()
    }

    pub(crate) fn single_selection(self, only_one: bool) {
        if !self.live() {
            return;
        }
        // LVS_SINGLESEL
        let style = self.list.style();
        let updated = if only_one { style | 4 } else { style & !4 };
        if updated != style && self.live() {
            self.list.set_style(updated);
        }
    }

    pub(crate) fn top_index(self) -> Option<i32> {
        self.grid().answer(GridAsk::TopRow).filter(|&row| row >= 0)
    }

    fn item_rect(self, row: i32, part: i32) -> Option<tagRECT> {
        if row < 0 {
            return None;
        }
        self.grid().row_bounds(row, part)
    }

    pub(crate) fn cell_rect(self, row: i32, column: i32) -> Option<tagRECT> {
        if row < 0 || column < 0 {
            return None;
        }
        self.grid().cell_bounds(row, column)
    }

    pub(crate) fn row_menu_point(self, row: i32) -> Option<tagPOINT> {
        let rect = self.item_rect(row, 2)?;
        let at = tagPOINT {
            x: rect.left,
            y: rect.bottom,
        };
        self.list.to_screen(at).filter(|_| self.live())
    }

    pub(crate) fn scroll_rows(self, count: i32) {
        if let Some(rect) = self.item_rect(0, 0) {
            let (_, height) = windowing::extent(rect);
            self.grid()
                .ask(GridAsk::Scroll(0, height.saturating_mul(count)));
        }
    }

    pub(crate) fn ensure_visible(self, row: i32) {
        if row >= 0 {
            self.grid().ask(GridAsk::Show(row));
        }
    }

    pub(crate) fn from_header(self, source: *mut c_void) -> bool {
        self.header()
            .is_some_and(|header| header.window().raw() == source)
    }
    pub(crate) fn from_grid(self, source: *mut c_void) -> bool {
        self.list.raw() == source && self.live()
    }

    pub(crate) fn replace_columns(self, columns: &[ReportColumn<'_>]) -> bool {
        self.load_columns(columns, None).is_some()
    }

    /// Schedule widths are already in pixels. Keep the original long
    /// labels and visibility of the header, independent of dialog DPI.
    pub(crate) fn measured_columns(self, columns: &[ReportColumn<'_>], headings: bool) -> bool {
        self.load_columns(columns, Some(headings)).is_some()
    }

    /// None if the list closes or refuses a column.
    fn load_columns(self, columns: &[ReportColumn<'_>], headings: Option<bool>) -> Option<()> {
        let grid = self.grid();
        let count = grid.header()?.count();
        if count < 0 || columns.len() > i32::MAX as usize {
            return None;
        }
        for _ in 0..count {
            grid.ask(GridAsk::DropFirstColumn).filter(|&ok| ok != 0)?;
        }
        if let Some(show) = headings {
            self.show_headings(show)?;
        }
        let dialog = self.window.window()?;
        let dpi = if headings.is_some() { 96 } else { dialog.dpi() };
        let mut caption = [0u16; 4096];
        for (index, column) in columns.iter().enumerate() {
            if headings.is_some() {
                write_wide_label(&mut caption, column.title);
            } else {
                write_wide(&mut caption[..120], column.title);
            }
            let spec = ColumnSpec {
                title: WideText::new(&caption),
                width: Some(MulDiv(column.width, dpi, 96)),
                align: Some(column.align),
            };
            grid.insert_column(index, spec).filter(|&at| at >= 0)?;
        }
        self.live().then_some(())
    }

    /// Change LVS_NOCOLUMNHEADER, then lay the frame out again.
    fn show_headings(self, show: bool) -> Option<()> {
        let check = || self.live().then_some(());
        check()?;
        let style = self.list.style();
        check()?;
        let updated = if show { style & !16384 } else { style | 16384 };
        self.list.set_style(updated);
        check()?;
        let flags = 16 | 1 | 2 | 4 | 32;
        self.list.arrange(tagRECT::default(), flags);
        check()
    }

    pub(crate) fn sort_indicator(self, index: usize, reverse: Option<bool>) {
        let Some(header) = self.header() else { return };
        let Some(format) = header.format(index) else {
            return;
        };
        // Find the header again before changing its flags.
        if self.header() == Some(header) {
            let arrow = match reverse {
                Some(true) => 512,
                Some(false) => 1024,
                None => 0,
            };
            header.set_format(index, format & !(1024 | 512) | arrow);
        }
    }

    pub(crate) fn column_edge(self, index: usize) -> Option<i32> {
        let header = self.header()?;
        let cell = header.bounds(index)?;
        if self.header() != Some(header) {
            return None;
        }
        Some(windowing::map_rect(Some(header.window()), Some(self.list), cell).right)
    }

    pub(crate) fn group_view(self, enabled: bool) {
        self.grid().ask(GridAsk::ClearGroups);
        self.grid().ask(GridAsk::Groups(enabled));
    }

    pub(crate) fn group(self, id: i32, caption: &[u16]) -> bool {
        WideText::new(caption)
            .and_then(|caption| self.grid().add_group(id, caption))
            .is_some_and(|index| index >= 0 && self.live())
    }

    pub(crate) fn insert_row(self, index: i32, text: &[u16], group: Option<i32>) -> Option<i32> {
        if index < 0 {
            return None;
        }
        let row = RowSpec {
            group,
            ..RowSpec::new(index, WideText::new(text)?)
        };
        self.grid().insert(row).filter(|_| self.live())
    }

    /// # Safety
    /// The caller retains the selected font until the list is destroyed
    /// or this operation replaces it. The dialog supplies a live base font.
    pub(crate) unsafe fn style_report(
        self,
        scale: i32,
        owned: &mut Option<crate::gdi::DrawingObject>,
    ) {
        let Some(dialog) = self.window.window().filter(|_| self.live()) else {
            return;
        };
        let base = dialog.ask(Ask::Font);
        if !self.live() {
            return;
        }
        // Return to the dialog font before releasing the previous one.
        self.list.ask(Ask::SetFont(base));
        *owned = None;
        if !self.live() {
            return;
        }
        let shape = windowing::font_shape(base).filter(|_| scale != 100);
        if let Some(mut font) = shape {
            font.lfHeight = MulDiv(font.lfHeight, scale, 100);
            *owned = crate::gdi::DrawingObject::from_logfont(font);
            if let Some(font) = owned {
                self.list.ask(Ask::SetFont(font.raw().addr() as i64));
            }
        }
        // Full row selection, double buffering, drag headers and infotips.
        self.grid().ask(GridAsk::Extended(32 | 65536 | 16 | 16384));
    }
}

pub(crate) struct ReportRedraw<'a>(ReportList<'a>);

impl Drop for ReportRedraw<'_> {
    fn drop(&mut self) {
        let report = self.0;
        if report.live() {
            report.list.ask(Ask::Redraw(true));
        }
        if report.live() {
            report.list.redraw(true);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ReportEvent {
    Return,
    Changed,
    EndEdit,
    Column(i32),
    Click { row: i32, column: i32, twice: bool },
    Key(u16),
}

impl<'a> ReportList<'a> {
    /// # Safety
    /// The resource provides a Unicode list view with this ID. Its control
    /// procedure must consume input strings and structures synchronously,
    /// without retaining addresses or replacing the child during a message.
    pub(crate) unsafe fn attach(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        let list = window.control(id).filter(|h| h.class() == Class::Report)?;
        Some(Self { window, id, list })
    }
    pub(crate) fn live(self) -> bool {
        self.window.control(self.id) == Some(self.list)
    }
    fn grid(self) -> Grid<impl Fn() -> bool + 'a> {
        // SAFETY: attach checked the class, and its caller vouched for the
        // procedure. This window is used only while it is still the same
        // child of the same registered dialog.
        unsafe { Grid::new(self.list, move || self.live()) }
    }
    pub(crate) fn configure(self) {
        self.configure_grid(true);
    }
    pub(crate) fn configure_grid(self, grid_lines: bool) {
        let styles = i64::from(grid_lines) | 32 | 65536 | 16384;
        self.grid().ask(GridAsk::Extended(styles));
    }
    pub(crate) fn columns<const N: usize>(self, titles: [&[u16]; N], weights: [i32; N]) {
        if let Some(titles) = list_labels(titles).filter(|_| self.live()) {
            self.grid().fit_columns(&titles, &weights);
        }
    }
    pub(crate) fn refill(self) -> Option<ReportRedraw<'a>> {
        if !self.live() {
            return None;
        }
        self.list.ask(Ask::Redraw(false));
        let redraw = ReportRedraw(self);
        self.grid().answer(GridAsk::Clear)?;
        Some(redraw)
    }
    pub(crate) fn insert<const N: usize>(self, values: [&[u16]; N], tag: i64) -> Option<i32> {
        let row = self.grid().add_row(&list_labels(values)?, Some(tag))?;
        self.live().then_some(row)
    }
    pub(crate) fn selected(self) -> Option<i32> {
        self.next(-1, 2)
    }
    pub(crate) fn tag(self, row: i32) -> Option<i64> {
        if row < 0 {
            return None;
        }
        self.grid().tag(row).filter(|_| self.live())
    }
    pub(crate) fn select(self, row: i32) {
        if row < 0 {
            return;
        }
        let grid = self.grid();
        grid.set_state(row, 3, 3);
        grid.ask(GridAsk::SelectionMark(row));
        grid.ask(GridAsk::Show(row));
    }
    /// Fixed column widths are measured in the dialog's original layout
    /// units. Only the checkbox style differs from a regular report.
    pub(crate) fn checked_columns<const N: usize>(
        self,
        titles: [&[u16]; N],
        widths: [i32; N],
        right: &[usize],
    ) -> bool {
        self.configure_checks(true);
        self.fixed_columns(titles, widths, right)
    }

    pub(crate) fn fixed_columns<const N: usize>(
        self,
        titles: [&[u16]; N],
        widths: [i32; N],
        right: &[usize],
    ) -> bool {
        self.add_fixed_columns(titles, widths, right).is_some()
    }

    fn add_fixed_columns<const N: usize>(
        self,
        titles: [&[u16]; N],
        widths: [i32; N],
        right: &[usize],
    ) -> Option<()> {
        let titles = list_labels(titles)?;
        for (index, (title, width)) in titles.into_iter().zip(widths).enumerate() {
            let dialog = self.window.window().filter(|_| self.live())?;
            let layout = tagRECT {
                right: width,
                ..Default::default()
            };
            let spec = ColumnSpec {
                title: Some(title),
                width: Some(dialog.pixels(layout)?.right),
                align: Some(if right.contains(&index) {
                    ColumnAlign::Right
                } else {
                    ColumnAlign::Left
                }),
            };
            let added = self.grid().insert_column(index, spec);
            added.filter(|&at| at >= 0)?;
        }
        self.live().then_some(())
    }
    pub(crate) fn pause_drawing(self) -> Option<ReportRedraw<'a>> {
        // Turning redraw on for an initially hidden list would show it.
        if !self.live() || !self.list.is_visible() {
            return None;
        }
        self.list.ask(Ask::Redraw(false));
        Some(ReportRedraw(self))
    }
    pub(crate) fn set_cell(self, row: i32, column: i32, text: &[u16]) {
        if let Some(text) = WideText::new(text).filter(|_| row >= 0 && column >= 0) {
            self.grid().set_cell(row, column, text);
        }
    }
    fn state(self, row: i32, mask: u32) -> u32 {
        if row < 0 {
            return 0;
        }
        let state = self.grid().ask(GridAsk::State(row, mask));
        state.map_or(0, |state| state as u32)
    }
    /// Row -1 means all rows.
    fn set_state(self, row: i32, mask: u32, value: u32) {
        self.grid().set_state(row, mask, value);
    }
    pub(crate) fn check_row(self, row: i32, checked: bool) {
        if row >= 0 {
            self.set_state(row, 0xf000, if checked { 2 << 12 } else { 1 << 12 })
        }
    }
    pub(crate) fn mark_all(self, selected: bool) {
        self.set_state(-1, 2, if selected { 2 } else { 0 })
    }
    pub(crate) fn mark(self, row: i32) {
        if row >= 0 {
            self.set_state(row, 2, 2)
        }
    }
    pub(crate) fn focus_row(self, row: i32) {
        if row < 0 {
            return;
        }
        if self.state(row, 2) == 0 {
            self.set_state(-1, 2, 0)
        }
        self.set_state(row, 3, 3)
    }
    fn next(self, row: i32, flags: i64) -> Option<i32> {
        let found = self.grid().answer(GridAsk::Next(row, flags));
        found.filter(|&found| found > row)
    }
    pub(crate) fn focused(self) -> Option<i32> {
        self.next(-1, 1)
    }
    pub(crate) fn column_order(self, count: usize) -> Option<Vec<i32>> {
        if !(1..=i32::MAX as usize).contains(&count) {
            return None;
        }
        self.grid().column_order(count)
    }

    pub(crate) fn selections(self) -> impl Iterator<Item = i32> + 'a {
        std::iter::successors(self.selected(), move |&i| self.next(i, 2))
    }
    /// # Safety
    /// The argument must be the complete live NMLISTVIEW from this
    /// control's LVN_ITEMCHANGED notification.
    pub(crate) unsafe fn state_change(self, lp: i64) -> Option<(i32, bool, Option<bool>)> {
        // SAFETY: the caller names the notification.
        let (row, changed) = unsafe { lent::changed_state(lp) }?;
        if row < 0 {
            return None;
        }
        let checked = if changed & 0xf000 != 0 {
            let image = self.state(row, 0xf000) >> 12;
            (1..=2).contains(&image).then_some(image == 2)
        } else {
            None
        };
        Some((row, changed & 2 != 0, checked))
    }

    pub(crate) fn focus(self) {
        if self.live() {
            self.list.focus();
        }
    }
    /// # Safety
    /// This is the original WM_NOTIFY data from a control on this thread.
    /// The notification code determines the payload type.
    pub(crate) unsafe fn event(self, wp: u64, lp: i64) -> Option<ReportEvent> {
        if wp != self.id as u64 || !self.live() {
            return None;
        }
        // SAFETY: every notification begins with this header.
        let notice = unsafe { lent::notice(lp) }?;
        if notice.from != self.list.raw() || notice.id != wp {
            return None;
        }
        match notice.code {
            -101 => Some(ReportEvent::Changed),
            -4 => Some(ReportEvent::Return),
            -180 => Some(ReportEvent::EndEdit),
            -108 => {
                // SAFETY: this list sent a column click.
                let (_, column) = unsafe { lent::cell(lp) }?;
                (column >= 0).then_some(ReportEvent::Column(column))
            }
            code @ (-2 | -3) => {
                // SAFETY: this list sent a click or a double click.
                let (row, column) = unsafe { lent::cell(lp) }?;
                (row >= 0).then_some(ReportEvent::Click {
                    row,
                    column,
                    twice: code == -3,
                })
            }
            // SAFETY: this list sent a key press.
            -155 => unsafe { lent::key(lp) }.map(ReportEvent::Key),
            _ => None,
        }
    }
}

/// Until the ownership transfer to a list view succeeds, these images
/// belong to the dialog that is preparing the rows.
pub(crate) struct ReportImages(std::ptr::NonNull<c_void>);

impl ReportImages {
    // Scale the previews down for large catalogs at high DPI. Keep the
    // same total pixel budget instead of losing the entire image list.
    fn icon_side(side: i32, capacity: i32) -> Option<i32> {
        if !(1..=1024).contains(&side) || !(1..=4096).contains(&capacity) {
            return None;
        }
        Some(side.min((16_777_216 / capacity).isqrt()))
    }

    pub(crate) fn icons(side: i32, capacity: i32) -> Option<(Self, i32)> {
        let side = Self::icon_side(side, capacity)?;
        // SAFETY: allocate an independent 24-bit image list with no mask.
        let ptr = std::ptr::NonNull::new(unsafe { ImageList_Create(side, side, 24, capacity, 1) })?;
        Some((Self(ptr), side))
    }

    pub(crate) fn push_icon(&mut self, bitmap: OwnedBitmap) -> i32 {
        // SAFETY: the source has been deselected. The list copies its pixels.
        unsafe { ImageList_Add(self.0.as_ptr(), bitmap.handle(), null_mut()) }
    }

    pub(crate) fn masked(side: i32, capacity: i32) -> Option<Self> {
        if !(1..=112).contains(&side) || !(0..=4096).contains(&capacity) {
            return None;
        }
        // SAFETY: independent color and transparency mask storage.
        std::ptr::NonNull::new(unsafe { ImageList_Create(side, side, 24 | 1, capacity, 4) })
            .map(Self)
    }

    pub(crate) fn add(&mut self, bitmap: OwnedBitmap, mask: u32) -> i32 {
        // SAFETY: the bitmap has been deselected, and can be modified while
        // building its mask. The image list retains only a copy.
        unsafe { ImageList_AddMasked(self.0.as_ptr(), bitmap.handle(), mask) }
    }

    /// Hand the images over to a list view, which has to destroy them.
    fn release(self) -> *mut c_void {
        let images = self.0.as_ptr();
        std::mem::forget(self);
        images
    }
}

impl Drop for ReportImages {
    fn drop(&mut self) {
        // SAFETY: a transferred image list is never released here.
        unsafe {
            ImageList_Destroy(self.0.as_ptr());
        }
    }
}

impl ReportList<'_> {
    /// # Safety
    /// Use on a newly created list, with the standard LVM_SETIMAGELIST
    /// implementation and no subclass that can block the transfer.
    pub(crate) unsafe fn take_images(self, images: ReportImages) -> bool {
        self.grid().give_images(images, 1)
    }

    /// # Safety
    /// Use on a new, standard icon view that owns its normal image list.
    pub(crate) unsafe fn take_icons(self, images: ReportImages, side: u16) -> bool {
        if !self.live() || side == 0 || side > 1024 {
            return false;
        }
        let grid = self.grid();
        // Double buffering and label tips.
        grid.ask(GridAsk::Extended(65536 | 16384));
        if !grid.give_images(images, 0) {
            return false;
        }
        let side = i64::from(side);
        let spacing = (side * 17 / 10) | ((side * 16 / 10) << 16);
        grid.ask(GridAsk::IconSpacing(spacing));
        self.live()
    }

    pub(crate) fn align_numbers(self, columns: std::ops::Range<usize>) {
        let format = ColumnSpec {
            align: Some(ColumnAlign::Right),
            ..Default::default()
        };
        for index in columns {
            if self.grid().set_column(index, format).is_none() {
                return;
            }
        }
    }

    pub(crate) fn set_column(self, index: i32, name: &[u16]) {
        if let (Ok(index), Some(title)) = (usize::try_from(index), WideText::new(name)) {
            let column = ColumnSpec {
                title: Some(title),
                ..Default::default()
            };
            self.grid().set_column(index, column);
        }
    }

    pub(crate) fn insert_icon(self, row: i32, label: &[u16], image: i32, tag: i64) -> Option<i32> {
        if row < 0 {
            return None;
        }
        let row = RowSpec {
            image: Some(image),
            tag: Some(tag),
            ..RowSpec::new(row, WideText::new(label)?)
        };
        self.grid().insert(row).filter(|_| self.live())
    }

    pub(crate) fn client_width(self) -> Option<i32> {
        let list = self.live().then_some(self.list)?;
        let (width, _) = windowing::extent(list.client()?);
        self.live().then_some(width)
    }

    pub(crate) fn column_width(self, index: usize, pixels: i32) {
        let width = pixels.clamp(0, i32::from(u16::MAX)) as u16;
        self.grid().ask(GridAsk::ColumnWidth(index, width));
    }

    pub(crate) fn row_checked(self, row: i32) -> bool {
        self.state(row, 0xf000) >> 12 == 2
    }

    pub(crate) fn configure_checks(self, grid_lines: bool) {
        let styles = i64::from(grid_lines) | 4 | 32 | 65536 | 16384;
        self.grid().ask(GridAsk::Extended(styles));
    }
}

impl DialogWindow<'_> {
    /// The dialog, for as long as its registration still has the window.
    fn window(self) -> Option<Window> {
        Window::new(self.handle).filter(|_| self.is_live())
    }

    /// Look up one child of the dialog. Its handle is only good until the
    /// next call that can dispatch a message.
    fn control(self, id: i32) -> Option<Window> {
        self.window()?.child(id)
    }

    /// # Safety
    /// Use only for a WM_DRAWITEM notification from a control in this
    /// dialog. The DC and control handles expire when the callback returns.
    pub(crate) unsafe fn draw_item(self, wp: u64, lp: i64) -> Option<tagDRAWITEMSTRUCT> {
        let id = i32::try_from(wp).ok().filter(|&id| id > 0)?;
        self.window()?;
        // SAFETY: the caller names the message that lent the record.
        let info = unsafe { lent::drawing(lp) }?;
        if info.CtlID != id as u32 || info.hDC.is_null() {
            return None;
        }
        let item = Window::new(info.hwndItem)?;
        (self.control(id) == Some(item)).then_some(info)
    }

    pub(crate) fn capture_child(self, id: i32) -> bool {
        // SetCapture can trigger window destruction or another capture.
        let Some(child) = self.control(id) else {
            return false;
        };
        child.capture();
        self.control(id) == Some(child) && child.has_capture()
    }

    /// Never release another window's capture.
    pub(crate) fn release_child(self, id: i32) {
        if let Some(child) = self.control(id) {
            child.release();
        }
    }

    pub(crate) fn child_point(self, id: i32, screen: tagPOINT) -> Option<tagPOINT> {
        let point = self.control(id)?.to_client(screen)?;
        self.is_live().then_some(point)
    }

    pub(crate) fn child_screen_rect(self, id: i32) -> Option<tagRECT> {
        let bounds = self.control(id)?.bounds()?;
        self.is_live().then_some(bounds)
    }

    pub(crate) fn child_client(self, id: i32) -> Option<tagRECT> {
        let client = self.control(id)?.client()?;
        self.is_live().then_some(client)
    }

    pub(crate) fn focus_child(self, id: i32) {
        self.focus_edit(id, false);
    }

    pub(crate) fn invalidate_child(self, id: i32) {
        if let Some(child) = self.control(id) {
            child.redraw(false);
        }
    }

    /// # Safety
    /// The named Unicode edit must copy cue text before returning.
    pub(crate) unsafe fn edit_cue(self, id: i32, text: &[u16]) {
        if let (Some(edit), Some(text)) = (self.control(id), WideText::new(text)) {
            // SAFETY: EM_SETCUEBANNER receives a terminated wide string,
            // and the caller vouches for the control that gets it.
            unsafe { edit.send(5376 + 1, 0, text.address()) };
        }
    }
}

impl DialogWindow<'_> {
    /// A combo box that keeps its own copy of each string. One that is
    /// drawn by its owner may keep only numbers instead.
    fn combo_handle(self, id: i32) -> Option<Window> {
        let combo = self.control(id)?;
        let style = combo.style();
        let keeps_text = style & (16 | 32) == 0 || style & 512 != 0;
        (combo.class() == Class::Choice && keeps_text).then_some(combo)
    }
    pub(crate) fn combo<'a>(
        self,
        id: i32,
        labels: impl IntoIterator<Item = &'a [u16]>,
        selected: i32,
    ) -> Option<()> {
        let combo = self.combo_handle(id)?;
        // Reset and selection can synchronously notify the owner.
        combo.ask(Ask::ClearChoices);
        for (index, label) in labels.into_iter().enumerate() {
            let label = WideText::new(label)?;
            if self.combo_handle(id)? != combo {
                return None;
            }
            let row = combo.put(Put::Choice, label);
            if usize::try_from(row).ok()? != index {
                return None;
            }
        }
        if self.combo_handle(id)? != combo {
            return None;
        }
        combo.ask(Ask::Choose(selected));
        self.is_live().then_some(())
    }
    pub(crate) fn select_combo(self, id: i32, index: i32) {
        if let Some(combo) = self.combo_handle(id) {
            combo.ask(Ask::Choose(index));
        }
    }

    pub(crate) fn combo_index(self, id: i32) -> Option<i32> {
        let index = self.combo_handle(id)?.ask(Ask::ChoiceIndex) as i32;
        (index >= 0 && self.is_live()).then_some(index)
    }

    pub(crate) fn checked(self, id: i32) -> bool {
        let checked = self.window().is_some_and(|dialog| dialog.child_checked(id));
        checked && self.is_live()
    }
    pub(crate) fn check(self, id: i32, value: bool) {
        if let Some(dialog) = self.window() {
            dialog.check_child(id, value);
        }
    }
    pub(crate) fn set_integer(self, id: i32, value: u32) {
        if let Some(dialog) = self.window() {
            dialog.set_child_number(id, value);
        }
    }
    pub(crate) fn integer(self, id: i32) -> Option<u32> {
        let value = self.window()?.child_number(id)?;
        self.is_live().then_some(value)
    }
    pub(crate) fn edit_limit(self, id: i32, len: u16) {
        if let Some(edit) = self.control(id) {
            edit.ask(Ask::LimitText(len));
        }
    }
    /// A window timer sends WM_TIMER only to this dialog. Its lifetime
    /// also ends automatically if the window is destroyed by a nested call.
    pub(crate) fn restart_timer(self, id: u64, ms: u32) -> bool {
        self.window()
            .is_some_and(|dialog| dialog.start_timer(id, ms))
    }
    pub(crate) fn stop_timer(self, id: u64) {
        if let Some(dialog) = self.window() {
            dialog.stop_timer(id);
        }
    }

    /// Reject truncated and malformed UTF-16, including text set by other
    /// window messages that bypass the edit control's keyboard limit.
    pub(crate) fn read_exact_child(self, id: i32, buf: &mut [u16]) -> Option<std::ffi::CString> {
        let text = self.read_child(id, buf)?;
        let length = self.control(id)?.text_length()?;
        if !self.is_live() || text.len() != length {
            return None;
        }
        std::ffi::CString::new(String::from_utf16(text).ok()?).ok()
    }

    pub(crate) fn read_child<'a>(self, id: i32, buf: &'a mut [u16]) -> Option<&'a [u16]> {
        if buf.is_empty() {
            return None;
        }
        let count = self.window()?.read_child_text(id, buf)?;
        if !self.is_live() {
            return None;
        }
        buf.get(..count)
    }

    pub(crate) fn show_child(self, id: i32) {
        if let Some(child) = self.control(id) {
            child.show(true);
        }
    }

    pub(crate) fn reply(self, result: i64) {
        if let Some(dialog) = self.window() {
            // SAFETY: the registration shows that this window is a dialog.
            unsafe { dialog.set_reply(result) };
        }
    }

    pub(crate) fn hide_child(self, id: i32) {
        if let Some(child) = self.control(id) {
            child.show(false);
        }
    }

    pub(crate) fn child_enabled(self, id: i32) -> bool {
        self.control(id).is_some_and(Window::is_enabled)
    }

    pub(crate) fn default_button(self, id: u16) {
        if let Some(dialog) = self.window() {
            // SAFETY: DM_SETDEFID gives a dialog the number of a button.
            // The registration shows that this window is a dialog.
            unsafe { dialog.send(1024 + 1, u64::from(id), 0) };
        }
    }

    pub(crate) fn enable_child(self, id: i32, on: bool) {
        if let Some(child) = self.control(id) {
            child.enable(on);
        }
    }
    pub(crate) fn try_child_text(self, id: i32, text: &[u16]) -> bool {
        let (Some(dialog), Some(text)) = (self.window(), WideText::new(text)) else {
            return false;
        };
        dialog.set_child_text(id, text) && self.is_live()
    }

    pub(crate) fn child_text(self, id: i32, text: &[u16]) {
        self.try_child_text(id, text);
    }

    pub(crate) fn title(self, text: &[u16]) {
        if let (Some(dialog), Some(text)) = (self.window(), WideText::new(text)) {
            dialog.set_text(text);
        }
    }

    /// # Safety
    /// The child must be a standard Unicode edit control that consumes
    /// EM_REPLACESEL text synchronously without retaining the pointer.
    pub(crate) unsafe fn insert_text(self, id: i32, text: &[u16]) {
        if let (Some(edit), Some(text)) = (self.control(id), WideText::new(text)) {
            edit.put(Put::Insertion, text);
        }
    }

    pub(crate) fn focus_edit(self, id: i32, select_all: bool) {
        let Some(child) = self.control(id) else {
            return;
        };
        // Setting focus can dispatch a nested message.
        child.focus();
        if select_all && self.control(id) == Some(child) {
            child.ask(Ask::SelectText);
        }
    }

    pub(crate) fn edit_modified(self, id: i32) -> bool {
        let edit = self.control(id);
        edit.is_some_and(|edit| edit.ask(Ask::TextChanged) != 0) && self.is_live()
    }

    pub(crate) fn mark_edited(self, id: i32, modified: bool) {
        if let Some(edit) = self.control(id) {
            edit.ask(Ask::MarkText(modified));
        }
    }

    pub(crate) fn end(self, accepted: bool) {
        self.end_with(i64::from(accepted));
    }

    /// Only the active dialog can end its own modal call.
    pub(crate) fn end_with(self, result: i64) {
        if let Some(dialog) = self.window() {
            dialog.end(result);
        }
    }
}

/// The slider is bound to the same dialog ticket and control ID for
/// each callback. No cached handle is used after returning to the host.
#[derive(Clone, Copy)]
pub(crate) struct DialogSlider<'a> {
    window: DialogWindow<'a>,
    id: i32,
    bar: Window,
}

/// The messages of a trackbar, which carry only numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SliderAsk {
    Position,
    Tick(i32),
    Move(i32),
    Range(i16, i16),
    Last(i32),
    ClearTicks,
    TickEvery(u16),
    Page(u16),
}

impl SliderAsk {
    fn parts(self) -> (u32, u64, i64) {
        match self {
            Self::Position => (0, 0, 0),
            Self::Tick(at) => (4, 0, at.into()),
            Self::Move(to) => (5, 1, to.into()),
            Self::Range(low, high) => {
                // Both bounds are signed 16-bit numbers in one parameter.
                let pair = u32::from(low as u16) | (u32::from(high as u16) << 16);
                (6, 1, pair.into())
            }
            Self::Last(position) => (8, 0, position.into()),
            Self::ClearTicks => (9, 0, 0),
            Self::TickEvery(steps) => (20, steps.into(), 0),
            Self::Page(steps) => (21, 0, steps.into()),
        }
    }
}

impl<'a> DialogSlider<'a> {
    /// # Safety
    /// The dialog resource must provide a standard trackbar here. It
    /// receives only the scalar TBM messages specified by that class.
    pub(crate) unsafe fn attach(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        let bar = window.control(id).filter(|h| h.class() == Class::Slider)?;
        Some(Self { window, id, bar })
    }

    fn live(self) -> bool {
        self.window.control(self.id) == Some(self.bar)
    }

    fn ask(self, question: SliderAsk) -> Option<i64> {
        let (msg, wp, lp) = question.parts();
        // SAFETY: attach checked the class of this child, and the dialog
        // still has it. The parameters are numbers.
        self.live()
            .then(|| unsafe { self.bar.send(1024 + msg, wp, lp) })
    }

    pub(crate) fn range(self, low: i16, high: i16, ticks: u16) {
        self.ask(SliderAsk::Range(low, high));
        self.ask(SliderAsk::TickEvery(ticks));
    }

    pub(crate) fn page_size(self, step: u16) {
        self.ask(SliderAsk::Page(step));
    }

    pub(crate) fn set(self, value: i32) {
        self.ask(SliderAsk::Move(value));
    }

    /// Timeline ranges can exceed the packed 16-bit TBM_SETRANGE bounds.
    pub(crate) fn timeline(self, max: i32, marks: impl IntoIterator<Item = i32>) {
        if max < 1 {
            return;
        }
        self.ask(SliderAsk::Last(max));
        if self.ask(SliderAsk::ClearTicks).is_none() {
            return;
        }
        for tick in marks {
            if !self.live() {
                break;
            }
            if (0..=max).contains(&tick) {
                self.ask(SliderAsk::Tick(tick));
            }
        }
    }

    pub(crate) fn position_from(self, source: i64) -> Option<i32> {
        if Window::from_number(source) != Some(self.bar) {
            return None;
        }
        let value = self.ask(SliderAsk::Position)? as i32;
        self.live().then_some(value)
    }
}

/// A string list box. Windows can sort its rows. The
/// item data identifies a position in the caller's current population.
#[derive(Clone, Copy)]
pub(crate) struct TextList<'a> {
    window: DialogWindow<'a>,
    id: i32,
    list: Window,
}

/// The messages of a list box that carry only numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ListAction {
    Redraw(bool),
    Reset,
    Current,
    Read(u64),
    Tag(u64, i64),
    Select(u64),
    Top,
    Scroll(u64),
    Caret,
    MoveCaret(u64),
    Marked(u64),
    Mark(i64),
}

impl ListAction {
    fn parts(self) -> (u32, u64, i64) {
        match self {
            Self::Redraw(enabled) => (11, u64::from(enabled), 0),
            Self::Reset => (388, 0, 0),
            Self::Current => (392, 0, 0),
            Self::Read(row) => (409, row, 0),
            Self::Tag(row, tag) => (410, row, tag),
            Self::Select(row) => (390, row, 0),
            Self::Top => (398, 0, 0),
            Self::Scroll(row) => (407, row, 0),
            Self::Caret => (415, 0, 0),
            Self::MoveCaret(row) => (414, row, 0),
            Self::Marked(row) => (391, row, 0),
            Self::Mark(row) => (389, 1, row),
        }
    }
}

struct ListRedraw<'a>(TextList<'a>);
impl Drop for ListRedraw<'_> {
    fn drop(&mut self) {
        let rows = self.0;
        if rows.send(ListAction::Redraw(true)).is_some() {
            rows.list.redraw(true);
        }
    }
}

impl<'a> TextList<'a> {
    /// # Safety
    /// The resource uses a standard Unicode list that copies strings
    /// synchronously. Do not replace its procedure or destroy and recreate
    /// the child during an operation.
    pub(crate) unsafe fn attach(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        Self::checked(window, id, false)
    }
    /// # Safety
    /// Same lifetime and message requirements as attach. This list must
    /// support a set of selected rows and a separate caret.
    pub(crate) unsafe fn multiple(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        Self::checked(window, id, true)
    }

    fn checked(window: DialogWindow<'a>, id: i32, multiple: bool) -> Option<Self> {
        let list = window.control(id).filter(|h| h.class() == Class::List)?;
        let style = list.style();
        // LBS_NODATA, then the two ways of selecting several rows. A list
        // that is drawn by its owner has to keep the strings as well.
        let holds_data = style & 8192 == 0;
        let same_mode = (style & (8 | 2048) != 0) == multiple;
        let keeps_text = style & (16 | 32) == 0 || style & 64 != 0;
        (holds_data && same_mode && keeps_text).then_some(Self { window, id, list })
    }

    fn live(self) -> bool {
        self.window.control(self.id) == Some(self.list)
    }

    fn send(self, action: ListAction) -> Option<i64> {
        let (msg, wp, lp) = action.parts();
        if !self.live() {
            return None;
        }
        // SAFETY: checked found the class of this child, and the dialog
        // still has it. The parameters are numbers.
        let reply = unsafe { self.list.send(msg, wp, lp) };
        self.live().then_some(reply)
    }

    /// Add one string and return its row. A sorted list chooses the row.
    fn add(self, label: &[u16]) -> Option<u64> {
        let label = WideText::new(label).filter(|_| self.live())?;
        u64::try_from(self.list.put(Put::ListRow, label)).ok()
    }

    /// Read a list in insertion order. Multi-select list boxes use
    /// LB_GETSEL for the flags and an independent caret position.
    pub(crate) fn selection(self, len: usize) -> Option<usize> {
        let i = usize::try_from(self.send(ListAction::Current)?).ok()?;
        (i < len).then_some(i)
    }
    pub(crate) fn select_index(self, index: usize) -> bool {
        index < i32::MAX as usize
            && self.send(ListAction::Select(index as u64)) == Some(index as i64)
    }

    pub(crate) fn marks(self, flags: &mut [bool]) -> Option<i32> {
        flags.fill(false);
        for (i, mark) in flags.iter_mut().enumerate() {
            let selected = self.send(ListAction::Marked(i as u64))?;
            if selected < 0 {
                return None;
            }
            *mark = selected > 0
        }
        let index = i32::try_from(self.send(ListAction::Caret)?).ok()?;
        Some(if (index as usize) < flags.len() {
            index
        } else {
            -1
        })
    }

    /// Supply one stack label at a time. These two lists use model order,
    /// so a failed or reordered insert must stop the update.
    pub(crate) fn rebuild_ordered<const N: usize>(
        self,
        count: usize,
        mut label: impl FnMut(usize) -> [u16; N],
        selected: Option<i32>,
        marks: Option<&[bool]>,
    ) -> Option<()> {
        if count > i32::MAX as usize {
            return None;
        }
        let top = self.send(ListAction::Top)?;
        self.send(ListAction::Redraw(false))?;
        let _guard = ListRedraw(self);
        self.send(ListAction::Reset)?;
        for i in 0..count {
            if self.add(&label(i))? != i as u64 {
                return None;
            }
        }
        if top > 0 {
            self.send(ListAction::Scroll(top as u64))?;
        }
        let selected = selected.filter(|&i| (i as usize) < count);
        if let Some(flags) = marks {
            for (i, &on) in flags.iter().take(count).enumerate() {
                if on {
                    self.send(ListAction::Mark(i as i64))?;
                }
            }
            if let Some(i) = selected {
                self.send(ListAction::MoveCaret(i as u64))?;
            }
        } else if let Some(i) = selected {
            self.send(ListAction::Select(i as u64))?;
        }
        Some(())
    }

    pub(crate) fn selected(self, generation: u32, len: usize) -> Option<usize> {
        let row = u64::try_from(self.send(ListAction::Current)?).ok()?;
        control_index(self.send(ListAction::Read(row))?, generation, len)
    }

    pub(crate) fn refill<'s>(
        self,
        labels: impl IntoIterator<Item = &'s [u16]>,
        generation: u32,
        selected: Option<usize>,
    ) -> Option<()> {
        self.send(ListAction::Redraw(false))?;
        let _redraw = ListRedraw(self);
        self.send(ListAction::Reset)?;
        let mut count = 0;
        for (index, label) in labels.into_iter().enumerate() {
            let tag = control_tag(generation, index)?;
            // The row may be different from the insertion order.
            let row = self.add(label)?;
            if self.send(ListAction::Tag(row, tag))? < 0 {
                return None;
            }
            count += 1;
        }
        let mut row = 0;
        if let Some(selected) = selected.filter(|&i| i < count) {
            let tag = control_tag(generation, selected)?;
            for i in 0..count {
                if self.send(ListAction::Read(i as u64))? == tag {
                    row = i;
                    break;
                }
            }
        }
        self.send(ListAction::Select(row as u64))?;
        Some(())
    }
}

/// None unless every label is terminated.
fn list_labels<const N: usize>(labels: [&[u16]; N]) -> Option<[WideText<'_>; N]> {
    let empty = WideText::new(&[0])?;
    let mut texts = [empty; N];
    for (text, label) in texts.iter_mut().zip(labels) {
        *text = WideText::new(label)?;
    }
    Some(texts)
}

/// The list view that a native caller passed in. Its messages stop as soon
/// as the window is destroyed.
///
/// # Safety
/// The handle is null or a standard Unicode list view of this thread. No
/// other window takes over its handle while the result is in use.
unsafe fn host_grid(list: *mut c_void) -> Option<Grid<impl Fn() -> bool>> {
    let window = Window::new(list)?;
    // SAFETY: the caller vouches for the list.
    Some(unsafe { Grid::new(window, move || window.exists()) })
}

/// Copy the strings that a native table points to. A null entry stands for
/// an empty string.
///
/// # Safety
/// The table is null, or has n readable entries. Each entry is null or a
/// terminated string, which stays readable while the result is in use.
unsafe fn host_labels<'a>(table: *const *mut u16, n: i32) -> Option<Vec<WideText<'a>>> {
    let count = usize::try_from(n).ok().filter(|&count| count > 0)?;
    if table.is_null() {
        return None;
    }
    // SAFETY: the count is positive and the caller vouches for the table.
    let entries = unsafe { std::slice::from_raw_parts(table, count) };
    let label = |&entry: &*mut u16| {
        // SAFETY: the caller vouches for each string and its lifetime.
        unsafe { windowing::WideText::lent(entry) }
    };
    Some(entries.iter().map(label).collect())
}

/// # Safety
/// The handle is null or a live standard list view of this thread.
pub(crate) unsafe fn list_columns<const N: usize>(
    grid: *mut c_void,
    titles: [&[u16]; N],
    weights: [i32; N],
) {
    // SAFETY: the caller vouches for the list.
    if let (Some(grid), Some(titles)) = (unsafe { host_grid(grid) }, list_labels(titles)) {
        grid.fit_columns(&titles, &weights);
    }
}

/// # Safety
/// The handle is null or a live standard list view of this thread.
pub(crate) unsafe fn insert_report_row<const N: usize>(
    grid: *mut c_void,
    cells: [&[u16]; N],
) -> i32 {
    // SAFETY: the caller vouches for the list.
    let grid = unsafe { host_grid(grid) };
    append_row(grid, list_labels(cells), None)
}

/// The number of the new row, or -1.
fn append_row<'a>(
    grid: Option<Grid<impl Fn() -> bool>>,
    cells: Option<impl AsRef<[WideText<'a>]>>,
    tag: Option<i64>,
) -> i32 {
    let row = grid
        .zip(cells)
        .and_then(|(grid, cells)| grid.add_row(cells.as_ref(), tag));
    row.unwrap_or(-1)
}

fn column_widths(width: i32, weights: &[i32]) -> Option<impl Iterator<Item = i32> + '_> {
    let total = weights.iter().try_fold(0i32, |sum, &weight| {
        if weight < 0 {
            None
        } else {
            sum.checked_add(weight)
        }
    })?;
    if width <= 0 || total == 0 {
        return None;
    }
    let mut used = 0;
    let mut last = 0;
    Some(weights.iter().map(move |&weight| {
        used += weight;
        let right = MulDiv(width, used, total);
        let size = right - last;
        last = right;
        size
    }))
}

/// # Safety
/// Supply a live list view and n readable entries in both arrays. Titles
/// must remain valid NUL-terminated strings until the call returns.
#[no_mangle]
pub unsafe extern "C" fn fit_report_columns(
    grid: *mut c_void,
    titles: *const *mut u16,
    weights: *const i32,
    n: i32,
) {
    // SAFETY: the caller vouches for the table and its strings.
    let Some(titles) = (unsafe { host_labels(titles, n) }) else {
        return;
    };
    if weights.is_null() {
        return;
    }
    // Copy the numbers before any control can send a notification.
    // SAFETY: both tables have the same number of entries.
    let weights = unsafe { std::slice::from_raw_parts(weights, titles.len()) }.to_vec();
    // SAFETY: the caller vouches for the list.
    if let Some(grid) = unsafe { host_grid(grid) } {
        grid.fit_columns(&titles, &weights);
    }
}

/// # Safety
/// Supply a live list view and n readable string pointers. The terminated
/// strings must stay valid through the last synchronous message.
#[no_mangle]
pub unsafe extern "C" fn report_row(grid: *mut c_void, cells: *const *mut u16, n: i32) -> i32 {
    // SAFETY: the caller vouches for the list, the table and its strings.
    let (grid, cells) = unsafe { (host_grid(grid), host_labels(cells, n)) };
    append_row(grid, cells, None)
}

// Windows preserves selection and focus when it sorts list items. Supply
// only a numeric rank and a checked index, never a row or manager pointer.
// Both parts fit in 31 bits because the native row count is an i32.
pub(crate) fn list_tags<T>(
    rows: &[T],
    descending: bool,
    compare: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> Vec<i64> {
    let mut order: Vec<_> = (0..rows.len()).collect();
    order.sort_by(|&i, &j| {
        let result = compare(&rows[i], &rows[j]);
        if descending {
            result.reverse()
        } else {
            result
        }
    });
    let mut tags = vec![0; rows.len()];
    for (rank, index) in order.into_iter().enumerate() {
        tags[index] = ((rank as i64) << 32) | (index as i64 + 1);
    }
    tags
}

pub(crate) fn list_tag_index(tag: i64, len: usize) -> Option<usize> {
    let tag = u64::try_from(tag).ok()?;
    let index = (tag as u32 as usize).checked_sub(1)?;
    (index < len && (tag >> 32) < len as u64).then_some(index)
}

pub(crate) extern "system" fn compare_list_tags(a: i64, b: i64, _context: i64) -> i32 {
    a.cmp(&b) as i32
}

// A refreshed control can receive delayed notifications from the previous
// population. The low 32 bits encode index + 1. A zero tag never selects a row.
pub(crate) fn control_tag(generation: u32, index: usize) -> Option<i64> {
    if index >= i32::MAX as usize {
        return None;
    }
    Some((i64::from(generation) << 32) | (index as i64 + 1))
}

pub(crate) fn control_index(tag: i64, generation: u32, len: usize) -> Option<usize> {
    if (tag as u64 >> 32) as u32 != generation {
        return None;
    }
    let index = (tag as u32 as usize).checked_sub(1)?;
    (index < len.min(i32::MAX as usize)).then_some(index)
}

/// # Safety
/// The handle must identify a live list view on its owning thread.
pub(crate) unsafe fn list_item_tag(list: *mut c_void, index: i32) -> Option<i64> {
    // SAFETY: the caller vouches for the list.
    unsafe { host_grid(list) }?.tag(index)
}

/// # Safety
/// Supply a live list view with numeric tags created by list_tags.
pub(crate) unsafe fn list_row_number(list: *mut c_void, index: i32, len: usize) -> Option<usize> {
    // SAFETY: the caller vouches for the list.
    list_tag_index(unsafe { list_item_tag(list, index) }?, len)
}

/// # Safety
/// Supply a live list view with numeric tags. Re-sorting must use the same rows.
pub(crate) unsafe fn sort_tagged_list(list: *mut c_void, tags: Option<&[i64]>) {
    // SAFETY: the caller vouches for the list.
    if let Some(grid) = unsafe { host_grid(list) } {
        grid.sort(tags);
    }
}

impl ReportList<'_> {
    pub(crate) fn sort_tags(self, tags: Option<&[i64]>) {
        self.grid().sort(tags);
    }
    pub(crate) fn row_index(self, row: i32, len: usize) -> Option<usize> {
        list_tag_index(self.tag(row)?, len)
    }
}

/// # Safety
/// Supply a live list view. The list copies these cells during the call.
pub(crate) unsafe fn insert_tagged_row<const N: usize>(
    grid: *mut c_void,
    cells: [&[u16]; N],
    tag: i64,
) -> i32 {
    // SAFETY: the caller vouches for the list.
    let grid = unsafe { host_grid(grid) };
    append_row(grid, list_labels(cells), Some(tag))
}

#[test]
fn list_labels_require_terminators_and_columns_share_rounding() {
    assert!(list_labels([&[1, 0], &[2, 3]]).is_none());
    assert!(list_labels([&[0], &[2, 0]]).is_some());
    assert_eq!(
        column_widths(101, &[1, 1, 1]).unwrap().collect::<Vec<_>>(),
        [34, 33, 34]
    );
    assert!(column_widths(80, &[0, 0]).is_none());
    assert!(column_widths(80, &[-1, 4]).is_none());
    assert!(column_widths(80, &[i32::MAX, 1]).is_none());
    assert!(column_widths(0, &[1, 1]).is_none());
}

/// A report cell edit is identified by a non-reused number. Focus loss
/// posts that number so an old message cannot finish a replacement editor.
pub(crate) const REPORT_FINISH: u32 = 32768 + 429;

/// The dialog resources leave this number free for the one cell editor.
const CELL_ID: i32 = 32;

struct InputBinding {
    owner: Window,
    handle: std::cell::Cell<Option<Window>>,
    combo: bool,
}

impl InputBinding {
    fn live(&self) -> Option<Window> {
        // The subclass clears this field before passing WM_NCDESTROY on.
        let handle = self.handle.get()?;
        (self.owner.child(CELL_ID) == Some(handle)).then_some(handle)
    }

    /// Keep the keys that finish an edit away from the dialog and from the
    /// control. None leaves the message to the control.
    fn press(&self, h: Window, msg: u32, key: u64, ticket: u64) -> Option<i64> {
        if !matches!(key, 9 | 13 | 27) || !matches!(msg, 135 | 256) || self.live() != Some(h) {
            return None;
        }
        if msg == 135 {
            // WM_GETDLGCODE wants every key.
            return Some(4);
        }
        if self.combo && key != 9 && h.ask(Ask::ChoicesOpen) != 0 {
            return None;
        }
        if self.live() == Some(h) {
            self.owner.ask(Ask::FinishCell(key, ticket as i64));
        }
        Some(0)
    }
}

/// # Safety
/// Windows calls this on the creating thread for a cell editor, with the
/// arguments of one message. The registration pins the binding until all
/// nested dispatch has returned.
unsafe extern "C" fn report_keys(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ticket: u64,
) -> i64 {
    let state = InspectorContext::<InputBinding>::lookup(windowing::handle(ticket as i64));
    let window = Window::new(h);
    if msg == 130 {
        if let Some(binding) = state.filter(|b| b.handle.get() == window) {
            binding.handle.set(None);
        }
        // SAFETY: Windows passed this window and the number of this entry.
        unsafe { RemoveWindowSubclass(h, report_keys, sid) };
    } else if let Some((binding, window)) = state.zip(window) {
        if let Some(reply) = binding.press(window, msg, wp, ticket) {
            return reply;
        }
    }
    // SAFETY: forward the original arguments unchanged.
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

pub(crate) struct ReportInput {
    state: std::rc::Rc<InputBinding>,
    registration: InspectorContext<InputBinding>,
}

impl Drop for ReportInput {
    fn drop(&mut self) {
        if let Some(handle) = self.state.live() {
            // This is still the child created by this registration. Retire
            // it before destruction can send focus notifications.
            self.state.handle.set(None);
            handle.destroy();
        }
    }
}

impl ReportInput {
    pub(crate) fn ticket(&self) -> i64 {
        self.registration.token().addr() as i64
    }
    pub(crate) fn live(&self) -> bool {
        self.state.live().is_some()
    }
    pub(crate) fn is_control(&self, identity: i64) -> bool {
        let control = self.state.live();
        control.is_some() && control == Window::from_number(identity)
    }
    pub(crate) fn on_command(&self, notification: i32, lp: i64) {
        if matches!(notification, 512 | 4 | 9) && self.is_control(lp) {
            self.state.owner.post(Ask::FinishCell(0, self.ticket()));
        }
    }
    fn edit(&self) -> Option<Window> {
        self.state.live().filter(|_| !self.state.combo)
    }
    fn choices(&self) -> Option<Window> {
        self.state.live().filter(|_| self.state.combo)
    }
    pub(crate) fn show(&self) {
        if let Some(h) = self.state.live() {
            // Show the cell above its siblings without changing its
            // position, its size or the active window.
            h.arrange(tagRECT::default(), 2 | 1 | 64 | 16);
        }
        if let Some(h) = self.state.live() {
            h.focus();
        }
    }
    pub(crate) fn number(&self, value: u32) {
        if self.edit().is_none() {
            return;
        }
        self.state.owner.set_child_number(CELL_ID, value);
        if let Some(edit) = self.edit() {
            edit.ask(Ask::LimitText(16));
        }
        self.select_text();
    }
    pub(crate) fn select_text(&self) {
        if let Some(edit) = self.edit() {
            edit.ask(Ask::SelectText);
        }
    }

    pub(crate) fn set_text(&self, text: &[u16], limit: u16) -> bool {
        let Some(edit) = self.edit() else {
            return false;
        };
        if !text.ends_with(&[0]) || text.len() > usize::from(limit) + 1 {
            return false;
        }
        // A change notification can destroy it between any two messages.
        edit.ask(Ask::LimitText(limit));
        let changed = WideText::new(text).is_some_and(|text| self.live() && edit.set_text(text));
        if !changed {
            return false;
        }
        self.select_text();
        self.live()
    }

    pub(crate) fn read_text<'a>(&self, dst: &'a mut [u16]) -> Option<&'a [u16]> {
        if dst.is_empty() {
            return None;
        }
        let edit = self.edit()?;
        // Check the complete length in case WM_SETTEXT bypassed the limit.
        let count = edit.read_text(dst)?;
        if !self.live() || edit.text_length() != Some(count) || !self.live() {
            return None;
        }
        // Leave room for the terminator.
        dst.split_last()?.1.get(..count)
    }

    pub(crate) fn text(&self) -> Option<Vec<u16>> {
        let mut buf = [0u16; 40];
        Some(self.read_text(&mut buf)?.to_vec())
    }

    pub(crate) fn is_dropdown(&self, target: *mut c_void) -> bool {
        let combo = self.choices();
        combo.is_some_and(|combo| combo.drops_down(target)) && self.live()
    }
    pub(crate) fn choice(&self, text: &[u16], value: i64, first: bool) -> Option<i32> {
        let combo = self.choices()?;
        let place = if first { Put::FirstChoice } else { Put::Choice };
        // The combo copies the text, then stores a number with the entry.
        let index = combo.put(place, WideText::new(text)?);
        if index < 0 || !self.live() {
            return None;
        }
        (combo.ask(Ask::TagChoice(index, value)) != -1 && self.live()).then_some(index as i32)
    }
    pub(crate) fn pick(&self, index: i32) {
        if let Some(combo) = self.choices() {
            combo.ask(Ask::Choose(index));
        }
    }
    pub(crate) fn selection(&self) -> Option<(i32, i64)> {
        let combo = self.choices()?;
        let index = combo.ask(Ask::ChoiceIndex);
        if index < 0 || !self.live() {
            return None;
        }
        let value = combo.ask(Ask::ChoiceTag(index));
        self.live().then_some((index as i32, value))
    }
}

impl ReportList<'_> {
    pub(crate) fn input(self, row: i32, column: i32, combo: bool) -> Option<ReportInput> {
        if row < 0 || column < 0 || !self.live() {
            return None;
        }
        let owner = self.window.window()?;
        if owner.child(CELL_ID).is_some() {
            return None;
        }
        let state = std::rc::Rc::new(InputBinding {
            owner,
            handle: std::cell::Cell::new(None),
            combo,
        });
        let registration = InspectorContext::register(state.clone())?;
        let handle = open_editor(&self.grid(), row, column, combo)?;
        state.handle.set(Some(handle));
        let input = ReportInput {
            state,
            registration,
        };
        // Only the registration number goes to Windows.
        handle.hook(Hook::CellKeys(input.ticket())).then_some(input)
    }
}

fn clip_cell(mut bounds: tagRECT, header: tagRECT, client: tagRECT) -> Option<tagRECT> {
    bounds.left = header.left.max(client.left);
    bounds.right = header.right.min(client.right);
    bounds.top = bounds.top.max(header.bottom);
    bounds.bottom = bounds.bottom.min(client.bottom);
    (bounds.left < bounds.right && bounds.top < bounds.bottom).then_some(bounds)
}

/// How far to scroll a list sideways until a column can be seen.
fn column_offset(title: tagRECT, client: tagRECT) -> i32 {
    if title.left < 0 {
        title.left
    } else {
        title.right.saturating_sub(client.right).max(0)
    }
}

/// Bring one cell into view and return its visible part.
fn visible_cell<L: Fn() -> bool>(grid: &Grid<L>, row: i32, column: i32) -> Option<tagRECT> {
    let list = grid.window();
    let header = grid.header()?;
    grid.ask(GridAsk::Show(row))?;
    let client = grid.live().then(|| list.client())??;
    let title = || {
        // Scrolling can also replace the header.
        let header = grid.header().filter(|&current| current == header)?;
        let bounds = header.bounds(column as usize).filter(|_| grid.live())?;
        Some(windowing::map_rect(
            Some(header.window()),
            Some(list),
            bounds,
        ))
    };
    let before = title()?;
    let cell = grid.cell_bounds(row, column)?;
    let offset = column_offset(before, client);
    let after = if offset == 0 {
        before
    } else {
        grid.ask(GridAsk::Scroll(offset, 0))?;
        title()?
    };
    clip_cell(cell, after, client)
}

/// Create the control that edits one cell of a list, over that cell.
fn open_editor<L: Fn() -> bool>(
    grid: &Grid<L>,
    row: i32,
    column: i32,
    combo: bool,
) -> Option<Window> {
    if row < 0 || column < 0 || !grid.live() {
        return None;
    }
    let list = grid.window();
    let owner = list.parent()?;
    let cell = visible_cell(grid, row, column)?;
    let mut bounds = windowing::map_rect(Some(list), Some(owner), cell);
    if combo {
        // This includes the list that drops down.
        bounds.bottom = bounds.top.saturating_add(220);
    }
    let edit = owner.create_cell(combo, bounds)?;
    let check = || (grid.live() && owner.child(CELL_ID) == Some(edit)).then_some(());
    check()?;
    color_control(edit);
    check()?;
    let font = list.ask(Ask::Font);
    check()?;
    edit.ask(Ask::SetFont(font));
    check()?;
    Some(edit)
}

/// # Safety
/// Supply a live list view with no existing cell editor. Its parent and
/// controls must remain open until this call returns. The caller or parent
/// destroys the returned child window.
#[no_mangle]
pub unsafe extern "C" fn report_editor(
    list: *mut c_void,
    row: i32,
    col: i32,
    combo: bool,
) -> *mut c_void {
    // SAFETY: the caller vouches for the list.
    let grid = unsafe { host_grid(list) }.filter(|_| editor_available());
    let edit = grid.and_then(|grid| open_editor(&grid, row, col, combo));
    edit.map_or(null_mut(), Window::raw)
}

#[test]
fn cell_editor_stays_below_the_header_and_inside_the_list() {
    let client = tagRECT {
        right: 100,
        bottom: 90,
        ..Default::default()
    };
    let header = tagRECT {
        left: 10,
        right: 120,
        bottom: 20,
        ..Default::default()
    };
    let cell = tagRECT {
        top: 14,
        bottom: 35,
        ..Default::default()
    };
    let r = clip_cell(cell, header, client).unwrap();
    assert_eq!((r.left, r.top, r.right, r.bottom), (10, 20, 100, 35));
    assert!(clip_cell(
        tagRECT {
            top: 90,
            bottom: 120,
            ..cell
        },
        header,
        client
    )
    .is_none());
    assert!(clip_cell(
        tagRECT {
            top: 1,
            bottom: 20,
            ..cell
        },
        header,
        client
    )
    .is_none());
    // A column past either side is scrolled in. Any other stays put.
    assert_eq!(column_offset(header, client), 20);
    let left = |left, right| tagRECT {
        left,
        right,
        ..header
    };
    assert_eq!(column_offset(left(-30, 200), client), -30);
    assert_eq!(column_offset(left(0, 100), client), 0);
}

/// Dialog handles can be reused while a child processes WM_SIZE.
/// Tie a measured frame to the registration which supplied the handle.
#[derive(Clone, Copy, Default)]
struct FrameOwner {
    window: Option<Window>,
    ticket: Option<i64>,
}

impl FrameOwner {
    fn capture(handle: *mut c_void) -> Self {
        Self {
            window: Window::new(handle),
            ticket: dialogs::ticket(handle),
        }
    }
    /// A native dialog without a ticket only has to exist.
    fn current(self) -> bool {
        let Some(window) = self.window else {
            return false;
        };
        dialogs::ticket(window.raw()) == self.ticket && (self.ticket.is_some() || window.exists())
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct AnchoredDialog<'a> {
    owner: FrameOwner,
    pub(crate) size: tagSIZE,
    pub(crate) dpi: i32,
    anchors: Option<&'a [DialogAnchor]>,
    base: [tagRECT; 32],
}

/// Rust dialog resources keep static anchor tables. A borrowed native
/// table is copied into a local array for a single dispatch instead.
pub(crate) type DialogFrame = AnchoredDialog<'static>;

impl<'a> AnchoredDialog<'a> {
    fn empty(owner: FrameOwner, anchors: &'a [DialogAnchor]) -> Self {
        let mut result = Self {
            owner,
            ..Self::default()
        };
        result.anchors = Some(&anchors[..anchors.len().min(result.base.len())]);
        result
    }

    /// Capture the child positions before any resize, without borrowing
    /// the caller's form.
    fn measure(h: *mut c_void, anchors: &'a [DialogAnchor]) -> Self {
        let owner = FrameOwner::capture(h);
        let mut result = Self::empty(owner, anchors);
        let Some(window) = owner.window.filter(|_| owner.current()) else {
            return result;
        };
        let Some(client) = window.client() else {
            return result;
        };
        result.size = tagSIZE {
            cx: client.right,
            cy: client.bottom,
        };
        result.dpi = window.dpi();
        for (anchor, base) in anchors.iter().zip(&mut result.base) {
            if !owner.current() {
                break;
            }
            if let Some(bounds) = window.child(anchor.id).and_then(Window::bounds) {
                *base = windowing::map_rect(None, Some(window), bounds);
            }
        }
        result
    }

    /// The size of the original client area at another density.
    fn scaled(&self, dpi: i32) -> (i32, i32) {
        let scale = |length| MulDiv(length, dpi, self.dpi);
        (scale(self.size.cx), scale(self.size.cy))
    }
}

/// # Safety
/// The editor thread supplies a live dialog for this resource.
pub(crate) unsafe fn dialog_layout(
    h: *mut c_void,
    anchors: &'static [DialogAnchor],
) -> DialogFrame {
    DialogFrame::measure(h, anchors)
}

/// # Safety
/// The caller owns a writable layout and keeps the first min(count, 32)
/// anchors readable and unchanged until the last size_dialog call.
#[no_mangle]
pub unsafe extern "C" fn init_dialog_layout(
    h: *mut c_void,
    layout: *mut DialogLayout,
    anchors: *const DialogAnchor,
    count: i32,
) {
    if layout.is_null() {
        return;
    }
    let count = count.clamp(0, 32) as usize;
    let items = if count == 0 || anchors.is_null() {
        &[][..]
    } else {
        // SAFETY: bounded by the native table contract above.
        unsafe { std::slice::from_raw_parts(anchors, count) }
    };
    let frame = AnchoredDialog::measure(h, items);
    let record = DialogLayout {
        size: frame.size,
        dpi: frame.dpi,
        anchors: items.as_ptr(),
        count: items.len() as i32,
        base: frame.base,
    };
    // SAFETY: the native host keeps its own table and receives a complete
    // record with the original field order and capacity.
    unsafe { layout.write(record) };
}

fn anchored_rect(
    mut rect: tagRECT,
    flags: i32,
    dpi: i32,
    base_dpi: i32,
    dx: i32,
    dy: i32,
) -> tagRECT {
    if dpi != base_dpi {
        for value in [
            &mut rect.left,
            &mut rect.right,
            &mut rect.top,
            &mut rect.bottom,
        ] {
            *value = MulDiv(*value, dpi, base_dpi);
        }
    }
    if flags & GROW_X != 0 {
        rect.right = rect.right.saturating_add(dx);
    }
    if flags & GROW_Y != 0 {
        rect.bottom = rect.bottom.saturating_add(dy);
    }
    if flags & MOVE_X != 0 {
        rect.left = rect.left.saturating_add(dx);
        rect.right = rect.right.saturating_add(dx);
    }
    if flags & MOVE_Y != 0 {
        rect.top = rect.top.saturating_add(dy);
        rect.bottom = rect.bottom.saturating_add(dy);
    }
    rect
}

/// # Safety
/// Use an initialized layout and forward an actual message for this dialog.
/// WM_GETMINMAXINFO supplies a writable MINMAXINFO in lp.
#[no_mangle]
pub unsafe extern "C" fn size_dialog(
    h: *mut c_void,
    layout: *const DialogLayout,
    msg: u32,
    wp: u64,
    lp: i64,
) -> bool {
    if layout.is_null() || !matches!(msg, 5 | 36) {
        return false;
    }
    // SAFETY: the host provides a readable layout. Copy every input
    // before moving a child, which can destroy the owning window.
    let native = unsafe { layout.read() };
    let Ok(count) = usize::try_from(native.count) else {
        return false;
    };
    if count > native.base.len() || (count != 0 && native.anchors.is_null()) {
        return false;
    }
    let mut anchors = [DialogAnchor { id: 0, flags: 0 }; 32];
    if count != 0 {
        // SAFETY: the host contract keeps this checked prefix readable.
        let table = unsafe { std::slice::from_raw_parts(native.anchors, count) };
        anchors[..count].copy_from_slice(table);
    }
    let frame = AnchoredDialog {
        owner: FrameOwner::capture(h),
        size: native.size,
        dpi: native.dpi,
        anchors: Some(&anchors[..count]),
        base: native.base,
    };
    // SAFETY: the host forwards its own message.
    unsafe { resize_dialog(h, frame, msg, wp, lp) }
}

/// # Safety
/// The UI thread forwards this dialog's actual WM_SIZE or WM_GETMINMAXINFO
/// message. The latter supplies a writable MINMAXINFO for this callback.
pub(crate) unsafe fn resize_dialog(
    h: *mut c_void,
    layout: AnchoredDialog<'_>,
    msg: u32,
    wp: u64,
    lp: i64,
) -> bool {
    // A minimized dialog keeps its layout.
    let measured = layout.size.cx > 0 && layout.dpi > 0;
    if !matches!(msg, 5 | 36) || !measured || (msg == 5 && wp == 1) {
        return false;
    }
    let Some(window) = Window::new(h).filter(|_| layout.owner.current()) else {
        return false;
    };
    let Some(anchors) = layout
        .anchors
        .filter(|_| layout.owner.window == Some(window))
    else {
        return false;
    };
    if msg == 36 {
        let dpi = window.dpi();
        let (width, height) = layout.scaled(dpi);
        let least = window.outer_size(width, height, dpi);
        // SAFETY: the caller names the message that lent the record.
        return unsafe { lent::set_least_size(lp, least) };
    }
    move_children(window, &layout, anchors)
}

/// Lay the children out for the current size. Moving one of them can close
/// the dialog, so each child is looked up just before it moves.
fn move_children(window: Window, layout: &AnchoredDialog<'_>, anchors: &[DialogAnchor]) -> bool {
    let dpi = window.dpi();
    let (width, height) = layout.scaled(dpi);
    let Some(client) = window.client() else {
        return false;
    };
    let dx = client.right.saturating_sub(width);
    let dy = client.bottom.saturating_sub(height);
    for (anchor, base) in anchors.iter().zip(layout.base) {
        if !layout.owner.current() {
            break;
        }
        if let Some(child) = window.child(anchor.id) {
            child.place(anchored_rect(base, anchor.flags, dpi, layout.dpi, dx, dy));
        }
    }
    true
}

#[test]
fn anchor_resizing_preserves_dpi_rounding_and_move_flags() {
    let base = tagRECT {
        left: -3,
        top: 7,
        right: 31,
        bottom: 42,
    };
    let moved = anchored_rect(base, MOVE_X | GROW_Y, 144, 96, 6, -2);
    assert_eq!(
        (moved.left, moved.top, moved.right, moved.bottom),
        (1, 11, 53, 61)
    );
    let grown = anchored_rect(base, GROW_X | MOVE_Y, 96, 96, 11, 4);
    assert_eq!(
        (grown.left, grown.top, grown.right, grown.bottom),
        (-3, 11, 42, 46)
    );
}

#[test]
fn borrowed_dialog_anchors_use_only_the_native_control_capacity() {
    let anchors = [DialogAnchor {
        id: 2,
        flags: GROW_X,
    }; 40];
    let owner = FrameOwner::default();
    let frame = AnchoredDialog::empty(owner, &anchors);
    assert_eq!(frame.anchors.unwrap().len(), 32);
    assert_eq!(frame.base.len(), 32);
    let empty = AnchoredDialog::empty(owner, &[]);
    assert!(empty.anchors.unwrap().is_empty());
}

#[test]
fn invalid_anchor_counts_do_not_dereference_the_table() {
    let mut layout = DialogLayout {
        size: tagSIZE { cx: 12, cy: 12 },
        dpi: 96,
        ..Default::default()
    };
    for count in [-1, 1, 33, i32::MAX] {
        layout.count = count;
        // SAFETY: no table is present and the counts must be rejected before
        // touching the handle or reading any items.
        assert!(!unsafe { size_dialog(null_mut(), &layout, 5, 0, 0) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn molding_icons_keep_their_pixel_budget_at_high_dpi() {
        assert_eq!(ReportImages::icon_side(72, 759), Some(72));
        assert_eq!(ReportImages::icon_side(144, 759), Some(144));
        assert_eq!(ReportImages::icon_side(216, 759), Some(148));
        assert_eq!(ReportImages::icon_side(216, 0), None);
        assert_eq!(ReportImages::icon_side(216, 4097), None);
    }

    /// A record that starts at an odd address, as a packed one can. Every
    /// byte that the sender did not set keeps a value that no test expects.
    struct Lent(Vec<u8>);

    impl Lent {
        fn of<T>() -> Self {
            Self(vec![0xa5; size_of::<T>() + 2])
        }

        fn at(&mut self, offset: usize) -> *mut u8 {
            let odd = 1 - self.0.as_ptr().addr() % 2;
            &raw mut self.0[odd + offset]
        }

        fn with<F: Copy>(mut self, offset: usize, value: F) -> Self {
            self.0[offset + size_of::<F>() + 1..].first().unwrap();
            // SAFETY: the whole value was just found to be in bounds.
            unsafe { self.at(offset).cast::<F>().write_unaligned(value) };
            self
        }

        fn read<F: Copy>(&mut self, offset: usize) -> F {
            self.0[offset + size_of::<F>() + 1..].first().unwrap();
            // SAFETY: as above. The tests only read numbers and points.
            unsafe { self.at(offset).cast::<F>().read_unaligned() }
        }

        fn lp(&mut self) -> i64 {
            self.at(0).expose_provenance() as i64
        }

        /// The header of a notification.
        fn sent<T>(from: *mut c_void, id: u64, code: i32) -> Self {
            Self::of::<T>()
                .with(offset_of!(tagNMHDR, hwndFrom), from)
                .with(offset_of!(tagNMHDR, idFrom), id)
                .with(offset_of!(tagNMHDR, code), code as u32)
        }

        /// The bytes that two copies of one record do not share.
        fn changes(&mut self, before: &[u8]) -> Vec<usize> {
            let odd = 1 - self.0.as_ptr().addr() % 2;
            let pairs = self.0[odd..].iter().zip(before);
            let changed = pairs.enumerate().filter(|(_, (now, then))| now != then);
            changed.map(|(offset, _)| offset).collect()
        }
    }

    const FROM: *mut c_void = std::ptr::without_provenance_mut(0x1234);

    #[test]
    fn missing_message_records_are_never_followed() {
        // SAFETY: zero stands for a message without a record.
        unsafe {
            assert_eq!(lent::notice(0), None);
            assert_eq!(lent::cell(0), None);
            assert_eq!(lent::changed_state(0), None);
            assert_eq!(lent::key(0), None);
            assert_eq!(lent::bar_stage(0), None);
            assert!(lent::drawing(0).is_none());
            assert!(!lent::set_least_size(0, tagPOINT { x: 1, y: 2 }));
            lent::color_button(0, &LIGHT_UI);
        }
        // SAFETY: as above.
        unsafe {
            assert_eq!(bar_reply(0, &LIGHT_UI), None);
            assert_eq!(dark_reply(null_mut(), 78, 0, 0), None);
            assert_eq!(dark_reply(null_mut(), 43, 0, 0), None);
        }
    }

    #[test]
    fn notifications_are_read_one_field_at_a_time() {
        let mut plain = Lent::sent::<tagNMHDR>(FROM, 7, -12);
        let mut click = Lent::sent::<tagNMITEMACTIVATE>(FROM, 7, -3)
            .with(offset_of!(tagNMITEMACTIVATE, iItem), 5)
            .with(offset_of!(tagNMITEMACTIVATE, iSubItem), 2);
        let mut key =
            Lent::sent::<tagLVKEYDOWN>(FROM, 7, -155).with(offset_of!(tagLVKEYDOWN, wVKey), 46u16);
        let change = |what: u32| {
            Lent::sent::<tagNMLISTVIEW>(FROM, 7, -101)
                .with(offset_of!(tagNMLISTVIEW, iItem), 3)
                .with(offset_of!(tagNMLISTVIEW, uChanged), what)
                .with(offset_of!(tagNMLISTVIEW, uOldState), 0x1000u32)
                .with(offset_of!(tagNMLISTVIEW, uNewState), 0x2002u32)
        };
        // SAFETY: each record holds the fields that its code documents.
        unsafe {
            let notice = lent::notice(plain.lp()).unwrap();
            assert_eq!((notice.from, notice.id, notice.code), (FROM, 7, -12));
            assert_eq!(lent::cell(click.lp()), Some((5, 2)));
            assert_eq!(lent::key(key.lp()), Some(46));
            assert_eq!(lent::changed_state(change(8).lp()), Some((3, 0x3002)));
            // A new label or image leaves the two states unset.
            assert_eq!(lent::changed_state(change(1).lp()), Some((3, 0)));
        }
    }

    #[test]
    fn toolbar_colors_are_stored_only_before_a_button() {
        let stage =
            offset_of!(_NMTBCUSTOMDRAW, nmcd) + offset_of!(tagNMCUSTOMDRAWINFO, dwDrawStage);
        let colors = [
            (offset_of!(_NMTBCUSTOMDRAW, clrText), DARK_UI.text),
            (offset_of!(_NMTBCUSTOMDRAW, clrTextHighlight), DARK_UI.text),
            (offset_of!(_NMTBCUSTOMDRAW, clrBtnHighlight), DARK_UI.hover),
            (offset_of!(_NMTBCUSTOMDRAW, clrBtnFace), DARK_UI.chrome),
            (
                offset_of!(_NMTBCUSTOMDRAW, clrHighlightHotTrack),
                DARK_UI.hover,
            ),
        ];
        for (code, reply) in [(1u32, Some(32)), (65537, Some(8388608 | 131072)), (2, None)] {
            let mut draw = Lent::sent::<_NMTBCUSTOMDRAW>(FROM, 7, -12).with(stage, code);
            let odd = draw.lp() as usize - draw.0.as_ptr().addr();
            let before = draw.0[odd..].to_vec();
            // SAFETY: the record holds a header and a stage.
            assert_eq!(unsafe { bar_reply(draw.lp(), &DARK_UI) }, reply);
            if code != 65537 {
                assert!(draw.changes(&before).is_empty());
                continue;
            }
            for (offset, color) in colors {
                assert_eq!(draw.read::<u32>(offset), color);
            }
            let stored = |at: usize| colors.iter().any(|&(o, _)| (o..o + 4).contains(&at));
            assert!(draw.changes(&before).into_iter().all(stored));
        }
    }

    fn drawn(kind: u32, id: u32, control: *mut c_void) -> Lent {
        Lent::of::<tagDRAWITEMSTRUCT>()
            .with(offset_of!(tagDRAWITEMSTRUCT, CtlType), kind)
            .with(offset_of!(tagDRAWITEMSTRUCT, CtlID), id)
            .with(offset_of!(tagDRAWITEMSTRUCT, itemID), 6u32)
            .with(offset_of!(tagDRAWITEMSTRUCT, itemAction), 1u32)
            .with(offset_of!(tagDRAWITEMSTRUCT, itemState), 16u32)
            .with(offset_of!(tagDRAWITEMSTRUCT, hwndItem), control)
            .with(offset_of!(tagDRAWITEMSTRUCT, hDC), FROM)
            .with(
                offset_of!(tagDRAWITEMSTRUCT, rcItem),
                tagRECT {
                    left: 1,
                    top: 2,
                    right: 3,
                    bottom: 4,
                },
            )
            .with(offset_of!(tagDRAWITEMSTRUCT, itemData), 99u64)
    }

    #[test]
    fn drawing_records_name_an_item_only_for_controls_with_items() {
        for (kind, item, data) in [(2, 6, 99), (101, 6, 99), (4, 0, 0), (5, 0, 0)] {
            // SAFETY: every field of the record is set.
            let info = unsafe { lent::drawing(drawn(kind, 8, FROM).lp()) }.unwrap();
            assert_eq!((info.CtlType, info.CtlID), (kind, 8));
            assert_eq!((info.itemID, info.itemData), (item, data));
            assert_eq!((info.itemAction, info.itemState), (1, 16));
            assert_eq!((info.hwndItem, info.hDC), (FROM, FROM));
            assert_eq!(corners(info.rcItem), (1, 2, 3, 4));
        }
    }

    #[test]
    fn the_least_window_size_is_the_only_limit_that_changes() {
        let mut limits = Lent::of::<tagMINMAXINFO>();
        let odd = limits.lp() as usize - limits.0.as_ptr().addr();
        let before = limits.0[odd..].to_vec();
        // SAFETY: the buffer has room for the record.
        assert!(unsafe { lent::set_least_size(limits.lp(), tagPOINT { x: 640, y: 480 }) });
        let offset = offset_of!(tagMINMAXINFO, ptMinTrackSize);
        assert_eq!(limits.read::<[i32; 2]>(offset), [640, 480]);
        let field = offset..offset + size_of::<tagPOINT>();
        let changes = limits.changes(&before);
        assert!(changes.iter().all(|at| field.contains(at)));
    }

    #[test]
    fn control_classes_and_messages_keep_their_native_numbers() {
        let names: [(&[u16], Class); 7] = [
            (wide_str!("SysListView32"), Class::Report),
            (wide_str!("SYSTREEVIEW32"), Class::Tree),
            (wide_str!("Edit"), Class::Text),
            (wide_str!("COMBOBOX"), Class::Choice),
            (wide_str!("ComboBoxEx32"), Class::Other),
            (wide_str!("Edi"), Class::Other),
            (wide_str!(""), Class::Other),
        ];
        for (name, class) in names {
            assert_eq!(Class::named(wide_content(name)), class);
        }
        assert_eq!(Class::named(&[0x145, 100, 105, 116]), Class::Other);
        let button = Window::new(FROM).unwrap();
        assert_eq!(Ask::Press(13, button).parts(), (273, 13, 0x1234));
        assert_eq!(Ask::SelectText.parts(), (177, 0, -1));
        assert_eq!(Ask::FinishCell(27, 5).parts(), (33197, 27, 5));
        assert_eq!(Ask::Choose(-1).parts(), (334, u64::MAX, 0));
        assert_eq!(GridAsk::Next(-1, 2).parts(), (12, u64::MAX, 2));
        assert_eq!(GridAsk::Scroll(-4, -9).parts(), (20, -4i64 as u64, -9));
        assert_eq!(SliderAsk::Range(-5, 300).parts(), (6, 1, 0x012c_fffb));
        assert_eq!(SliderAsk::Move(-5).parts(), (5, 1, -5));
        assert_eq!(ListAction::Mark(4).parts(), (389, 1, 4));
    }

    #[test]
    fn report_records_name_only_the_parts_that_are_set() {
        let text = WideText::new(&[65, 0]).unwrap();
        assert!(WideText::new(&[65]).is_none());
        let plain = RowSpec::new(3, text).record();
        assert_eq!((plain.mask, plain.iItem), (1, 3));
        assert_eq!(plain.pszText, text.input());
        let full = RowSpec {
            image: Some(4),
            tag: Some(-5),
            group: Some(6),
            ..RowSpec::new(3, text)
        };
        let full = full.record();
        assert_eq!(full.mask, 1 | 2 | 4 | 256);
        assert_eq!((full.iImage, full.lParam, full.iGroupId), (4, -5, 6));
        let empty = ColumnSpec::default().record();
        assert_eq!((empty.mask, empty.pszText), (0, null_mut()));
        for (align, format) in [
            (ColumnAlign::Left, 0),
            (ColumnAlign::Right, 1),
            (ColumnAlign::Center, 2),
        ] {
            let column = ColumnSpec {
                title: Some(text),
                width: Some(90),
                align: Some(align),
            };
            let column = column.record();
            assert_eq!((column.mask, column.fmt, column.cx), (7, format, 90));
        }
    }

    /// A hidden window with real child controls. Each test registers it as
    /// a dialog, so every lookup and message takes its usual path.
    struct TestDialog(Window);

    impl TestDialog {
        fn new() -> Self {
            Self::create(wide_ptr!("STATIC"), 0x8000_0000, null_mut(), 0)
                .map(Self)
                .unwrap()
        }

        fn create(class: *mut u16, style: u32, owner: *mut c_void, id: i64) -> Option<Window> {
            let (title, id) = (wide_ptr!("Layout test"), windowing::handle(id));
            let none = null_mut();
            // SAFETY: hidden windows of system classes with static names.
            Window::new(unsafe {
                CreateWindowExW(
                    0, class, title, style, 20, 30, 400, 300, owner, id, none, none,
                )
            })
        }

        fn add(&self, class: *mut u16, id: i64, style: u32) -> Window {
            Self::create(class, 0x4000_0000 | style, self.0.raw(), id).unwrap()
        }

        fn with<R>(run: impl FnOnce(&Self, DialogWindow<'_>) -> R) -> R {
            with_test_editor(|| {
                let dialog = Self::new();
                dialogs::with_dialog(dialog.0.raw(), |window| run(&dialog, window))
            })
        }
    }

    impl Drop for TestDialog {
        fn drop(&mut self) {
            self.0.destroy();
        }
    }

    const LIST: i32 = 7;

    /// LVS_REPORT and LVS_SHOWSELALWAYS.
    fn with_report(run: impl FnOnce(&TestDialog, ReportList<'_>)) {
        TestDialog::with(|dialog, window| {
            dialog.add(wide_ptr!("SysListView32"), LIST.into(), 1 | 8);
            // SAFETY: this is a new standard list view.
            let report = unsafe { ReportList::attach(window, LIST) }.unwrap();
            // SAFETY: as above.
            assert!(unsafe { ReportList::attach(window, LIST + 1) }.is_none());
            run(dialog, report);
        });
    }

    #[test]
    fn report_rows_keep_their_tags_while_the_list_is_open() {
        with_report(|_, report| {
            report.columns([&[65, 0], &[66, 0]], [1, 2]);
            assert_eq!(report.column_order(2), Some(vec![0, 1]));
            assert_eq!(report.column_order(3), None);
            let widths = [report.column_edge(0), report.column_edge(1)].map(Option::unwrap);
            assert_eq!(MulDiv(widths[1], 1, 3), widths[0]);
            for tag in 1..=3 {
                let row = report.insert([&[64 + tag as u16, 0], &[48, 0]], tag);
                assert_eq!(row, Some(tag as i32 - 1));
            }
            assert_eq!(report.insert([&[65, 0], &[48]], 9), None);
            assert_eq!(report.row_index(2, 3), Some(2));
            report.select(1);
            assert_eq!((report.selected(), report.focused()), (Some(1), Some(1)));
            assert_eq!(report.selections().collect::<Vec<_>>(), [1]);
            // The selection moves along with its row.
            report.sort_tags(Some(&[(2 << 32) | 1, (1 << 32) | 2, 3]));
            let order = [0, 1, 2].map(|row| report.row_index(row, 3));
            assert_eq!(order, [Some(2), Some(1), Some(0)]);
            report.sort_indicator(1, Some(true));
            let header = report.header().unwrap();
            assert_eq!(header.format(1).unwrap() & (512 | 1024), 512);
            report.sort_indicator(1, None);
            assert_eq!(header.format(1).unwrap() & (512 | 1024), 0);
            assert!(report.refill().is_some());
            assert_eq!(report.tag(0), None);

            dialogs::close_dialog(report.window.handle);
            assert!(!report.live() && report.header().is_none());
            assert_eq!(report.insert([&[65, 0], &[48, 0]], 4), None);
            assert_eq!(report.grid().ask(GridAsk::Count), None);
            assert!(report.refill().is_none() && report.pause_drawing().is_none());
        });
    }

    #[test]
    fn report_events_come_only_from_the_attached_list() {
        with_report(|dialog, report| {
            let (list, id) = (report.list.raw(), LIST as u64);
            let column = offset_of!(tagNMLISTVIEW, iSubItem);
            let row = offset_of!(tagNMLISTVIEW, iItem);
            // SAFETY: each record holds the fields that its code documents.
            let event = |mut record: Lent| unsafe { report.event(id, record.lp()) };
            let sent = |code| Lent::sent::<tagNMITEMACTIVATE>(list, id, code);
            assert!(matches!(
                event(sent(-108).with(column, 4)),
                Some(ReportEvent::Column(4))
            ));
            assert!(event(sent(-108).with(column, -1)).is_none());
            assert!(matches!(
                event(sent(-3).with(row, 2).with(column, 1)),
                Some(ReportEvent::Click {
                    row: 2,
                    column: 1,
                    twice: true
                })
            ));
            assert!(event(sent(-2).with(row, -1).with(column, 0)).is_none());
            let key = offset_of!(tagLVKEYDOWN, wVKey);
            assert!(matches!(
                event(sent(-155).with(key, 46u16)),
                Some(ReportEvent::Key(46))
            ));
            assert!(matches!(event(sent(-4)), Some(ReportEvent::Return)));
            assert!(matches!(event(sent(-180)), Some(ReportEvent::EndEdit)));
            assert!(matches!(event(sent(-101)), Some(ReportEvent::Changed)));
            assert!(event(sent(-5)).is_none());
            let other = Lent::sent::<tagNMHDR>(dialog.0.raw(), id, -4);
            assert!(event(other).is_none());
            assert!(event(Lent::sent::<tagNMHDR>(list, id + 1, -4)).is_none());
            // SAFETY: there is no record to follow.
            unsafe {
                assert!(report.event(id, 0).is_none());
                assert!(report.state_change(0).is_none());
            }
        });
    }

    #[test]
    fn report_checks_are_read_back_from_the_list() {
        with_report(|_, report| {
            report.columns([&[65, 0]], [1]);
            report.configure_checks(false);
            assert_eq!(report.insert([&[65, 0]], 1), Some(0));
            report.check_row(0, true);
            assert!(report.row_checked(0));
            let change = |old: u32, new: u32| {
                let mut record = Lent::of::<tagNMLISTVIEW>()
                    .with(offset_of!(tagNMLISTVIEW, iItem), 0)
                    .with(offset_of!(tagNMLISTVIEW, uChanged), 8u32)
                    .with(offset_of!(tagNMLISTVIEW, uOldState), old)
                    .with(offset_of!(tagNMLISTVIEW, uNewState), new);
                // SAFETY: the record names the row and both states.
                unsafe { report.state_change(record.lp()) }
            };
            assert_eq!(change(0x1000, 0x2000), Some((0, false, Some(true))));
            assert_eq!(change(0, 2), Some((0, true, None)));
            report.check_row(0, false);
            assert_eq!(change(0x2000, 0x1002), Some((0, true, Some(false))));
        });
    }

    #[test]
    fn a_cell_editor_belongs_to_one_list_and_one_ticket() {
        with_report(|dialog, report| {
            report.columns([&[65, 0], &[66, 0]], [1, 1]);
            assert_eq!(report.insert([&[65, 0], &[66, 0]], 1), Some(0));
            let edit = report.input(0, 1, false).unwrap();
            // Only one cell is edited at a time.
            assert!(report.input(0, 0, false).is_none());
            let control = dialog.0.child(CELL_ID).unwrap();
            assert!(edit.live() && edit.is_control(control.number()));
            assert!(!edit.is_control(0) && !edit.is_control(report.list.number()));
            assert!(edit.set_text(&[65, 66, 0], 8));
            assert_eq!(edit.text(), Some(vec![65, 66]));
            assert!(!edit.set_text(&[65, 66, 67, 0], 2) && !edit.set_text(&[65], 2));
            assert_eq!(edit.read_text(&mut [0; 2]), None);
            edit.number(42);
            assert_eq!(edit.text(), Some(vec![52, 50]));
            assert!(edit.selection().is_none() && edit.choice(&[65, 0], 1, true).is_none());
            // WM_GETDLGCODE asks for the keys that finish an edit.
            // SAFETY: without a record, the parameters are numbers.
            assert_eq!(unsafe { control.send(135, 27, 0) }, 4);
            std::mem::drop(edit);
            assert!(dialog.0.child(CELL_ID).is_none());

            let combo = report.input(0, 0, true).unwrap();
            assert_eq!(combo.choice(&[66, 0], 20, false), Some(0));
            assert_eq!(combo.choice(&[65, 0], 10, true), Some(0));
            assert_eq!(combo.selection(), None);
            combo.pick(1);
            assert_eq!(combo.selection(), Some((1, 20)));
            assert!(combo.text().is_none() && !combo.is_dropdown(null_mut()));
            // The dialog can destroy the control before its owner does.
            dialog.0.child(CELL_ID).unwrap().destroy();
            assert!(!combo.live() && combo.state.handle.get().is_none());
        });
    }

    #[test]
    fn owner_drawn_items_must_come_from_a_child_of_the_dialog() {
        TestDialog::with(|dialog, window| {
            let list = dialog.add(wide_ptr!("LISTBOX"), 8, 0).raw();
            // SAFETY: every field of each record is set.
            let draw = |wp, mut record: Lent| unsafe { window.draw_item(wp, record.lp()) };
            assert_eq!(draw(8, drawn(2, 8, list)).unwrap().itemID, 6);
            assert_eq!(draw(8, drawn(5, 8, list)).unwrap().itemID, 0);
            assert!(draw(9, drawn(2, 8, list)).is_none());
            assert!(draw(8, drawn(2, 8, dialog.0.raw())).is_none());
            assert!(draw(8, drawn(2, 8, null_mut())).is_none());
            assert!(draw(0, drawn(2, 0, list)).is_none());
            // SAFETY: there is no record to follow.
            assert!(unsafe { window.draw_item(8, 0) }.is_none());
            dialogs::close_dialog(window.handle);
            assert!(draw(8, drawn(2, 8, list)).is_none());
        });
    }

    #[test]
    fn text_lists_sliders_and_choices_check_the_class_of_their_control() {
        TestDialog::with(|dialog, window| {
            dialog.add(wide_ptr!("LISTBOX"), 8, 0);
            dialog.add(wide_ptr!("COMBOBOX"), 9, 3);
            dialog.add(wide_ptr!("msctls_trackbar32"), 10, 0);
            // SAFETY: these are new standard controls.
            unsafe {
                assert!(TextList::attach(window, 9).is_none());
                assert!(TextList::multiple(window, 8).is_none());
                assert!(DialogSlider::attach(window, 8).is_none());
            }
            // SAFETY: as above.
            let (rows, bar) = unsafe {
                let bar = DialogSlider::attach(window, 10).unwrap();
                (TextList::attach(window, 8).unwrap(), bar)
            };
            let labels: [&[u16]; 2] = [&[65, 0], &[66, 0]];
            assert_eq!(rows.refill(labels, 5, Some(1)), Some(()));
            assert_eq!((rows.selected(5, 2), rows.selected(4, 2)), (Some(1), None));
            assert_eq!(rows.refill([&[65][..]], 5, None), None);
            let ordered = rows.rebuild_ordered(3, |i| [65 + i as u16, 0], Some(2), None);
            assert_eq!((ordered, rows.selection(3)), (Some(()), Some(2)));

            assert_eq!(window.combo(9, labels, 1), Some(()));
            assert_eq!(window.combo_index(9), Some(1));
            assert_eq!(window.combo(8, labels, 1), None);

            bar.range(-10, 40, 5);
            bar.set(25);
            assert_eq!(bar.position_from(bar.bar.number()), Some(25));
            assert_eq!(bar.position_from(rows.list.number()), None);

            assert!(window.try_child_text(8, &[65, 0]));
            assert!(!window.try_child_text(8, &[65]) && !window.try_child_text(99, &[0]));
            let mut text = [0; 8];
            assert_eq!(window.read_child(8, &mut text), Some(&[65][..]));
            dialogs::close_dialog(window.handle);
            assert_eq!(window.read_child(8, &mut text), None);
            assert!(rows.selection(3).is_none() && !bar.live());
        });
    }

    #[test]
    fn anchored_children_follow_a_real_window() {
        TestDialog::with(|dialog, window| {
            let child = dialog.add(wide_ptr!("LISTBOX"), 8, 256);
            static ANCHORS: [DialogAnchor; 2] = [
                DialogAnchor {
                    id: 8,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor { id: 77, flags: 0 },
            ];
            // SAFETY: the window is live on this thread.
            let layout = unsafe { dialog_layout(window.handle, &ANCHORS) };
            assert_eq!((layout.size.cx, layout.size.cy), (400, 300));
            assert_eq!(corners(layout.base[1]), (0, 0, 0, 0));
            let before = child.bounds().unwrap();
            let grown = tagRECT {
                right: 460,
                bottom: 340,
                ..Default::default()
            };
            dialog.0.arrange(grown, 2 | 4 | 16);
            // SAFETY: WM_SIZE carries numbers only.
            let resize = |h, wp| unsafe { resize_dialog(h, layout, 5, wp, 0) };
            assert!(!resize(window.handle, 1) && !resize(child.raw(), 0));
            assert_eq!(corners(child.bounds().unwrap()), corners(before));
            assert!(resize(window.handle, 0));
            let after = child.bounds().unwrap();
            assert_eq!((after.left, after.top), (before.left, before.top + 40));
            assert_eq!(
                (after.right, after.bottom),
                (before.right + 60, before.bottom + 40)
            );

            let mut limits = Lent::of::<tagMINMAXINFO>();
            // SAFETY: the buffer has room for the record.
            assert!(unsafe { resize_dialog(window.handle, layout, 36, 0, limits.lp()) });
            let least = limits.read::<[i32; 2]>(offset_of!(tagMINMAXINFO, ptMinTrackSize));
            let (style, extended) = (dialog.0.style(), dialog.0.extended_style());
            assert_eq!((least, style & 0x00c4_0000, extended), ([400, 300], 0, 0));
            // SAFETY: there is no record to write.
            assert!(!unsafe { resize_dialog(window.handle, layout, 36, 0, 0) });
            // A window that takes over the handle does not get the layout.
            dialogs::close_dialog(window.handle);
            assert!(!resize(window.handle, 0));
        });
    }

    #[test]
    fn a_dialog_returns_to_its_saved_position() {
        TestDialog::with(|dialog, _| {
            with_preferences("{}", |prefs| {
                let window = dialog.0;
                let saved = window.bounds().unwrap();
                // SAFETY: no view of the preferences is open.
                unsafe { store_dialog_place(window, false) };
                assert_eq!(prefs.positions(), 1);
                let moved = tagRECT {
                    left: 90,
                    top: 80,
                    right: 190,
                    bottom: 180,
                };
                window.arrange(moved, 4 | 16);
                // SAFETY: as above. A chooser with this title is different.
                unsafe { restore_dialog_place(window, true) };
                assert_eq!(corners(window.bounds().unwrap()), corners(moved));
                // SAFETY: as above.
                unsafe { restore_dialog_place(window, false) };
                let now = window.bounds().unwrap();
                // A fixed size stays. There may be no monitor to move on.
                assert_eq!(windowing::extent(now), (100, 100));
                let wanted = DialogPlace::measured(saved, window.dpi());
                let wanted = wanted.bounds(moved, window.dpi(), false);
                let place = windowing::work_area(wanted)
                    .map_or(moved, |work| fit_work_area(wanted, work, false));
                assert_eq!(corners(now), corners(place));
            });
        });
    }

    #[test]
    fn dark_controls_answer_only_for_their_own_class() {
        TestDialog::with(|dialog, _| {
            let colors = ui_colors();
            set_ui_colors(DARK_UI);
            let bar = dialog.add(wide_ptr!("ToolbarWindow32"), 8, 0).raw();
            let list = dialog.add(wide_ptr!("LISTBOX"), 9, 0).raw();
            let stage =
                offset_of!(_NMTBCUSTOMDRAW, nmcd) + offset_of!(tagNMCUSTOMDRAWINFO, dwDrawStage);
            let h = dialog.0.raw();
            let reply = |from, code| {
                let mut draw = Lent::sent::<_NMTBCUSTOMDRAW>(from, 8, code).with(stage, 1u32);
                // SAFETY: the record holds a header and a stage.
                unsafe { dark_reply(h, 78, 8, draw.lp()) }
            };
            assert_eq!(reply(bar, -12), Some(32));
            assert_eq!(reply(bar, -2), None);
            assert_eq!(reply(list, -12), None);
            assert_eq!(reply(null_mut(), -12), None);
            // SAFETY: every field is set.
            let reply = unsafe { dark_reply(h, 43, 8, drawn(2, 8, list).lp()) };
            // Only the tabs are drawn here.
            assert_eq!(reply, None);
            set_ui_colors(colors);
        });
    }
}
