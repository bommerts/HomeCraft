//! View tabs, tiled views and workspace editors.
//!
//! Every window here belongs to the editor thread, and almost every call
//! into Windows can run a window procedure that closes, replaces or
//! reorders views before the call returns. The rules that keep this safe:
//!
//! - A view slot is read by copy. No `RefCell` guard, drawing reader or
//!   camera reader is held across a call that can dispatch a message.
//! - A tab is remembered by its identity as well as its slot, and checked
//!   again after each such call.
//! - A record that Windows lends with a message is read and written one
//!   documented field at a time, through the `lent` module.

use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    rc::Rc,
};
// The plan owns slot zero. Visual order is independent of activation order.

// Window messages.
const WM_SIZE: u32 = 5;
const WM_PAINT: u32 = 15;
const WM_ERASEBKGND: u32 = 20;
const WM_CANCELMODE: u32 = 31;
const WM_SETFONT: u32 = 48;
const WM_NOTIFY: u32 = 78;
const WM_CONTEXTMENU: u32 = 123;
const WM_NCDESTROY: u32 = 130;
const WM_KEYDOWN: u32 = 256;
const WM_KEYUP: u32 = 257;
const WM_SYSKEYDOWN: u32 = 260;
const WM_COMMAND: u32 = 273;
const WM_HSCROLL: u32 = 276;
const WM_VSCROLL: u32 = 277;
const WM_MOUSEMOVE: u32 = 512;
const WM_LBUTTONDOWN: u32 = 513;
const WM_LBUTTONUP: u32 = 514;
const WM_LBUTTONDBLCLK: u32 = 515;
const WM_RBUTTONDOWN: u32 = 516;
const WM_MBUTTONDOWN: u32 = 519;
const WM_MOUSEWHEEL: u32 = 522;
const WM_MOUSEHWHEEL: u32 = 526;
const WM_CAPTURECHANGED: u32 = 533;
const WM_MOUSELEAVE: u32 = 675;
const WM_PRINTCLIENT: u32 = 792;
/// WM_APP + 50: a workspace editor reloads itself from the drawing.
const WORKSPACE_REFRESH: u32 = 32768 + 50;
/// WM_APP + 51: a workspace editor runs the command in its first parameter.
const WORKSPACE_COMMAND: u32 = 32768 + 51;
/// WM_APP + 53: the layout editor is offered a key press.
const WORKSPACE_KEY: u32 = 32768 + 53;

// Control messages and notifications.
const EM_SETSEL: u32 = 177;
const LB_GETCURSEL: u32 = 392;
const TCM_GETITEMCOUNT: u32 = 4864 + 4;
const TCM_DELETEITEM: u32 = 4864 + 8;
const TCM_GETITEMRECT: u32 = 4864 + 10;
const TCM_SETCURSEL: u32 = 4864 + 12;
const TCM_HITTEST: u32 = 4864 + 13;
const TCM_SETITEMSIZE: u32 = 4864 + 41;
const TCM_GETTOOLTIPS: u32 = 4864 + 45;
const TCM_GETITEMW: u32 = 4864 + 60;
const TCM_SETITEMW: u32 = 4864 + 61;
const TCM_INSERTITEMW: u32 = 4864 + 62;
const TTM_SETMAXTIPWIDTH: u32 = 1024 + 24;
const TTM_POP: u32 = 1024 + 28;
const TTN_GETDISPINFOW: u32 = -530i32 as u32;

// Mouse key flags, scroll bars and show commands.
const MK_LBUTTON: u64 = 1;
const MK_SHIFT: u64 = 4;
const SB_HORZ: i32 = 0;
const SB_VERT: i32 = 1;
const SW_HIDE: i32 = 0;
const SW_SHOWNA: i32 = 8;
const WS_HSCROLL: i64 = 0x0010_0000;
const WS_VSCROLL: i64 = 0x0020_0000;

// Virtual keys.
const VK_BACK: i32 = 8;
const VK_RETURN: i32 = 13;
const VK_SHIFT: i32 = 16;
const VK_CONTROL: i32 = 17;
const VK_MENU: i32 = 18;
const VK_ESCAPE: i32 = 27;
const KEY_F: i32 = 70;

/// The caption of one tab, with its terminator.
type CaptionText = [u16; 576];

/// A mouse press or wheel turn that a tile hands on to the live camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerKind {
    Press,
    DoublePress,
    RightPress,
    MiddlePress,
    Wheel,
}

impl PointerKind {
    fn decode(msg: u32) -> Option<Self> {
        Some(match msg {
            WM_LBUTTONDOWN => Self::Press,
            WM_LBUTTONDBLCLK => Self::DoublePress,
            WM_RBUTTONDOWN => Self::RightPress,
            WM_MBUTTONDOWN => Self::MiddlePress,
            WM_MOUSEWHEEL => Self::Wheel,
            _ => return None,
        })
    }

    fn message(self) -> u32 {
        match self {
            Self::Press => WM_LBUTTONDOWN,
            Self::DoublePress => WM_LBUTTONDBLCLK,
            Self::RightPress => WM_RBUTTONDOWN,
            Self::MiddlePress => WM_MBUTTONDOWN,
            Self::Wheel => WM_MOUSEWHEEL,
        }
    }
}

/// Window handles and the calls this file makes on them.
mod win {
    use super::{
        CaptionText, PointerKind, EM_SETSEL, LB_GETCURSEL, TCM_DELETEITEM, TCM_GETITEMCOUNT,
        TCM_GETITEMRECT, TCM_GETITEMW, TCM_GETTOOLTIPS, TCM_HITTEST, TCM_INSERTITEMW,
        TCM_SETCURSEL, TCM_SETITEMSIZE, TCM_SETITEMW, TTM_POP, TTM_SETMAXTIPWIDTH, WM_COMMAND,
        WM_SETFONT, WORKSPACE_COMMAND, WORKSPACE_KEY, WORKSPACE_REFRESH,
    };
    use crate::*;

    /// A window handle. Windows checks a handle on every call and fails
    /// for one that is stale or names something else, so keeping, comparing
    /// or passing one cannot damage memory. A call can still run window
    /// procedures before it returns. Hold no borrow of a view slot, the
    /// drawing or the camera across any method here.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Hwnd(*mut c_void);

    impl Default for Hwnd {
        fn default() -> Self {
            Self::NONE
        }
    }

    /// The window classes whose children this file creates. None of them
    /// reads a creation parameter.
    #[derive(Clone, Copy)]
    pub(super) enum ChildClass {
        Static,
        Button,
        Tooltips,
    }

    /// The messages this file sends whose parameters are numbers or
    /// handles. None of them makes the receiver follow an address.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Plain {
        /// A font handle and a redraw flag.
        SetFont,
        /// A command ID with its notification code, and a control handle.
        Command,
        /// Two character positions in an edit control.
        SelectText,
        /// Asks a list box for its selected row.
        ListSelection,
        WorkspaceRefresh,
        /// A command ID.
        WorkspaceCommand,
        /// A virtual key and its repeat bits.
        WorkspaceKey,
        /// Key flags and a packed position.
        Pointer(PointerKind),
    }

    impl Plain {
        fn code(self) -> u32 {
            match self {
                Self::SetFont => WM_SETFONT,
                Self::Command => WM_COMMAND,
                Self::SelectText => EM_SETSEL,
                Self::ListSelection => LB_GETCURSEL,
                Self::WorkspaceRefresh => WORKSPACE_REFRESH,
                Self::WorkspaceCommand => WORKSPACE_COMMAND,
                Self::WorkspaceKey => WORKSPACE_KEY,
                Self::Pointer(kind) => kind.message(),
            }
        }
    }

    impl Hwnd {
        pub(super) const NONE: Self = Self(null_mut());

        pub(super) fn from_raw(handle: *mut c_void) -> Self {
            Self(handle)
        }

        pub(super) fn raw(self) -> *mut c_void {
            self.0
        }

        pub(super) fn is_null(self) -> bool {
            self.0.is_null()
        }

        /// Create a child window of a system class. No window is returned
        /// when the text lacks its terminator or creation fails.
        pub(super) fn create_child(
            parent: Hwnd,
            class: ChildClass,
            text: Option<&[u16]>,
            styles: (u32, u32),
            bounds: [i32; 4],
            id: usize,
        ) -> Hwnd {
            if !on_editor_thread() || text.is_some_and(|text| !text.contains(&0)) {
                return Self::NONE;
            }
            let class = match class {
                ChildClass::Static => wide_ptr!("STATIC"),
                ChildClass::Button => wide_ptr!("BUTTON"),
                ChildClass::Tooltips => wide_ptr!("tooltips_class32"),
            };
            let text = text.map_or(null_mut(), |text| text.as_ptr().cast_mut());
            let (ex, style) = styles;
            let [x, y, w, h] = bounds;
            let id = std::ptr::without_provenance_mut(id);
            let (module, none) = (app().instance.get(), null_mut());
            // SAFETY: the class name is static and the optional text is
            // terminated, as checked above. Windows copies both. A child
            // ID is a number in the menu parameter, and these classes
            // take no creation data.
            Self(unsafe {
                CreateWindowExW(
                    ex, class, text, style, x, y, w, h, parent.0, id, module, none,
                )
            })
        }

        pub(super) fn place(self, x: i32, y: i32, width: i32, height: i32, repaint: bool) {
            // SAFETY: a handle and five numbers.
            unsafe {
                MoveWindow(self.0, x, y, width, height, i32::from(repaint));
            }
        }

        pub(super) fn show(self, command: i32) {
            // SAFETY: a handle and a show command.
            unsafe {
                ShowWindow(self.0, command);
            }
        }

        /// Ask for the whole client area to be painted again, unerased.
        pub(super) fn invalidate(self) {
            // SAFETY: a null rectangle selects the whole client area.
            unsafe {
                InvalidateRect(self.0, null_mut(), 0);
            }
        }

        pub(super) fn client_rect(self) -> Option<tagRECT> {
            let mut rect = tagRECT::default();
            // SAFETY: Windows fills only this local rectangle.
            (unsafe { GetClientRect(self.0, &mut rect) } != 0).then_some(rect)
        }

        pub(super) fn screen_rect(self) -> Option<tagRECT> {
            let mut rect = tagRECT::default();
            // SAFETY: Windows fills only this local rectangle.
            (unsafe { GetWindowRect(self.0, &mut rect) } != 0).then_some(rect)
        }

        /// Convert a screen rectangle to this window's client coordinates.
        pub(super) fn screen_to_client_rect(self, rect: tagRECT) -> tagRECT {
            let mut corners = [
                tagPOINT {
                    x: rect.left,
                    y: rect.top,
                },
                tagPOINT {
                    x: rect.right,
                    y: rect.bottom,
                },
            ];
            // SAFETY: Windows maps exactly the two local points.
            unsafe {
                MapWindowPoints(null_mut(), self.0, corners.as_mut_ptr(), 2);
            }
            tagRECT {
                left: corners[0].x,
                top: corners[0].y,
                right: corners[1].x,
                bottom: corners[1].y,
            }
        }

        pub(super) fn to_screen(self, mut point: tagPOINT) -> Option<tagPOINT> {
            // SAFETY: Windows converts only this local point.
            (unsafe { ClientToScreen(self.0, &mut point) } != 0).then_some(point)
        }

        pub(super) fn to_client(self, mut point: tagPOINT) -> Option<tagPOINT> {
            // SAFETY: Windows converts only this local point.
            (unsafe { ScreenToClient(self.0, &mut point) } != 0).then_some(point)
        }

        /// The child control with this ID, or no window.
        pub(super) fn child(self, id: i32) -> Hwnd {
            // SAFETY: a handle and a number.
            Self(unsafe { GetDlgItem(self.0, id) })
        }

        pub(super) fn parent(self) -> Hwnd {
            // SAFETY: a handle only.
            Self(unsafe { GetParent(self.0) })
        }

        /// True if `other` is a descendant of this window.
        pub(super) fn contains(self, other: Hwnd) -> bool {
            // SAFETY: two handles.
            unsafe { IsChild(self.0, other.0) != 0 }
        }

        pub(super) fn visible(self) -> bool {
            // SAFETY: a handle only.
            unsafe { IsWindowVisible(self.0) != 0 }
        }

        pub(super) fn focus(self) {
            // SAFETY: a handle only. Focus changes notify both windows.
            unsafe {
                SetFocus(self.0);
            }
        }

        /// Destroy a window of this thread, with all of its children.
        pub(super) fn destroy(self) {
            // SAFETY: a handle only. Windows refuses a window that this
            // thread does not own.
            unsafe {
                DestroyWindow(self.0);
            }
        }

        /// The window style bits.
        pub(super) fn style(self) -> i64 {
            // SAFETY: a handle and the index of the style word.
            unsafe { GetWindowLongPtrW(self.0, -16) }
        }

        /// The class name, cut to 63 units, or an empty name.
        pub(super) fn class_name(self) -> [u16; 64] {
            let mut class = [0u16; 64];
            // SAFETY: Windows writes at most the 64 units of this buffer.
            unsafe {
                GetClassNameW(self.0, class.as_mut_ptr(), class.len() as i32);
            }
            class
        }

        pub(super) fn has_capture(self) -> bool {
            // SAFETY: reads this thread's mouse capture.
            unsafe { GetCapture() == self.0 }
        }

        pub(super) fn capture(self) {
            // SAFETY: a handle only. The previous owner is notified.
            unsafe {
                SetCapture(self.0);
            }
        }

        /// Release this thread's mouse capture, whichever window has it.
        pub(super) fn release_capture() {
            // SAFETY: no arguments. The owner is notified.
            unsafe {
                ReleaseCapture();
            }
        }

        /// Ask for one WM_MOUSELEAVE when the pointer leaves the window.
        pub(super) fn track_leave(self) {
            let mut track = tagTRACKMOUSEEVENT {
                cbSize: size_of::<tagTRACKMOUSEEVENT>() as u32,
                dwFlags: 2,
                hwndTrack: self.0,
                dwHoverTime: 0,
            };
            // SAFETY: Windows copies this local request.
            unsafe {
                TrackMouseEvent(&mut track);
            }
        }

        pub(super) fn show_scroll_bar(self, bar: i32, show: bool) {
            // SAFETY: a handle and two numbers.
            unsafe {
                ShowScrollBar(self.0, bar, i32::from(show));
            }
        }

        /// The range, page, position and tracking position of a scroll bar.
        pub(super) fn scroll_info(self, bar: i32) -> Option<tagSCROLLINFO> {
            let mut info = tagSCROLLINFO {
                cbSize: size_of::<tagSCROLLINFO>() as u32,
                fMask: 1 | 2 | 4 | 16,
                ..Default::default()
            };
            // SAFETY: Windows fills only this local, sized record.
            (unsafe { GetScrollInfo(self.0, bar, &mut info) } != 0).then_some(info)
        }

        /// Set a scroll bar's range, starting at zero, and its page size.
        pub(super) fn set_scroll_range(self, bar: i32, max: i32, page: u32) {
            let mut info = tagSCROLLINFO {
                cbSize: size_of::<tagSCROLLINFO>() as u32,
                fMask: 1 | 2,
                nMin: 0,
                nMax: max,
                nPage: page,
                ..Default::default()
            };
            // SAFETY: Windows reads only this local, sized record.
            unsafe {
                SetScrollInfo(self.0, bar, &mut info, 1);
            }
        }

        /// Move a scroll bar. Windows keeps the position within its range.
        pub(super) fn set_scroll_info_pos(self, bar: i32, pos: i32) {
            let mut info = tagSCROLLINFO {
                cbSize: size_of::<tagSCROLLINFO>() as u32,
                fMask: 4,
                nPos: pos,
                ..Default::default()
            };
            // SAFETY: Windows reads only this local, sized record.
            unsafe {
                SetScrollInfo(self.0, bar, &mut info, 1);
            }
        }

        pub(super) fn scroll_pos(self, bar: i32) -> i32 {
            // SAFETY: a handle and a number.
            unsafe { GetScrollPos(self.0, bar) }
        }

        pub(super) fn set_scroll_pos(self, bar: i32, pos: i32) {
            // SAFETY: a handle and three numbers.
            unsafe {
                SetScrollPos(self.0, bar, pos, 1);
            }
        }

        /// Send a message that carries no address and wait for the reply.
        pub(super) fn send(self, message: Plain, wp: u64, lp: i64) -> i64 {
            // SAFETY: every `Plain` message takes numbers or handles, so
            // the receiver has no address to follow.
            unsafe { SendMessageW(self.0, message.code(), wp, lp) }
        }

        /// As `send`, to the child control with this ID.
        pub(super) fn send_to_child(self, id: i32, message: Plain, wp: u64, lp: i64) -> i64 {
            // SAFETY: as for `send`.
            unsafe { SendDlgItemMessageW(self.0, id, message.code(), wp, lp) }
        }

        /// Queue a message that carries no address.
        pub(super) fn post(self, message: Plain, wp: u64, lp: i64) {
            // SAFETY: as for `send`. Nothing is lent to the queue.
            unsafe {
                PostMessageW(self.0, message.code(), wp, lp);
            }
        }
    }

    /// The pointer position on the screen.
    pub(super) fn cursor_position() -> Option<tagPOINT> {
        let mut at = tagPOINT::default();
        // SAFETY: Windows fills only this local point.
        (unsafe { GetCursorPos(&mut at) } != 0).then_some(at)
    }

    /// The editor's tab control. Its messages lend records to the control,
    /// so one is made only for a window of the tab control class.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) struct TabControl(Hwnd);

    impl TabControl {
        /// The tab control registered with the editor, on its thread.
        pub(super) fn of_editor() -> Option<Self> {
            if !on_editor_thread() {
                return None;
            }
            let window = Hwnd(app().tab.get());
            (!window.is_null()
                && same_windows_text(&window.class_name(), wide_str!("SysTabControl32")))
            .then_some(Self(window))
        }

        pub(super) fn window(self) -> Hwnd {
            self.0
        }

        fn send(self, message: u32, wp: u64, lp: i64) -> i64 {
            // SAFETY: the receiver is a tab control. Each caller below
            // passes numbers, or a local record of the type the control
            // documents for that message, for this synchronous call only.
            unsafe { SendMessageW(self.0 .0, message, wp, lp) }
        }

        /// The tooltip window the control created, if it has one.
        pub(super) fn tooltips(self) -> Option<Tooltips> {
            let window = Hwnd(std::ptr::with_exposed_provenance_mut(
                self.send(TCM_GETTOOLTIPS, 0, 0) as usize,
            ));
            (!window.is_null()).then_some(Tooltips(window))
        }

        /// The control's own count of its tabs.
        pub(super) fn item_count(self) -> i64 {
            self.send(TCM_GETITEMCOUNT, 0, 0)
        }

        pub(super) fn delete_item(self, index: usize) -> bool {
            self.send(TCM_DELETEITEM, index as u64, 0) != 0
        }

        /// The number stored with a tab and the caption the control
        /// copied out for it.
        pub(super) fn item(self, index: usize) -> Option<(i64, CaptionText)> {
            let mut text: CaptionText = [0; 576];
            let mut item = tagTCITEMW {
                mask: 1 | 8,
                pszText: text.as_mut_ptr(),
                cchTextMax: text.len() as i32,
                ..Default::default()
            };
            let found = self.send(TCM_GETITEMW, index as u64, &raw mut item as i64);
            // Only the local buffer is read. The control may answer with
            // an address of its own, which is never followed.
            (found != 0).then_some((item.lParam, text))
        }

        /// Replace or insert a tab. The raw reply is zero for a failed
        /// replacement and negative for a failed insertion.
        pub(super) fn write_item(
            self,
            index: usize,
            insert: bool,
            text: &mut CaptionText,
            tag: i64,
        ) -> i64 {
            if !text.contains(&0) {
                return if insert { -1 } else { 0 };
            }
            let mut item = tagTCITEMW {
                mask: 1 | 8,
                pszText: text.as_mut_ptr(),
                cchTextMax: text.len() as i32,
                lParam: tag,
                ..Default::default()
            };
            let message = if insert {
                TCM_INSERTITEMW
            } else {
                TCM_SETITEMW
            };
            self.send(message, index as u64, &raw mut item as i64)
        }

        pub(super) fn select(self, index: u64) {
            self.send(TCM_SETCURSEL, index, 0);
        }

        /// The index of the tab under a client point, or -1.
        pub(super) fn hit_test(self, at: tagPOINT) -> i64 {
            let mut hit = tagTCHITTESTINFO {
                pt: at,
                ..Default::default()
            };
            self.send(TCM_HITTEST, 0, &raw mut hit as i64)
        }

        pub(super) fn item_rect(self, index: usize) -> Option<tagRECT> {
            let mut rect = tagRECT::default();
            (self.send(TCM_GETITEMRECT, index as u64, &raw mut rect as i64) != 0).then_some(rect)
        }

        /// Set the fixed size of every tab. Each extent keeps 16 bits.
        pub(super) fn set_item_size(self, width: i32, height: i32) {
            let packed = u32::from(width as u16) | (u32::from(height as u16) << 16);
            self.send(TCM_SETITEMSIZE, 0, i64::from(packed));
        }
    }

    /// The tooltip window of the tab control.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) struct Tooltips(Hwnd);

    impl Tooltips {
        pub(super) fn window(self) -> Hwnd {
            self.0
        }

        /// Hide a tip that is showing.
        pub(super) fn pop(self) {
            // SAFETY: the tab control returned this tooltip window, and
            // the request has no parameters.
            unsafe {
                SendMessageW(self.0 .0, TTM_POP, 0, 0);
            }
        }

        /// Wrap tips at this many pixels.
        pub(super) fn set_max_width(self, pixels: i32) {
            // SAFETY: as for `pop`, with a width in place of an address.
            unsafe {
                SendMessageW(self.0 .0, TTM_SETMAXTIPWIDTH, 0, i64::from(pixels));
            }
        }
    }
}
use win::{cursor_position, ChildClass, Hwnd, Plain, TabControl};

/// What Windows lends for the length of one message. Nothing outside this
/// module can make one of these values or change the address inside it,
/// so every read or write of a lent record starts from the parameter of a
/// message that is still being dispatched.
mod lent {
    use super::{Hwnd, WM_NOTIFY};
    use crate::*;
    use std::{marker::PhantomData, ptr::NonNull};

    /// One call of a subclass procedure, with its unchanged arguments.
    pub(super) struct Delivery<'m> {
        window: Hwnd,
        msg: u32,
        wp: u64,
        lp: i64,
        frame: &'m (),
    }

    impl<'m> Delivery<'m> {
        /// # Safety
        /// These are the unchanged arguments of a subclass procedure call
        /// that lasts for as long as `frame` is borrowed.
        pub(super) unsafe fn new(
            frame: &'m (),
            window: *mut c_void,
            msg: u32,
            wp: u64,
            lp: i64,
        ) -> Self {
            Self {
                window: Hwnd::from_raw(window),
                msg,
                wp,
                lp,
                frame,
            }
        }

        pub(super) fn window(&self) -> Hwnd {
            self.window
        }

        /// The message number and its two parameters, as plain numbers.
        pub(super) fn parts(&self) -> (u32, u64, i64) {
            (self.msg, self.wp, self.lp)
        }

        /// The record a child control lends with WM_NOTIFY.
        pub(super) fn notice(&self) -> Option<Notice<'m>> {
            if self.msg != WM_NOTIFY {
                return None;
            }
            let record = std::ptr::with_exposed_provenance_mut(self.lp as usize);
            // SAFETY: by `new` this is a WM_NOTIFY being dispatched, whose
            // parameter is the sender's record or null.
            unsafe { Notice::borrow(self.frame, record) }
        }

        /// Begin painting for WM_PAINT or WM_PRINTCLIENT.
        pub(super) fn painting(&self) -> Option<Painting<'m>> {
            // SAFETY: by `new` this is a real message for this window on
            // its own thread. The session ends before the frame does.
            let session = unsafe { PaintSession::begin(self.window.raw(), self.msg, self.wp) }?;
            Some(Painting {
                session,
                frame: PhantomData,
            })
        }

        /// Let the rest of the window's procedures handle the message.
        pub(super) fn pass_on(self) -> i64 {
            // SAFETY: by `new` these are the arguments this subclass
            // procedure received, and its frame is still running.
            unsafe { DefSubclassProc(self.window.raw(), self.msg, self.wp, self.lp) }
        }
    }

    /// A paint request that ends when this value is dropped.
    pub(super) struct Painting<'m> {
        session: PaintSession,
        frame: PhantomData<&'m ()>,
    }

    impl Painting<'_> {
        pub(super) fn dc(&self) -> Dc<'_> {
            Dc {
                handle: self.session.dc(),
                lent: PhantomData,
            }
        }
    }

    /// A device context that stays valid while `'m` lasts.
    #[derive(Clone, Copy)]
    pub(super) struct Dc<'m> {
        handle: *mut c_void,
        lent: PhantomData<&'m ()>,
    }

    impl Dc<'_> {
        pub(super) fn raw(&self) -> *mut c_void {
            self.handle
        }

        /// Draw with the context's state saved, and restore it after.
        /// None if the state could not be saved.
        pub(super) fn saved<R>(&self, draw: impl FnOnce(&mut gdi::SavedDc) -> R) -> Option<R> {
            // SAFETY: the context is lent for longer than this call, and
            // the saved level is restored before `saved` returns.
            let mut state = unsafe { gdi::SavedDc::save(self.handle) }?;
            Some(draw(&mut state))
        }
    }

    /// A notification record lent by a control, which keeps it allocated
    /// until the message returns. Only the header that begins every such
    /// record is copied here, one field at a time.
    #[derive(Clone, Copy)]
    pub(super) struct Notice<'m> {
        record: NonNull<tagNMHDR>,
        from: Hwnd,
        id: u64,
        code: u32,
        lent: PhantomData<&'m tagNMHDR>,
    }

    impl<'m> Notice<'m> {
        /// # Safety
        /// `record` is null, or the record of a notification that stays
        /// allocated and unshared for `'m`. A record whose code is a
        /// tooltip's request for display text is that whole, writable
        /// request.
        pub(super) unsafe fn borrow(_frame: &'m (), record: *mut tagNMHDR) -> Option<Self> {
            let record = NonNull::new(record)?;
            let header = record.as_ptr();
            // SAFETY: every sender fills in the header that begins its
            // record. Each field is copied without borrowing the record
            // or assuming its alignment.
            let (from, id, code) = unsafe {
                (
                    (&raw const (*header).hwndFrom).read_unaligned(),
                    (&raw const (*header).idFrom).read_unaligned(),
                    (&raw const (*header).code).read_unaligned(),
                )
            };
            Some(Self {
                record,
                from: Hwnd::from_raw(from),
                id,
                code,
                lent: PhantomData,
            })
        }

        /// The window that sent the record.
        pub(super) fn from(&self) -> Hwnd {
            self.from
        }

        /// The sender's ID, or the tool a tooltip asks about.
        pub(super) fn id(&self) -> u64 {
            self.id
        }

        pub(super) fn code(&self) -> u32 {
            self.code
        }

        /// The text field of a tooltip's request for display text. None
        /// unless the code says this is such a request.
        pub(super) fn tip(&self) -> Option<TipText<'m>> {
            (self.code == super::TTN_GETDISPINFOW).then_some(TipText {
                record: self.record.cast(),
                lent: PhantomData,
            })
        }
    }

    /// The writable text address of one tooltip request.
    pub(super) struct TipText<'m> {
        record: NonNull<tagNMTTDISPINFOW>,
        lent: PhantomData<&'m tagNMTTDISPINFOW>,
    }

    impl TipText<'_> {
        /// Point the tip at terminated text that outlives the request.
        /// The tooltip reads it after the notification returns, so only
        /// static text is accepted. Text without a terminator is refused.
        pub(super) fn set(self, text: &'static [u16]) -> bool {
            if !text.contains(&0) {
                return false;
            }
            // SAFETY: the text is static and terminated, as checked above.
            unsafe { self.set_raw(text.as_ptr().cast_mut()) };
            true
        }

        /// # Safety
        /// `text` is terminated and stays readable and unchanged until the
        /// tooltip has copied it, which it does when the request returns.
        pub(super) unsafe fn set_raw(self, text: *mut u16) {
            let record = self.record.as_ptr();
            // SAFETY: by `Notice::borrow` a text request lends this whole
            // record for writing. Only the one field is stored, without
            // borrowing the record or assuming its alignment.
            unsafe { (&raw mut (*record).lpszText).write_unaligned(text) };
        }
    }

    /// The fields of an owner draw record that a tab control fills in,
    /// copied one at a time.
    #[derive(Clone, Copy)]
    pub(super) struct DrawItem<'m> {
        control: Hwnd,
        item: u32,
        rect: tagRECT,
        dc: *mut c_void,
        lent: PhantomData<&'m tagDRAWITEMSTRUCT>,
    }

    impl<'m> DrawItem<'m> {
        /// # Safety
        /// `record` is null or the record of an owner draw request whose
        /// device context stays valid for `'m`.
        pub(super) unsafe fn read(_frame: &'m (), record: *mut tagDRAWITEMSTRUCT) -> Option<Self> {
            let record = NonNull::new(record)?.as_ptr();
            // SAFETY: an owner drawn control states its window, item,
            // bounds and context. The item data, which no code here
            // stores with a tab, is never read.
            unsafe {
                Some(Self {
                    control: Hwnd::from_raw((&raw const (*record).hwndItem).read_unaligned()),
                    item: (&raw const (*record).itemID).read_unaligned(),
                    rect: (&raw const (*record).rcItem).read_unaligned(),
                    dc: (&raw const (*record).hDC).read_unaligned(),
                    lent: PhantomData,
                })
            }
        }

        pub(super) fn control(&self) -> Hwnd {
            self.control
        }

        pub(super) fn item(&self) -> u32 {
            self.item
        }

        pub(super) fn rect(&self) -> tagRECT {
            self.rect
        }

        pub(super) fn dc(&self) -> Dc<'m> {
            Dc {
                handle: self.dc,
                lent: PhantomData,
            }
        }
    }
}
use lent::{Dc, Delivery, DrawItem, Notice};

