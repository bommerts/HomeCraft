use crate::*;
#[path = "workspaces.rs"]
pub(crate) mod workspaces;
pub(crate) use workspaces::save_changes as save_profile_changes;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    rc::Rc,
};

/// Every call this module makes to a window goes through this layer.
///
/// A window handle is a number that Windows looks up on each call, so a
/// handle to a window that is gone makes the call fail. What a call can get
/// wrong is a parameter that Windows reads as an address. No wrapper here
/// accepts one: a request carries numbers only, or the wrapper lends its
/// own local record of the exact type that the message documents for the
/// class it is sent to. The class is part of the handle's type, and only
/// this layer can make a typed handle.
///
/// A send runs the control's window procedure before it returns, and that
/// can run this module again. Callers confirm that a control still belongs
/// to the current generation after every call, before they use the reply.
mod native {
    use super::*;

    /// Any window. Only requests that mean the same to every class of
    /// window can be made of one.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Window(*mut c_void);

    impl Default for Window {
        fn default() -> Self {
            Self(null_mut())
        }
    }

    /// What this module posts to a window of the editor.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Posted {
        /// Run a command once the current message has been handled.
        Command(i32),
        /// Arrange the toolbars again.
        Rearrange,
    }

    impl Posted {
        pub(super) fn parts(self) -> (u32, u64, i64) {
            match self {
                Self::Command(cmd) => (273, cmd as u64, 0),
                Self::Rearrange => (32768 + 80, 0, 0),
            }
        }
    }

    impl Window {
        pub(super) fn from_raw(handle: *mut c_void) -> Self {
            Self(handle)
        }

        pub(super) fn raw(self) -> *mut c_void {
            self.0
        }

        /// A handle that names no window, for tests of the bookkeeping.
        #[cfg(test)]
        pub(super) fn fake(number: usize) -> Self {
            Self(std::ptr::without_provenance_mut(number))
        }

        pub(super) fn is_null(self) -> bool {
            self.0.is_null()
        }

        /// Send a request made of numbers. Only this layer builds the
        /// parts, from a typed request that holds no address.
        fn send((message, wp, lp): (u32, u64, i64), to: Self) -> i64 {
            // SAFETY: both parameters are numbers, so the receiving window
            // procedure has no address to follow. Windows rejects a handle
            // that names no window.
            unsafe { SendMessageW(to.0, message, wp, lp) }
        }

        pub(super) fn post(self, message: Posted) {
            let (message, wp, lp) = message.parts();
            // SAFETY: a posted message carries two numbers, and Windows
            // queues nothing for a handle that names no window.
            unsafe { PostMessageW(self.0, message, wp, lp) };
        }

        pub(super) fn start_timer(self, id: u64, milliseconds: u32) {
            // SAFETY: no callback is registered, so the timer can only
            // post WM_TIMER to this window.
            unsafe { SetTimer(self.0, id, milliseconds, None) };
        }

        pub(super) fn stop_timer(self, id: u64) {
            // SAFETY: the call takes a handle and a number.
            unsafe { KillTimer(self.0, id) };
        }

        pub(super) fn place(self, x: i32, y: i32, width: i32, height: i32, repaint: bool) {
            // SAFETY: the call takes a handle and numbers.
            unsafe { MoveWindow(self.0, x, y, width, height, i32::from(repaint)) };
        }

        /// Move and size a window without activating it.
        pub(super) fn set_bounds(self, x: i32, y: i32, width: i32, height: i32) {
            // SAFETY: the call takes a handle and numbers. No window is
            // named to insert this one after.
            unsafe { SetWindowPos(self.0, null_mut(), x, y, width, height, 16) };
        }

        /// Show a window without activating it, or hide it.
        pub(super) fn show(self, visible: bool) {
            // SAFETY: the call takes a handle and a number.
            unsafe { ShowWindow(self.0, if visible { 8 } else { 0 }) };
        }

        pub(super) fn enable(self, enabled: bool) {
            // SAFETY: the call takes a handle and a number.
            unsafe { EnableWindow(self.0, i32::from(enabled)) };
        }

        pub(super) fn destroy(self) {
            // SAFETY: Windows destroys only a live window of this thread
            // and fails for any other handle.
            unsafe { DestroyWindow(self.0) };
        }

        pub(super) fn focus(self) {
            // SAFETY: the call takes a handle, and null removes the focus.
            unsafe { SetFocus(self.0) };
        }

        pub(super) fn visible(self) -> bool {
            // SAFETY: the query takes a handle.
            unsafe { IsWindowVisible(self.0) != 0 }
        }

        pub(super) fn contains(self, child: Window) -> bool {
            // SAFETY: the query takes two handles.
            unsafe { IsChild(self.0, child.0) != 0 }
        }

        /// Replace a window's text. Text without a terminator is refused.
        pub(super) fn set_text(self, text: &[u16]) -> bool {
            if !text.contains(&0) {
                return false;
            }
            // SAFETY: the text ends inside the slice, and the window copies
            // it before the call returns.
            unsafe { SetWindowTextW(self.0, text.as_ptr().cast_mut()) != 0 }
        }

        /// Copy a window's text, cut to fit and always terminated.
        pub(super) fn text<const N: usize>(self) -> [u16; N] {
            let mut text = [0; N];
            if let Some(capacity) = i32::try_from(N).ok().filter(|&n| n > 0) {
                // SAFETY: the local buffer is writable for its own length.
                unsafe { GetWindowTextW(self.0, text.as_mut_ptr(), capacity) };
            }
            text
        }

        /// Ask for one WM_MOUSELEAVE when the pointer leaves this window.
        pub(super) fn track_leave(self) {
            let mut request = tagTRACKMOUSEEVENT {
                cbSize: size_of::<tagTRACKMOUSEEVENT>() as u32,
                dwFlags: 2,
                hwndTrack: self.0,
                dwHoverTime: 0,
            };
            // SAFETY: the local request is read before the call returns.
            unsafe { TrackMouseEvent(&raw mut request) };
        }

        /// Convert a rectangle from this window's client area to the screen.
        pub(super) fn to_screen(self, mut rect: tagRECT) -> tagRECT {
            // SAFETY: a rectangle is two points, and both are local.
            unsafe { MapWindowPoints(self.0, null_mut(), (&raw mut rect).cast(), 2) };
            rect
        }
    }

    /// The window that has captured the mouse on this thread, if any.
    pub(super) fn capture() -> Window {
        // SAFETY: the query has no parameters.
        Window(unsafe { GetCapture() })
    }

    /// The pointer's position on the screen. The fallback stays if the
    /// position cannot be read.
    pub(super) fn cursor(fallback: tagPOINT) -> tagPOINT {
        let mut at = fallback;
        // SAFETY: the local point is writable.
        unsafe { GetCursorPos(&raw mut at) };
        at
    }

    /// What sets one kind of child control apart from another.
    struct Child {
        extended: u32,
        class: &'static [u16],
        title: &'static [u16],
        style: u32,
        width: i32,
        height: i32,
        parent: Window,
        id: i64,
    }

    /// Create a child control. Off the editor thread nothing is created.
    fn child(spec: Child) -> Window {
        if !editor_available() || !spec.class.contains(&0) || !spec.title.contains(&0) {
            return Window::default();
        }
        // SAFETY: both names are terminated static text. The child style is
        // always set, for which the menu parameter is a control number and
        // not an address. Windows checks the parent, and no creation data
        // is lent.
        Window(unsafe {
            CreateWindowExW(
                spec.extended,
                spec.class.as_ptr().cast_mut(),
                spec.title.as_ptr().cast_mut(),
                1073741824 | spec.style,
                0,
                0,
                spec.width,
                spec.height,
                spec.parent.0,
                std::ptr::without_provenance_mut(spec.id as usize),
                app().instance.get(),
                null_mut(),
            )
        })
    }

    /// The plain parent of the rebar. It receives the rebar's notices.
    pub(super) fn frame(parent: Window) -> Window {
        child(Child {
            extended: 65536,
            class: wide_str!("STATIC"),
            title: wide_str!(""),
            style: 67108864 | 33554432,
            width: 1,
            height: 1,
            parent,
            id: 0,
        })
    }

    pub(super) fn rebar(parent: Window) -> Rebar {
        Rebar(child(Child {
            extended: 0,
            class: wide_str!("ReBarWindow32"),
            title: wide_str!(""),
            style: 268435456 | 67108864 | 33554432 | 512 | 1024 | 8 | 4 | 64,
            width: 1,
            height: 1,
            parent,
            id: 0,
        }))
    }

    pub(super) fn toolbar(parent: Window, title: &'static [u16], id: i64, visible: bool) -> Bar {
        let shown = if visible { 268435456 } else { 0 };
        Bar(child(Child {
            extended: 0,
            class: wide_str!("ToolbarWindow32"),
            title,
            style: shown | 33554432 | 67108864 | 64 | 4 | 8 | 256 | 2048 | 4096,
            width: 1,
            height: 1,
            parent,
            id,
        }))
    }

    /// A combo box inside a toolbar. The search field can be typed in and
    /// draws its own rows. A selector only lists its choices.
    pub(super) fn combo(parent: Bar, id: i32, width: i32, height: i32, search: bool) -> Combo {
        let kind = if search { 2 | 64 | 512 | 16 } else { 3 };
        Combo(child(Child {
            extended: 0,
            class: wide_str!("COMBOBOX"),
            title: wide_str!(""),
            style: 268435456 | 65536 | 2097152 | 1024 | kind,
            width,
            height,
            parent: parent.0,
            id: i64::from(id),
        }))
    }

    /// A request to a toolbar that is made of numbers only.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum BarAsk {
        ButtonBytes,
        NoImages,
        ExtendedStyle(u32),
        IconSize(i32),
        ButtonSize(i32),
        TextRows(u32),
        ButtonCount,
        DeleteButton(i64),
        Enable(i32, bool),
        Check(i32, bool),
        State(i32),
        SetState(i32, i32),
        Image(i32, i32),
        Images,
        /// Release the mouse button outside every toolbar button.
        ReleaseOutside,
        CancelMode,
    }

    impl BarAsk {
        pub(super) fn parts(self) -> (u32, u64, i64) {
            let square = |side| tagPOINT { x: side, y: side }.message_bits();
            match self {
                Self::ButtonBytes => (1024 + 30, size_of::<_TBBUTTON>() as u64, 0),
                Self::NoImages => (1024 + 48, 0, 0),
                Self::ExtendedStyle(style) => (1024 + 84, 0, i64::from(style)),
                Self::IconSize(side) => (1024 + 32, 0, square(side)),
                Self::ButtonSize(side) => (1024 + 31, 0, square(side)),
                Self::TextRows(rows) => (1024 + 60, u64::from(rows), 0),
                Self::ButtonCount => (1024 + 24, 0, 0),
                Self::DeleteButton(index) => (1024 + 22, index as u64, 0),
                Self::Enable(code, on) => (1024 + 1, code as u64, i64::from(on)),
                Self::Check(code, on) => (1024 + 2, code as u64, i64::from(on)),
                Self::State(code) => (1024 + 18, code as u64, 0),
                Self::SetState(code, state) => (1024 + 17, code as u64, state as i64),
                Self::Image(code, image) => (1024 + 43, code as u64, image as i64),
                Self::Images => (1024 + 49, 0, 0),
                Self::ReleaseOutside => (514, 0, 0xffff_ffff),
                Self::CancelMode => (31, 0, 0),
            }
        }

        /// Any window can be asked, since the request holds no address.
        /// Only a toolbar gives it this meaning.
        pub(super) fn send_to(self, window: Window) -> i64 {
            Window::send(self.parts(), window)
        }
    }

    /// One button to add to a toolbar. No variant holds an address.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum NativeButton {
        /// Space between two groups of buttons.
        Gap { width: i32 },
        /// An icon without text. A menu button opens a menu when pressed.
        Icon { image: i32, code: i32, menu: bool },
        /// Room for a control that is placed over the toolbar.
        Field { code: i32, width: i32 },
        /// A button with neither an icon nor text.
        Bare { code: i32 },
    }

    impl NativeButton {
        pub(super) fn record(self) -> _TBBUTTON {
            match self {
                Self::Gap { width } => _TBBUTTON {
                    iBitmap: width,
                    fsStyle: 1,
                    ..Default::default()
                },
                Self::Icon { image, code, menu } => _TBBUTTON {
                    iBitmap: image,
                    idCommand: code,
                    fsStyle: if menu { 128 } else { 0 },
                    iString: -1,
                    ..Default::default()
                },
                Self::Field { code, width } => _TBBUTTON {
                    iBitmap: width,
                    idCommand: code,
                    fsState: 4,
                    fsStyle: 1,
                    ..Default::default()
                },
                Self::Bare { code } => _TBBUTTON {
                    idCommand: code,
                    fsState: 4,
                    ..Default::default()
                },
            }
        }
    }

    /// A toolbar control.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub(super) struct Bar(Window);

    impl Bar {
        /// # Safety
        /// The window is a toolbar control, such as one that [`toolbar`]
        /// made, or it is no window at all.
        pub(super) unsafe fn assume(window: Window) -> Self {
            Self(window)
        }

        /// A handle that names no window, for tests of the bookkeeping.
        #[cfg(test)]
        pub(super) fn unused() -> Self {
            Self(Window::fake(0x10))
        }

        pub(super) fn window(self) -> Window {
            self.0
        }

        pub(super) fn is_null(self) -> bool {
            self.0.is_null()
        }

        pub(super) fn ask(self, request: BarAsk) -> i64 {
            request.send_to(self.0)
        }

        /// Draw this toolbar's buttons from a list of images.
        ///
        /// # Safety
        /// The toolbar keeps the list's address. The list must stay alive
        /// until the toolbar is destroyed or is told to use no images.
        pub(super) unsafe fn lend_images(self, list: &ControlImages) {
            // SAFETY: the list is alive now, and the caller keeps it for
            // as long as the toolbar may draw from it.
            unsafe { SendMessageW(self.0 .0, 1024 + 48, 0, list.handle() as i64) };
        }

        /// The bounds of the button with a command number.
        pub(super) fn button_rect(self, code: i32) -> (bool, tagRECT) {
            let mut rect = tagRECT::default();
            // SAFETY: a toolbar writes one rectangle to the local.
            let found =
                unsafe { SendMessageW(self.0 .0, 1024 + 51, code as u64, &raw mut rect as i64) };
            (found != 0, rect)
        }

        /// The bounds of the button at a position.
        pub(super) fn item_rect(self, index: i64) -> (bool, tagRECT) {
            let mut rect = tagRECT::default();
            // SAFETY: a toolbar writes one rectangle to the local.
            let found =
                unsafe { SendMessageW(self.0 .0, 1024 + 29, index as u64, &raw mut rect as i64) };
            (found != 0, rect)
        }

        /// Wrap the buttons into a number of rows, or more if needed.
        pub(super) fn set_rows(self, rows: i32) {
            let mut bounds = tagRECT::default();
            // SAFETY: a toolbar writes its new bounds to the local.
            unsafe {
                SendMessageW(
                    self.0 .0,
                    1024 + 39,
                    rows as u64 | (1 << 16),
                    &raw mut bounds as i64,
                )
            };
        }

        pub(super) fn add(self, button: NativeButton) -> bool {
            let mut record = button.record();
            // SAFETY: a toolbar copies the one local record. Its string
            // field holds no address in any of these variants.
            unsafe { SendMessageW(self.0 .0, 1024 + 68, 1, &raw mut record as i64) != 0 }
        }

        /// Add an icon button whose tooltip is the label. A drop-down
        /// button has an arrow beside it.
        ///
        /// # Safety
        /// The toolbar keeps the label's address. The label must stay at
        /// that address until the toolbar is destroyed.
        pub(super) unsafe fn add_labeled(
            self,
            code: i32,
            image: i32,
            drop: bool,
            label: &[u16; 512],
        ) -> bool {
            if !label.contains(&0) {
                return false;
            }
            let mut record = _TBBUTTON {
                iBitmap: image,
                idCommand: code,
                fsState: 4,
                fsStyle: if drop { 8 } else { 0 },
                iString: label.as_ptr() as i64,
                ..Default::default()
            };
            // SAFETY: a toolbar copies the local record, and the caller
            // keeps the terminated label where it is.
            unsafe { SendMessageW(self.0 .0, 1024 + 68, 1, &raw mut record as i64) != 0 }
        }

        /// The position of the button under a point, negative for none.
        pub(super) fn hit(self, mut at: tagPOINT) -> i64 {
            // SAFETY: a toolbar reads the local point.
            unsafe { SendMessageW(self.0 .0, 1024 + 69, 0, &raw mut at as i64) }
        }

        /// The command number of the button at a position.
        pub(super) fn command_at(self, index: i64) -> Option<i32> {
            let mut record = _TBBUTTON::default();
            // SAFETY: a toolbar fills in the one local record.
            let found =
                unsafe { SendMessageW(self.0 .0, 1024 + 23, index as u64, &raw mut record as i64) };
            (found != 0).then_some(record.idCommand)
        }

        /// The size that shows every button. Zero if it cannot be read.
        pub(super) fn ideal_size(self) -> tagSIZE {
            let mut size = tagSIZE::default();
            // SAFETY: a toolbar writes one size to the local.
            unsafe { SendMessageW(self.0 .0, 1024 + 83, 0, &raw mut size as i64) };
            size
        }
    }

    /// A request to a rebar that is made of numbers only.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum RebarAsk {
        BandCount,
        DeleteBand(i64),
        Background(u32),
        Ink(u32),
        Height,
    }

    impl RebarAsk {
        pub(super) fn parts(self) -> (u32, u64, i64) {
            match self {
                Self::BandCount => (1024 + 12, 0, 0),
                Self::DeleteBand(index) => (1024 + 2, index as u64, 0),
                Self::Background(color) => (1024 + 19, 0, i64::from(color)),
                Self::Ink(color) => (1024 + 21, 0, i64::from(color)),
                Self::Height => (1024 + 27, 0, 0),
            }
        }
    }

    /// One toolbar as a band of the rebar.
    #[derive(Clone, Copy)]
    pub(super) struct Band {
        /// Start a new row with this band.
        pub(super) first: bool,
        pub(super) ink: u32,
        pub(super) back: u32,
        pub(super) child: Bar,
        pub(super) min_width: i32,
        pub(super) min_height: i32,
        pub(super) width: i32,
        pub(super) id: i32,
        pub(super) ideal: i32,
    }

    /// A rebar control.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub(super) struct Rebar(Window);

    impl Rebar {
        /// A handle that names no window, for tests of the bookkeeping.
        #[cfg(test)]
        pub(super) fn unused() -> Self {
            Self(Window::fake(0x20))
        }

        pub(super) fn window(self) -> Window {
            self.0
        }

        pub(super) fn is_null(self) -> bool {
            self.0.is_null()
        }

        pub(super) fn ask(self, request: RebarAsk) -> i64 {
            Window::send(request.parts(), self.0)
        }

        /// The number that was given to the band at a position.
        pub(super) fn band_id(self, index: i32) -> (bool, u32) {
            let mut band = tagREBARBANDINFOW {
                cbSize: size_of::<tagREBARBANDINFOW>() as u32,
                fMask: 256,
                ..Default::default()
            };
            // SAFETY: a rebar fills in the masked number of the local
            // record, whose size is stated.
            let found =
                unsafe { SendMessageW(self.0 .0, 1024 + 28, index as u64, &raw mut band as i64) };
            (found != 0, band.wID)
        }

        /// The bounds of the band at a position.
        pub(super) fn band_rect(self, index: i32) -> (bool, tagRECT) {
            let mut rect = tagRECT::default();
            // SAFETY: a rebar writes one rectangle to the local.
            let found =
                unsafe { SendMessageW(self.0 .0, 1024 + 9, index as u64, &raw mut rect as i64) };
            (found != 0, rect)
        }

        /// Add a band after the others.
        pub(super) fn insert(self, band: Band) -> bool {
            let mut record = tagREBARBANDINFOW {
                cbSize: size_of::<tagREBARBANDINFOW>() as u32,
                fMask: 16 | 1 | 32 | 64 | 512 | 256 | 2,
                fStyle: 128 | 512 | u32::from(band.first),
                clrFore: band.ink,
                clrBack: band.back,
                hwndChild: band.child.0 .0,
                cxMinChild: band.min_width as u32,
                cyMinChild: band.min_height as u32,
                cx: band.width as u32,
                wID: band.id as u32,
                cxIdeal: band.ideal as u32,
                ..Default::default()
            };
            // SAFETY: a rebar copies the local record. The mask names only
            // numbers and the child window, so the null text and bitmap
            // fields are never read.
            unsafe { SendMessageW(self.0 .0, 1024 + 10, u64::MAX, &raw mut record as i64) != 0 }
        }
    }

    /// A request to a combo box that is made of numbers only.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum ComboAsk {
        /// Use a font, given by its handle, and redraw.
        Font(usize),
        EditRange,
        TextLimit(u64),
        SelectRange(u32),
        DeleteRow(u64),
        RowCount,
        CurrentRow,
        ClearRows,
        SelectRow(i32),
        ShowList(bool),
        RowHeight(i32),
        ListShown,
        ListWidth(i32),
    }

    impl ComboAsk {
        pub(super) fn parts(self) -> (u32, u64, i64) {
            match self {
                Self::Font(font) => (48, font as u64, 1),
                Self::EditRange => (320, 0, 0),
                Self::TextLimit(units) => (321, units, 0),
                Self::SelectRange(range) => (322, 0, i64::from(range)),
                Self::DeleteRow(row) => (324, row, 0),
                Self::RowCount => (326, 0, 0),
                Self::CurrentRow => (327, 0, 0),
                Self::ClearRows => (331, 0, 0),
                Self::SelectRow(row) => (334, row as u64, 0),
                Self::ShowList(shown) => (335, u64::from(shown), 0),
                Self::RowHeight(height) => (339, 0, i64::from(height)),
                Self::ListShown => (343, 0, 0),
                Self::ListWidth(width) => (352, width as u64, 0),
            }
        }
    }

    /// A combo box control.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    pub(super) struct Combo(Window);

    impl Combo {
        /// A handle that names no window, for tests of the bookkeeping.
        #[cfg(test)]
        pub(super) fn unused() -> Self {
            Self(Window::fake(0x30))
        }

        pub(super) fn window(self) -> Window {
            self.0
        }

        pub(super) fn is_null(self) -> bool {
            self.0.is_null()
        }

        pub(super) fn ask(self, request: ComboAsk) -> i64 {
            Window::send(request.parts(), self.0)
        }

        /// Add a row after the others. Negative if it was not added.
        pub(super) fn add_row(self, text: &[u16]) -> i64 {
            if !text.contains(&0) {
                return -1;
            }
            // SAFETY: the text ends inside the slice, and a combo box with
            // strings copies it before the send returns.
            unsafe { SendMessageW(self.0 .0, 323, 0, text.as_ptr() as i64) }
        }

        /// Add a row at a position. Negative if it was not added.
        pub(super) fn insert_row(self, index: usize, text: &[u16]) -> i64 {
            if !text.contains(&0) {
                return -1;
            }
            // SAFETY: the text ends inside the slice, and a combo box with
            // strings copies it before the send returns.
            unsafe { SendMessageW(self.0 .0, 330, index as u64, text.as_ptr() as i64) }
        }

        /// Show a hint while the field is empty.
        pub(super) fn cue(self, text: &'static [u16]) {
            if text.contains(&0) {
                // SAFETY: the static text is terminated, and a combo box
                // copies it.
                unsafe { SendMessageW(self.0 .0, 5888 + 3, 0, text.as_ptr() as i64) };
            }
        }

        /// The list that drops down from this combo box.
        pub(super) fn list(self) -> Option<List> {
            let mut info = tagCOMBOBOXINFO {
                cbSize: size_of::<tagCOMBOBOXINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: the local record states its size and is filled in
            // before the call returns.
            let found = unsafe { GetComboBoxInfo(self.0 .0, &raw mut info) } != 0;
            (found && !info.hwndList.is_null()).then_some(List(Window(info.hwndList)))
        }
    }

    /// The list of a combo box.
    #[derive(Clone, Copy)]
    pub(super) struct List(Window);

    impl List {
        pub(super) fn highlight(self, row: i32) {
            Window::send((390, row as u64, 0), self.0);
        }
    }

    /// The tabs of the editor's views.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) struct Tabs(Window);

    impl Tabs {
        /// The host creates the view tabs as a tab control and keeps the
        /// handle in the editor. Off the editor thread there are none.
        pub(super) fn host() -> Self {
            Self(if editor_available() {
                Window(app().tab.get())
            } else {
                Window::default()
            })
        }

        pub(super) fn is_null(self) -> bool {
            self.0.is_null()
        }

        pub(super) fn count(self) -> i64 {
            Window::send((4864 + 4, 0, 0), self.0)
        }

        pub(super) fn current(self) -> i64 {
            Window::send((4864 + 11, 0, 0), self.0)
        }

        /// The title of the tab at a position, cut to fit.
        pub(super) fn title(self, index: i64) -> [u16; 640] {
            let mut title = [0; 640];
            let mut item = tagTCITEMW {
                mask: 1,
                pszText: title.as_mut_ptr(),
                cchTextMax: title.len() as i32,
                ..Default::default()
            };
            // SAFETY: the local record and its bounded text buffer outlive
            // the send. Only the text is masked.
            unsafe { SendMessageW(self.0 .0, 4864 + 60, index as u64, &raw mut item as i64) };
            title
        }
    }
}
use native::{
    Band, Bar, BarAsk, Combo, ComboAsk, NativeButton, Posted, Rebar, RebarAsk, Tabs, Window,
};

/// Records that Windows lends for the length of one message.
///
/// A lent record is never turned into a Rust reference. Each field is read
/// by itself through a raw place, with no assumption about alignment, and
/// only the fields that the record's kind guarantees are read at all. What
/// kind a record is depends on who sent it, so the caller names the sender
/// before anything behind the common header is touched.
mod lent {
    use super::*;
    use std::{marker::PhantomData, ptr::NonNull};

    pub(super) const TBN_DROPDOWN: i32 = -710;
    pub(super) const TBN_HOTITEMCHANGE: i32 = -713;
    pub(super) const TBN_GETINFOTIPW: i32 = -719;
    pub(super) const RBN_HEIGHTCHANGE: i32 = -831;
    pub(super) const RBN_ENDDRAG: i32 = -836;
    pub(super) const RBN_CHEVRONPUSHED: i32 = -841;
    /// The pointer left the toolbar, so there is no new hot item.
    const HICF_LEAVING: u32 = 32;

    /// A decoded message, with the promise that a record address in it is
    /// the record that Windows lent with that message.
    #[derive(Clone, Copy)]
    pub(super) struct LentMessage<'m> {
        message: BarMessage,
        scope: &'m (),
    }

    impl<'m> LentMessage<'m> {
        /// # Safety
        /// The message was decoded from the parameters of a window message
        /// that is still being handled. A record that it lends stays valid
        /// for as long as the scope is borrowed.
        pub(super) unsafe fn new(scope: &'m (), message: BarMessage) -> Self {
            Self { message, scope }
        }

        pub(super) fn message(self) -> BarMessage {
            self.message
        }

        /// The request of a WM_DRAWITEM message.
        pub(super) fn draw(self) -> Option<DrawRequest<'m>> {
            let BarMessage::Draw(record) = self.message else {
                return None;
            };
            // SAFETY: promised when this value was made.
            unsafe { DrawRequest::borrow(self.scope, record) }
        }

        /// The header of a WM_NOTIFY message. A null record gives none.
        pub(super) fn notice(self) -> Option<Notice<'m>> {
            let BarMessage::Notify(record) = self.message else {
                return None;
            };
            // SAFETY: promised when this value was made.
            unsafe { Notice::borrow(self.scope, record) }
        }
    }

    /// The header that starts every record of a WM_NOTIFY message.
    #[derive(Clone, Copy)]
    pub(super) struct Notice<'m> {
        record: NonNull<tagNMHDR>,
        pub(super) from: Window,
        pub(super) code: i32,
        lent: PhantomData<&'m ()>,
    }

    /// What a toolbar reports to its parent.
    pub(super) enum BarNotice<'m> {
        /// A button with a menu was pressed.
        DropDown {
            item: i32,
        },
        /// The tooltip of a button is needed. There is no buffer if the
        /// request has no room for text.
        InfoTip {
            item: i32,
            buffer: Option<TipBuffer<'m>>,
        },
        /// The pointer moved to a button, or left the toolbar.
        HotItem {
            item: Option<i32>,
        },
        Other,
    }

    /// What a rebar reports to its parent.
    pub(super) enum RebarNotice {
        EndDrag,
        /// The arrow of a band that is too narrow was pressed.
        Chevron {
            band: u32,
            rect: tagRECT,
        },
        HeightChange,
        Other,
    }

    impl<'m> Notice<'m> {
        /// Copy the header of a notification. A null record is refused.
        ///
        /// # Safety
        /// A non-null record is the one that Windows lends with a
        /// WM_NOTIFY message which is still being handled. It stays
        /// readable for as long as the anchor is borrowed.
        pub(super) unsafe fn borrow(_message: &'m (), record: *mut tagNMHDR) -> Option<Self> {
            let record = NonNull::new(record)?;
            let header = record.as_ptr();
            // SAFETY: every notification starts with this header. Each
            // field is copied by itself, whatever the record's alignment.
            let (from, code) = unsafe {
                (
                    (&raw const (*header).hwndFrom).read_unaligned(),
                    (&raw const (*header).code).read_unaligned(),
                )
            };
            Some(Self {
                record,
                from: Window::from_raw(from),
                code: code as i32,
                lent: PhantomData,
            })
        }

        /// Decode the record of a toolbar. Only the fields that belong to
        /// the reported code are read.
        ///
        /// # Safety
        /// A toolbar control sent this notification, so the record has the
        /// layout that a toolbar documents for its code.
        pub(super) unsafe fn from_bar(self) -> BarNotice<'m> {
            match self.code {
                TBN_DROPDOWN => {
                    let record = self.record.cast::<tagNMTOOLBARW>().as_ptr();
                    // SAFETY: a toolbar lends an NMTOOLBAR with this code.
                    let item = unsafe { (&raw const (*record).iItem).read_unaligned() };
                    BarNotice::DropDown { item }
                }
                TBN_GETINFOTIPW => {
                    let record = self.record.cast::<tagNMTBGETINFOTIPW>().as_ptr();
                    // SAFETY: a toolbar lends an NMTBGETINFOTIP with this
                    // code. Its three fields are copied one at a time.
                    let (item, text, capacity) = unsafe {
                        (
                            (&raw const (*record).iItem).read_unaligned(),
                            (&raw const (*record).pszText).read_unaligned(),
                            (&raw const (*record).cchTextMax).read_unaligned(),
                        )
                    };
                    // SAFETY: the toolbar keeps that many units writable
                    // until its notification has been handled.
                    let buffer = unsafe { TipBuffer::lend(text, capacity) };
                    BarNotice::InfoTip { item, buffer }
                }
                TBN_HOTITEMCHANGE => {
                    let record = self.record.cast::<tagNMTBHOTITEM>().as_ptr();
                    // SAFETY: a toolbar lends an NMTBHOTITEM with this code.
                    let flags = unsafe { (&raw const (*record).dwFlags).read_unaligned() };
                    let item = (flags & HICF_LEAVING == 0).then(|| {
                        // SAFETY: as above. The new item only means
                        // something while the pointer stays in the toolbar.
                        unsafe { (&raw const (*record).idNew).read_unaligned() }
                    });
                    BarNotice::HotItem { item }
                }
                _ => BarNotice::Other,
            }
        }

        /// Decode the record of a rebar. A notification that carries only
        /// the header is never read past it.
        ///
        /// # Safety
        /// A rebar control sent this notification, so the record has the
        /// layout that a rebar documents for its code.
        pub(super) unsafe fn from_rebar(self) -> RebarNotice {
            match self.code {
                RBN_ENDDRAG => RebarNotice::EndDrag,
                RBN_HEIGHTCHANGE => RebarNotice::HeightChange,
                RBN_CHEVRONPUSHED => {
                    let record = self.record.cast::<tagNMREBARCHEVRON>().as_ptr();
                    // SAFETY: a rebar lends an NMREBARCHEVRON with this
                    // code. The band number and the bounds are copied.
                    let (band, rect) = unsafe {
                        (
                            (&raw const (*record).wID).read_unaligned(),
                            (&raw const (*record).rc).read_unaligned(),
                        )
                    };
                    RebarNotice::Chevron { band, rect }
                }
                _ => RebarNotice::Other,
            }
        }
    }

    /// The buffer that a tooltip request lends for its text. It always
    /// has room for a terminator.
    pub(super) struct TipBuffer<'m> {
        text: NonNull<u16>,
        capacity: usize,
        lent: PhantomData<&'m mut [u16]>,
    }

    impl TipBuffer<'_> {
        /// # Safety
        /// A non-null text address is writable for the stated number of
        /// units for as long as the buffer exists.
        unsafe fn lend(text: *mut u16, capacity: i32) -> Option<Self> {
            let capacity = usize::try_from(capacity).ok().filter(|&units| units > 0)?;
            Some(Self {
                text: NonNull::new(text)?,
                capacity,
                lent: PhantomData,
            })
        }

        pub(super) fn capacity(&self) -> usize {
            self.capacity
        }

        /// Write text and its terminator. Text that does not fit leaves an
        /// empty tooltip. The buffer can be filled only once.
        pub(super) fn store(self, text: &[u16]) -> bool {
            // SAFETY: the buffer is writable for its capacity, which is at
            // least one unit. It belongs to the control, so it cannot
            // overlap text that Rust has borrowed.
            unsafe { put_wide(self.text.as_ptr(), self.capacity, text) }
        }
    }

    /// The fields of a WM_DRAWITEM record that this module draws from.
    #[derive(Clone, Copy)]
    pub(super) struct DrawRequest<'m> {
        pub(super) kind: u32,
        pub(super) window: Window,
        pub(super) state: u32,
        pub(super) rect: tagRECT,
        /// The row to draw. Only a list or a combo box has rows.
        pub(super) row: Option<u32>,
        dc: *mut c_void,
        lent: PhantomData<&'m ()>,
    }

    impl<'m> DrawRequest<'m> {
        /// Copy the fields of a drawing request. A null record is refused.
        ///
        /// # Safety
        /// A non-null record is the one that Windows lends with a
        /// WM_DRAWITEM message which is still being handled. The record
        /// and its device context stay valid for as long as the anchor is
        /// borrowed.
        pub(super) unsafe fn borrow(
            _message: &'m (),
            record: *const tagDRAWITEMSTRUCT,
        ) -> Option<Self> {
            if record.is_null() {
                return None;
            }
            // SAFETY: the record is readable. Each field is copied by
            // itself, whatever the record's alignment.
            let (kind, window, state, rect, dc) = unsafe {
                (
                    (&raw const (*record).CtlType).read_unaligned(),
                    (&raw const (*record).hwndItem).read_unaligned(),
                    (&raw const (*record).itemState).read_unaligned(),
                    (&raw const (*record).rcItem).read_unaligned(),
                    (&raw const (*record).hDC).read_unaligned(),
                )
            };
            let row = matches!(kind, 2 | 3).then(|| {
                // SAFETY: as above. The item number is a row only for a
                // list or a combo box.
                unsafe { (&raw const (*record).itemID).read_unaligned() }
            });
            Some(Self {
                kind,
                window: Window::from_raw(window),
                state,
                rect,
                row,
                dc,
                lent: PhantomData,
            })
        }

        /// Draw on the lent device context. Its state is saved first and
        /// restored before this returns.
        pub(super) fn with_canvas<R>(&self, draw: impl FnOnce(&mut SavedDc) -> R) -> Option<R> {
            // SAFETY: Windows keeps the device context alive on this
            // thread until the message that lent it has been handled. The
            // saved state cannot leave the closure.
            let mut canvas = unsafe { SavedDc::save(self.dc) }?;
            Some(draw(&mut canvas))
        }
    }
}
use lent::{BarNotice, DrawRequest, LentMessage, Notice, RebarNotice};

/// The catalog and the preferences of the editor, lent for one read.
#[derive(Clone, Copy)]
struct Tables<'a> {
    library: PlanRef<'a>,
    prefs: PlanRef<'a>,
}

impl<'a> Tables<'a> {
    fn keys(self) -> ShortcutMap<'a> {
        ShortcutMap::new(self.library, self.prefs, shortcut_context())
    }
}

/// Read the editor's catalog and preferences. There is nothing to read off
/// the editor thread.
///
/// # Safety
/// The closure may only read and copy. It must not send or post a message,
/// open a menu or a dialog, run a command or edit either tree. Any of those
/// can replace what is lent while the closure still holds it.
unsafe fn read_tables<R>(read: impl for<'a> FnOnce(Tables<'a>) -> R) -> Option<R> {
    if !editor_available() {
        return None;
    }
    // SAFETY: the editor thread owns both trees. They stay as they are
    // until this thread edits them or handles a message, and the caller's
    // closure does neither. No borrow can leave the closure.
    let tables = unsafe {
        Tables {
            library: PlanRef::from_raw(scene_library().data),
            prefs: PlanRef::from_raw(app().prefs.get()),
        }
    };
    Some(read(tables))
}

/// Edit the editor's preferences beside a read of its catalog. Nothing is
/// edited off the editor thread.
///
/// # Safety
/// The closure may only edit the preferences it is given. It must not send
/// or post a message, open a menu or a dialog or run a command, and no
/// other view of the preferences may exist while it runs.
unsafe fn edit_prefs<R>(edit: impl for<'a> FnOnce(PlanEdit<'a>, PlanRef<'a>) -> R) -> Option<R> {
    if !editor_available() {
        return None;
    }
    // SAFETY: the editor thread owns both trees, and the caller holds no
    // other view of the preferences. The catalog is a separate tree. No
    // borrow can leave the closure.
    let (prefs, library) = unsafe {
        (
            PlanEdit::from_raw(app().prefs.get()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    Some(edit(prefs, library))
}

/// The number that changes whenever the toolbars have to be built again.
fn stamp_of(tables: Tables<'_>) -> u64 {
    settings_stamp(
        tables.prefs,
        &arrangement_key(tables.prefs),
        ui_colors().dark,
        ui_dpi(),
    )
}

/// The command that a toolbar key runs. Zero for none.
fn command_of(key: &CStr) -> i32 {
    // SAFETY: the closure looks up one number.
    unsafe { read_tables(|tables| toolbar_command(tables.library, key)) }.unwrap_or(0)
}

/// The position of an action's icon in the sheet of icons.
fn icon_of(key: &CStr) -> i32 {
    // SAFETY: the closure looks up one number.
    unsafe { read_tables(|tables| icon_number(tables.library, key)) }.unwrap_or(-2)
}

fn show_toolbars() -> bool {
    // SAFETY: the closure copies one flag.
    unsafe { read_tables(|tables| tables.prefs.option(c"showToolbars", true)) }.unwrap_or(false)
}

/// The editor's main window. Off the editor thread there is none.
fn main_window() -> Window {
    if editor_available() {
        Window::from_raw(app().main.get())
    } else {
        Window::default()
    }
}

/// The window that shows the active drawing.
fn drawing_window() -> Window {
    if !editor_available() {
        return Window::default();
    }
    Window::from_raw(if app().view.get() == PLAN_VIEW {
        app().canvas.get()
    } else {
        app().gl.get()
    })
}

/// Queue a message for the editor's main window. Nothing is queued off the
/// editor thread, where a missing window would mean the calling thread.
fn post_main(message: Posted) {
    if editor_available() {
        Window::from_raw(app().main.get()).post(message);
    }
}

/// Show terminated text in the status bar, if there is one.
fn show_status(text: &[u16]) {
    if !editor_available() {
        return;
    }
    let status = Window::from_raw(app().status.get());
    if !status.is_null() {
        status.set_text(text);
    }
}

/// Put the usual text back in the status bar.
fn reset_status() {
    if editor_available() {
        // SAFETY: the host's function takes no parameters and runs on the
        // editor thread. No borrow of this module is held across it.
        unsafe { status() };
    }
}

/// Show a menu and wait for a choice. Zero means that nothing was chosen.
/// The menu runs its own message loop, so every toolbar, button and list
/// must be checked again before the reply is used.
fn popup(menu: ToolMenu, owner: Window, at: tagPOINT, placement: MenuPlacement) -> i32 {
    if !editor_available() {
        return 0;
    }
    // SAFETY: this is the editor thread, and Windows shows nothing for an
    // owner that is not a live window of it. The menu is owned here.
    unsafe { menu.choose_at(owner.raw(), at, placement) }
}

/// Which of this module's windows a message arrived at. The frame and the
/// rebar share one tag. Each toolbar carries the generation that made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subclass {
    Frame,
    Bar { generation: u64 },
    Unknown,
}

impl Subclass {
    fn decode(id: u64, data: u64) -> Self {
        match id {
            1 => Self::Frame,
            2 => Self::Bar { generation: data },
            _ => Self::Unknown,
        }
    }

    fn parts(self) -> Option<(u64, u64)> {
        match self {
            Self::Frame => Some((1, 0)),
            Self::Bar { generation } => Some((2, generation)),
            Self::Unknown => None,
        }
    }

    /// Route a window's messages through this module.
    fn attach(self, window: Window) -> bool {
        let Some((id, data)) = self.parts() else {
            return false;
        };
        if !editor_available() {
            return false;
        }
        // SAFETY: the procedure forwards whatever it does not handle, and
        // the tag is a pair of numbers. The call fails for a handle that
        // is not a window of this thread.
        unsafe { SetWindowSubclass(window.raw(), toolbar_proc, id, data) != 0 }
    }

    /// The generation that tagged a toolbar. A destroyed window or a
    /// reused handle has no tag.
    fn bar_generation(window: Window) -> Option<u64> {
        let mut data = 0;
        // SAFETY: the lookup names this module's own procedure and writes
        // one number to a local.
        let found = unsafe { GetWindowSubclass(window.raw(), toolbar_proc, 2, &raw mut data) };
        (found != 0).then_some(data)
    }
}

/// A message to one of this module's windows, decoded once before anything
/// acts on it. A record address is carried as it came, and it is followed
/// only by the code that borrows the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarMessage {
    /// A control asks its parent to draw one item. Never null.
    Draw(*const tagDRAWITEMSTRUCT),
    /// A request for the context menu. Both are -1 for the keyboard.
    Context {
        x: i32,
        y: i32,
    },
    /// A control reports a command or a change.
    Command {
        id: i32,
        notice: i32,
        source: Window,
    },
    /// A common control reports something. The record may be null.
    Notify(*mut tagNMHDR),
    /// The left button went down. The second press of a double click
    /// arrives as its own message.
    Press {
        x: i32,
        y: i32,
        double: bool,
    },
    CancelMode,
    Timer(u64),
    Release,
    CaptureChanged,
    MouseLeave,
    Other,
}

impl BarMessage {
    fn decode(message: u32, wp: u64, lp: i64) -> Self {
        let at = tagPOINT::from_message(lp);
        match message {
            43 if lp != 0 => Self::Draw(std::ptr::with_exposed_provenance(lp as usize)),
            123 => Self::Context { x: at.x, y: at.y },
            273 => Self::Command {
                id: i32::from(wp as u16),
                notice: i32::from((wp >> 16) as u16),
                source: Window::from_raw(std::ptr::with_exposed_provenance_mut(lp as usize)),
            },
            78 => Self::Notify(std::ptr::with_exposed_provenance_mut(lp as usize)),
            513 | 515 => Self::Press {
                x: at.x,
                y: at.y,
                double: message == 515,
            },
            31 => Self::CancelMode,
            275 => Self::Timer(wp),
            514 => Self::Release,
            533 => Self::CaptureChanged,
            675 => Self::MouseLeave,
            _ => Self::Other,
        }
    }

    /// The messages that end a press which was waiting to open a menu.
    fn ends_hold(self) -> bool {
        matches!(
            self,
            Self::Release | Self::CaptureChanged | Self::MouseLeave | Self::CancelMode
        )
    }
}

/// What a combo box in a toolbar reports with WM_COMMAND.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldNotice {
    /// Another row was selected.
    Changed,
    Focused,
    Unfocused,
    /// The text was edited.
    Edited,
    /// The list closed.
    Closed,
    /// A row was chosen from the list.
    Accepted,
    Other,
}

impl FieldNotice {
    fn decode(code: i32) -> Self {
        match code {
            1 => Self::Changed,
            3 => Self::Focused,
            4 => Self::Unfocused,
            5 => Self::Edited,
            8 => Self::Closed,
            9 => Self::Accepted,
            _ => Self::Other,
        }
    }
}

/// A key that the tool search handles itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchKey {
    Step { down: bool },
    Accept,
    Cancel,
    SelectAll,
}

/// What a key press inside the toolbars does once the view shortcuts have
/// declined it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyRoute {
    Search(SearchKey),
    /// Tab returns the focus to the drawing.
    LeaveToView,
    /// The focused control gets the key.
    Dispatch,
}

fn key_route(key: u64, ctrl: bool, in_search: bool) -> KeyRoute {
    let search = match key {
        38 => Some(SearchKey::Step { down: false }),
        40 => Some(SearchKey::Step { down: true }),
        13 => Some(SearchKey::Accept),
        27 => Some(SearchKey::Cancel),
        65 if ctrl => Some(SearchKey::SelectAll),
        _ => None,
    };
    match search.filter(|_| in_search) {
        Some(key) => KeyRoute::Search(key),
        None if key == 9 => KeyRoute::LeaveToView,
        None => KeyRoute::Dispatch,
    }
}

/// A choice from the menu that configures the toolbars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarSetting {
    Reset,
    Palette,
    DropDown,
    Config(i32),
    Size(usize),
    Toggle(usize),
}

/// Decode a command of the toolbar menu. The catalog decides how many
/// configurations there are.
fn bar_setting(cmd: i32, configs: i32) -> Option<BarSetting> {
    if cmd == BAR_RESET {
        Some(BarSetting::Reset)
    } else if cmd == BAR_PALETTE {
        Some(BarSetting::Palette)
    } else if cmd == BAR_DROPDOWN {
        Some(BarSetting::DropDown)
    } else if cmd >= BAR_CONFIG && cmd < BAR_CONFIG + configs {
        Some(BarSetting::Config(cmd - BAR_CONFIG))
    } else if cmd >= BAR_SIZE && cmd < BAR_SIZE + SIZES.len() as i32 {
        Some(BarSetting::Size((cmd - BAR_SIZE) as usize))
    } else if cmd >= BAR_TOGGLE && cmd < BAR_TOGGLE + 48 {
        Some(BarSetting::Toggle((cmd - BAR_TOGGLE) as usize))
    } else {
        None
    }
}

fn search_label(action: PlanRef<'_>) -> &std::ffi::CStr {
    for key in [c"search", c"toolbar"] {
        let name = action.text(key);
        if !name.is_empty() {
            return name;
        }
    }
    action.text(c"label")
}

fn search_space(c: u16) -> bool {
    iswctype(c, 8) != 0
        || matches!(
            c,
            160 | 5760 | 8192..=8202 | 8232 | 8233 | 8239 | 8287 | 12288 | 65279
        )
}

fn search_text<const N: usize>(source: &std::ffi::CStr, buf: &mut [u16; N]) -> usize {
    write_wide(buf, source);
    buf.iter().position(|&c| c == 0).unwrap_or(N)
}

fn compare_units(a: &[u16], b: &[u16]) -> std::cmp::Ordering {
    let n = a.len().min(b.len());
    if n == 0 {
        return a.len().cmp(&b.len());
    }
    // SAFETY: both slices contain at least n code units. The bounded
    // comparison reads at most n and does not modify either string.
    let order = unsafe { _wcsnicmp(a.as_ptr().cast_mut(), b.as_ptr().cast_mut(), n) };
    order.cmp(&0).then_with(|| a.len().cmp(&b.len()))
}

fn substring(line: &[u16], word: &[u16]) -> bool {
    if word.is_empty() || line.len() < word.len() {
        return false;
    }
    // SAFETY: both arguments are nonempty and passed with explicit lengths.
    unsafe {
        FindStringOrdinal(
            4194304,
            line.as_ptr().cast_mut(),
            line.len() as i32,
            word.as_ptr().cast_mut(),
            word.len() as i32,
            1,
        ) >= 0
    }
}

fn starts(line: &[u16], word: &[u16]) -> bool {
    line.get(..word.len())
        .is_some_and(|s| compare_units(s, word).is_eq())
}

fn word_prefix(line: &[u16], word: &[u16]) -> bool {
    line.split(|&c| !matches!(c,48..=57|65..=90|97..=122|176))
        .any(|part| starts(part, word))
}

struct ToolQuery<'a> {
    line: &'a [u16],
    words: Vec<&'a [u16]>,
}

impl<'a> ToolQuery<'a> {
    fn parse(line: &'a [u16]) -> Option<Self> {
        let first = line.iter().position(|&c| !search_space(c))?;
        let last = line.iter().rposition(|&c| !search_space(c))?;
        let line = &line[first..=last];
        if line.len() >= 256 {
            return None;
        }
        let words = line
            .split(|&c| search_space(c))
            .filter(|w| !w.is_empty())
            .collect();
        Some(Self { line, words })
    }

    fn rank(&self, a: PlanRef<'_>, name: &[u16]) -> i32 {
        let mut score = if compare_units(name, self.line).is_eq() {
            100
        } else if starts(name, self.line) {
            80
        } else if self.words.iter().all(|w| word_prefix(name, w)) {
            60
        } else if substring(name, self.line) {
            40
        } else {
            let mut path = [0; 512];
            let mut hint = [0; 1536];
            let mut aliases = [0; 512];
            let mut label = [0; 512];
            let plen = search_text(a.text(c"path"), &mut path);
            let hlen = search_text(a.text(c"hint"), &mut hint);
            let alen = search_text(a.text(c"aliases"), &mut aliases);
            let llen = search_text(a.text(c"label"), &mut label);
            if !self.words.iter().all(|w| {
                substring(name, w) || substring(&path[..plen], w) || substring(&hint[..hlen], w)
                    || substring(&aliases[..alen], w) || substring(&label[..llen], w)
            }) {
                return 0;
            }
            if self.words.iter().all(|w| word_prefix(&aliases[..alen], w)) {
                35
            } else {
                20
            }
        };
        if a.is(c"category", c"tool") {
            score += 2;
        }
        if a.flag(c"family")
            && a.text(c"path")
                .to_bytes()
                .windows(3)
                .any(|w| w == "›".as_bytes())
        {
            score += 1;
        }
        score
    }
}

struct ToolMatch<'a> {
    sequence: i32,
    score: i32,
    name: Vec<u16>,
    label: &'a std::ffi::CStr,
}

fn matching_actions(
    query: ToolQuery<'_>,
    actions: PlanRef<'_>,
    limit: usize,
    enabled: impl Fn(&std::ffi::CStr) -> bool,
) -> Vec<i32> {
    let mut ranked = Vec::new();
    let mut name = [0; 512];
    for (i, a) in actions.children().enumerate() {
        let label = a.text(c"search");
        if label.is_empty() {
            continue;
        }
        let n = search_text(label, &mut name);
        let score = query.rank(a, &name[..n]);
        if score > 0 && enabled(a.id()) {
            ranked.push(ToolMatch {
                sequence: i as i32,
                score,
                name: name[..n].to_vec(),
                label,
            });
        }
    }
    ranked.sort_unstable_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.len().cmp(&b.name.len()))
            .then_with(|| compare_units(&a.name, &b.name))
            .then_with(|| a.sequence.cmp(&b.sequence))
    });
    let mut chosen: Vec<ToolMatch<'_>> = Vec::new();
    for item in ranked {
        if chosen.len() == limit {
            break;
        }
        if !chosen
            .iter()
            .any(|prior| compare_names(prior.label, item.label).is_eq())
        {
            chosen.push(item);
        }
    }
    chosen.into_iter().map(|m| m.sequence).collect()
}

pub(crate) fn matching_tools(query: &[u16], library: PlanRef<'_>, limit: usize) -> Vec<i32> {
    let Some(search) = ToolQuery::parse(query) else {
        return Vec::new();
    };
    matching_actions(search, library.field(c"actions"), limit, |id| {
        command_for(library, id.to_bytes()) != 0
    })
}

/// The addresses of the catalog rows that best match a query.
fn matched_rows(tables: Tables<'_>, query: &[u16], limit: usize) -> Vec<*mut Json> {
    let actions = tables.library.field(c"actions");
    matching_tools(query, tables.library, limit)
        .into_iter()
        .map(|index| actions.at(index).as_ptr().cast_mut())
        .collect()
}

/// # Safety
/// Provide a terminated query and space for limit action pointers on the
/// editor thread. Returned entries are read-only and belong to the catalog.
#[no_mangle]
pub unsafe extern "C" fn tool_matches(query: *mut u16, out: *mut *mut Json, limit: i32) -> i32 {
    if query.is_null() || out.is_null() || limit <= 0 || !editor_available() {
        return 0;
    }
    // SAFETY: the caller's query is terminated and stays as it is for this
    // call.
    let query = unsafe { wide_units(query) };
    // SAFETY: the closure ranks the catalog's actions and copies the
    // addresses of the best rows. It sends nothing.
    let rows = unsafe { read_tables(|tables| matched_rows(tables, query, limit as usize)) }
        .unwrap_or_default();
    for (i, &row) in rows.iter().enumerate() {
        // SAFETY: there are at most limit rows, and the caller's array has
        // room for that many. It may be uninitialized, so it is only
        // written. No address is kept in the toolbar's own state.
        unsafe { out.add(i).write_unaligned(row) };
    }
    rows.len() as i32
}

// Layout names are stored in preferences as the first 63 bytes of a
// native key. Do not reinterpret them as Unicode or split on user data.
fn layout_key(config: &CStr, separator: u8, view: &CStr) -> CString {
    let bytes = config
        .to_bytes()
        .iter()
        .copied()
        .chain([separator])
        .chain(view.to_bytes().iter().copied())
        .take(63)
        .collect::<Vec<_>>();
    CString::new(bytes).unwrap_or_default()
}

fn arrangement_key(prefs: PlanRef<'_>) -> CString {
    layout_key(config_id(prefs), b'|', view_id())
}

fn hidden_bar(hidden: PlanRef<'_>, name: &CStr) -> bool {
    hidden.children().any(|v| v.as_text() == name)
}

struct ToolbarLayout<'a> {
    base: PlanRef<'a>,
    key: CString,
}

impl<'a> ToolbarLayout<'a> {
    fn new(library: PlanRef<'a>, config: &CStr, view: &CStr) -> Self {
        let layouts = library.field(c"toolbars").field(c"layouts");
        Self {
            base: layouts.field(&layout_key(config, b'-', view)),
            key: layout_key(config, b'|', view),
        }
    }

    fn current(library: PlanRef<'a>, prefs: PlanRef<'_>) -> Self {
        Self::new(library, config_id(prefs), view_id())
    }

    fn sections(&self) -> impl Iterator<Item = PlanRef<'a>> {
        self.base.children().flat_map(PlanRef::children)
    }

    fn order(&self, prefs: PlanRef<'_>) -> Vec<Vec<PlanRef<'a>>> {
        let mut catalog = std::collections::HashMap::new();
        for entry in self.sections().filter(|s| !s.id().is_empty()) {
            catalog.entry(entry.id()).or_insert(entry);
        }
        let saved = prefs.field(c"toolbarArrangement").field(&self.key);
        let mut rows: Vec<Vec<PlanRef<'a>>> = Vec::new();
        // A saved section wins once. New or missing sections retain their
        // catalog row, with right-aligned controls last on each row.
        let mut append = |i: usize, key: &CStr| {
            if let Some(entry) = catalog.remove(key) {
                if i >= rows.len() {
                    rows.resize_with(i + 1, Vec::new)
                }
                rows[i].push(entry);
            }
        };
        if saved.kind() == ARRAY && saved.count() <= 48 {
            for (i, row) in saved
                .children()
                .enumerate()
                .filter(|(_, r)| r.kind() == ARRAY)
            {
                for key in row.children() {
                    append(i, key.as_text())
                }
            }
        }
        for (i, row) in self.base.children().enumerate() {
            for entry in row.children() {
                append(i, entry.id())
            }
        }
        rows.retain(|row| !row.is_empty());
        for row in &mut rows {
            row.sort_by_key(|section| section.flag(c"right"));
        }
        rows
    }

    fn saved_positions(&self, prefs: PlanRef<'_>, mut visible: Vec<Vec<CString>>) -> json::Owned {
        let hidden = prefs.field(c"toolbarsHidden");
        for (i, row) in self.order(prefs).iter().enumerate() {
            for (j, section) in row.iter().enumerate() {
                if !hidden_bar(hidden, section.id()) {
                    continue;
                }
                if visible.len() <= i {
                    visible.resize_with(i + 1, Vec::new)
                }
                let at = j.min(visible[i].len());
                visible[i].insert(at, section.id().to_owned());
            }
        }
        ordered_names(visible.iter().map(|row| row.iter().map(CString::as_c_str)))
    }
}