impl TabOrder {
    fn len(&self) -> Option<usize> {
        usize::try_from(self.n)
            .ok()
            .filter(|&n| n <= self.order.len())
    }

    fn at(&self, index: usize) -> Option<i32> {
        self.order[..self.len()?]
            .get(index)
            .copied()
            .filter(|slot| (0..VIEW_LIMIT - VIEW_FIRST).contains(slot))
    }
    fn position(&self, slot: i32) -> Option<usize> {
        self.order[..self.len()?].iter().position(|&id| id == slot)
    }

    fn touch(&mut self, slot: i32) -> bool {
        let Some(n) = self.len() else {
            return false;
        };
        if !(0..VIEW_LIMIT - VIEW_FIRST).contains(&slot) {
            return false;
        }
        let pos = if let Some(i) = self.recent[..n].iter().position(|&id| id == slot) {
            i
        } else {
            let Some(dest) = self.order.get_mut(n) else {
                return false;
            };
            *dest = slot;
            self.n += 1;
            n
        };
        self.recent[..=pos].rotate_right(1);
        self.recent[0] = slot;
        true
    }

    fn forget(&mut self, slot: i32) -> bool {
        if slot == 0 {
            return false;
        }
        let Some(pos) = self.position(slot) else {
            return false;
        };
        let n = self.n as usize;
        let Some(recent) = self.recent[..n].iter().position(|&id| id == slot) else {
            return false;
        };
        self.order.copy_within(pos + 1..n, pos);
        self.recent.copy_within(recent + 1..n, recent);
        self.n -= 1;
        true
    }

    fn cycle(&self, step: i32) -> i32 {
        let Some(n) = self.len().filter(|&n| n > 0) else {
            return -1;
        };
        let Some(pos) = self.position(self.recent[0]) else {
            return self.order[0];
        };
        let next = (pos as i64 + i64::from(step)).rem_euclid(n as i64);
        self.order[next as usize]
    }

    fn reorder(&mut self, slot: i32, before: i32) -> bool {
        if slot == before {
            return false;
        }
        let Some(from) = self.position(slot) else {
            return false;
        };
        let to = self.position(before).unwrap_or(self.n as usize);
        if from < to {
            self.order[from..to].rotate_left(1);
        } else {
            self.order[to..=from].rotate_right(1);
        }
        true
    }
}

/// Apply one change to a tab list lent by the native host. The list is
/// copied in, and copied back only when the change succeeds, so no Rust
/// reference to the host's storage is ever formed.
///
/// # Safety
/// `tabs` is null or valid for reading and writing one tab list.
unsafe fn edit_native_tabs(
    tabs: *mut TabOrder,
    change: impl FnOnce(&mut TabOrder) -> bool,
) -> bool {
    if tabs.is_null() {
        return false;
    }
    // SAFETY: the caller lends a readable list. It is plain numbers.
    let mut order = unsafe { tabs.read_unaligned() };
    let done = change(&mut order);
    if done {
        // SAFETY: the caller lends the same storage for writing.
        unsafe { tabs.write_unaligned(order) };
    }
    done
}

/// # Safety
/// A non-null pointer must give exclusive access to an initialized tab list.
#[no_mangle]
pub unsafe extern "C" fn tab_touch(tabs: *mut TabOrder, slot: i32) -> bool {
    // SAFETY: the caller lends exclusive access to an initialized list.
    unsafe { edit_native_tabs(tabs, |tabs| tabs.touch(slot)) }
}

/// # Safety
/// A non-null pointer must give exclusive access to an initialized tab list.
#[no_mangle]
pub unsafe extern "C" fn tab_forget(tabs: *mut TabOrder, slot: i32) -> bool {
    // SAFETY: the caller lends exclusive access to an initialized list.
    unsafe { edit_native_tabs(tabs, |tabs| tabs.forget(slot)) }
}

/// # Safety
/// A non-null pointer must refer to a readable tab list for this call.
#[no_mangle]
pub unsafe extern "C" fn tab_cycle(tabs: *const TabOrder, step: i32) -> i32 {
    if tabs.is_null() {
        return -1;
    }
    // SAFETY: the caller lends a readable, initialized list for this call.
    unsafe { tabs.read_unaligned() }.cycle(step)
}

/// # Safety
/// A non-null pointer must give exclusive access to an initialized tab list.
#[no_mangle]
pub unsafe extern "C" fn tab_reorder(tabs: *mut TabOrder, slot: i32, before: i32) -> bool {
    // SAFETY: the caller lends exclusive access to an initialized list.
    unsafe { edit_native_tabs(tabs, |tabs| tabs.reorder(slot, before)) }
}

#[test]
fn malformed_tab_counts_do_not_change_storage() {
    for n in [-1, 33, i32::MAX] {
        let mut tabs = TabOrder {
            n,
            ..Default::default()
        };
        let original = tabs;
        assert!(!tabs.touch(1));
        assert!(!tabs.forget(1));
        assert!(!tabs.reorder(0, 1));
        assert_eq!(tabs.cycle(i32::MIN), -1);
        assert_eq!(tabs, original);
    }
}

#[test]
fn tab_order_is_independent_of_activation_history() {
    let mut tabs = TabOrder::default();
    for id in 0..32 {
        assert!(tabs.touch(id));
    }
    assert!(!tabs.touch(32));
    assert!(tabs.touch(2));
    let recent = tabs.recent;
    assert!(tabs.reorder(2, 0));
    assert_eq!(tabs.cycle(i32::MAX), 31);
    assert_eq!(tabs.cycle(i32::MIN), 2);
    assert_eq!(tabs.recent, recent);
    assert!(tabs.reorder(2, -1));
    assert_eq!(tabs.cycle(1), 0);
    assert!(!tabs.forget(0));
    assert!(tabs.forget(2));
    assert_eq!(tabs.recent[0], 31);
}

#[test]
fn native_tab_lists_are_copied_without_assuming_alignment() {
    // One spare byte in front puts the list at an odd address.
    let mut bytes = [0u8; size_of::<TabOrder>() + 1];
    let tabs = bytes.as_mut_ptr().wrapping_add(1).cast::<TabOrder>();
    // SAFETY: the buffer holds one list of plain numbers.
    let read = || unsafe { tabs.read_unaligned() };
    // SAFETY: a null list is allowed.
    unsafe {
        assert!(!tab_touch(std::ptr::null_mut(), 1));
        assert!(!tab_forget(std::ptr::null_mut(), 1));
        assert!(!tab_reorder(std::ptr::null_mut(), 1, 0));
        assert_eq!(tab_cycle(std::ptr::null(), 1), -1);
    }
    // SAFETY: the buffer lends one zeroed list, which is a valid one.
    unsafe {
        for slot in [0, 5, 9] {
            assert!(tab_touch(tabs, slot));
        }
        assert!(!tab_touch(tabs, -1));
    }
    let before = read();
    // SAFETY: as above. A refused change writes nothing back.
    unsafe {
        assert!(!tab_touch(tabs, 32) && !tab_forget(tabs, 0) && !tab_reorder(tabs, 7, 0));
    }
    assert_eq!(read(), before);
    assert_eq!((before.n, before.order[..3].to_vec()), (3, vec![0, 5, 9]));
    // SAFETY: as above.
    unsafe {
        assert_eq!(tab_cycle(tabs, 1), 0);
        assert!(tab_reorder(tabs, 9, 0));
    }
    assert_eq!(read().order[..3], [9, 0, 5]);
    // SAFETY: as above.
    assert!(unsafe { tab_forget(tabs, 5) });
    assert_eq!(read().n, 2);
    assert_eq!(bytes[0], 0);
}

#[no_mangle]
pub extern "C" fn tile_cell(r: tagRECT, n: i32, i: i32, horizontal: bool) -> tagRECT {
    if n <= 1 || n > VIEW_LIMIT - VIEW_FIRST || i < 0 || i >= n {
        return r;
    }
    let major = if n <= 3 { n } else { (n + 1) / 2 };
    let minor = (n + major - 1) / major;
    let (cols, rows, col, row) = if horizontal {
        (minor, major, i % minor, i / minor)
    } else {
        (major, minor, i / minor, i % minor)
    };
    let x = if i == n - 1 && horizontal {
        cols
    } else {
        col + 1
    };
    let y = if i == n - 1 && !horizontal {
        rows
    } else {
        row + 1
    };
    // Even a full signed coordinate span times 32 fits in i64. Each
    // result lies between its endpoints, with the same integer rounding.
    let edge = |start: i32, end: i32, index: i32, total: i32| {
        let base = i64::from(start);
        (base + (i64::from(end) - base) * i64::from(index) / i64::from(total)) as i32
    };
    tagRECT {
        left: edge(r.left, r.right, col, cols),
        top: edge(r.top, r.bottom, row, rows),
        right: edge(r.left, r.right, x, cols),
        bottom: edge(r.top, r.bottom, y, rows),
    }
}

/// A read-only pose can be in use by a tile, camera export or prompt
/// while a nested callback closes its tab. Each reader owns a snapshot.
#[derive(Clone, Default)]
pub(crate) struct CameraPose(Option<Rc<crate::json::Owned>>);

impl CameraPose {
    fn same(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    fn snapshot(source: PlanRef<'_>) -> Self {
        Self(source.duplicate().map(Rc::new))
    }

    pub(crate) fn view(&self) -> PlanRef<'_> {
        self.0
            .as_ref()
            .map_or_else(PlanRef::empty, |pose| pose.view())
    }

    // The source remains owned by this handle. Use only with native
    // readers that neither mutate the pose nor keep the pointer.
    pub(crate) fn as_ptr(&self) -> *mut Json {
        self.0
            .as_ref()
            .map_or(null_mut(), |pose| pose.as_ptr().cast_mut())
    }
}

/// Data a native workspace handed over, with the routine that releases
/// it. The routine runs at most once, however many copies of the view
/// share this record.
struct NativeData(Cell<Option<(*mut c_void, unsafe extern "C" fn(*mut c_void))>>);

impl NativeData {
    /// # Safety
    /// `dispose` may be called once with `data`, on this thread, at any
    /// later time.
    unsafe fn new(data: *mut c_void, dispose: unsafe extern "C" fn(*mut c_void)) -> Rc<Self> {
        Rc::new(Self(Cell::new(Some((data, dispose)))))
    }

    /// Hand the data back to its owner's routine, the first time only.
    fn release(&self) {
        if let Some((data, dispose)) = self.0.take() {
            // SAFETY: by `new` the routine accepts this data once, and
            // emptying the cell first rules out a second call.
            unsafe { dispose(data) };
        }
    }
}

#[derive(Clone)]
struct View {
    // Differentiate a closed tab from a later user of the same slot.
    identity: Rc<()>,
    kind: i32,
    pose: CameraPose,
    saved_stamp: u64,
    label: [u16; 180],
    still: Hwnd,
    child: Hwnd,
    editor: Hwnd,
    head: Hwnd,
    binding: Option<Rc<WorkspaceBinding>>,
    native: Option<Rc<NativeData>>,
    minimum: tagSIZE,
    minimum_dpi: i32,
    wheel: [i32; 2],
    resizing: bool,
    moved: bool,
    walker: bool,
}
impl Default for View {
    fn default() -> Self {
        Self {
            identity: Rc::new(()),
            kind: Default::default(),
            pose: Default::default(),
            saved_stamp: Default::default(),
            label: [Default::default(); 180],
            still: Default::default(),
            child: Default::default(),
            editor: Default::default(),
            head: Default::default(),
            binding: None,
            native: None,
            minimum: Default::default(),
            minimum_dpi: Default::default(),
            wheel: [Default::default(); 2],
            resizing: Default::default(),
            moved: Default::default(),
            walker: Default::default(),
        }
    }
}

// Never lend a RefCell guard to a Windows callback. Native windows are
// disposed only from the detached entry in release_view. Copies retain
// camera data and the identity, never ownership of the native handles.
#[derive(Default)]
struct ViewSlot(RefCell<View>);

impl ViewSlot {
    fn get(&self) -> View {
        self.0.borrow().clone()
    }
    fn take(&self) -> View {
        self.0.take()
    }
    fn set(&self, view: View) {
        self.0.replace(view);
    }
    fn current(&self, view: &View) -> bool {
        Rc::ptr_eq(&self.0.borrow().identity, &view.identity)
    }
    fn update(&self, change: impl FnOnce(View) -> View) {
        let before = self.get();
        let identity = before.identity.clone();
        let result = change(before);
        if Rc::ptr_eq(&self.0.borrow().identity, &identity) {
            self.set(result);
        }
    }
    fn set_label(&self, view: &View, label: [u16; 180]) -> bool {
        if !self.current(view) {
            return false;
        }
        self.0.borrow_mut().label = label;
        true
    }
    /// Add one wheel turn to this view's running total and return the
    /// whole notches it now holds. Nothing is called while it is borrowed.
    fn turn_wheel(&self, horizontal: bool, delta: i32) -> i32 {
        wheel_notches(
            &mut self.0.borrow_mut().wheel[usize::from(horizontal)],
            delta,
        )
    }
}

/// A slot becomes reusable as soon as a tab closes. A mouse gesture or
/// popup must keep the original view's identity through nested messages.
#[derive(Clone)]
struct TabTarget {
    slot: i32,
    identity: Rc<()>,
}
impl TabTarget {
    fn current(&self, book: &Windows) -> bool {
        book.tabs.get().position(self.slot).is_some()
            && book
                .slot(self.slot)
                .is_some_and(|slot| Rc::ptr_eq(&slot.0.borrow().identity, &self.identity))
    }
}

/// A modal view command belongs to one tab and one live 3D camera.
/// A view with the same slot and camera type may be a replacement.
pub(crate) struct ViewMark {
    active: Option<TabTarget>,
    live: Option<TabTarget>,
    mode: i32,
}

impl ViewMark {
    pub(crate) fn capture() -> Self {
        BOOK.with(|book| Self {
            active: book.target(view_active()),
            live: book.target(book.live.get()),
            mode: if editor_available() {
                app().view.get()
            } else {
                0
            },
        })
    }
    pub(crate) fn current(&self) -> bool {
        if !editor_available() || self.mode != app().view.get() {
            return false;
        }
        BOOK.with(|book| {
            let same = |original: &Option<TabTarget>, slot| match original {
                Some(target) => target.slot == slot && target.current(book),
                None => book.target(slot).is_none(),
            };
            same(&self.active, view_active()) && same(&self.live, book.live.get())
        })
    }
}

struct TabPress {
    target: TabTarget,
    closing: bool,
    start: tagPOINT,
    dragging: Cell<bool>,
}

struct TabHit {
    target: Option<TabTarget>,
    close: bool,
    after: bool,
}
impl TabHit {
    fn outside() -> Self {
        Self {
            target: None,
            close: false,
            after: false,
        }
    }
    fn slot(&self) -> i32 {
        self.target.as_ref().map_or(-1, |tab| tab.slot)
    }
    fn insertion(&self, book: &Windows, x: i32) -> Option<i32> {
        let tabs = book.tabs.get();
        let Some(target) = &self.target else {
            return if x < 0 { tabs.at(0) } else { Some(-1) };
        };
        if !target.current(book) {
            return None;
        }
        let index = tabs.position(target.slot)? + usize::from(self.after);
        Some(tabs.at(index).unwrap_or(-1))
    }
}

impl Windows {
    fn target(&self, slot: i32) -> Option<TabTarget> {
        self.tabs.get().position(slot)?;
        let identity = self.slot(slot)?.0.borrow().identity.clone();
        Some(TabTarget { slot, identity })
    }
    fn tab_at(&self, index: usize) -> Option<TabTarget> {
        self.target(self.tabs.get().at(index)?)
    }
    fn ordered_tabs(&self) -> Option<Vec<TabTarget>> {
        let tabs = self.tabs.get();
        tabs.order[..tabs.len()?]
            .iter()
            .map(|&slot| self.target(slot))
            .collect()
    }
    fn same_tabs(&self, original: &[TabTarget]) -> bool {
        let tabs = self.tabs.get();
        tabs.len() == Some(original.len())
            && original
                .iter()
                .enumerate()
                .all(|(i, target)| tabs.at(i) == Some(target.slot) && target.current(self))
    }
    fn next_gesture(&self) -> u64 {
        let id = self.gesture.get().wrapping_add(1);
        self.gesture.set(id);
        id
    }
    fn pressed(&self) -> Option<Rc<TabPress>> {
        self.press.borrow().clone()
    }
    fn owns_press(&self, press: &Rc<TabPress>) -> bool {
        self.press
            .borrow()
            .as_ref()
            .is_some_and(|current| Rc::ptr_eq(current, press))
    }
}

#[test]
fn a_closed_tab_cannot_transfer_a_press_or_insertion_point_to_its_replacement() {
    let book = Windows::default();
    let mut tabs = TabOrder::default();
    for slot in [0, 1, 2] {
        assert!(tabs.touch(slot));
    }
    book.tabs.set(tabs);
    let original = book.ordered_tabs().unwrap();
    let hit = TabHit {
        target: book.tab_at(1),
        after: true,
        close: false,
    };
    assert_eq!(hit.insertion(&book, 0), Some(2));
    assert_eq!(TabHit::outside().insertion(&book, -1), Some(0));
    assert_eq!(TabHit::outside().insertion(&book, 0), Some(-1));
    assert!(book.tab_at(usize::MAX).is_none());
    assert!(book.tab_at(3).is_none());
    book.slot(1).unwrap().take();
    assert!(!book.same_tabs(&original));
    assert_eq!(hit.insertion(&book, 0), None);
    let target = book.tab_at(1).unwrap();
    assert!(tabs.reorder(1, 0));
    book.tabs.set(tabs);
    assert!(target.current(&book));
    book.reset();
    assert!(!target.current(&book));
}

struct Windows {
    entries: Box<[ViewSlot]>,
    tabs: Cell<TabOrder>,
    tile: Cell<i32>,
    live: Cell<i32>,
    press: RefCell<Option<Rc<TabPress>>>,
    gesture: Cell<u64>,
    resetting: Cell<bool>,
    width: Cell<i32>,
    height: Cell<i32>,
    hot: Cell<i32>,
    drop: Cell<i32>,
    hot_close: Cell<bool>,
    after: Cell<bool>,
    placement: Cell<[i32; 32]>,
    arrangement: Cell<u64>,
    updating: Cell<bool>,
}
impl Default for Windows {
    fn default() -> Self {
        Self {
            entries: (VIEW_FIRST..VIEW_LIMIT)
                .map(|_| ViewSlot::default())
                .collect(),
            tabs: Cell::new(Default::default()),
            tile: Cell::new(Default::default()),
            live: Cell::new(Default::default()),
            press: RefCell::default(),
            gesture: Cell::new(0),
            resetting: Cell::new(false),
            width: Cell::new(Default::default()),
            height: Cell::new(Default::default()),
            hot: Cell::new(Default::default()),
            drop: Cell::new(Default::default()),
            hot_close: Cell::new(Default::default()),
            after: Cell::new(Default::default()),
            placement: Cell::new(Default::default()),
            arrangement: Cell::new(0),
            updating: Cell::new(Default::default()),
        }
    }
}
impl Windows {
    fn slot(&self, slot: i32) -> Option<&ViewSlot> {
        self.entries.get(usize::try_from(slot).ok()?)
    }
    fn snapshot(&self, slot: i32) -> Option<View> {
        self.slot(slot).map(ViewSlot::get)
    }
    fn choices(&self) -> Vec<(i32, View)> {
        let tabs = self.tabs.get();
        tabs.order[..tabs.len().unwrap_or(0)]
            .iter()
            .filter_map(|&slot| self.snapshot(slot).map(|view| (slot, view)))
            .collect()
    }

    fn reset(&self) {
        for slot in &self.entries {
            slot.take();
        }
        self.tabs.set(Default::default());
        self.tile.set(Default::default());
        self.live.set(Default::default());
        self.next_gesture();
        self.press.take();
        self.width.set(Default::default());
        self.height.set(Default::default());
        self.hot.set(Default::default());
        self.drop.set(Default::default());
        self.hot_close.set(Default::default());
        self.after.set(Default::default());
        self.placement.set(Default::default());
        self.updating.set(Default::default());
    }
}
thread_local! {
    static BOOK: Rc<Windows> = Rc::default();
}

/// This thread's views. Any thread but the editor's sees an empty book.
fn book() -> Rc<Windows> {
    BOOK.with(Rc::clone)
}

// Editor entry points this file calls from more than one place. Each runs
// only on the editor thread and may dispatch messages, so a caller holds
// no reader of the drawing or the camera, and no view slot guard, across
// one. A caller that goes on to use a tab checks it again afterwards.

fn update_controls() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: refreshes the live desktop's controls on its own thread.
    unsafe { update_ui() };
}

fn redraw_views() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: on the editor thread this only invalidates the live views.
    unsafe { redraw() };
}

fn arrange_desktop() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: lays out the live desktop's windows on its own thread.
    unsafe { arrange_windows() };
}

fn reset_navigation() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: clears the editor's navigation state on its own thread.
    unsafe { nav_reset() };
}

fn finish_cost_editing() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: commits a cell edit of the live materials list on the
    // editor thread. It may dispatch, and nothing is borrowed across it.
    unsafe { finish_cost_edit() };
}

/// Stop every interaction that belongs to the view being left.
fn finish_interaction() {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: each call ends one mode of the live editor on its own
    // thread. Any of them may dispatch, and nothing is borrowed here.
    unsafe {
        preview_stop();
        solar_stop();
        vr_stop();
        walk_stop();
    }
    section_reset();
    // SAFETY: as above, for a pointer drag and for navigation.
    unsafe {
        cancel_drag();
        nav_reset();
    }
}

/// Show an informational message box owned by the main window.
fn show_notice(text: &'static [u16]) {
    if !on_editor_thread() || text.last() != Some(&0) {
        return;
    }
    // SAFETY: the text is static and terminated, as checked above. The
    // box runs a nested message loop with nothing borrowed across it.
    unsafe { notice(text.as_ptr().cast_mut()) };
}

/// Make a copy of a stored pose the live camera. False if there is no
/// pose or the editor cannot use it.
fn use_pose(pose: &CameraPose) -> bool {
    if !on_editor_thread() {
        return false;
    }
    pose.view().duplicate().is_some_and(|camera| {
        // SAFETY: the editor thread owns the lens being replaced, the
        // drawing and the scene, and this file holds no reader of them.
        // The copy belongs to the call.
        unsafe { use_lens(camera) }
    })
}

const TYPE_NAMES: [&str; 8] = [
    "Floor Plan",
    "Perspective Full Overview",
    "Full Camera",
    "Framing",
    "Front Elevation",
    "Side Elevation",
    "Isometric",
    "Floor Overview",
];
fn camera_kind(kind: i32) -> bool {
    kind > PLAN_VIEW && kind <= FLOOR_VIEW
}

#[no_mangle]
pub extern "C" fn view_count() -> i32 {
    book().tabs.get().n
}

#[no_mangle]
pub extern "C" fn view_active() -> i32 {
    let tabs = book().tabs.get();
    if tabs.n != 0 {
        tabs.recent[0]
    } else {
        0
    }
}

fn current_index() -> i32 {
    book()
        .tabs
        .get()
        .position(view_active())
        .map_or(-1, |i| i as i32)
}