fn ordered_names<'a>(
    rows: impl IntoIterator<Item = impl IntoIterator<Item = &'a CStr>>,
) -> json::Owned {
    let mut result = json::Owned::empty_array();
    for row in rows {
        let mut line = json::Owned::empty_array();
        for name in row {
            line.edit().append_owned(json::Owned::text(name));
        }
        result.edit().append_owned(line);
    }
    result
}

/// # Safety
/// Supply terminated keys and a readable preferences tree on the editor
/// thread. The caller owns the returned list, including all of its strings.
#[no_mangle]
pub unsafe extern "C" fn toolbar_order(
    config: *mut i8,
    view: *mut i8,
    prefs: *mut Json,
) -> *mut Json {
    if config.is_null() || view.is_null() || !editor_available() {
        return json::Owned::empty_array().into_raw();
    }
    // SAFETY: the caller's two keys are terminated and stay as they are
    // for this call.
    let (config, view) = unsafe { (CStr::from_ptr(config), CStr::from_ptr(view)) };
    // SAFETY: the editor thread owns the catalog, and the caller keeps its
    // preferences readable, or passes null. Nothing below sends a message,
    // and both borrows end before this returns.
    let (library, prefs) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(prefs),
        )
    };
    let layout = ToolbarLayout::new(library, config, view);
    let rows = layout.order(prefs);
    ordered_names(rows.iter().map(|row| row.iter().map(|item| item.id()))).into_raw()
}

#[derive(Clone)]
struct ToolButton {
    bar: Bar,
    field: Combo,
    code: i32,
    cmd: i32,
    index: i32,
    generation: u64,
    family: Option<Rc<json::Owned>>,
    key: Option<Rc<CStr>>,
    control: Option<Rc<CStr>>,
    label: [u16; 512],
    // The text handed to TB_ADDBUTTONSW stays at its original address even
    // when the current command and its tooltip change.
    native_label: Option<Rc<[u16; 512]>>,
}

impl Default for ToolButton {
    fn default() -> Self {
        Self {
            bar: Bar::default(),
            field: Combo::default(),
            code: 0,
            cmd: 0,
            index: 0,
            generation: 0,
            family: None,
            key: None,
            control: None,
            label: [0; 512],
            native_label: None,
        }
    }
}

impl ToolButton {
    fn current(&self, bars: &Toolbars) -> bool {
        if self.generation != bars.generation.get() {
            return false;
        }
        bars.index(self.code).is_some_and(|i| {
            let now = bars.buttons[i].borrow();
            now.bar == self.bar && now.field == self.field && now.generation == self.generation
        })
    }

    fn family_view(&self) -> PlanRef<'_> {
        self.family.as_ref().map_or(PlanRef::empty(), |f| f.view())
    }
}

#[derive(Clone, Default)]
struct ToolGroup {
    h: Bar,
    key: CString,
    first: i32,
    count: i32,
}

impl Toolbars {
    fn index(&self, code: i32) -> Option<usize> {
        let i = usize::try_from(code.checked_sub(8700)?).ok()?;
        (i < self.buttons.len() && i < self.n.get().max(0) as usize).then_some(i)
    }

    fn button(&self, code: i32) -> Option<ToolButton> {
        let i = self.index(code)?;
        let button = self.buttons[i].borrow();
        (button.code == code && button.generation == self.generation.get()).then(|| button.clone())
    }

    fn group(&self, index: usize) -> Option<ToolGroup> {
        if index >= self.ng.get().max(0) as usize {
            return None;
        }
        Some(self.groups.get(index)?.borrow().clone())
    }

    fn members(&self, group: &ToolGroup) -> &[RefCell<ToolButton>] {
        let start = group.first as usize;
        let end = group.first.saturating_add(group.count) as usize;
        if end > self.n.get().max(0) as usize {
            return &[];
        }
        self.buttons.get(start..end).unwrap_or_default()
    }

    /// Whether a window is a toolbar that holds a button of the current
    /// generation. Only such a toolbar can send this module a record that
    /// is read past its header.
    fn owns_bar(&self, window: Window) -> bool {
        let generation = self.generation.get();
        !window.is_null()
            && self
                .buttons
                .iter()
                .take(self.n.get().max(0) as usize)
                .any(|slot| {
                    let button = slot.borrow();
                    button.generation == generation && button.bar.window() == window
                })
    }

    /// The control that a toolbar item names, such as the floor list.
    fn control(&self, name: &CStr) -> Window {
        self.buttons
            .iter()
            .take(self.n.get().max(0) as usize)
            .find_map(|slot| {
                let button = slot.borrow();
                (!button.field.is_null() && button.control.as_deref() == Some(name))
                    .then_some(button.field.window())
            })
            .unwrap_or_default()
    }
}

struct Toolbars {
    generation: Cell<u64>,
    changing: Cell<bool>,
    cancel_init: Cell<bool>,
    selectors: RefCell<std::collections::HashMap<usize, SelectorRows>>,
    groups: Box<[RefCell<ToolGroup>]>,
    buttons: Box<[RefCell<ToolButton>]>,
    n: Cell<i32>,
    ng: Cell<i32>,
    width: Cell<i32>,
    height: Cell<i32>,
    px: Cell<i32>,
    holding: Cell<i32>,
    parent: Cell<Window>,
    rebar: Cell<Rebar>,
    search: Cell<Combo>,
    results: RefCell<Rc<[ToolResult]>>,
    highlight: Cell<i32>,
    stamp: Cell<u64>,
    busy: Cell<bool>,
    editing: Cell<bool>,
    pressed: Cell<bool>,
    dark: Cell<bool>,
    dropdown: Cell<bool>,
    icons: RefCell<Option<Rc<ControlImages>>>,
    query: Cell<[u16; 256]>,
}
impl Default for Toolbars {
    fn default() -> Self {
        Self {
            generation: Cell::new(0),
            changing: Cell::default(),
            cancel_init: Cell::default(),
            selectors: RefCell::default(),
            groups: vec![RefCell::default(); 48].into_boxed_slice(),
            buttons: vec![RefCell::default(); 160].into_boxed_slice(),
            n: Cell::new(Default::default()),
            ng: Cell::new(Default::default()),
            width: Cell::new(Default::default()),
            height: Cell::new(Default::default()),
            px: Cell::new(Default::default()),
            holding: Cell::new(Default::default()),
            parent: Cell::new(Default::default()),
            rebar: Cell::new(Default::default()),
            search: Cell::new(Default::default()),
            results: RefCell::default(),
            highlight: Cell::new(Default::default()),
            stamp: Cell::new(Default::default()),
            busy: Cell::new(Default::default()),
            editing: Cell::new(Default::default()),
            pressed: Cell::new(Default::default()),
            dark: Cell::new(Default::default()),
            dropdown: Cell::new(Default::default()),
            icons: RefCell::default(),
            query: Cell::new([Default::default(); 256]),
        }
    }
}
impl Toolbars {
    fn invalidate_selectors(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.selectors.borrow_mut().clear();
    }

    fn reset(&self) {
        self.invalidate_selectors();
        for slot in &self.groups {
            slot.take();
        }
        for slot in &self.buttons {
            slot.take();
        }
        self.n.set(Default::default());
        self.ng.set(Default::default());
        self.width.set(Default::default());
        self.height.set(Default::default());
        self.px.set(Default::default());
        self.holding.set(Default::default());
        self.parent.set(Default::default());
        self.rebar.set(Default::default());
        self.search.set(Default::default());
        self.results.replace(Rc::default());
        self.highlight.set(Default::default());
        self.stamp.set(Default::default());
        self.busy.set(Default::default());
        self.editing.set(Default::default());
        self.pressed.set(Default::default());
        self.dark.set(Default::default());
        self.dropdown.set(Default::default());
        self.icons.take();
        self.query.set([Default::default(); 256]);
    }
}
thread_local! {
    static BARS: Rc<Toolbars> = Rc::default();
}

fn config_id(prefs: PlanRef<'_>) -> &CStr {
    match prefs.text(c"toolbarConfig").to_bytes() {
        b"terrain" => c"terrain",
        b"extended" => c"extended",
        _ => c"default",
    }
}

fn view_id() -> &'static CStr {
    let active = workspace_active();
    if !active.is_null() {
        if active == workspace_find(SHEETS) {
            c"layout"
        } else {
            c"materials-list"
        }
    } else if app().view.get() == PLAN_VIEW {
        c"plan"
    } else {
        c"3d"
    }
}

fn button_size(prefs: PlanRef<'_>) -> i32 {
    prefs
        .number(c"toolbarButtonSize", 20.)
        .round()
        .clamp(16., 40.) as i32
}

fn settings_stamp(prefs: PlanRef<'_>, key: &CStr, dark: bool, dpi: i32) -> u64 {
    let mut stamp = prefs.field(c"toolbarsHidden").stamp(0);
    stamp = prefs.field(c"toolbarArrangement").field(key).stamp(stamp);
    stamp = prefs.field(c"toolbarButtons").field(key).stamp(stamp);
    stamp = prefs.field(c"toolbarMode").stamp(stamp);
    stamp = prefs.field(c"toolbarButtonSize").stamp(stamp);
    for &b in key.to_bytes() {
        stamp = stamp.wrapping_mul(31).wrapping_add(b as u64);
    }
    stamp
        .wrapping_mul(2)
        .wrapping_add(u64::from(dark))
        .wrapping_mul(1024)
        .wrapping_add(dpi as u64)
}

/// A number that changes whenever the toolbars have to be built again.
fn toolbar_stamp() -> u64 {
    // SAFETY: the reader hashes a few preference values.
    unsafe { read_tables(stamp_of) }.unwrap_or(0)
}

pub(crate) fn icon_number(library: PlanRef<'_>, key: &CStr) -> i32 {
    library.field(c"icons").number(key, -2.) as i32
}

struct IconSet {
    pixels: Vec<u32>,
    px: i32,
    count: i32,
    dark: bool,
}

impl IconSet {
    fn tiles(&self) -> std::slice::ChunksExact<'_, u32> {
        self.pixels.chunks_exact((self.px * self.px) as usize)
    }

    fn matches(&self, px: i32, count: i32, dark: bool) -> bool {
        self.px == px && self.count == count && self.dark == dark
    }
}

const ICON_CACHE_PIXELS: usize = 24 * 1024 * 1024 / size_of::<u32>();

#[derive(Default)]
struct IconCache(Vec<Rc<IconSet>>);

impl IconCache {
    fn lookup(&mut self, px: i32, count: i32, dark: bool) -> Option<Rc<IconSet>> {
        let index = self.0.iter().position(|set| set.matches(px, count, dark))?;
        self.0[..=index].rotate_right(1);
        Some(Rc::clone(&self.0[0]))
    }

    fn insert(&mut self, set: Rc<IconSet>) {
        // Rendering can pump messages. Discard any duplicate completed by a
        // nested request. A caller using an evicted sheet still owns its Rc.
        self.0
            .retain(|entry| !entry.matches(set.px, set.count, set.dark));
        let mut available = ICON_CACHE_PIXELS - set.pixels.len();
        self.0.truncate(3);
        let keep = self
            .0
            .iter()
            .take_while(|entry| {
                let Some(left) = available.checked_sub(entry.pixels.len()) else {
                    return false;
                };
                available = left;
                true
            })
            .count();
        self.0.truncate(keep);
        self.0.insert(0, set);
    }
}

thread_local! {
    static ICONS:std::cell::RefCell<IconCache>=std::cell::RefCell::default();
}

/// The sheet of icons at one size. Rendering it can process messages, so
/// a caller must check its own controls again afterwards.
fn icon_data(px: i32, dark: bool) -> Option<Rc<IconSet>> {
    // SAFETY: the closure copies one number.
    let count = unsafe { read_tables(|tables| tables.library.num(c"iconCount")) }? as i32;
    if icon_pixel_count(count, px)? > ICON_CACHE_PIXELS {
        return None;
    }
    if let Some(set) = ICONS.with_borrow_mut(|cache| cache.lookup(px, count, dark)) {
        return Some(set);
    }
    // SAFETY: the read above succeeded, so this is the editor thread,
    // whose module instance holds the icon resources. No borrow of the
    // cache or of the catalog is held while the sheet is rendered.
    let pixels = unsafe { render_icon_sheet(count, px, dark) }?;
    let set = Rc::new(IconSet {
        pixels,
        px,
        count,
        dark,
    });
    ICONS.with_borrow_mut(|cache| cache.insert(Rc::clone(&set)));
    Some(set)
}

/// One icon as a private bitmap.
fn icon_surface(index: i32, px: i32, dark: bool) -> Option<MemorySurface> {
    let index = usize::try_from(index).ok()?;
    let set = icon_data(px, dark)?;
    let tile = set.tiles().nth(index)?;
    let mut surface = MemorySurface::dib(px, -px)?;
    // SAFETY: this new surface has not been exposed to any drawing code,
    // and its device context is not used while the pixels are borrowed.
    unsafe { surface.pixels_mut() }?.copy_from_slice(tile);
    Some(surface)
}

/// # Safety
/// Use the live icon library on the editor thread.
pub(crate) unsafe fn action_surface(index: i32, px: i32, dark: bool) -> Option<MemorySurface> {
    icon_surface(index, px, dark)
}

/// # Safety
/// Supply a valid action key on the editor thread. The caller owns the
/// resulting bitmap and must release it with DeleteObject.
#[no_mangle]
pub unsafe extern "C" fn action_bitmap(key: *mut i8, px: i32, dark: bool) -> *mut c_void {
    if key.is_null() || !editor_available() {
        return null_mut();
    }
    // SAFETY: the caller's key is terminated and stays as it is for this
    // call.
    let key = unsafe { CStr::from_ptr(key) };
    icon_surface(icon_of(key), px, dark).map_or(null_mut(), |surface| surface.finish().into_raw().0)
}

/// A private icon tile. Preparing its pixels may enter a nested window
/// message. Blending the finished tile has no dependency on the editor.
pub(crate) struct ActionIcon {
    image: MemorySurface,
    size: i32,
}

impl ActionIcon {
    /// # Safety
    /// Use on the editor thread with its active icon library. Check
    /// the destination again before drawing when loading may dispatch.
    pub(crate) unsafe fn load(key: &CStr) -> Option<Self> {
        Self::prepare(key)
    }

    fn prepare(key: &CStr) -> Option<Self> {
        if !editor_available() {
            return None;
        }
        let size = ui_px(16).min(96);
        let image = icon_surface(icon_of(key), size, ui_colors().dark)?;
        Some(Self { image, size })
    }

    pub(crate) fn draw(&self, target: &mut gdi::SavedDc, x: i32, y: i32) {
        // SAFETY: the borrowed saved DC remains live through this blit.
        unsafe { self.blit(target.dc(), x, y) };
    }

    /// # Safety
    /// The device context is live on this thread for the whole call.
    unsafe fn blit(&self, dc: *mut c_void, x: i32, y: i32) {
        let px = self.size;
        // SAFETY: the source owns the selected square, premultiplied
        // bitmap for the entire call. Both extents match its dimensions.
        unsafe {
            AlphaBlend(
                dc,
                x,
                y,
                px,
                px,
                self.image.dc(),
                0,
                0,
                px,
                px,
                _BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: 1,
                },
            );
        }
    }
}

/// # Safety
/// Supply a valid drawing DC for the call and a terminated icon key
/// readable on the editor thread until lookup finishes.
#[no_mangle]
pub unsafe extern "C" fn draw_action_icon(dc: *mut c_void, x: i32, y: i32, key: *mut i8) {
    if dc.is_null() || key.is_null() || !on_editor_thread() {
        return;
    }
    // SAFETY: the caller's key is terminated and stays as it is until the
    // icon has been looked up.
    let key = unsafe { CStr::from_ptr(key) };
    if let Some(icon) = ActionIcon::prepare(key) {
        // SAFETY: the caller keeps its device context valid for this call.
        unsafe { icon.blit(dc, x, y) };
    }
}

impl IconSet {
    fn control_images(&self) -> Option<Rc<ControlImages>> {
        let side = self.px;
        if icon_pixel_count(self.count, side)? != self.pixels.len()
            || self.pixels.len() > ICON_CACHE_PIXELS
        {
            return None;
        }
        let mut bitmap = MemorySurface::dib(side, -side)?.finish();
        let list = ControlImages::new(side, self.count, 8)?;
        for (index, tile) in self.tiles().enumerate() {
            // SAFETY: the private bitmap is deselected, has never been
            // shared with GL and is borrowed by GDI only for each copy.
            unsafe { bitmap.pixels_mut()? }.copy_from_slice(tile);
            if list.add(&bitmap)? != index {
                return None;
            }
        }
        Some(Rc::new(list))
    }
}

#[test]
fn toolbar_images_validate_the_entire_sheet_before_copying() {
    let mut sheet = IconSet {
        pixels: vec![0xFF00FF00; 16 * 16 * 2],
        px: 16,
        count: 2,
        dark: false,
    };
    let icons = sheet.control_images().unwrap();
    sheet.pixels.pop();
    assert!(sheet.control_images().is_none());
    sheet.pixels.push(0);
    sheet.pixels.push(0);
    assert!(sheet.control_images().is_none());
    std::mem::drop(sheet);
    assert_eq!(icons.len(), Some(2));
}

#[test]
fn icon_cache_eviction_keeps_active_tiles_alive() {
    let mut cache = IconCache::default();
    for px in 8..12 {
        cache.insert(Rc::new(IconSet {
            px,
            count: 1,
            dark: false,
            pixels: vec![px as u32; icon_pixel_count(1, px).unwrap()],
        }));
    }
    let held = cache.lookup(8, 1, false).unwrap();
    for px in 12..16 {
        cache.insert(Rc::new(IconSet {
            px,
            count: 1,
            dark: false,
            pixels: vec![0; icon_pixel_count(1, px).unwrap()],
        }));
    }
    assert_eq!(cache.0.len(), 4);
    assert!(cache.lookup(8, 1, false).is_none());
    assert_eq!(held.tiles().next(), Some(&[8u32; 64][..]));
    assert!(held.tiles().nth(1).is_none());
    assert!(icon_pixel_count(0, 16).is_none());
    assert!(icon_pixel_count(1, i32::MAX).is_none());
}

static SIZES: [i32; 6] = [16, 20, 24, 28, 32, 40];
pub(crate) fn toolbar_choices() -> json::Owned {
    let mut items = json::Owned::empty_array();
    for size in SIZES {
        let id = std::ffi::CString::new(size.to_string()).unwrap();
        let label = std::ffi::CString::new(format!("{size} px")).unwrap();
        items.edit().append_owned(named_choice(&id, &label));
    }
    items
}

/// Transfer one independent list to the native caller.
#[no_mangle]
pub extern "C" fn toolbar_sizes() -> *mut Json {
    toolbar_choices().into_raw()
}

/// Queue scalar choices only. Apply all menu edits before the first
/// synchronous message can replace a toolbar, menu or drawing.
#[derive(Default)]
pub(crate) struct CommandState {
    pub(crate) enabled: Vec<(i32, bool)>,
    pub(crate) checked: Vec<(i32, bool)>,
    buttons: Vec<(ButtonBar, ButtonAction)>,
}

#[derive(Clone, Copy)]
pub(crate) enum ButtonBar {
    Camera,
    Render,
}

impl ButtonBar {
    fn handle(self) -> *mut c_void {
        match self {
            Self::Camera => app().camera_bar.get(),
            Self::Render => app().render_bar.get(),
        }
    }
}

enum ButtonAction {
    Enable(i32, bool),
    Check(i32, bool),
}

impl CommandState {
    pub(crate) fn enable_button(&mut self, bar: ButtonBar, id: i32, enabled: bool) {
        self.buttons.push((bar, ButtonAction::Enable(id, enabled)));
    }

    pub(crate) fn check_button(&mut self, bar: ButtonBar, id: i32, checked: bool) {
        self.buttons.push((bar, ButtonAction::Check(id, checked)));
    }

    /// # Safety
    /// The caller borrows the editor's current menu (or null) on the
    /// owning thread. No borrowed editor data can cross a toolbar send.
    pub(crate) unsafe fn apply(self, menu: *mut c_void) {
        if !on_editor_thread() {
            return;
        }
        // SAFETY: the caller lends the editor's current menu, or null, on
        // this thread. Only flags are changed, by command number.
        unsafe {
            MenuEntries::with_native(menu, |menu| {
                for &(id, enabled) in &self.enabled {
                    menu.enable(id, enabled);
                }
                for &(id, checked) in &self.checked {
                    menu.check(id, checked);
                }
            });
        }
        if self.buttons.is_empty() {
            return;
        }
        let view = ViewMark::capture();
        let main = app().main.get();
        let camera = ButtonBar::Camera.handle();
        let render = ButtonBar::Render.handle();
        for (bar, action) in self.buttons {
            let window = match bar {
                ButtonBar::Camera => camera,
                ButtonBar::Render => render,
            };
            if !view.current() || main != app().main.get() || window != bar.handle() {
                return;
            }
            if window.is_null() {
                continue;
            }
            let request = match action {
                ButtonAction::Enable(id, on) => BarAsk::Enable(id, on),
                ButtonAction::Check(id, on) => BarAsk::Check(id, on),
            };
            // Both requests carry numbers only.
            request.send_to(Window::from_raw(window));
        }
    }
}

// A detached menu belongs to this thread. After attachment Windows
// owns it. Only borrow the entries of a menu already owned by Windows.
pub(crate) struct MenuEntries(std::ptr::NonNull<c_void>);
pub(crate) struct ToolMenu(MenuEntries);

impl std::ops::Deref for ToolMenu {
    type Target = MenuEntries;
    fn deref(&self) -> &MenuEntries {
        &self.0
    }
}

pub(crate) enum MenuPlacement {
    Context,
    RightAligned,
    Below,
    Above,
}

impl ToolMenu {
    pub(crate) fn bar() -> Option<Self> {
        // SAFETY: Windows transfers ownership just as for a popup.
        std::ptr::NonNull::new(unsafe { CreateMenu() })
            .map(MenuEntries)
            .map(Self)
    }

    pub(crate) fn into_raw(self) -> *mut c_void {
        let handle = self.raw();
        std::mem::forget(self);
        handle
    }

    pub(crate) fn new() -> Option<Self> {
        // SAFETY: no inputs. Windows transfers ownership of a new menu.
        std::ptr::NonNull::new(unsafe { CreatePopupMenu() })
            .map(MenuEntries)
            .map(Self)
    }

    /// # Safety
    /// The owner window must be live on this thread. The popup runs a
    /// nested message loop. Recheck the target before using the reply.
    pub(crate) unsafe fn choose(self, owner: *mut c_void, point: tagPOINT) -> i32 {
        // SAFETY: the caller meets the rules of choose_at, which are the
        // same.
        unsafe { self.choose_at(owner, point, MenuPlacement::Context) }
    }

    /// # Safety
    /// Same live owner and nested dispatch rules as choose.
    pub(crate) unsafe fn choose_at(
        self,
        owner: *mut c_void,
        point: tagPOINT,
        placement: MenuPlacement,
    ) -> i32 {
        let alignment = match placement {
            MenuPlacement::Context => 2,
            MenuPlacement::RightAligned => 2 | 8,
            MenuPlacement::Below => 0,
            MenuPlacement::Above => 32,
        };
        // SAFETY: this value owns the menu, and the caller keeps the owner
        // window live on this thread. The flags ask for the chosen command
        // as the reply, so nothing is posted to the owner.
        unsafe { native_popup(self.raw(), 256 | alignment, point.x, point.y, owner) }
    }
}

impl MenuEntries {
    /// # Safety
    /// The caller keeps this menu live and editable on its owning thread
    /// throughout the callback. The borrow cannot escape the callback.
    pub(crate) unsafe fn with_native(m: *mut c_void, edit: impl FnOnce(&Self)) {
        if let Some(handle) = std::ptr::NonNull::new(m) {
            edit(&Self(handle));
        }
    }

    pub(crate) fn truncate(&self, first: i32) -> bool {
        if first < 0 {
            return false;
        }
        loop {
            // SAFETY: this menu is borrowed for editing. Delete only
            // existing positions and stop immediately on a native failure.
            let count = unsafe { GetMenuItemCount(self.raw()) };
            if count < 0 {
                return false;
            }
            if count <= first {
                return true;
            }
            // SAFETY: as above. The position exists, since the count is
            // above it.
            if unsafe { DeleteMenu(self.raw(), first as u32, 1024) } == 0 {
                return false;
            }
        }
    }

    pub(crate) fn enable(&self, id: i32, enabled: bool) {
        // SAFETY: these commands change flags by numeric ID only.
        unsafe {
            EnableMenuItem(self.raw(), id as u32, u32::from(!enabled));
        }
    }

    pub(crate) fn check(&self, id: i32, checked: bool) {
        // SAFETY: this only changes the check mark for an existing ID.
        unsafe {
            CheckMenuItem(self.raw(), id as u32, 8 * u32::from(checked));
        }
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    pub(crate) fn len(&self) -> i32 {
        // SAFETY: the menu remains owned by this value.
        unsafe { GetMenuItemCount(self.raw()) }.max(0)
    }

    pub(crate) fn separator(&self) {
        // SAFETY: this owner holds the popup. A separator has no label.
        unsafe {
            AppendMenuW(self.raw(), 2048, 0, null_mut());
        }
    }

    pub(crate) fn command(&self, id: i32, label: &[u16], enabled: bool) {
        self.checked_command(id, label, enabled, false);
    }

    pub(crate) fn checked_command(
        &self,
        id: i32,
        label: &[u16],
        enabled: bool,
        checked: bool,
    ) -> bool {
        if id < 0 || !label.contains(&0) {
            return false;
        }
        let flags = u32::from(!enabled) | (8 * u32::from(checked));
        // SAFETY: these flags select plain copied text. No item data or
        // owner-draw pointer is passed. The popup stays on its own thread.
        unsafe { AppendMenuW(self.raw(), flags, id as u64, label.as_ptr().cast_mut()) != 0 }
    }

    pub(crate) fn submenu(&self, child: ToolMenu, label: &[u16]) -> bool {
        self.checked_submenu(child, label, true, false)
    }

    pub(crate) fn checked_submenu(
        &self,
        child: ToolMenu,
        label: &[u16],
        enabled: bool,
        checked: bool,
    ) -> bool {
        if !label.contains(&0) {
            return false;
        }
        let flags = 16 | u32::from(!enabled) | (8 * u32::from(checked));
        // SAFETY: the parent borrows a terminated label and takes the
        // owned child only on success. On failure the child drops here.
        if unsafe {
            AppendMenuW(
                self.raw(),
                flags,
                child.raw() as u64,
                label.as_ptr().cast_mut(),
            )
        } == 0
        {
            return false;
        }
        child.into_raw();
        true
    }
}

impl Drop for ToolMenu {
    fn drop(&mut self) {
        // SAFETY: the only owner, never called after attaching to a parent.
        unsafe {
            DestroyMenu(self.raw());
        }
    }
}

#[test]
fn popup_menu_requires_terminated_labels_and_attaches_checked_submenus() {
    let parent = ToolMenu::new().unwrap();
    let bad = ToolMenu::new().unwrap();
    parent.command(1, &[65], true);
    parent.submenu(bad, &[65]);
    // SAFETY: both queries use a menu owned on this thread.
    assert_eq!(unsafe { GetMenuItemCount(parent.raw()) }, 0);
    let child = ToolMenu::new().unwrap();
    child.checked_command(2, wide_str!("Entry"), false, true);
    // SAFETY: as above.
    assert_eq!(unsafe { GetMenuState(child.raw(), 2, 0) } & 9, 9);
    parent.submenu(child, wide_str!("Group"));
    parent.separator();
    parent.command(3, wide_str!("Next"), true);
    // SAFETY: as above.
    assert_eq!(unsafe { GetMenuItemCount(parent.raw()) }, 3);
}

fn menu_item(entry: PlanRef<'_>, checked: bool) -> ([u16; 256], bool) {
    let mut label = [0; 256];
    write_wide(&mut label, entry.text(c"label"));
    (label, checked)
}

/// Everything the toolbar menu shows, copied before the menu is touched.
struct BarMenu {
    configs: Vec<([u16; 256], bool)>,
    dropdown: bool,
    pixels: i32,
    sections: Vec<([u16; 256], bool)>,
    arranged: bool,
}

impl BarMenu {
    fn read(tables: Tables<'_>) -> Self {
        let Tables { library, prefs } = tables;
        let layout = ToolbarLayout::current(library, prefs);
        let hidden = prefs.field(c"toolbarsHidden");
        Self {
            configs: library
                .property(c"toolbars.configs")
                .children()
                .map(|c| menu_item(c, c.id() == config_id(prefs)))
                .collect(),
            dropdown: prefs.is(c"toolbarMode", c"dropdown"),
            pixels: button_size(prefs),
            sections: layout
                .sections()
                .take(48)
                .map(|s| menu_item(s, !hidden_bar(hidden, s.id())))
                .collect(),
            arranged: prefs
                .field(c"toolbarArrangement")
                .field(&layout.key)
                .count()
                > 0,
        }
    }