fn recent_3d() -> i32 {
    let book = book();
    let tabs = book.tabs.get();
    tabs.recent[..tabs.len().unwrap_or(0)]
        .iter()
        .copied()
        .find(|&slot| {
            book.snapshot(slot)
                .is_some_and(|view| camera_kind(view.kind))
        })
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn view_has_3d() -> bool {
    recent_3d() > 0
}

pub(crate) fn recent_camera() -> CameraPose {
    let slot = recent_3d();
    BOOK.with(|book| {
        book.snapshot(slot)
            .map_or_else(CameraPose::default, |view| view.pose)
    })
}

/// The native host borrows the pose until its next view change.
#[no_mangle]
pub extern "C" fn recent_camera_pose() -> *mut Json {
    recent_camera().as_ptr()
}

#[no_mangle]
pub extern "C" fn view_live() -> i32 {
    book().live.get()
}

/* A full camera and the walk-through both store an eye position. Only
the walk-through owns movement keys, mouse capture and the floor map. */

#[no_mangle]
pub extern "C" fn walker_view() -> bool {
    if !editor_available() {
        return false;
    }
    let book = book();
    let live = book.live.get();
    app().view.get() == WALK_VIEW && (live < 1 || book.snapshot(live).is_some_and(|v| v.walker))
}

#[no_mangle]
pub extern "C" fn view_slot(camera: *mut Json) -> i32 {
    if camera.is_null() {
        return -1;
    }
    BOOK.with(|book| {
        book.entries
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, slot)| slot.get().pose.as_ptr() == camera)
            .map_or(-1, |(i, _)| i as i32)
    })
}

/// # Safety
/// `key` is null or a terminated string that stays readable for this call.
#[no_mangle]
pub unsafe extern "C" fn saved_camera_slot(key: *mut i8) -> i32 {
    if key.is_null() || !editor_available() {
        return -1;
    }
    // SAFETY: the native key is terminated and readable for this call.
    saved_camera_tab(unsafe { CStr::from_ptr(key) })
}

/// The tab that shows the saved camera with this ID, or -1.
fn saved_camera_tab(key: &CStr) -> i32 {
    if !editor_available() {
        return -1;
    }
    // SAFETY: on the editor thread the lens is null or the live camera.
    // The scan only reads it and dispatches nothing.
    saved_camera_index(key, unsafe { PlanRef::from_raw(app().lens.get()) })
}

pub(crate) fn saved_camera_index(key: &CStr, lens: PlanRef<'_>) -> i32 {
    if key.is_empty() || !editor_available() {
        return -1;
    }
    let book = book();
    let tabs = book.tabs.get();
    for &slot in &tabs.order[..tabs.len().unwrap_or(0)] {
        let Some(view) = book.snapshot(slot) else {
            continue;
        };
        if !camera_kind(view.kind) {
            continue;
        }
        let pose = if slot == book.live.get() {
            lens
        } else {
            view.pose.view()
        };
        if pose.is(c"id", key) {
            return slot;
        }
    }
    -1
}

fn caption_units(name: &[u16]) -> &[u16] {
    name.split(|&unit| unit == 0).next().unwrap_or_default()
}

fn document_name(limit: usize) -> Vec<u16> {
    let editor = app();
    let field = editor.path.as_array_of_cells();
    let n = field
        .iter()
        .position(|c| c.get() == 0)
        .unwrap_or(field.len());
    if n == 0 {
        return "Untitled".encode_utf16().collect();
    }
    let start = field[..n]
        .iter()
        .rposition(|c| c.get() == 92)
        .map_or(0, |i| i + 1);
    let mut end = n.min(start.saturating_add(limit));
    if end < n && end > start && matches!(field[end - 1].get(), 0xd800..=0xdbff) {
        end -= 1;
    }
    field[start..end].iter().map(Cell::get).collect()
}

fn caption(view: &View, cam: PlanRef<'_>, cameras: PlanRef<'_>) -> Vec<u16> {
    let mut out: Vec<u16> = if view.walker {
        "Walkthrough".encode_utf16().collect()
    } else if !cam.text(c"view").is_empty() {
        windows_units(camera_name(cam)).collect()
    } else {
        let kind = match view.kind {
            SHEETS => "Layout",
            ESTIMATE => "Materials List",
            COST_MASTER => "Master List",
            PLAN_VIEW..=FLOOR_VIEW => TYPE_NAMES[(view.kind - PLAN_VIEW) as usize],
            _ => "View",
        };
        kind.encode_utf16().collect()
    };
    let mut name = view.label;
    if name[0] == 0 && !cam.is_null() {
        let saved = cameras.find_id(cam.id());
        let data = if !saved.is_null() { saved } else { cam };
        write_wide(&mut name, data.text(c"name"));
    }
    if name[0] != 0 {
        out.extend([58, 32]);
        out.extend_from_slice(caption_units(&name));
    }
    out
}

/// The title of one view, without a terminator. Empty for a slot outside
/// the book or a call from another thread.
fn view_label(slot: i32) -> Vec<u16> {
    if !editor_available() {
        return Vec::new();
    }
    let book = book();
    let Some(view) = book.snapshot(slot) else {
        return Vec::new();
    };
    let editor = app();
    // SAFETY: on the editor thread the lens and the drawing are null or
    // live trees. Both are only read while the owned caption is built,
    // and nothing here can dispatch a message or edit either tree.
    let (lens, drawing) = unsafe {
        (
            PlanRef::from_raw(editor.lens.get()),
            PlanRef::from_raw(plan()),
        )
    };
    let cam = if slot == book.live.get() && !lens.is_null() {
        lens
    } else {
        view.pose.view()
    };
    caption(&view, cam, drawing.field(c"cameras"))
}

/// The main window title, with its terminator.
fn title_text() -> Vec<u16> {
    if !editor_available() {
        return vec![0];
    }
    let mut value = document_name(500);
    if app().doc.get().unsaved() {
        value.extend([32, 42]);
    }
    value.extend(" - [".encode_utf16());
    value.extend(view_label(view_active()));
    value.extend("] - Open Architect".encode_utf16());
    value.push(0);
    value
}

/// # Safety
/// Call on the editor thread. On any other thread the title is empty.
pub unsafe fn desktop_title() -> Vec<u16> {
    title_text()
}

/// # Safety
/// `title` is null or writable for 1024 units.
#[no_mangle]
pub unsafe extern "C" fn view_title(title: *mut u16) {
    if !title.is_null() {
        let value = title_text();
        // SAFETY: the caller lends room for 1024 units, and the title is
        // a separate, owned buffer.
        unsafe { crate::files::put_wide(title, 1024, caption_units(&value)) };
    }
}

/// Copy the live camera into its tab before another view takes the lens.
fn remember_camera() {
    if !editor_available() {
        return;
    }
    let book = book();
    let editor = app();
    let slot: i32 = book.live.get();
    let Some(entry) = book.slot(slot).filter(|_| slot > 0) else {
        return;
    };
    let previous = entry.get();
    if !camera_kind(previous.kind) || editor.lens.get().is_null() {
        return;
    }
    let original = editor.view.get();
    if original == PLAN_VIEW {
        editor.view.set(editor.tiled_view.get());
    }
    // SAFETY: the lens is the live camera of this thread's editor. It is
    // copied at once, and the reader ends with this statement.
    let Some(mut pose) = unsafe { PlanRef::from_raw(editor.lens.get()) }.duplicate() else {
        editor.view.set(original);
        return;
    };
    // SAFETY: the scene, drawing and camera are live on the editor
    // thread. Capturing copies from them and dispatches nothing.
    unsafe { CapturedView::capture() }.write_to(pose.edit());
    if entry.current(&previous) {
        entry.update(|mut view| {
            view.pose = CameraPose(Some(Rc::new(pose)));
            view.moved = editor.camera_moved.get();
            view.kind = editor.view.get();
            view
        });
    }
    editor.view.set(original);
}

fn place_tiles() {
    let book = book();
    book.placement.set(book.tabs.get().recent);
}

/// Detach one view from the book, then destroy its windows and release
/// what it owned. A slot outside the book is ignored.
fn release_view(slot: i32) {
    if !editor_available() {
        return;
    }
    let book = book();
    let Some(entry) = book.slot(slot) else {
        return;
    };
    // Detach first. DestroyWindow and the editor-specific disposer may send
    // synchronous messages. A second close must not see the same handles.
    let _busy = EditorGuard::enter();
    let _updating = TemporaryCell::new(&book.updating, true);
    let view = entry.take();
    if slot > 0 {
        let key = CString::new(format!("tab{slot}")).expect("numeric tab ID");
        // SAFETY: the table of render settings is null or a live tree
        // that only this thread edits, the key is terminated, and no
        // reader of the table exists while the one field is removed.
        unsafe { unset(app().render_tabs.get(), key.as_ptr().cast_mut()) };
    }
    for window in [view.still, view.head, view.child] {
        if !window.is_null() {
            window.destroy();
        }
    }
    if let Some(native) = &view.native {
        native.release();
    }
}

/// "Document [View]" with its terminator. A caption that cannot fit with
/// its terminator is left empty.
fn compose_caption(document: &[u16], label: &[u16]) -> CaptionText {
    let mut caption = document.to_vec();
    caption.extend([32, 91]);
    caption.extend_from_slice(label);
    caption.extend([93, 0]);
    let mut name = [0; 576];
    if let Some(out) = name.get_mut(..caption.len()) {
        out.copy_from_slice(&caption);
    }
    name
}

/// The caption of one tab. Empty on any thread but the editor's.
fn window_caption(slot: i32) -> CaptionText {
    if !editor_available() {
        return [0; 576];
    }
    compose_caption(&document_name(150), &view_label(slot))
}

fn tab_icon(slot: i32, view: &View) -> &'static std::ffi::CStr {
    if slot == 0 {
        c"view.plan"
    } else if view.kind == SHEETS {
        c"view.layout"
    } else if !view.editor.is_null() {
        c"window.side.estimate"
    } else if view.walker {
        c"view.walk"
    } else if !view.pose.view().id().is_empty() {
        c"camera.openView"
    } else {
        c"view.3d"
    }
}

struct TabCaption {
    active: bool,
    hot: bool,
    close_hover: bool,
    drop_after: Option<bool>,
    head: bool,
    closable: bool,
    name: CaptionText,
    icon: Option<ActionIcon>,
}

impl TabCaption {
    fn draw(&self, dc: &mut gdi::SavedDc, mut r: tagRECT) {
        if !dc.clip(r) {
            return;
        }
        dc.transparent();
        let colors = ui_colors();
        let fill = if self.active {
            colors.active
        } else if self.hot {
            colors.hover
        } else {
            colors.inactive
        };
        dc.fill(r, fill);
        if self.active {
            dc.fill(
                tagRECT {
                    bottom: r.top.saturating_add(ui_px(2)),
                    ..r
                },
                colors.accent,
            );
        }
        if let Some(after) = self.drop_after {
            let mut line = r;
            if after {
                line.left = line.right.saturating_sub(ui_px(3));
            } else {
                line.right = line.left.saturating_add(ui_px(3));
            }
            dc.fill(line, colors.accent);
        }
        if let Some(icon) = &self.icon {
            let y = (i64::from(r.top) + i64::from(r.bottom) - i64::from(ui_px(16))) / 2;
            icon.draw(dc, r.left.saturating_add(ui_px(5)), y as i32);
        }
        r.left = r.left.saturating_add(ui_px(26));
        if self.head {
            r.right = r
                .right
                .saturating_sub(ui_px(if self.closable { 49 } else { 26 }));
        } else if self.closable {
            let close = tagRECT {
                left: r.right.saturating_sub(ui_px(21)),
                top: r.top.saturating_add(ui_px(2)),
                right: r.right.saturating_sub(ui_px(3)),
                bottom: r.bottom.saturating_sub(ui_px(2)),
            };
            if self.close_hover {
                dc.fill(close, colors.pressed);
            }
            let ink = if self.close_hover {
                colors.text
            } else {
                colors.muted
            };
            dc.label(
                close,
                ink,
                wide_str!("×"),
                gdi::LabelAlignment::Center,
                false,
            );
            r.right = close.left;
        }
        r.right = r.right.saturating_sub(ui_px(3));
        dc.label(r, colors.text, &self.name, gdi::LabelAlignment::Left, true);
    }
}

/// Paint the caption of one tab or tile heading into a device context
/// that an owner draw or paint request lends.
fn draw_caption(dc: Dc<'_>, r: tagRECT, slot: i32, head: bool) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let Some(target) = book.target(slot) else {
        return;
    };
    let Some(view) = book.snapshot(slot) else {
        return;
    };
    let index = book.tabs.get().position(slot);
    // SAFETY: the icon library is live on the editor thread. Loading may
    // dispatch, so the tab is checked again before anything is drawn.
    let icon = unsafe { ActionIcon::load(tab_icon(slot, &view)) };
    if !target.current(&book)
        || book.tabs.get().position(slot) != index
        || (head && !book.snapshot(slot).is_some_and(|now| now.head == view.head))
    {
        return;
    }
    let name = window_caption(slot);
    let hot = !head && slot == book.hot.get();
    let caption = TabCaption {
        active: view_active() == slot,
        hot,
        close_hover: hot && book.hot_close.get(),
        drop_after: (!head && slot == book.drop.get()).then(|| book.after.get()),
        head,
        closable: slot != 0,
        name,
        icon,
    };
    let font = app().font.get();
    // No further message dispatch. A failed save leaves the caller's
    // selections and clip unchanged.
    dc.saved(|saved| {
        // SAFETY: the saved level restores the previous font, and the
        // desktop font outlives this synchronous drawing.
        unsafe {
            SelectObject(saved.dc(), font);
        }
        caption.draw(saved, r);
    });
}

/// # Safety
/// `d` is null or the record of an owner draw request that Windows is
/// delivering, with a device context that stays valid for this call.
#[no_mangle]
pub unsafe extern "C" fn draw_view_tab(d: *mut tagDRAWITEMSTRUCT) {
    let frame = ();
    // SAFETY: the caller lends the record and its context for this call.
    if let Some(item) = unsafe { DrawItem::read(&frame, d) } {
        draw_tab_item(item);
    }
}

/// Paint the tab an owner draw request names, for the editor's own tab
/// control only.
fn draw_tab_item(item: DrawItem<'_>) {
    if !on_editor_thread() || item.control().is_null() || item.control().raw() != app().tab.get() {
        return;
    }
    if let Some(slot) = book().tabs.get().at(item.item() as usize) {
        draw_caption(item.dc(), item.rect(), slot, false);
    }
}

/// # Safety
/// `n` is null or a notification record lent on the UI thread for this
/// call. A tooltip's request for display text among them is the whole,
/// writable request.
#[no_mangle]
pub unsafe extern "C" fn view_tip(n: *mut tagNMHDR) -> bool {
    let frame = ();
    // SAFETY: the caller lends the record for this call.
    unsafe { Notice::borrow(&frame, n) }.is_some_and(tab_tip)
}

/// Answer the tab control's tooltip when it asks for the text of a tab.
/// False for any other notification, which is left untouched.
fn tab_tip(notice: Notice<'_>) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = book();
    let (Some(control), Some(tip)) = (TabControl::of_editor(), notice.tip()) else {
        return false;
    };
    // The tooltip names the tab by its position in the strip.
    let index = notice.id() as usize;
    let Some(target) = book.tab_at(index) else {
        return false;
    };
    let live = || {
        control.window().raw() == app().tab.get()
            && target.current(&book)
            && book.tabs.get().at(index) == Some(target.slot)
    };
    // Asking for the tooltip window can dispatch. Only the control's own
    // tooltip is answered, and only for the tab it asked about.
    let Some(tips) = control.tooltips() else {
        return false;
    };
    if notice.from() != tips.window() || !live() {
        return false;
    }
    let slot = target.slot;
    if book.hot_close.get() && book.hot.get() == slot {
        return tip.set(wide_str!("Close View (Ctrl+W)"));
    }
    // The common control consumes this text after WM_NOTIFY returns.
    // Keep its storage stable until the next request on the same thread.
    thread_local! {static CAPTION: Box<[Cell<u16>]> = vec![Cell::new(0);34_000].into_boxed_slice();}
    let label = window_caption(slot);
    let path = DrawingPath::current(&app());
    let unsaved;
    let text = if path.is_empty() {
        unsaved = "Untitled (not saved to a file)"
            .encode_utf16()
            .collect::<Vec<_>>();
        &unsaved[..]
    } else {
        path.units()
    };
    let caption = CAPTION.with(|buffer| {
        let units = caption_units(&label)
            .iter()
            .copied()
            .chain([10])
            .chain(text.iter().copied())
            .chain([0]);
        // The last unit is never written, so the text always ends.
        for (cell, unit) in buffer[..buffer.len() - 1].iter().zip(units) {
            cell.set(unit);
        }
        buffer.as_ptr().cast::<u16>().cast_mut()
    });
    if !live() {
        return false;
    }
    // SAFETY: the text is terminated and lives in this thread's buffer,
    // which only the next request on this thread rewrites. The tooltip
    // copies it as soon as this notification returns.
    unsafe { tip.set_raw(caption) };
    true
}

/// The width of the tab strip and the fixed width of each of its tabs.
fn tab_strip_extent(width: i32, tabs: i32) -> (i32, i32) {
    let strip = fmax(1.0, width.wrapping_sub(ui_px(26)) as f64) as i32;
    let item = clamp(
        (strip.wrapping_sub(ui_px(6)) as f64) / fmax(1.0, tabs as f64),
        ui_px(150) as f64,
        ui_px(280) as f64,
    ) as i32;
    (strip, item)
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn view_tabs_arrange(x: i32, y: i32, width: i32) {
    arrange_tab_strip(x, y, width);
}

/// Place the tab strip and the button that lists every view.
fn arrange_tab_strip(x: i32, y: i32, width: i32) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let editor = app();
    let (w, item) = tab_strip_extent(width, book.tabs.get().n);
    if book.width.get() != item || book.height.get() != ui_px(23) {
        book.width.set(item);
        book.height.set(ui_px(23));
        if let Some(control) = TabControl::of_editor() {
            control.set_item_size(item, book.height.get());
        }
    }
    // Each handle is read again, since sizing the tabs can dispatch.
    Hwnd::from_raw(editor.tab.get()).place(x, y, w, ui_px(27), true);
    Hwnd::from_raw(editor.view_list.get()).place(
        x.wrapping_add(w).wrapping_add(ui_px(1)),
        y.wrapping_add(ui_px(1)),
        ui_px(24),
        ui_px(24),
        true,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TilePart {
    Heading,
    Preview,
}

impl TilePart {
    fn window(self, view: &View) -> Hwnd {
        match self {
            Self::Heading => view.head,
            Self::Preview => view.still,
        }
    }

    fn set(self, view: &mut View, window: Hwnd) {
        match self {
            Self::Heading => view.head = window,
            Self::Preview => view.still = window,
        }
    }

    fn procedure(self) -> SubclassProc {
        match self {
            Self::Heading => header_proc,
            Self::Preview => tile_proc,
        }
    }

    fn detach(self, book: &Windows, slot: i32, h: Hwnd) {
        if let Some(entry) = book.slot(slot) {
            entry.update(|mut view| {
                if self.window(&view) == h {
                    self.set(&mut view, Hwnd::NONE);
                }
                view
            });
        }
    }
}

/// A window handle that names no real window, for the tests.
#[cfg(test)]
fn test_window(number: usize) -> Hwnd {
    Hwnd::from_raw(std::ptr::without_provenance_mut(number))
}

#[test]
fn retiring_a_tile_detaches_only_its_current_window() {
    let book = Windows::default();
    let mut tabs = TabOrder::default();
    assert!(tabs.touch(1));
    book.tabs.set(tabs);
    let entry = book.slot(1).unwrap();
    let head = test_window(1);
    let preview = test_window(2);
    let install = |mut view: View| {
        view.head = head;
        view.still = preview;
        view
    };
    entry.update(install);
    let title = TileTarget::bind(&book, 1, TilePart::Heading, head).unwrap();
    let camera = TileTarget::bind(&book, 1, TilePart::Preview, preview).unwrap();
    TilePart::Preview.detach(&book, 1, head);
    assert!(camera.current(&book));
    TilePart::Heading.detach(&book, 1, head);
    assert!(!title.current(&book) && camera.current(&book));
    entry.take();
    entry.update(install);
    assert!(!title.current(&book) && !camera.current(&book));
}

/// A message for a tile heading or a tile's camera preview, decoded from
/// its number and parameters. None of these messages carries an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileEvent {
    /// The last message a window receives.
    Destroyed,
    Erase,
    Paint,
    /// A press or wheel turn, with its key flags and packed position.
    Pointer {
        kind: PointerKind,
        keys: u64,
        place: i64,
    },
    /// A click on the heading button with this ID.
    Button(u16),
    /// A context menu request. No position means the keyboard asked.
    Menu(Option<(i32, i32)>),
    Other,
}

impl TileEvent {
    fn decode(msg: u32, wp: u64, lp: i64) -> Self {
        match msg {
            WM_NCDESTROY => Self::Destroyed,
            WM_ERASEBKGND => Self::Erase,
            WM_PAINT | WM_PRINTCLIENT => Self::Paint,
            WM_COMMAND if (wp >> 16) as u16 == 0 => Self::Button(wp as u16),
            WM_CONTEXTMENU => {
                let at = tagPOINT::from_message(lp);
                Self::Menu((at.x != -1 || at.y != -1).then_some((at.x, at.y)))
            }
            _ => match PointerKind::decode(msg) {
                Some(kind) => Self::Pointer {
                    kind,
                    keys: wp,
                    place: lp,
                },
                None => Self::Other,
            },
        }
    }
}

struct TileTarget {
    owner: TabTarget,
    part: TilePart,
    window: Hwnd,
}

impl TileTarget {
    fn bind(book: &Windows, slot: i32, part: TilePart, window: Hwnd) -> Option<Self> {
        let target = Self {
            owner: book.target(slot)?,
            part,
            window,
        };
        target.current(book).then_some(target)
    }

    fn current(&self, book: &Windows) -> bool {
        !self.window.is_null()
            && self.owner.current(book)
            && book
                .snapshot(self.owner.slot)
                .is_some_and(|view| self.part.window(&view) == self.window)
    }

    /// Paint a heading or a camera preview for the request being delivered.
    fn paint(&self, book: &Windows, delivery: &Delivery<'_>) {
        if !on_editor_thread() {
            return;
        }
        // The session ends painting on every exit, including a view
        // replacement. Only the registered child receives these requests.
        let Some(painting) = delivery.painting() else {
            return;
        };
        if !self.current(book) {
            return;
        }
        let Some(mut rect) = self.window.client_rect() else {
            return;
        };
        let dc = painting.dc();
        match self.part {
            TilePart::Heading => draw_caption(dc, rect, self.owner.slot, true),
            TilePart::Preview => {
                let Some(view) = book.snapshot(self.owner.slot) else {
                    return;
                };
                // The snapshot retains the camera while rendering may reenter.
                let drawn = !view.pose.view().is_null()
                    // SAFETY: the editor thread owns the scene, the pose
                    // is owned by the local snapshot, and the context
                    // lasts as long as the paint session above.
                    && unsafe { paint_camera(dc.raw(), rect, view.pose.view()) };
                if !drawn && self.current(book) {
                    // SAFETY: fills the local rectangle with a system
                    // brush in the same, still open paint session.
                    unsafe {
                        FillRect(dc.raw(), &mut rect, GetSysColorBrush(5));
                    }
                }
            }
        }
    }

    /// Activate the tile's view and hand the press or wheel turn to the
    /// live camera window, at the same place on the screen.
    fn forward(&self, book: &Windows, kind: PointerKind, keys: u64, place: i64) {
        if !on_editor_thread() {
            return;
        }
        let slot = self.owner.slot;
        // The mouse wheel already carries screen coordinates.
        let screen = if kind == PointerKind::Wheel {
            None
        } else {
            match self.window.to_screen(tagPOINT::from_message(place)) {
                Some(point) => Some(point),
                None => return,
            }
        };
        change_view(slot);
        let dest = Hwnd::from_raw(app().gl.get());
        if dest.is_null() || !self.current(book) || book.live.get() != slot || view_active() != slot
        {
            return;
        }
        let local = match screen {
            None => place,
            Some(point) => match dest.to_client(point) {
                Some(point) => point.message_bits(),
                None => return,
            },
        };
        // The same camera owns the active GL child. The forwarded mouse
        // messages contain only packed coordinates and button flags.
        dest.send(Plain::Pointer(kind), keys, local);
    }
}

/// Handle one message of a tile heading or camera preview.
fn tile_message(part: TilePart, delivery: Delivery<'_>, subclass: u64, slot: i32) -> i64 {
    let (msg, wp, lp) = delivery.parts();
    let h = delivery.window();
    let event = TileEvent::decode(msg, wp, lp);
    let book = book();
    if event == TileEvent::Destroyed {
        part.detach(&book, slot, h);
        // SAFETY: removes the procedure that is running from its own
        // window. Windows keeps the frame alive until it returns.
        unsafe {
            RemoveWindowSubclass(h.raw(), part.procedure(), subclass);
        }
        return delivery.pass_on();
    }
    let Some(target) = TileTarget::bind(&book, slot, part, h) else {
        return delivery.pass_on();
    };
    match (event, part) {
        (TileEvent::Erase, _) => return 1,
        (TileEvent::Paint, _) => target.paint(&book, &delivery),
        (TileEvent::Pointer { kind, keys, place }, TilePart::Preview) => {
            target.forward(&book, kind, keys, place)
        }
        (_, TilePart::Preview) => return delivery.pass_on(),
        (
            TileEvent::Pointer {
                kind: kind @ (PointerKind::Press | PointerKind::DoublePress),
                ..
            },
            TilePart::Heading,
        ) => {
            change_view(slot);
            if kind == PointerKind::DoublePress && target.current(&book) && view_active() == slot {
                tile_views(VIEW_TABS);
            }
        }
        (
            TileEvent::Pointer {
                kind: PointerKind::MiddlePress,
                ..
            },
            TilePart::Heading,
        ) => close_view(slot),
        (TileEvent::Button(1), TilePart::Heading) => {
            change_view(slot);
            if target.current(&book) && view_active() == slot {
                tile_views(VIEW_TABS);
            }
        }
        (TileEvent::Button(2), TilePart::Heading) => close_view(slot),
        (TileEvent::Button(_), TilePart::Heading) => {}
        (TileEvent::Menu(at), TilePart::Heading) => {
            let at = match at {
                Some((x, y)) => tagPOINT { x, y },
                None => match cursor_position() {
                    Some(at) => at,
                    None => return 0,
                },
            };
            view_popup(slot, at);
        }
        (_, TilePart::Heading) => return delivery.pass_on(),
    }
    0
}

/// # Safety
/// Called only by Windows, as the subclass procedure that
/// `TileLayout::create` installed on a tile heading, with the arguments
/// of a message that is being dispatched.
unsafe extern "C" fn header_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    slot: u64,
) -> i64 {
    let frame = ();
    // SAFETY: these are the unchanged arguments of this call.
    let delivery = unsafe { Delivery::new(&frame, h, msg, wp, lp) };
    tile_message(TilePart::Heading, delivery, sid, slot as i32)
}

/// # Safety
/// As `header_proc`, for a tile's camera preview.
unsafe extern "C" fn tile_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    slot: u64,
) -> i64 {
    let frame = ();
    // SAFETY: these are the unchanged arguments of this call.
    let delivery = unsafe { Delivery::new(&frame, h, msg, wp, lp) };
    tile_message(TilePart::Preview, delivery, sid, slot as i32)
}

struct ViewCell {
    target: TabTarget,
    bounds: tagRECT,
    shown: bool,
}