    fn publish(&self, menu: &MenuEntries) {
        if !menu.truncate(0) {
            return;
        }
        for (i, (label, checked)) in self.configs.iter().enumerate() {
            menu.checked_command(BAR_CONFIG + i as i32, label, true, *checked);
        }
        menu.separator();
        menu.checked_command(
            BAR_PALETTE,
            wide_str!("Child Tool Palette"),
            true,
            !self.dropdown,
        );
        menu.checked_command(BAR_DROPDOWN, wide_str!("Drop Down"), true, self.dropdown);
        if let Some(size) = ToolMenu::new() {
            for (i, n) in SIZES.into_iter().enumerate() {
                let mut text = [0; 32];
                append_wide(&mut text, &format!("{n} px"));
                size.checked_command(BAR_SIZE + i as i32, &text, true, n == self.pixels);
            }
            menu.submenu(size, wide_str!("Button Size"));
        }
        menu.separator();
        for (i, (label, checked)) in self.sections.iter().enumerate() {
            menu.checked_command(BAR_TOGGLE + i as i32, label, true, *checked);
        }
        menu.separator();
        menu.command(
            BAR_RESET,
            wide_str!("Reset Toolbar Positions"),
            self.arranged,
        );
        menu.separator();
        menu.command(CUSTOM_TOOLBARS, wide_str!("Customize Toolbars..."), true);
        menu.command(KEY_EDITOR, wide_str!("Keyboard Shortcuts..."), true);
        menu.command(CUSTOM_WORKSPACES, wide_str!("Workspaces..."), true);
    }
}

/// Replace a menu's entries with the toolbar settings.
fn fill_bar_menu(menu: &MenuEntries) {
    // SAFETY: the closure copies labels and flags. The menu is edited only
    // after the read has ended.
    if let Some(entries) = unsafe { read_tables(BarMenu::read) } {
        entries.publish(menu);
    }
}

/// # Safety
/// The menu must be editable by the editor thread.
#[no_mangle]
pub unsafe extern "C" fn tools_menu(m: *mut c_void) {
    if m.is_null() || !editor_available() {
        return;
    }
    // SAFETY: the native caller owns the menu and keeps it editable on
    // this thread until the call returns.
    unsafe { MenuEntries::with_native(m, fill_bar_menu) };
}

/// Save the settings soon, and arrange the toolbars again.
fn changed_bars() {
    if !editor_available() {
        return;
    }
    let main = Window::from_raw(app().main.get());
    main.start_timer(8, 300);
    main.post(Posted::Rearrange);
}

/// Keep the order that the user dragged the bands into.
fn save_positions() {
    let bars = BARS.with(Rc::clone);
    let rebar = bars.rebar.get();
    if rebar.is_null() || bars.busy.get() {
        return;
    }
    let _busy = TemporaryCell::new(&bars.busy, true);
    let generation = bars.generation.get();
    let current = || bars.generation.get() == generation && bars.rebar.get() == rebar;
    let stamp = toolbar_stamp();
    let mut rows: Vec<Vec<CString>> = Vec::new();
    let mut top = None;
    // Never use a band or a window from an earlier generation.
    for i in 0..bars.ng.get() {
        let (found, id) = rebar.band_id(i);
        if !current() {
            return;
        }
        if !found || id >= bars.ng.get() as u32 {
            continue;
        }
        let Some(group) = bars.group(id as usize) else {
            continue;
        };
        let (found, rect) = rebar.band_rect(i);
        if !current() {
            return;
        }
        if !found {
            continue;
        }
        if top != Some(rect.top) {
            top = Some(rect.top);
            rows.push(Vec::new());
        }
        if let Some(row) = rows.last_mut() {
            row.push(group.key)
        }
    }
    if rows.is_empty() || !current() || toolbar_stamp() != stamp {
        return;
    }
    // SAFETY: the closure edits the preferences and sends nothing. No
    // other view of the preferences exists here.
    unsafe { edit_prefs(|prefs, library| store_positions(prefs, library, rows)) };
    changed_bars();
}

/// Record the visible rows, with each hidden toolbar kept at its place.
fn store_positions(mut prefs: PlanEdit<'_>, library: PlanRef<'_>, rows: Vec<Vec<CString>>) {
    let layout = ToolbarLayout::current(library, prefs.view());
    let order = layout.saved_positions(prefs.view(), rows);
    if prefs.view().field(c"toolbarArrangement").kind() == NIL {
        prefs.replace_object(c"toolbarArrangement");
    }
    prefs
        .field(c"toolbarArrangement")
        .replace(&layout.key, order);
}

fn toggle_bar(mut prefs: PlanEdit<'_>, key: &CStr) {
    if key.is_empty() {
        return;
    }
    if prefs.view().field(c"toolbarsHidden").kind() == NIL {
        prefs.replace(c"toolbarsHidden", json::Owned::empty_array());
    }
    let mut hidden = prefs.field(c"toolbarsHidden");
    if hidden_bar(hidden.view(), key) {
        hidden.retain_rows(|name| name.as_text() != key);
    } else {
        if hidden.view().count() >= 128 {
            hidden.remove(0)
        }
        hidden.append_owned(json::Owned::text(key));
    }
}

/// Change one toolbar setting in the preferences.
fn apply_setting(mut prefs: PlanEdit<'_>, library: PlanRef<'_>, setting: BarSetting) {
    match setting {
        BarSetting::Reset => {
            let key = arrangement_key(prefs.view());
            prefs.field(c"toolbarArrangement").unset(&key);
        }
        BarSetting::Palette => prefs.set_text(c"toolbarMode", c"palette"),
        BarSetting::DropDown => prefs.set_text(c"toolbarMode", c"dropdown"),
        BarSetting::Config(index) => {
            let config = library.property(c"toolbars.configs").at(index);
            prefs.set_text(c"toolbarConfig", config.id());
        }
        BarSetting::Size(index) => {
            if let Some(&size) = SIZES.get(index) {
                prefs.set_number(c"toolbarButtonSize", f64::from(size));
            }
        }
        BarSetting::Toggle(index) => {
            let layout = ToolbarLayout::current(library, prefs.view());
            if let Some(spec) = layout.sections().nth(index) {
                toggle_bar(prefs, spec.id())
            }
        }
    }
}

/// Run a command once the current message has been handled.
fn run_toolbar(cmd: i32) {
    if cmd != 0 {
        post_main(Posted::Command(cmd));
    }
}

fn menu_state(cmd: i32) -> Option<u32> {
    if !editor_available() || cmd < 0 {
        return None;
    }
    let owner = app().main.get();
    if owner.is_null() {
        return None;
    }
    // SAFETY: query a menu on its owning thread. Both calls take only
    // Windows handles and scalar values. A missing entry returns -1.
    let state = unsafe { GetMenuState(GetMenu(owner), cmd as u32, 0) };
    (state != u32::MAX).then_some(state)
}

fn enabled(cmd: i32) -> bool {
    editor_available() && cmd != 0 && menu_state(cmd).is_none_or(|state| state & 3 == 0)
}

fn checked(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    if cmd == LAYER_PAINT || cmd == LAYER_PICK || cmd == ZOOM_REGION || cmd == PAN_TOOL {
        return app().edit_mode.get() == cmd;
    }
    if cmd == SELECT_TOOL && app().edit_mode.get() != 0 {
        return false;
    }
    if cmd == DIM_EXTENSIONS {
        return app().dim_extensions.get();
    }
    if cmd >= DOCK_FIRST && cmd < DOCK_FIRST + PANEL_COUNT {
        return panel_visible(cmd - DOCK_FIRST);
    }
    if cmd == app().variant.get() && app().variant.get() != 0 {
        return true;
    }
    if cmd >= SELECT_TOOL && cmd < END_TOOLS {
        return app().variant.get() == 0 && cmd == app().tool.get();
    }
    menu_state(cmd).is_some_and(|s| s & 8 != 0)
}

/// The page of the site defaults that a toolbar button opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SitePage {
    Driveways,
    Sidewalks,
    TerrainModifiers,
    Terrain,
}

impl SitePage {
    fn title(self) -> &'static [u16] {
        match self {
            Self::Driveways => wide_str!("Driveways"),
            Self::Sidewalks => wide_str!("Sidewalks"),
            Self::TerrainModifiers => wide_str!("Terrain modifiers"),
            Self::Terrain => wide_str!("Terrain"),
        }
    }
}

// Resolve all document and catalog keys before dispatching the command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolbarDefault {
    Command(i32),
    Opening(i32),
    Site(SitePage),
}

fn default_for(
    f: PlanRef<'_>,
    library: PlanRef<'_>,
    child: &CStr,
    shaped_stair: bool,
) -> ToolbarDefault {
    if f.is(c"family", c"family.stairs") && shaped_stair {
        return ToolbarDefault::Command(NEW_SHAPED_STAIR);
    }
    let key = f.text(c"defaults").to_bytes();
    let command = match key {
        b"walls" => WALL_DEFAULTS,
        b"stairs" => STAIR_DEFAULTS,
        b"doors" | b"windows" => {
            return ToolbarDefault::Opening(command_for(library, child.to_bytes()))
        }
        b"site" | b"site-driveways" | b"site-sidewalks" => {
            return ToolbarDefault::Site(match key {
                b"site-driveways" => SitePage::Driveways,
                b"site-sidewalks" => SitePage::Sidewalks,
                _ if f.is(c"family", c"family.terrainModifier") => SitePage::TerrainModifiers,
                _ => SitePage::Terrain,
            })
        }
        b"foundation" => FOUNDATION_DEFAULTS,
        b"moldings" => MOLD_DEFAULTS,
        b"text" => NOTE_DEFAULTS,
        b"cad-general" => CAD_DEFAULTS,
        _ if f.is(c"family", c"family.plant") => PLANT_DEFAULTS,
        _ if key == b"Camera Tools" || key.starts_with(b"cameras.") => CAM_DEFAULTS,
        b"framing" => FRAMING_DEFAULTS,
        b"electrical.defaults" => ELECTRICAL_DEFAULTS,
        b"annotate.dimDefaults" => DIM_DEFAULTS,
        _ => command_for(library, key),
    };
    ToolbarDefault::Command(if command == 0 { DEFAULTS } else { command })
}

/// Open the defaults that were resolved earlier. A dialog can run its own
/// message loop, so the caller checks its toolbar again afterwards.
fn dispatch_defaults(target: ToolbarDefault) {
    if !editor_available() {
        return;
    }
    match target {
        ToolbarDefault::Opening(child) => {
            // SAFETY: this is the editor thread, and the call takes one
            // number. The target was resolved beforehand, so this module
            // holds no borrow of the drawing or of the catalog.
            unsafe { opening_defaults_for(child) };
        }
        ToolbarDefault::Site(page) => {
            // SAFETY: as above. The page title is static, terminated text.
            unsafe { plan_defaults(page.title().as_ptr().cast_mut()) };
        }
        ToolbarDefault::Command(cmd) => run_toolbar(cmd),
    }
}

fn shaped_stair() -> bool {
    app().tool.get() == STAIR && matches!(app().stair_kind.get(), 1 | 2)
}

fn button_defaults(button: &ToolButton) {
    if !BARS.with(|bars| button.current(bars)) {
        return;
    }
    if let Some(key) = button.key.as_deref() {
        let family = button.family_view();
        let stair = shaped_stair();
        // SAFETY: the closure resolves one target from the catalog. The
        // family is the button's own copy.
        let target =
            unsafe { read_tables(|tables| default_for(family, tables.library, key, stair)) };
        if let Some(target) = target {
            dispatch_defaults(target);
        }
    }
}

/// # Safety
/// The host supplies a readable family and a terminated child name or null.
#[no_mangle]
pub unsafe extern "C" fn toolbar_defaults(f: *mut Json, child: *mut i8) {
    if !editor_available() {
        return;
    }
    // SAFETY: a non-null child name is terminated and stays as it is for
    // this call.
    let child = (!child.is_null()).then(|| unsafe { CStr::from_ptr(child) });
    // SAFETY: the host keeps its family row readable, or passes null. The
    // closure only resolves the target, and every borrow ends with it.
    let request = unsafe {
        read_tables(|tables| {
            family_defaults(PlanRef::from_raw(f), tables.library, tables.prefs, child)
        })
    };
    if let Some(request) = request {
        // SAFETY: this is the editor thread, and the reads above have
        // ended.
        unsafe { request.run() }
    }
}

pub(crate) struct FamilyDefaults(ToolbarDefault);

pub(crate) fn family_defaults(
    family: PlanRef<'_>,
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
    child: Option<&CStr>,
) -> FamilyDefaults {
    let key = child.unwrap_or_else(|| active_child(family, library, prefs, active_tool()));
    FamilyDefaults(default_for(family, library, key, shaped_stair()))
}

impl FamilyDefaults {
    /// # Safety
    /// Run only on the editor thread after ending local reads of the
    /// family and preferences. Opening defaults can enter a modal dialog.
    pub(crate) unsafe fn run(self) {
        dispatch_defaults(self.0)
    }
}

pub(crate) fn toolbar_command(library: PlanRef<'_>, key: &CStr) -> i32 {
    match key.to_bytes() {
        b"interior.library" => DOCK_FIRST + P_BROWSER,
        b"cameras.panel" => DOCK_FIRST + P_PROJECT,
        b"" => 0,
        other => command_for(library, other),
    }
}

fn active_child<'a>(
    family: PlanRef<'a>,
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
    active: i32,
) -> &'a CStr {
    let children = family.field(c"children");
    if active != 0 && active != SELECT_TOOL {
        if let Some(key) = children
            .children()
            .map(PlanRef::as_text)
            .find(|key| command_for(library, key.to_bytes()) == active)
        {
            return key;
        }
    }
    let last = prefs.field(c"lastChildTools").text(family.text(c"family"));
    children
        .children()
        .map(PlanRef::as_text)
        .find(|&key| key == last)
        .unwrap_or_else(|| children.at(0).as_text())
}

fn active_tool() -> i32 {
    let variant = app().variant.get();
    if variant != 0 {
        variant
    } else {
        app().tool.get()
    }
}

pub(crate) fn full_label(keys: ShortcutMap<'_>, key: &CStr, hotkey: bool) -> [u16; 512] {
    let actions = keys.library.field(c"actions");
    let a = actions.find_id(key);
    let mut name = a.text(c"toolbar");
    if name.is_empty() {
        name = search_label(a)
    }
    if name.is_empty() {
        name = if key == c"panel.layers" {
            c"Active Layer Display Options"
        } else {
            action_label(keys.library, toolbar_command(keys.library, key))
        };
    }
    let binding = if hotkey { keys.caption(a) } else { c"" };
    let line = joined_label(&[
        name,
        if binding.is_empty() { c"" } else { c"    " },
        binding,
    ]);
    let mut label = [0; 512];
    write_wide(&mut label, &line);
    label
}

pub(crate) fn child_status(cmd: i32) -> (i32, bool) {
    (if enabled(cmd) { cmd } else { 0 }, checked(cmd))
}

/// The command of a tool and, if wanted, its title with or without the
/// shortcut.
fn child_info(tables: Tables<'_>, key: &CStr, titled: Option<bool>) -> (i32, Option<[u16; 512]>) {
    (
        toolbar_command(tables.library, key),
        titled.map(|hotkey| full_label(tables.keys(), key, hotkey)),
    )
}

/// # Safety
/// The key is terminated. Non-null outputs are writable for 512 UTF-16
/// units and one boolean respectively. Called by the editor thread.
#[no_mangle]
pub unsafe extern "C" fn toolbar_child_info(
    key: *mut i8,
    label: *mut u16,
    hotkey: bool,
    active: *mut bool,
) -> i32 {
    if key.is_null() || !editor_available() {
        return 0;
    }
    // SAFETY: the caller's key is terminated and stays as it is for this
    // call.
    let key = unsafe { CStr::from_ptr(key) };
    let titled = (!label.is_null()).then_some(hotkey);
    // SAFETY: the closure looks up one number and copies one label.
    let found = unsafe { read_tables(|tables| child_info(tables, key, titled)) };
    let Some((cmd, title)) = found else {
        return 0;
    };
    if let Some(title) = title {
        // SAFETY: a non-null label has room for 512 units, and the title
        // is a private copy.
        unsafe { put_wide(label, 512, wide_content(&title)) };
    }
    if !active.is_null() {
        // SAFETY: a non-null output has room for one boolean. It may be
        // uninitialized, so it is only written.
        unsafe { active.write(checked(cmd)) };
    }
    if enabled(cmd) {
        cmd
    } else {
        0
    }
}

/// Remember which tool of a family was used last.
fn remember_child(mut prefs: PlanEdit<'_>, family: &CStr, key: &CStr) {
    if prefs.view().field(c"lastChildTools").kind() == NIL {
        prefs.replace_object(c"lastChildTools");
    }
    prefs.field(c"lastChildTools").set_text(family, key);
}

/// Show a family's tools in the palette.
fn show_family(family: PlanRef<'_>) {
    if editor_available() {
        // SAFETY: the row is borrowed from a private copy of the family,
        // which stays alive for this call. This is the editor thread.
        unsafe { palette_family(family.as_ptr().cast_mut()) };
    }
}

fn show_panel(index: i32) {
    if editor_available() {
        // SAFETY: the call takes one number on the editor thread. No
        // borrow of this module is held across it.
        unsafe { panel(index) };
    }
}

fn close_panel(index: i32) {
    if editor_available() {
        // SAFETY: the call takes one number on the editor thread. No
        // borrow of this module is held across it.
        unsafe { panel_close(index) };
    }
}

fn activate_button(button: Option<&ToolButton>, key: &CStr) {
    let bars = BARS.with(Rc::clone);
    let cmd = command_of(key);
    if !enabled(cmd) || button.is_some_and(|btn| !btn.current(&bars)) {
        return;
    }
    if let Some(button) = button.filter(|btn| btn.family.is_some()) {
        let family = button.family_view();
        // SAFETY: the closure edits the preferences and sends nothing. No
        // other view of the preferences exists here.
        unsafe { edit_prefs(|prefs, _| remember_child(prefs, family.text(c"family"), key)) };
        if !bars.dropdown.get() {
            show_panel(P_PALETTE);
        }
        if !button.current(&bars) {
            return;
        }
        // The button owns its own family copy through any palette messages.
        show_family(family);
        main_window().start_timer(8, 300);
    }
    run_toolbar(cmd);
}

/// Prepare a toolbar for square icon buttons that draw from a list of
/// images, or from none.
///
/// # Safety
/// The toolbar keeps the address of the image list. The list must stay
/// alive until the toolbar is destroyed or is told to use no images.
unsafe fn setup_bar(
    bar: Bar,
    px: i32,
    icons: Option<&ControlImages>,
    current: impl Fn() -> bool,
) -> bool {
    let images = || match icons {
        // SAFETY: the caller keeps the list alive for the toolbar.
        Some(list) => unsafe { bar.lend_images(list) },
        None => {
            bar.ask(BarAsk::NoImages);
        }
    };
    prepare_bar(bar, px, images, current)
}

/// Send a toolbar its settings in a fixed order. Any of the requests can
/// run code that removes the toolbar, so each one is sent only while the
/// caller's check still holds.
fn prepare_bar(bar: Bar, px: i32, images: impl FnOnce(), current: impl Fn() -> bool) -> bool {
    if !current() {
        return false;
    }
    bar.ask(BarAsk::ButtonBytes);
    if !current() {
        return false;
    }
    images();
    let settings = [
        BarAsk::ExtendedStyle(1 | 8 | 128),
        BarAsk::IconSize(px),
        BarAsk::ButtonSize(px + ui_px(8)),
        BarAsk::TextRows(0),
    ];
    for request in settings {
        if !current() {
            return false;
        }
        bar.ask(request);
    }
    current()
}

// A rebuild can change the commands that occupy an edit button number.
// Store independent names and submenu data, never catalog row addresses.
struct EditButton {
    id: CString,
    label: CString,
    shortcut: CString,
    hint: CString,
    children: Option<Vec<(i32, CString)>>,
    icon: i32,
    cmd: i32,
    band: i32,
    enabled: bool,
    checked: bool,
}

fn edit_label(label: &CStr, shortcut: &CStr, menu: bool) -> CString {
    let gap = if shortcut.is_empty() {
        c""
    } else if menu {
        c"\t"
    } else {
        c"    "
    };
    bounded_label(&[label, gap, shortcut], 767)
}

impl EditButton {
    fn from_action(keys: ShortcutMap<'_>, a: SelectionAction<'_>) -> Self {
        let definition = a.definition;
        let actions = keys.library.field(c"actions");
        let item = actions.find_id(definition.id());
        let icon = if definition.field(c"icon").is_null() {
            definition.id()
        } else {
            definition.text(c"icon")
        };
        let children = definition.field(c"children");
        let children = (!children.is_null()).then(|| {
            children
                .children()
                .enumerate()
                .map(|(i, kid)| {
                    let cmd = if a.cmd == ALIGN_ITEMS {
                        EDIT_ALIGN + i as i32
                    } else {
                        command_for(keys.library, kid.id().to_bytes())
                    };
                    let key = keys.caption(actions.find_id(kid.id()));
                    (cmd, edit_label(kid.text(c"label"), key, true))
                })
                .collect()
        });
        Self {
            id: definition.id().to_owned(),
            label: definition.text(c"label").to_owned(),
            shortcut: keys.caption(item).to_owned(),
            hint: item.text(c"hint").to_owned(),
            children,
            icon: keys.library.field(c"icons").number(icon, -2.) as i32,
            cmd: a.cmd,
            band: a.band,
            enabled: a.enabled,
            checked: a.checked,
        }
    }

    fn title(&self, menu: bool) -> [u16; 512] {
        let mut text = [0; 512];
        write_wide(&mut text, &edit_label(&self.label, &self.shortcut, menu));
        text
    }

    fn status_text(&self) -> Vec<u16> {
        let title = self.title(false);
        let mut hint = [0; 768];
        write_wide(&mut hint, &self.hint);
        [wide_content(&title), &[32; 4], wide_content(&hint), &[0]].concat()
    }

    fn menu(&self) -> Option<ToolMenu> {
        let children = self.children.as_ref()?;
        let menu = ToolMenu::new()?;
        for (cmd, label) in children {
            let mut title = [0; 512];
            write_wide(&mut title, label);
            menu.command(*cmd, &title, true);
        }
        Some(menu)
    }
}

/// The buttons for the current selection, as owned copies.
fn current_edit_buttons() -> Rc<[EditButton]> {
    // SAFETY: the closure reads the selection, the catalog and the
    // preferences and copies what the buttons need. It runs on the editor
    // thread and sends nothing, so all three stay fixed for the query.
    unsafe {
        read_tables(|tables| {
            let entries = selection_actions(tables.library, EDIT_CAP as usize);
            let keys = tables.keys();
            entries
                .into_iter()
                .map(|a| EditButton::from_action(keys, a))
                .collect()
        })
    }
    .unwrap_or_default()
}

#[derive(Default)]
struct EditToolbar {
    bar: Cell<Bar>,
    entries: RefCell<Rc<[EditButton]>>,
    px: Cell<i32>,
    rows: Cell<i32>,
    width: Cell<i32>,
    updating: Cell<bool>,
}

impl EditToolbar {
    fn reset(&self) {
        self.bar.take();
        self.entries.take();
        self.px.take();
        self.rows.take();
        self.width.take();
        self.updating.take();
    }

    fn buttons(&self) -> Rc<[EditButton]> {
        self.entries.borrow().clone()
    }

    fn current(&self, bar: Bar, entries: &Rc<[EditButton]>) -> bool {
        self.bar.get() == bar && Rc::ptr_eq(entries, &self.entries.borrow())
    }
}

fn context_button(entries: &[EditButton], code: i32) -> Option<&EditButton> {
    entries.get(usize::try_from(code.checked_sub(EDIT_BASE)?).ok()?)
}

thread_local! {
    static EDITING: Rc<EditToolbar> = Rc::default();
}

#[no_mangle]
pub extern "C" fn edit_toolbar() -> *mut c_void {
    EDITING.with(|edit| edit.bar.get().window().raw())
}

/// # Safety
/// The menu must be live and editable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn edit_context(m: *mut c_void) {
    if m.is_null() || !editor_available() {
        return;
    }
    let list = current_edit_buttons();
    // SAFETY: the caller keeps the menu live and editable on this thread
    // until the call returns. The list is an owned copy.
    unsafe { MenuEntries::with_native(m, |menu| edit_commands(menu, &list)) };
}

/// # Safety
/// Call on the editor thread, with no borrow of its selection held.
pub(crate) unsafe fn editing_commands(menu: &MenuEntries) {
    edit_commands(menu, &current_edit_buttons());
}

fn edit_commands(menu: &MenuEntries, list: &[EditButton]) {
    let mut band = None;
    for item in list {
        if band.is_some_and(|n| n != item.band) {
            menu.separator();
        }
        band = Some(item.band);
        let title = item.title(true);
        if item.children.is_some() {
            if let Some(sub) = item.menu() {
                menu.checked_submenu(sub, &title, item.enabled, item.checked);
            }
        } else {
            menu.checked_command(item.cmd, &title, item.enabled, item.checked);
        }
    }
}

/// The name of one way to align, as the edit toolbar's menu shows it.
fn align_label(tables: Tables<'_>, how: i32) -> CString {
    tables
        .library
        .field(c"editBar")
        .find_id(c"edit.align")
        .field(c"children")
        .at(how)
        .text(c"label")
        .to_owned()
}

/// Align the selected items, and name the step for undo.
fn align_selection(how: i32) {
    // SAFETY: the closure copies one label.
    let label = unsafe { read_tables(|tables| align_label(tables, how)) };
    let Some(label) = label else {
        return;
    };
    app().action.set(fixed_text(&label));
    // SAFETY: the read above succeeded, so this is the editor thread. Both
    // calls take one number, and no borrow of this module is held.
    unsafe { changed(align_items(how)) };
}

/// End a drag that is still in progress.
fn cancel_gesture() {
    if editor_available() && app().drag.get() != 0 {
        // SAFETY: the editor thread owns the gesture, and the call has no
        // parameters. No borrow of this module is held across it.
        unsafe { cancel_drag() };
    }
}

fn edit_toolbar_command(cmd: i32) -> bool {
    let editing = EDITING.with(Rc::clone);
    if (EDIT_ALIGN..EDIT_ALIGN + 8).contains(&cmd) {
        if selection_count() > 1 {
            align_selection(cmd - EDIT_ALIGN);
        }
        return true;
    }
    let entries = editing.buttons();
    let Some(entry) = context_button(&entries, cmd) else {
        return false;
    };
    if editing.updating.get() || !entry.enabled {
        return true;
    }
    let bar = editing.bar.get();
    let mut action = entry.cmd;
    if entry.children.is_some() {
        let (found, rect) = bar.button_rect(cmd);
        if !found || !editing.current(bar, &entries) {
            return true;
        }
        let rect = bar.window().to_screen(rect);
        let Some(menu) = entry.menu() else {
            return true;
        };
        action = popup(
            menu,
            main_window(),
            tagPOINT {
                x: rect.left,
                y: rect.top,
            },
            MenuPlacement::Above,
        );
        if !editing.current(bar, &entries) {
            return true;
        }
    }
    if action != 0 {
        cancel_gesture();
        drawing_window().focus();
        run_toolbar(action);
    }
    true
}