/// One layout pass. Moving a window can resize its parent, close a
/// workspace or run this routine again. An older pass must then stop.
struct TileLayout<'a> {
    book: &'a Windows,
    serial: u64,
    mode: i32,
    active: i32,
    live: i32,
    main: Hwnd,
    canvas: Hwnd,
    gl: Hwnd,
    cells: Vec<ViewCell>,
}

impl<'a> TileLayout<'a> {
    fn begin(book: &'a Windows, area: tagRECT, gap: i32) -> Option<Self> {
        if !editor_available() {
            return None;
        }
        let serial = book.arrangement.get().wrapping_add(1);
        book.arrangement.set(serial);
        let tabs = book.tabs.get();
        let len = tabs.len().filter(|&n| n > 0)?;
        let mode = book.tile.get();
        let tiled = mode != VIEW_TABS && len > 1;
        let order = if tiled {
            book.placement.get()
        } else {
            tabs.recent
        };
        let visible = if tiled { len } else { 1 };
        let mut cells = Vec::with_capacity(len);
        let mut seen = [false; 32];
        for (i, &slot) in order.get(..len)?.iter().enumerate() {
            let target = book.target(slot)?;
            if std::mem::replace(seen.get_mut(slot as usize)?, true) {
                return None;
            }
            let mut bounds = tile_cell(area, visible as i32, i as i32, mode == VIEW_HORIZONTAL);
            if tiled {
                if bounds.right != area.right {
                    bounds.right = bounds.right.saturating_sub(gap);
                }
                if bounds.bottom != area.bottom {
                    bounds.bottom = bounds.bottom.saturating_sub(gap);
                }
            }
            cells.push(ViewCell {
                target,
                bounds,
                shown: i < visible,
            });
        }
        let editor = app();
        Some(Self {
            book,
            serial,
            mode,
            active: tabs.recent[0],
            live: book.live.get(),
            main: Hwnd::from_raw(editor.main.get()),
            canvas: Hwnd::from_raw(editor.canvas.get()),
            gl: Hwnd::from_raw(editor.gl.get()),
            cells,
        })
    }

    fn current(&self) -> bool {
        let editor = app();
        self.serial == self.book.arrangement.get()
            && self.mode == self.book.tile.get()
            && self.active == self.book.tabs.get().recent[0]
            && self.live == self.book.live.get()
            && self.main.raw() == editor.main.get()
            && self.canvas.raw() == editor.canvas.get()
            && self.gl.raw() == editor.gl.get()
            && self.book.tabs.get().len() == Some(self.cells.len())
    }

    fn view(&self, target: &TabTarget) -> Option<View> {
        if !self.current() || !target.current(self.book) {
            return None;
        }
        self.book.snapshot(target.slot)
    }

    fn owns(&self, target: &TabTarget, part: TilePart, h: Hwnd) -> bool {
        self.view(target)
            .is_some_and(|view| part.window(&view) == h)
    }

    /// Create the hidden heading or preview child of one tile and record
    /// it in the view, unless the view changed while it was being made.
    fn create(&self, target: &TabTarget, part: TilePart) -> Option<Hwnd> {
        if !on_editor_thread() || self.main.is_null() || !self.owns(target, part, Hwnd::NONE) {
            return None;
        }
        let mut style = 0x40000000 | 0x04000000 | 0x100;
        if part == TilePart::Heading {
            style |= 0x02000000;
        }
        // The child is owned locally until the matching slot can adopt it.
        let h = Hwnd::create_child(
            self.main,
            ChildClass::Static,
            Some(wide_str!("")),
            (0, style),
            [0, 0, 1, 1],
            0,
        );
        if h.is_null() {
            return None;
        }
        if !self.owns(target, part, Hwnd::NONE)
            // SAFETY: the child was created above on this thread. The
            // procedure matches the part, decodes every message it gets,
            // and takes the slot as a number, not an address.
            || unsafe { SetWindowSubclass(h.raw(), part.procedure(), 1, target.slot as u64) } == 0
        {
            // Never destroy a replacement supplied by another layout.
            if h.parent() == self.main {
                h.destroy();
            }
            return None;
        }
        // SetWindowSubclass installs the function without calling it.
        let entry = self.book.slot(target.slot)?;
        entry.update(|mut view| {
            part.set(&mut view, h);
            view
        });
        Some(h)
    }

    /// Give a new heading its tooltip window and buttons. False if the
    /// heading stopped belonging to this pass while they were made.
    fn heading_controls(&self, target: &TabTarget, h: Hwnd) -> bool {
        if !on_editor_thread() {
            return false;
        }
        let live = || self.owns(target, TilePart::Heading, h);
        // The heading owns the tooltip window and buttons. The view is
        // checked again after each call that can dispatch a message.
        let tips = Hwnd::create_child(
            h,
            ChildClass::Tooltips,
            None,
            (0, 0x80000001),
            [i32::MIN; 4],
            0,
        );
        let buttons: [(&'static [u16], &'static [u16]); 2] = [
            (
                wide_str!("□"),
                wide_str!("Tab Windows (show only this view)"),
            ),
            (wide_str!("×"), wide_str!("Close View")),
        ];
        for (index, (label, tip)) in
            buttons
                .into_iter()
                .enumerate()
                .take(if target.slot == 0 { 1 } else { 2 })
        {
            if !live() {
                return false;
            }
            let id = index + 1;
            let button = Hwnd::create_child(
                h,
                ChildClass::Button,
                Some(label),
                (0, 0x50000000),
                [0, 0, 21, 21],
                id,
            );
            if !live() {
                return false;
            }
            if button.is_null() {
                continue;
            }
            button.send(Plain::SetFont, app().font.get() as u64, 0);
            if !live() {
                return false;
            }
            if !tips.is_null()
                && tip.last() == Some(&0)
                && h.child(id as i32) == button
                && tips.parent() == h
            {
                // SAFETY: the tooltip window and the button were made
                // above and were just confirmed to belong to this
                // heading. The tooltip keeps the address of the text,
                // which is static and terminated.
                unsafe { control_tip(tips.raw(), h.raw(), button.raw(), tip.as_ptr().cast_mut()) };
            }
        }
        if !live() {
            return false;
        }
        // SAFETY: the heading is a live window of this thread, as just
        // checked. Theming may dispatch, so the view is checked again.
        unsafe { theme_apply(h.raw()) };
        live()
    }

    /// Show, hide or create the heading of one tile, and return the room
    /// left for the view below it. None if this pass was superseded.
    fn heading(&self, cell: &ViewCell) -> Option<tagRECT> {
        let mut bounds = cell.bounds;
        let target = &cell.target;
        let mut h = self.view(target)?.head;
        if self.mode == VIEW_TABS
            || self.cells.len() < 2
            || self.main.is_null()
            || bounds.bottom.saturating_sub(bounds.top) < ui_px(50)
        {
            if !h.is_null() {
                h.show(SW_HIDE);
            }
            return Some(bounds);
        }
        if h.is_null() {
            let Some(heading) = self.create(target, TilePart::Heading) else {
                return self.view(target).map(|_| bounds);
            };
            h = heading;
            if !self.heading_controls(target, h) {
                return None;
            }
        }
        let width = bounds.right.saturating_sub(bounds.left).max(1);
        let height = ui_px(24);
        // Validate the same heading before every child lookup, show or
        // invalidation. A nested pass owns the newer positions.
        h.place(bounds.left, bounds.top, width, height, false);
        for id in 1..=if target.slot == 0 { 1 } else { 2 } {
            if !self.owns(target, TilePart::Heading, h) {
                return None;
            }
            let button = h.child(id);
            let inset = if id == 1 && target.slot != 0 { 45 } else { 23 };
            if !button.is_null() {
                button.place(
                    width.wrapping_sub(ui_px(inset)),
                    ui_px(1),
                    ui_px(21),
                    ui_px(21),
                    false,
                );
            }
        }
        if !self.owns(target, TilePart::Heading, h) {
            return None;
        }
        h.show(SW_SHOWNA);
        if !self.owns(target, TilePart::Heading, h) {
            return None;
        }
        h.invalidate();
        bounds.top = bounds.top.saturating_add(height);
        Some(bounds)
    }

    /// Move and show, or hide, the window that `window` selects from the
    /// current view. None if this pass was superseded on the way.
    fn place(
        &self,
        cell: &ViewCell,
        rect: tagRECT,
        shown: bool,
        window: impl Fn(&View) -> Hwnd,
    ) -> Option<()> {
        let h = window(&self.view(&cell.target)?);
        if h.is_null() {
            return Some(());
        }
        let current = || {
            self.view(&cell.target)
                .is_some_and(|view| window(&view) == h)
        };
        // The child is reselected from the current view. No slot or
        // document borrow is active when Windows dispatches.
        if shown {
            h.place(
                rect.left,
                rect.top,
                rect.right.saturating_sub(rect.left).max(1),
                rect.bottom.saturating_sub(rect.top).max(1),
                false,
            );
            if !current() {
                return None;
            }
        }
        h.show(if shown { SW_SHOWNA } else { SW_HIDE });
        if !current() {
            return None;
        }
        if shown {
            h.invalidate();
        }
        Some(())
    }

    fn arrange(&self) -> Option<()> {
        if !on_editor_thread() {
            return None;
        }
        let editor = app();
        for cell in &self.cells {
            let slot = cell.target.slot;
            let bounds = self.heading(cell)?;
            let view = self.view(&cell.target)?;
            if slot == self.active {
                editor
                    .width
                    .set(bounds.right.saturating_sub(bounds.left).max(1));
                editor
                    .height
                    .set(bounds.bottom.saturating_sub(bounds.top).max(1));
                if slot == self.live && camera_kind(view.kind) {
                    // SAFETY: the editor thread owns the camera, scene
                    // and floor. Nothing here reads the lens, which the
                    // call may replace, and the pass is checked below.
                    unsafe { resize_overview() };
                }
            }
            if slot == 0 {
                self.place(cell, bounds, cell.shown, |_| self.canvas)?;
            } else if !view.child.is_null() {
                self.place(cell, bounds, cell.shown, |v| v.child)?;
            } else if slot == self.live {
                self.place(cell, bounds, false, |v| v.still)?;
                self.place(cell, bounds, cell.shown, |_| self.gl)?;
            } else {
                if cell.shown && view.still.is_null() && !self.main.is_null() {
                    self.create(&cell.target, TilePart::Preview)?;
                }
                self.place(cell, bounds, cell.shown, |v| v.still)?;
            }
        }
        if self.current() && self.live < 1 && !self.gl.is_null() {
            self.gl.show(SW_HIDE);
        }
        Some(())
    }
}

#[test]
fn tile_bounds_use_the_full_signed_coordinate_range() {
    let bounds = tagRECT {
        left: i32::MIN,
        top: i32::MIN,
        right: i32::MAX,
        bottom: i32::MAX,
    };
    let second = tile_cell(bounds, 2, 1, false);
    assert_eq!((second.left, second.right), (-1, i32::MAX));
    for horizontal in [false, true] {
        for count in 1..=32 {
            let mut area = 0u128;
            for index in 0..count {
                let r = tile_cell(bounds, count, index, horizontal);
                let width = i64::from(r.right) - i64::from(r.left);
                let height = i64::from(r.bottom) - i64::from(r.top);
                assert!(width > 0 && height > 0);
                area += width as u128 * height as u128;
            }
            assert_eq!(area, u128::from(u32::MAX).pow(2));
        }
    }
}

#[test]
fn nested_layout_supersedes_the_previous_pass_and_rejects_repeated_slots() {
    let book = Windows::default();
    let mut order = TabOrder::default();
    for slot in [0, 1, 2] {
        assert!(order.touch(slot));
    }
    book.tabs.set(order);
    book.tile.set(VIEW_HORIZONTAL);
    book.placement.set(order.recent);
    let area = tagRECT {
        right: 802,
        bottom: 600,
        ..Default::default()
    };
    let first = TileLayout::begin(&book, area, 2).unwrap();
    assert!(first.current());
    assert_eq!(first.cells[1].bounds.bottom, 398);
    assert_eq!(first.cells[2].bounds.bottom, 600);
    let next = TileLayout::begin(&book, area, 3).unwrap();
    assert!(!first.current() && next.current());
    let second = &next.cells[1].target;
    let slot = book.slot(second.slot).unwrap();
    slot.take();
    assert!(next.view(second).is_none());
    book.placement.set([1; 32]);
    assert!(TileLayout::begin(&book, area, 2).is_none());
    assert!(!next.current());
}

/// # Safety
/// Call on the editor thread, with its desktop live. On any other thread
/// this does nothing.
#[no_mangle]
pub unsafe extern "C" fn view_arrange(r: tagRECT) {
    arrange_views(r);
}

/// Lay out every view of the desktop inside one rectangle.
fn arrange_views(area: tagRECT) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    if let Some(layout) = TileLayout::begin(&book, area, ui_px(2)) {
        let _ = layout.arrange();
    }
}

/// Reload one camera tab from its saved camera after the saved camera
/// changed, unless the tab's own camera has been moved since.
fn refresh_camera_tab(slot: i32, entry: &ViewSlot) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let editor = app();
    let current = entry.get();
    let live = slot == book.live.get() && !editor.lens.get().is_null();
    let (stamp, next) = {
        // SAFETY: on the editor thread the lens and the drawing are live
        // trees. Both are only read, the saved camera is copied, and
        // every reader ends with this block, before anything dispatches.
        let (lens, drawing) = unsafe {
            (
                PlanRef::from_raw(editor.lens.get()),
                PlanRef::from_raw(plan()),
            )
        };
        let pose = if live { lens } else { current.pose.view() };
        if !camera_kind(current.kind) || pose.id().is_empty() || editor.printing.get() {
            return;
        }
        let saved = drawing.field(c"cameras").find_id(pose.id());
        if !usable_camera(saved) {
            return;
        }
        let stamp = saved.stamp(0);
        if stamp == current.saved_stamp
            || if live {
                editor.camera_moved.get()
            } else {
                current.moved
            }
        {
            return;
        }
        (stamp, CameraPose::snapshot(saved))
    };
    let mut kind = current.kind;
    if live {
        let view = editor.view.get();
        let level = editor.level.get();
        if use_pose(&next) {
            if !entry.current(&current) || slot != book.live.get() {
                return;
            }
            kind = editor.view.get();
            editor.tiled_view.set(kind);
        }
        if view == PLAN_VIEW {
            editor.view.set(view);
        }
        editor.level.set(level);
    }
    if entry.current(&current) {
        entry.update(|mut view| {
            view.saved_stamp = stamp;
            view.pose = next;
            view.kind = kind;
            view.moved = false;
            view
        });
    }
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn view_refresh() {
    refresh_views();
}

/// Bring every open view up to date after the drawing changed.
fn refresh_views() {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let Some(tabs) = book.ordered_tabs() else {
        return;
    };
    for target in tabs {
        if !target.current(&book) {
            continue;
        }
        let Some(entry) = book.slot(target.slot) else {
            continue;
        };
        if !book.updating.get() {
            refresh_camera_tab(target.slot, entry);
        }
        if !target.current(&book) {
            continue;
        }
        let view = entry.get();
        if !view.editor.is_null() {
            view.editor.post(Plain::WorkspaceRefresh, 0, 0);
        }
        if !view.still.is_null() && view.still.visible() {
            view.still.invalidate();
        }
    }
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn view_sync() {
    sync_tabs();
}

/// Make the tab control show the open views, in order, with their
/// current captions. Any request to the control may reenter, including
/// a caption lookup, so the tabs are checked again after each one.
fn sync_tabs() {
    let book = book();
    if book.updating.get() || !on_editor_thread() {
        return;
    }
    let Some(strip) = TabStrip::bind(&book, Hwnd::from_raw(app().tab.get())) else {
        return;
    };
    let Some(tabs) = book.ordered_tabs() else {
        return;
    };
    let _updating = TemporaryCell::new(&book.updating, true);
    let still_open = || strip.current() && book.same_tabs(&tabs);
    // Check the count before using it to address items in this bounded
    // tab control.
    let Ok(old) = usize::try_from(strip.control.item_count()) else {
        return;
    };
    if old > book.entries.len() {
        return;
    }
    for i in (tabs.len()..old).rev() {
        if !still_open() {
            return;
        }
        if !strip.control.delete_item(i) {
            return;
        }
    }
    for (i, target) in tabs.iter().enumerate() {
        if !still_open() {
            return;
        }
        let slot = target.slot;
        let mut name = window_caption(slot);
        if !still_open() {
            return;
        }
        if let Some(view) = book.snapshot(slot).filter(|v| !v.head.is_null()) {
            view.head.invalidate();
        }
        if i < old {
            let found = strip.control.item(i);
            if !still_open() {
                return;
            }
            if found.is_some_and(|(tag, shown)| {
                tag == i64::from(slot) && caption_units(&name) == caption_units(&shown)
            }) {
                continue;
            }
        }
        // The item is described afresh. Nothing the control returned for
        // an earlier request is used as an input to this write.
        let result = strip
            .control
            .write_item(i, i >= old, &mut name, i64::from(slot));
        if (i < old && result == 0) || (i >= old && result < 0) {
            return;
        }
    }
    if still_open() {
        strip.control.select(current_index() as u64);
    }
}

/// Make one open view the active one, restoring its camera if it has one.
/// A control notification may retire or replace any of the windows, so
/// the view is checked again after every call that can dispatch. True if
/// the same view is active at the end.
fn activate_tab(slot: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = book();
    let editor = app();
    let Some(entry) = book.slot(slot) else {
        return false;
    };
    let previous = entry.get();
    if previous.kind == 0 || book.updating.get() {
        return false;
    }
    let updating = TemporaryCell::new(&book.updating, true);
    if slot != view_active() {
        finish_cost_editing();
    }
    let reserved = || entry.current(&previous);
    if !reserved() {
        return false;
    }
    let old_level = editor.level.get();
    finish_interaction();
    if !reserved() {
        return false;
    }
    if book.live.get() > 0 && slot != book.live.get() {
        remember_camera();
        if !reserved() {
            return false;
        }
    }
    if !book.activate(slot) {
        return false;
    }
    let view = entry.get();
    let active = || reserved() && view_active() == slot;
    if camera_kind(view.kind) {
        let needs_restore = book.live.get() != slot || editor.lens.get().is_null();
        book.live.set(slot);
        editor.view.set(view.kind);
        editor.tiled_view.set(view.kind);
        if needs_restore {
            if !use_pose(&view.pose) {
                // SAFETY: the editor thread owns the drawing, the floor
                // and the scene, and no reader of the lens being replaced
                // exists here.
                unsafe { frame_view() };
            }
            if !active() {
                return false;
            }
            editor.camera_moved.set(view.moved);
            editor.view.set(view.kind);
            editor.tiled_view.set(view.kind);
        }
        reset_navigation();
    } else {
        editor.view.set(PLAN_VIEW);
        if !editor.tiled.get() {
            // SAFETY: ends a movie recording of this thread's editor. It
            // may dispatch, and nothing is borrowed across it.
            unsafe { recording_finish() };
            if !active() {
                return false;
            }
            book.live.set(-1);
            // SAFETY: the lens belongs to this thread's editor, and no
            // reader of it exists here.
            unsafe { clear_camera() };
        }
    }
    if !active() {
        return false;
    }
    editor.rebuild.set(true);
    std::mem::drop(updating);

    // Layout, status refresh and focus all send synchronous messages.
    // The tab number can be reused before any one of them returns.
    let mark = ViewMark::capture();
    let current = || active() && mark.current();
    if old_level != editor.level.get() {
        // SAFETY: clears the selection of the live drawing on the editor
        // thread. A null item selects nothing.
        unsafe { select_one(null_mut()) };
        if !current() {
            return false;
        }
    }
    if old_level != editor.level.get() || panel_visible(P_LAYERS) {
        // SAFETY: refreshes the live editor on its own thread. No reader
        // of the drawing is held across it.
        unsafe { refresh() };
        if !current() {
            return false;
        }
    }
    arrange_desktop();
    if !current() {
        return false;
    }
    sync_tabs();
    if !current() {
        return false;
    }
    update_controls();
    if !current() {
        return false;
    }
    if !editor.main.get().is_null() {
        let view = entry.get();
        let focus = if !view.editor.is_null() {
            view.editor.child(if view.kind == SHEETS { 25 } else { 10 })
        } else if slot == 0 {
            Hwnd::from_raw(editor.canvas.get())
        } else {
            Hwnd::from_raw(editor.gl.get())
        };
        if !current() {
            return false;
        }
        focus.focus();
    }
    if current() {
        redraw_views();
    }
    current()
}

fn change_view(slot: i32) {
    activate_tab(slot);
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn view_select(index: i32) {
    select_tab(index);
}

/// Activate the view at a position in the tab strip.
fn select_tab(index: i32) {
    if !on_editor_thread() {
        return;
    }
    if let Some(slot) = book().tabs.get().at(index as usize) {
        change_view(slot);
    }
}

/// # Safety
/// Call on the editor thread. The handle is only compared, never used.
#[no_mangle]
pub unsafe extern "C" fn view_canvas(window: *mut c_void) {
    focus_canvas(Hwnd::from_raw(window));
}

/// Activate the view that owns the plan canvas or the live camera window
/// when one of them takes a click.
fn focus_canvas(window: Hwnd) {
    if !on_editor_thread() || window.is_null() {
        return;
    }
    let editor = app();
    let live = book().live.get();
    if window.raw() == editor.canvas.get() && view_active() != 0 {
        change_view(0);
    } else if window.raw() == editor.gl.get() && live > 0 && view_active() != live {
        change_view(live);
    }
}

impl Windows {
    fn vacant_tab(&self) -> Option<(i32, &ViewSlot)> {
        let tabs = self.tabs.get();
        if self.updating.get() || !(1..tabs.order.len()).contains(&tabs.len()?) {
            return None;
        }
        self.entries
            .iter()
            .enumerate()
            .skip(1)
            .find(|(index, slot)| {
                slot.0.borrow().kind == 0 && tabs.position(*index as i32).is_none()
            })
            .map(|(index, slot)| (index as i32, slot))
    }

    // Commit placement only when activation is ready. A callback can
    // discard the entire tab list between reservation and this point.
    fn activate(&self, slot: i32) -> bool {
        let mut tabs = self.tabs.get();
        let Some(n) = tabs.len() else { return false };
        let opening = tabs.position(slot).is_none();
        if self.slot(slot).is_none() || !tabs.touch(slot) {
            return false;
        }
        if opening {
            let Some(place) = self.placement.as_array_of_cells().get(n) else {
                return false;
            };
            if tabs.len() != Some(n + 1) {
                return false;
            }
            place.set(slot);
        } else if tabs.len() != Some(n) {
            return false;
        }
        self.tabs.set(tabs);
        true
    }

    fn recent_match(
        &self,
        live: PlanRef<'_>,
        mut matches: impl FnMut(&View, PlanRef<'_>) -> bool,
    ) -> Option<i32> {
        let tabs = self.tabs.get();
        tabs.recent[..tabs.len()?].iter().copied().find(|&slot| {
            let Some(view) = self.snapshot(slot) else {
                return false;
            };
            if !camera_kind(view.kind) || tabs.position(slot).is_none() {
                return false;
            }
            let lens = if slot == self.live.get() {
                live
            } else {
                view.pose.view()
            };
            matches(&view, lens)
        })
    }

    fn matching_camera(
        &self,
        live: PlanRef<'_>,
        kind: i32,
        source: Option<PlanRef<'_>>,
        separate: bool,
    ) -> Option<i32> {
        self.recent_match(live, |view, lens| match source {
            Some(camera) => !camera.id().is_empty() && lens.id() == camera.id(),
            None => {
                !separate
                    && view.kind == kind
                    && if kind == WALK_VIEW {
                        view.walker
                    } else {
                        lens.id().is_empty()
                    }
            }
        })
    }
}

/// # Safety
/// Call on the editor thread, with no reader of the drawing or the live
/// camera in use. On any other thread this opens nothing.
pub(crate) unsafe fn open_view(kind: i32, camera: Option<json::Owned>, separate: bool) -> bool {
    open_tab(kind, camera, separate)
}

/// Activate the view of this kind, or of this camera, opening a new tab
/// for it if none matches. An incoming camera is owned across every
/// native notification.
fn open_tab(kind: i32, camera: Option<json::Owned>, separate: bool) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = book();
    if book.updating.get() || !book.tabs.get().len().is_some_and(|n| n > 0) {
        return false;
    }
    if kind == PLAN_VIEW {
        return activate_tab(0);
    }
    if !camera_kind(kind)
        || camera
            .as_ref()
            .is_some_and(|cam| !usable_camera(cam.view()))
    {
        return false;
    }
    let existing = {
        // SAFETY: on the editor thread the lens is null or the live
        // camera. Matching only reads it and dispatches nothing.
        let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
        book.matching_camera(lens, kind, camera.as_ref().map(|cam| cam.view()), separate)
    };
    if let Some(slot) = existing {
        return activate_tab(slot);
    }
    let Some((slot, entry)) = book.vacant_tab() else {
        if !app().main.get().is_null() {
            show_notice(wide_str!(
                "Close a view before opening another. Up to 32 can be open at once."
            ));
        }
        return false;
    };
    let saved_stamp = camera.as_ref().map_or(0, |cam| {
        let view = cam.view();
        if view.id().is_empty() {
            0
        } else {
            view.stamp(0)
        }
    });
    let reserved = View {
        kind,
        walker: kind == WALK_VIEW && camera.is_none(),
        pose: CameraPose(camera.map(Rc::new)),
        saved_stamp,
        ..Default::default()
    };
    entry.set(reserved.clone());
    let ok = activate_tab(slot);
    if !ok && entry.current(&reserved) && book.tabs.get().position(slot).is_none() {
        // No windows have been mounted on this camera yet.
        entry.take();
    }
    ok
}

/// # Safety
/// Call on the editor thread, with no reader of the drawing or the live
/// camera in use. On any other thread this does nothing.
pub unsafe fn show_desktop_view(view: i32) {
    open_tab(view, None, view != PLAN_VIEW && view != ORBIT_VIEW);
}

/// # Safety
/// Call on the editor thread, with no reader of the drawing or the live
/// camera in use. On any other thread this does nothing.
pub unsafe fn restore_last_camera() {
    reopen_last_camera();
}

/// Open the most recently saved camera. It is copied before any tool is
/// selected or any message reaches the host.
fn reopen_last_camera() {
    if !on_editor_thread() {
        return;
    }
    let camera = {
        // SAFETY: on the editor thread the drawing is null or a live
        // tree. The camera is copied before this reader ends.
        let cams = unsafe { PlanRef::from_raw(plan()) }.field(c"cameras");
        cams.at(cams.count() - 1).duplicate()
    };
    if let Some(camera) = camera {
        // SAFETY: the editor thread owns the destination view, the
        // drawing and the scene. The copy belongs to the call, and no
        // reader of the drawing or the lens is held here.
        if !unsafe { open_lens(camera) } {
            show_notice(wide_str!(
                "Cannot open this camera. Check its position and direction."
            ));
        }
    }
}

/// # Safety
/// `cam` is null or a camera that stays readable and unchanged until this
/// call has copied it. Call on the editor thread. On any other thread
/// this opens nothing.
#[no_mangle]
pub unsafe extern "C" fn view_open(kind: i32, cam: *mut Json, separate: bool) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let camera = if kind == PLAN_VIEW || cam.is_null() {
        None
    } else {
        if !camera_kind(kind) {
            return false;
        }
        // SAFETY: the caller keeps the camera readable until it has been
        // copied, which happens in this statement.
        let Some(snapshot) = unsafe { PlanRef::from_raw(cam) }.duplicate() else {
            return false;
        };
        Some(snapshot)
    };
    open_tab(kind, camera, separate)
}

fn next_corner(view: i32, lens: PlanRef<'_>, step: i32) -> usize {
    if view == ISO_VIEW && lens.is(c"view", c"isometric") {
        (corner_index(lens) as i64 + i64::from(step)).rem_euclid(4) as usize
    } else {
        0
    }
}

/// # Safety
/// Call on the editor thread, with no reader of the live camera in use.
/// On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn view_isometric(step: i32) {
    turn_isometric(step);
}