/// The text of a tooltip that must fit as a whole. Text that does not fit
/// the given room, terminator included, becomes empty.
fn exact_tip(title: &CStr, capacity: usize) -> Vec<u16> {
    let mut text = vec![0; capacity.min(1024)];
    write_wide(&mut text, title);
    wide_content(&text).to_vec()
}

/// Handle what the edit toolbar reports.
fn edit_notice(event: BarNotice<'_>) -> bool {
    let entries = EDITING.with(|editing| editing.buttons());
    match event {
        BarNotice::DropDown { item } => edit_toolbar_command(item),
        BarNotice::InfoTip { item, buffer } => {
            let Some(entry) = context_button(&entries, item) else {
                return false;
            };
            let Some(buffer) = buffer else {
                return false;
            };
            let title = edit_label(&entry.label, &entry.shortcut, false);
            let text = exact_tip(&title, buffer.capacity());
            buffer.store(&text);
            true
        }
        BarNotice::HotItem { item } => {
            match item.and_then(|code| context_button(&entries, code)) {
                Some(entry) => show_status(&entry.status_text()),
                None => reset_status(),
            }
            true
        }
        BarNotice::Other => false,
    }
}

fn init_edit_bar() {
    let editing = EDITING.with(Rc::clone);
    let bar = native::toolbar(main_window(), wide_str!("Edit Toolbar"), 0, false);
    editing.bar.set(bar);
    if !bar.is_null() {
        // SAFETY: no image list is lent.
        unsafe { setup_bar(bar, ui_px(24), None, || editing.bar.get() == bar) };
    }
}

fn edit_toolbar_reset() {
    let editing = EDITING.with(Rc::clone);
    let bar = editing.bar.take();
    editing.reset();
    if !bar.is_null() {
        bar.window().destroy();
    }
}

fn rows_for(entries: &[EditButton], px: i32, width: i32) -> i32 {
    let mut w = ui_px(4);
    for (i, b) in entries.iter().enumerate() {
        if i != 0 && b.band != entries[i - 1].band {
            w += ui_px(10)
        }
        w += px + ui_px(8) + if b.children.is_some() { ui_px(18) } else { 0 };
    }
    (f64::from(w) / f64::from(width.max(1)))
        .ceil()
        .clamp(1., 4.) as i32
}

fn edit_rows(editing: &EditToolbar, width: i32) -> i32 {
    if editing.bar.get().is_null() || editing.px.get() == 0 || !show_toolbars() {
        return 0;
    }
    rows_for(&editing.buttons(), editing.px.get(), width)
}

/// The height of the edit toolbar: one row of buttons, or down to the
/// bottom of its last button when the buttons wrap.
fn edit_height(px: i32, last_bottom: Option<i32>) -> i32 {
    let row = px + ui_px(10);
    last_bottom.map_or(row, |bottom| row.max(bottom.saturating_add(ui_px(2))))
}

/// # Safety
/// Arrange controls belonging to the active editor thread.
#[no_mangle]
pub unsafe extern "C" fn edit_arrange(width: i32, bottom: i32) -> i32 {
    arrange_edit_bar(width, bottom)
}

fn arrange_edit_bar(width: i32, bottom: i32) -> i32 {
    if !editor_available() {
        return 0;
    }
    let editing = EDITING.with(Rc::clone);
    let bar = editing.bar.get();
    if bar.is_null() {
        return 0;
    }
    let buttons = editing.buttons();
    let current = || editing.current(bar, &buttons);
    let rows = edit_rows(&editing, width);
    editing.width.set(width);
    editing.rows.set(rows);
    let mut height = 0;
    if rows > 0 {
        let px = editing.px.get();
        let mut last_bottom = None;
        let count = bar.ask(BarAsk::ButtonCount);
        if !current() {
            return 0;
        }
        if count > 0 {
            bar.set_rows(rows);
            if !current() {
                return 0;
            }
            let (found, rect) = bar.item_rect(count - 1);
            last_bottom = found.then_some(rect.bottom);
        }
        height = edit_height(px, last_bottom);
        if !current() {
            return 0;
        }
        bar.window()
            .place(0, bottom.saturating_sub(height), width, height, true);
    }
    if !current() {
        return 0;
    }
    bar.window().show(height != 0);
    height
}

fn edit_refresh(bars: &Toolbars) {
    let generation = bars.generation.get();
    let icons = bars.icons.borrow().clone();
    let list = icons.as_ref().map_or(0, |v| v.handle() as i64);
    let px = bars.px.get();
    let editing = EDITING.with(Rc::clone);
    let bar = editing.bar.get();
    if bar.is_null() || editing.updating.get() {
        return;
    }
    let _busy = TemporaryCell::new(&editing.updating, true);
    let prior = editing.buttons();
    let next = current_edit_buttons();
    let rebuild = px != editing.px.get()
        || next.len() != prior.len()
        || list != bar.ask(BarAsk::Images)
        || prior
            .iter()
            .zip(next.iter())
            .any(|(a, b)| a.id != b.id || a.icon != b.icon || a.band != b.band);
    if generation != bars.generation.get() || !editing.current(bar, &prior) {
        return;
    }
    editing.entries.replace(Rc::clone(&next));
    editing.px.set(px);
    let current = || generation == bars.generation.get() && editing.current(bar, &next);
    if rebuild {
        let total = bar.ask(BarAsk::ButtonCount);
        for i in (0..total).rev() {
            if !current() {
                return;
            }
            bar.ask(BarAsk::DeleteButton(i));
        }
        if !current() {
            return;
        }
        // SAFETY: the list is the one that this generation of toolbars
        // holds. Clearing the bands tells this toolbar to use no images
        // before the list is released.
        if !unsafe { setup_bar(bar, px, icons.as_deref(), current) } {
            return;
        }
    }
    for (i, a) in next.iter().enumerate() {
        let code = EDIT_BASE + i as i32;
        if !current() {
            return;
        }
        if rebuild {
            if i > 0 && next[i - 1].band != a.band {
                bar.add(NativeButton::Gap { width: ui_px(8) });
                if !current() {
                    return;
                }
            }
            bar.add(NativeButton::Icon {
                image: a.icon,
                code,
                menu: a.children.is_some(),
            });
            if !current() {
                return;
            }
        }
        bar.ask(BarAsk::Enable(code, a.enabled));
        if !current() {
            return;
        }
        bar.ask(BarAsk::Check(code, a.checked));
    }
    if current()
        && editing.width.get() != 0
        && edit_rows(&editing, editing.width.get()) != editing.rows.get()
    {
        post_main(Posted::Rearrange);
    }
}

/// # Safety
/// Call on the editor thread, with no borrow of the editor's catalog,
/// preferences or drawing held. A command can open a menu.
#[no_mangle]
pub unsafe extern "C" fn tools_command(cmd: i32) -> bool {
    run_command(cmd)
}

/// Run a command of the toolbars or of their menu. False means that the
/// command belongs to someone else.
fn run_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    if cmd == TOOL_GUIDE || cmd == IMPORT_WORKSPACE {
        workspaces::additional(cmd);
        return true;
    }
    if matches!(cmd, CUSTOM_TOOLBARS | CUSTOM_WORKSPACES) {
        workspaces::customize(cmd);
        return true;
    }
    let bars = BARS.with(Rc::clone);
    if edit_toolbar_command(cmd) {
        return true;
    }
    if let Some(button) = bars.button(cmd) {
        if let Some(key) = button.key.as_deref().filter(|_| !bars.pressed.get()) {
            activate_button(Some(&button), key);
        }
        return true;
    }
    // SAFETY: the closure counts the configurations.
    let configs =
        unsafe { read_tables(|tables| tables.library.property(c"toolbars.configs").count()) };
    let Some(setting) = bar_setting(cmd, configs.unwrap_or(0)) else {
        return false;
    };
    // SAFETY: the closure edits the preferences and sends nothing. No
    // other view of the preferences exists here.
    unsafe { edit_prefs(|prefs, library| apply_setting(prefs, library, setting)) };
    match setting {
        BarSetting::Palette => show_panel(P_PALETTE),
        BarSetting::DropDown => close_panel(P_PALETTE),
        _ => {}
    }
    changed_bars();
    true
}

fn bar_context(owner: Window, at: tagPOINT) {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let at = if at.x == -1 && at.y == -1 {
        native::cursor(at)
    } else {
        at
    };
    let Some(menu) = ToolMenu::new() else { return };
    fill_bar_menu(&menu);
    let cmd = popup(menu, owner, at, MenuPlacement::Context);
    if generation == bars.generation.get() {
        run_toolbar(cmd);
    }
}

/// The command and the full title of one tool of a family.
fn child_entry(key: &CStr) -> Option<(i32, [u16; 512])> {
    // SAFETY: the closure looks up one number and copies one label.
    let found = unsafe { read_tables(|tables| child_info(tables, key, Some(true))) };
    found.and_then(|(cmd, title)| Some((cmd, title?)))
}

fn family_popup(button: &ToolButton) {
    let bars = BARS.with(Rc::clone);
    if button.family.is_none() || !button.current(&bars) {
        return;
    }
    let children: Vec<_> = button
        .family_view()
        .field(c"children")
        .children()
        .map(|child| child.as_text().to_owned())
        .collect();
    let Some(menu) = ToolMenu::new() else { return };
    for (i, key) in children.iter().enumerate() {
        let Some((cmd, title)) = child_entry(key) else {
            return;
        };
        let active = enabled(cmd);
        let marked = checked(cmd);
        if !button.current(&bars) {
            return;
        }
        menu.checked_command(i as i32 + 1, &title, active, marked);
    }
    menu.separator();
    menu.command(1000, wide_str!("Default Settings..."), true);
    let (_, rect) = button.bar.button_rect(button.code);
    if !button.current(&bars) {
        return;
    }
    let rect = button.bar.window().to_screen(rect);
    let pos = popup(
        menu,
        main_window(),
        tagPOINT {
            x: rect.left,
            y: rect.bottom,
        },
        MenuPlacement::Below,
    );
    if !button.current(&bars) {
        return;
    }
    if pos == 1000 {
        button_defaults(button);
    } else if let Some(key) = pos.checked_sub(1).and_then(|i| children.get(i as usize)) {
        activate_button(Some(button), key);
    }
}

fn hit_button(bar: Bar, at: tagPOINT) -> Option<ToolButton> {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let index = bar.hit(at);
    if index < 0 || generation != bars.generation.get() {
        return None;
    }
    let code = bar.command_at(index)?;
    bars.button(code)
        .filter(|btn| btn.generation == generation && btn.bar == bar)
}

fn show_chevron(index: usize, rect: tagRECT) {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let Some(group) = bars.group(index) else {
        return;
    };
    let Some(menu) = ToolMenu::new() else { return };
    for slot in bars.members(&group) {
        let button = slot.borrow().clone();
        if button.key.is_none() {
            continue;
        }
        let active = enabled(button.cmd);
        if !button.current(&bars) {
            return;
        }
        menu.command(button.code, &button.label, active);
    }
    let rect = bars.rebar.get().window().to_screen(rect);
    let cmd = popup(
        menu,
        main_window(),
        tagPOINT {
            x: rect.left,
            y: rect.bottom,
        },
        MenuPlacement::Below,
    );
    if generation != bars.generation.get() {
        return;
    }
    if let Some(button) = bars.button(cmd).filter(|b| b.bar == group.h) {
        if button.family.is_some() {
            family_popup(&button)
        } else if let Some(key) = button.key.as_deref() {
            activate_button(Some(&button), key)
        }
    }
}

/// # Safety
/// WM_NOTIFY supplies a correctly sized notification for the given code.
/// For infotips its output must be writable for cchTextMax units.
#[no_mangle]
pub unsafe extern "C" fn tools_notify(n: *mut tagNMHDR) -> bool {
    if !editor_available() || !accepts_notices() {
        return false;
    }
    let message = ();
    // SAFETY: the caller passes the record of the notification that it is
    // handling, or null. The record outlives this call.
    unsafe { Notice::borrow(&message, n) }.is_some_and(handle_notice)
}

/// Notifications are ignored without toolbars, and while they are built.
fn accepts_notices() -> bool {
    BARS.with(|bars| !bars.rebar.get().is_null() && !bars.busy.get())
}

/// The hint of an action, or empty text.
fn action_hint(tables: Tables<'_>, key: &CStr) -> [u16; 1024] {
    let mut hint = [0; 1024];
    let action = tables.library.field(c"actions").find_id(key);
    write_wide(&mut hint, action.text(c"hint"));
    hint
}

fn hint_of(key: &CStr) -> [u16; 1024] {
    // SAFETY: the closure copies one hint.
    unsafe { read_tables(|tables| action_hint(tables, key)) }.unwrap_or([0; 1024])
}

/// Handle a notification. Who sent it decides what its record holds, so
/// the sender is matched against this module's own controls first. The
/// record of any other sender is never read past its header.
fn handle_notice(notice: Notice<'_>) -> bool {
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || bars.busy.get() {
        return false;
    }
    let (edit_bar, updating) = EDITING.with(|editing| (editing.bar.get(), editing.updating.get()));
    if !edit_bar.is_null() && !updating && notice.from == edit_bar.window() {
        // SAFETY: the sender is the edit toolbar, which this module
        // created as a toolbar control and has not destroyed.
        return edit_notice(unsafe { notice.from_bar() });
    }
    if notice.from == bars.rebar.get().window() {
        // SAFETY: the sender is the rebar that this module created.
        return match unsafe { notice.from_rebar() } {
            RebarNotice::EndDrag => {
                save_positions();
                true
            }
            RebarNotice::Chevron { band, rect } => {
                show_chevron(band as usize, rect);
                true
            }
            RebarNotice::HeightChange => {
                post_main(Posted::Rearrange);
                true
            }
            RebarNotice::Other => false,
        };
    }
    if !bars.owns_bar(notice.from) {
        if notice.code == lent::TBN_HOTITEMCHANGE {
            reset_status();
        }
        return false;
    }
    let from = notice.from;
    let resolve = |id| bars.button(id).filter(|b| b.bar.window() == from);
    // SAFETY: the sender is a toolbar that the current generation created
    // as a toolbar control and still holds buttons for.
    match unsafe { notice.from_bar() } {
        BarNotice::DropDown { item } => {
            if let Some(button) = resolve(item).filter(|b| b.family.is_some()) {
                family_popup(&button);
                return true;
            }
        }
        BarNotice::InfoTip { item, buffer } => {
            let Some(button) = resolve(item) else {
                return false;
            };
            if let Some(buffer) = buffer {
                let text = wide_content(&button.label);
                let fits = text.len().min(buffer.capacity() - 1);
                buffer.store(&text[..fits]);
                return true;
            }
        }
        BarNotice::HotItem { item } => match item.and_then(resolve) {
            None => reset_status(),
            Some(button) => {
                if let Some(key) = button.key.as_deref() {
                    let hint = hint_of(key);
                    show_status(if hint[0] != 0 { &hint } else { &button.label });
                }
            }
        },
        BarNotice::Other => {}
    }
    false
}

/// Return the keyboard to the active view.
fn current_view_focus() {
    if !editor_available() {
        return;
    }
    let active = Window::from_raw(workspace_active());
    if active.is_null() {
        drawing_window().focus();
    } else {
        active.focus();
    }
}

/// # Safety
/// The name is null or terminated, and it stays as it is for the call.
#[no_mangle]
pub unsafe extern "C" fn toolbar_control(name: *mut i8) -> *mut c_void {
    if name.is_null() || !editor_available() {
        return null_mut();
    }
    // SAFETY: the caller's name is terminated and stays as it is for this
    // call.
    let name = unsafe { CStr::from_ptr(name) };
    BARS.with(|bars| bars.control(name)).raw()
}

/// Draw one row of the tool search. The request's fields were copied when
/// it was borrowed, and all row data is pinned before any lookup.
fn search_draw(item: DrawRequest<'_>) -> bool {
    let bars = BARS.with(Rc::clone);
    let Some(search) = SearchControl::get(&bars) else {
        return false;
    };
    if item.kind != 3 || item.window != search.handle.window() || item.state & 4096 != 0 {
        return false;
    }
    let Some(row) = item.row else {
        return false;
    };
    let results = search.results();
    let icons = bars.icons.borrow().clone();
    let px = bars.px.get();
    let action = results.get(row as usize);
    let details = action.map(|a| (a, enabled(command_of(&a.id)), icon_of(&a.id)));
    if !search.matches(&results) {
        return true;
    }
    item.with_canvas(|canvas| {
        let active = item.state & 1 != 0 && !results.is_empty();
        canvas.fill(
            item.rect,
            if active {
                ui_colors().pressed
            } else {
                ui_colors().field
            },
        );
        // SAFETY: the editor retains its UI font through this synchronous
        // paint. Restoring the saved DC deselects the font on all exits.
        unsafe { canvas.transparent_font(app().font.get()) };
        let mut r = item.rect;
        r.left += ui_px(6);
        r.right -= ui_px(6);
        let muted = ui_colors().muted;
        if let Some((action, available, index)) = details {
            if let Some(list) = icons.as_ref() {
                list.draw(
                    canvas,
                    index,
                    tagPOINT {
                        x: r.left,
                        y: (r.top + r.bottom - px) / 2,
                    },
                    if available {
                        ImageStyle::Transparent
                    } else {
                        ImageStyle::Dimmed
                    },
                );
            }
            r.left += px + ui_px(8);
            let mut name = [0; 512];
            let mut path = [0; 512];
            let mut key = [0; 96];
            write_wide(&mut name, &action.name);
            write_wide(&mut path, &action.path);
            write_wide(&mut key, &action.key);
            if key[0] != 0 {
                canvas.label(r, muted, &key, LabelAlignment::Right, true);
                if let Some(size) = canvas.measure_label(query_text(&key)) {
                    r.right -= size.cx + ui_px(10);
                }
            }
            if path[0] != 0 {
                let mut p = r;
                p.top = (r.top + r.bottom) / 2;
                r.bottom = p.top;
                canvas.label(p, muted, &path, LabelAlignment::Left, true);
            }
            let ink = if available { ui_colors().text } else { muted };
            canvas.label(r, ink, &name, LabelAlignment::Left, true);
        } else if results.is_empty() && row == 0 {
            canvas.label(
                r,
                muted,
                wide_str!("No tools found"),
                LabelAlignment::Left,
                true,
            );
        }
    })
    .is_some()
}

/// Search results outlive the query callback that collected them. Keep
/// identifiers and display strings independent of the current catalog.
struct ToolResult {
    id: CString,
    name: CString,
    path: CString,
    hint: CString,
    key: CString,
}

fn tool_results(query: &[u16], keys: ShortcutMap<'_>) -> Rc<[ToolResult]> {
    let actions = keys.library.field(c"actions");
    matching_tools(query, keys.library, TOOL_MATCH_LIMIT as usize)
        .into_iter()
        .map(|index| {
            let a = actions.at(index);
            ToolResult {
                id: a.id().to_owned(),
                name: search_label(a).to_owned(),
                path: a.text(c"path").to_owned(),
                hint: a.text(c"hint").to_owned(),
                key: keys.caption(a).to_owned(),
            }
        })
        .collect()
}

fn query_text(query: &[u16]) -> &[u16] {
    &query[..query.iter().position(|&c| c == 0).unwrap_or(query.len())]
}

fn matching_index(current: i32, down: bool, rows: usize) -> Option<i32> {
    let count = i32::try_from(rows).ok().filter(|n| *n != 0)?;
    let shift = if down { 1 } else { -1 };
    Some((current.clamp(0, count - 1) + shift).rem_euclid(count))
}

/// One toolbar generation owns the combo. A send can rebuild it and
/// Windows may immediately reuse both window handles.
#[derive(Copy, Clone)]
struct SearchControl<'a> {
    bars: &'a Toolbars,
    generation: u64,
    rebar: Rebar,
    handle: Combo,
}

impl<'a> SearchControl<'a> {
    fn get(bars: &'a Toolbars) -> Option<Self> {
        let rebar = bars.rebar.get();
        let handle = bars.search.get();
        (!handle.is_null() && !rebar.is_null()).then_some(Self {
            bars,
            generation: bars.generation.get(),
            rebar,
            handle,
        })
    }
    fn current(self) -> bool {
        self.bars.generation.get() == self.generation
            && self.bars.rebar.get() == self.rebar
            && self.bars.search.get() == self.handle
    }
    fn results(self) -> Rc<[ToolResult]> {
        self.bars.results.borrow().clone()
    }
    fn matches(self, rows: &Rc<[ToolResult]>) -> bool {
        self.current() && Rc::ptr_eq(rows, &self.bars.results.borrow())
    }

    // Every request below goes to the combo box only while it is still the
    // search field of this generation. Each one can run code that replaces
    // the toolbars, so the check is repeated before the next.
    fn select(self, range: u32) {
        if self.current() {
            self.handle.ask(ComboAsk::SelectRange(range));
        }
    }
    fn restore(self, range: u32) {
        if !self.current() {
            return;
        }
        let rows = self.results();
        let mut query = self.bars.query.get();
        query[255] = 0;
        self.handle.window().set_text(&query);
        if self.matches(&rows) {
            self.select(range);
        }
    }
    fn step(self, down: bool) {
        let rows = self.results();
        if rows.is_empty() || !self.current() {
            return;
        }
        if self.handle.window().visible()
            && self.handle.ask(ComboAsk::ListShown) == 0
            && self.matches(&rows)
        {
            self.handle.ask(ComboAsk::ShowList(true));
        }
        if self.matches(&rows) {
            if let Some(next) = matching_index(self.bars.highlight.get(), down, rows.len()) {
                self.highlight(next);
            }
        }
    }
    fn highlight(self, index: i32) {
        let rows = self.results();
        let Some(action) = rows.get(index as usize) else {
            return;
        };
        if !self.current() {
            return;
        }
        self.bars.highlight.set(index);
        let live = || self.matches(&rows) && self.bars.highlight.get() == index;
        if let Some(list) = self.handle.list().filter(|_| live()) {
            list.highlight(index);
        }
        if !live() {
            return;
        }
        let mut hint = [0u16; 1024];
        write_wide(
            &mut hint,
            if action.hint.is_empty() {
                &action.name
            } else {
                &action.hint
            },
        );
        show_status(&hint);
    }
    fn clear(self) {
        if !self.current() {
            return;
        }
        let editing = TemporaryCell::new(&self.bars.editing, true);
        self.bars.query.set([0; 256]);
        let empty = Rc::default();
        self.bars.results.replace(Rc::clone(&empty));
        self.bars.highlight.set(0);
        self.handle.ask(ComboAsk::ShowList(false));
        if self.matches(&empty) {
            self.handle.ask(ComboAsk::ClearRows);
        }
        if self.matches(&empty) {
            self.handle.window().set_text(wide_str!(""));
        }
        std::mem::drop(editing);
        if self.matches(&empty) {
            current_view_focus();
        }
        if self.matches(&empty) {
            reset_status();
        }
    }

    fn choose(self, index: i32) {
        // Keep the accepted command alive even if clearing the field
        // rebuilds the toolbar before the command is posted.
        let rows = self.results();
        let Some(action) = rows.get(index as usize) else {
            return;
        };
        if !self.current() {
            return;
        }
        let command = command_of(&action.id);
        let available = enabled(command);
        if !self.matches(&rows) {
            return;
        }
        if !available {
            let mut label = [0u16; 512];
            write_wide(&mut label, &action.name);
            let mut message = query_text(&label).to_vec();
            message.extend_from_slice(wide_str!(" is not available right now."));
            show_status(&message);
            return;
        }
        self.clear();
        activate_button(None, &action.id);
    }
}

/// The text of one search result in the list of the combo box.
fn result_row(item: &ToolResult) -> [u16; 1024] {
    let line = joined_label(&[&item.name, c"      ", &item.path, c"     ", &item.key]);
    let mut label = [0; 1024];
    write_wide(&mut label, &line);
    label
}

fn list_matches(search: SearchControl<'_>) {
    let bars = search.bars;
    let field = search.handle;
    if bars.editing.get() || !search.current() {
        return;
    }
    let initial = search.results();
    let _editing = TemporaryCell::new(&bars.editing, true);
    let query: [u16; 256] = field.window().text();
    if !search.matches(&initial) {
        return;
    }
    let range = field.ask(ComboAsk::EditRange) as u32;
    if !search.matches(&initial) {
        return;
    }
    let line = query_text(&query);
    let has_query = line.iter().any(|&c| !search_space(c));
    // SAFETY: the closure ranks the catalog's actions and copies the best
    // ones. It sends nothing.
    let results: Rc<[ToolResult]> =
        unsafe { read_tables(|tables| tool_results(line, tables.keys())) }.unwrap_or_default();
    bars.query.set(query);
    bars.results.replace(results.clone());
    bars.highlight.set(0);
    let live = || search.matches(&results);
    field.ask(ComboAsk::ClearRows);
    for item in results.iter() {
        if !live() {
            return;
        }
        field.add_row(&result_row(item));
    }
    if !live() {
        return;
    }
    if results.is_empty() && has_query {
        field.add_row(wide_str!("No tools found"));
    }
    if live() && field.window().visible() {
        field.ask(ComboAsk::ShowList(has_query));
    }
    if !live() {
        return;
    }
    search.restore(range);
    if !live() {
        return;
    }
    if results.is_empty() {
        reset_status();
    } else {
        search.highlight(0);
    }
}

/// # Safety
/// Use the search control attached to the editor's live toolbar.
#[no_mangle]
pub unsafe extern "C" fn tools_focus_search() -> bool {
    focus_search()
}

fn focus_search() -> bool {
    if !on_editor_thread() {
        return false;
    }
    let bars = BARS.with(Rc::clone);
    let Some(search) = SearchControl::get(&bars) else {
        return false;
    };
    if !search.handle.window().visible() {
        return false;
    }
    search.handle.window().focus();
    search.select(0xffff0000);
    search.current()
}

/// # Safety
/// A non-null pointer must identify a readable message from the editor
/// queue with its native payload live for the duration of dispatch.
#[no_mangle]
pub unsafe extern "C" fn tools_input(m: *mut tagMSG) -> bool {
    if m.is_null() || !on_editor_thread() {
        return false;
    }
    // SAFETY: the caller's message is readable. It is copied as a whole,
    // whatever its alignment, and every field of a queued message is set.
    let event = unsafe { m.read_unaligned() };
    // SAFETY: the caller took the message from the editor's queue, and
    // its payload stays valid until this returns.
    unsafe { route_toolbar_input(event) }
}

/// Let the view shortcuts have a key first.
fn view_key(key: i32, ctrl: bool, shift: bool, alt: bool) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: this is the thread that owns the commands and the views,
    // and the call takes numbers only. No borrow of this module is held.
    unsafe { view_shortcut(key, ctrl, shift, alt) }
}

/// What became of a message that was on its way to a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyFate {
    /// It is not a key press inside the toolbars.
    Unclaimed,
    Handled,
    /// The focused control must still get it.
    ForControl,
}

/// Give a key press inside the toolbars to the view shortcuts, to the
/// tool search or back to the drawing.
fn route_key(message: u32, target: Window, key: u64) -> KeyFate {
    if !on_editor_thread() || message != 256 || target.is_null() {
        return KeyFate::Unclaimed;
    }
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let rebar = bars.rebar.get();
    if rebar.is_null() || !rebar.window().contains(target) {
        return KeyFate::Unclaimed;
    }
    let ctrl = GetKeyState(17) < 0;
    if view_key(key as i32, ctrl, GetKeyState(16) < 0, GetKeyState(18) < 0)
        || generation != bars.generation.get()
        || rebar != bars.rebar.get()
        || !rebar.window().contains(target)
    {
        return KeyFate::Handled;
    }
    let search = SearchControl::get(&bars)
        .filter(|s| target == s.handle.window() || s.handle.window().contains(target));
    match (key_route(key, ctrl, search.is_some()), search) {
        (KeyRoute::Search(key), Some(search)) => match key {
            SearchKey::Step { down } => search.step(down),
            SearchKey::Accept => search.choose(bars.highlight.get()),
            SearchKey::Cancel => search.clear(),
            SearchKey::SelectAll => search.select(0xffff0000),
        },
        (KeyRoute::LeaveToView, _) => current_view_focus(),
        _ => return KeyFate::ForControl,
    }
    KeyFate::Handled
}

/// # Safety
/// The editor thread provides a queued message. Its payload is valid
/// until the last synchronous dispatch returns.
pub unsafe fn route_toolbar_input(mut event: tagMSG) -> bool {
    let fate = route_key(event.message, Window::from_raw(event.hwnd), event.wParam);
    if fate == KeyFate::ForControl {
        // SAFETY: the caller's queued key message is copied into this
        // local, and its payload stays valid while the focused control
        // handles it.
        unsafe {
            TranslateMessage(&raw mut event);
            DispatchMessageW(&raw mut event);
        }
    }
    fate != KeyFate::Unclaimed
}

fn set_floor(index: i32) {
    if editor_available() {
        // SAFETY: the host's function takes one number on the editor
        // thread. No borrow of this module is held across it.
        unsafe { change_floor(index) };
    }
}

fn select_view(index: i32) {
    if editor_available() {
        // SAFETY: the editor thread owns the drawing and the view
        // controls, and the call takes one number.
        unsafe { view_select(index) };
    }
}

/// Whether the plan has this layer set and shows another one.
fn layer_set_inactive(index: i32) -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: the editor thread owns the plan, which is live or null.
    // Nothing here sends a message, and the borrow ends with this call.
    let plan = unsafe { PlanRef::from_raw(plan()) };
    let set = plan.field(c"layerSets").at(index);
    !set.is_null() && !plan.is(c"activeLayerSet", set.id())
}

fn field_action(btn: &ToolButton, notice: FieldNotice) -> bool {
    let bars = BARS.with(Rc::clone);
    if bars.busy.get() || bars.editing.get() {
        return false;
    }
    if let Some(search) =
        SearchControl::get(&bars).filter(|s| btn.field == s.handle && btn.current(&bars))
    {
        if notice == FieldNotice::Edited
            || (notice == FieldNotice::Focused && bars.query.get()[0] != 0)
        {
            list_matches(search);
        }
        if notice == FieldNotice::Accepted {
            let rows = search.results();
            let index = btn.field.ask(ComboAsk::CurrentRow) as i32;
            if btn.current(&bars) && search.matches(&rows) {
                search.choose(index);
            }
        }
        if notice == FieldNotice::Closed && bars.query.get()[0] != 0 {
            let _editing = TemporaryCell::new(&bars.editing, true);
            let n = query_text(&bars.query.get()).len() as u32;
            search.restore(n | (n << 16));
        }
        if notice == FieldNotice::Unfocused {
            reset_status();
        }
    } else if notice == FieldNotice::Accepted || notice == FieldNotice::Changed {
        let index = btn.field.ask(ComboAsk::CurrentRow) as i32;
        if index < 0 || !btn.current(&bars) {
            return true;
        }
        match btn.control.as_deref().map(CStr::to_bytes) {
            Some(b"floor") => {
                if index != app().level.get() {
                    set_floor(index);
                }
            }
            Some(b"viewTab") => {
                let tabs = Tabs::host();
                let active = if tabs.is_null() {
                    -1
                } else {
                    tabs.current() as i32
                };
                if index != active && btn.current(&bars) {
                    select_view(index);
                }
            }
            Some(b"planView") => {
                if layer_set_inactive(index) {
                    run_toolbar(LAYER_SETS + index);
                }
            }
            _ => {}
        }
    }
    true
}

/// The timer that turns a held press on a family button into its menu.
const HOLD_TIMER: u64 = 9447;

fn cancel_hold(bars: &Toolbars, window: Window) {
    window.stop_timer(HOLD_TIMER);
    bars.holding.set(0);
}

/// Whether a message reached a window that the toolbars no longer use.
fn stale(bars: &Toolbars, tag: Subclass, window: Window) -> bool {
    match tag {
        Subclass::Bar { generation } => generation != bars.generation.get(),
        Subclass::Frame => window != bars.rebar.get().window() && window != bars.parent.get(),
        Subclass::Unknown => false,
    }
}

/// Handle a message that lends no record. None passes the message on.
fn bar_event(window: Window, tag: Subclass, message: BarMessage) -> Option<i64> {
    let bars = BARS.with(Rc::clone);
    match message {
        BarMessage::Context { x, y } => {
            bar_context(window, tagPOINT { x, y });
            return Some(0);
        }
        BarMessage::Command { id, notice, source } => {
            if let Some(btn) = bars.button(id) {
                if !btn.field.is_null() && source == btn.field.window() {
                    field_action(&btn, FieldNotice::decode(notice));
                } else if btn.field.is_null() && !bars.busy.get() && source == btn.bar.window() {
                    run_command(btn.code);
                }
                return Some(0);
            }
        }
        _ => {}
    }
    let Subclass::Bar { generation } = tag else {
        return None;
    };
    if generation != bars.generation.get() {
        return None;
    }
    // SAFETY: only a toolbar that this module has just created is given
    // this tag, and the tag still names the current generation. So the
    // window is that toolbar, or it is gone.
    let bar = unsafe { Bar::assume(window) };
    bar_input(&bars, bar, generation, message)
}

/// The mouse on one toolbar. A press that is held on a family button opens
/// the family's menu, and a double click opens its defaults.
fn bar_input(bars: &Toolbars, bar: Bar, generation: u64, message: BarMessage) -> Option<i64> {
    let window = bar.window();
    if let BarMessage::Press { x, y, double } = message {
        let hit = hit_button(bar, tagPOINT { x, y });
        if generation != bars.generation.get() {
            return Some(0);
        }
        bars.pressed.set(false);
        cancel_hold(bars, window);
        if let Some(btn) = hit.filter(|b| b.family.is_some()) {
            if double {
                button_defaults(&btn);
                return Some(0);
            }
            if bars.dropdown.get() {
                bars.holding.set(btn.code);
                window.start_timer(HOLD_TIMER, 350);
                window.track_leave();
            }
        }
    }
    if message == BarMessage::CancelMode && native::capture() == window && !bars.pressed.get() {
        bars.pressed.set(true);
        bar.ask(BarAsk::ReleaseOutside);
        bars.pressed.set(false);
    }
    if message == BarMessage::Timer(HOLD_TIMER) && bars.holding.get() != 0 {
        let button = bars.button(bars.holding.get());
        cancel_hold(bars, window);
        if let Some(btn) = button.filter(|btn| btn.bar == bar && native::capture() == window) {
            bar.ask(BarAsk::CancelMode);
            family_popup(&btn);
        }
        return Some(0);
    }
    if message.ends_hold() && bars.holding.get() != 0 {
        cancel_hold(bars, window);
    }
    None
}

/// # Safety
/// Windows calls this as the subclass procedure of a window that this
/// module tagged, on the thread that owns the window, with the parameters
/// of one message. A WM_DRAWITEM or WM_NOTIFY message lends its record
/// until the procedure returns.
unsafe extern "C" fn toolbar_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let scope = ();
    // SAFETY: these are the parameters of the message that Windows is
    // delivering. A record that it lends, with its device context, stays
    // valid until this procedure returns, and the scope ends before that.
    let lent = unsafe { LentMessage::new(&scope, BarMessage::decode(msg, wp, lp)) };
    match handle_message(Window::from_raw(h), Subclass::decode(sid, data), lent) {
        Some(reply) => reply,
        // SAFETY: Windows called this procedure from the subclass chain of
        // this window. The same parameters go on to the next procedure.
        None => unsafe { DefSubclassProc(h, msg, wp, lp) },
    }
}

/// Handle one message to a window of this module. None passes it on to
/// the window's own procedure. A lent record is followed only once the
/// message is known to be for the current toolbars.
fn handle_message(window: Window, tag: Subclass, lent: LentMessage<'_>) -> Option<i64> {
    if !editor_available() || BARS.with(|bars| stale(bars, tag, window)) {
        return None;
    }
    match lent.message() {
        BarMessage::Draw(_) => lent.draw().is_some_and(search_draw).then_some(1),
        BarMessage::Notify(_) => {
            (accepts_notices() && lent.notice().is_some_and(handle_notice)).then_some(0)
        }
        message => bar_event(window, tag, message),
    }
}

fn create_combo(bars: &Toolbars, btn: &ToolButton, width: i32) -> Combo {
    let search = btn.control.as_deref() == Some(c"search");
    let field = native::combo(btn.bar, btn.code, width, ui_px(310), search);
    if field.is_null() {
        return field;
    }
    field.ask(ComboAsk::Font(app().font.get() as usize));
    if search {
        bars.search.set(field);
        field.ask(ComboAsk::RowHeight(ui_px(40).max(bars.px.get() + ui_px(4))));
        field.ask(ComboAsk::TextLimit(255));
        field.cue(wide_str!("Tool Search"));
    }
    field.ask(ComboAsk::ListWidth(ui_px(if search { 480 } else { 300 })));
    field
}

/// What a button shows for the tool that is active now.
struct ButtonFace {
    /// The key, if another tool of the family has become the active one.
    key: Option<Rc<CStr>>,
    cmd: i32,
    /// The icon, if it has to change.
    icon: Option<i32>,
    label: [u16; 512],
}

fn button_face(tables: Tables<'_>, button: &ToolButton, key: &CStr, active: i32) -> ButtonFace {
    let Tables { library, prefs } = tables;
    let selected = if button.family.is_some() {
        active_child(button.family_view(), library, prefs, active)
    } else {
        key
    };
    let cmd = toolbar_command(library, selected);
    ButtonFace {
        key: (selected != key).then(|| Rc::from(selected)),
        cmd,
        icon: (cmd != button.cmd || selected != key).then(|| icon_number(library, selected)),
        label: full_label(tables.keys(), selected, true),
    }
}

/// The two state bits of a toolbar button that this module controls.
fn button_state(enabled: bool, checked: bool) -> i32 {
    4 * i32::from(enabled) | i32::from(checked)
}

fn update_button(bars: &Toolbars, index: usize, mut button: ToolButton) {
    let Some(key) = button.key.clone() else {
        return;
    };
    if !button.field.is_null() || !button.current(bars) {
        return;
    }
    let generation = bars.generation.get();
    let Some(slot) = bars.buttons.get(index) else {
        return;
    };
    let bar = button.bar;
    let code = button.code;
    let current = || generation == bars.generation.get() && slot.borrow().bar == bar;
    let active = active_tool();
    // SAFETY: the closure reads the catalog and the preferences and copies
    // the button's new face. Nothing is sent until the read has ended.
    let face = unsafe { read_tables(|tables| button_face(tables, &button, &key, active)) };
    let Some(face) = face else {
        return;
    };
    if let Some(key) = face.key {
        button.key = Some(key);
    }
    button.cmd = face.cmd;
    button.label = face.label;
    if !current() {
        return;
    }
    slot.replace(button);
    let state = button_state(enabled(face.cmd), checked(face.cmd));
    if !current() {
        return;
    }
    // Stop if any of the sends replaced this generation of buttons.
    let old = bar.ask(BarAsk::State(code)) as i32;
    if current() && old & 5 != state {
        bar.ask(BarAsk::SetState(code, state));
    }
    if let Some(icon) = face.icon.filter(|_| current()) {
        bar.ask(BarAsk::Image(code, icon));
    }
}

fn button_data(
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
    item: PlanRef<'_>,
    active: i32,
    view: i32,
) -> Option<ToolButton> {
    let mut button = ToolButton::default();
    if !item.field(c"control").is_null() {
        button.control = Some(Rc::from(item.text(c"control")));
        return Some(button);
    }
    let family = library
        .property(c"toolbars.families")
        .children()
        .find(|f| f.is(c"family", item.text(c"family")));
    let key = if let Some(family) = family {
        button.family = family.duplicate().map(Rc::new);
        active_child(family, library, prefs, active)
    } else {
        item.as_text()
    };
    button.cmd = toolbar_command(library, key);
    if button.cmd == 0 {
        return None;
    }
    button.key = Some(Rc::from(key));
    button.label = full_label(ShortcutMap::new(library, prefs, view), key, true);
    button.native_label = Some(Rc::new(button.label));
    Some(button)
}

/// The width of the control that a toolbar item names.
fn control_width(control: &CStr) -> i32 {
    ui_px(match control.to_bytes() {
        b"floor" => 116,
        b"search" => 168,
        _ => 142,
    })
}

/// A new button for a toolbar item, with the number of its icon. There
/// is none for an item that names no command.
fn button_parts(
    tables: Tables<'_>,
    item: PlanRef<'_>,
    active: i32,
    view: i32,
) -> Option<(ToolButton, Option<i32>)> {
    let button = button_data(tables.library, tables.prefs, item, active, view)?;
    let icon = button
        .key
        .as_deref()
        .map(|key| icon_number(tables.library, key));
    Some((button, icon))
}

fn make_button(bar: Bar, item: PlanRef<'_>) {
    let bars = BARS.with(Rc::clone);
    let index = bars.n.get();
    let Some(slot) = bars.buttons.get(index as usize) else {
        return;
    };
    let generation = bars.generation.get();
    let current = || generation == bars.generation.get() && index == bars.n.get();
    let active = active_tool();
    let view = shortcut_context();
    // SAFETY: the closure reads the catalog and the preferences and copies
    // what the button needs. Nothing is sent until the read has ended.
    let made = unsafe { read_tables(|tables| button_parts(tables, item, active, view)) };
    let Some((mut btn, icon)) = made.flatten() else {
        return;
    };
    btn.code = 8700 + index;
    btn.generation = generation;
    btn.bar = bar;
    btn.index = bar.ask(BarAsk::ButtonCount) as i32;
    if !current() {
        return;
    }
    let width = btn.control.as_deref().map(control_width);
    if let Some(width) = width {
        btn.field = create_combo(&bars, &btn, width);
        if !current() || btn.field.is_null() {
            return;
        }
    }
    slot.replace(btn.clone());
    bars.n.set(index + 1);
    let added = match (width, icon, btn.native_label.as_ref()) {
        (Some(width), ..) => bar.add(NativeButton::Field {
            code: btn.code,
            width: width + ui_px(4),
        }),
        (None, Some(icon), Some(label)) => {
            let drop = btn.family.is_some() && bars.dropdown.get();
            // SAFETY: the label is a shared allocation that never moves.
            // The slot published above holds it until this toolbar has
            // been destroyed, and this local holds it until then if the
            // slot is rolled back.
            unsafe { bar.add_labeled(btn.code, icon, drop, label) }
        }
        _ => bar.add(NativeButton::Bare { code: btn.code }),
    };
    if !added && btn.current(&bars) {
        bars.n.set(index);
        slot.take();
        if !btn.field.is_null() {
            if bars.search.get() == btn.field {
                bars.search.set(Combo::default());
            }
            btn.field.window().destroy();
        }
    }
}

/// Where a control sits in the room that its toolbar keeps for it: the
/// left edge, the top edge and the width.
fn field_place(room: tagRECT) -> (i32, i32, i32) {
    let width = ui_px(8).max(room.right - room.left - ui_px(4));
    let offset = 0.max((room.bottom - room.top - ui_px(24)) / 2);
    (room.left + ui_px(2), room.top + offset, width)
}

fn align_fields(bars: &Toolbars, group: &ToolGroup) {
    for slot in bars.members(group) {
        let btn = slot.borrow().clone();
        if btn.field.is_null() {
            continue;
        }
        let (found, room) = btn.bar.item_rect(i64::from(btn.index));
        if found && btn.current(bars) {
            let (x, y, width) = field_place(room);
            btn.field.window().set_bounds(x, y, width, ui_px(310));
        }
        if !btn.current(bars) {
            return;
        }
    }
}

/// A toolbar child belongs to the rebar only after RB_INSERTBAND
/// succeeds. Until then, release it on any interrupted setup and only
/// roll back buttons belonging to the same generation.
struct PendingBand<'a> {
    bars: &'a Toolbars,
    generation: u64,
    number: i32,
    start: i32,
    bar: Bar,
    installed: bool,
    icons: Option<Rc<ControlImages>>,
}

impl PendingBand<'_> {
    fn same_slot(&self) -> bool {
        self.generation == self.bars.generation.get() && self.number == self.bars.ng.get()
    }
    fn owns_window(&self) -> bool {
        Subclass::bar_generation(self.bar.window()) == Some(self.generation)
    }
    fn current(&self) -> bool {
        self.same_slot() && self.owns_window()
    }
}
impl Drop for PendingBand<'_> {
    fn drop(&mut self) {
        if self.installed {
            return;
        }
        if self.owns_window() {
            // This editor thread still owns the provisional child.
            self.bar.window().destroy();
        }
        if self.same_slot() {
            let end = self.bars.n.replace(self.start);
            for index in self.start..end {
                if let Some(slot) = self.bars.buttons.get(index as usize) {
                    let button = slot.take();
                    if !button.field.is_null() && self.bars.search.get() == button.field {
                        self.bars.search.set(Combo::default());
                    }
                }
            }
        }
    }
}

/// The sizes that the rebar keeps for one toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BandSize {
    min_width: i32,
    height: i32,
    width: i32,
    ideal: i32,
}

/// A toolbar with a control keeps its full width. One with only buttons
/// can shrink to two of them, and the rest moves to the chevron menu.
fn band_size(measured: tagSIZE, field: bool, px: i32) -> BandSize {
    let width = ui_px(24).max(measured.cx);
    BandSize {
        min_width: if field {
            width
        } else {
            width.min(2 * (px + ui_px(8)))
        },
        height: ui_px(26).max(measured.cy),
        width: width + ui_px(13),
        ideal: width,
    }
}

/// Apply the editor's theme to one of this module's windows.
fn theme_window(window: Window) {
    if editor_available() {
        // SAFETY: the call takes a window handle on the editor thread and
        // ignores null. Windows rejects a handle that names no window.
        unsafe { theme_control(window.raw()) };
    }
}

fn apply_theme(window: Window) {
    if editor_available() {
        // SAFETY: as for theme_window.
        unsafe { theme_apply(window.raw()) };
    }
}

fn add_section(spec: PlanRef<'_>, first: bool) {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let number = bars.ng.get();
    let Some(slot) = bars.groups.get(number as usize) else {
        return;
    };
    let bar = native::toolbar(
        bars.rebar.get().window(),
        wide_str!(""),
        i64::from(8700 + 160 + number),
        true,
    );
    if bar.is_null() {
        return;
    }
    if generation != bars.generation.get()
        || bars.ng.get() != number
        || !(Subclass::Bar { generation }).attach(bar.window())
    {
        // This new window has not yet been handed to the rebar.
        bar.window().destroy();
        return;
    }
    let start = bars.n.get();
    let mut pending = PendingBand {
        bars: &bars,
        generation,
        number,
        start,
        bar,
        installed: false,
        icons: bars.icons.borrow().clone(),
    };
    let current = || pending.current();
    // SAFETY: the list is the one that this generation of toolbars holds.
    // The pending band keeps it while the toolbar is provisional, and
    // clearing the bands destroys every toolbar before releasing it.
    if !unsafe { setup_bar(bar, bars.px.get(), pending.icons.as_deref(), current) } {
        return;
    }
    for item in spec.field(c"items").children() {
        if !current() {
            return;
        }
        make_button(bar, item);
    }
    if !current() {
        return;
    }
    let group = ToolGroup {
        h: bar,
        key: spec.id().to_owned(),
        first: start,
        count: bars.n.get() - start,
    };
    if group.count == 0 {
        bar.window().destroy();
        return;
    }
    let measured = bar.ideal_size();
    if !current() {
        return;
    }
    let field = bars
        .members(&group)
        .iter()
        .any(|btn| !btn.borrow().field.is_null());
    let size = band_size(measured, field, bars.px.get());
    let added = bars.rebar.get().insert(Band {
        first,
        ink: ui_colors().text,
        back: ui_colors().chrome,
        child: bar,
        min_width: size.min_width,
        min_height: size.height,
        width: size.width,
        id: number,
        ideal: size.ideal,
    });
    if !current() {
        return;
    }
    if !added {
        return;
    }
    pending.installed = true;
    slot.replace(group.clone());
    bars.ng.set(number + 1);
    align_fields(&bars, &group);
    if generation == bars.generation.get() {
        theme_window(bar.window());
    }
}

const SELECTOR_LIMIT: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selector {
    Floor,
    Layer,
    View,
}

#[derive(Default)]
struct SelectorRows {
    names: Vec<Box<[u16]>>,
    selected: i32,
}

impl SelectorRows {
    fn push(&mut self, title: &[u16]) {
        let mut row = wide_content(title).to_vec();
        row.push(0);
        self.names.push(row.into_boxed_slice());
    }

    fn from_plan(plan: PlanRef<'_>, kind: Selector, floor: i32) -> Self {
        let levels = kind == Selector::Floor;
        let list = plan.field(if levels { c"levels" } else { c"layerSets" });
        let mut rows = Self {
            names: Vec::new(),
            selected: if levels { floor } else { -1 },
        };
        for (index, item) in list.children().take(SELECTOR_LIMIT).enumerate() {
            let mut title = [0; 640];
            let name = item.text(c"name");
            let bytes = name.to_bytes();
            if !levels && plan.is(c"activeLayerSet", item.id()) {
                rows.selected = index as i32;
            }
            if !levels && !bytes[bytes.len().saturating_sub(4)..].eq_ignore_ascii_case(b"view") {
                write_suffixed_label(&mut title, name, " View");
            } else {
                write_wide(&mut title, name);
            }
            rows.push(&title);
        }
        rows
    }
}

fn selector_kind(control: &CStr) -> Selector {
    match control.to_bytes() {
        b"viewTab" => Selector::View,
        b"floor" => Selector::Floor,
        _ => Selector::Layer,
    }
}

/// The controls are recreated together. Keep no reference to a button or
/// editor row across a window message. A new generation invalidates even
/// a matching handle if Windows has recycled its value.
struct SelectorControl<'a> {
    bars: &'a Toolbars,
    generation: u64,
    index: usize,
    field: Combo,
}

impl SelectorControl<'_> {
    fn current(&self) -> bool {
        self.bars.generation.get() == self.generation
            && self
                .bars
                .buttons
                .get(self.index)
                .is_some_and(|slot| slot.borrow().field == self.field)
            && self.index < self.bars.n.get().max(0) as usize
    }

    /// Ask the combo box, unless it has been replaced. There is no reply
    /// if the request itself replaced it.
    fn ask(&self, request: ComboAsk) -> Option<i32> {
        if !self.current() {
            return None;
        }
        let reply = self.field.ask(request);
        self.current().then_some(reply as i32)
    }

    /// Insert a row under the same rule.
    fn insert(&self, index: usize, label: &[u16]) -> Option<i32> {
        if !self.current() {
            return None;
        }
        let reply = self.field.insert_row(index, label);
        self.current().then_some(reply as i32)
    }

    fn tab_rows(&self) -> Option<SelectorRows> {
        let tabs = Tabs::host();
        let mut rows = SelectorRows {
            names: Vec::new(),
            selected: -1,
        };
        if tabs.is_null() {
            return Some(rows);
        }
        let valid = || self.current() && tabs == Tabs::host();
        let count = tabs.count().clamp(0, SELECTOR_LIMIT as i64);
        if !valid() {
            return None;
        }
        rows.selected = tabs.current() as i32;
        if !valid() {
            return None;
        }
        for i in 0..count {
            let title = tabs.title(i);
            if !valid() {
                return None;
            }
            rows.push(&title);
        }
        Some(rows)
    }

    /// The previous text was inserted by this control. Compare the owned
    /// rows instead of asking a combo box to write a string of unknown size.
    fn apply(&self, rows: SelectorRows) -> Option<()> {
        let count = usize::try_from(self.ask(ComboAsk::RowCount)?).ok()?;
        let previous = self.bars.selectors.borrow_mut().remove(&self.index);
        let previous = previous.filter(|prior| prior.names.len() == count);
        let n = rows.names.len();
        for i in (n..count).rev() {
            if self.ask(ComboAsk::DeleteRow(i as u64))? < 0 {
                return None;
            }
        }
        for (i, label) in rows.names.iter().enumerate() {
            if i < count {
                if previous
                    .as_ref()
                    .is_some_and(|prior| prior.names[i] == *label)
                {
                    continue;
                }
                if self.ask(ComboAsk::DeleteRow(i as u64))? < 0 {
                    return None;
                }
            }
            if self.insert(i, label)? < 0 {
                return None;
            }
        }
        if rows.selected != self.ask(ComboAsk::CurrentRow)? {
            self.ask(ComboAsk::SelectRow(rows.selected))?;
        }
        // The last request confirmed that the control is still current.
        self.field.window().enable(n != 0);
        if self.current() {
            self.bars.selectors.borrow_mut().insert(self.index, rows);
        }
        Some(())
    }
}

/// The floors or the layer sets of the plan, as owned rows.
fn plan_rows(kind: Selector) -> Option<SelectorRows> {
    if !editor_available() {
        return None;
    }
    let floor = app().level.get();
    // SAFETY: the editor thread owns the plan, which is live or null. No
    // message is sent while it is borrowed, and the rows are copies.
    let plan = unsafe { PlanRef::from_raw(plan()) };
    Some(SelectorRows::from_plan(plan, kind, floor))
}

fn update_selector(bars: &Toolbars, index: usize, button: ToolButton) {
    if button.field.is_null() || button.field == bars.search.get() {
        return;
    }
    let Some(key) = button.control.as_deref() else {
        return;
    };
    let kind = selector_kind(key);
    let control = SelectorControl {
        bars,
        index,
        field: button.field,
        generation: bars.generation.get(),
    };
    if control.ask(ComboAsk::ListShown) != Some(0) {
        return;
    }
    let rows = if kind == Selector::View {
        control.tab_rows()
    } else {
        plan_rows(kind)
    };
    if let Some(rows) = rows {
        control.apply(rows);
    }
}

fn clear_bands() {
    let bars = BARS.with(Rc::clone);
    bars.invalidate_selectors();
    let generation = bars.generation.get();
    let current = || generation == bars.generation.get();
    let editing = EDITING.with(Rc::clone);
    let rebar = bars.rebar.get();
    if !rebar.is_null() {
        let count = rebar.ask(RebarAsk::BandCount);
        for i in (0..count).rev() {
            if !current() {
                return;
            }
            rebar.ask(RebarAsk::DeleteBand(i));
        }
        for slot in bars.groups.iter().take(bars.ng.get().max(0) as usize) {
            if !current() {
                return;
            }
            let bar = slot.borrow().h;
            if !bar.is_null() {
                bar.window().destroy();
            }
        }
    }
    if !current() {
        return;
    }
    let edit_bar = editing.bar.get();
    if !edit_bar.is_null() {
        edit_bar.ask(BarAsk::NoImages);
    }
    if !current() {
        return;
    }
    // Release button text only after its native toolbar has gone.
    for slot in &bars.buttons {
        slot.take();
    }
    for slot in &bars.groups {
        slot.take();
    }
    bars.icons.take();
    bars.ng.set(0);
    bars.n.set(0);
    bars.holding.set(0);
    bars.results.replace(Rc::default());
    bars.highlight.set(0);
    bars.search.set(Combo::default());
    bars.query.set([0; 256]);
}

/// What a rebuild of the toolbars takes from the catalog and from the
/// preferences. The sections are private copies, so they outlive every
/// message that building the controls sends.
struct BandPlan {
    rows: Vec<Vec<json::Owned>>,
    px: i32,
    dropdown: bool,
}

impl BandPlan {
    fn read(tables: Tables<'_>) -> Self {
        let Tables { library, prefs } = tables;
        let layout = ToolbarLayout::current(library, prefs);
        let hidden = prefs.field(c"toolbarsHidden");
        let buttons = workspaces::ButtonLayout::read(library, prefs, &layout);
        Self {
            rows: layout
                .order(prefs)
                .into_iter()
                .map(|row| {
                    row.into_iter()
                        .filter(|s| !hidden_bar(hidden, s.id()))
                        .filter_map(|section| buttons.build(section))
                        .collect()
                })
                .collect(),
            px: 96.min(ui_px(button_size(prefs))),
            dropdown: prefs.is(c"toolbarMode", c"dropdown"),
        }
    }
}