/// Show the isometric view from the next or previous corner, reusing an
/// open tab that already looks from there.
fn turn_isometric(step: i32) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let editor = app();
    let (corner, existing) = {
        // SAFETY: on the editor thread the lens is null or the live
        // camera. It is only read here, and nothing dispatches before
        // this reader ends.
        let lens = unsafe { PlanRef::from_raw(editor.lens.get()) };
        let corner = next_corner(editor.view.get(), lens, step);
        let existing = book.recent_match(lens, |view, pose| {
            view.kind == ISO_VIEW
                && pose.is(c"view", c"isometric")
                && pose.id().is_empty()
                && corner_index(pose) == corner
        });
        (corner, existing)
    };
    if let Some(slot) = existing {
        change_view(slot);
        return;
    }
    // SAFETY: the editor thread owns the drawing and an editable lens,
    // and no reader of either is held across the call, which can
    // dispatch a nested view change.
    if !unsafe { open_overview(ISO_VIEW, false) } || corner == 0 || editor.view.get() != ISO_VIEW {
        return;
    }
    // SAFETY: the live camera is edited only on this thread. No other
    // reader or writer of it exists during this one assignment, which
    // dispatches nothing.
    unsafe { PlanEdit::from_raw(editor.lens.get()) }.set_number(c"iso", corner as f64);
    let current = ViewMark::capture();
    // SAFETY: the editor thread owns the camera and the scene, and the
    // writer above has ended.
    unsafe { fit_overview() };
    if current.current() {
        reset_navigation();
    }
    if current.current() {
        update_controls();
    }
    if current.current() {
        redraw_views();
    }
}

fn save_camera_fields(mut target: PlanEdit<'_>, pose: PlanRef<'_>) {
    for key in [
        c"position",
        c"target",
        c"fov",
        c"fit",
        c"levelId",
        c"eyeHeight",
        c"kind",
        c"view",
    ] {
        target.copy_field(pose, key);
    }
}

/// Before a moved camera's tab closes, offer to save its new position.
/// The prompt may delete or edit the saved camera even when the same tab
/// remains open, so the camera is found again afterwards.
fn close_camera(slot: i32) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let editor = app();
    let Some(entry) = book.slot(slot) else {
        return;
    };
    // The snapshot owns its pose, which is read afresh on each use so
    // that no reader is held while the prompt runs.
    let view = entry.get();
    if editor.main.get().is_null() || !view.moved || view.pose.view().id().is_empty() {
        return;
    }
    let owner = {
        // SAFETY: on the editor thread the drawing is null or a live
        // tree. It is only read, and this reader ends with the block,
        // before the prompt runs.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let camera = drawing.field(c"cameras").find_id(view.pose.view().id());
        DrawingRow::capture(drawing, c"cameras", camera.as_ptr().cast_mut())
    };
    let Some(owner) = owner else {
        return;
    };
    let mut title = view_label(slot);
    title.push(0);
    let answer = {
        let _busy = EditorGuard::enter();
        // SAFETY: the main window is live on this thread. The question
        // is static, and the title is a local, terminated buffer that
        // outlives the prompt. The prompt runs a nested message loop
        // with no reader of the drawing or a view slot held across it.
        unsafe {
            native_prompt(
                editor.main.get(),
                wide_ptr!(
                    "Save this camera's new position? Choose No to keep its original position."
                ),
                title.as_mut_ptr(),
                32 | 4,
            )
        }
    };
    let current = || entry.current(&view) && view.pose.same(&entry.get().pose);
    if !current() {
        return;
    }
    if answer == 6 {
        // SAFETY: the drawing is read on its own thread for this lookup
        // only. The reader ends with the statement.
        let Some(index) = owner.locate(unsafe { PlanRef::from_raw(plan()) }) else {
            return;
        };
        // SAFETY: the editor thread edits its own drawing. No reader of
        // it exists while the fields are copied, the copied pose is a
        // separate tree that the local snapshot owns, and nothing
        // dispatches until the writer has been consumed.
        let target = unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"cameras")
            .into_at(index);
        save_camera_fields(target, view.pose.view());
        // SAFETY: publishes the finished edit of the live drawing on the
        // editor thread, with no reader or writer of it left.
        unsafe { changed(true) };
    }
    if current() {
        entry.update(|mut view| {
            view.moved = false;
            view
        });
        if book.live.get() == slot {
            editor.camera_moved.set(false);
        }
    }
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn views_finish() {
    finish_views();
}

/// Before the drawing closes, offer to save every moved camera.
fn finish_views() {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let Some(tabs) = book.ordered_tabs() else {
        return;
    };
    remember_camera();
    for target in tabs {
        if target.current(&book) {
            close_camera(target.slot);
        }
    }
}

/// Close one view and activate the one that takes its place. The plan,
/// in slot zero, never closes.
fn close_view(slot: i32) {
    if !on_editor_thread() || slot <= 0 {
        return;
    }
    let book = book();
    let editor = app();
    if book.updating.get() || book.target(slot).is_none() {
        return;
    }
    let Some(entry) = book.slot(slot) else {
        return;
    };
    let view = entry.get();
    if view.kind == 0 {
        return;
    }
    let updating = TemporaryCell::new(&book.updating, true);
    let active: bool = slot == view_active();
    let live: bool = slot == book.live.get();
    if active {
        finish_cost_editing();
        if !entry.current(&view) {
            return;
        }
    }
    if live {
        remember_camera();
        if !entry.current(&view) {
            return;
        }
    }
    close_camera(slot);
    if !entry.current(&view) {
        return;
    }
    if live {
        finish_interaction();
        if !entry.current(&view) {
            return;
        }
        // SAFETY: the lens belongs to this thread's editor, and no
        // reader of it exists here.
        unsafe { clear_camera() };
        book.live.set(-1);
    }
    let Some(root) = book.target(0) else {
        return;
    };
    release_view(slot);
    if !root.current(&book) {
        return;
    }
    std::mem::drop(updating);
    book.tabs.update(|mut tabs| {
        tabs.forget(slot);
        tabs
    });
    if book.tabs.get().n == 1 {
        book.tile.set(VIEW_TABS);
    }
    place_tiles();
    editor.tiled.set(book.tile.get() != VIEW_TABS);
    let next = view_active();
    let Some(next_view) = book.snapshot(next) else {
        return;
    };
    if live && editor.tiled.get() && !camera_kind(next_view.kind) {
        let other: i32 = recent_3d();
        if other > 0 && !activate_tab(other) {
            return;
        }
    }
    if active || live {
        if book
            .slot(next)
            .is_some_and(|entry| entry.current(&next_view))
        {
            change_view(next);
        }
    } else {
        arrange_desktop();
        sync_tabs();
        update_controls();
        redraw_views();
    }
}

/// Keep a tab identity as well as the camera ID. A notification can
/// close and reopen a camera in exactly the same tab slot.
pub(crate) struct SavedCameraTab(TabTarget);

impl SavedCameraTab {
    pub(crate) fn capture(key: &CStr, lens: PlanRef<'_>) -> Option<Self> {
        let slot = saved_camera_index(key, lens);
        (slot > 0)
            .then(|| BOOK.with(|book| book.target(slot)))
            .flatten()
            .map(Self)
    }

    /// # Safety
    /// Call on the editor thread, with no reader of the live camera in
    /// use. Closing the view can dispatch and replace the camera.
    pub(crate) unsafe fn close(self, key: &CStr) {
        if BOOK.with(|book| self.0.current(book)) && saved_camera_tab(key) == self.0.slot {
            close_view(self.0.slot)
        }
    }
}

/// # Safety
/// `key` is null or a terminated string that stays readable for this
/// call. Call on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn close_saved_camera(key: *mut i8) {
    if !key.is_null() && editor_available() {
        // SAFETY: the native key is terminated and readable for this
        // call. The lookup ends before any view is closed.
        let slot = saved_camera_tab(unsafe { CStr::from_ptr(key) });
        close_view(slot)
    }
}

/// Show the views as tabs or as tiles. Opening an extra 3D view may
/// reenter, including replacing the document and its plan tab.
fn tile_views(mode: i32) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let editor = app();
    let Some(active) = book.target(view_active()) else {
        return;
    };
    if mode != VIEW_TABS && view_count() < 2 && !open_tab(ORBIT_VIEW, None, true) {
        return;
    }
    if !active.current(&book) {
        return;
    }
    let mode = if view_count() < 2 { VIEW_TABS } else { mode };
    book.tile.set(mode);
    editor.tiled.set(mode != VIEW_TABS);
    if editor.tiled.get() && book.live.get() < 1 {
        let slot = recent_3d();
        if slot > 0 && !activate_tab(slot) {
            return;
        }
    }
    if !active.current(&book) || book.tile.get() != mode {
        return;
    }
    if (active.slot != view_active() || !editor.tiled.get()) && !activate_tab(active.slot) {
        return;
    }
    if book.tile.get() != mode {
        return;
    }
    place_tiles();
    let current =
        || active.current(&book) && active.slot == view_active() && book.tile.get() == mode;
    arrange_desktop();
    if current() && !editor.main.get().is_null() {
        // SAFETY: fits the live plan to its window on the editor thread,
        // with no reader of the drawing held across it.
        unsafe { fit_plan() };
    }
    if current() {
        update_controls();
    }
    if current() {
        redraw_views();
    }
}

/// Ask for a new name for one view, and show it on the tab.
fn rename_view(slot: i32) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let Some(entry) = book.slot(slot) else {
        return;
    };
    let view = entry.get();
    if view.kind == 0 {
        return;
    }
    let Ok(initial) = CString::new(String::from_utf16_lossy(caption_units(&view.label))) else {
        return;
    };
    let mut data = json::Owned::empty_object();
    data.edit().set_text(c"name", &initial);
    let mut fields = InspectorFields::default();
    fields.add(wide_str!("General"), c"name", wide_str!("View name"), LABEL);
    fields
        .add(
            wide_str!("General"),
            c"_hint",
            wide_str!("Blank name"),
            READ_FIELD,
        )
        .options(c"Use the default title");
    // SAFETY: the dialog runs on the editor thread with two supported
    // field kinds. The draft is a private tree that only this frame can
    // reach, and no view slot is borrowed while the dialog is open.
    if !unsafe { fields.edit(wide_str!("Rename View"), &mut data) }
        || entry.get().label != view.label
    {
        return;
    }
    let mut label = [0; 180];
    write_wide(&mut label, data.view().text(c"name"));
    if entry.set_label(&view, label) {
        sync_tabs();
        if entry.current(&view) {
            update_controls();
        }
    }
}

impl Windows {
    // Preserve the historical descending close order. Only tabs that
    // existed when the command began are eligible, even after a prompt.
    fn close_targets(&self, command: i32, active: i32) -> Vec<TabTarget> {
        let mut targets = self.ordered_tabs().unwrap_or_default();
        targets.retain(|tab| {
            tab.slot > 0
                && match command {
                    VIEW_CLOSE_OTHERS => tab.slot != active,
                    VIEW_CLOSE_3D => self
                        .snapshot(tab.slot)
                        .is_some_and(|view| camera_kind(view.kind)),
                    VIEW_CLOSE_ALL => true,
                    _ => false,
                }
        });
        targets.sort_by_key(|tab| std::cmp::Reverse(tab.slot));
        targets
    }

    fn previous(&self, command: i32) -> Option<i32> {
        let tabs = self.tabs.get();
        if tabs.len()? < 2 {
            return None;
        }
        let slot = match command {
            VIEW_SWAP => tabs.recent[1],
            VIEW_NEXT => tabs.cycle(1),
            VIEW_PREVIOUS => tabs.cycle(-1),
            _ => return None,
        };
        self.target(slot).map(|tab| tab.slot)
    }
}

/// Let the user pick a view from a popup under the tab list button, or
/// from a dialog. The chooser holds copies of its labels and can stay
/// open across changes to the tab order.
fn choose_view(book: &Windows, popup: bool) {
    if !on_editor_thread() {
        return;
    }
    let Some(choices) = book.ordered_tabs() else {
        return;
    };
    let selected = if popup {
        let Some(menu) = ToolMenu::new() else {
            return;
        };
        for (i, target) in choices.iter().enumerate() {
            let mut escaped = [0; 1152];
            let name = window_caption(target.slot);
            write_menu_label(&mut escaped, &name);
            menu.checked_command(
                VIEW_FIRST + i as i32,
                &escaped,
                true,
                target.slot == view_active(),
            );
        }
        let Some(area) = Hwnd::from_raw(app().view_list.get()).screen_rect() else {
            return;
        };
        // SAFETY: the owner is the editor's main window, on its own
        // thread. The popup runs a nested message loop with nothing
        // borrowed across it, and the chosen tab is checked below.
        let command = unsafe {
            menu.choose_at(
                app().main.get(),
                tagPOINT {
                    x: area.right,
                    y: area.bottom,
                },
                MenuPlacement::RightAligned,
            )
        };
        command.checked_sub(VIEW_FIRST).unwrap_or(-1)
    } else {
        let selected = current_index();
        let entries = choices
            .iter()
            .enumerate()
            .map(|(index, target)| {
                let label = view_label(target.slot);
                let text = CString::new(String::from_utf16_lossy(&label)).unwrap_or_default();
                let hint = if index as i32 == selected {
                    c"Active view."
                } else {
                    c"Switch to this view."
                };
                ListChoice::new(&text, hint, index as i32, true)
            })
            .collect();
        let prompt = ChoicePrompt::new(
            wide_str!("Windows"),
            entries,
            selected,
            wide_str!("Activate"),
        );
        // SAFETY: a null owner is allowed, and the prompt owns copies of
        // everything it shows. Nothing is borrowed across its modal loop.
        unsafe { prompt.show(null_mut()) }
    };
    if let Some(target) = choices
        .get(selected as usize)
        .filter(|tab| tab.current(book))
    {
        change_view(target.slot);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ProjectEntry {
    Page(i32),
    Estimate,
    Plan,
    Camera,
}

impl ProjectEntry {
    fn key(&self, drawing: PlanRef<'_>, lens: PlanRef<'_>) -> CString {
        let (prefix, row) = match self {
            Self::Page(index) => (
                c"layout/pages",
                drawing.field(c"layout").field(c"sheets").at(*index),
            ),
            Self::Estimate => {
                return CString::new(format!("cmd:{ESTIMATE}")).expect("numeric command")
            }
            Self::Plan => {
                return bounded_label(&[c"doc/planviews/", drawing.text(c"activeLayerSet")], 1023)
            }
            Self::Camera => {
                let folder = if lens.has(c"section") {
                    c"doc/sections"
                } else {
                    c"doc/cameras"
                };
                (folder, drawing.field(c"cameras").find_id(lens.id()))
            }
        };
        if row.is_null() {
            prefix.to_owned()
        } else {
            bounded_label(&[prefix, c"/", row.id()], 1023)
        }
    }
}

/// The layout page that a list selection names. The first row of the
/// list is not a page.
fn selected_page(row: i64) -> i32 {
    i32::try_from(row)
        .ok()
        .and_then(|i| i.checked_sub(1))
        .unwrap_or(-1)
}

/// Select the active view's entry in the project browser. Asking the
/// sheet list for its selection can close the tab or install another
/// document, so both are checked again afterwards.
fn reveal_view() {
    if !on_editor_thread() {
        return;
    }
    let editor = active_workspace();
    let entry = if !editor.is_null() && editor == find_workspace_editor(SHEETS) {
        let mark = ViewMark::capture();
        let drawing = DrawingMark::capture();
        let item = editor.send_to_child(10, Plain::ListSelection, 0, 0);
        if !mark.current()
            || active_workspace() != editor
            || !drawing.is_some_and(|mark| mark.same_drawing())
        {
            return;
        }
        ProjectEntry::Page(selected_page(item))
    } else if !editor.is_null() {
        ProjectEntry::Estimate
    } else if app().view.get() == PLAN_VIEW {
        ProjectEntry::Plan
    } else {
        ProjectEntry::Camera
    };
    let key = {
        // SAFETY: on the editor thread the drawing and the lens are null
        // or live trees. The key is an owned copy, and both readers end
        // with this block, before the browser is told anything.
        let (drawing, lens) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(app().lens.get()),
            )
        };
        entry.key(drawing, lens)
    };
    // SAFETY: the editor thread owns the dock windows. The name is owned
    // by this frame, and nothing else is borrowed across the call.
    unsafe { reveal_panel(P_PROJECT, &key) };
}

/// # Safety
/// Call on the editor thread, with no reader of the drawing or the live
/// camera in use. On any other thread this runs nothing.
#[no_mangle]
pub unsafe extern "C" fn view_command(cmd: i32) -> bool {
    run_view_command(cmd)
}

/// Run one command of the Window menu or a tab's context menu. Commands
/// dispatch to live editor windows and may pump nested messages. False
/// if the command is not one of them.
fn run_view_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = book();
    let editor = app();
    if !book.tabs.get().len().is_some_and(|n| n > 0) {
        return false;
    }
    if (VIEW_FIRST..VIEW_LIMIT).contains(&cmd) {
        select_tab(cmd - VIEW_FIRST);
        return true;
    }
    match cmd {
        ORBIT_VIEW => {
            open_tab(ORBIT_VIEW, None, true);
        }
        WALK_VIEW => {
            if walker_view() {
                close_view(view_active());
            } else {
                let mark = ViewMark::capture();
                // SAFETY: the editor thread owns the tool and the
                // drawing, and nothing is borrowed across the call. The
                // view is checked again before it is used.
                if unsafe { switch_tool(SELECT_TOOL) } && mark.current() {
                    open_tab(WALK_VIEW, None, false);
                }
            }
        }
        VIEW_SWAP | VIEW_NEXT | VIEW_PREVIOUS => {
            if let Some(slot) = book.previous(cmd) {
                change_view(slot);
            }
        }
        SPLIT_VIEW => {
            let tiled = editor.tiled.get();
            if !tiled && recent_3d() < 1 {
                let Some(old) = book.target(view_active()) else {
                    return true;
                };
                if !open_tab(ORBIT_VIEW, None, true)
                    || !old.current(&book)
                    || !activate_tab(old.slot)
                    || editor.tiled.get()
                {
                    return true;
                }
            }
            tile_views(if tiled { VIEW_TABS } else { VIEW_VERTICAL });
        }
        VIEW_TABS | VIEW_HORIZONTAL | VIEW_VERTICAL => tile_views(cmd),
        VIEW_TAB_PICKER | VIEW_MORE => choose_view(&book, cmd == VIEW_TAB_PICKER),
        VIEW_RENAME => rename_view(view_active()),
        VIEW_CLOSE => close_view(view_active()),
        VIEW_CLOSE_3D | VIEW_CLOSE_OTHERS | VIEW_CLOSE_ALL => {
            for target in book.close_targets(cmd, view_active()) {
                if target.current(&book) {
                    close_view(target.slot);
                }
            }
        }
        VIEW_PROJECT => reveal_view(),
        _ => return false,
    }
    true
}

/// True for the view commands that a keyboard shortcut may run.
fn shortcut_runs(cmd: i32) -> bool {
    (VIEW_SWAP..=VIEW_CLOSE_ALL).contains(&cmd)
}

/// # Safety
/// Call on the editor thread, with no reader of the drawing or the live
/// camera in use. On any other thread no key is handled.
#[no_mangle]
pub unsafe extern "C" fn view_shortcut(key: i32, ctrl: bool, shift: bool, alt: bool) -> bool {
    run_view_shortcut(key, ctrl, shift, alt)
}

/// Run the view command bound to a key, if there is one.
fn run_view_shortcut(key: i32, ctrl: bool, shift: bool, alt: bool) -> bool {
    if !on_editor_thread() || alt_graph() {
        return false;
    }
    // SAFETY: looks the key up in the shortcut table of this thread's
    // editor. Only numbers and flags are passed.
    let cmd = unsafe { shortcut_command(key, ctrl, shift, alt) };
    shortcut_runs(cmd) && run_view_command(cmd)
}

fn tiling_choices(tile: i32, tiled: bool) -> [(i32, &'static [u16], bool); 3] {
    [
        (VIEW_TABS, wide_str!("Tab Windows"), !tiled),
        (
            VIEW_HORIZONTAL,
            wide_str!("Tile Horizontally"),
            tile == VIEW_HORIZONTAL,
        ),
        (
            VIEW_VERTICAL,
            wide_str!("Tile Vertically\tShift+F6"),
            tile == VIEW_VERTICAL,
        ),
    ]
}

/// "&1   Title" for one of the first views in the Window menu, with its
/// terminator.
fn numbered_title(index: usize, label: &[u16]) -> [u16; 784] {
    let mut title = [0; 784];
    title[..5].copy_from_slice(&[38, u16::from(b'1') + index as u16, 32, 32, 32]);
    write_menu_label(&mut title[5..], label);
    title
}

/// The part of the Window menu that lists the open views, gathered
/// before the menu is touched.
struct WindowMenu {
    several: bool,
    tiling: [(i32, &'static [u16], bool); 3],
    titles: Vec<[u16; 784]>,
    active: i32,
}

impl WindowMenu {
    fn gather() -> Self {
        let book = book();
        let choices = book.choices();
        Self {
            several: choices.len() > 1,
            tiling: tiling_choices(book.tile.get(), app().tiled.get()),
            titles: choices
                .iter()
                .take(8)
                .enumerate()
                .map(|(i, (slot, _))| numbered_title(i, &view_label(*slot)))
                .collect(),
            active: current_index(),
        }
    }

    /// Replace everything from `first` on with the view entries. Only
    /// the copies gathered earlier are read, and nothing dispatches.
    fn fill(&self, menu: &MenuEntries, first: i32) {
        if !menu.truncate(first) {
            return;
        }
        for id in VIEW_SWAP..=VIEW_PREVIOUS {
            menu.enable(id, self.several);
        }
        for (id, _, checked) in self.tiling {
            menu.check(id, checked);
        }
        menu.separator();
        for (i, title) in self.titles.iter().enumerate() {
            menu.checked_command(VIEW_FIRST + i as i32, title, true, i as i32 == self.active);
        }
        menu.command(VIEW_MORE, wide_str!("More Windows..."), true);
    }
}

/// # Safety
/// `m` is null or a menu that stays live and editable on this thread for
/// this call. Call on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn view_menu(m: *mut c_void, first: i32) {
    if !editor_available() || m.is_null() || first < 0 {
        return;
    }
    let entries = WindowMenu::gather();
    // SAFETY: the caller keeps the menu live and editable on this thread
    // for the call. The callback only adds the entries gathered above.
    unsafe { MenuEntries::with_native(m, |menu| entries.fill(menu, first)) };
}

/// Show the context menu of one view at a screen position and run the
/// command the user picks.
fn view_popup(slot: i32, screen: tagPOINT) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let Some(target) = book.target(slot) else {
        return;
    };
    let Some(menu) = ToolMenu::new() else {
        return;
    };
    let count = book.tabs.get().n;
    menu.command(VIEW_RENAME, wide_str!("Rename View..."), true);
    menu.command(VIEW_CLOSE, wide_str!("Close View\tCtrl+W"), slot != 0);
    menu.command(
        VIEW_CLOSE_OTHERS,
        wide_str!("Close All But This"),
        count > if slot != 0 { 2 } else { 1 },
    );
    menu.command(
        VIEW_CLOSE_3D,
        wide_str!("Close All 3D Views"),
        view_has_3d(),
    );
    menu.command(VIEW_CLOSE_ALL, wide_str!("Close All Views"), count > 1);
    menu.separator();
    for (id, label, checked) in tiling_choices(book.tile.get(), app().tiled.get()) {
        menu.checked_command(id, label, true, checked);
    }
    menu.separator();
    menu.command(VIEW_PROJECT, wide_str!("Show in Project Browser"), true);
    // SAFETY: the owner is the editor's main window, on its own thread.
    // The popup runs a nested message loop with nothing borrowed across
    // it, and the view is checked again before the reply is used.
    let cmd = unsafe { menu.choose(app().main.get(), screen) };
    if !target.current(&book) {
        return;
    }
    if cmd == VIEW_CLOSE {
        close_view(slot);
    } else if cmd == VIEW_RENAME {
        rename_view(slot);
    } else if cmd != 0 {
        if cmd == VIEW_PROJECT || cmd == VIEW_CLOSE_OTHERS {
            change_view(slot);
            if !target.current(&book) || slot != view_active() {
                return;
            }
        }
        run_view_command(cmd);
    }
}

/// One dispatch to the live editor tab control. The plan tab identifies
/// this group of windows even if Windows later recycles its handle.
struct TabStrip<'a> {
    book: &'a Windows,
    control: TabControl,
    root: TabTarget,
}

impl<'a> TabStrip<'a> {
    /// The strip for a window, if it is the editor's tab control and the
    /// views are not being torn down.
    fn bind(book: &'a Windows, h: Hwnd) -> Option<Self> {
        if !on_editor_thread() || book.resetting.get() || h.is_null() {
            return None;
        }
        let control = TabControl::of_editor().filter(|control| control.window() == h)?;
        Some(Self {
            book,
            control,
            root: book.target(0)?,
        })
    }
    fn window(&self) -> Hwnd {
        self.control.window()
    }
    fn current(&self) -> bool {
        !self.book.resetting.get()
            && self.window().raw() == app().tab.get()
            && self.root.current(self.book)
    }
    fn unchanged(&self, id: u64) -> bool {
        self.current() && self.book.gesture.get() == id
    }
    fn captured(&self) -> bool {
        self.current() && self.window().has_capture()
    }
    fn release(&self) {
        if self.captured() {
            // Release only this control's capture. It can cause
            // WM_CAPTURECHANGED and a new press before the call returns.
            Hwnd::release_capture();
        }
    }