fn build_bands() {
    let bars = BARS.with(Rc::clone);
    let previous = bars.generation.get();
    clear_bands();
    let generation = bars.generation.get();
    if generation != previous.wrapping_add(1) || bars.rebar.get().is_null() {
        return;
    }
    // SAFETY: the closure copies the sections to show and two settings.
    let Some(plan) = (unsafe { read_tables(BandPlan::read) }) else {
        return;
    };
    bars.px.set(plan.px);
    bars.dark.set(ui_colors().dark);
    bars.dropdown.set(plan.dropdown);
    let stamp = toolbar_stamp();
    // Rendering the icon sheet may process messages and replace the bar.
    let icons = icon_data(bars.px.get(), bars.dark.get()).and_then(|sheet| sheet.control_images());
    if generation != bars.generation.get() {
        return;
    }
    bars.icons.replace(icons);
    bars.rebar
        .get()
        .ask(RebarAsk::Background(ui_colors().chrome));
    if generation != bars.generation.get() {
        return;
    }
    bars.rebar.get().ask(RebarAsk::Ink(ui_colors().text));
    for row in plan.rows {
        let first = bars.ng.get();
        for spec in row {
            if generation != bars.generation.get() {
                return;
            }
            add_section(spec.view(), bars.ng.get() == first && first > 0);
        }
    }
    if generation != bars.generation.get() {
        return;
    }
    bars.stamp.set(stamp);
    apply_theme(bars.parent.get());
}

/// # Safety
/// Call on the editor thread once its main window exists, with no borrow
/// of the editor's catalog or preferences held.
#[no_mangle]
pub unsafe extern "C" fn tools_init() {
    init_toolbars()
}

fn init_toolbars() {
    let bars = BARS.with(Rc::clone);
    if !editor_available() || bars.changing.get() {
        return;
    }
    let _changing = TemporaryCell::new(&bars.changing, true);
    bars.cancel_init.set(false);
    dispose_controls(&bars);
    if bars.cancel_init.get() {
        return;
    }
    let _busy = TemporaryCell::new(&bars.busy, true);
    bars.parent.set(native::frame(main_window()));
    if bars.parent.get().is_null()
        || bars.cancel_init.get()
        || !Subclass::Frame.attach(bars.parent.get())
    {
        dispose_controls(&bars);
        return;
    }
    bars.rebar.set(native::rebar(bars.parent.get()));
    if bars.rebar.get().is_null()
        || bars.cancel_init.get()
        || !Subclass::Frame.attach(bars.rebar.get().window())
    {
        dispose_controls(&bars);
        return;
    }
    init_edit_bar();
    if bars.cancel_init.get() {
        dispose_controls(&bars);
    }
}

/// # Safety
/// Call on the editor thread. Destroying the controls sends messages, so
/// no borrow of the editor's catalog or preferences may be held.
#[no_mangle]
pub unsafe extern "C" fn tools_dispose() {
    dispose_toolbars()
}

fn dispose_toolbars() {
    let bars = BARS.with(Rc::clone);
    if !editor_available() {
        return;
    }
    if bars.changing.get() {
        bars.cancel_init.set(true);
        return;
    }
    let _changing = TemporaryCell::new(&bars.changing, true);
    dispose_controls(&bars);
}

fn dispose_controls(bars: &Toolbars) {
    bars.busy.set(true);
    edit_toolbar_reset();
    clear_bands();
    ICONS.with_borrow_mut(|cache| cache.0.clear());
    let parent = bars.parent.get();
    if !parent.is_null() {
        parent.destroy();
    }
    bars.reset();
}

/// # Safety
/// Call on the editor thread, with no borrow of the editor's catalog,
/// preferences or drawing held. Updating a control sends messages.
#[no_mangle]
pub unsafe extern "C" fn tools_refresh() {
    refresh_tools()
}

fn refresh_tools() {
    if !on_editor_thread() {
        return;
    }
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || bars.busy.get() {
        return;
    }
    if toolbar_stamp() != bars.stamp.get() {
        post_main(Posted::Rearrange);
        return;
    }
    bars.busy.set(true);
    let generation = bars.generation.get();
    for (index, slot) in bars
        .buttons
        .iter()
        .take(bars.n.get().max(0) as usize)
        .enumerate()
    {
        let button = slot.borrow().clone();
        if button.field.is_null() {
            update_button(&bars, index, button);
        } else {
            update_selector(&bars, index, button);
        }
        if generation != bars.generation.get() {
            return;
        }
    }
    edit_refresh(&bars);
    if generation != bars.generation.get() {
        return;
    }
    bars.busy.set(false);
}

/// The height of the toolbar area. It is hidden without toolbars, and
/// when the preferences turn the toolbars off.
fn bar_height(natural: i32, groups: i32, show: bool) -> i32 {
    if groups != 0 && show {
        ui_px(26).max(natural).saturating_add(ui_px(2))
    } else {
        0
    }
}

/// # Safety
/// Call on the editor thread, with no borrow of the editor's catalog,
/// preferences or drawing held. Arranging can rebuild every toolbar.
#[no_mangle]
pub unsafe extern "C" fn tools_arrange(width: i32) -> i32 {
    arrange_tools(width)
}

fn arrange_tools(width: i32) -> i32 {
    if !on_editor_thread() {
        return 0;
    }
    let bars = BARS.with(Rc::clone);
    let parent = bars.parent.get();
    let rebar = bars.rebar.get();
    if rebar.is_null() || bars.busy.get() {
        return bars.height.get();
    }
    {
        let _busy = TemporaryCell::new(&bars.busy, true);
        let width = width.max(1);
        bars.width.set(width);
        let mut generation = bars.generation.get();
        let current = |id| {
            bars.generation.get() == id && bars.parent.get() == parent && bars.rebar.get() == rebar
        };
        for window in [parent, rebar.window()] {
            window.place(0, 0, width, bars.height.get().max(1), false);
            if !current(generation) {
                return bars.height.get();
            }
        }
        if bars.stamp.get() != toolbar_stamp() {
            generation = generation.wrapping_add(1);
            build_bands();
            if !current(generation) {
                return bars.height.get();
            }
        }
        let natural = rebar.ask(RebarAsk::Height) as i32;
        if !current(generation) {
            return bars.height.get();
        }
        let height = bar_height(natural, bars.ng.get(), show_toolbars());
        bars.height.set(height);
        for window in [parent, rebar.window()] {
            window.place(0, 0, width, height, true);
            if !current(generation) {
                return bars.height.get();
            }
        }
        parent.show(height != 0);
        if !current(generation) {
            return bars.height.get();
        }
        for i in 0..bars.ng.get() {
            if let Some(group) = bars.group(i as usize) {
                align_fields(&bars, &group);
            }
            if !current(generation) {
                return bars.height.get();
            }
        }
    }
    refresh_tools();
    bars.height.get()
}

#[cfg(test)]
mod search_tests {
    use super::*;
    #[test]
    fn selectors_keep_owned_titles_and_find_the_active_layer() {
        let plan = json::Owned::from_bytes(
            br#"{"activeLayerSet":"b",
            "layerSets":[{"id":"a","name":"HVAC"},{"id":"b","name":"Front VIEW"}],
            "levels":[{"name":"Floor 1"}]}"#,
        )
        .unwrap();
        let layers = SelectorRows::from_plan(plan.view(), Selector::Layer, 0);
        let floor = SelectorRows::from_plan(plan.view(), Selector::Floor, 0);
        std::mem::drop(plan);
        assert_eq!(layers.selected, 1);
        assert_eq!(floor.selected, 0);
        let name = |row: &[u16]| String::from_utf16(wide_content(row)).unwrap();
        assert_eq!(name(&layers.names[0]), "HVAC View");
        assert_eq!(name(&layers.names[1]), "Front VIEW");
        assert_eq!(name(&floor.names[0]), "Floor 1");
        assert_eq!(layers.names[0].last(), Some(&0));
    }

    #[test]
    fn rebuilt_toolbars_invalidate_cached_labels_even_if_a_handle_is_reused() {
        let bars = Toolbars::default();
        let field = Combo::unused();
        bars.n.set(1);
        bars.buttons[0].replace(ToolButton {
            field,
            ..Default::default()
        });
        bars.selectors
            .borrow_mut()
            .insert(0, SelectorRows::default());
        let control = SelectorControl {
            bars: &bars,
            index: 0,
            field,
            generation: bars.generation.get(),
        };
        assert!(control.current());
        bars.invalidate_selectors();
        assert!(!control.current());
        assert!(bars.selectors.borrow().is_empty());
    }

    #[test]
    fn unicode_spaces_and_max_length() {
        let text: Vec<_> = "\t wall\u{2003}clock\u{a0}".encode_utf16().collect();
        let query = ToolQuery::parse(&text).unwrap();
        assert_eq!(query.words.len(), 2);
        assert!(ToolQuery::parse(&[32; 10]).is_none());
        assert!(ToolQuery::parse(&[65; 255]).is_some());
        assert!(ToolQuery::parse(&[65; 256]).is_none());
    }
    #[test]
    fn customization_and_detail_search_find_names_and_synonyms() {
        let library = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
        let actions = library.view().field(c"actions");
        for (query, key) in [
            ("keyboard shortcuts", c"help.keys"),
            ("remap hotkeys", c"help.keys"),
            ("arrange toolbar", c"customize.toolbars"),
            ("my details", c"cad.detailBrowser"),
            ("workspace profiles", c"customize.workspaces"),
            ("existing proposed", c"layout.titleOptions"),
            ("save detail DXF", c"cad.exportDetail"),
        ] {
            let query: Vec<_> = query.encode_utf16().collect();
            let matched =
                matching_actions(ToolQuery::parse(&query).unwrap(), actions, 12, |_| true);
            assert!(
                matched.iter().any(|&i| actions.at(i).id() == key),
                "{key:?}"
            );
            assert_ne!(toolbar_command(library.view(), key), 0);
            assert!(icon_number(library.view(), key) >= 0);
        }
    }

    #[test]
    fn rank_exact_prefix_and_hint_and_remove_duplicates() {
        let src = br#"[
            {"search":"Light","id":"l","hint":"wall"},
            {"search":"Wall tool","id":"a"},
            {"search":"Wall","id":"b"},
            {"search":"WALL","id":"c"},
            {"search":"Build Wall","id":"d"},
            {"search":"Drywall","id":"e"}
        ]"#;
        let tree = json::Owned::from_bytes(src).unwrap();
        let text: Vec<_> = " wall ".encode_utf16().collect();
        let matched =
            |n| matching_actions(ToolQuery::parse(&text).unwrap(), tree.view(), n, |_| true);
        assert_eq!(matched(10), [2, 1, 4, 5, 0]);
        assert_eq!(matched(2), [2, 1]);
    }
}

#[cfg(test)]
mod search_lifetime_tests {
    use super::*;

    #[test]
    fn clearing_the_search_cannot_release_an_in_flight_command() {
        let library=json::Owned::from_bytes(br#"{"actions":[{"id":"door","search":"Door","hint":"Place","path":"Tools","keys":["Insert"]}]}"#).unwrap();
        let keys = ShortcutMap::new(library.view(), PlanRef::empty(), PLAN_VIEW);
        let bars = Toolbars::default();
        bars.results.replace(tool_results(&[68, 111], keys));
        let pinned = bars.results.borrow().clone();
        bars.results.replace(Rc::default());
        std::mem::drop(library);
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id.as_c_str(), c"door");
        assert_eq!(pinned[0].key.as_c_str(), c"Ins");
        assert_eq!(pinned[0].hint.as_c_str(), c"Place");
        assert!(bars.results.borrow().is_empty());
    }

    #[test]
    fn old_search_cannot_target_a_reused_handle_or_changed_results() {
        let bars = Toolbars::default();
        assert!(SearchControl::get(&bars).is_none());
        bars.rebar.set(Rebar::unused());
        bars.search.set(Combo::unused());
        let search = SearchControl::get(&bars).unwrap();
        let old = search.results();
        assert!(search.matches(&old));
        bars.results.replace(Rc::default());
        assert!(search.current());
        assert!(!search.matches(&old));
        let new = search.results();
        bars.generation.set(1);
        assert!(!search.matches(&new));
        assert!(!search.current());
        assert!(SearchControl::get(&bars).unwrap().matches(&new));
    }

    #[test]
    fn arrows_wrap_only_in_nonempty_results() {
        assert_eq!(matching_index(0, true, 0), None);
        assert_eq!(matching_index(0, false, 14), Some(13));
        assert_eq!(matching_index(13, true, 14), Some(0));
        assert_eq!(matching_index(i32::MAX, true, 1), Some(0));
        assert_eq!(query_text(&[65, 66, 0, 67]), &[65, 66]);
        assert_eq!(query_text(&[65; 256]).len(), 256);
    }
}

#[cfg(test)]
mod toolbar_layout_tests {
    use super::*;