    fn hit(&self, pt: tagPOINT) -> Option<TabHit> {
        if !self.current() {
            return None;
        }
        let id = self.book.gesture.get();
        let tabs = self.book.ordered_tabs()?;
        let index = self.control.hit_test(pt);
        if !self.unchanged(id) || !self.book.same_tabs(&tabs) {
            return None;
        }
        if index == -1 {
            return Some(TabHit::outside());
        }
        let index = usize::try_from(index).ok()?;
        let target = tabs.get(index)?.clone();
        let rect = self.control.item_rect(index);
        if !self.unchanged(id) || !self.book.same_tabs(&tabs) {
            return None;
        }
        let (after, close) = tab_side(target.slot, pt.x, rect?);
        Some(TabHit {
            target: Some(target),
            close,
            after,
        })
    }

    fn hover(&self, hit: &TabHit) {
        let book = self.book;
        let hot = hit.slot();
        let close = hit.close;
        let moving = book
            .pressed()
            .is_some_and(|p| p.dragging.get() && p.target.slot != hot && p.target.current(book));
        let dest = if moving { hot } else { -1 };
        let after = moving && hit.after;
        if hot == book.hot.get()
            && close == book.hot_close.get()
            && dest == book.drop.get()
            && book.after.get() == after
        {
            return;
        }
        let id = book.gesture.get();
        if hot >= 0 && book.hot.get() < 0 {
            self.window().track_leave();
        }
        if close != book.hot_close.get() && self.unchanged(id) {
            // Obtain the control's current tooltip, then dismiss the
            // previous tip only while this strip still owns the gesture.
            if let Some(tips) = self.control.tooltips() {
                if self.unchanged(id) {
                    tips.pop();
                }
            }
        }
        if !self.unchanged(id) || hit.target.as_ref().is_some_and(|tab| !tab.current(book)) {
            return;
        }
        book.hot.set(hot);
        book.hot_close.set(close);
        book.after.set(after);
        book.drop.set(dest);
        self.window().invalidate();
    }

    fn capture(&self, target: TabTarget, closing: bool, start: tagPOINT, id: u64) {
        if !self.unchanged(id) || !target.current(self.book) {
            return;
        }
        let press = Rc::new(TabPress {
            target,
            closing,
            start,
            dragging: Cell::new(false),
        });
        self.book.press.replace(Some(press.clone()));
        // The previous owner may react by closing the tab or starting a
        // press. The record of the press is not borrowed across this.
        self.window().capture();
        if !self.book.owns_press(&press) {
            return;
        }
        if !self.captured() || !press.target.current(self.book) {
            self.book.press.take();
            self.release();
        }
    }

    fn moved(&self, pt: tagPOINT, buttons: u64) -> bool {
        let Some(hit) = self.hit(pt) else {
            return false;
        };
        let Some(press) = self.book.pressed() else {
            self.hover(&hit);
            return false;
        };
        if !press.target.current(self.book) {
            self.book.press.take();
            self.release();
            return false;
        }
        if press.closing || !self.captured() || buttons & MK_LBUTTON == 0 {
            self.hover(&hit);
            return false;
        }
        if pt.x.abs_diff(press.start.x) > ui_metric(68).max(0) as u32 {
            press.dragging.set(true);
        }
        self.hover(&hit);
        if press.dragging.get() && self.book.owns_press(&press) && self.captured() {
            SystemCursor::Horizontal.show();
            return true;
        }
        false
    }

    /// Finish a press on the strip: close the tab, or drop the tab that
    /// was dragged. The editor can close or reorder views at each step.
    /// False if the press was a plain click for the control to handle.
    fn button_up(&self, pt: tagPOINT) -> bool {
        let book = self.book;
        let id = book.next_gesture();
        let Some(press) = book.pressed() else {
            return false;
        };
        let hit = self.hit(pt);
        if !self.unchanged(id) || !book.owns_press(&press) {
            return true;
        }
        book.press.take();
        let captured = self.captured();
        let tabs = book.ordered_tabs();
        self.release();
        if !captured
            || !self.unchanged(id)
            || !press.target.current(book)
            || book.press.borrow().is_some()
        {
            return true;
        }
        let (Some(hit), Some(tabs)) = (hit, tabs) else {
            return true;
        };
        if !book.same_tabs(&tabs) {
            return true;
        }
        let slot = press.target.slot;
        if press.closing {
            if hit.close && hit.slot() == slot {
                close_view(slot);
            }
            return true;
        }
        if !press.dragging.get() {
            return false;
        }
        let Some(before) = hit.insertion(book, pt.x) else {
            return true;
        };
        let mut order = book.tabs.get();
        order.reorder(slot, before);
        book.tabs.set(order);
        sync_tabs();
        if self.current() {
            update_controls();
        }
        true
    }
    fn cancel(&self, release: bool) {
        if self.book.press.take().is_some() || release {
            self.book.next_gesture();
        }
        let id = self.book.gesture.get();
        self.hover(&TabHit::outside());
        if release && self.unchanged(id) {
            self.release();
        }
    }
}

/// Whether a point over a tab lies in its second half, and whether it is
/// over the close box. The plan tab has no close box.
fn tab_side(slot: i32, x: i32, rect: tagRECT) -> (bool, bool) {
    let after = i64::from(x) > (i64::from(rect.left) + i64::from(rect.right)) / 2;
    let close = slot != 0 && x >= rect.right.saturating_sub(ui_px(22));
    (after, close)
}

/// A message for the tab control, decoded from its number and
/// parameters. Positions are in client coordinates unless noted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TabEvent {
    /// A child control, such as the tooltip, lends a notification record.
    Notify,
    Move {
        at: (i32, i32),
        buttons: u64,
    },
    Leave,
    Press((i32, i32)),
    Release((i32, i32)),
    CaptureChanged,
    Cancel,
    /// The last message a window receives.
    Destroyed,
    MiddlePress((i32, i32)),
    DoublePress((i32, i32)),
    /// A context menu request at a screen position. No position means
    /// the keyboard asked.
    Menu(Option<(i32, i32)>),
    Other,
}

impl TabEvent {
    fn decode(msg: u32, wp: u64, lp: i64) -> Self {
        let at = tagPOINT::from_message(lp);
        let at = (at.x, at.y);
        match msg {
            WM_NOTIFY => Self::Notify,
            WM_MOUSEMOVE => Self::Move { at, buttons: wp },
            WM_MOUSELEAVE => Self::Leave,
            WM_LBUTTONDOWN => Self::Press(at),
            WM_LBUTTONUP => Self::Release(at),
            WM_CAPTURECHANGED => Self::CaptureChanged,
            WM_CANCELMODE => Self::Cancel,
            WM_NCDESTROY => Self::Destroyed,
            WM_MBUTTONDOWN => Self::MiddlePress(at),
            WM_LBUTTONDBLCLK => Self::DoublePress(at),
            WM_CONTEXTMENU => Self::Menu((at != (-1, -1)).then_some(at)),
            _ => Self::Other,
        }
    }
}

fn point((x, y): (i32, i32)) -> tagPOINT {
    tagPOINT { x, y }
}

/// Handle one message of the editor's tab control.
fn tab_message(delivery: Delivery<'_>) -> i64 {
    let (msg, wp, lp) = delivery.parts();
    let h = delivery.window();
    let book = book();
    let Some(strip) = TabStrip::bind(&book, h) else {
        return delivery.pass_on();
    };
    match TabEvent::decode(msg, wp, lp) {
        TabEvent::Notify => {
            if delivery.notice().is_some_and(tab_tip) {
                return 0;
            }
        }
        TabEvent::Move { at, buttons } => {
            if strip.moved(point(at), buttons) {
                return 0;
            }
        }
        TabEvent::Leave => strip.hover(&TabHit::outside()),
        TabEvent::Press(at) => {
            let pt = point(at);
            let id = book.next_gesture();
            book.press.take();
            let Some(hit) = strip.hit(pt) else { return 0 };
            if let Some(target) = hit.target {
                if hit.close {
                    strip.capture(target, true, pt, id);
                    return 0;
                }
                // The control selects the tab, which can close it.
                let result = delivery.pass_on();
                if strip.unchanged(id) && !target.current(&book) {
                    strip.release();
                } else {
                    strip.capture(target, false, pt, id);
                }
                return result;
            }
        }
        TabEvent::Release(at) => {
            if strip.button_up(point(at)) {
                return 0;
            }
        }
        TabEvent::CaptureChanged => {
            if !strip.captured() {
                strip.cancel(false);
            }
        }
        TabEvent::Cancel | TabEvent::Destroyed => strip.cancel(true),
        TabEvent::MiddlePress(at) | TabEvent::DoublePress(at) => {
            if let Some(target) = strip.hit(point(at)).and_then(|hit| hit.target) {
                if msg == WM_MBUTTONDOWN {
                    close_view(target.slot);
                } else {
                    tile_views(if app().tiled.get() {
                        VIEW_TABS
                    } else {
                        VIEW_VERTICAL
                    });
                }
            }
            return 0;
        }
        TabEvent::Menu(at) => {
            let (target, screen) = match at {
                None => {
                    let target = book.target(view_active());
                    let Some(screen) = cursor_position() else {
                        return 0;
                    };
                    (target, screen)
                }
                Some(at) => {
                    let screen = point(at);
                    let Some(client) = h.to_client(screen) else {
                        return 0;
                    };
                    (strip.hit(client).and_then(|hit| hit.target), screen)
                }
            };
            if let Some(target) = target.filter(|target| strip.current() && target.current(&book)) {
                view_popup(target.slot, screen);
            }
            return 0;
        }
        TabEvent::Other => {}
    }
    delivery.pass_on()
}

/// # Safety
/// Called only by Windows, as the subclass procedure that `views_init`
/// installed on the editor's tab control, with the arguments of a
/// message that is being dispatched.
unsafe extern "C" fn tab_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _sid: u64,
    _data: u64,
) -> i64 {
    let frame = ();
    // SAFETY: these are the unchanged arguments of this call.
    let delivery = unsafe { Delivery::new(&frame, h, msg, wp, lp) };
    tab_message(delivery)
}

/// Close every view and forget the tab order. DestroyWindow may run
/// nested cleanup, so a second reset inside the first one is refused.
fn reset_views(book: &Windows) -> bool {
    if !on_editor_thread() || book.resetting.get() {
        return false;
    }
    let editor = app();
    let _reset = TemporaryCell::new(&book.resetting, true);
    let _busy = EditorGuard::enter();
    book.updating.set(true);
    let tab = Hwnd::from_raw(editor.tab.get());
    book.next_gesture();
    if book.press.take().is_some() && !tab.is_null() && tab.has_capture() {
        // A replacement drawing must never inherit the old tab's capture.
        Hwnd::release_capture();
    }
    section_reset();
    for slot in 0..book.entries.len() {
        release_view(slot as i32);
    }
    book.reset();
    book.live.set(-1);
    book.drop.set(-1);
    book.hot.set(-1);
    editor.tiled.set(false);
    editor.tiled_view.set(0);
    true
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn views_dispose() {
    reset_views(&book());
}

/// # Safety
/// Call on the editor thread. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn views_init() {
    start_views();
}

/// Start again with only the plan view, and take over the tab control.
fn start_views() {
    let book = book();
    if !reset_views(&book) {
        return;
    }
    book.entries[0].update(|mut v| {
        v.kind = PLAN_VIEW;
        v
    });
    book.tile.set(VIEW_TABS);
    book.tabs.update(|mut tabs| {
        tabs.touch(0);
        tabs
    });
    app().view.set(PLAN_VIEW);
    if let Some(control) = TabControl::of_editor() {
        // SAFETY: the window is the editor's tab control, on its own
        // thread. The procedure decodes every message it is given and
        // takes no reference data.
        unsafe {
            SetWindowSubclass(control.window().raw(), tab_proc, 2, 0);
        }
        if let Some(tips) = control.tooltips() {
            tips.set_max_width(ui_px(720));
        }
    }
    sync_tabs();
}

// A scrollable host keeps every control reachable in a small tile. The dialog
// itself expands with the host when there is more than the minimum space.

/// Which scroll bars a workspace host needs, as (horizontal, vertical),
/// from its client size, its style, the editor's minimum size and the
/// thickness of the vertical and horizontal bars.
fn needed_bars(
    client: (i32, i32),
    style: i64,
    minimum: (i32, i32),
    bars: (i32, i32),
) -> (bool, bool) {
    let w = client
        .0
        .wrapping_add(if style & WS_VSCROLL != 0 { bars.0 } else { 0 });
    let height = client
        .1
        .wrapping_add(if style & WS_HSCROLL != 0 { bars.1 } else { 0 });
    let mut horizontal = w < minimum.0;
    let mut vertical = height < minimum.1;
    if vertical && w.wrapping_sub(bars.0) < minimum.0 {
        horizontal = true;
    }
    if horizontal && height.wrapping_sub(bars.1) < minimum.1 {
        vertical = true;
    }
    (horizontal, vertical)
}

/// Fit a workspace editor to its host, with scroll bars when the host is
/// smaller than the editor's minimum size. Each scroll bar change sends
/// messages, so the same view is confirmed before every later step.
fn size_workspace(entry: &ViewSlot) {
    if !on_editor_thread() {
        return;
    }
    let view = entry.get();
    if view.editor.is_null() || view.resizing || view.minimum.cx == 0 {
        return;
    }
    entry.update(|mut v| {
        v.resizing = true;
        v
    });
    let same = || entry.current(&view);
    let h = view.child;
    let mut r = h.client_rect().unwrap_or_default();
    let style = h.style();
    let mx = MulDiv(view.minimum.cx, ui_dpi(), view.minimum_dpi);
    let my = MulDiv(view.minimum.cy, ui_dpi(), view.minimum_dpi);
    let (horizontal, vertical) = needed_bars(
        (r.right, r.bottom),
        style,
        (mx, my),
        (ui_metric(2), ui_metric(3)),
    );
    if horizontal != (style & WS_HSCROLL != 0) {
        h.show_scroll_bar(SB_HORZ, horizontal);
    }
    if vertical != (style & WS_VSCROLL != 0) {
        h.show_scroll_bar(SB_VERT, vertical);
    }
    if !same() {
        return;
    }
    // A failed query keeps the size measured before the bars changed.
    if let Some(now) = h.client_rect() {
        r = now;
    }
    let width = fmax(mx as f64, r.right as f64) as i32;
    let cy = fmax(my as f64, r.bottom as f64) as i32;
    h.set_scroll_range(
        SB_HORZ,
        width.wrapping_sub(1),
        fmax(1.0, r.right as f64) as u32,
    );
    h.set_scroll_range(
        SB_VERT,
        cy.wrapping_sub(1),
        fmax(1.0, r.bottom as f64) as u32,
    );
    if !same() {
        return;
    }
    view.editor.place(
        h.scroll_pos(SB_HORZ).wrapping_neg(),
        h.scroll_pos(SB_VERT).wrapping_neg(),
        width,
        cy,
        true,
    );
    entry.update(|mut v| {
        if v.child == h {
            v.resizing = false;
        }
        v
    });
}

/// How far to scroll along one axis so that a control from `start` to
/// `end` shows inside `room`. A control larger than the room stays put.
fn reveal_offset(start: i32, end: i32, room: i32) -> i32 {
    if end.wrapping_sub(start) > room {
        0
    } else if start < 0 {
        start
    } else {
        fmax(0.0, end.wrapping_sub(room) as f64) as i32
    }
}

// Keyboard navigation can land on a control outside a small tile.

/// # Safety
/// Call on the editor thread. The handle is checked by Windows on every
/// use. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn workspace_focus(field: *mut c_void) {
    reveal_field(Hwnd::from_raw(field));
}

/// Scroll the active workspace so that one of its controls is in view.
fn reveal_field(field: Hwnd) {
    if !on_editor_thread() {
        return;
    }
    let book = book();
    let Some(entry) = book.slot(view_active()) else {
        return;
    };
    let view = entry.get();
    let h = view.child;
    if field.is_null() || h.is_null() || !view.editor.contains(field) {
        return;
    }
    let Some(r) = h.client_rect() else {
        return;
    };
    let Some(bounds) = field.screen_rect() else {
        return;
    };
    let bounds = h.screen_to_client_rect(bounds);
    let dx = reveal_offset(bounds.left, bounds.right, r.right);
    let dy = reveal_offset(bounds.top, bounds.bottom, r.bottom);
    if dx != 0 {
        h.set_scroll_pos(SB_HORZ, h.scroll_pos(SB_HORZ).wrapping_add(dx));
    }
    if dy != 0 {
        h.set_scroll_pos(SB_VERT, h.scroll_pos(SB_VERT).wrapping_add(dy));
    }
    if dx != 0 || dy != 0 {
        size_workspace(entry);
    }
}

/// What a scroll bar asks for, from the low word of WM_HSCROLL or
/// WM_VSCROLL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollRequest {
    LineBack,
    LineForward,
    PageBack,
    PageForward,
    /// The thumb was dragged or dropped at the tracked position.
    Thumb,
    Start,
    End,
}

impl ScrollRequest {
    fn decode(code: u16) -> Option<Self> {
        Some(match code {
            0 => Self::LineBack,
            1 => Self::LineForward,
            2 => Self::PageBack,
            3 => Self::PageForward,
            4 | 5 => Self::Thumb,
            6 => Self::Start,
            7 => Self::End,
            _ => return None,
        })
    }

    /// The position to ask for. Windows keeps it within the bar's range.
    fn position(self, info: &tagSCROLLINFO, lines: i32) -> i32 {
        let step = lines.wrapping_mul(24);
        match self {
            Self::LineBack => info.nPos.wrapping_sub(step),
            Self::LineForward => info.nPos.wrapping_add(step),
            Self::PageBack => info.nPos.wrapping_sub(info.nPage as i32),
            Self::PageForward => info.nPos.wrapping_add(info.nPage as i32),
            Self::Thumb => info.nTrackPos,
            Self::Start => 0,
            Self::End => info.nMax,
        }
    }
}

fn scroll_workspace(entry: &ViewSlot, bar: i32, request: ScrollRequest, lines: i32) {
    if !on_editor_thread() {
        return;
    }
    let Some(info) = entry.get().child.scroll_info(bar) else {
        return;
    };
    let position = request.position(&info, lines);
    entry.get().child.set_scroll_info_pos(bar, position);
    size_workspace(entry);
}

/// Add a wheel turn to a running total and take out the whole notches.
fn wheel_notches(total: &mut i32, delta: i32) -> i32 {
    *total = total.wrapping_add(delta);
    let notches = *total / 120;
    *total %= 120;
    notches
}

/// A message for the host window of a workspace editor, decoded from its
/// number and parameters. None of these messages carries an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkspaceEvent {
    Resized,
    /// A scroll bar message. No request means a code that moves nothing.
    Scroll {
        bar: i32,
        request: Option<ScrollRequest>,
    },
    /// A wheel turn. A positive amount scrolls towards the start.
    Wheel {
        horizontal: bool,
        delta: i32,
    },
    Erase,
    Other,
}

impl WorkspaceEvent {
    fn decode(msg: u32, wp: u64, _lp: i64) -> Self {
        match msg {
            WM_SIZE => Self::Resized,
            WM_HSCROLL | WM_VSCROLL => Self::Scroll {
                bar: if msg == WM_HSCROLL { SB_HORZ } else { SB_VERT },
                request: ScrollRequest::decode(wp as u16),
            },
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let delta = i32::from((wp >> 16) as i16);
                Self::Wheel {
                    horizontal: msg == WM_MOUSEHWHEEL || wp & MK_SHIFT != 0,
                    delta: if msg == WM_MOUSEHWHEEL { -delta } else { delta },
                }
            }
            WM_ERASEBKGND => Self::Erase,
            _ => Self::Other,
        }
    }
}

/// Handle one message of a workspace host, whose view is in `slot`.
fn workspace_message(delivery: Delivery<'_>, slot: u64) -> i64 {
    let (msg, wp, lp) = delivery.parts();
    let book = book();
    // Ignore notifications from a window destroyed during a nested callback.
    let Some(entry) = usize::try_from(slot)
        .ok()
        .and_then(|slot| book.entries.get(slot))
        .filter(|entry| entry.get().child == delivery.window())
    else {
        return delivery.pass_on();
    };
    match WorkspaceEvent::decode(msg, wp, lp) {
        WorkspaceEvent::Resized => {
            size_workspace(entry);
            0
        }
        WorkspaceEvent::Scroll { bar, request } => {
            if let Some(request) = request {
                scroll_workspace(entry, bar, request, 1);
            }
            0
        }
        WorkspaceEvent::Wheel { horizontal, delta } => {
            let amount = entry.turn_wheel(horizontal, delta);
            if amount != 0 {
                scroll_workspace(
                    entry,
                    if horizontal { SB_HORZ } else { SB_VERT },
                    if amount > 0 {
                        ScrollRequest::LineBack
                    } else {
                        ScrollRequest::LineForward
                    },
                    3 * amount.abs(),
                );
            }
            0
        }
        WorkspaceEvent::Erase => 1,
        WorkspaceEvent::Other => delivery.pass_on(),
    }
}

/// # Safety
/// Called only by Windows, as the subclass procedure that
/// `mount_workspace` installed on a workspace host, with the arguments
/// of a message that is being dispatched.
unsafe extern "C" fn workspace_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _sid: u64,
    data: u64,
) -> i64 {
    let frame = ();
    // SAFETY: these are the unchanged arguments of this call.
    let delivery = unsafe { Delivery::new(&frame, h, msg, wp, lp) };
    workspace_message(delivery, data)
}

/// The tab of the workspace with this editor window or, when no window
/// is given, of this kind. -1 if there is none.
fn find_workspace(kind: i32, editor: Hwnd) -> i32 {
    let book = book();
    let tabs = book.tabs.get();
    for &slot in &tabs.order[..tabs.len().unwrap_or(0)] {
        let Some(entry) = book.snapshot(slot) else {
            continue;
        };
        if !entry.editor.is_null()
            && (if editor.is_null() {
                entry.kind == kind
            } else {
                entry.editor == editor
            })
        {
            return slot;
        }
    }
    -1
}

/// The editor window of the open workspace of one kind, or no window.
fn find_workspace_editor(kind: i32) -> Hwnd {
    book()
        .snapshot(find_workspace(kind, Hwnd::NONE))
        .map_or(Hwnd::NONE, |view| view.editor)
}

/// The editor window of the active view, if it is a workspace.
fn active_workspace() -> Hwnd {
    book()
        .snapshot(view_active())
        .map_or(Hwnd::NONE, |view| view.editor)
}

#[no_mangle]
pub extern "C" fn workspace_find(kind: i32) -> *mut c_void {
    find_workspace_editor(kind).raw()
}

#[no_mangle]
pub extern "C" fn workspace_active() -> *mut c_void {
    active_workspace().raw()
}

/// # Safety
/// `name` is null or a terminated string that stays readable for this
/// call. Call on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn workspace_label(editor: *mut c_void, name: *mut i8) {
    let name = if name.is_null() {
        c""
    } else {
        // SAFETY: the native name is terminated and readable for this
        // call. It is copied into the view before anything dispatches.
        unsafe { CStr::from_ptr(name) }
    };
    label_workspace(Hwnd::from_raw(editor), name);
}

/// # Safety
/// Call on the editor thread. On any other thread no workspace is found
/// and nothing changes.
pub(crate) unsafe fn set_workspace_label(editor: *mut c_void, name: &std::ffi::CStr) {
    label_workspace(Hwnd::from_raw(editor), name);
}

/// Name the tab of one workspace editor.
fn label_workspace(editor: Hwnd, name: &CStr) {
    let book = book();
    let Some(entry) = book.slot(find_workspace(0, editor)) else {
        return;
    };
    let view = entry.get();
    let mut label = [0; 180];
    write_wide(&mut label, name);
    if !entry.set_label(&view, label) {
        return;
    }
    // The copied label is installed before refreshing other tabs.
    sync_tabs();
    update_controls();
}

/// # Safety
/// Call on the editor thread. On any other thread this shows nothing.
#[no_mangle]
pub unsafe extern "C" fn workspace_show(kind: i32) -> bool {
    show_workspace(kind)
}

/// Activate the open workspace of one kind and have it reload itself.
fn show_workspace(kind: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = book();
    let slot = find_workspace(kind, Hwnd::NONE);
    let Some(target) = book.target(slot) else {
        return false;
    };
    let Some(entry) = book.slot(slot) else {
        return false;
    };
    let editor = entry.get().editor;
    if view_active() != slot {
        change_view(slot)
    }
    if !target.current(&book) || view_active() != slot {
        return false;
    }
    // This is the same tab, and the update has no payload.
    editor.send(Plain::WorkspaceRefresh, 0, 0);
    target.current(&book) && view_active() == slot
}

/// The native tab owns the registration. The registration pins the Rust
/// callback, including while a nested close detaches its tab from the book.
struct WorkspaceBinding {
    dialog: ModelessDialog,
    state: Rc<dyn std::any::Any>,
}

/// What opening a workspace editor hands to its new tab.
struct WorkspaceChild {
    editor: Hwnd,
    binding: Option<Rc<WorkspaceBinding>>,
    native: Option<Rc<NativeData>>,
}

/// Resolve the handle anew. Neither a destroyed window nor a different
/// window assigned the same handle can inherit the old editor's state.
pub(crate) fn workspace_state<T: 'static>(handle: *mut c_void) -> Option<Rc<T>> {
    if !on_editor_thread() || handle.is_null() {
        return None;
    }
    let book = book();
    let view = book.slot(find_workspace(0, Hwnd::from_raw(handle)))?.get();
    let binding = view.binding?;
    if binding.dialog.window()?.handle != handle {
        return None;
    }
    binding.state.clone().downcast().ok()
}

/// # Safety
/// Use a resource belonging to this UI and a matching Windows message
/// handler. The handler must support synchronous callbacks on its thread.
pub(crate) unsafe fn open_workspace<T: 'static>(
    kind: i32,
    resource: u16,
    state: Rc<T>,
    message: unsafe fn(&T, DialogWindow<'_>, u32, u64, i64) -> i64,
) -> bool {
    // Ownership survives registration, creation and every nested
    // dispatch. Windows receives a single-use ticket, never the Rust address.
    mount_workspace(kind, move |parent| {
        let pinned = state.clone();
        let dialog = ModelessDialog::new(resource, move |window, msg, wp, lp| {
            // SAFETY: by this function's contract the handler matches the
            // resource and accepts the synchronous messages of its own
            // dialog, which are the only ones the registration delivers.
            unsafe { message(&pinned, window, msg, wp, lp) }
        })?;
        // SAFETY: the parent is the live host that `mount_workspace` just
        // created on this thread, and by this function's contract the
        // resource and its handler support modeless dispatch.
        if !unsafe { dialog.open(parent.raw()) } {
            return None;
        }
        Some(WorkspaceChild {
            editor: Hwnd::from_raw(dialog.window()?.handle),
            binding: Some(Rc::new(WorkspaceBinding { dialog, state })),
            native: None,
        })
    })
}