    fn tools() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"toolbars":{"layouts":{"default-plan":[
          [{"id":"first"},{"id":"right","right":true},{"id":"left"}],
          [{"id":"other"},{"id":"last","right":true}]]}}}"#,
        )
        .unwrap()
    }

    #[test]
    fn saved_order_honors_sections_once_and_keeps_right_alignment() {
        let lib = tools();
        let prefs=json::Owned::from_bytes(br#"{"toolbarArrangement":{"default|plan":[["right","other","other","bad"],null,["last","left"]]}}"#).unwrap();
        let layout = ToolbarLayout::new(lib.view(), c"default", c"plan");
        let rows = layout.order(prefs.view());
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].iter().map(|s| s.id()).collect::<Vec<_>>(),
            [c"other", c"first", c"right"]
        );
        assert_eq!(
            rows[1].iter().map(|s| s.id()).collect::<Vec<_>>(),
            [c"left", c"last"]
        );
    }

    #[test]
    fn restoring_hidden_bars_keeps_whole_rows_and_honors_previous_positions() {
        let lib = tools();
        let layout = ToolbarLayout::new(lib.view(), c"default", c"plan");
        let mut prefs = json::Owned::empty_object();
        for key in [c"first", c"other", c"last"] {
            toggle_bar(prefs.edit(), key)
        }
        let order = layout.saved_positions(
            prefs.view(),
            vec![vec![c"left".to_owned(), c"right".to_owned()]],
        );
        let expected =
            json::Owned::from_bytes(br#"[["first","left","right"],["other","last"]]"#).unwrap();
        assert_eq!(order.view().stamp(0), expected.view().stamp(0));
        toggle_bar(prefs.edit(), c"last");
        assert!(!hidden_bar(prefs.view().field(c"toolbarsHidden"), c"last"));
    }

    #[test]
    fn native_key_limit_is_in_bytes_and_a_button_outlives_its_catalog() {
        let key = layout_key(&CString::new([b'x'; 70]).unwrap(), b'|', c"plan");
        assert_eq!(key.to_bytes(), &[b'x'; 63]);
        let button = {
            let library=json::Owned::from_bytes(br#"{"toolbars":{"families":[{"family":"family.wall","children":["wall","interior-wall"]}]}}"#).unwrap();
            let spec = json::Owned::from_bytes(br#"{"family":"family.wall"}"#).unwrap();
            button_data(
                library.view(),
                PlanRef::empty(),
                spec.view(),
                INTERIOR,
                PLAN_VIEW,
            )
            .unwrap()
        };
        assert_eq!(button.key.as_deref(), Some(c"interior-wall"));
        assert_eq!(button.family_view().text(c"family"), c"family.wall");
        assert_eq!(button.cmd, INTERIOR);
        assert!(button.native_label.is_some());
    }

    #[test]
    fn command_numbers_cannot_reactivate_a_button_from_a_closed_toolbar() {
        let bars = Toolbars::default();
        let button = ToolButton {
            code: 8700,
            bar: Bar::unused(),
            ..Default::default()
        };
        bars.buttons[0].replace(button.clone());
        bars.n.set(1);
        assert!(button.current(&bars));
        assert!(bars.button(i32::MIN).is_none() && bars.button(8701).is_none());
        bars.invalidate_selectors();
        bars.buttons[0].borrow_mut().generation = bars.generation.get();
        assert!(bars.button(8700).is_some());
        assert!(!button.current(&bars));
    }
}

#[cfg(test)]
mod typed_message_tests {
    use super::*;

    #[test]
    fn toolbar_requests_keep_their_message_numbers_and_parameters() {
        let bytes = size_of::<_TBBUTTON>() as u64;
        assert_eq!(BarAsk::ButtonBytes.parts(), (1054, bytes, 0));
        assert_eq!(BarAsk::NoImages.parts(), (1072, 0, 0));
        assert_eq!(BarAsk::ExtendedStyle(137).parts(), (1108, 0, 137));
        assert_eq!(BarAsk::IconSize(20).parts(), (1056, 0, 20 | (20 << 16)));
        assert_eq!(BarAsk::ButtonSize(28).parts(), (1055, 0, 28 | (28 << 16)));
        assert_eq!(BarAsk::TextRows(0).parts(), (1084, 0, 0));
        assert_eq!(BarAsk::ButtonCount.parts(), (1048, 0, 0));
        assert_eq!(BarAsk::DeleteButton(3).parts(), (1046, 3, 0));
        assert_eq!(BarAsk::Enable(8700, true).parts(), (1025, 8700, 1));
        assert_eq!(BarAsk::Check(8700, false).parts(), (1026, 8700, 0));
        assert_eq!(BarAsk::State(8701).parts(), (1042, 8701, 0));
        assert_eq!(BarAsk::SetState(8701, 5).parts(), (1041, 8701, 5));
        assert_eq!(BarAsk::Image(8701, -2).parts(), (1067, 8701, -2));
        assert_eq!(BarAsk::Images.parts(), (1073, 0, 0));
        assert_eq!(BarAsk::ReleaseOutside.parts(), (514, 0, 0xffff_ffff));
        assert_eq!(BarAsk::CancelMode.parts(), (31, 0, 0));
    }

    #[test]
    fn rebar_combo_and_posted_requests_keep_their_numbers() {
        assert_eq!(RebarAsk::BandCount.parts(), (1036, 0, 0));
        assert_eq!(RebarAsk::DeleteBand(2).parts(), (1026, 2, 0));
        assert_eq!(RebarAsk::Background(0x112233).parts(), (1043, 0, 0x112233));
        assert_eq!(RebarAsk::Ink(0xffffff).parts(), (1045, 0, 0xffffff));
        assert_eq!(RebarAsk::Height.parts(), (1051, 0, 0));
        assert_eq!(ComboAsk::Font(77).parts(), (48, 77, 1));
        assert_eq!(ComboAsk::EditRange.parts(), (320, 0, 0));
        assert_eq!(ComboAsk::TextLimit(255).parts(), (321, 255, 0));
        assert_eq!(
            ComboAsk::SelectRange(0xffff0000).parts(),
            (322, 0, 0xffff0000)
        );
        assert_eq!(ComboAsk::DeleteRow(4).parts(), (324, 4, 0));
        assert_eq!(ComboAsk::RowCount.parts(), (326, 0, 0));
        assert_eq!(ComboAsk::CurrentRow.parts(), (327, 0, 0));
        assert_eq!(ComboAsk::ClearRows.parts(), (331, 0, 0));
        assert_eq!(ComboAsk::SelectRow(-1).parts(), (334, u64::MAX, 0));
        assert_eq!(ComboAsk::ShowList(true).parts(), (335, 1, 0));
        assert_eq!(ComboAsk::RowHeight(40).parts(), (339, 0, 40));
        assert_eq!(ComboAsk::ListShown.parts(), (343, 0, 0));
        assert_eq!(ComboAsk::ListWidth(480).parts(), (352, 480, 0));
        assert_eq!(Posted::Command(4400).parts(), (273, 4400, 0));
        assert_eq!(Posted::Rearrange.parts(), (32848, 0, 0));
    }

    #[test]
    fn button_records_hold_numbers_only() {
        let fields = |b: _TBBUTTON| (b.iBitmap, b.idCommand, b.fsState, b.fsStyle, b.iString);
        let gap = NativeButton::Gap { width: 8 };
        assert_eq!(fields(gap.record()), (8, 0, 0, 1, 0));
        let icon = NativeButton::Icon {
            image: 5,
            code: 10001,
            menu: true,
        };
        assert_eq!(fields(icon.record()), (5, 10001, 0, 128, -1));
        let plain = NativeButton::Icon {
            image: 5,
            code: 10001,
            menu: false,
        };
        assert_eq!(fields(plain.record()), (5, 10001, 0, 0, -1));
        let field = NativeButton::Field {
            code: 8700,
            width: 120,
        };
        assert_eq!(fields(field.record()), (120, 8700, 4, 1, 0));
        let bare = NativeButton::Bare { code: 8701 };
        assert_eq!(fields(bare.record()), (0, 8701, 4, 0, 0));
    }

    #[test]
    fn window_messages_decode_once_into_typed_events() {
        assert_eq!(BarMessage::decode(43, 0, 0), BarMessage::Other);
        let record = std::ptr::dangling::<tagDRAWITEMSTRUCT>();
        assert_eq!(
            BarMessage::decode(43, 0, record as i64),
            BarMessage::Draw(record)
        );
        assert_eq!(
            BarMessage::decode(123, 0, -1),
            BarMessage::Context { x: -1, y: -1 }
        );
        let at = tagPOINT { x: -5, y: 700 }.message_bits();
        assert_eq!(
            BarMessage::decode(123, 0, at),
            BarMessage::Context { x: -5, y: 700 }
        );
        let source = Window::fake(0x40);
        assert_eq!(
            BarMessage::decode(273, 8700 | (9 << 16), source.raw() as i64),
            BarMessage::Command {
                id: 8700,
                notice: 9,
                source
            }
        );
        // Only the low two words of the first parameter are used.
        assert_eq!(
            BarMessage::decode(273, 0xffff_0005_ffff, 0),
            BarMessage::Command {
                id: 0xffff,
                notice: 5,
                source: Window::default()
            }
        );
        assert_eq!(BarMessage::decode(78, 0, 0), BarMessage::Notify(null_mut()));
        assert_eq!(
            BarMessage::decode(513, 0, at),
            BarMessage::Press {
                x: -5,
                y: 700,
                double: false
            }
        );
        assert_eq!(
            BarMessage::decode(515, 0, 3),
            BarMessage::Press {
                x: 3,
                y: 0,
                double: true
            }
        );
        assert_eq!(BarMessage::decode(31, 0, 0), BarMessage::CancelMode);
        assert_eq!(BarMessage::decode(275, 9447, 0), BarMessage::Timer(9447));
        assert_eq!(BarMessage::decode(514, 0, 0), BarMessage::Release);
        assert_eq!(BarMessage::decode(533, 0, 0), BarMessage::CaptureChanged);
        assert_eq!(BarMessage::decode(675, 0, 0), BarMessage::MouseLeave);
        assert_eq!(BarMessage::decode(15, 0, 0), BarMessage::Other);
        for message in [514, 533, 675, 31] {
            assert!(BarMessage::decode(message, 0, 0).ends_hold());
        }
        assert!(!BarMessage::Timer(HOLD_TIMER).ends_hold());
        assert!(!BarMessage::decode(513, 0, 0).ends_hold());
    }

    #[test]
    fn subclass_tags_and_field_notices_decode() {
        assert_eq!(Subclass::decode(1, 99), Subclass::Frame);
        assert_eq!(Subclass::decode(2, 7), Subclass::Bar { generation: 7 });
        assert_eq!(Subclass::decode(3, 7), Subclass::Unknown);
        assert_eq!(Subclass::Frame.parts(), Some((1, 0)));
        assert_eq!(Subclass::Bar { generation: 7 }.parts(), Some((2, 7)));
        assert_eq!(Subclass::Unknown.parts(), None);
        // An unknown tag is never attached, and a fake window has no tag.
        assert!(!Subclass::Unknown.attach(Window::fake(0x40)));
        assert_eq!(Subclass::bar_generation(Window::fake(0x40)), None);
        let notices = [
            (1, FieldNotice::Changed),
            (3, FieldNotice::Focused),
            (4, FieldNotice::Unfocused),
            (5, FieldNotice::Edited),
            (8, FieldNotice::Closed),
            (9, FieldNotice::Accepted),
            (2, FieldNotice::Other),
            (0xffff, FieldNotice::Other),
        ];
        for (code, notice) in notices {
            assert_eq!(FieldNotice::decode(code), notice);
        }
    }

    #[test]
    fn keys_route_to_the_search_the_view_or_the_focused_control() {
        let search = KeyRoute::Search;
        assert_eq!(
            key_route(38, false, true),
            search(SearchKey::Step { down: false })
        );
        assert_eq!(
            key_route(40, false, true),
            search(SearchKey::Step { down: true })
        );
        assert_eq!(key_route(13, false, true), search(SearchKey::Accept));
        assert_eq!(key_route(27, false, true), search(SearchKey::Cancel));
        assert_eq!(key_route(65, true, true), search(SearchKey::SelectAll));
        assert_eq!(key_route(65, false, true), KeyRoute::Dispatch);
        // Outside the search field the same keys go to the control.
        for key in [38, 40, 13, 27] {
            assert_eq!(key_route(key, false, false), KeyRoute::Dispatch);
        }
        assert_eq!(key_route(65, true, false), KeyRoute::Dispatch);
        assert_eq!(key_route(9, false, true), KeyRoute::LeaveToView);
        assert_eq!(key_route(9, true, false), KeyRoute::LeaveToView);
    }

    #[test]
    fn menu_commands_decode_in_the_original_order() {
        assert_eq!(bar_setting(BAR_RESET, 3), Some(BarSetting::Reset));
        assert_eq!(bar_setting(BAR_PALETTE, 3), Some(BarSetting::Palette));
        assert_eq!(bar_setting(BAR_DROPDOWN, 3), Some(BarSetting::DropDown));
        assert_eq!(bar_setting(BAR_CONFIG, 3), Some(BarSetting::Config(0)));
        assert_eq!(bar_setting(BAR_CONFIG + 2, 3), Some(BarSetting::Config(2)));
        assert_eq!(bar_setting(BAR_CONFIG + 3, 3), None);
        assert_eq!(bar_setting(BAR_CONFIG, 0), None);
        assert_eq!(bar_setting(BAR_SIZE, 0), Some(BarSetting::Size(0)));
        assert_eq!(bar_setting(BAR_SIZE + 5, 0), Some(BarSetting::Size(5)));
        assert_eq!(bar_setting(BAR_SIZE + 6, 0), None);
        // A long list of configurations wins over the sizes it overlaps.
        assert_eq!(bar_setting(BAR_SIZE, 11), Some(BarSetting::Config(10)));
        assert_eq!(bar_setting(BAR_TOGGLE, 0), Some(BarSetting::Toggle(0)));
        assert_eq!(
            bar_setting(BAR_TOGGLE + 47, 0),
            Some(BarSetting::Toggle(47))
        );
        assert_eq!(bar_setting(BAR_TOGGLE + 48, 0), None);
        assert_eq!(bar_setting(0, 3), None);
        assert_eq!(bar_setting(8700, 3), None);
    }
}

#[cfg(test)]
mod toolbar_logic_tests {
    use super::*;

    #[test]
    fn band_sizes_and_field_places_follow_the_measured_toolbar() {
        let px = 20;
        let small = band_size(tagSIZE { cx: 0, cy: 0 }, false, px);
        assert_eq!(small.ideal, ui_px(24));
        assert_eq!(small.width, ui_px(24) + ui_px(13));
        assert_eq!(small.height, ui_px(26));
        assert_eq!(small.min_width, ui_px(24).min(2 * (px + ui_px(8))));
        let wide = tagSIZE { cx: 900, cy: 90 };
        let buttons = band_size(wide, false, px);
        assert_eq!(buttons.min_width, 2 * (px + ui_px(8)));
        assert_eq!((buttons.ideal, buttons.height), (900, 90));
        // A toolbar with a control never shrinks below its full width.
        assert_eq!(band_size(wide, true, px).min_width, 900);
        let room = tagRECT {
            left: 10,
            top: 4,
            right: 10 + ui_px(4) + 100,
            bottom: 4 + ui_px(24) + 10,
        };
        assert_eq!(field_place(room), (10 + ui_px(2), 4 + 5, 100));
        let tight = tagRECT {
            left: 10,
            top: 4,
            right: 10,
            bottom: 5,
        };
        assert_eq!(field_place(tight), (10 + ui_px(2), 4, ui_px(8)));
        assert_eq!(bar_height(1, 1, true), ui_px(26) + ui_px(2));
        assert_eq!(bar_height(1000, 3, true), 1000 + ui_px(2));
        assert_eq!(bar_height(i32::MAX, 3, true), i32::MAX);
        assert_eq!(bar_height(1000, 0, true), 0);
        assert_eq!(bar_height(1000, 3, false), 0);
        assert_eq!(control_width(c"floor"), ui_px(116));
        assert_eq!(control_width(c"search"), ui_px(168));
        assert_eq!(control_width(c"planView"), ui_px(142));
        assert!(selector_kind(c"viewTab") == Selector::View);
        assert!(selector_kind(c"floor") == Selector::Floor);
        assert!(selector_kind(c"planView") == Selector::Layer);
        assert_eq!(button_state(true, false), 4);
        assert_eq!(button_state(false, true), 1);
        assert_eq!(button_state(true, true), 5);
    }

    #[test]
    fn defaults_resolve_to_a_command_an_opening_or_a_site_page() {
        let library = json::Owned::empty_object();
        let target = |family: &[u8], shaped| {
            let family = json::Owned::from_bytes(family).unwrap();
            default_for(family.view(), library.view(), c"door", shaped)
        };
        assert_eq!(
            target(br#"{"defaults":"walls"}"#, false),
            ToolbarDefault::Command(WALL_DEFAULTS)
        );
        assert_eq!(
            target(br#"{"family":"family.stairs","defaults":"stairs"}"#, false),
            ToolbarDefault::Command(STAIR_DEFAULTS)
        );
        assert_eq!(
            target(br#"{"family":"family.stairs","defaults":"stairs"}"#, true),
            ToolbarDefault::Command(NEW_SHAPED_STAIR)
        );
        assert_eq!(
            target(br#"{"defaults":"site-driveways"}"#, false),
            ToolbarDefault::Site(SitePage::Driveways)
        );
        assert_eq!(
            target(br#"{"defaults":"site-sidewalks"}"#, false),
            ToolbarDefault::Site(SitePage::Sidewalks)
        );
        assert_eq!(
            target(
                br#"{"family":"family.terrainModifier","defaults":"site"}"#,
                false
            ),
            ToolbarDefault::Site(SitePage::TerrainModifiers)
        );
        assert_eq!(
            target(br#"{"defaults":"site"}"#, false),
            ToolbarDefault::Site(SitePage::Terrain)
        );
        assert_eq!(
            target(br#"{"defaults":"no such defaults"}"#, false),
            ToolbarDefault::Command(DEFAULTS)
        );
        assert!(matches!(
            target(br#"{"defaults":"doors"}"#, false),
            ToolbarDefault::Opening(_)
        ));
        let title = |page: SitePage| String::from_utf16(wide_content(page.title())).unwrap();
        assert_eq!(title(SitePage::Driveways), "Driveways");
        assert_eq!(title(SitePage::Sidewalks), "Sidewalks");
        assert_eq!(title(SitePage::TerrainModifiers), "Terrain modifiers");
        assert_eq!(title(SitePage::Terrain), "Terrain");
        // Every title can be handed to Windows as terminated text.
        assert_eq!(SitePage::Terrain.title().last(), Some(&0));
    }

    #[test]
    fn settings_and_the_last_child_tool_are_stored_in_the_preferences() {
        let library = json::Owned::from_bytes(
            br#"{"toolbars":{"configs":[{"id":"default"},{"id":"terrain"}]}}"#,
        )
        .unwrap();
        let mut prefs = json::Owned::empty_object();
        apply_setting(prefs.edit(), library.view(), BarSetting::Config(1));
        assert_eq!(prefs.view().text(c"toolbarConfig"), c"terrain");
        apply_setting(prefs.edit(), library.view(), BarSetting::Config(9));
        assert_eq!(prefs.view().text(c"toolbarConfig"), c"");
        apply_setting(prefs.edit(), library.view(), BarSetting::Size(2));
        assert_eq!(prefs.view().num(c"toolbarButtonSize"), 24.);
        apply_setting(prefs.edit(), library.view(), BarSetting::Size(99));
        assert_eq!(prefs.view().num(c"toolbarButtonSize"), 24.);
        apply_setting(prefs.edit(), library.view(), BarSetting::DropDown);
        assert!(prefs.view().is(c"toolbarMode", c"dropdown"));
        apply_setting(prefs.edit(), library.view(), BarSetting::Palette);
        assert!(prefs.view().is(c"toolbarMode", c"palette"));
        remember_child(prefs.edit(), c"family.wall", c"interior-wall");
        remember_child(prefs.edit(), c"family.door", c"door");
        let last = prefs.view().field(c"lastChildTools");
        assert_eq!(last.text(c"family.wall"), c"interior-wall");
        assert_eq!(last.text(c"family.door"), c"door");
    }

    #[test]
    fn a_family_button_follows_the_active_tool_and_changes_its_icon_once() {
        let library = json::Owned::from_bytes(
            br#"{"icons":{"wall":3,"interior-wall":4},"toolbars":{"families":[
            {"family":"family.wall","children":["wall","interior-wall"]}]}}"#,
        )
        .unwrap();
        let spec = json::Owned::from_bytes(br#"{"family":"family.wall"}"#).unwrap();
        let tables = Tables {
            library: library.view(),
            prefs: PlanRef::empty(),
        };
        let button = button_data(
            tables.library,
            tables.prefs,
            spec.view(),
            INTERIOR,
            PLAN_VIEW,
        )
        .unwrap();
        let key = button.key.clone().unwrap();
        let same = button_face(tables, &button, &key, INTERIOR);
        assert!(same.key.is_none() && same.icon.is_none());
        assert_eq!(same.cmd, INTERIOR);
        let other = button_face(tables, &button, &key, SELECT_TOOL);
        assert_eq!(other.key.as_deref(), Some(c"wall"));
        assert_eq!(other.icon, Some(3));
        assert_eq!(other.cmd, command_for(tables.library, b"wall"));
        std::mem::drop(library);
        // The face is a copy, so it outlives the catalog it was read from.
        assert_ne!(other.label[0], 0);
    }

    #[test]
    fn results_are_listed_with_their_path_and_shortcut() {
        let row = result_row(&ToolResult {
            id: c"door".into(),
            name: c"Door".into(),
            path: c"Build".into(),
            hint: c"".into(),
            key: c"Ins".into(),
        });
        assert_eq!(
            String::from_utf16(wide_content(&row)).unwrap(),
            "Door      Build     Ins"
        );
    }

    #[test]
    fn a_sender_is_owned_only_while_its_buttons_are_current() {
        let bars = Toolbars::default();
        let bar = Bar::unused();
        assert!(!bars.owns_bar(bar.window()));
        bars.buttons[0].replace(ToolButton {
            code: 8700,
            bar,
            field: Combo::unused(),
            control: Some(Rc::from(c"floor")),
            ..Default::default()
        });
        assert!(!bars.owns_bar(bar.window()));
        bars.n.set(1);
        assert!(bars.owns_bar(bar.window()));
        assert!(!bars.owns_bar(Window::fake(0x90)));
        assert!(!bars.owns_bar(Window::default()));
        assert_eq!(bars.control(c"floor"), Combo::unused().window());
        assert!(bars.control(c"search").is_null());
        bars.invalidate_selectors();
        assert!(!bars.owns_bar(bar.window()));
        // A message for an older generation, or for a window that the
        // toolbars no longer use, is passed on untouched.
        assert!(stale(&bars, Subclass::Bar { generation: 0 }, bar.window()));
        let now = bars.generation.get();
        assert!(!stale(
            &bars,
            Subclass::Bar { generation: now },
            bar.window()
        ));
        assert!(stale(&bars, Subclass::Frame, Window::fake(0x90)));
        bars.parent.set(Window::fake(0x90));
        assert!(!stale(&bars, Subclass::Frame, Window::fake(0x90)));
        bars.rebar.set(Rebar::unused());
        assert!(!stale(&bars, Subclass::Frame, Rebar::unused().window()));
        assert!(!stale(&bars, Subclass::Unknown, Window::fake(0x91)));
    }
}

#[cfg(test)]
mod thread_affinity_tests {
    use super::*;

    #[test]
    fn exports_do_nothing_off_the_editor_thread() {
        assert!(!on_editor_thread());
        let mut key = tagMSG {
            hwnd: Window::fake(0x40).raw(),
            message: 256,
            wParam: 13,
            ..Default::default()
        };
        // SAFETY: these exports take numbers, null, or one local message.
        // None of them reaches a window from a thread that is not attached
        // to the editor.
        unsafe {
            assert_eq!(tools_arrange(640), 0);
            tools_refresh();
            assert!(!tools_focus_search());
            assert!(!tools_input(null_mut()));
            assert!(!tools_input(&raw mut key));
            assert!(!route_toolbar_input(key));
            draw_action_icon(null_mut(), 0, 0, null_mut());
            assert!(action_bitmap(null_mut(), 16, false).is_null());
            assert!(toolbar_control(null_mut()).is_null());
            assert_eq!(tool_matches(null_mut(), null_mut(), 4), 0);
            tools_menu(null_mut());
            edit_context(null_mut());
        }
        assert!(edit_toolbar().is_null());
    }

    #[test]
    fn an_attached_thread_without_toolbars_has_nothing_to_arrange() {
        with_test_editor(|| {
            BARS.with(|bars| bars.reset());
            assert_eq!(arrange_tools(640), 0);
            refresh_tools();
            assert!(!focus_search());
            assert_eq!(arrange_edit_bar(640, 480), 0);
            // A key for a window outside the toolbars is not routed, and
            // neither is any other message.
            let mut key = tagMSG {
                hwnd: Window::fake(0x40).raw(),
                message: 256,
                wParam: 13,
                ..Default::default()
            };
            // SAFETY: the local message has no payload behind it, and it
            // is refused before anything is dispatched.
            assert!(!unsafe { route_toolbar_input(key) });
            key.message = 257;
            // SAFETY: as above.
            assert!(!unsafe { route_toolbar_input(key) });
            key.message = 256;
            key.hwnd = null_mut();
            // SAFETY: as above.
            assert!(!unsafe { route_toolbar_input(key) });
        });
    }

    #[test]
    fn toolbar_state_belongs_to_the_thread_that_made_it() {
        let bars = BARS.with(Rc::clone);
        bars.reset();
        bars.rebar.set(Rebar::unused());
        bars.search.set(Combo::unused());
        bars.buttons[0].replace(ToolButton {
            code: 8700,
            bar: Bar::unused(),
            generation: bars.generation.get(),
            ..Default::default()
        });
        bars.n.set(1);
        assert!(accepts_notices());
        let other = std::thread::spawn(|| {
            let bars = BARS.with(Rc::clone);
            (
                bars.rebar.get().is_null(),
                bars.n.get(),
                bars.button(8700).is_some(),
                SearchControl::get(&bars).is_some(),
                accepts_notices(),
                edit_toolbar().is_null(),
                bars.owns_bar(Bar::unused().window()),
            )
        })
        .join()
        .unwrap();
        assert_eq!(other, (true, 0, false, false, false, true, false));
        assert!(bars.button(8700).is_some());
        bars.reset();
    }

    #[test]
    fn events_for_unknown_buttons_and_windows_are_passed_on() {
        BARS.with(|bars| bars.reset());
        let window = Window::fake(0x40);
        let command = BarMessage::Command {
            id: 8700,
            notice: 0,
            source: window,
        };
        assert_eq!(bar_event(window, Subclass::Frame, command), None);
        assert_eq!(
            bar_event(window, Subclass::Unknown, BarMessage::Other),
            None
        );
        let press = BarMessage::Press {
            x: 1,
            y: 1,
            double: false,
        };
        assert_eq!(bar_event(window, Subclass::Frame, press), None);
        // A toolbar of an older generation gets no mouse handling.
        let old = Subclass::Bar { generation: 99 };
        assert_eq!(bar_event(window, old, press), None);
        assert_eq!(bar_event(window, old, BarMessage::Timer(HOLD_TIMER)), None);
    }
}

#[cfg(test)]
mod lent_record_tests {
    use super::*;

    fn header(from: Window, code: i32) -> tagNMHDR {
        tagNMHDR {
            hwndFrom: from.raw(),
            idFrom: 0,
            code: code as u32,
        }
    }

    fn tip(from: Window, item: i32, text: *mut u16, capacity: i32) -> tagNMTBGETINFOTIPW {
        tagNMTBGETINFOTIPW {
            hdr: header(from, lent::TBN_GETINFOTIPW),
            pszText: text,
            cchTextMax: capacity,
            iItem: item,
            lParam: 0,
        }
    }

    fn drop_down(from: Window, item: i32) -> tagNMTOOLBARW {
        tagNMTOOLBARW {
            hdr: header(from, lent::TBN_DROPDOWN),
            iItem: item,
            tbButton: _TBBUTTON::default(),
            cchText: 0,
            pszText: null_mut(),
            rcButton: tagRECT::default(),
        }
    }

    /// Give this thread's toolbars a rebar and one button, and undo it.
    struct Scene(Rc<Toolbars>);

    impl Scene {
        fn new(label: &CStr) -> Self {
            let bars = BARS.with(Rc::clone);
            bars.reset();
            bars.rebar.set(Rebar::unused());
            let mut button = ToolButton {
                code: 8700,
                bar: Bar::unused(),
                generation: bars.generation.get(),
                ..Default::default()
            };
            write_wide(&mut button.label, label);
            bars.buttons[0].replace(button);
            bars.n.set(1);
            Self(bars)
        }
    }

    impl Drop for Scene {
        fn drop(&mut self) {
            self.0.reset();
            EDITING.with(|editing| editing.reset());
        }
    }

    #[test]
    fn a_null_notification_is_refused_and_a_bare_header_is_enough() {
        let scope = ();
        // SAFETY: a null record is refused before anything is read.
        assert!(unsafe { Notice::borrow(&scope, null_mut()) }.is_none());
        let from = Window::fake(0x50);
        for (code, ends_drag) in [(lent::RBN_ENDDRAG, true), (lent::RBN_HEIGHTCHANGE, false)] {
            let mut record = header(from, code);
            // SAFETY: the local header is readable and outlives the scope.
            let notice = unsafe { Notice::borrow(&scope, &raw mut record) }.unwrap();
            assert_eq!((notice.from, notice.code), (from, code));
            // SAFETY: the test plays the rebar. These codes carry only the
            // header, and nothing behind it is read.
            let event = unsafe { notice.from_rebar() };
            assert_eq!(matches!(event, RebarNotice::EndDrag), ends_drag);
            assert_eq!(matches!(event, RebarNotice::HeightChange), !ends_drag);
        }
        let mut record = header(from, -1);
        // SAFETY: the local header is readable and outlives the scope.
        let notice = unsafe { Notice::borrow(&scope, &raw mut record) }.unwrap();
        // SAFETY: an unknown code is not read past its header.
        assert!(matches!(unsafe { notice.from_rebar() }, RebarNotice::Other));
        // SAFETY: an unknown code is not read past its header.
        assert!(matches!(unsafe { notice.from_bar() }, BarNotice::Other));
    }

    #[test]
    fn records_are_read_field_by_field_at_any_alignment() {
        let from = Window::fake(0x50);
        let record = tagNMREBARCHEVRON {
            hdr: header(from, lent::RBN_CHEVRONPUSHED),
            uBand: 9,
            wID: 4,
            lParam: 0,
            rc: tagRECT {
                left: 1,
                top: 2,
                right: 30,
                bottom: 40,
            },
            lParamNM: 0,
        };
        let mut bytes = [0u8; size_of::<tagNMREBARCHEVRON>() + 1];
        // SAFETY: the buffer has room for the record after its first
        // byte, where no alignment is promised.
        let odd = unsafe { bytes.as_mut_ptr().add(1) };
        // SAFETY: as above. The write makes no assumption about alignment.
        unsafe { odd.cast::<tagNMREBARCHEVRON>().write_unaligned(record) };
        let scope = ();
        // SAFETY: the misaligned copy is a complete, readable record.
        let notice = unsafe { Notice::borrow(&scope, odd.cast()) }.unwrap();
        assert_eq!((notice.from, notice.code), (from, lent::RBN_CHEVRONPUSHED));
        // SAFETY: the test plays the rebar with a full chevron record.
        let RebarNotice::Chevron { band, rect } = (unsafe { notice.from_rebar() }) else {
            panic!("not a chevron");
        };
        assert_eq!(band, 4);
        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (1, 2, 30, 40)
        );
    }

    #[test]
    fn toolbar_records_give_only_the_fields_of_their_code() {
        let from = Window::fake(0x50);
        let scope = ();
        let mut drop = drop_down(from, 8703);
        // SAFETY: the local is a complete drop-down record.
        let notice = unsafe { Notice::borrow(&scope, (&raw mut drop).cast()) }.unwrap();
        // SAFETY: the test plays the toolbar that sent it.
        let event = unsafe { notice.from_bar() };
        assert!(matches!(event, BarNotice::DropDown { item: 8703 }));
        let hot = |flags| tagNMTBHOTITEM {
            hdr: header(from, lent::TBN_HOTITEMCHANGE),
            idOld: 8701,
            idNew: 8702,
            dwFlags: flags,
        };
        let mut entering = hot(1);
        // SAFETY: the local is a complete hot item record.
        let notice = unsafe { Notice::borrow(&scope, (&raw mut entering).cast()) }.unwrap();
        // SAFETY: the test plays the toolbar that sent it.
        let event = unsafe { notice.from_bar() };
        assert!(matches!(event, BarNotice::HotItem { item: Some(8702) }));
        // The new item is not reported while the pointer leaves.
        let mut leaving = hot(1 | 32);
        // SAFETY: the local is a complete hot item record.
        let notice = unsafe { Notice::borrow(&scope, (&raw mut leaving).cast()) }.unwrap();
        // SAFETY: the test plays the toolbar that sent it.
        let event = unsafe { notice.from_bar() };
        assert!(matches!(event, BarNotice::HotItem { item: None }));
    }

    #[test]
    fn tooltips_need_a_buffer_with_room_for_a_terminator() {
        let from = Window::fake(0x50);
        let scope = ();
        let mut out = [7u16; 4];
        let text = out.as_mut_ptr();
        for (text, capacity) in [(null_mut(), 4), (text, 0), (text, -1)] {
            let mut record = tip(from, 8700, text, capacity);
            // SAFETY: the local is a complete tooltip record.
            let notice = unsafe { Notice::borrow(&scope, (&raw mut record).cast()) }.unwrap();
            // SAFETY: the test plays the toolbar. No buffer is lent for
            // a request without room for text.
            let BarNotice::InfoTip { item, buffer } = (unsafe { notice.from_bar() }) else {
                panic!("not a tooltip");
            };
            assert_eq!(item, 8700);
            assert!(buffer.is_none());
        }
        assert_eq!(out, [7; 4]);
        let lend = |capacity: i32, text: &[u16]| {
            let mut out = [7u16; 4];
            let mut record = tip(from, 8700, out.as_mut_ptr(), capacity);
            // SAFETY: the local is a complete tooltip record.
            let notice = unsafe { Notice::borrow(&scope, (&raw mut record).cast()) }.unwrap();
            // SAFETY: the test plays the toolbar, and the buffer is
            // writable for the stated capacity, which is at most its
            // length.
            let event = unsafe { notice.from_bar() };
            let BarNotice::InfoTip {
                buffer: Some(buffer),
                ..
            } = event
            else {
                panic!("no buffer");
            };
            assert_eq!(buffer.capacity(), capacity as usize);
            (buffer.store(text), out)
        };
        assert_eq!(lend(4, &[65, 66, 67]), (true, [65, 66, 67, 0]));
        // Text that does not fit leaves an empty tooltip.
        assert_eq!(lend(4, &[65, 66, 67, 68]), (false, [0, 7, 7, 7]));
        assert_eq!(lend(1, &[]), (true, [0, 7, 7, 7]));
        assert_eq!(lend(1, &[65]), (false, [0, 7, 7, 7]));
        assert_eq!(lend(2, &[65]), (true, [65, 0, 7, 7]));
    }

    #[test]
    fn a_drawing_request_is_copied_and_reads_its_row_only_for_a_list() {
        let scope = ();
        // SAFETY: a null record is refused before anything is read.
        assert!(unsafe { DrawRequest::borrow(&scope, std::ptr::null()) }.is_none());
        let window = Window::fake(0x60);
        let mut record = tagDRAWITEMSTRUCT {
            CtlType: 3,
            CtlID: 8700,
            itemID: 5,
            itemAction: 1,
            itemState: 1 | 4096,
            hwndItem: window.raw(),
            hDC: null_mut(),
            rcItem: tagRECT {
                left: 1,
                top: 2,
                right: 3,
                bottom: 4,
            },
            itemData: 0,
        };
        // SAFETY: the local record is complete and outlives the scope.
        let first = unsafe { DrawRequest::borrow(&scope, &raw const record) }.unwrap();
        assert_eq!((first.kind, first.state), (3, 1 | 4096));
        assert_eq!(first.window, window);
        assert_eq!(first.row, Some(5));
        assert_eq!((first.rect.left, first.rect.bottom), (1, 4));
        // Nothing is drawn without a device context.
        assert!(first.with_canvas(|_| ()).is_none());
        // No toolbar on this thread has a search field to draw for.
        assert!(!search_draw(first));
        for (kind, row) in [(2, Some(5)), (1, None), (4, None), (5, None)] {
            record.CtlType = kind;
            // SAFETY: the local record is complete and outlives the scope.
            let request = unsafe { DrawRequest::borrow(&scope, &raw const record) }.unwrap();
            assert_eq!(request.row, row);
        }
        // The copy does not follow later changes of the record.
        assert_eq!(first.kind, 3);
    }

    #[test]
    fn notices_are_ignored_without_toolbars_and_while_they_are_built() {
        BARS.with(|bars| bars.reset());
        // SAFETY: a null record is refused.
        assert!(!unsafe { tools_notify(null_mut()) });
        let scene = Scene::new(c"Wall");
        let mut record = drop_down(Bar::unused().window(), 8701);
        assert!(accepts_notices());
        // SAFETY: a null record is refused.
        assert!(!unsafe { tools_notify(null_mut()) });
        scene.0.busy.set(true);
        assert!(!accepts_notices());
        // SAFETY: the local is a complete drop-down record. While the
        // toolbars are busy it is not followed at all.
        assert!(!unsafe { tools_notify((&raw mut record).cast()) });
        let scope = ();
        // SAFETY: the local record is readable and outlives the scope.
        let notice = unsafe { Notice::borrow(&scope, (&raw mut record).cast()) }.unwrap();
        assert!(!handle_notice(notice));
    }

    #[test]
    fn a_foreign_sender_is_never_read_past_its_header() {
        let _scene = Scene::new(c"Wall");
        let stranger = Window::fake(0x70);
        for code in [lent::TBN_DROPDOWN, lent::TBN_GETINFOTIPW, -700, 0] {
            // Only a header exists here. Reading an item number or a text
            // buffer behind it would leave the record.
            let mut record = header(stranger, code);
            // SAFETY: the header is readable, and that is all a foreign
            // sender's record is used for.
            assert!(!unsafe { tools_notify(&raw mut record) });
        }
        // A sender with no window at all is foreign as well.
        let mut record = header(Window::default(), lent::TBN_DROPDOWN);
        // SAFETY: as above.
        assert!(!unsafe { tools_notify(&raw mut record) });
    }

    #[test]
    fn a_tool_tooltip_is_cut_to_fit_and_an_unknown_button_gets_none() {
        let _scene = Scene::new(c"Wall");
        let bar = Bar::unused().window();
        let ask = |item: i32, out: &mut [u16; 8], lent: bool, capacity: i32| {
            let text = if lent { out.as_mut_ptr() } else { null_mut() };
            let mut record = tip(bar, item, text, capacity);
            // SAFETY: the local is a complete tooltip request from the
            // toolbar that owns button 8700. Its buffer is writable for
            // the stated capacity, which is at most its length.
            unsafe { tools_notify((&raw mut record).cast()) }
        };
        let mut out = [7u16; 8];
        assert!(ask(8700, &mut out, true, 4));
        assert_eq!(out, [87, 97, 108, 0, 7, 7, 7, 7]);
        assert!(ask(8700, &mut out, true, 8));
        assert_eq!(out, [87, 97, 108, 108, 0, 7, 7, 7]);
        let mut out = [7u16; 8];
        assert!(!ask(8701, &mut out, true, 8));
        assert!(!ask(8700, &mut out, false, 8));
        assert!(!ask(8700, &mut out, true, 0));
        assert_eq!(out, [7; 8]);
        // A plain button has no menu to drop down.
        let mut drop = drop_down(bar, 8700);
        // SAFETY: a complete drop-down record from the same toolbar.
        assert!(!unsafe { tools_notify((&raw mut drop).cast()) });
    }

    fn edit_button(band: i32, menu: bool) -> EditButton {
        EditButton {
            id: c"edit.move".into(),
            label: c"Move".into(),
            shortcut: c"M".into(),
            hint: c"Moves it".into(),
            children: menu.then(Vec::new),
            icon: 0,
            cmd: 1,
            band,
            enabled: true,
            checked: false,
        }
    }

    #[test]
    fn an_edit_tooltip_must_fit_as_a_whole() {
        let name = |text: &[u16]| String::from_utf16(text).unwrap();
        assert_eq!(name(&exact_tip(c"Move    M", 10)), "Move    M");
        assert_eq!(name(&exact_tip(c"Move    M", 9)), "");
        assert_eq!(name(&exact_tip(c"Move    M", 5000)), "Move    M");
        assert_eq!(name(&exact_tip(c"", 1)), "");
        let _scene = Scene::new(c"Wall");
        let editing = EDITING.with(Rc::clone);
        let bar = Window::fake(0x80);
        // SAFETY: the fake handle names no window, and nothing is sent to
        // it by this test.
        editing.bar.set(unsafe { Bar::assume(bar) });
        editing.entries.replace(Rc::from([edit_button(0, false)]));
        let ask = |item: i32, out: &mut [u16; 12], lent: bool, capacity: i32| {
            let text = if lent { out.as_mut_ptr() } else { null_mut() };
            let mut record = tip(bar, item, text, capacity);
            // SAFETY: the local is a complete tooltip request from the
            // edit toolbar. Its buffer is writable for the stated
            // capacity, which is at most its length.
            unsafe { tools_notify((&raw mut record).cast()) }
        };
        let mut out = [7u16; 12];
        assert!(ask(EDIT_BASE, &mut out, true, 12));
        assert_eq!(name(wide_content(&out)), "Move    M");
        assert!(ask(EDIT_BASE, &mut out, true, 9));
        assert_eq!(out[0], 0);
        assert!(!ask(EDIT_BASE + 1, &mut out, true, 12));
        assert!(!ask(EDIT_BASE, &mut out, false, 12));
        // The edit toolbar is deaf while its buttons are replaced.
        editing.updating.set(true);
        assert!(!ask(EDIT_BASE, &mut out, true, 12));
    }

    #[test]
    fn edit_rows_wrap_by_width_and_stay_within_four() {
        let entries = [
            edit_button(0, false),
            edit_button(0, true),
            edit_button(1, false),
        ];
        let px = 24;
        let width = ui_px(4) + 3 * (px + ui_px(8)) + ui_px(18) + ui_px(10);
        assert_eq!(rows_for(&entries, px, width), 1);
        assert_eq!(rows_for(&entries, px, width - 1), 2);
        assert_eq!(rows_for(&entries, px, 1), 4);
        assert_eq!(rows_for(&entries, px, 0), 4);
        assert_eq!(rows_for(&entries, px, -50), 4);
        assert_eq!(rows_for(&[], px, 100), 1);
        assert_eq!(edit_height(px, None), px + ui_px(10));
        assert_eq!(edit_height(px, Some(1)), px + ui_px(10));
        assert_eq!(edit_height(px, Some(500)), 500 + ui_px(2));
        assert_eq!(edit_height(px, Some(i32::MAX)), i32::MAX);
        assert_eq!(context_button(&entries, EDIT_BASE + 2).unwrap().band, 1);
        assert!(context_button(&entries, EDIT_BASE + 3).is_none());
        assert!(context_button(&entries, EDIT_BASE - 1).is_none());
        assert!(context_button(&entries, i32::MIN).is_none());
    }
}