/// # Safety
/// Native callers lend a dialog procedure matching the resource and
/// transfer data to the disposer only on success. Both must remain callable
/// until release. Rust tabs use open_workspace to keep callbacks pinned.
#[no_mangle]
pub unsafe extern "C" fn workspace_open(
    kind: i32,
    resource: i32,
    dlg: Option<DialogProc>,
    data: *mut c_void,
    dispose: Option<unsafe extern "C" fn(*mut c_void)>,
) -> bool {
    let (Some(dlg), Ok(resource)) = (dlg, u16::try_from(resource)) else {
        return false;
    };
    mount_workspace(kind, |parent| {
        // SAFETY: by this function's contract the procedure matches the
        // resource and takes `data` as its creation parameter. A resource
        // number stands in for a name, and the parent is the live host
        // that `mount_workspace` just created.
        let editor = unsafe {
            CreateDialogParamW(
                app().instance.get(),
                std::ptr::without_provenance_mut(usize::from(resource)),
                parent.raw(),
                dlg,
                data as i64,
            )
        };
        (!editor.is_null()).then(|| WorkspaceChild {
            editor: Hwnd::from_raw(editor),
            binding: None,
            // SAFETY: by this function's contract the routine may be
            // called once with this data after the workspace opened.
            native: dispose.map(|dispose| unsafe { NativeData::new(data, dispose) }),
        })
    })
}

/// Reserve a tab for a workspace, create its scrollable host and let
/// `open` create the editor inside it. The host and editor belong to the
/// tab once this returns true. Every step can dispatch, so the reserved
/// view is confirmed again after each one.
fn mount_workspace(kind: i32, open: impl FnOnce(Hwnd) -> Option<WorkspaceChild>) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = book();
    let Some((slot, entry)) = book.vacant_tab() else {
        return false;
    };
    let main = Hwnd::from_raw(app().main.get());
    if main.is_null() || !find_workspace_editor(kind).is_null() {
        return false;
    }
    let _busy = EditorGuard::enter();
    let updating = TemporaryCell::new(&book.updating, true);
    let child = Hwnd::create_child(
        main,
        ChildClass::Static,
        Some(wide_str!("")),
        (0x00010000, 0x40000000 | 0x04000000 | 0x02000000 | 0x100),
        [0, 0, 1, 1],
        0,
    );
    if child.is_null() {
        return false;
    }
    entry.set(View {
        child,
        ..Default::default()
    });
    let mounting = entry.get();
    // SAFETY: the host was created above on this thread. The procedure
    // decodes every message it is given and takes the slot as a number.
    let subclassed = unsafe { SetWindowSubclass(child.raw(), workspace_proc, 1, slot as u64) } != 0;
    let opened = if subclassed { open(child) } else { None };
    let Some(WorkspaceChild {
        editor,
        binding,
        native,
    }) = opened.filter(|_| entry.current(&mounting))
    else {
        if entry.current(&mounting) {
            release_view(slot)
        }
        return false;
    };
    let r = editor.client_rect().unwrap_or_default();
    let minimum = tagSIZE {
        cx: r.right,
        cy: r.bottom,
    };
    entry.set(View {
        kind,
        child,
        editor,
        binding,
        native,
        minimum,
        minimum_dpi: ui_dpi(),
        ..entry.get()
    });
    // The slot now owns the registration and any native disposer. Theme
    // and show can both call into Windows, including detaching the slot.
    // SAFETY: theming only takes the handle of the editor that was just
    // opened on this thread, and Windows checks it on every use.
    unsafe { theme_apply(editor.raw()) };
    if !entry.current(&mounting) {
        return true;
    }
    editor.show(SW_SHOWNA);
    if !entry.current(&mounting) {
        return true;
    }
    std::mem::drop(updating);
    if !activate_tab(slot) && entry.current(&mounting) && book.tabs.get().position(slot).is_none() {
        release_view(slot);
    }
    true
}

/// # Safety
/// Call on the editor thread. The handle is only compared with the open
/// workspaces. On any other thread this does nothing.
#[no_mangle]
pub unsafe extern "C" fn workspace_close(editor: *mut c_void) {
    if !editor.is_null() {
        close_view(find_workspace(0, Hwnd::from_raw(editor)));
    }
}

/// # Safety
/// Call on the editor thread. On any other thread nothing is sent.
#[no_mangle]
pub unsafe extern "C" fn workspace_command(cmd: i32) -> bool {
    run_workspace_command(cmd)
}

/// Offer a command to the active workspace editor. Once the original
/// tab goes away the command is consumed, even if Windows reports zero.
fn run_workspace_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = book();
    let Some(target) = book.target(view_active()) else {
        return false;
    };
    let Some(slot) = book.slot(target.slot) else {
        return false;
    };
    let editor = slot.get().editor;
    if editor.is_null() {
        return false;
    }
    // This category of workspace messages only takes a command ID.
    let result = editor.send(Plain::WorkspaceCommand, cmd as u64, 0);
    result != 0 || !target.current(&book) || target.slot != view_active()
}

/// A keyboard or mouse message from the editor's input queue. None of
/// these kinds carries an address in its parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputKind {
    KeyDown,
    SystemKeyDown,
    KeyUp,
    Press,
    RightPress,
    MiddlePress,
    Wheel,
    HorizontalWheel,
}

impl InputKind {
    fn decode(msg: u32) -> Option<Self> {
        Some(match msg {
            WM_KEYDOWN => Self::KeyDown,
            WM_SYSKEYDOWN => Self::SystemKeyDown,
            WM_KEYUP => Self::KeyUp,
            WM_LBUTTONDOWN => Self::Press,
            WM_RBUTTONDOWN => Self::RightPress,
            WM_MBUTTONDOWN => Self::MiddlePress,
            WM_MOUSEWHEEL => Self::Wheel,
            WM_MOUSEHWHEEL => Self::HorizontalWheel,
            _ => return None,
        })
    }
}

/// One queued input message for a window, kept exactly as it was read.
#[derive(Clone, Copy)]
struct QueuedInput {
    kind: InputKind,
    message: tagMSG,
}

impl QueuedInput {
    /// None for a message without a window or of any other kind.
    fn decode(message: tagMSG) -> Option<Self> {
        if message.hwnd.is_null() {
            return None;
        }
        Some(Self {
            kind: InputKind::decode(message.message)?,
            message,
        })
    }

    fn window(&self) -> Hwnd {
        Hwnd::from_raw(self.message.hwnd)
    }

    fn key_press(&self) -> bool {
        matches!(self.kind, InputKind::KeyDown | InputKind::SystemKeyDown)
    }

    /// Let a dialog use the event for its own keyboard navigation. True
    /// if the dialog handled it.
    fn offer_to_dialog(&self, dialog: Hwnd) -> bool {
        let mut copy = self.message;
        // SAFETY: Windows reads a local copy of a queued message whose
        // kind takes numbers only, so no receiver follows an address.
        unsafe { IsDialogMessageW(dialog.raw(), &mut copy) != 0 }
    }

    /// Translate and deliver the event to its own window.
    fn dispatch(&self) {
        let mut copy = self.message;
        // SAFETY: as for `offer_to_dialog`.
        unsafe {
            TranslateMessage(&mut copy);
            DispatchMessageW(&mut copy);
        }
    }
}

#[derive(Clone, Copy)]
struct WorkspaceKey {
    key: i32,
    ctrl: bool,
    shift: bool,
    alt: bool,
    repeat: bool,
    layout: bool,
    field: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum KeyAction {
    Search,
    Backspace,
    Sheet,
    Deselect,
    Normal,
}

impl WorkspaceKey {
    /// Describe a key press from its message parameters, the modifier
    /// keys as (ctrl, shift, alt), whether the layout editor has it, and
    /// the class of the control it is aimed at.
    fn decode(
        wp: u64,
        lp: i64,
        modifiers: (bool, bool, bool),
        layout: bool,
        class: &[u16],
    ) -> Self {
        Self {
            key: wp as i32,
            ctrl: modifiers.0,
            shift: modifiers.1,
            alt: modifiers.2,
            repeat: lp & (1 << 30) != 0,
            layout,
            field: same_windows_text(class, wide_str!("Edit"))
                || same_windows_text(class, wide_str!("ComboBox")),
        }
    }

    fn action(self) -> KeyAction {
        if self.layout {
            if !self.field {
                return KeyAction::Sheet;
            }
        } else if !self.alt {
            if self.ctrl && !self.shift && self.key == KEY_F {
                return KeyAction::Search;
            }
            if !self.ctrl {
                if !self.shift && !self.field && self.key == VK_BACK {
                    return KeyAction::Backspace;
                }
                if self.key == VK_ESCAPE {
                    return KeyAction::Deselect;
                }
            }
        }
        KeyAction::Normal
    }

    /// The command bound to this key in the active workspace, if a
    /// control that is being typed in may give the key up.
    fn shortcut(self) -> Option<i32> {
        if !on_editor_thread() || (self.field && !self.ctrl) {
            return None;
        }
        let kind = if self.layout { SHEETS } else { ESTIMATE };
        // SAFETY: looks the key up in the shortcut table of this
        // thread's editor. Only numbers and flags are passed.
        let cmd = unsafe { shortcut_for_view(kind, self.key, self.ctrl, self.shift, self.alt) };
        (cmd != 0 && (!self.field || shortcut_runs(cmd))).then_some(cmd)
    }
}

impl TabTarget {
    /// Handle a key press aimed at this tab's workspace editor. True if
    /// the key was used. A callback may switch, replace or close the tab,
    /// so it is checked again after each call that can dispatch.
    fn keyboard(&self, book: &Windows, editor: Hwnd, input: &QueuedInput) -> bool {
        if !on_editor_thread() {
            return false;
        }
        let active = || self.current(book) && view_active() == self.slot;
        let msg = &input.message;
        let key = WorkspaceKey::decode(
            msg.wParam,
            msg.lParam,
            (
                GetKeyState(VK_CONTROL) < 0,
                GetKeyState(VK_SHIFT) < 0,
                GetKeyState(VK_MENU) < 0,
            ),
            editor == find_workspace_editor(SHEETS),
            &input.window().class_name(),
        );
        match key.action() {
            KeyAction::Search => {
                // Recheck the field after scrolling and setting focus.
                // Both can synchronously run window procedures.
                let search = editor.child(22);
                if !search.is_null() {
                    reveal_field(search);
                    if active() && editor.child(22) == search {
                        search.focus();
                    }
                    if active() && editor.child(22) == search {
                        search.send(Plain::SelectText, 0, -1);
                    }
                    return true;
                }
            }
            KeyAction::Backspace => {
                if !key.repeat {
                    run_workspace_command(DELETE_ITEM);
                }
                return true;
            }
            KeyAction::Sheet => {
                // Sheet shortcuts take the key and repeat bits by value.
                let done = editor.send(Plain::WorkspaceKey, key.key as u64, msg.lParam) != 0;
                if done || !active() {
                    return true;
                }
            }
            KeyAction::Deselect => {
                if !key.repeat {
                    editor.send(Plain::Command, 2, 0);
                }
                return true;
            }
            KeyAction::Normal => {}
        }
        if let Some(cmd) = key.shortcut() {
            if key.repeat && !hotkey_repeat(cmd) {
                return true;
            }
            if shortcut_runs(cmd) {
                return run_view_command(cmd);
            }
            if !run_workspace_command(cmd) && active() {
                Hwnd::from_raw(app().main.get()).send(Plain::Command, cmd as u64, 0);
            }
            return true;
        }
        if !key.layout && !key.field && key.key == VK_RETURN && input.window() == editor.child(10) {
            if !key.repeat {
                run_workspace_command(SPEC);
            }
            return true;
        }
        false
    }
}

/// # Safety
/// `msg` is null or a readable message record. Call on the editor
/// thread. On any other thread nothing is routed.
#[no_mangle]
pub unsafe extern "C" fn workspace_input(msg: *mut tagMSG) -> bool {
    if msg.is_null() || !on_editor_thread() {
        return false;
    }
    // SAFETY: the record is readable, as documented. It is copied whole,
    // without assuming its alignment, and never written.
    route_input(unsafe { msg.read_unaligned() })
}

/// # Safety
/// Call on the editor thread, with a message from its input queue. On
/// any other thread nothing is routed.
pub unsafe fn route_workspace_input(msg: tagMSG) -> bool {
    route_input(msg)
}

/// Give a queued key or mouse message to the workspace editor it is
/// aimed at, after activating that editor's tab. True if the message was
/// used and must not be dispatched again.
fn route_input(msg: tagMSG) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(input) = QueuedInput::decode(msg) else {
        return false;
    };
    let book = book();
    let Some(tabs) = book.ordered_tabs() else {
        return false;
    };
    for target in tabs {
        let Some(entry) = book.slot(target.slot) else {
            continue;
        };
        let editor = entry.get().editor;
        let belongs = || input.window() == editor || editor.contains(input.window());
        if editor.is_null() || !belongs() {
            continue;
        }
        if view_active() != target.slot {
            change_view(target.slot)
        }
        let active = || target.current(&book) && view_active() == target.slot && belongs();
        if !active() {
            return true;
        }
        if input.key_press() && !alt_graph() && target.keyboard(&book, editor, &input) {
            return true;
        }
        // Pass only the original queue event to the live window. Deferred
        // dialog navigation may itself have destroyed the target.
        if active() && !input.offer_to_dialog(editor) && active() {
            input.dispatch();
        }
        return true;
    }
    false
}

#[test]
fn workspace_keys_let_native_fields_handle_backspace_and_sheet_input() {
    let mut key = WorkspaceKey {
        key: 8,
        ctrl: false,
        shift: false,
        alt: false,
        repeat: false,
        layout: false,
        field: false,
    };
    assert_eq!(key.action(), KeyAction::Backspace);
    key.field = true;
    assert_eq!(key.action(), KeyAction::Normal);
    key.key = 27;
    assert_eq!(key.action(), KeyAction::Deselect);
    key.key = 70;
    key.ctrl = true;
    assert_eq!(key.action(), KeyAction::Search);
    key.layout = true;
    assert_eq!(key.action(), KeyAction::Normal);
    key.field = false;
    assert_eq!(key.action(), KeyAction::Sheet);
}

#[test]
fn closing_a_view_preserves_active_readers_and_invalidates_old_edits() {
    let book = Windows::default();
    assert!(book.slot(-1).is_none());
    assert!(book.slot(VIEW_LIMIT - VIEW_FIRST).is_none());
    let slot = book.slot(1).unwrap();
    let source = crate::json::Owned::from_bytes(br#"{"id":"k","name":"Library"}"#).unwrap();
    slot.set(View {
        kind: ISO_VIEW,
        pose: CameraPose::snapshot(source.view()),
        ..View::default()
    });
    std::mem::drop(source);
    let old = slot.get();
    let pose = old.pose.clone();
    let weak = Rc::downgrade(pose.0.as_ref().unwrap());
    slot.update(|mut view| {
        slot.take();
        slot.set(View {
            kind: WALK_VIEW,
            ..View::default()
        });
        view.moved = true;
        view
    });
    assert!(!slot.current(&old));
    assert!(!slot.set_label(&old, [44; 180]));
    assert_eq!(slot.get().label[0], 0);
    assert_eq!(slot.get().kind, WALK_VIEW);
    assert!(!slot.get().moved);
    assert_eq!(pose.view().text(c"name"), c"Library");
    std::mem::drop(old);
    assert!(weak.upgrade().is_some());
    std::mem::drop(pose);
    assert!(weak.upgrade().is_none());
}

#[test]
fn tab_picker_tracks_the_same_view_across_reordering() {
    let book = Windows::default();
    let mut tabs = TabOrder::default();
    tabs.touch(0);
    tabs.touch(1);
    tabs.touch(2);
    book.tabs.set(tabs);
    let choices = book.choices();
    assert!(tabs.reorder(2, 1));
    book.tabs.set(tabs);
    let (slot, old) = &choices[1];
    assert_eq!(*slot, 1);
    assert_ne!(book.choices()[1].0, *slot);
    let current = book.slot(*slot).unwrap();
    assert!(current.current(old));
    current.take();
    assert!(!current.current(old));
}

#[test]
fn camera_save_copies_only_pose_fields_and_leaves_the_tab_name_alone() {
    let mut target =
        crate::json::Owned::from_bytes(br#"{"name":"Kitchen","fov":10,"extra":5,"fit":true}"#)
            .unwrap();
    {
        let source = crate::json::Owned::from_bytes(
            br#"{"name":"Other","fov":55,"extra":0,"position":{"x":9},"view":"overview"}"#,
        )
        .unwrap();
        save_camera_fields(target.edit(), source.view());
    }
    let saved = target.view();
    assert_eq!(saved.num(c"fov"), 55.);
    assert_eq!(saved.text(c"name"), c"Kitchen");
    assert!(saved.flag(c"fit"));
    assert_eq!(saved.num(c"extra"), 5.);
    assert_eq!(saved.field(c"position").num(c"x"), 9.);
    let mut view = View {
        kind: ISO_VIEW,
        ..View::default()
    };
    assert_eq!(
        String::from_utf16(&caption(&view, saved, PlanRef::empty())).unwrap(),
        "Perspective Full Overview: Kitchen"
    );
    write_wide(&mut view.label, c"Custom");
    assert_eq!(
        String::from_utf16(&caption(&view, saved, PlanRef::empty())).unwrap(),
        "Perspective Full Overview: Custom"
    );
}

#[test]
fn recent_views_match_active_lenses_and_skip_stale_slots() {
    let book = Windows::default();
    let old = json::Owned::from_bytes(br#"{"id":"old"}"#).unwrap();
    let live = json::Owned::from_bytes(br#"{"id":"eye"}"#).unwrap();
    assert!(book.vacant_tab().is_none());
    assert!(book.activate(0));
    for slot in 1..=3 {
        let (index, entry) = book.vacant_tab().unwrap();
        assert_eq!(slot, index);
        entry.set(View {
            kind: if slot == 3 { WALK_VIEW } else { ISO_VIEW },
            walker: slot == 3,
            pose: if slot == 1 {
                CameraPose::snapshot(old.view())
            } else {
                CameraPose::default()
            },
            ..Default::default()
        });
        assert!(book.activate(slot));
    }
    book.live.set(1);
    let lookup = |kind, source, separate| book.matching_camera(live.view(), kind, source, separate);
    assert_eq!(lookup(ISO_VIEW, Some(old.view()), false), None);
    assert_eq!(lookup(ISO_VIEW, Some(live.view()), true), Some(1));
    assert_eq!(lookup(ISO_VIEW, None, true), None);
    assert_eq!(lookup(ISO_VIEW, None, false), Some(2));
    assert_eq!(lookup(WALK_VIEW, None, false), Some(3));
    let placed = book.placement.get();
    assert!(book.activate(1));
    assert_eq!(book.placement.get(), placed);
    let mut tabs = book.tabs.get();
    tabs.recent[0] = i32::MAX;
    book.tabs.set(tabs);
    assert_eq!(lookup(ISO_VIEW, Some(live.view()), true), None);
    assert_eq!(lookup(ISO_VIEW, None, false), Some(2));
    assert!(!book.activate(1));
    assert_eq!(book.placement.get(), placed);
    tabs.n = -1;
    book.tabs.set(tabs);
    assert!(book.vacant_tab().is_none());
    assert_eq!(lookup(ISO_VIEW, None, false), None);
}

#[test]
fn isometric_rotation_wraps_across_the_full_step_range() {
    let camera = json::Owned::from_bytes(br#"{"view":"isometric","iso":3}"#).unwrap();
    let pose = camera.view();
    assert_eq!(next_corner(ISO_VIEW, pose, i32::MAX), 2);
    assert_eq!(next_corner(ISO_VIEW, pose, i32::MIN), 3);
    assert_eq!(next_corner(ISO_VIEW, pose, -8), 3);
    assert_eq!(next_corner(ISO_VIEW, pose, 1), 0);
    assert_eq!(next_corner(ORBIT_VIEW, pose, 1), 0);
    assert_eq!(next_corner(ISO_VIEW, PlanRef::empty(), 2), 0);
}

#[test]
fn closing_others_only_visits_the_original_tabs_in_descending_order() {
    let book = Windows::default();
    for (slot, kind) in [(0, PLAN_VIEW), (1, ISO_VIEW), (3, SHEETS), (2, WALK_VIEW)] {
        book.slot(slot).unwrap().set(View {
            kind,
            ..Default::default()
        });
        assert!(book.activate(slot));
    }
    let ids = |command| {
        book.close_targets(command, 2)
            .iter()
            .map(|tab| tab.slot)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(VIEW_CLOSE_3D), [2, 1]);
    assert_eq!(ids(VIEW_CLOSE_ALL), [3, 2, 1]);
    assert_eq!(ids(VIEW_CLOSE_OTHERS), [3, 1]);
    let batch = book.close_targets(VIEW_CLOSE_OTHERS, 2);
    book.slot(1).unwrap().set(View {
        kind: ISO_VIEW,
        ..Default::default()
    });
    assert!(batch[0].current(&book));
    assert!(!batch[1].current(&book));
}

#[test]
fn browser_destinations_distinguish_sheet_sections_and_unstored_cameras() {
    let source=json::Owned::from_bytes(br#"{"activeLayerSet":"plan2","layout":{"sheets":[{"id":"p1"}]},"cameras":[{"id":"A","section":{}},{"id":"b"}]}"#).unwrap();
    let drawing = source.view();
    let key = |entry: ProjectEntry| entry.key(drawing, PlanRef::empty());
    assert_eq!(key(ProjectEntry::Page(0)).as_c_str(), c"layout/pages/p1");
    assert_eq!(
        key(ProjectEntry::Page(i32::MIN)).as_c_str(),
        c"layout/pages"
    );
    assert_eq!(key(ProjectEntry::Plan).as_c_str(), c"doc/planviews/plan2");
    assert_eq!(key(ProjectEntry::Camera).as_c_str(), c"doc/cameras");
    let camera = |i| ProjectEntry::Camera.key(drawing, drawing.field(c"cameras").at(i));
    assert_eq!(camera(0).as_c_str(), c"doc/sections/A");
    assert_eq!(camera(1).as_c_str(), c"doc/cameras/b");
}

/// Run a test body on a thread of its own, so that the views and the
/// editor it sees are not shared with any other test.
#[cfg(test)]
fn on_fresh_thread(run: impl FnOnce() + Send + 'static) {
    std::thread::spawn(run).join().unwrap();
}

/// Copy a record into a buffer of 0xA5 bytes, one byte past the start, so
/// that it sits at an odd address. Returns the buffer and the record.
#[cfg(test)]
fn odd_record<T>(fill: impl FnOnce(*mut T)) -> (Vec<u8>, *mut T) {
    let mut bytes = vec![0xA5u8; size_of::<T>() + 1];
    let record = bytes.as_mut_ptr().wrapping_add(1).cast::<T>();
    fill(record);
    (bytes, record)
}

#[cfg(test)]
fn text_of(units: &[u16]) -> String {
    String::from_utf16(caption_units(units)).unwrap()
}

#[test]
fn pointer_kinds_keep_their_message_numbers() {
    for (msg, kind) in [
        (513, PointerKind::Press),
        (515, PointerKind::DoublePress),
        (516, PointerKind::RightPress),
        (519, PointerKind::MiddlePress),
        (522, PointerKind::Wheel),
    ] {
        assert_eq!(PointerKind::decode(msg), Some(kind));
        assert_eq!(kind.message(), msg);
    }
    for msg in [0, 512, 514, 517, 526, 273] {
        assert_eq!(PointerKind::decode(msg), None);
    }
}

#[test]
fn tile_messages_decode_into_typed_events() {
    let at = tagPOINT { x: -5, y: 40 }.message_bits();
    assert_eq!(TileEvent::decode(130, 0, 0), TileEvent::Destroyed);
    assert_eq!(TileEvent::decode(20, 9, 0), TileEvent::Erase);
    for msg in [15, 792] {
        assert_eq!(TileEvent::decode(msg, 7, 0), TileEvent::Paint);
    }
    for (msg, kind) in [
        (513, PointerKind::Press),
        (515, PointerKind::DoublePress),
        (516, PointerKind::RightPress),
        (519, PointerKind::MiddlePress),
        (522, PointerKind::Wheel),
    ] {
        assert_eq!(
            TileEvent::decode(msg, 8, at),
            TileEvent::Pointer {
                kind,
                keys: 8,
                place: at
            }
        );
    }
    // Only a plain click on a button is a command for the heading.
    assert_eq!(TileEvent::decode(273, 2, 77), TileEvent::Button(2));
    assert_eq!(TileEvent::decode(273, (1 << 16) | 2, 77), TileEvent::Other);
    // The keyboard asks for a menu with both coordinates set to -1.
    assert_eq!(TileEvent::decode(123, 0, -1), TileEvent::Menu(None));
    assert_eq!(
        TileEvent::decode(123, 0, 0xFFFF_FFFF),
        TileEvent::Menu(None)
    );
    assert_eq!(
        TileEvent::decode(123, 0, at),
        TileEvent::Menu(Some((-5, 40)))
    );
    let edge = tagPOINT { x: -1, y: 7 }.message_bits();
    assert_eq!(
        TileEvent::decode(123, 0, edge),
        TileEvent::Menu(Some((-1, 7)))
    );
    for msg in [0, 5, 78, 512, 514, 526, 675] {
        assert_eq!(TileEvent::decode(msg, 1, at), TileEvent::Other);
    }
}

#[test]
fn tab_messages_decode_into_typed_events() {
    let at = tagPOINT { x: 310, y: -4 }.message_bits();
    let place = (310, -4);
    assert_eq!(TabEvent::decode(78, 0, 0), TabEvent::Notify);
    assert_eq!(
        TabEvent::decode(512, 1, at),
        TabEvent::Move {
            at: place,
            buttons: 1
        }
    );
    assert_eq!(TabEvent::decode(675, 0, 0), TabEvent::Leave);
    assert_eq!(TabEvent::decode(513, 1, at), TabEvent::Press(place));
    assert_eq!(TabEvent::decode(514, 0, at), TabEvent::Release(place));
    assert_eq!(TabEvent::decode(533, 0, 0), TabEvent::CaptureChanged);
    assert_eq!(TabEvent::decode(31, 0, 0), TabEvent::Cancel);
    assert_eq!(TabEvent::decode(130, 0, 0), TabEvent::Destroyed);
    assert_eq!(TabEvent::decode(519, 0, at), TabEvent::MiddlePress(place));
    assert_eq!(TabEvent::decode(515, 0, at), TabEvent::DoublePress(place));
    assert_eq!(TabEvent::decode(123, 0, at), TabEvent::Menu(Some(place)));
    assert_eq!(TabEvent::decode(123, 0, -1), TabEvent::Menu(None));
    for msg in [0, 5, 15, 20, 273, 516, 522] {
        assert_eq!(TabEvent::decode(msg, 1, at), TabEvent::Other);
    }
    let p = point(place);
    assert_eq!((p.x, p.y), place);
}

#[test]
fn workspace_messages_decode_scrolling_and_wheel_turns() {
    assert_eq!(WorkspaceEvent::decode(5, 0, 0), WorkspaceEvent::Resized);
    assert_eq!(WorkspaceEvent::decode(20, 0, 0), WorkspaceEvent::Erase);
    assert_eq!(WorkspaceEvent::decode(15, 0, 0), WorkspaceEvent::Other);
    assert_eq!(
        WorkspaceEvent::decode(276, 1, 0),
        WorkspaceEvent::Scroll {
            bar: 0,
            request: Some(ScrollRequest::LineForward)
        }
    );
    // The high word holds a thumb position, which is read from the bar.
    assert_eq!(
        WorkspaceEvent::decode(277, (500 << 16) | 5, 0),
        WorkspaceEvent::Scroll {
            bar: 1,
            request: Some(ScrollRequest::Thumb)
        }
    );
    // The end of a scroll gesture moves nothing.
    assert_eq!(
        WorkspaceEvent::decode(277, 8, 0),
        WorkspaceEvent::Scroll {
            bar: 1,
            request: None
        }
    );
    let turn = |delta: i16, keys: u64| (u64::from(delta as u16) << 16) | keys;
    assert_eq!(
        WorkspaceEvent::decode(522, turn(120, 0), 0),
        WorkspaceEvent::Wheel {
            horizontal: false,
            delta: 120
        }
    );
    assert_eq!(
        WorkspaceEvent::decode(522, turn(-240, 4 | 8), 0),
        WorkspaceEvent::Wheel {
            horizontal: true,
            delta: -240
        }
    );
    // A sideways wheel counts the other way round.
    assert_eq!(
        WorkspaceEvent::decode(526, turn(120, 0), 0),
        WorkspaceEvent::Wheel {
            horizontal: true,
            delta: -120
        }
    );
    assert_eq!(
        WorkspaceEvent::decode(526, turn(i16::MIN, 0), 0),
        WorkspaceEvent::Wheel {
            horizontal: true,
            delta: 32768
        }
    );
    for (code, request) in [
        (0, ScrollRequest::LineBack),
        (1, ScrollRequest::LineForward),
        (2, ScrollRequest::PageBack),
        (3, ScrollRequest::PageForward),
        (4, ScrollRequest::Thumb),
        (5, ScrollRequest::Thumb),
        (6, ScrollRequest::Start),
        (7, ScrollRequest::End),
    ] {
        assert_eq!(ScrollRequest::decode(code), Some(request));
    }
    assert_eq!(ScrollRequest::decode(8), None);
    assert_eq!(ScrollRequest::decode(u16::MAX), None);
}

#[test]
fn scroll_requests_move_by_lines_pages_and_the_thumb() {
    let info = tagSCROLLINFO {
        nMax: 900,
        nPage: 200,
        nPos: 100,
        nTrackPos: 333,
        ..Default::default()
    };
    assert_eq!(ScrollRequest::LineBack.position(&info, 1), 76);
    assert_eq!(ScrollRequest::LineForward.position(&info, 3), 172);
    assert_eq!(ScrollRequest::PageBack.position(&info, 1), -100);
    assert_eq!(ScrollRequest::PageForward.position(&info, 1), 300);
    assert_eq!(ScrollRequest::Thumb.position(&info, 1), 333);
    assert_eq!(ScrollRequest::Start.position(&info, 1), 0);
    assert_eq!(ScrollRequest::End.position(&info, 1), 900);
    // Out of range numbers wrap. Windows clamps the position afterwards.
    let far = tagSCROLLINFO {
        nPos: i32::MAX,
        nPage: u32::MAX,
        ..Default::default()
    };
    assert_eq!(
        ScrollRequest::LineForward.position(&far, i32::MAX),
        i32::MAX.wrapping_add(i32::MAX.wrapping_mul(24))
    );
    assert_eq!(ScrollRequest::PageForward.position(&far, 1), i32::MAX - 1);
}

#[test]
fn wheel_turns_add_up_to_whole_notches_on_each_axis() {
    let mut total = 0;
    assert_eq!((wheel_notches(&mut total, 60), total), (0, 60));
    assert_eq!((wheel_notches(&mut total, 60), total), (1, 0));
    assert_eq!((wheel_notches(&mut total, -250), total), (-2, -10));
    assert_eq!((wheel_notches(&mut total, 130), total), (1, 0));
    let slot = ViewSlot::default();
    let view = slot.get();
    assert_eq!(slot.turn_wheel(false, 100), 0);
    assert_eq!(slot.turn_wheel(true, 240), 2);
    assert_eq!(slot.turn_wheel(false, 20), 1);
    assert_eq!(slot.turn_wheel(true, -119), 0);
    assert_eq!(slot.get().wheel, [0, -119]);
    // Counting a turn keeps the same view in the slot.
    assert!(slot.current(&view));
}

#[test]
fn a_small_workspace_gets_only_the_scroll_bars_it_needs() {
    let bars = (17, 17);
    assert_eq!(needed_bars((500, 400), 0, (300, 200), bars), (false, false));
    assert_eq!(needed_bars((250, 400), 0, (300, 200), bars), (true, false));
    assert_eq!(needed_bars((500, 150), 0, (300, 200), bars), (false, true));
    // One bar takes room from the other direction, which may then need one too.
    assert_eq!(needed_bars((250, 210), 0, (300, 200), bars), (true, true));
    assert_eq!(needed_bars((310, 150), 0, (300, 200), bars), (true, true));
    // Bars that already show are counted back into the client size.
    let both = WS_HSCROLL | WS_VSCROLL;
    assert_eq!(
        needed_bars((283, 383), both, (300, 400), bars),
        (false, false)
    );
    assert_eq!(
        needed_bars((282, 383), both, (300, 400), bars),
        (true, true)
    );
    assert_eq!(
        needed_bars((i32::MAX, i32::MIN), both, (0, 0), (i32::MAX, i32::MAX)),
        (true, true)
    );
}

#[test]
fn a_control_scrolls_into_view_by_the_shortest_distance() {
    assert_eq!(reveal_offset(10, 50, 100), 0);
    assert_eq!(reveal_offset(-20, 30, 100), -20);
    assert_eq!(reveal_offset(80, 130, 100), 30);
    assert_eq!(reveal_offset(100, 100, 100), 0);
    // A control wider than the room is left where it is.
    assert_eq!(reveal_offset(-5, 500, 100), 0);
    assert_eq!(reveal_offset(i32::MIN, i32::MAX, 10), i32::MIN);
}

#[test]
fn tab_widths_stay_between_their_limits() {
    let fixed = ui_px(26) + ui_px(6);
    assert_eq!(
        tab_strip_extent(100_000, 1),
        (100_000 - ui_px(26), ui_px(280))
    );
    assert_eq!(tab_strip_extent(600, 32).1, ui_px(150));
    assert_eq!(
        tab_strip_extent(fixed + 4 * ui_px(200), 4),
        (fixed + 4 * ui_px(200) - ui_px(26), ui_px(200))
    );
    // No room and no tabs still give a strip and a tab of some size.
    assert_eq!(tab_strip_extent(0, 0), (1, ui_px(150)));
    assert_eq!(tab_strip_extent(-50, -4), (1, ui_px(150)));
    let rect = tagRECT {
        left: 100,
        right: 300,
        ..Default::default()
    };
    assert_eq!(tab_side(2, 150, rect), (false, false));
    assert_eq!(tab_side(2, 201, rect), (true, false));
    assert_eq!(tab_side(2, 300 - ui_px(22), rect), (true, true));
    // The plan tab has no close box.
    assert_eq!(tab_side(0, 299, rect), (true, false));
    let far = tagRECT {
        left: i32::MAX - 1,
        right: i32::MAX,
        ..Default::default()
    };
    assert_eq!(tab_side(1, i32::MIN, far), (false, false));
}

#[test]
fn only_the_original_view_commands_run_from_shortcuts() {
    for cmd in VIEW_SWAP..=VIEW_CLOSE_ALL {
        assert!(shortcut_runs(cmd));
    }
    for cmd in [
        0,
        VIEW_SWAP - 1,
        VIEW_CLOSE_OTHERS,
        VIEW_RENAME,
        VIEW_PROJECT,
        VIEW_TAB_PICKER,
        VIEW_FIRST,
        ORBIT_VIEW,
    ] {
        assert!(!shortcut_runs(cmd));
    }
    let book = Windows::default();
    let mut tabs = TabOrder::default();
    assert!(tabs.touch(0));
    book.tabs.set(tabs);
    // One view has nothing to switch to.
    assert_eq!(book.previous(VIEW_SWAP), None);
    for slot in [1, 2] {
        assert!(tabs.touch(slot));
    }
    book.tabs.set(tabs);
    assert_eq!(book.previous(VIEW_SWAP), Some(1));
    assert_eq!(book.previous(VIEW_NEXT), Some(0));
    assert_eq!(book.previous(VIEW_PREVIOUS), Some(1));
    assert_eq!(book.previous(VIEW_CLOSE), None);
    let choices = tiling_choices(VIEW_VERTICAL, true);
    assert_eq!(
        choices.map(|(id, _, checked)| (id, checked)),
        [
            (VIEW_TABS, false),
            (VIEW_HORIZONTAL, false),
            (VIEW_VERTICAL, true)
        ]
    );
    assert!(tiling_choices(VIEW_TABS, false)[0].2);
    assert!(choices.iter().all(|(_, label, _)| label.last() == Some(&0)));
    assert_eq!(selected_page(0), -1);
    assert_eq!(selected_page(1), 0);
    assert_eq!(selected_page(5), 4);
    assert_eq!(selected_page(i64::MAX), -1);
    assert_eq!(selected_page(i64::from(i32::MIN)), -1);
}

#[test]
fn captions_join_the_document_and_view_names_or_stay_empty() {
    let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    let caption = compose_caption(&units("House.plan"), &units("Floor Plan"));
    assert_eq!(text_of(&caption), "House.plan [Floor Plan]");
    // 150 + 2 + 421 + 1 units leave room for exactly one terminator.
    let fits = compose_caption(&[65; 150], &[66; 421]);
    assert_eq!(caption_units(&fits).len(), 574);
    assert_eq!((fits[573], fits[574], fits[575]), (93, 0, 0));
    let full = compose_caption(&[65; 150], &[66; 422]);
    assert_eq!((full[574], full[575]), (93, 0));
    // One unit more cannot be terminated, so nothing is shown.
    assert_eq!(compose_caption(&[65; 150], &[66; 423]), [0; 576]);
    let title = numbered_title(0, &units("A&B\tC"));
    assert_eq!(text_of(&title), "&1   A&&B C");
    assert_eq!(text_of(&numbered_title(7, &[])), "&8   ");
    assert_eq!(caption_units(&numbered_title(3, &[88; 2000])).len(), 783);
}

#[test]
fn views_are_named_by_kind_label_and_document() {
    on_fresh_thread(|| {
        let book = book();
        let set = |slot: i32, change: fn(&mut View)| {
            book.slot(slot).unwrap().update(|mut view| {
                change(&mut view);
                view
            })
        };
        set(0, |view| view.kind = PLAN_VIEW);
        set(1, |view| {
            view.kind = SHEETS;
            write_wide(&mut view.label, c"Set A");
        });
        set(2, |view| {
            view.kind = WALK_VIEW;
            view.walker = true;
        });
        set(3, |view| view.kind = ESTIMATE);
        assert_eq!(text_of(&view_label(0)), "Floor Plan");
        assert_eq!(text_of(&view_label(1)), "Layout: Set A");
        assert_eq!(text_of(&view_label(2)), "Walkthrough");
        assert_eq!(text_of(&view_label(3)), "Materials List");
        assert!(view_label(-1).is_empty());
        assert!(view_label(VIEW_LIMIT - VIEW_FIRST).is_empty());
        assert_eq!(text_of(&window_caption(1)), "Untitled [Layout: Set A]");
        assert_eq!(text_of(&window_caption(-1)), "Untitled []");
        let mut title = [0xFFFF_u16; 1024];
        // SAFETY: the buffer holds the 1024 units the export may write.
        unsafe {
            view_title(std::ptr::null_mut());
            view_title(title.as_mut_ptr());
        }
        assert_eq!(text_of(&title), "Untitled - [Floor Plan] - Open Architect");
        // SAFETY: the title is built from this thread's own editor.
        let owned = unsafe { desktop_title() };
        assert_eq!(owned.last(), Some(&0));
        assert_eq!(text_of(&owned), text_of(&title));
        let pose = json::Owned::from_bytes(br#"{"id":"c1"}"#).unwrap();
        let saved = View {
            pose: CameraPose::snapshot(pose.view()),
            ..Default::default()
        };
        let sheet = book.snapshot(1).unwrap();
        let host = View {
            editor: test_window(4),
            ..Default::default()
        };
        assert_eq!(tab_icon(0, &saved), c"view.plan");
        assert_eq!(tab_icon(1, &sheet), c"view.layout");
        assert_eq!(tab_icon(3, &host), c"window.side.estimate");
        assert_eq!(tab_icon(2, &book.snapshot(2).unwrap()), c"view.walk");
        assert_eq!(tab_icon(4, &saved), c"camera.openView");
        assert_eq!(tab_icon(4, &View::default()), c"view.3d");
    });
}

#[test]
fn queued_input_is_routed_only_for_keys_presses_and_wheels() {
    let window = test_window(9);
    for (message, kind, key) in [
        (256, InputKind::KeyDown, true),
        (260, InputKind::SystemKeyDown, true),
        (257, InputKind::KeyUp, false),
        (513, InputKind::Press, false),
        (516, InputKind::RightPress, false),
        (519, InputKind::MiddlePress, false),
        (522, InputKind::Wheel, false),
        (526, InputKind::HorizontalWheel, false),
    ] {
        let input = QueuedInput::decode(tagMSG {
            hwnd: window.raw(),
            message,
            wParam: 65,
            lParam: 1 << 30,
            ..Default::default()
        })
        .unwrap();
        assert_eq!((input.kind, input.key_press()), (kind, key));
        assert_eq!(input.window(), window);
        assert_eq!(
            (
                input.message.message,
                input.message.wParam,
                input.message.lParam
            ),
            (message, 65, 1 << 30)
        );
    }
    // A message with no window is not for a workspace.
    assert!(QueuedInput::decode(tagMSG {
        message: 256,
        ..Default::default()
    })
    .is_none());
    // Nothing that could carry an address or a callback is passed on.
    for message in [0, 15, 74, 78, 258, 273, 275, 512, 514, 515, 32768 + 51] {
        assert!(QueuedInput::decode(tagMSG {
            hwnd: window.raw(),
            message,
            ..Default::default()
        })
        .is_none());
    }
}

#[test]
fn workspace_keys_decode_repeats_modifiers_and_text_fields() {
    let class = |name: &str| name.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let find = WorkspaceKey::decode(70, 1 << 30, (true, false, false), false, &class("Edit"));
    assert!(find.key == 70 && find.ctrl && !find.shift && !find.alt);
    assert!(find.repeat && find.field && !find.layout);
    assert_eq!(find.action(), KeyAction::Search);
    let combo = WorkspaceKey::decode(8, 0, (false, false, false), false, &class("ComboBox"));
    assert!(combo.field && !combo.repeat);
    assert_eq!(combo.action(), KeyAction::Normal);
    let list = WorkspaceKey::decode(8, 1, (false, false, false), false, &class("ListBox"));
    assert!(!list.field && !list.repeat);
    assert_eq!(list.action(), KeyAction::Backspace);
    // A window with no class name is not a text field.
    let unknown = WorkspaceKey::decode(27, 0, (false, true, true), true, &[0; 64]);
    assert!(!unknown.field && unknown.shift && unknown.alt && unknown.layout);
    assert_eq!(unknown.action(), KeyAction::Sheet);
    // No shortcut table is consulted away from the editor thread.
    assert_eq!(find.shortcut(), None);
    assert_eq!(list.shortcut(), None);
}

#[test]
fn notification_headers_are_read_one_field_at_a_time() {
    let frame = ();
    // SAFETY: a null record is allowed.
    assert!(unsafe { Notice::borrow(&frame, std::ptr::null_mut()) }.is_none());
    // Exactly one header at an odd address: nothing after it is readable.
    let (bytes, record) = odd_record::<tagNMHDR>(|record| {
        // SAFETY: the buffer has room for the header, which is written
        // field by field without assuming alignment.
        unsafe {
            (&raw mut (*record).hwndFrom).write_unaligned(test_window(0x1234).raw());
            (&raw mut (*record).idFrom).write_unaligned(u64::MAX - 2);
            (&raw mut (*record).code).write_unaligned(-2i32 as u32);
        }
    });
    let before = bytes.clone();
    // SAFETY: the record is a readable header for the length of `frame`,
    // and its code is not a request for tip text.
    let notice = unsafe { Notice::borrow(&frame, record) }.unwrap();
    assert_eq!(notice.from(), test_window(0x1234));
    assert_eq!(notice.id(), u64::MAX - 2);
    assert_eq!(notice.code(), -2i32 as u32);
    // Only a tooltip's request for text has a text field.
    assert!(notice.tip().is_none());
    assert!(!tab_tip(notice));
    assert_eq!(bytes, before);
}

/// A whole tooltip text request at an odd address, asking about `tool`.
#[cfg(test)]
fn tip_request(from: Hwnd, tool: u64) -> (Vec<u8>, *mut tagNMTTDISPINFOW) {
    odd_record::<tagNMTTDISPINFOW>(|record| {
        // SAFETY: the buffer has room for the record, and the header is
        // written field by field without assuming alignment.
        unsafe {
            (&raw mut (*record).hdr.hwndFrom).write_unaligned(from.raw());
            (&raw mut (*record).hdr.idFrom).write_unaligned(tool);
            (&raw mut (*record).hdr.code).write_unaligned(TTN_GETDISPINFOW);
        }
    })
}

#[test]
fn a_tooltip_answer_writes_only_the_text_address() {
    static UNENDED: [u16; 2] = [65, 66];
    let frame = ();
    let (bytes, record) = tip_request(test_window(8), 3);
    let before = bytes.clone();
    // SAFETY: the record is a whole, writable text request that outlives
    // `frame`.
    let notice = unsafe { Notice::borrow(&frame, record.cast()) }.unwrap();
    assert_eq!((notice.from(), notice.id()), (test_window(8), 3));
    assert_eq!(notice.code(), TTN_GETDISPINFOW);
    // Text without a terminator is refused and nothing is written.
    assert!(!notice.tip().unwrap().set(&UNENDED));
    assert_eq!(bytes, before);
    let text: &'static [u16] = wide_str!("Close View (Ctrl+W)");
    assert!(notice.tip().unwrap().set(text));
    let field = 1 + std::mem::offset_of!(tagNMTTDISPINFOW, lpszText);
    let end = field + size_of::<*mut u16>();
    assert_eq!(bytes[field..end], (text.as_ptr() as usize).to_ne_bytes());
    assert_eq!(bytes[..field], before[..field]);
    assert_eq!(bytes[end..], before[end..]);
}

#[test]
fn tooltip_requests_are_refused_without_the_editor_tab_control() {
    on_fresh_thread(|| {
        // SAFETY: a null record is allowed.
        assert!(!unsafe { view_tip(std::ptr::null_mut()) });
        let (bytes, record) = tip_request(test_window(8), 0);
        let before = bytes.clone();
        // SAFETY: the record is a whole, writable text request.
        assert!(!unsafe { view_tip(record.cast()) });
        // The same request on a test editor, which has no tab control.
        with_test_editor(|| {
            assert!(TabControl::of_editor().is_none());
            // SAFETY: as above.
            assert!(!unsafe { view_tip(record.cast()) });
        });
        assert_eq!(bytes, before);
    });
}

#[test]
fn owner_draw_records_are_read_one_field_at_a_time() {
    let frame = ();
    // SAFETY: a null record is allowed.
    assert!(unsafe { DrawItem::read(&frame, std::ptr::null_mut()) }.is_none());
    let bounds = tagRECT {
        left: 1,
        top: -2,
        right: 300,
        bottom: 27,
    };
    let (bytes, record) = odd_record::<tagDRAWITEMSTRUCT>(|record| {
        // SAFETY: the buffer has room for the record. Only the fields a
        // tab control states are written, without assuming alignment.
        unsafe {
            (&raw mut (*record).itemID).write_unaligned(7);
            (&raw mut (*record).hwndItem).write_unaligned(test_window(0x77).raw());
            (&raw mut (*record).hDC).write_unaligned(std::ptr::null_mut());
            (&raw mut (*record).rcItem).write_unaligned(bounds);
        }
    });
    let before = bytes.clone();
    // SAFETY: the record is readable for the length of `frame`. Its
    // null device context is never drawn on.
    let item = unsafe { DrawItem::read(&frame, record) }.unwrap();
    assert_eq!((item.control(), item.item()), (test_window(0x77), 7));
    let rect = item.rect();
    assert_eq!(
        (rect.left, rect.top, rect.right, rect.bottom),
        (1, -2, 300, 27)
    );
    assert!(item.dc().raw().is_null());
    // A context whose state cannot be saved is never drawn on.
    assert!(item.dc().saved(|_| ()).is_none());
    on_fresh_thread(move || {
        let mut local = bytes;
        let record = local
            .as_mut_ptr()
            .wrapping_add(1)
            .cast::<tagDRAWITEMSTRUCT>();
        // SAFETY: a null record is allowed, and the other is the readable
        // record built above. Neither is drawn: this is not the editor
        // thread, and the test editor has no tab control to match.
        unsafe {
            draw_view_tab(std::ptr::null_mut());
            draw_view_tab(record);
            with_test_editor(|| draw_view_tab(record));
        }
        assert_eq!(local, before);
    });
}

#[test]
fn native_workspace_data_is_released_exactly_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RELEASED: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn count(data: *mut c_void) {
        RELEASED.fetch_add(data.addr(), Ordering::Relaxed);
    }
    // SAFETY: the routine only counts, whenever it is called.
    let native = unsafe { NativeData::new(std::ptr::without_provenance_mut(3), count) };
    let view = View {
        native: Some(native.clone()),
        ..Default::default()
    };
    let copy = view.clone();
    assert_eq!(RELEASED.load(Ordering::Relaxed), 0);
    copy.native.as_ref().unwrap().release();
    view.native.as_ref().unwrap().release();
    native.release();
    std::mem::drop((view, copy, native));
    assert_eq!(RELEASED.load(Ordering::Relaxed), 3);
}

#[test]
fn view_entry_points_do_nothing_away_from_the_editor_thread() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static CALLED: AtomicBool = AtomicBool::new(false);
    extern "C" fn dialog(_: *mut c_void, _: u32, _: u64, _: i64) -> i64 {
        CALLED.store(true, Ordering::Relaxed);
        0
    }
    extern "C" fn dispose(_: *mut c_void) {
        CALLED.store(true, Ordering::Relaxed);
    }
    on_fresh_thread(|| {
        let dialog: DialogProc = dialog;
        let dispose: unsafe extern "C" fn(*mut c_void) = dispose;
        assert!(!on_editor_thread());
        let book = book();
        let mut tabs = TabOrder::default();
        assert!(tabs.touch(0) && tabs.touch(1));
        book.tabs.set(tabs);
        book.slot(0).unwrap().update(|mut view| {
            view.kind = PLAN_VIEW;
            view
        });
        book.slot(1).unwrap().update(|mut view| {
            view.kind = SHEETS;
            view.editor = test_window(77);
            view.child = test_window(78);
            view.minimum.cx = 10;
            view
        });
        let editor = test_window(77).raw();
        let key = tagMSG {
            hwnd: editor,
            message: 256,
            wParam: 27,
            ..Default::default()
        };
        let mut queued = key;
        let none = std::ptr::null_mut::<c_void>();
        // Every pointer below is null or a local record, the handles name
        // no window, and each entry point checks the thread before it
        // touches a window, the drawing or the camera.
        // SAFETY: as above, for the view commands.
        unsafe {
            assert!(!view_command(VIEW_CLOSE));
            assert!(!view_command(VIEW_NEXT));
            assert!(!view_command(VIEW_FIRST));
            assert!(!view_shortcut(87, true, false, false));
            view_select(0);
            view_canvas(test_window(5).raw());
        }
        // SAFETY: as above, for opening views and cameras.
        unsafe {
            assert!(!view_open(ORBIT_VIEW, std::ptr::null_mut(), true));
            assert!(!view_open(PLAN_VIEW, std::ptr::null_mut(), false));
            assert!(!open_view(ORBIT_VIEW, None, true));
            show_desktop_view(ORBIT_VIEW);
            restore_last_camera();
            view_isometric(1);
        }
        let area = tagRECT {
            right: 800,
            bottom: 600,
            ..Default::default()
        };
        // SAFETY: as above, for refreshing and layout.
        unsafe {
            view_refresh();
            view_sync();
            views_finish();
            view_arrange(area);
            view_tabs_arrange(0, 0, 800);
        }
        // SAFETY: as above, for the workspace editors.
        unsafe {
            assert!(!workspace_show(SHEETS));
            assert!(!workspace_command(DELETE_ITEM));
            workspace_focus(test_window(6).raw());
            workspace_close(editor);
            assert!(!workspace_input(std::ptr::null_mut()));
            assert!(!workspace_input(&mut queued));
            assert!(!route_workspace_input(key));
        }
        let (proc, free) = (Some(dialog), Some(dispose));
        // SAFETY: as above. Neither routine is ever called.
        unsafe {
            assert!(!workspace_open(ESTIMATE, 1, proc, none, free));
            assert!(!workspace_open(ESTIMATE, 1, None, none, None));
            assert!(!workspace_open(ESTIMATE, -1, proc, none, None));
        }
        // SAFETY: as above, for starting and closing every view.
        unsafe {
            views_init();
            views_dispose();
        }
        assert!(workspace_state::<()>(editor).is_none());
        assert!(TabControl::of_editor().is_none());
        assert!(TabStrip::bind(&book, test_window(1)).is_none());
        assert!(!activate_tab(0) && !open_tab(ORBIT_VIEW, None, true));
        assert!(!run_view_command(VIEW_MORE) && !run_workspace_command(SPEC));
        assert!(!mount_workspace(ESTIMATE, |_| unreachable!()));
        assert!(!use_pose(&CameraPose::default()));
        close_view(1);
        tile_views(VIEW_VERTICAL);
        rename_view(1);
        reveal_view();
        view_popup(1, tagPOINT::default());
        choose_view(&book, true);
        size_workspace(book.slot(1).unwrap());
        scroll_workspace(book.slot(1).unwrap(), 1, ScrollRequest::End, 1);
        finish_interaction();
        show_notice(wide_str!("Never shown"));
        // Nothing moved, closed, resized or ran.
        assert_eq!(book.tabs.get(), tabs);
        assert_eq!(view_active(), 1);
        assert_eq!(workspace_active(), editor);
        assert_eq!(workspace_find(SHEETS), editor);
        let sheet = book.snapshot(1).unwrap();
        assert_eq!((sheet.kind, sheet.child), (SHEETS, test_window(78)));
        assert!(!sheet.resizing);
        assert_eq!(book.snapshot(0).unwrap().kind, PLAN_VIEW);
        assert_eq!((book.arrangement.get(), book.width.get()), (0, 0));
        assert_eq!((book.tile.get(), book.live.get()), (0, 0));
        assert!(!book.updating.get() && !book.resetting.get());
        assert!(!CALLED.load(Ordering::Relaxed));
    });
}
