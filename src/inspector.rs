use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::rc::{Rc, Weak};

/// The window manager calls used by the dialogs in this file.
///
/// Windows looks every handle up in its own table, so a window that has
/// closed only makes a call fail. Each method passes plain numbers, or a
/// buffer that it keeps alive until the synchronous call returns, and that
/// makes it safe to call. Almost any of them can still dispatch messages
/// back into this file. Callers keep no view of a drawing, no edit of a
/// draft and no RefCell borrow across one, and they look a child window up
/// again before the next step that needs it.
mod controls {
    use super::*;
    use std::marker::PhantomData;
    use std::ptr::NonNull;

    /// A dialog or one of its child controls.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Window(NonNull<c_void>);

    /// A message that carries only numbers in both directions. The names
    /// follow what this file asks of the list, choice and text controls.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Ask {
        Redraw(bool),
        Font,
        SetFont(i64),
        /// Select all of the text in an edit control.
        SelectText,
        TextChanged,
        MarkText(bool),
        ReadOnly(bool),
        LimitText(u32),
        Check,
        SetCheck(u64),
        ChoiceIndex,
        Choose(i32),
        ClearChoices,
        ChoiceTag(i32),
        TagChoice(i32, i64),
        ListIndex,
        SelectRow(i32),
        ClearRows,
        RowCount,
        RowTag(i32),
        TagRow(i32, i32),
    }

    impl Ask {
        pub(super) fn parts(self) -> (u32, u64, i64) {
            match self {
                Self::Redraw(on) => (11, u64::from(on), 0),
                Self::Font => (49, 0, 0),
                Self::SetFont(font) => (48, font as u64, 1),
                Self::SelectText => (177, 0, -1),
                Self::TextChanged => (184, 0, 0),
                Self::MarkText(changed) => (185, u64::from(changed), 0),
                Self::ReadOnly(on) => (207, u64::from(on), 0),
                Self::LimitText(units) => (197, u64::from(units), 0),
                Self::Check => (240, 0, 0),
                Self::SetCheck(state) => (241, state, 0),
                Self::ChoiceIndex => (327, 0, 0),
                Self::Choose(index) => (334, index as u64, 0),
                Self::ClearChoices => (331, 0, 0),
                Self::ChoiceTag(index) => (336, index as u64, 0),
                Self::TagChoice(index, tag) => (337, index as u64, tag),
                Self::ListIndex => (392, 0, 0),
                Self::SelectRow(row) => (390, row as u64, 0),
                Self::ClearRows => (388, 0, 0),
                Self::RowCount => (395, 0, 0),
                Self::RowTag(row) => (409, row as u64, 0),
                Self::TagRow(row, tag) => (410, row as u64, i64::from(tag)),
            }
        }
    }

    /// Where a control copies one terminated string.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Put {
        ListRow,
        Choice,
        /// The grey hint of an empty search box, shown while it has focus.
        Hint,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Class {
        Label,
        Button,
        Choice,
        Text,
    }

    impl Class {
        fn name(self) -> &'static [u16] {
            match self {
                Self::Label => wide_str!("STATIC"),
                Self::Button => wide_str!("BUTTON"),
                Self::Choice => wide_str!("COMBOBOX"),
                Self::Text => wide_str!("EDIT"),
            }
        }
    }

    /// A child control to create. Every one is visible.
    pub(super) struct NewControl<'a> {
        pub(super) class: Class,
        pub(super) caption: &'a [u16],
        pub(super) style: u32,
        pub(super) sunken: bool,
        pub(super) at: tagRECT,
        pub(super) id: i32,
    }

    /// The window procedures this file adds to a control. Each is given
    /// only numbers, which it has to look up again for every message.
    #[derive(Clone, Copy)]
    pub(super) enum Hook {
        SearchKeys,
        PageKeys(u64),
        Divider(i32, u64),
        Pane(u64),
    }

    impl Hook {
        fn parts(self) -> (SubclassProc, u64, u64) {
            match self {
                Self::SearchKeys => (list_keys, 1, 0),
                Self::PageKeys(ticket) => (page_keys, 2, ticket),
                Self::Divider(id, ticket) => (column_sash, id as u64, ticket),
                Self::Pane(ticket) => (pane_proc, 1, ticket),
            }
        }
    }

    impl Window {
        pub(super) fn new(h: *mut c_void) -> Option<Self> {
            NonNull::new(h).map(Self)
        }

        pub(super) fn raw(self) -> *mut c_void {
            self.0.as_ptr()
        }

        pub(super) fn ask(self, question: Ask) -> i64 {
            let (msg, wp, lp) = question.parts();
            // SAFETY: none of these messages takes or returns an address
            // that either side follows.
            unsafe { SendMessageW(self.raw(), msg, wp, lp) }
        }

        /// The index of the new row, or a negative number.
        pub(super) fn put(self, place: Put, text: &[u16]) -> i32 {
            if !text.contains(&0) {
                return -1;
            }
            let (msg, wp) = match place {
                Put::ListRow => (384, 0),
                Put::Choice => (323, 0),
                Put::Hint => (5377, 1),
            };
            // SAFETY: the text is terminated. The control copies it before
            // this synchronous message returns.
            unsafe { SendMessageW(self.raw(), msg, wp, text.as_ptr() as i64) as i32 }
        }

        /// Pass a key press on to a control.
        pub(super) fn press(self, key: u64, repeat: i64) {
            // SAFETY: WM_KEYDOWN carries a key and its repeat bits.
            unsafe { SendMessageW(self.raw(), 256, key, repeat) };
        }

        /// Report an event of a child control to its dialog.
        pub(super) fn command(self, command: Command, from: Self) {
            let wp = u64::from(command.id as u16) | (u64::from(command.event as u16) << 16);
            // SAFETY: WM_COMMAND carries two numbers and a window handle.
            unsafe { SendMessageW(self.raw(), 273, wp, from.raw() as i64) };
        }

        /// Let the dialog move the focus, so its default button follows.
        pub(super) fn focus_child(self, child: Self) {
            // SAFETY: WM_NEXTDLGCTL carries a window handle and a flag.
            unsafe { SendMessageW(self.raw(), 40, child.raw() as u64, 1) };
        }

        pub(super) fn child(self, id: i32) -> Option<Self> {
            // SAFETY: the dialog is only looked up by its handle.
            Self::new(unsafe { GetDlgItem(self.raw(), id) })
        }

        pub(super) fn parent(self) -> Option<Self> {
            // SAFETY: the child is only looked up by its handle.
            Self::new(unsafe { GetParent(self.raw()) })
        }

        /// The children that the Tab key can reach, in order.
        pub(super) fn tab_stops(self) -> Vec<Self> {
            let next = |from: Self, step| {
                // SAFETY: GetWindow only compares handles.
                Self::new(unsafe { GetWindow(from.raw(), step) })
            };
            std::iter::successors(next(self, 5), |child| next(*child, 2))
                .filter(|child| child.style() & 65536 != 0)
                .collect()
        }

        pub(super) fn style(self) -> i64 {
            // SAFETY: GWL_STYLE is a number that Windows keeps.
            unsafe { GetWindowLongPtrW(self.raw(), -16) }
        }

        pub(super) fn set_text(self, text: &[u16]) {
            if text.contains(&0) {
                // SAFETY: the text is terminated and copied by this call.
                unsafe { SetWindowTextW(self.raw(), text.as_ptr().cast_mut()) };
            }
        }

        pub(super) fn text<const N: usize>(self) -> [u16; N] {
            let mut text = [0; N];
            // SAFETY: the whole buffer is initialized and writable.
            unsafe { GetWindowTextW(self.raw(), text.as_mut_ptr(), N as i32) };
            text
        }

        pub(super) fn enable(self, on: bool) {
            // SAFETY: the call carries a handle and a flag.
            unsafe { EnableWindow(self.raw(), i32::from(on)) };
        }

        pub(super) fn is_enabled(self) -> bool {
            // SAFETY: the window is only looked up by its handle.
            unsafe { IsWindowEnabled(self.raw()) != 0 }
        }

        pub(super) fn show(self, on: bool) {
            // SAFETY: the call carries a handle and a number.
            unsafe { ShowWindow(self.raw(), if on { 5 } else { 0 }) };
        }

        pub(super) fn focus(self) {
            // SAFETY: the window is only looked up by its handle.
            unsafe { SetFocus(self.raw()) };
        }

        pub(super) fn has_focus(self) -> bool {
            // SAFETY: GetFocus takes nothing and returns a handle.
            unsafe { GetFocus() == self.raw() }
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
        pub(super) fn release(self) -> bool {
            let held = self.has_capture();
            if held {
                // SAFETY: the thread that runs this window has the capture.
                unsafe { ReleaseCapture() };
            }
            held
        }

        pub(super) fn redraw(self, erase: bool) {
            // SAFETY: a null rectangle stands for the whole window.
            unsafe { InvalidateRect(self.raw(), null_mut(), i32::from(erase)) };
        }

        pub(super) fn client(self) -> tagRECT {
            let mut rect = tagRECT::default();
            // SAFETY: Windows writes one local rectangle.
            unsafe { GetClientRect(self.raw(), &mut rect) };
            rect
        }

        pub(super) fn bounds(self) -> tagRECT {
            let mut rect = tagRECT::default();
            // SAFETY: Windows writes one local rectangle.
            unsafe { GetWindowRect(self.raw(), &mut rect) };
            rect
        }

        /// The working area of the monitor that shows this window.
        pub(super) fn work_area(self) -> tagRECT {
            let mut info = tagMONITORINFO {
                cbSize: size_of::<tagMONITORINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: the record is initialized and names its own size.
            unsafe { GetMonitorInfoW(MonitorFromWindow(self.raw(), 2), &mut info) };
            info.rcWork
        }

        pub(super) fn dpi(self) -> i32 {
            // SAFETY: the window is only looked up by its handle.
            unsafe { window_dpi(self.raw()) }
        }

        /// Convert a rectangle from dialog units to pixels.
        pub(super) fn pixels(self, mut rect: tagRECT) -> tagRECT {
            // SAFETY: Windows rewrites one local rectangle.
            unsafe { MapDialogRect(self.raw(), &mut rect) };
            rect
        }

        /// Convert a point in this window to the client area of another.
        pub(super) fn point_in(self, other: Self, (x, y): (i32, i32)) -> (i32, i32) {
            let mut at = tagPOINT { x, y };
            // SAFETY: Windows rewrites the one local point it is given.
            unsafe { MapWindowPoints(self.raw(), other.raw(), &mut at, 1) };
            (at.x, at.y)
        }

        pub(super) fn place(self, r: tagRECT) {
            let (width, height) = (r.right - r.left, r.bottom - r.top);
            // SAFETY: the call carries a handle and numbers.
            unsafe { MoveWindow(self.raw(), r.left, r.top, width, height, 1) };
        }

        /// Move a top-level window without changing the active window.
        pub(super) fn move_to(self, left: i32, top: i32, width: i32, height: i32) {
            // SAFETY: the call carries handles and numbers. The flags keep
            // the window's place in the stack, so no second window is used.
            unsafe { SetWindowPos(self.raw(), null_mut(), left, top, width, height, 16 | 4) };
        }

        pub(super) fn create(self, new: &NewControl<'_>) -> Option<Self> {
            if !editor_available() || !new.caption.contains(&0) {
                return None;
            }
            let (id, r) = (new.id as usize, new.at);
            // SAFETY: the class and the caption are terminated. Windows
            // copies them, and keeps the id of a child as a number.
            Self::new(unsafe {
                CreateWindowExW(
                    if new.sunken { 512 } else { 0 },
                    new.class.name().as_ptr().cast_mut(),
                    new.caption.as_ptr().cast_mut(),
                    1073741824 | 268435456 | new.style,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    self.raw(),
                    std::ptr::without_provenance_mut(id),
                    app().instance.get(),
                    null_mut(),
                )
            })
        }

        pub(super) fn destroy(self) {
            // SAFETY: the window is only looked up by its handle.
            unsafe { DestroyWindow(self.raw()) };
        }

        pub(super) fn theme(self) {
            // SAFETY: the palette changes one control of this thread.
            unsafe { theme_control(self.raw()) };
        }

        pub(super) fn hook(self, hook: Hook) -> bool {
            let (procedure, id, data) = hook.parts();
            // SAFETY: each procedure accepts any message for its window and
            // removes itself when that window is destroyed.
            unsafe { SetWindowSubclass(self.raw(), procedure, id, data) != 0 }
        }

        pub(super) fn start_timer(self, id: i32, delay: u32) {
            // SAFETY: without a callback, the timer posts plain messages.
            unsafe { SetTimer(self.raw(), id as u64, delay, None) };
        }

        pub(super) fn stop_timer(self, id: i32) {
            // SAFETY: the call carries a handle and a number.
            unsafe { KillTimer(self.raw(), id as u64) };
        }

        /// Close a modal dialog once its current message has returned.
        pub(super) fn end(self, result: i64) {
            // SAFETY: the dialog is only looked up by its handle.
            unsafe { EndDialog(self.raw(), result) };
        }

        /// Show a help message in front of this dialog.
        pub(super) fn explain(self, message: &[u16], title: &[u16]) {
            if !message.contains(&0) || !title.contains(&0) {
                return;
            }
            let (message, title) = (message.as_ptr().cast_mut(), title.as_ptr().cast_mut());
            // SAFETY: both strings are terminated and outlive the prompt,
            // which only reads them.
            unsafe { native_prompt(self.raw(), message, title, 64) };
        }

        /// Ask for a color, starting from this one. The custom colors are
        /// kept for the next time, even if the choice is canceled.
        pub(super) fn choose_color(self, initial: u32) -> Option<u32> {
            // A nested picker has its own copy, never the same buffer.
            let mut custom = CUSTOM_COLORS.get();
            let mut picker = tagCHOOSECOLORW {
                lStructSize: size_of::<tagCHOOSECOLORW>() as u32,
                hwndOwner: self.raw(),
                rgbResult: initial,
                lpCustColors: custom.as_mut_ptr(),
                Flags: 2 | 1,
                ..Default::default()
            };
            // SAFETY: the record names its own size. It and the sixteen
            // colors it points to stay in place until the picker returns.
            let chosen = unsafe { ChooseColorW(&mut picker) } != 0;
            let color = picker.rgbResult;
            CUSTOM_COLORS.set(custom);
            chosen.then_some(color)
        }

        /// Remember where the children of a dialog started out.
        pub(super) fn measure(self, anchors: &'static [DialogAnchor]) -> DialogFrame {
            // SAFETY: a dialog of this thread is measured by its handle. The
            // frame records which registration the handle belonged to.
            unsafe { dialog_layout(self.raw(), anchors) }
        }
    }

    /// The control that a WM_COMMAND message is about, and what it did.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) struct Command {
        pub(super) id: i32,
        pub(super) event: i32,
    }

    impl Command {
        pub(super) fn decode(wp: u64) -> Self {
            Self {
                id: i32::from(wp as u16),
                event: i32::from((wp >> 16) as u16),
            }
        }
    }

    /// What a message means to a dialog in this file.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Event {
        Open,
        Resized,
        Command(Command),
        Timer(u64),
        Destroyed,
        Other,
    }

    impl Event {
        pub(super) fn decode(msg: u32, wp: u64) -> Self {
            match msg {
                272 => Self::Open,
                5 => Self::Resized,
                273 => Self::Command(Command::decode(wp)),
                275 => Self::Timer(wp),
                130 => Self::Destroyed,
                _ => Self::Other,
            }
        }
    }

    /// The signed coordinates of a mouse message.
    pub(super) fn mouse_point(lp: i64) -> (i32, i32) {
        let word = |shift: u32| i32::from((lp >> shift) as u16 as i16);
        (word(0), word(16))
    }

    /// A message that Windows is dispatching to one of our windows now.
    ///
    /// A few messages lend an address or a drawing context in a parameter.
    /// Only a window procedure can make this value, and only for as long as
    /// its own message runs. The methods that follow a parameter check the
    /// kind of message first. Everything else sees the numbers.
    pub(super) struct Message<'m> {
        target: *mut c_void,
        msg: u32,
        wp: u64,
        lp: i64,
        dispatch: PhantomData<&'m ()>,
    }

    impl<'m> Message<'m> {
        /// # Safety
        /// These are the unchanged arguments of a message that Windows is
        /// dispatching to `target` for as long as `_dispatch` is borrowed.
        pub(super) unsafe fn borrow(
            _dispatch: &'m (),
            target: *mut c_void,
            msg: u32,
            wp: u64,
            lp: i64,
        ) -> Self {
            Self {
                target,
                msg,
                wp,
                lp,
                dispatch: PhantomData,
            }
        }

        pub(super) fn window(&self) -> Option<Window> {
            Window::new(self.target)
        }

        /// The message and its parameters as plain numbers.
        pub(super) fn numbers(&self) -> (u32, u64, i64) {
            (self.msg, self.wp, self.lp)
        }

        pub(super) fn event(&self) -> Event {
            Event::decode(self.msg, self.wp)
        }

        /// Let the procedures below this one handle the message.
        pub(super) fn forward(&self) -> i64 {
            // SAFETY: these are the arguments this procedure was given, and
            // Windows is still dispatching them.
            unsafe { DefSubclassProc(self.target, self.msg, self.wp, self.lp) }
        }

        pub(super) fn unhook(&self, hook: Hook) {
            let (procedure, id, _) = hook.parts();
            // SAFETY: comctl32 keeps the chain of the current message until
            // its last procedure returns.
            unsafe { RemoveWindowSubclass(self.target, procedure, id) };
        }

        /// Start to answer a WM_PAINT or WM_PRINTCLIENT message. Finish the
        /// session before the message returns.
        pub(super) fn paint(&self) -> Option<PaintSession> {
            // SAFETY: the window of this thread is being painted now. Other
            // messages are refused without looking at their parameters.
            unsafe { PaintSession::begin(self.target, self.msg, self.wp) }
        }

        /// Draw a divider, show its cursor, or forward the message.
        pub(super) fn divider(&self) -> i64 {
            // SAFETY: the divider belongs to this thread and Windows is
            // still dispatching these arguments to it.
            unsafe { sash_default(self.target, self.msg, self.wp, self.lp, true) }
        }

        /// Keep the children of a resized dialog in place, or answer a
        /// question about its smallest size. False for other messages.
        pub(super) fn fit(&self, frame: DialogFrame) -> bool {
            // SAFETY: WM_GETMINMAXINFO lends its record until the message
            // returns. No other parameter is used as an address.
            unsafe { resize_dialog(self.target, frame, self.msg, self.wp, self.lp) }
        }
    }
}
use controls::{mouse_point, Ask, Class, Command, Event, Hook, Message, NewControl, Put, Window};

/// Join pieces of text in a buffer of this many units, the terminator
/// included. Text that does not fit is cut off, as in a bounded print.
fn joined_text(parts: &[&[u16]], capacity: usize) -> Vec<u16> {
    let mut text: Vec<_> = parts
        .iter()
        .flat_map(|part| wide_content(part).iter().copied())
        .take(capacity.saturating_sub(1))
        .collect();
    text.push(0);
    text
}

/// The number stored with the selected row of a dialog's list.
fn list_index(dialog: Window) -> i32 {
    let Some(list) = dialog.child(11) else {
        return -1;
    };
    let row = list.ask(Ask::ListIndex) as i32;
    if row < 0 {
        -1
    } else {
        list.ask(Ask::RowTag(row)) as i32
    }
}

fn list_add(dialog: Window, name: &[u16], index: i32) -> i32 {
    let Some(list) = dialog.child(11) else {
        return -1;
    };
    let row = list.put(Put::ListRow, name);
    if row >= 0 {
        list.ask(Ask::TagRow(row, index));
    }
    row
}

fn append_row<'a>(
    rows: &'a mut PlanEdit<'_>,
    label: Option<&CStr>,
    hint: Option<&CStr>,
) -> PlanEdit<'a> {
    let mut row = rows.append_object();
    row.set_optional_text(c"label", label);
    if hint.is_some() {
        row.set_optional_text(c"hint", hint);
    }
    row
}

/// # Safety
/// The list is null or editable, with no other borrow of it in use. Each
/// string is null or terminated. The result belongs to the list.
#[no_mangle]
pub unsafe extern "C" fn list_row(rows: *mut Json, label0: *mut i8, hint: *mut i8) -> *mut Json {
    // SAFETY: the strings are read while their copies are added below. A
    // missing list drops the new row.
    let (mut rows, label, hint) = unsafe {
        (
            PlanEdit::from_raw(rows),
            (!label0.is_null()).then(|| CStr::from_ptr(label0)),
            (!hint.is_null()).then(|| CStr::from_ptr(hint)),
        )
    };
    append_row(&mut rows, label, hint).as_mut_ptr()
}

fn chooser_caption(text: &[u16]) -> Vec<u16> {
    text.iter()
        .copied()
        .take_while(|&ch| ch != 0)
        .chain([0])
        .collect()
}

fn choice_title(text: &CStr) -> Box<[u16]> {
    // Match the original control's 1024-unit conversion limit, including
    // its empty result if a label does not fit. Retain only the used part.
    let mut title = [0u16; 1024];
    write_wide(&mut title, text);
    let end = title.iter().position(|&ch| ch == 0).unwrap_or(1023);
    title[..=end].into()
}

pub(crate) struct ListChoice {
    title: Box<[u16]>,
    hint: Box<[u16]>,
    value: i32,
    enabled: bool,
}

impl ListChoice {
    pub(crate) fn new(title: &CStr, hint: &CStr, value: i32, enabled: bool) -> Self {
        Self {
            title: choice_title(title),
            hint: choice_title(hint),
            value,
            enabled,
        }
    }

    fn rows(source: PlanRef<'_>) -> Vec<Self> {
        source
            .children()
            .enumerate()
            .map(|(index, r)| {
                Self::new(
                    r.text(c"label"),
                    r.text(c"hint"),
                    index as i32,
                    !r.is_null() && !r.flag(c"disabled"),
                )
            })
            .collect()
    }

    fn at(rows: &[Self], index: i32) -> Option<&Self> {
        rows.get(usize::try_from(index).ok()?)
    }

    /// The value that a closed dialog stands for. The dialog returns one
    /// more than the index, because zero means that it was canceled.
    fn chosen(rows: &[Self], code: i64) -> i32 {
        code.checked_sub(1)
            .and_then(|i| i32::try_from(i).ok())
            .and_then(|i| Self::at(rows, i))
            .filter(|r| r.enabled)
            .map_or(-1, |r| r.value)
    }

    fn matches(&self, query: &[u16]) -> bool {
        SearchLocale::User.contains(&self.title, query)
            || SearchLocale::User.contains(&self.hint, query)
    }
}

type GenerateRows = Box<dyn Fn(&[u16]) -> Vec<ListChoice>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ChoiceButton {
    Primary,
    Left,
    Right,
}

pub(crate) struct ChoicePrompt {
    title: Vec<u16>,
    button: Option<Vec<u16>>,
    entries: Vec<ListChoice>,
    selected: i32,
    generate: Option<GenerateRows>,
}

impl ChoicePrompt {
    pub(crate) fn new(
        title: &[u16],
        entries: Vec<ListChoice>,
        selected: i32,
        button: &[u16],
    ) -> Self {
        Self {
            title: chooser_caption(title),
            button: Some(chooser_caption(button)),
            entries,
            selected,
            generate: None,
        }
    }

    /// Finish reading every source before Windows starts pumping messages.
    pub(crate) fn read(title: &[u16], source: PlanRef<'_>, selected: i32, button: &[u16]) -> Self {
        Self::new(title, ListChoice::rows(source), selected, button)
    }

    pub(crate) fn filtered(
        mut self,
        generate: impl Fn(&[u16]) -> Vec<ListChoice> + 'static,
    ) -> Self {
        self.generate = Some(Box::new(generate));
        self
    }

    /// # Safety
    /// The owner is null or a live window on the calling editor thread.
    pub(crate) unsafe fn show(self, owner: *mut c_void) -> i32 {
        unsafe { self.show_actions(owner, None) }.0
    }

    /// Optional buttons act on the same filtered selection as the default button.
    /// # Safety
    /// The owner is null or a live window on the calling editor thread.
    pub(crate) unsafe fn show_actions(
        self,
        owner: *mut c_void,
        actions: Option<[&'static [u16]; 2]>,
    ) -> (i32, ChoiceButton) {
        if visiting_specs() || !on_editor_thread() {
            return (-1, ChoiceButton::Primary);
        }
        let _guard = EditorGuard::enter();
        let owner = if owner.is_null() {
            app().main.get()
        } else {
            owner
        };
        let chooser = Rc::new(Chooser::new(self, actions));
        let callback = chooser.clone();
        let handler = move |window: DialogWindow<'_>, msg, wp, lp| {
            let dispatch = ();
            // SAFETY: the dialog host passes on the message that Windows
            // is dispatching to this window, with its own arguments.
            let message = unsafe { Message::borrow(&dispatch, window.handle, msg, wp, lp) };
            callback.handle(window, &message)
        };
        // SAFETY: the caller vouches for the owner. Resource 206 has the
        // controls that the handler expects. The handler owns its state.
        let code = unsafe { run_dialog(owner, 206, handler) };
        (
            ListChoice::chosen(&chooser.rows(), code),
            chooser.clicked.get(),
        )
    }
}

/// A chooser while its dialog is open. A message that arrives inside
/// another one is ignored, so a nested change of the query cannot see a
/// partly filled list. No borrow of the rows is held over a window call.
struct Chooser {
    actions: Option<[&'static [u16]; 2]>,
    clicked: Cell<ChoiceButton>,
    title: Vec<u16>,
    button: Option<Vec<u16>>,
    selected: i32,
    generate: Option<GenerateRows>,
    entries: RefCell<Rc<[ListChoice]>>,
    layout: Cell<DialogFrame>,
    busy: Cell<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ChooserAction {
    Filter,
    Describe,
    Cancel,
    Accept(ChoiceButton),
}

impl ChooserAction {
    fn decode(command: Command) -> Option<Self> {
        match (command.id, command.event) {
            (10, 768) => Some(Self::Filter),
            (11, 1) => Some(Self::Describe),
            (2, _) => Some(Self::Cancel),
            (1, _) | (11, 2) => Some(Self::Accept(ChoiceButton::Primary)),
            (13, 0) => Some(Self::Accept(ChoiceButton::Left)),
            (14, 0) => Some(Self::Accept(ChoiceButton::Right)),
            _ => None,
        }
    }
}

impl Chooser {
    fn new(prompt: ChoicePrompt, actions: Option<[&'static [u16]; 2]>) -> Self {
        Self {
            actions,
            clicked: Cell::new(ChoiceButton::Primary),
            title: prompt.title,
            button: prompt.button,
            selected: prompt.selected,
            generate: prompt.generate,
            entries: RefCell::new(prompt.entries.into()),
            layout: Cell::default(),
            busy: Cell::new(false),
        }
    }

    /// The rows as they are now. They stay alive if the query changes.
    fn rows(&self) -> Rc<[ListChoice]> {
        self.entries.borrow().clone()
    }

    fn enter(&self) -> Option<TemporaryCell<'_, bool>> {
        (!self.busy.get()).then(|| TemporaryCell::new(&self.busy, true))
    }

    fn handle(&self, window: DialogWindow<'_>, message: &Message<'_>) -> i64 {
        if !window.is_live() {
            return 0;
        }
        let (Some(_busy), Some(dialog)) = (self.enter(), message.window()) else {
            return 0;
        };
        if message.event() == Event::Open {
            self.open(window, dialog);
            return 1;
        }
        if message.fit(self.layout.get()) {
            return 1;
        }
        let Event::Command(command) = message.event() else {
            return 0;
        };
        let Some(action) = ChooserAction::decode(command) else {
            return 0;
        };
        match action {
            ChooserAction::Filter => self.filter(window, dialog),
            ChooserAction::Describe => self.describe(dialog),
            ChooserAction::Cancel => dialog.end(0),
            ChooserAction::Accept(button) => {
                if button != ChoiceButton::Primary && self.actions.is_none() {
                    return 0;
                }
                let index = list_index(dialog);
                if ListChoice::at(&self.rows(), index).is_some_and(|row| row.enabled) {
                    self.clicked.set(button);
                    dialog.end(i64::from(index) + 1);
                }
            }
        }
        1
    }

    fn open(&self, window: DialogWindow<'_>, dialog: Window) {
        static ANCHORS: [DialogAnchor; 7] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 11,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 12,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 14,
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
        dialog.set_text(&self.title);
        if let Some(labels) = self.actions {
            for (id, label) in [13, 14].into_iter().zip(labels) {
                if let Some(button) = dialog.child(id) {
                    button.set_text(label);
                    button.show(true);
                }
            }
        }
        if let (Some(button), Some(accept)) = (&self.button, dialog.child(1)) {
            accept.set_text(button);
        }
        if let Some(search) = dialog.child(10) {
            search.ask(Ask::LimitText(255));
            search.hook(Hook::SearchKeys);
        }
        self.layout.set(dialog.measure(&ANCHORS));
        self.filter(window, dialog);
    }

    /// Show the hint of the selected row, and allow only an enabled one.
    fn describe(&self, dialog: Window) {
        let rows = self.rows();
        let row = ListChoice::at(&rows, list_index(dialog));
        if let Some(hint) = dialog.child(12) {
            hint.set_text(row.map_or(wide_str!("No matches"), |r| &r.hint));
        }
        for id in [1, 13, 14] {
            if let Some(button) = dialog.child(id) {
                button.enable(row.is_some_and(|r| r.enabled));
            }
        }
    }

    fn filter(&self, window: DialogWindow<'_>, dialog: Window) {
        let query = dialog.child(10).map_or([0; 256], Window::text::<256>);
        if let Some(generate) = &self.generate {
            let rows = generate(wide_content(&query)).into();
            let old = self.entries.replace(rows);
            std::mem::drop(old);
        }
        let Some(list) = dialog.child(11).filter(|_| window.is_live()) else {
            return;
        };
        list.ask(Ask::Redraw(false));
        list.ask(Ask::ClearRows);
        let mut selected = 0;
        for (index, entry) in (0..).zip(self.rows().iter()) {
            if !window.is_live() {
                return;
            }
            if self.generate.is_none() && !entry.matches(&query) {
                continue;
            }
            let row = list_add(dialog, &entry.title, index);
            if self.selected == index {
                selected = row;
            }
        }
        if !window.is_live() {
            return;
        }
        list.ask(Ask::SelectRow(selected));
        list.ask(Ask::Redraw(true));
        list.redraw(true);
        self.describe(dialog);
    }
}

/// The keys that move through a list while its search box has the focus.
fn list_navigation(msg: u32, key: u64) -> bool {
    msg == 256 && matches!(key, 33 | 34 | 38 | 40)
}

/// # Safety
/// Windows calls this for the search box it was added to, with the
/// arguments of the message it is dispatching.
unsafe extern "C" fn list_keys(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _subclass: u64,
    _data: u64,
) -> i64 {
    let dispatch = ();
    // SAFETY: the arguments are those of the message being dispatched.
    let message = unsafe { Message::borrow(&dispatch, h, msg, wp, lp) };
    if message.event() == Event::Destroyed {
        message.unhook(Hook::SearchKeys);
    }
    if list_navigation(msg, wp) {
        let dialog = message.window().and_then(Window::parent);
        if let Some(list) = dialog.and_then(|dialog| dialog.child(11)) {
            list.press(wp, lp);
        }
        return 0;
    }
    message.forward()
}

/// # Safety
/// The owner and terminated strings are borrowed for this call. The
/// row array is read once before displaying the dialog.
#[no_mangle]
pub unsafe extern "C" fn choose_item(
    owner: *mut c_void,
    title: *mut u16,
    rows: *mut Json,
    initial: i32,
    button: *mut u16,
) -> i32 {
    // SAFETY: the caller lends the same inputs, and there is no filter.
    unsafe { choose_filtered(owner, title, rows, initial, button, None) }
}

/// # Safety
/// All native inputs must remain valid through this synchronous call.
/// An optional filter gets exclusive use of rows and a temporary query.
/// Neither may be freed or retained by the filter.
#[no_mangle]
pub unsafe extern "C" fn choose_filtered(
    owner: *mut c_void,
    title: *mut u16,
    rows: *mut Json,
    initial: i32,
    button: *mut u16,
    filter: Option<FilterRows>,
) -> i32 {
    if rows.is_null() || visiting_specs() || !on_editor_thread() {
        return -1;
    }
    // SAFETY: all strings and displayed columns are copied before dispatch.
    let mut prompt = unsafe {
        ChoicePrompt::read(
            wide_units(title),
            PlanRef::from_raw(rows),
            initial,
            wide_units(button),
        )
    };
    if button.is_null() {
        prompt.button = None;
    }
    if let Some(filter) = filter {
        // SAFETY: the list and its filter are lent until this call returns.
        // The prompt that owns the source is consumed before that.
        let source = unsafe { native_rows::NativeRows::lend(rows, filter) };
        prompt = prompt.filtered(move |query| source.rebuild_choices(query));
    }
    // SAFETY: the caller vouches for the owner.
    unsafe { prompt.show(owner) }
}

fn clear_rows(mut rows: PlanEdit<'_>) {
    for index in (0..rows.view().count()).rev() {
        rows.remove(index);
    }
}

/// A list that native code fills again for each query.
mod native_rows {
    use super::*;

    pub(super) struct NativeRows {
        rows: *mut Json,
        filter: FilterRows,
    }

    impl NativeRows {
        /// # Safety
        /// Until this value is dropped, `rows` is an editable list that only
        /// `filter` and this value use. The filter takes that list and a
        /// terminated query, and keeps neither of them when it returns.
        pub(super) unsafe fn lend(rows: *mut Json, filter: FilterRows) -> Self {
            Self { rows, filter }
        }

        /// Empty the list, let the filter add rows and copy the result.
        pub(super) fn rebuild_choices(&self, query: &[u16]) -> Vec<ListChoice> {
            let mut query = chooser_caption(query);
            // SAFETY: `lend` gives this value the list between two calls of
            // the filter. Each borrow ends on its own line: the filter runs
            // with none, and the labels are copied as soon as it returns.
            unsafe {
                clear_rows(PlanEdit::from_raw(self.rows));
                (self.filter)(self.rows, query.as_mut_ptr());
                ListChoice::rows(PlanRef::from_raw(self.rows))
            }
        }
    }
}

fn field_space(b: u8) -> bool {
    matches!(b, b' ' | 9..=13)
}

fn field_trim(s: &[u8]) -> &[u8] {
    let start = s.iter().position(|&b| !field_space(b)).unwrap_or(s.len());
    let text = &s[start..];
    &text[..text
        .iter()
        .rposition(|&b| !field_space(b))
        .map_or(0, |n| n + 1)]
}

fn scalar(input: &[u8], factor: bool) -> Option<f64> {
    let text = field_trim(input);
    if factor && text.iter().any(|b| matches!(b, b'e' | b'E')) {
        return None;
    }
    let x = std::str::from_utf8(text).ok()?.parse::<f64>().ok()?;
    x.is_finite().then_some(x)
}

/// A C caller also receives certain well-formed, out-of-range values.
/// Rust callers only consume successful parses.
#[derive(Clone, Copy)]
struct FieldNumber {
    value: f64,
    valid: bool,
}

impl FieldNumber {
    fn checked(self) -> Option<f64> {
        self.valid.then_some(self.value)
    }

    fn finite(value: f64) -> Self {
        Self {
            value,
            valid: value.is_finite(),
        }
    }
}

fn field_literal(s: &[u8], kind: i32, units: i32) -> Option<FieldNumber> {
    match kind {
        PAPER_LENGTH | PAPER_HEIGHT | DISTANCE | POSITIVE => {
            let unit = if matches!(kind, PAPER_LENGTH | PAPER_HEIGHT) {
                if units >= MM {
                    MM
                } else {
                    INCHES
                }
            } else {
                units
            };
            if s.windows(2)
                .any(|pair| pair[1] == b'/' && field_space(pair[0]))
            {
                return None;
            }
            let value = length_inches(s, unit)?;
            Some(FieldNumber {
                value,
                valid: value.abs() < 1e7,
            })
        }
        DEGREES | ANGLE_VALUE | PITCH_ANGLE => {
            let (value, valid) = angle_degrees(s)?;
            Some(FieldNumber { value, valid })
        }
        ROOF_PITCH if s.contains(&b':') => {
            let split = s.iter().position(|&ch| ch == b':')?;
            let rise = scalar(&s[..split], false)?;
            let run = scalar(&s[split + 1..], false)?;
            (run > 0.).then(|| FieldNumber::finite(12. * rise / run))
        }
        _ => scalar(s, false).map(FieldNumber::finite),
    }
}

// One operation per field. Fractions use a slash with no preceding space.
// A hyphen after the feet mark separates feet and inches.
fn evaluate_field(input: &[u8], kind: i32, units: i32) -> Option<FieldNumber> {
    if input.len() >= 512 {
        return None;
    }
    let input = field_trim(input);
    if input.is_empty() {
        return None;
    }
    let literal = |text: &[u8]| field_literal(text, kind, units);
    let first = literal(input);
    if first.is_some_and(|r| r.valid) {
        return first;
    }
    let value = |s: &[u8]| literal(s).and_then(FieldNumber::checked);
    for (i, &op) in input.iter().enumerate().skip(1).rev() {
        if !matches!(op, b'+' | b'-' | b'*') && (op != b'/' || !field_space(input[i - 1])) {
            continue;
        }
        let left = field_trim(&input[..i]);
        if left.is_empty() || (op == b'-' && left.last() == Some(&b'\'')) {
            continue;
        }
        let right = &input[i + 1..];
        let result = match op {
            b'+' => value(left).zip(value(right)).map(|(a, b)| a + b),
            b'-' => value(left).zip(value(right)).map(|(a, b)| a - b),
            b'*' => value(left)
                .zip(scalar(right, true))
                .or_else(|| scalar(left, true).zip(value(right)))
                .map(|(a, b)| a * b),
            _ => value(left)
                .zip(scalar(right, true).filter(|&b| b != 0.0))
                .map(|(a, b)| a / b),
        };
        if let Some(x) = result {
            return Some(FieldNumber::finite(x));
        }
    }
    first
}

pub(crate) fn field_number(text: &CStr, kind: i32, units: i32) -> Option<f64> {
    evaluate_field(text.to_bytes(), kind, units)?.checked()
}

/// # Safety
/// The input is null or terminated. A non-null output must be writable.
#[no_mangle]
pub unsafe extern "C" fn read_field_number(
    s: *mut i8,
    kind: i32,
    units: i32,
    out: *mut f64,
) -> bool {
    if s.is_null() || out.is_null() {
        return false;
    }
    // SAFETY: the text is terminated. It is read completely before the
    // result is written, so the two may overlap.
    let Some(number) = evaluate_field(unsafe { CStr::from_ptr(s) }.to_bytes(), kind, units) else {
        return false;
    };
    // SAFETY: the output is writable, and is left alone after a failure.
    unsafe { out.write(number.value) };
    number.valid
}

#[cfg(test)]
mod field_tests {
    use super::*;

    #[test]
    fn operators_respect_feet_inches_and_fraction_marks() {
        assert_eq!(field_number(c"8'-1 1/2\" / 3", POSITIVE, MM), Some(32.5));
        assert_eq!(field_number(c"2 * 3'", DISTANCE, FEET), Some(72.0));
        assert_eq!(field_number(c"1/4\x0b+\t1/2", DISTANCE, INCHES), Some(0.75));
        assert_eq!(field_number(c"12d30m - 1d", DEGREES, INCHES), Some(11.5));
        assert_eq!(field_number(c"1e-4", REAL_VALUE, INCHES), Some(0.0001));
        assert_eq!(field_number(c" 36 / -4", INTEGER, FEET), Some(-9.0));
    }

    #[test]
    fn fields_reject_incomplete_expressions_and_overflow() {
        for bad in [c"", c"1/2/", c"/2", c"1 / 0", c"1 + ", c"1+2+3", c"1\xff"] {
            assert_eq!(field_number(bad, DISTANCE, INCHES), None);
        }
        assert_eq!(field_number(c"1e309", REAL_VALUE, INCHES), None);
        assert_eq!(field_number(c"1e308 * 2", REAL_VALUE, INCHES), None);
        assert_eq!(field_number(c"1.5 / 1e1", REAL_VALUE, INCHES), None);
        assert_eq!(field_number(c"5' * 6'", DISTANCE, INCHES), None);
        assert_eq!(field_number(c"45d60m", DEGREES, MM), None);
        assert_eq!(field_number(c"10000000", DISTANCE, INCHES), None);
        let boundary = CString::new(format!("{:>511}", 1)).unwrap();
        let too_long = CString::new(format!("{:>512}", 1)).unwrap();
        assert_eq!(field_number(&boundary, INTEGER, INCHES), Some(1.0));
        assert_eq!(field_number(&too_long, INTEGER, INCHES), None);
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
struct NumberFormat {
    units: i32,
    fraction: i32,
    dms: bool,
}

impl NumberFormat {
    /// Show numbers the way the drawing does.
    const PLAN: Self = Self {
        units: -1,
        fraction: 0,
        dms: false,
    };
}

thread_local! {
    // Remember choices between dialogs without passing addresses of shared
    // buffers to nested color pickers.
    static NUMBER_FORMAT: Cell<NumberFormat> = const { Cell::new(NumberFormat::PLAN) };
    static CUSTOM_COLORS: Cell<[u32; 16]> = const { Cell::new([0; 16]) };
    static LAST_TECHNIQUE: Cell<i32> = const { Cell::new(0) };
}

/// The units of the open drawing, or the default ones without a drawing.
fn drawing_units() -> i32 {
    // SAFETY: plan() is null or the live drawing of this thread. Reading a
    // setting from it here cannot run other code.
    plan_units(unsafe { PlanRef::from_raw(plan()) })
}

/// The units in which a dialog reads a number without a suffix.
fn field_units() -> i32 {
    match NUMBER_FORMAT.get().units {
        units if units >= 0 => units,
        _ => drawing_units(),
    }
}

/// How dialogs show numbers now. These are plain numbers, so that no view
/// of the drawing stays open while a control is being filled.
#[derive(Clone, Copy)]
struct DisplayFormat {
    unit: i32,
    paper_unit: i32,
    fraction: i32,
    places: i32,
    dms: bool,
}

impl DisplayFormat {
    fn new(drawing: PlanRef<'_>, style: NumberFormat) -> Self {
        let (fraction, places) = display_precision(drawing);
        let unit = plan_units(drawing);
        Self {
            unit: if style.units < 0 { unit } else { style.units },
            paper_unit: if unit >= MM { MM } else { INCHES },
            fraction: if style.fraction != 0 {
                style.fraction
            } else {
                fraction
            },
            places,
            dms: style.dms,
        }
    }

    fn current() -> Self {
        // SAFETY: plan() is null or the live drawing of this thread. It is
        // read here, before any control can run other code.
        Self::new(unsafe { PlanRef::from_raw(plan()) }, NUMBER_FORMAT.get())
    }

    fn length(self, value: f64) -> Box<[u16]> {
        let text = measurement_text(value, self.unit, self.fraction, self.places);
        choice_title(&CString::new(text.as_bytes()).unwrap_or_default())
    }

    fn label(self, kind: i32, number: f64, pitch_degrees: bool) -> Box<[u16]> {
        if matches!(kind, DISTANCE | POSITIVE) {
            return self.length(number);
        }
        let text = if matches!(kind, PAPER_LENGTH | PAPER_HEIGHT) {
            let inches = if kind == PAPER_HEIGHT {
                number * 0.718 / 72.
            } else {
                number
            };
            measurement_text(inches, self.paper_unit, 64, 1).into_owned()
        } else {
            let pitch = kind == ROOF_PITCH && pitch_degrees;
            let value = if pitch {
                pitch_angle(number)
            } else if kind == DEGREES {
                number * 180. / std::f64::consts::PI
            } else {
                number
            };
            if self.dms && (pitch || matches!(kind, DEGREES | ANGLE_VALUE)) {
                dms_text(value)
            } else {
                significant_text(value, 10)
            }
        };
        choice_title(&CString::new(text).unwrap_or_default())
    }
}

/// The angle in degrees of a roof that rises this much in twelve.
fn pitch_angle(rise: f64) -> f64 {
    atan(rise / 12.) * 180. / std::f64::consts::PI
}

fn style_draft(format: NumberFormat) -> json::Owned {
    let mut draft = json::Owned::empty_object();
    let mut edit = draft.edit();
    if format.units >= 0 {
        edit.set_text(c"units", unit_name(format.units));
    }
    if format.fraction != 0 {
        let text = CString::new(format.fraction.to_string()).unwrap_or_default();
        edit.set_text(c"fraction", &text);
    }
    edit.set_text(c"angle", if format.dms { c"dms" } else { c"decimal" });
    draft
}

fn read_style(draft: PlanRef<'_>) -> NumberFormat {
    let fraction = draft.text(c"fraction").to_str();
    NumberFormat {
        units: (FEET..=METERS)
            .find(|&unit| draft.is(c"units", unit_name(unit)))
            .unwrap_or(-1),
        fraction: fraction
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(0),
        dms: draft.is(c"angle", c"dms"),
    }
}

/// Whether a choice of units has fractions of an inch.
fn uses_fractions(units: &CStr, plan_units: i32) -> bool {
    match units.to_bytes() {
        b"" | b"auto" => plan_units < MM,
        b"in" | b"ft-in" => true,
        _ => false,
    }
}

extern "C" fn number_style_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(initial) = InspectorContext::<CString>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let pending = ui.edit(|changes| FieldValue::read(changes.view().field(c"units")));
    let Some(pending) = pending else {
        return;
    };
    let units = pending.map_or_else(|| CString::clone(&initial), |value| value.text);
    ui.enable(c"fraction", uses_fractions(&units, drawing_units()));
}

fn number_style(owner: Window) {
    let mut draft = style_draft(NUMBER_FORMAT.get());
    let initial = draft.view().text(c"units").to_owned();
    let Some(context) = InspectorContext::register(Rc::new(initial)) else {
        return;
    };
    let mut fields = InspectorFields::default();
    let page = wide_str!("Format");
    fields
        .add(page, c"units", wide_str!("Distances"), CHOICE)
        .options(c"auto=Use plan units|ft-in=Feet and inches|in=Inches|mm=Millimeters|cm=Centimeters|m=Meters");
    fields
        .add(page, c"fraction", wide_str!("Inch precision"), CHOICE)
        .options(c"0=Use plan precision|2=1/2|4=1/4|8=1/8|16=1/16|32=1/32|64=1/64");
    fields
        .add(page, c"angle", wide_str!("Angles"), CHOICE)
        .options(c"decimal=Decimal degrees|dms=Degrees, minutes, seconds");
    fields
        .add(page, c"duration", wide_str!("Applies to"), READ_FIELD)
        .options(c"Dialogs during this session");
    let options = Inspector {
        owner: owner.raw(),
        context: context.token(),
        on_edit: Some(number_style_changed),
        ..Default::default()
    };
    let title = wide_str!("Dialog Number and Angle Style");
    // SAFETY: the draft is private, the fields own their text, and the
    // context stays registered until the dialog has returned.
    if unsafe { fields.edit_using(title, &mut draft, options) } {
        NUMBER_FORMAT.set(read_style(draft.view()));
    }
}

// Point sizes historically accept the CRT's numeric prefixes, including
// scientific notation. Use a checked suffix after the numeric conversion.
fn point_size(text: &CStr) -> Option<f64> {
    let (size, tail) = numeric_prefix(text)?;
    let start = tail.iter().position(|&b| !field_space(b))?;
    let suffix = &tail[start..];
    (suffix.get(..2)?.eq_ignore_ascii_case(b"pt")
        && suffix[2..]
            .iter()
            .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')))
    .then_some(size)
}

pub(crate) fn setting_number(
    text: &CStr,
    kind: i32,
    units: i32,
    min: f64,
    max: f64,
) -> Option<f64> {
    let mut x = if kind == PAPER_HEIGHT {
        point_size(text)
            .or_else(|| field_number(text, PAPER_LENGTH, units).map(|n| n * (72.0 / 0.718)))?
    } else {
        field_number(text, kind, units)?
    };
    if (kind == POSITIVE && x <= 0.0) || (kind == INTEGER && x.floor() != x) {
        return None;
    }
    if kind == PITCH_ANGLE {
        if !(0.0..90.0).contains(&x) {
            return None;
        }
        x = 12.0 * (x * std::f64::consts::PI / 180.0).tan();
        if (x - min).abs() < 1e-8 {
            x = min;
        }
        if (x - max).abs() < 1e-8 {
            x = max;
        }
    }
    if !x.is_finite() || x.abs() > 10000000.0 || (min < max && !(min..=max).contains(&x)) {
        return None;
    }
    Some(if kind == DEGREES {
        x * std::f64::consts::PI / 180.0
    } else {
        x
    })
}

pub(crate) fn setting_value(
    text: &CStr,
    kind: i32,
    units: i32,
    min: f64,
    max: f64,
) -> Option<json::Owned> {
    match kind {
        HEX_COLOR if !text.is_empty() && parse_color(text.to_bytes(), false).is_none() => None,
        LABEL | CHOICE | HEX_COLOR => Some(json::Owned::text(text)),
        CHECK_BOX => match text.to_bytes() {
            b"0" => Some(json::Owned::boolean(false)),
            b"1" => Some(json::Owned::boolean(true)),
            _ => None,
        },
        _ => setting_number(text, kind, units, min, max).map(json::Owned::number),
    }
}

/// # Safety
/// Supply a readable field descriptor and terminated input, and an output
/// slot for the detached tree. The caller owns any non-null result.
#[no_mangle]
pub unsafe extern "C" fn parse_setting(
    f: *mut Setting,
    s: *mut i8,
    units: i32,
    out: *mut *mut Json,
) -> bool {
    if out.is_null() {
        return false;
    }
    let result = if f.is_null() || s.is_null() {
        None
    } else {
        // SAFETY: the kind is always set. Only numeric descriptors need
        // their limits initialized, so nothing else is read. The text is
        // terminated, and stays unchanged while the value is made below.
        let (text, kind, min, max) = unsafe {
            let kind = (&raw const (*f).type_).read();
            let (min, max) = if matches!(kind, LABEL | CHOICE | CHECK_BOX | HEX_COLOR) {
                (0.0, 0.0)
            } else {
                ((&raw const (*f).min).read(), (&raw const (*f).max).read())
            };
            (CStr::from_ptr(s), kind, min, max)
        };
        setting_value(text, kind, units, min, max)
    };
    let ok = result.is_some();
    // SAFETY: the slot is writable. The caller owns the detached value.
    unsafe { out.write(result.map_or(null_mut(), json::Owned::into_raw)) };
    ok
}

#[cfg(test)]
mod setting_tests {
    use super::*;

    #[test]
    fn paper_points_and_limits_use_the_field_units() {
        let points = |s| setting_number(s, PAPER_HEIGHT, FEET, 1.0, 100.0);
        assert_eq!(points(c"10 PT "), Some(10.0));
        assert_eq!(points(c"1e1pt"), Some(10.0));
        assert_eq!(points(c"10 ptz"), None);
        assert_eq!(points(c"10 p"), None);
        assert_eq!(points(c"10pt2"), None);
        assert_eq!(points(c"-1pt"), None);
        assert_eq!(points(c"1/8 in"), Some(0.125 * (72.0 / 0.718)));
        assert_eq!(
            setting_number(c"45d", PITCH_ANGLE, MM, 0.0, 12.0),
            Some(12.0)
        );
        assert_eq!(setting_number(c"90", PITCH_ANGLE, MM, 0.0, 12.0), None);
    }

    #[test]
    fn validated_values_own_their_text_and_reject_partial_input() {
        let text = CString::new("Drywall").unwrap();
        let row = setting_value(&text, LABEL, FEET, 0.0, 0.0).unwrap();
        std::mem::drop(text);
        assert_eq!(row.view().as_text(), c"Drywall");
        for (s, t) in [
            (c"#abc", HEX_COLOR),
            (c"10", CHECK_BOX),
            (c"2.1", INTEGER),
            (c"0", POSITIVE),
        ] {
            assert!(setting_value(s, t, FEET, 0.0, 0.0).is_none());
        }
    }
}

const ROWS: i32 = 9;
const FIELD_ID: i32 = 300;
const LABEL_ID: i32 = 400;
const SWATCH_ID: i32 = 500;
const LIST_SASH: i32 = 40;
const PREVIEW_SASH: i32 = 41;
#[derive(Copy, Clone, Default)]
struct InspectorColumns {
    pub frame: DialogFrame,
    pub compact: bool,
    pub list_width: i32,
    pub preview_width: i32,
    pub left: i32,
    pub extra: i32,
    pub origin: i32,
    pub start: i32,
    pub dragging: i32,
}
// A callback borrows an Rc for its entire dispatch. Windows receives only
// the numeric ticket. Closing either the pane or the dialog invalidates
// further lookups without releasing memory in use by a nested callback.
thread_local! {
    static INSPECTORS: RefCell<Vec<(u64, Weak<InspectorState>)>> = const { RefCell::new(Vec::new()) };
}

/// The pixels prepared for one picture of a finish.
struct SampleMap(MaterialMap);

impl Drop for SampleMap {
    fn drop(&mut self) {
        // SAFETY: this value owns the pixels and nothing else refers to
        // them. The definition is only an address, which is not followed.
        unsafe { free_material_map(&mut self.0) };
    }
}

#[derive(Default)]
struct Samples {
    // A paint takes the map it needs out of its cell and puts it back.
    maps: [Cell<Option<SampleMap>>; 2],
    // A stand-alone pane can outlive the browser's selected material.
    material: Option<json::Owned>,
    image: Option<json::Owned>,
}

/// A value copied out of a draft, so that showing it needs no open view.
#[derive(Clone, Debug, PartialEq)]
struct FieldValue {
    kind: i32,
    number: f64,
    text: CString,
}

impl FieldValue {
    fn read(value: PlanRef<'_>) -> Option<Self> {
        (!value.is_null()).then(|| Self {
            kind: value.kind(),
            number: value.scalar_number(),
            text: value.as_text().to_owned(),
        })
    }

    fn number(&self) -> Option<f64> {
        matches!(self.kind, NUMBER | J_BOOL).then_some(self.number)
    }
}

/// One setting of an open inspector. The text is the inspector's own copy.
#[derive(Clone)]
struct FieldRow {
    page: Rc<[u16]>,
    path: Rc<CStr>,
    label: Rc<[u16]>,
    kind: i32,
    initial: f64,
    min: f64,
    max: f64,
    choices: LentChoices,
}

/// The parts of a caller's description that stay the same while its
/// inspector is open.
#[derive(Default)]
struct InspectorForm {
    /// A dialog of its own, not a preview attached to another dialog.
    modal: bool,
    title: Vec<u16>,
    help: Option<Vec<u16>>,
    initial_page: Option<Vec<u16>>,
    material: bool,
    diagram: Option<InspectDiagram>,
    on_edit: Option<InspectChange>,
    /// Only handed back to the two callbacks above.
    context: *mut c_void,
}

/// What a finish allows to be edited.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct FinishState {
    textured: bool,
    image: bool,
    offset_rows: bool,
    unused: crate::material_generator::Unused,
}

impl FinishState {
    fn read(work: PlanRef<'_>) -> Self {
        let texture = work.text(c"texture").to_bytes();
        let pattern = work.property(c"_edit.pattern");
        Self {
            textured: !texture.is_empty(),
            image: texture.starts_with(b"asset:") && !work.text(c"imageColor").is_empty(),
            offset_rows: pattern.is(c"type", c"grid-offset") || pattern.is(c"type", c"grid-step"),
            unused: crate::material_generator::Unused::read(work),
        }
    }

    fn enables(self, key: &CStr) -> bool {
        match key.to_bytes() {
            b"_edit.useImage" => self.image,
            b"_edit.pattern.rowOffset" => self.offset_rows,
            b"patternSync" | b"_edit.width" | b"_edit.height" | b"_edit.retain" | b"_edit.x"
            | b"_edit.y" | b"angle" | b"bump" | b"_edit.blend" | b"tint" => self.textured,
            _ => !self.unused.covers(key),
        }
    }
}

/// The addresses that a caller lends to its inspector.
///
/// An edit callback may change what they refer to, so every use reads them
/// again. Each method makes its own copies and ends its views before it
/// returns, without a window message or a callback in between.
mod lent {
    use super::*;

    /// The choices of one row in the caller's field table.
    #[derive(Clone, Copy, Default)]
    pub(super) struct LentChoices {
        options: *const i8,
        items: *mut Json,
    }

    impl FieldRow {
        /// # Safety
        /// The page, path and label are readable now. The options and the
        /// item list are null, or stay readable for as long as any copy of
        /// this row is in use. Others change them only between two uses.
        pub(super) unsafe fn lend(f: &Setting) -> Self {
            // SAFETY: the caller lends three terminated strings.
            let (page, path, label) = unsafe {
                (
                    wide_units(f.page),
                    if f.path.is_null() {
                        c""
                    } else {
                        CStr::from_ptr(f.path)
                    },
                    wide_units(f.label),
                )
            };
            Self {
                page: chooser_caption(page).into(),
                path: path.into(),
                label: chooser_caption(label).into(),
                kind: f.type_,
                initial: f.initial,
                min: f.min,
                max: f.max,
                choices: LentChoices {
                    options: f.options,
                    items: f.items,
                },
            }
        }
    }

    impl LentChoices {
        fn setting(self) -> Setting {
            Setting {
                options: self.options.cast_mut(),
                items: self.items,
                ..Setting::EMPTY
            }
        }

        pub(super) fn options(self) -> Option<CString> {
            if self.options.is_null() {
                return None;
            }
            // SAFETY: a lent option string is terminated and copied here.
            Some(unsafe { CStr::from_ptr(self.options) }.to_owned())
        }

        pub(super) fn has_items(self) -> bool {
            !self.items.is_null()
        }

        pub(super) fn relabel(&mut self, options: &'static CStr) {
            self.options = options.as_ptr();
        }

        /// The stable key of a choice, if it fits in a text field.
        pub(super) fn key(self, index: i32) -> Option<CString> {
            let f = self.setting();
            // SAFETY: the lent choices do not change before this returns.
            let choices = unsafe { Choices::for_setting(&f) };
            let choice = choices.at(index).filter(|c| c.key.len() < 4096)?;
            CString::new(choice.key).ok()
        }

        /// Where a short key is, not looking past the first longer one.
        pub(super) fn position(self, key: &CStr) -> Option<i32> {
            let f = self.setting();
            // SAFETY: the lent choices do not change before this returns.
            let choices = unsafe { Choices::for_setting(&f) };
            (0..)
                .map_while(|i| Some((i, choices.at(i).filter(|c| c.key.len() < 32)?)))
                .find(|(_, choice)| choice.key == key.to_bytes())
                .map(|(i, _)| i)
        }

        pub(super) fn dropdown(
            self,
            value: Option<&CStr>,
            initial: i32,
            batch: bool,
            mixed: bool,
        ) -> Dropdown {
            let f = self.setting();
            // The options of an item list name its default key instead.
            let fallback = self.options().filter(|_| self.has_items());
            // SAFETY: the lent choices do not change before this returns.
            let choices = unsafe { Choices::for_setting(&f) };
            Dropdown::snapshot(choices, value, fallback.as_deref(), initial, batch, mixed)
        }
    }

    /// The trees of the caller's description, and the description itself.
    #[derive(Clone, Copy, Default)]
    pub(super) struct LentTrees {
        target: *mut Json,
        defaults: *mut Json,
        mixed: *mut Json,
        image: *mut Json,
        dialog: *const Inspector,
    }

    impl LentTrees {
        /// # Safety
        /// `ui` is a copy of `dialog`. Until every copy of this value has
        /// been used for the last time, both stay allocated along with the
        /// trees they name, and the target can be edited. Others read or
        /// change them only between two uses of this value.
        pub(super) unsafe fn lend(ui: &Inspector, dialog: *const Inspector) -> Self {
            Self {
                target: ui.target,
                defaults: ui.defaults,
                mixed: ui.mixed,
                image: ui.image,
                dialog,
            }
        }

        /// Several items are being edited together.
        pub(super) fn batch(self) -> bool {
            !self.mixed.is_null()
        }

        /// The selected items have different values for this field.
        pub(super) fn varies(self, key: &CStr) -> bool {
            // SAFETY: the lent tree is null or readable until this returns.
            unsafe { PlanRef::from_raw(self.mixed) }.flag(key)
        }

        /// The value before any edits, or else its default.
        pub(super) fn value(self, key: &CStr) -> Option<FieldValue> {
            // SAFETY: each tree is null or readable until this returns.
            let (target, defaults) = unsafe {
                (
                    PlanRef::from_raw(self.target),
                    PlanRef::from_raw(self.defaults),
                )
            };
            FieldValue::read(target.property(key))
                .or_else(|| FieldValue::read(defaults.property(key)))
        }

        /// A copy of the target with these changes.
        pub(super) fn draft(self, changes: PlanRef<'_>) -> Option<json::Owned> {
            // SAFETY: the target is null or readable until this returns.
            edited_draft(unsafe { PlanRef::from_raw(self.target) }, changes)
        }

        pub(super) fn finish(self) -> FinishState {
            // SAFETY: the target is null or readable until this returns.
            FinishState::read(unsafe { PlanRef::from_raw(self.target) })
        }

        /// The settings of the texture that the finish uses now.
        pub(super) fn texture_rows(self) -> Vec<FieldRow> {
            // SAFETY: the target is null or readable until this returns.
            let rows = texture_settings(unsafe { PlanRef::from_raw(self.target) });
            // SAFETY: texture settings name only static text and options.
            rows.iter().map(|f| unsafe { FieldRow::lend(f) }).collect()
        }

        pub(super) fn edit_finish(self, key: &CStr, value: json::Owned) {
            if !editor_available() {
                return;
            }
            // SAFETY: the caller of the inspector lends its private working
            // copy of a finish, and no view of it is open now. This thread
            // owns the editor's sources, and no callback runs.
            unsafe { update_material_input(PlanEdit::from_raw(self.target), key, Some(value)) };
        }

        /// Store the accepted changes in the target.
        pub(super) fn apply(self, changes: PlanRef<'_>) {
            // SAFETY: the target is lent for editing and no view of it is
            // open. The changes are in a tree of the inspector's own.
            let target = unsafe { PlanEdit::from_raw(self.target) };
            apply_changes(target, changes, self.batch());
        }

        /// What an edit callback wrote into the caller's description.
        pub(super) fn reported_error(self) -> Option<Vec<u16>> {
            if self.dialog.is_null() {
                return None;
            }
            // SAFETY: the description is readable. Only this field of it is
            // read. It is null or a terminated message, copied here.
            let message = unsafe {
                let error = (&raw const (*self.dialog).validation_error).read();
                (!error.is_null()).then(|| wide_units(error))
            };
            message.map(chooser_caption)
        }

        /// Draw the finish on a private surface of the editor thread.
        pub(super) fn paint_finish(
            self,
            samples: &Samples,
            view: &SpecPreview,
            surface: &MemorySurface,
            r: tagRECT,
        ) -> bool {
            if !editor_available() {
                return false;
            }
            let lines = view.technique == 5 || (view.technique < 4 && view.weights);
            let slot = &samples.maps[usize::from(lines)];
            let prepared = slot.take();
            let source = |own: &Option<json::Owned>, lent: *mut Json| {
                own.as_ref().map_or(lent, |tree| tree.as_ptr().cast_mut())
            };
            // SAFETY: the samples own their two trees, and the caller of the
            // inspector lends the others. A prepared map was made for the
            // same finish, because an edit replaces the samples. Nothing
            // here sends a message, so no tree changes while it is drawn.
            let (map, drawn) = unsafe {
                let finish = PlanRef::from_raw(source(&samples.material, self.target));
                let photo = finish.property(c"_edit.photo");
                let key = finish.text(c"texture").to_bytes();
                let image = if key.strip_prefix(b"asset:") == Some(photo.id().to_bytes()) {
                    photo
                } else {
                    PlanRef::from_raw(source(&samples.image, self.image))
                };
                let mut map = prepared.unwrap_or_else(|| {
                    let library = PlanRef::from_raw(scene_library().data);
                    SampleMap(surface_map(library, finish))
                });
                let drawn = paint_material_sample(view, surface.dc(), r, &mut map.0, image);
                (map, drawn)
            };
            slot.set(Some(map));
            drawn
        }
    }
}
use lent::{LentChoices, LentTrees};

struct InspectorState {
    ticket: u64,
    host: Cell<Option<Window>>,
    closed: Cell<bool>,
    dispatching: Cell<bool>,
    form: InspectorForm,
    lent: Cell<LentTrees>,
    validation_text: Cell<Option<&'static [u16]>>,
    fields: RefCell<Vec<FieldRow>>,
    fixed_paths: Vec<Rc<CStr>>,
    readouts: RefCell<std::collections::HashMap<CString, CString>>,
    changes: RefCell<json::Owned>,
    schema: Option<json::Owned>,
    page: Cell<i32>,
    captions: RefCell<Vec<(i32, Vec<u16>)>>,
    active_page: RefCell<Vec<u16>>,
    shown: RefCell<Vec<FieldRow>>,
    original: [Cell<i32>; ROWS as usize],
    fills: [FieldUpdates; ROWS as usize],
    updating: Cell<bool>,
    quiet: Cell<bool>,
    pitch_degrees: Cell<bool>,
    preview: RefCell<ModelPreview>,
    painting: Cell<bool>,
    samples: RefCell<Rc<Samples>>,
    pane: Cell<Option<Window>>,
    last: Cell<V>,
    columns: Cell<InspectorColumns>,
}

impl InspectorState {
    fn register(
        form: InspectorForm,
        lent: LentTrees,
        fields: Vec<FieldRow>,
        schema: Option<json::Owned>,
    ) -> Option<Rc<Self>> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let ticket = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .ok()?;
        let s = Rc::new(Self {
            ticket,
            form,
            lent: Cell::new(lent),
            validation_text: Cell::new(None),
            schema,
            host: Cell::default(),
            closed: Cell::new(false),
            dispatching: Cell::new(false),
            fixed_paths: fields.iter().map(|f| f.path.clone()).collect(),
            readouts: RefCell::default(),
            fields: RefCell::new(fields),
            changes: RefCell::new(json::Owned::empty_object()),
            page: Cell::new(-1),
            captions: RefCell::default(),
            active_page: RefCell::default(),
            shown: RefCell::default(),
            original: Default::default(),
            fills: Default::default(),
            updating: Cell::new(false),
            quiet: Cell::new(false),
            pitch_degrees: Cell::new(false),
            preview: RefCell::default(),
            painting: Cell::new(false),
            samples: RefCell::default(),
            pane: Cell::default(),
            last: Cell::default(),
            columns: Cell::default(),
        });
        INSPECTORS.with_borrow_mut(|entries| entries.push((ticket, Rc::downgrade(&s))));
        Some(s)
    }

    fn bind(&self, h: Window) -> bool {
        if self.host.get().is_some() || self.closed.get() {
            return false;
        }
        self.host.set(Some(h));
        true
    }

    fn close(&self) {
        if !self.closed.replace(true) {
            self.host.set(None);
            self.pane.set(None);
            let _ = INSPECTORS.try_with(|sessions| {
                sessions.borrow_mut().retain(|(id, _)| *id != self.ticket);
            });
        }
    }

    fn for_host(h: *mut c_void) -> Option<Rc<Self>> {
        let host = Window::new(h)?;
        // Compare weak handles after releasing the registry borrow. Even
        // the last owner of an unrelated dialog may unregister on drop.
        let entries = INSPECTORS.with_borrow(Clone::clone);
        entries
            .iter()
            .rev()
            .filter_map(|(_, s)| s.upgrade())
            .find(|s| s.form.modal && s.host() == Some(host))
    }

    fn for_child(ticket: u64, host: Option<Window>) -> Option<Rc<Self>> {
        let host = host?;
        let s = INSPECTORS
            .with_borrow(|entries| entries.iter().find(|(id, _)| *id == ticket)?.1.upgrade())?;
        (s.host() == Some(host)).then_some(s)
    }

    /// Dialog commands may pump messages, including while validating a
    /// field. Allow dependent controls to refresh, but never collect a
    /// partially updated page or edit a model while its preview is drawing.
    fn enter(&self) -> Option<TemporaryCell<'_, bool>> {
        if self.closed.get()
            || self.dispatching.get()
            || self.painting.get()
            || self.preview.try_borrow().is_err()
        {
            return None;
        }
        Some(TemporaryCell::new(&self.dispatching, true))
    }

    /// The dialog, until it starts to close.
    fn host(&self) -> Option<Window> {
        self.host.get().filter(|_| !self.closed.get())
    }

    fn control(&self, id: i32) -> Option<Window> {
        self.host()?.child(id)
    }

    /// The input control of a row on this page.
    fn input(&self, slot: i32) -> Option<Window> {
        self.control(FIELD_ID + slot)
    }

    /// The state of a check box, or zero if there is none.
    fn check(&self, id: i32) -> i64 {
        self.control(id).map_or(0, |input| input.ask(Ask::Check))
    }

    /// Show a message next to the buttons of the dialog.
    fn status(&self, text: &[u16]) {
        if let Some(label) = self.control(13) {
            label.set_text(text);
        }
    }

    /// Paint the preview again, if this pane is still the one in use.
    fn redraw_pane(&self) {
        if let Some(pane) = self.pane.get() {
            pane.redraw(false);
        }
    }

    fn shows(&self, pane: Window) -> bool {
        !self.closed.get() && self.pane.get() == Some(pane)
    }

    fn preview_view(&self) -> SpecPreview {
        self.preview.borrow().view
    }

    /// The number of rows on the current page.
    fn rows(&self) -> i32 {
        self.shown.borrow().len() as i32
    }

    fn visible(&self, slot: i32) -> Option<FieldRow> {
        let row = {
            let shown = self.shown.borrow();
            shown.get(usize::try_from(slot).ok()?)?.clone()
        };
        let index = usize::try_from(self.page.get().checked_add(slot)?).ok()?;
        // Numeric defaults can change during an edit. Fixed rows are
        // stable by index. Dynamic rows belong to this page's snapshot.
        if index < self.fixed_paths.len() {
            self.fields.borrow().get(index).cloned()
        } else {
            Some(row)
        }
    }

    /// Which row of this page a control belongs to, given the first id of
    /// its kind.
    fn slot_of(&self, id: i32, first: i32) -> Option<i32> {
        id.checked_sub(first)
            .filter(|slot| (0..self.rows()).contains(slot))
    }

    fn slot_named(&self, path: &CStr) -> Option<i32> {
        (0..self.rows()).find(|&slot| self.visible(slot).is_some_and(|f| *f.path == *path))
    }

    fn fixed_index(&self, path: &CStr) -> Option<usize> {
        self.fixed_paths.iter().position(|p| **p == *path)
    }

    /// Show the latest value of one field. Partly typed values in the other
    /// controls are retained.
    fn refresh(&self, path: &CStr) {
        let Some(slot) = self.slot_named(path) else {
            return;
        };
        let Some(f) = self.visible(slot) else {
            return;
        };
        let _updating = TemporaryCell::new(&self.updating, true);
        fill_control(self, slot, &f);
    }

    /// Enable a field along with its label and color button.
    fn enable(&self, path: &CStr, on: bool) {
        let Some(slot) = self.slot_named(path) else {
            return;
        };
        for first in [FIELD_ID, LABEL_ID, SWATCH_ID] {
            if let Some(control) = self.control(first + slot) {
                control.enable(on);
            }
        }
    }

    /// Let the caller's code follow an edit. No borrow of this inspector is
    /// held while it runs, and it may close the dialog.
    fn notify(&self) {
        let (Some(edit), Some(host)) = (self.form.on_edit, self.host()) else {
            return;
        };
        let _updating = TemporaryCell::new(&self.updating, true);
        let changes = self.changes.borrow_mut().as_mut_ptr();
        // SAFETY: the dialog is open, so its caller still lends the callback
        // and its context. This inspector keeps the changes allocated until
        // the callback returns, and no Rust view of them is open.
        unsafe { edit(host.raw(), changes, self.form.context) };
    }

    /// A room is being edited, whose heights depend on each other.
    fn edits_room(&self) -> bool {
        self.schema
            .as_ref()
            .is_some_and(|fields| fields.view().has(c"_rough"))
    }

    fn clear_samples(&self) {
        let old = self.samples.replace(Rc::default());
        std::mem::drop(old);
    }
}

/// End a session when its modal call returns, also by unwinding. An update
/// can outlive the dialog, but nothing that the caller lent may.
struct ModalSession(Rc<InspectorState>);

impl ModalSession {
    /// Forget every lent address. Only the private changes are left.
    fn retire(s: &InspectorState) {
        s.close();
        s.lent.take();
        let fields = s.fields.take();
        let shown = s.shown.take();
        std::mem::drop((fields, shown));
    }
}

impl Drop for ModalSession {
    fn drop(&mut self) {
        Self::retire(&self.0);
    }
}

/// A dependent field update is valid only in the dialog that sent it.
/// Handle reuse and another dialog using the same field name are harmless.
pub(crate) struct InspectorUpdate(Rc<InspectorState>);

impl InspectorUpdate {
    pub(crate) fn for_edit(h: *mut c_void, edits: *mut Json, context: *mut c_void) -> Option<Self> {
        let state = InspectorState::for_host(h)?;
        if state.form.context != context || state.changes.try_borrow().ok()?.as_ptr() != edits {
            return None;
        }
        Some(Self(state))
    }
    /// The inspector owns this tree until the last in-flight update
    /// finishes. No plan data or changes borrow crosses a window message.
    pub(crate) fn edit<R>(&self, apply: impl FnOnce(PlanEdit<'_>) -> R) -> Option<R> {
        if !self.active() {
            return None;
        }
        let mut changes = self.0.changes.try_borrow_mut().ok()?;
        Some(apply(changes.edit()))
    }
    pub(crate) fn draft(&self, initial: PlanRef<'_>) -> Option<json::Owned> {
        self.edit(|changes| edited_draft(initial, changes.view()))
            .flatten()
    }

    pub(crate) fn sync(&self, initial: PlanRef<'_>, next: PlanRef<'_>, key: &CStr) {
        let updated = self.edit(|mut changes| {
            let Some(value) = changed_value(initial, changes.view(), next, key) else {
                return false;
            };
            changes.replace(key, value);
            true
        });
        if updated == Some(true) {
            self.refresh(key)
        }
    }

    /// Keep Rust validation on the registered instance. The callback
    /// needs no address into the caller's modal descriptor.
    pub(crate) fn validation(&self, message: Option<&'static [u16]>) {
        if self.active() {
            self.0.validation_text.set(message)
        }
    }

    pub(crate) fn on_page(&self, title: &[u16]) -> bool {
        self.active() && wide_content(&self.0.active_page.borrow()) == wide_content(title)
    }

    pub(crate) fn allow_accept(&self, enabled: bool) {
        if let Some(accept) = self.0.control(1) {
            accept.enable(enabled);
        }
    }

    pub(crate) fn hint(&self, text: &[u16]) {
        self.0.status(text);
    }

    /// Enable just the input widget. Labels on this page stay readable
    /// even when a different preset disables its dimension controls.
    pub(crate) fn enable_input(&self, key: &CStr, on: bool) {
        if !self.active() {
            return;
        }
        let s = &self.0;
        let slot = s
            .fixed_index(key)
            .and_then(|index| i32::try_from(index).ok())
            .and_then(|index| index.checked_sub(s.page.get()))
            .filter(|&slot| s.visible(slot).is_some());
        if let Some(input) = slot.and_then(|slot| s.input(slot)) {
            input.enable(on);
        }
    }

    /// Choice labels can follow another field. Keep the values in static
    /// storage so a nested refresh cannot invalidate an older descriptor.
    pub(crate) fn choice_labels(&self, key: &CStr, labels: &'static CStr) {
        if !self.active() {
            return;
        }
        let Some(index) = self.0.fixed_index(key) else {
            return;
        };
        {
            let Ok(mut fields) = self.0.fields.try_borrow_mut() else {
                return;
            };
            let Some(field) = fields.get_mut(index) else {
                return;
            };
            if field.kind != CHOICE || field.choices.has_items() {
                return;
            }
            field.choices.relabel(labels);
        }
        self.refresh(key);
    }

    /// Update the registered copy. A pointer into the caller's field
    /// table would not address the active row after changing pages.
    pub(crate) fn minimum(&self, key: &CStr, minimum: f64) {
        if !self.active() {
            return;
        }
        let Some(index) = self.0.fixed_index(key) else {
            return;
        };
        let Ok(mut fields) = self.0.fields.try_borrow_mut() else {
            return;
        };
        if let Some(field) = fields.get_mut(index) {
            field.min = minimum;
        }
    }

    pub(crate) fn readout(&self, key: &CStr, text: &CStr) {
        if self.active() && self.0.fixed_index(key).is_some() {
            self.0
                .readouts
                .borrow_mut()
                .insert(key.to_owned(), text.to_owned());
            self.refresh(key);
        }
    }
    pub(crate) fn active(&self) -> bool {
        self.0.host().is_some()
    }
    pub(crate) fn refresh(&self, key: &CStr) {
        if self.active() {
            self.0.refresh(key);
        }
    }
    pub(crate) fn enable(&self, key: &CStr, on: bool) {
        if self.active() {
            self.0.enable(key, on);
        }
    }
}

pub(crate) fn inspector_initial(h: *mut c_void, path: &CStr) -> Option<f64> {
    let s = InspectorState::for_host(h)?;
    let index = s.fixed_index(path)?;
    let fields = s.fields.borrow();
    fields.get(index).map(|f| f.initial)
}

/// Update the live dialog by name without retaining an address into the
/// caller's field array. The next refresh and later page visits see the
/// same default and limits, even after a nested dialog has closed.
pub(crate) fn inspector_number_default(
    h: *mut c_void,
    path: &CStr,
    initial: f64,
    maximum: Option<f64>,
) {
    let Some(s) = InspectorState::for_host(h) else {
        return;
    };
    let Some(index) = s.fixed_index(path) else {
        return;
    };
    let mut fields = s.fields.borrow_mut();
    if let Some(field) = fields.get_mut(index) {
        field.initial = initial;
        if let Some(max) = maximum {
            field.max = max;
        }
    }
}

impl Drop for InspectorState {
    fn drop(&mut self) {
        self.close();
    }
}

/// Whether a kind of field has something to type or choose.
fn takes_focus(kind: i32) -> bool {
    !matches!(kind, CHECK_BOX | ACTION_FIELD | READ_FIELD)
}

/// Start on the first input of the page, or on the page list.
fn focus_field(s: &InspectorState) {
    let Some(dialog) = s.host() else {
        return;
    };
    for slot in 0..s.rows() {
        let Some(f) = s.visible(slot) else {
            return;
        };
        let input = s.input(slot).filter(|input| input.is_enabled());
        let Some(input) = input.filter(|_| takes_focus(f.kind)) else {
            continue;
        };
        dialog.focus_child(input);
        if f.kind != CHOICE {
            input.ask(Ask::SelectText);
        }
        return;
    }
    if let Some(list) = dialog.child(11) {
        dialog.focus_child(list);
    }
}

/// What Ctrl+Tab or Ctrl+F6 does to the control with the focus.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PageKey {
    /// The dialog asks which keys the control wants for itself.
    Claim,
    Turn,
}

impl PageKey {
    fn decode(msg: u32, key: u64) -> Option<Self> {
        match (msg, key) {
            (135, 9 | 117) => Some(Self::Claim),
            (256, 9 | 117) => Some(Self::Turn),
            _ => None,
        }
    }
}

/// The row after this one or before it, going around at either end.
fn next_row(row: i32, count: i32, back: bool) -> Option<i32> {
    if count <= 1 || !(0..count).contains(&row) {
        return None;
    }
    Some(match (back, row) {
        (true, 0) => count - 1,
        (true, _) => row - 1,
        (false, _) => (row + 1) % count,
    })
}

fn turn_page(s: &InspectorState) {
    let Some(dialog) = s.host() else {
        return;
    };
    let Some(list) = dialog.child(11) else {
        return;
    };
    let count = list.ask(Ask::RowCount) as i32;
    let row = list.ask(Ask::ListIndex) as i32;
    let Some(next) = next_row(row, count, keydown(16)) else {
        return;
    };
    let first = list.ask(Ask::RowTag(next)) as i32;
    list.ask(Ask::SelectRow(next));
    dialog.command(Command { id: 11, event: 1 }, list);
    // The current page stays open if one of its fields has an error.
    if !s.closed.get() && s.page.get() == first {
        focus_field(s);
    }
}

/// # Safety
/// Windows calls this for a control it was added to, with the arguments of
/// the message it is dispatching.
unsafe extern "C" fn page_keys(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _subclass: u64,
    ticket: u64,
) -> i64 {
    let dispatch = ();
    // SAFETY: the arguments are those of the message being dispatched.
    let message = unsafe { Message::borrow(&dispatch, child, msg, wp, lp) };
    if message.event() == Event::Destroyed {
        message.unhook(Hook::PageKeys(ticket));
    }
    match PageKey::decode(msg, wp).filter(|_| keydown(17) && !keydown(18)) {
        Some(PageKey::Claim) => message.forward() | 4,
        Some(PageKey::Turn) => {
            let dialog = message.window().and_then(Window::parent);
            let Some(s) = InspectorState::for_child(ticket, dialog) else {
                return message.forward();
            };
            turn_page(&s);
            0
        }
        None => message.forward(),
    }
}

// Include the default and mixed selections appended after catalog materials.
pub(crate) const CHOICE_LIMIT: i32 = 16_384;

/// The two representations of a dropdown use the same stable key and
/// display text. The key is independent of the localized caption.
pub(crate) enum Choices<'a> {
    Items(PlanRef<'a>),
    Text(&'a CStr),
    Empty,
}

struct Choice<'a> {
    key: &'a [u8],
    title: std::borrow::Cow<'a, CStr>,
}

impl<'a> Choices<'a> {
    /// # Safety
    /// Each non-null list or option string must be readable and remain
    /// unchanged throughout the borrow of this setting.
    pub(crate) unsafe fn for_setting(f: &'a Setting) -> Self {
        if !f.items.is_null() {
            // SAFETY: only borrow the item list for the requested read.
            Self::Items(unsafe { PlanRef::from_raw(f.items) })
        } else if !f.options.is_null() {
            // SAFETY: this setting has a terminated option list.
            Self::Text(unsafe { CStr::from_ptr(f.options) })
        } else {
            Self::Empty
        }
    }

    fn at(&self, index: i32) -> Option<Choice<'_>> {
        match *self {
            Self::Empty => None,
            Self::Items(items) => {
                let item = items.at(index);
                if item.is_null() {
                    return None;
                }
                let key = if item.kind() == STRING {
                    item.as_text()
                } else {
                    item.id()
                };
                let title = [item.text(c"label"), item.text(c"name"), key]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or(key);
                Some(Choice {
                    key: key.to_bytes(),
                    title: title.into(),
                })
            }
            Self::Text(text) => {
                let option = text
                    .to_bytes()
                    .split(|&b| b == b'|')
                    .nth(usize::try_from(index).ok()?)?;
                if option.len() >= 512 {
                    return None;
                }
                let (key, label) = match option.iter().position(|&b| b == b'=') {
                    None => (option, option),
                    Some(i) => (&option[..i], &option[i + 1..]),
                };
                Some(Choice {
                    key,
                    title: CString::new(label).ok()?.into(),
                })
            }
        }
    }

    pub(crate) fn write(&self, index: i32, value: &mut [i8], title: &mut [u16]) -> bool {
        let Some(choice) = self.at(index) else {
            return false;
        };
        if choice.key.len() >= value.len() || title.is_empty() {
            return false;
        }
        for (dest, &byte) in value.iter_mut().zip(choice.key) {
            *dest = byte as i8;
        }
        value[choice.key.len()] = 0;
        let n = title.len().min(256);
        write_wide(&mut title[..n], &choice.title);
        true
    }
}

/// # Safety
/// Pass a valid setting, a distinct writable value buffer of capacity
/// bytes, and 256 writable UTF-16 units. Neither output needs initialization.
#[no_mangle]
pub unsafe extern "C" fn field_choice(
    f: *mut Setting,
    index: i32,
    value: *mut i8,
    capacity: usize,
    title: *mut u16,
) -> bool {
    if f.is_null() || value.is_null() || title.is_null() || capacity == 0 || index < 0 {
        return false;
    }
    // SAFETY: only the two choice sources of the descriptor are read.
    let source = unsafe {
        Setting {
            options: (&raw const (*f).options).read(),
            items: (&raw const (*f).items).read(),
            ..Setting::EMPTY
        }
    };
    // SAFETY: the choices stay unchanged until this call returns.
    let choices = unsafe { Choices::for_setting(&source) };
    let Some(choice) = choices.at(index) else {
        return false;
    };
    if choice.key.len() >= capacity {
        return false;
    }
    let mut caption = [0u16; 256];
    write_wide(&mut caption, &choice.title);
    // SAFETY: both copies include space for their terminator. Write only
    // the prefix through the first NUL as the original interface did.
    unsafe {
        std::ptr::copy_nonoverlapping(choice.key.as_ptr().cast(), value, choice.key.len());
        value.add(choice.key.len()).write(0);
        let n = caption.iter().position(|&c| c == 0).unwrap_or(255) + 1;
        std::ptr::copy_nonoverlapping(caption.as_ptr(), title, n);
    }
    true
}

#[cfg(test)]
mod choice_tests {
    use super::*;
    #[test]
    fn stable_keys_and_captions_have_independent_limits() {
        let choices = Choices::Text(c"a=First|longer=key=value|4|");
        let mut key = [-1; 7];
        let mut title = [0u16; 256];
        assert!(!choices.write(-1, &mut key, &mut title));
        assert!(!choices.write(1, &mut key[..6], &mut title));
        assert_eq!(key, [-1; 7]);
        assert!(choices.write(1, &mut key, &mut title));
        assert_eq!(fixed_cstr(&key), c"longer");
        assert!(title.starts_with(wide_str!("key=value")));
        assert!(choices.write(2, &mut key, &mut title));
        assert_eq!(fixed_cstr(&key), c"4");
        assert!(choices.write(3, &mut key, &mut title));
        assert_eq!(fixed_cstr(&key), c"");
        assert!(!choices.write(4, &mut key, &mut title));
        assert!(!choices.write(i32::MAX, &mut key, &mut title));
        let long = CString::new(vec![b'a'; 512]).unwrap();
        assert!(Choices::Text(&long).at(0).is_none());
    }

    #[test]
    fn item_labels_fall_back_to_name_then_key() {
        let input = json::Owned::from_bytes(br#"["simple",{"id":"a","name":"Red","label":"Crimson"},{"id":"b","name":"Blue"},{"id":"c"}]"#).unwrap();
        let choices = Choices::Items(input.view());
        for (i, (key, title)) in [
            (c"simple", c"simple"),
            (c"a", c"Crimson"),
            (c"b", c"Blue"),
            (c"c", c"c"),
        ]
        .into_iter()
        .enumerate()
        {
            let value = choices.at(i as i32).unwrap();
            assert_eq!(value.key, key.to_bytes());
            assert_eq!(value.title.as_ref(), title);
        }
        assert!(choices.at(-1).is_none());
        assert!(choices.at(4).is_none());
    }
}
/// Capture the choices before notifying the control. A reset or insertion
/// can reenter the dialog and replace both the current key and its list.
#[derive(Debug, PartialEq)]
struct Dropdown {
    rows: Vec<Box<[u16]>>,
    selected: Option<usize>,
    batch: bool,
    mixed: bool,
}

impl Dropdown {
    fn snapshot(
        choices: Choices<'_>,
        value: Option<&CStr>,
        fallback: Option<&CStr>,
        initial: i32,
        batch: bool,
        mixed: bool,
    ) -> Self {
        let mut rows = Vec::new();
        let mut selected = None;
        let mut title = [0; 256];
        for index in 0..CHOICE_LIMIT {
            let Some(choice) = choices.at(index) else {
                break;
            };
            if choice.key.len() >= 512 {
                break;
            }
            let matches = value
                .or(fallback)
                .map_or(index == initial, |key| key.to_bytes() == choice.key);
            if matches {
                selected = Some(rows.len());
            }
            write_wide(&mut title, &choice.title);
            rows.push(chooser_caption(&title).into_boxed_slice());
        }
        if !mixed && selected.is_none() {
            if let Some(unknown) = value.filter(|key| !key.is_empty()) {
                selected = Some(rows.len());
                rows.push(choice_title(unknown));
            }
        }
        Self {
            rows,
            selected,
            batch,
            mixed,
        }
    }
}

#[derive(Debug, PartialEq)]
enum FieldContent {
    Action(Box<[u16]>),
    Check(u64),
    List(Dropdown),
    Text { label: Box<[u16]>, read_only: bool },
}

impl FieldContent {
    /// Copy all displayed data before any messages are sent.
    fn capture(state: &InspectorState, f: &FieldRow) -> Option<Self> {
        let options = f.choices.options();
        if f.kind == ACTION_FIELD {
            let mut data = [0; 256];
            write_wide(&mut data, options.as_deref().unwrap_or(c"Apply"));
            return Some(Self::Action(chooser_caption(&data).into_boxed_slice()));
        }
        let key: &CStr = &f.path;
        let edit = {
            let changes = state.changes.try_borrow().ok()?;
            FieldValue::read(changes.view().field(key))
        };
        let lent = state.lent.get();
        let mixed = edit.is_none() && lent.varies(key);
        let value = edit.or_else(|| lent.value(key));
        let text = value.as_ref().map(|v| v.text.as_c_str());
        let number = value
            .as_ref()
            .and_then(FieldValue::number)
            .unwrap_or(f.initial);
        if f.kind == CHECK_BOX {
            return Some(Self::Check(if mixed { 2 } else { u64::from(number != 0.) }));
        }
        if f.kind == CHOICE {
            let initial = f.initial as i32;
            let list = f.choices.dropdown(text, initial, lent.batch(), mixed);
            return Some(Self::List(list));
        }
        let read_only = !mixed && f.kind == READ_FIELD;
        let label = if mixed {
            choice_title(c"No Change")
        } else if read_only {
            if let Some(text) = state.readouts.borrow().get(key) {
                choice_title(text)
            } else if options.is_none() && value.as_ref().is_some_and(|v| v.kind == NUMBER) {
                choice_title(&decimal_key(number))
            } else {
                choice_title(options.as_deref().or(text).unwrap_or(c""))
            }
        } else if matches!(f.kind, LABEL | HEX_COLOR) {
            choice_title(text.or(options.as_deref()).unwrap_or(c""))
        } else {
            DisplayFormat::current().label(f.kind, number, state.pitch_degrees.get())
        };
        Some(Self::Text { label, read_only })
    }
}

/// Only the outermost update sends messages to this slot. A request
/// from a subclass may arrive before the control has even processed the
/// original message. Finish that message, then restart with the latest data.
#[derive(Default)]
struct FieldUpdates {
    busy: Cell<bool>,
    pending: RefCell<Option<ControlFill>>,
}

#[derive(Debug, PartialEq)]
struct ControlFill {
    input: Window,
    page: i32,
    content: FieldContent,
}

impl ControlFill {
    /// Show the captured content, and return the control's original value.
    /// Recheck the slot after every dispatch. A newer update, another page
    /// or a closed dialog ends this one.
    fn display(&self, state: &InspectorState, slot: i32, queue: &FieldUpdates) -> Option<i32> {
        let input = self.input;
        let current = || {
            if state.closed.get() || state.page.get() != self.page {
                return false;
            }
            {
                let mut pending = queue.pending.borrow_mut();
                if pending.as_ref() == Some(self) {
                    *pending = None;
                }
                if pending.is_some() {
                    return false;
                }
            }
            state.input(slot) == Some(input)
        };
        let send = |question: Ask| current().then(|| input.ask(question));
        if !current() {
            return None;
        }
        let question = match &self.content {
            FieldContent::Action(title) => {
                input.set_text(title);
                return None;
            }
            FieldContent::Check(value) => {
                input.ask(Ask::SetCheck(*value));
                Ask::Check
            }
            FieldContent::List(list) => {
                input.ask(Ask::ClearChoices);
                let mut selected = -1;
                for (index, row) in list.rows.iter().enumerate() {
                    if !current() {
                        return None;
                    }
                    let position = input.put(Put::Choice, row);
                    if position < 0 {
                        break;
                    }
                    if Some(index) == list.selected {
                        selected = position;
                    }
                }
                if list.batch {
                    if !current() {
                        return None;
                    }
                    let unchanged = input.put(Put::Choice, wide_str!("No Change"));
                    if unchanged >= 0 {
                        send(Ask::TagChoice(unchanged, -2))?;
                        if list.mixed {
                            selected = unchanged;
                        }
                    }
                }
                send(Ask::Choose(selected))?;
                Ask::ChoiceIndex
            }
            FieldContent::Text { label, read_only } => {
                if *read_only {
                    input.ask(Ask::ReadOnly(true));
                    if !current() {
                        return None;
                    }
                }
                input.set_text(label);
                send(Ask::LimitText(1023))?;
                send(Ask::MarkText(false))?;
                Ask::TextChanged
            }
        };
        let original = send(question)? as i32;
        current().then_some(original)
    }
}

fn fill_control(state: &InspectorState, slot: i32, f: &FieldRow) {
    let Ok(i) = usize::try_from(slot) else {
        return;
    };
    let (Some(queue), Some(original)) = (state.fills.get(i), state.original.get(i)) else {
        return;
    };
    let Some(input) = state.input(slot) else {
        return;
    };
    if state.visible(slot).is_none() {
        return;
    }
    // Only owned control data is queued across a nested window procedure.
    let Some(content) = FieldContent::capture(state, f) else {
        return;
    };
    let mut update = ControlFill {
        input,
        page: state.page.get(),
        content,
    };
    if queue.busy.get() {
        queue.pending.replace(Some(update));
        return;
    }
    let _busy = TemporaryCell::new(&queue.busy, true);
    loop {
        if let Some(value) = update.display(state, slot, queue) {
            original.set(value);
        }
        let Some(next) = queue.pending.take() else {
            break;
        };
        if state.closed.get() || next == update {
            break;
        }
        update = next;
    }
}

/* For dependent values set by on_edit. Refresh only the field that was
computed, so partially typed values in the other controls are retained. */

/// # Safety
/// The path is null or terminated. Any window can be given. Only an open
/// inspector of this thread is changed.
#[no_mangle]
pub unsafe extern "C" fn refresh_inspector_field(h: *mut c_void, path: *mut i8) {
    if path.is_null() {
        return;
    }
    let Some(s) = InspectorState::for_host(h) else {
        return;
    };
    // SAFETY: copy the terminated path before any message can change it.
    let path = unsafe { CStr::from_ptr(path) }.to_owned();
    s.refresh(&path);
}

/// Build an independent preview, expanding dotted field names into
/// nested properties. No borrow of a control's input survives dispatch.
pub(crate) fn edited_draft(initial: PlanRef<'_>, changes: PlanRef<'_>) -> Option<json::Owned> {
    let mut draft = initial.duplicate()?;
    for item in changes.children() {
        if let Some(key) = item.key() {
            draft.edit().copy_property(key, item);
        }
    }
    Some(draft)
}

fn changed_value(
    initial: PlanRef<'_>,
    changes: PlanRef<'_>,
    next: PlanRef<'_>,
    key: &CStr,
) -> Option<json::Owned> {
    let pending = changes.field(key);
    let current = if pending.is_null() {
        initial.property(key)
    } else {
        pending
    };
    let value = next.property(key);
    if value.is_null() {
        return None;
    }
    if current.is_null()
        || value.kind() != current.kind()
        || (value.scalar_number() - current.scalar_number()).abs() > 1e-7
        || current.as_text() != value.as_text()
    {
        value.duplicate()
    } else {
        None
    }
}

/// # Safety
/// The initial values and optional field changes must be readable.
/// The caller owns the returned detached copy.
#[no_mangle]
pub unsafe extern "C" fn inspector_draft(initial: *mut Json, changes: *mut Json) -> *mut Json {
    // SAFETY: both trees are only read, until the copy is complete.
    unsafe { edited_draft(PlanRef::from_raw(initial), PlanRef::from_raw(changes)) }
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The inspector owns its live host and editable changes. All source
/// objects and the terminated field path are readable until copied.
#[no_mangle]
pub unsafe extern "C" fn sync_inspector_field(
    h: *mut c_void,
    initial: *mut Json,
    changes: *mut Json,
    next: *mut Json,
    key: *mut i8,
) {
    if key.is_null() || changes.is_null() {
        return;
    }
    // SAFETY: the path is copied first. The three trees are read together
    // and the result is detached, so no view is open when it is stored.
    let (key, value) = unsafe {
        let key = CStr::from_ptr(key).to_owned();
        let value = changed_value(
            PlanRef::from_raw(initial),
            PlanRef::from_raw(changes),
            PlanRef::from_raw(next),
            &key,
        );
        (key, value)
    };
    let Some(value) = value else {
        return;
    };
    // SAFETY: the changes are lent for editing. This edit has ended before
    // the field below is refreshed and reads them again.
    unsafe { PlanEdit::from_raw(changes) }.replace(&key, value);
    if let Some(s) = InspectorState::for_host(h) {
        s.refresh(&key);
    }
}

/// # Safety
/// The path is null or terminated. Any window can be given. Only an open
/// inspector of this thread is changed.
#[no_mangle]
pub unsafe extern "C" fn enable_inspector_field(h: *mut c_void, path: *mut i8, enabled: bool) {
    if path.is_null() {
        return;
    }
    let Some(s) = InspectorState::for_host(h) else {
        return;
    };
    // SAFETY: copy the terminated path before any message can change it.
    let path = unsafe { CStr::from_ptr(path) }.to_owned();
    s.enable(&path, enabled);
}

/// A rectangle given by its corner and size, in the units of a template.
fn unit_rect(x: i32, y: i32, width: i32, height: i32) -> tagRECT {
    tagRECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

fn moved(r: tagRECT, dx: i32, dy: i32) -> tagRECT {
    tagRECT {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
    }
}

/// Move some children of a dialog, skipping the ones it does not have.
fn place_children(dialog: Window, places: impl IntoIterator<Item = (i32, tagRECT)>) {
    for (id, r) in places {
        if let Some(child) = dialog.child(id) {
            child.place(r);
        }
    }
}

/// Where the controls of one row go.
struct FieldBounds {
    label: tagRECT,
    input: tagRECT,
    picker: tagRECT,
}

// The field rows are created again whenever the page changes. Always calculate
// their bounds from the current columns so an edit survives a window resize.
// The dialog supplies the conversion from template units to pixels.

const FIELD_HEIGHT: i32 = 12;

fn field_bounds(
    pixels: impl Fn(tagRECT) -> tagRECT,
    columns: &InspectorColumns,
    slot: i32,
    kind: i32,
) -> FieldBounds {
    let y = 28 + 21 * slot;
    let width = if kind == HEX_COLOR { 116 } else { 151 };
    let height = if kind == CHOICE { 160 } else { FIELD_HEIGHT };
    let InspectorColumns { left, extra, .. } = *columns;
    let mut label = pixels(unit_rect(154, y, 121, FIELD_HEIGHT));
    label.left += left;
    label.right += left + extra / 3;
    let mut input = pixels(unit_rect(278, y, width, height));
    input.left += left + extra / 3;
    input.right += left + extra;
    let picker = moved(pixels(unit_rect(397, y, 32, FIELD_HEIGHT)), left + extra, 0);
    FieldBounds {
        label,
        input,
        picker,
    }
}

/// Center a drop-down list vertically inside a row whose height differs
/// from the system-chosen closed height of the combo box.
fn align_choice(control: Window, row: tagRECT, input: tagRECT) {
    let actual = control.bounds();
    let actual_h = actual.bottom - actual.top;
    let row_h = row.bottom - row.top;
    let shift = (row_h - actual_h) / 2;
    if actual_h > 0 && shift != 0 {
        control.place(moved(input, 0, shift));
    }
}

fn field_caption(label: &[u16], kind: i32, pitch_degrees: bool) -> Vec<u16> {
    if kind != ROOF_PITCH {
        return chooser_caption(label);
    }
    let units: &[u16] = if pitch_degrees {
        wide_str!(" (degrees)")
    } else {
        wide_str!(" (rise in 12)")
    };
    joined_text(&[label, units], 128)
}

/// The kind of input control, its style, and whether it has a sunken edge.
fn input_style(kind: i32, batch: bool) -> (Class, u32, bool) {
    let (class, style) = match kind {
        ACTION_FIELD => (Class::Button, 0),
        // Selected items with different values need a third state.
        CHECK_BOX => (Class::Button, if batch { 6 } else { 3 }),
        CHOICE => (Class::Choice, 3 | 2097152),
        _ => (Class::Text, 128),
    };
    (class, style | 65536, class == Class::Text)
}

fn field_control(s: &InspectorState, slot: i32, f: &FieldRow) {
    let Some(dialog) = s.host() else {
        return;
    };
    let caption = field_caption(&f.label, f.kind, s.pitch_degrees.get());
    let columns = s.columns.get();
    let at = field_bounds(|r| dialog.pixels(r), &columns, slot, f.kind);
    let font = dialog.ask(Ask::Font);
    let title = dialog.create(&NewControl {
        class: Class::Label,
        caption: &caption,
        // SS_LEFTNOWORDWRAP | SS_CENTERIMAGE | SS_NOPREFIX | SS_ENDELLIPSIS
        style: 12 | 512 | 128 | 16384,
        sunken: false,
        at: at.label,
        id: LABEL_ID + slot,
    });
    let (class, style, sunken) = input_style(f.kind, s.lent.get().batch());
    let input = dialog.create(&NewControl {
        class,
        caption: wide_str!(""),
        style,
        sunken,
        at: at.input,
        id: FIELD_ID + slot,
    });
    if let Some(title) = title {
        title.ask(Ask::SetFont(font));
    }
    let finish = |control: Window| {
        control.ask(Ask::SetFont(font));
        control.theme();
        control.hook(Hook::PageKeys(s.ticket));
    };
    if let Some(input) = input {
        finish(input);
        if f.kind == CHOICE {
            align_choice(input, at.label, at.input);
        }
    }
    if f.kind == HEX_COLOR {
        let picker = dialog.create(&NewControl {
            class: Class::Button,
            caption: wide_str!("Pick..."),
            style: 65536,
            sunken: false,
            at: at.picker,
            id: SWATCH_ID + slot,
        });
        if let Some(picker) = picker {
            finish(picker);
        }
    }
    fill_control(s, slot, f);
}

/// Enable what the edited finish supports, and show its computed values.
fn refresh_finish(s: &InspectorState) {
    let _updating = TemporaryCell::new(&s.updating, true);
    for slot in 0..s.rows() {
        let Some(f) = s.visible(slot) else {
            return;
        };
        let enabled = s.lent.get().finish().enables(&f.path);
        for id in [FIELD_ID + slot, SWATCH_ID + slot] {
            if let Some(control) = s.control(id) {
                control.enable(enabled);
            }
        }
        let typing = s.input(slot).is_some_and(Window::has_focus);
        if !typing || f.kind == CHECK_BOX {
            fill_control(s, slot, &f);
        }
    }
}

// Different controls describe the same ceiling or floor datum. Keep the
// latest edit so a later adjustment on another page cannot be overwritten.

fn record_room_change(mut changes: PlanEdit<'_>, path: &CStr) {
    const GROUPS: &[&[&CStr]] = &[
        &[
            c"ceiling.height",
            c"_rough",
            c"_finished",
            c"_ceilingElevation",
            c"followHeight",
        ],
        &[c"structure.floorOffset", c"_floorElevation"],
        &[c"_flat", c"ceiling.type"],
        &[c"structure.floorFinish", c"_resetFinish"],
        &[c"ceiling.finish", c"_resetCeilingFinish"],
    ];
    if let Some(group) = GROUPS.iter().find(|group| group.contains(&path)) {
        for &key in *group {
            if key != path {
                changes.unset(key);
            }
        }
    }
}

/// Replace the rows after the fixed ones with those of the current texture.
fn update_texture_fields(s: &InspectorState) {
    let dynamic = s.lent.get().texture_rows();
    let mut fields = s.fields.borrow_mut();
    fields.truncate(s.fixed_paths.len());
    fields.extend(dynamic);
}

/// Mixed-value edits accept the same two case-insensitive shortcuts as
/// the Windows form. Its space class also includes U+180E.
pub(crate) fn keep_mixed_value(text: &[u16]) -> bool {
    let space =
        |unit: u16| unit == 0x180e || char::from_u32(unit.into()).is_some_and(char::is_whitespace);
    let mut text = wide_content(text);
    while let Some((&first, rest)) = text.split_first() {
        if !space(first) {
            break;
        }
        text = rest;
    }
    while let Some((&last, rest)) = text.split_last() {
        if !space(last) {
            break;
        }
        text = rest;
    }
    let expected: &[u8] = if text.len() == 1 { b"n" } else { b"no change" };
    text.len() == expected.len()
        && text.iter().zip(expected).all(|(&unit, &letter)| {
            u8::try_from(unit).is_ok_and(|ch| ch.to_ascii_lowercase() == letter)
        })
}

/// # Safety
/// The value is null or readable through a terminating UTF-16 zero.
#[no_mangle]
pub unsafe extern "C" fn no_change_text(value: *mut u16) -> bool {
    // SAFETY: the text is null or terminated, and is only read here.
    keep_mixed_value(unsafe { wide_units(value) })
}

#[test]
fn mixed_value_shortcuts_check_both_ends_of_a_bounded_field() {
    for text in [
        "N",
        "n",
        "\u{180e}No Change\u{a0}",
        "\t no chANGE  ",
        "n\0extra",
    ] {
        assert!(keep_mixed_value(&text.encode_utf16().collect::<Vec<_>>()));
    }
    for text in ["", "  ", "name", "no changes", "no  change", "non", "ñ"] {
        assert!(!keep_mixed_value(&text.encode_utf16().collect::<Vec<_>>()));
    }
    assert!(!keep_mixed_value(&[0xd800, 110]));
}
/// What a control holds, compared with what it was given.
#[derive(Debug, PartialEq)]
enum Entered {
    Unchanged,
    /// Leave the different values of the selected items alone.
    Mixed,
    Text(CString),
    /// Not valid Unicode text.
    Unreadable,
}

/// Read a check box or a list, and remember its new state.
fn read_choice(s: &InspectorState, slot: i32, f: &FieldRow, input: Window) -> Entered {
    let Some(original) = usize::try_from(slot).ok().and_then(|i| s.original.get(i)) else {
        return Entered::Unchanged;
    };
    let check = f.kind == CHECK_BOX;
    let question = if check { Ask::Check } else { Ask::ChoiceIndex };
    let value = input.ask(question) as i32;
    if value == original.get() {
        return Entered::Unchanged;
    }
    let mixed = s.lent.get().batch()
        && if check {
            value == 2
        } else {
            input.ask(Ask::ChoiceTag(value)) == -2
        };
    let entered = if mixed {
        Entered::Mixed
    } else if check {
        Entered::Text(if value != 0 { c"1" } else { c"0" }.to_owned())
    } else {
        match f.choices.key(value) {
            Some(key) => Entered::Text(key),
            None => return Entered::Unchanged,
        }
    };
    original.set(value);
    entered
}

fn read_text(s: &InspectorState, f: &FieldRow, input: Window) -> Entered {
    if input.ask(Ask::TextChanged) == 0 {
        return Entered::Unchanged;
    }
    let data = input.text::<1024>();
    let lent = s.lent.get();
    if lent.batch() && (f.kind != LABEL || lent.varies(&f.path)) && keep_mixed_value(&data) {
        return Entered::Mixed;
    }
    windows_input(&data).map_or(Entered::Unreadable, Entered::Text)
}

/// What to say about a value that the field does not accept.
fn setting_error(kind: i32, min: f64, max: f64) -> Vec<u16> {
    let text = match kind {
        HEX_COLOR => "Enter a color such as #347ABC.".to_owned(),
        PAPER_HEIGHT => "Enter a character height such as 1/8 in, 3 mm or 10 pt.".to_owned(),
        PAPER_LENGTH => {
            "Enter a paper measurement such as 1/8 in or 3 mm within the allowed range.".to_owned()
        }
        PITCH_ANGLE => format!(
            "Enter a pitch from {} to {} degrees.",
            significant_text(pitch_angle(min), 5),
            significant_text(pitch_angle(max), 5)
        ),
        _ if min < max && !matches!(kind, DISTANCE | POSITIVE) => format!(
            "Enter {} from {} to {}.",
            if kind == INTEGER {
                "a whole number"
            } else {
                "a number"
            },
            significant_text(min, 6),
            significant_text(max, 6)
        ),
        _ => "Check the measurement or number and its allowed range.".to_owned(),
    };
    text.encode_utf16().chain([0]).collect()
}

/// Store one accepted value, along with everything that depends on it.
fn store_field(s: &InspectorState, f: &FieldRow, input: Window, value: json::Owned) {
    if s.edits_room() {
        record_room_change(s.changes.borrow_mut().edit(), &f.path);
        if matches!(f.kind, DISTANCE | POSITIVE) {
            input.ask(Ask::MarkText(false));
        }
    }
    if !s.form.material {
        s.changes.borrow_mut().edit().replace(&f.path, value);
        return;
    }
    // The private material and owned field value are edited before any
    // page-list messages can run callbacks.
    s.lent.get().edit_finish(&f.path, value);
    if *f.path == *c"texture" {
        update_texture_fields(s);
        page_list(s);
    }
    s.clear_samples();
    if !matches!(f.kind, CHOICE | CHECK_BOX) {
        input.ask(Ask::MarkText(false));
    }
}

/// Read every edited control of this page. False leaves the page open,
/// because of an error or because the dialog has closed.
fn collect_fields(s: &InspectorState) -> bool {
    for slot in 0..s.rows() {
        let Some(f) = s.visible(slot) else {
            return false;
        };
        if matches!(f.kind, READ_FIELD | ACTION_FIELD) {
            continue;
        }
        let Some(input) = s.input(slot) else {
            if s.closed.get() {
                return false;
            }
            continue;
        };
        let entered = if matches!(f.kind, CHOICE | CHECK_BOX) {
            read_choice(s, slot, &f, input)
        } else {
            read_text(s, &f, input)
        };
        let text = match entered {
            Entered::Unchanged => continue,
            Entered::Mixed => {
                s.changes.borrow_mut().edit().unset(&f.path);
                continue;
            }
            Entered::Text(text) => text,
            Entered::Unreadable => return false,
        };
        let kind = if f.kind == ROOF_PITCH && s.pitch_degrees.get() {
            PITCH_ANGLE
        } else {
            f.kind
        };
        let units = if matches!(kind, PAPER_LENGTH | PAPER_HEIGHT) {
            drawing_units()
        } else {
            field_units()
        };
        let Some(value) = setting_value(&text, kind, units, f.min, f.max) else {
            if !s.quiet.get() {
                s.status(&setting_error(kind, f.min, f.max));
                input.focus();
                input.ask(Ask::SelectText);
            }
            return false;
        };
        store_field(s, &f, input, value);
    }
    s.status(wide_str!(""));
    check_edits(s)
}

/// Let the caller follow the edits and report a problem with them.
fn check_edits(s: &InspectorState) -> bool {
    if s.form.on_edit.is_some() && !s.updating.get() && !s.closed.get() {
        s.notify();
        // Legacy callers can also validate through their native descriptor.
        let error = s
            .validation_text
            .get()
            .map(chooser_caption)
            .or_else(|| s.lent.get().reported_error());
        if let Some(message) = error {
            let _updating = TemporaryCell::new(&s.updating, true);
            s.status(&message);
            return false;
        }
    }
    !s.closed.get()
}

fn page_title(page: &[u16], part: usize) -> Vec<u16> {
    let mut title = page.iter().copied().take(255).collect::<Vec<_>>();
    if part > 1 {
        title.extend(format!(" ({part})").encode_utf16());
        title.truncate(255);
    }
    if matches!(title.last(), Some(0xd800..=0xdbff)) {
        title.pop();
    }
    title.push(0);
    title
}

/// The rows that fit on the page starting here.
fn page_rows(table: &[FieldRow], start: i32) -> &[FieldRow] {
    let tail = usize::try_from(start)
        .ok()
        .and_then(|i| table.get(i..))
        .unwrap_or(&[]);
    let count = tail
        .iter()
        .take(ROWS as usize)
        .take_while(|f| f.page == tail[0].page)
        .count();
    &tail[..count]
}

/// The pages that match a search, each with the index of its first row.
/// A long page is continued on others with a number after its title.
fn page_captions(table: &[FieldRow], query: &[u16]) -> Vec<(i32, Vec<u16>)> {
    let found = |text: &[u16]| SearchLocale::User.contains(text, query);
    let mut captions = Vec::new();
    let mut first = 0;
    for group in table.chunk_by(|a, b| a.page == b.page) {
        let page = &group[0].page;
        let named = found(page);
        for (part, rows) in (1..).zip(group.chunks(ROWS as usize)) {
            if named || rows.iter().any(|f| found(&f.label)) {
                captions.push((first, page_title(wide_content(page), part)));
            }
            first += rows.len() as i32;
        }
    }
    captions
}

/// Create the controls of one page. False if the dialog has closed.
fn replace_rows(s: &InspectorState, dialog: Window, start: i32) -> bool {
    let _updating = TemporaryCell::new(&s.updating, true);
    let old = s.shown.take().len() as i32;
    for slot in 0..old {
        for first in [FIELD_ID, LABEL_ID, SWATCH_ID] {
            if let Some(child) = dialog.child(first + slot) {
                child.destroy();
            }
            if s.closed.get() {
                return false;
            }
        }
    }
    // Copy the descriptors before creating controls. A texture change
    // can replace the dynamic tail of the table during a later edit.
    let rows = page_rows(&s.fields.borrow(), start).to_vec();
    let show_title = |title: &[u16]| {
        if let Some(header) = dialog.child(12) {
            header.set_text(title);
        }
    };
    let Some(first) = rows.first() else {
        s.page.set(-1);
        show_title(wide_str!("No matching settings"));
        return !s.closed.get();
    };
    s.page.set(start);
    if let Some((_, title)) = s.captions.borrow().iter().find(|(row, _)| *row == start) {
        s.active_page.replace(title.clone());
    }
    show_title(&first.page);
    for (slot, f) in (0..).zip(&rows) {
        if s.closed.get() {
            return false;
        }
        s.shown.borrow_mut().push(f.clone());
        field_control(s, slot, f);
    }
    !s.closed.get()
}

fn show_page(s: &InspectorState, start: i32) {
    let Some(dialog) = s.host() else {
        return;
    };
    if !replace_rows(s, dialog, start) {
        return;
    }
    if s.form.material {
        refresh_finish(s);
    }
    if s.pane.get().is_some() {
        page_preview(s);
    }
    if s.page.get() >= 0 {
        s.notify();
    }
}

/// List the pages that match the search, with the current one selected.
fn page_list(s: &InspectorState) {
    let Some(dialog) = s.host() else {
        return;
    };
    let query = dialog.child(10).map_or([0; 256], Window::text::<256>);
    let captions = page_captions(&s.fields.borrow(), &query);
    let Some(list) = dialog.child(11) else {
        return;
    };
    list.ask(Ask::ClearRows);
    let mut best = 0;
    for (first, title) in &captions {
        if s.closed.get() {
            return;
        }
        let row = list_add(dialog, title, *first);
        let wanted = s.form.initial_page.as_deref().filter(|_| s.page.get() < 0);
        if *first == s.page.get()
            || wanted.is_some_and(|page| wide_content(page) == wide_content(title))
        {
            best = row;
        }
    }
    s.captions.replace(captions);
    list.ask(Ask::SelectRow(best));
}

fn filter_pages(s: &InspectorState) {
    if !collect_fields(s) {
        return;
    }
    page_list(s);
    if let Some(dialog) = s.host() {
        show_page(s, list_index(dialog));
    }
}

const PREVIEW_PANE: i32 = 30;
const PREVIEW_MODE: i32 = 31;
const PREVIEW_FIT: i32 = 32;
const PREVIEW_ORBIT: i32 = 33;
const PREVIEW_COLOR: i32 = 34;
const PREVIEW_WEIGHT: i32 = 35;
const PREVIEW_TIMER: i32 = 36;

fn is_flat(preview: &SpecPreview, material: bool) -> bool {
    if material {
        preview.technique >= 4
    } else {
        !preview.ground.valid || preview.technique >= 3
    }
}

fn flat_preview(s: &InspectorState) -> bool {
    s.preview
        .try_borrow()
        .is_ok_and(|v| is_flat(&v.view, s.form.material))
}

/// Whether the last option applies: line weights, or the vector lines of a
/// finish.
fn uses_weights(preview: &SpecPreview, material: bool) -> bool {
    if material {
        !is_flat(preview, true)
    } else {
        is_flat(preview, false) && preview.technique != 4
    }
}

/// Enable the options that apply to the current view.
fn enable_preview_options(s: &InspectorState) {
    if let Some(orbit) = s.control(PREVIEW_ORBIT) {
        orbit.enable(!flat_preview(s));
    }
    if let Some(weights) = s.control(PREVIEW_WEIGHT) {
        weights.enable(uses_weights(&s.preview_view(), s.form.material));
    }
}

fn section_page(page: &[u16]) -> bool {
    let pages: [&[u16]; 3] = [
        wide_str!("Structure"),
        wide_str!("Ceiling"),
        wide_str!("Tray and coffers"),
    ];
    pages
        .iter()
        .any(|name| wide_content(name) == wide_content(page))
}

/// Follow a change of page, with a room section for its height settings.
fn page_preview(s: &InspectorState) {
    if s.form.material {
        s.redraw_pane();
        return;
    }
    if !s.preview_view().room.valid || s.page.get() < 0 {
        return;
    }
    let Some(field) = s.visible(0) else {
        return;
    };
    // The navigation caption can have a continuation number appended.
    let section = section_page(&field.page);
    if section != (s.preview_view().technique == 4) {
        let technique = if section { 4 } else { LAST_TECHNIQUE.get() };
        {
            let mut preview = s.preview.borrow_mut();
            preview.view.technique = technique;
            preview.reset();
        }
        if let Some(mode) = s.control(PREVIEW_MODE) {
            mode.ask(Ask::Choose(technique));
        }
    }
    if let Some(dialog) = s.host() {
        dialog.start_timer(PREVIEW_TIMER, 1);
    }
}

fn room_toggle(key: &CStr, tag: PlanRef) -> Option<bool> {
    let ceiling = tag.field(c"ceiling");
    Some(match key.to_bytes() {
        b"_resetCeilingFinish" => !ceiling.has(c"finish"),
        b"_resetFinish" => !tag.field(c"structure").has(c"floorFinish"),
        b"followHeight" => !ceiling.has(c"height"),
        b"_flat" => !matches!(
            ceiling.text(c"type").to_bytes(),
            b"vaulted" | b"cathedral" | b"none"
        ),
        b"ceiling.followRoof" => ceiling.option(c"followRoof", !tag.is(c"type", c"porch")),
        _ => return None,
    })
}

fn section_length(key: &CStr, d: RoomSection) -> Option<f64> {
    Some(match key.to_bytes() {
        b"_rough" => d.ceiling - d.floor + d.floor_finish,
        b"_finished" => d.ceiling - d.floor - d.finish,
        b"_ceilingElevation" => d.base + d.ceiling,
        b"_floorElevation" => d.base + d.floor,
        b"structure.floorOffset" => d.floor,
        b"structure.floorFinish" => d.floor_finish,
        b"ceiling.height" => d.ceiling,
        b"ceiling.finish" => d.finish,
        _ => return None,
    })
}

fn set_room_heights(mut edits: PlanEdit, ceiling: PlanRef, d: RoomSection) {
    let keys = [c"_rough", c"_finished", c"_ceilingElevation"];
    if keys.iter().any(|key| edits.view().has(key)) {
        edits.set_number(c"ceiling.height", ceiling.number(c"height", d.ceiling));
        for key in keys {
            edits.unset(key);
        }
    }
    if edits.view().has(c"_floorElevation") {
        edits.set_number(c"structure.floorOffset", d.floor);
        edits.unset(c"_floorElevation");
    }
}

/// The selected room in the drawing made for the latest preview.
fn selected_room(preview: &ModelPreview) -> Option<json::Owned> {
    if !editor_available() {
        return None;
    }
    let editor = app();
    // SAFETY: both trees are null or live on this thread. They are read to
    // look up one id, and nothing can run in between.
    let (drawing, temporary) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(editor.room_refs.get()),
        )
    };
    let key = editor.sel.get();
    let row = drawing.field(c"roomTags").resolve_child(key);
    let row = if row.is_null() {
        temporary.field(c"roomTags").resolve_child(key)
    } else {
        row
    };
    preview.room(row.id())
}

/// What a field of the room inspector shows for the previewed room.
#[derive(Debug, PartialEq)]
enum RoomReading {
    Toggle(bool),
    Shape(CString),
    Length(f64),
}

impl RoomReading {
    fn new(kind: i32, key: &CStr, tag: PlanRef<'_>, d: RoomSection) -> Option<Self> {
        if kind == CHECK_BOX {
            return room_toggle(key, tag).map(Self::Toggle);
        }
        if key == c"ceiling.type" {
            let shape = match tag.field(c"ceiling").text(c"type") {
                t if t.is_empty() => c"flat",
                t => t,
            };
            return Some(Self::Shape(shape.to_owned()));
        }
        if matches!(kind, DISTANCE | POSITIVE) {
            return section_length(key, d).map(Self::Length);
        }
        None
    }
}

/// Show the heights that follow from an edit in the other room fields.
fn refresh_room_fields(s: &InspectorState) {
    let d = s.preview_view().room;
    if !d.valid || s.lent.get().batch() || !s.edits_room() {
        return;
    }
    let room = selected_room(&s.preview.borrow());
    let tag = || room.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    set_room_heights(s.changes.borrow_mut().edit(), tag().field(c"ceiling"), d);
    let _updating = TemporaryCell::new(&s.updating, true);
    for (slot, original) in (0..s.rows()).zip(&s.original) {
        if s.closed.get() {
            return;
        }
        let Some(f) = s.visible(slot) else {
            return;
        };
        let Some(input) = s.input(slot) else {
            continue;
        };
        match RoomReading::new(f.kind, &f.path, tag(), d) {
            None => {}
            Some(RoomReading::Toggle(on)) => {
                original.set(i32::from(on));
                input.ask(Ask::SetCheck(u64::from(on)));
            }
            Some(RoomReading::Shape(shape)) => {
                if let Some(index) = f.choices.position(&shape) {
                    original.set(index);
                    input.ask(Ask::Choose(index));
                }
            }
            // Never replace what is being typed.
            Some(RoomReading::Length(_)) if input.has_focus() => {}
            Some(RoomReading::Length(value)) => {
                input.set_text(&DisplayFormat::current().length(value));
                if !s.closed.get() {
                    input.ask(Ask::MarkText(false));
                }
            }
        }
    }
}

/// Draw the edited item again, and refresh the fields that depend on it.
fn update_preview(s: &InspectorState) {
    if s.pane.get().is_none() || !editor_available() {
        return;
    }
    if s.form.diagram.is_some() {
        s.redraw_pane();
        return;
    }
    if s.form.material {
        refresh_finish(s);
        s.redraw_pane();
        return;
    }
    let request = {
        let Ok(changes) = s.changes.try_borrow() else {
            return;
        };
        let fields = s.schema.as_ref().map_or(PlanRef::empty(), |f| f.view());
        PropertyPreview::read(fields, changes.view())
    };
    // SAFETY: the inspector owns the request. Its field table and draft
    // are no longer borrowed when the editor runs the trial.
    let Some(draft) = (unsafe { request.model() }) else {
        return;
    };
    if s.closed.get() {
        return;
    }
    // SAFETY: the modal inspector keeps the selection and the resources of
    // this thread's editor while the preview takes over the draft.
    let frame = unsafe { ModelPreview::selected(draft, s.preview_view()) };
    if s.closed.get() {
        return;
    }
    let old = s.preview.replace(frame);
    std::mem::drop(old);
    refresh_room_fields(s);
    enable_preview_options(s);
    s.redraw_pane();
}

/// The messages that a preview pane answers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PaneInput {
    Erase,
    Paint,
    /// Paint on a device that the sender supplies.
    Print,
    FocusChange,
    /// The dialog asks which keys the pane wants for itself.
    Keys,
    Press((i32, i32)),
    Release,
    Fit,
    Wheel(f64),
    Drag((i32, i32)),
    Key(u64),
}

impl PaneInput {
    fn decode((msg, wp, lp): (u32, u64, i64)) -> Option<Self> {
        Some(match msg {
            20 => Self::Erase,
            15 => Self::Paint,
            792 if wp != 0 => Self::Print,
            7 | 8 => Self::FocusChange,
            135 => Self::Keys,
            513 => Self::Press(mouse_point(lp)),
            514 => Self::Release,
            515 => Self::Fit,
            522 => Self::Wheel(f64::from((wp >> 16) as u16 as i16) / 120.),
            512 => Self::Drag(mouse_point(lp)),
            256 => Self::Key(wp),
            _ => return None,
        })
    }
}

/// Change the zoom or return how far an arrow key moves the view. Other
/// keys are left to the dialog.
fn pane_key(frame: &mut ModelPreview, key: u64) -> Option<V> {
    let mut step = v(0., 0.);
    match key {
        36 => frame.reset(),
        37 => step.x = -15.,
        38 => step.y = -15.,
        39 => step.x = 15.,
        40 => step.y = 15.,
        107 | 187 => frame.view.scale = fmin(30., frame.view.scale * 1.15),
        109 | 189 => frame.view.scale = fmax(0.1, frame.view.scale / 1.15),
        _ => return None,
    }
    Some(step)
}

/// Turn a model, or move a flat picture.
fn move_view(view: &mut SpecPreview, step: V, material: bool, orbit: bool) {
    if is_flat(view, material) || (material && !orbit) {
        view.pan = add(view.pan, step);
    } else if orbit {
        view.yaw -= step.x * 0.012;
        view.pitch = clamp(view.pitch + step.y * 0.012, -1.55, 1.55);
    }
}

/// Use a view that a pane has just worked out, unless the pane is gone.
fn publish_view(s: &InspectorState, pane: Window, view: SpecPreview) {
    if s.shows(pane) {
        s.preview.borrow_mut().view = view;
        pane.redraw(false);
    }
}

/// Run the caller's diagram with a copy of its edited target. None if there
/// is nothing to draw from.
fn paint_diagram(
    s: &InspectorState,
    pane: Window,
    diagram: InspectDiagram,
    surface: &MemorySurface,
    r: tagRECT,
) -> Option<bool> {
    // Own the snapshot across both the font query and the diagram.
    // Either can synchronously destroy this inspector.
    let mut draft = {
        let changes = s.changes.try_borrow().ok()?;
        s.lent.get().draft(changes.view())?
    };
    let font = pane.ask(Ask::Font) as *mut c_void;
    // SAFETY: the surface and its DC are private to this paint. While the
    // dialog is open, its caller lends the diagram and the context. The
    // draft is an independent tree that outlives the call. The original
    // font is selected again before the surface is freed.
    unsafe {
        let old = SelectObject(surface.dc(), font);
        if s.shows(pane) {
            diagram(surface.dc(), r, draft.as_mut_ptr(), s.form.context);
        }
        SelectObject(surface.dc(), old);
    }
    Some(true)
}

fn paint_placeholder(surface: &MemorySurface, mut r: tagRECT) {
    let text = wide_str!("No preview available").as_ptr().cast_mut();
    // SAFETY: the DC is private and live, the brush belongs to Windows, and
    // the terminated text is only read. Windows may change the rectangle.
    unsafe {
        FillRect(surface.dc(), &mut r, GetSysColorBrush(5));
        SetBkMode(surface.dc(), 1);
        SetTextColor(surface.dc(), GetSysColor(8));
        DrawTextW(surface.dc(), text, -1, &mut r, 1 | 4 | 32);
    }
}

/// Draw a whole preview before any of it appears on the screen.
fn paint_pane(s: &InspectorState, pane: Window, frame: &ModelPreview, message: &Message<'_>) {
    let Some(paint) = message.paint() else {
        return;
    };
    let mut r = pane.client();
    // SAFETY: the session keeps its DC live on this thread until it ends.
    let surface = unsafe { MemorySurface::compatible(paint.dc(), r.right, r.bottom) };
    let Some(surface) = surface else {
        return;
    };
    let drawn = if let Some(diagram) = s.form.diagram {
        let Some(drawn) = paint_diagram(s, pane, diagram, &surface, r) else {
            return;
        };
        drawn
    } else if s.form.material {
        // The sample owner and its maps survive a nested paint.
        let samples = s.samples.borrow().clone();
        let lent = s.lent.get();
        lent.paint_finish(&samples, &frame.view, &surface, r)
    } else {
        // SAFETY: this paint owns a share of the scene and the surface it
        // draws on, on the editor thread that owns the pane.
        unsafe { frame.paint(surface.dc(), r) }
    };
    if !s.shows(pane) {
        return;
    }
    if !drawn {
        paint_placeholder(&surface, r);
    }
    let focused = pane.has_focus();
    // SAFETY: both DCs are live on this thread and have the size of r.
    unsafe {
        if focused {
            DrawFocusRect(surface.dc(), &mut r);
        }
        BitBlt(
            paint.dc(),
            0,
            0,
            r.right,
            r.bottom,
            surface.dc(),
            0,
            0,
            13369376,
        );
    }
}

/// Answer one message of a pane that belongs to this inspector.
fn handle_pane(s: &InspectorState, pane: Window, message: &Message<'_>) -> i64 {
    // Keep the scene alive with a local frame. Do not hold an inspector
    // borrow while drawing, sending notifications or releasing capture.
    if s.painting.get() {
        return message.forward();
    }
    let _painting = TemporaryCell::new(&s.painting, true);
    let Ok(mut frame) = s.preview.try_borrow().map(|frame| frame.clone()) else {
        return message.forward();
    };
    let material = s.form.material;
    let Some(input) = PaneInput::decode(message.numbers()) else {
        return message.forward();
    };
    match input {
        PaneInput::Erase => return 1,
        PaneInput::Paint => {
            paint_pane(s, pane, &frame, message);
            return 0;
        }
        PaneInput::Print if s.form.diagram.is_some() => {
            paint_pane(s, pane, &frame, message);
            return 0;
        }
        // A diagram is only a picture.
        _ if s.form.diagram.is_some() => return message.forward(),
        _ => {}
    }
    let step = match input {
        PaneInput::FocusChange => {
            pane.redraw(false);
            return message.forward();
        }
        PaneInput::Keys => return 1,
        PaneInput::Press((x, y)) => {
            pane.focus();
            if s.shows(pane) {
                pane.capture();
                s.last.set(v(f64::from(x), f64::from(y)));
            }
            return 0;
        }
        PaneInput::Release if pane.release() => return 0,
        PaneInput::Fit => {
            s.preview.borrow_mut().reset();
            pane.redraw(false);
            return 0;
        }
        PaneInput::Wheel(notches) => {
            let mut view = frame.view;
            view.scale = clamp(view.scale * pow(1.15, notches), 0.1, 30.);
            publish_view(s, pane, view);
            return 0;
        }
        PaneInput::Drag((x, y)) if pane.has_capture() => {
            let at = v(f64::from(x), f64::from(y));
            sub(at, s.last.replace(at))
        }
        PaneInput::Key(key) => match pane_key(&mut frame, key) {
            Some(step) => step,
            None => return message.forward(),
        },
        _ => return message.forward(),
    };
    let orbit = s.check(PREVIEW_ORBIT) != 0;
    move_view(&mut frame.view, step, material, orbit);
    publish_view(s, pane, frame.view);
    0
}

/// # Safety
/// Windows calls this for a pane it was added to, with the arguments of the
/// message it is dispatching.
unsafe extern "C" fn pane_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _subclass: u64,
    ticket: u64,
) -> i64 {
    let dispatch = ();
    // SAFETY: the arguments are those of the message being dispatched.
    let message = unsafe { Message::borrow(&dispatch, h, msg, wp, lp) };
    let pane = message.window();
    let session = InspectorState::for_child(ticket, pane.and_then(Window::parent));
    if message.event() == Event::Destroyed {
        message.unhook(Hook::Pane(ticket));
        if let Some(s) = session {
            if s.pane.get() == pane {
                s.pane.set(None);
            }
            if !s.form.modal {
                s.close();
            }
        }
        return message.forward();
    }
    match pane.zip(session) {
        Some((pane, s)) if s.shows(pane) => handle_pane(&s, pane, &message),
        _ => message.forward(),
    }
}

/// The part of a dialog that shows a preview, in template units.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PreviewArea {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl PreviewArea {
    /// Next to the fields, or under the page list on a small screen.
    fn inside(compact: bool) -> Self {
        let (x, y, width, height) = if compact {
            (8, 103, 136, 72)
        } else {
            (439, 8, 197, 173)
        };
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// A diagram has no options, and uses their space as well.
    fn pane(self, diagram: bool) -> tagRECT {
        if diagram {
            unit_rect(self.x, self.y, self.width, self.height + 36)
        } else {
            unit_rect(self.x, self.y + 20, self.width, self.height)
        }
    }

    fn mode(self) -> tagRECT {
        unit_rect(self.x, self.y, self.width - 41, 100)
    }

    fn fit(self) -> tagRECT {
        unit_rect(self.x + self.width - 38, self.y, 38, FIELD_HEIGHT)
    }

    fn options(self) -> tagRECT {
        unit_rect(self.x, self.y + self.height + 23, self.width, 14)
    }

    /// The last option takes the units that a third of the width leaves.
    fn option(self, index: i32) -> tagRECT {
        let (row, third) = (self.options(), self.width / 3);
        let left = row.left + index * third;
        tagRECT {
            left,
            right: if index == 2 { row.right } else { left + third },
            ..row
        }
    }
}

fn preview_control(
    dialog: Window,
    id: i32,
    (class, style): (Class, u32),
    caption: &[u16],
    units: tagRECT,
) -> Option<Window> {
    let control = dialog.create(&NewControl {
        class,
        caption,
        style: 65536 | style,
        sunken: id == PREVIEW_PANE,
        at: dialog.pixels(units),
        id,
    })?;
    control.ask(Ask::SetFont(dialog.ask(Ask::Font)));
    Some(control)
}

/// Create the pane. It is only used if its messages reach this inspector.
fn create_pane(s: &InspectorState, dialog: Window, caption: &[u16], units: tagRECT) {
    let pane = preview_control(dialog, PREVIEW_PANE, (Class::Label, 256), caption, units);
    s.pane.set(pane);
    if pane.is_some_and(|pane| !pane.hook(Hook::Pane(s.ticket))) {
        s.pane.set(None);
    }
}

/// The last view of a finish, with its vector lines on or off.
fn saved_sample_view(prefs: PlanRef<'_>) -> (i32, bool) {
    let saved = prefs.field(c"materials");
    (
        clamp(saved.num(c"previewShape"), 0., 5.) as i32,
        saved.flag(c"previewVector"),
    )
}

/// Start with the view that was used last.
fn restore_preview(s: &InspectorState) {
    if !editor_available() {
        return;
    }
    // SAFETY: the preferences are null or live on this thread. The choices
    // are copied out before anything else runs.
    let (sample, vector) = {
        let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
        (
            saved_sample_view(prefs),
            prefs.is(c"dialogPreview", c"vector"),
        )
    };
    let mut preview = s.preview.borrow_mut();
    if s.form.material {
        (preview.view.technique, preview.view.weights) = sample;
        preview.reset();
    } else {
        preview.view.technique = if vector { 1 } else { LAST_TECHNIQUE.get() };
    }
}

fn preview_controls(s: &InspectorState, area: PreviewArea) {
    let Some(dialog) = s.host() else {
        return;
    };
    let material = s.form.material;
    if s.form.diagram.is_some() {
        create_pane(s, dialog, wide_str!("Preview"), area.pane(true));
        return;
    }
    let list = (Class::Choice, 3 | 2097152);
    let mode = preview_control(dialog, PREVIEW_MODE, list, wide_str!(""), area.mode());
    let shapes: [&[u16]; 6] = [
        wide_str!("Teapot"),
        wide_str!("Sphere"),
        wide_str!("Cube"),
        wide_str!("Plane"),
        wide_str!("Texture"),
        wide_str!("Pattern"),
    ];
    let views: [&[u16]; 4] = [
        wide_str!("Standard"),
        wide_str!("Vector View"),
        wide_str!("Glass House"),
        wide_str!("Plan View"),
    ];
    let names: &[&[u16]] = if material { &shapes } else { &views };
    if let Some(mode) = mode {
        for name in names {
            mode.put(Put::Choice, name);
        }
    }
    restore_preview(s);
    if let Some(mode) = mode {
        mode.ask(Ask::Choose(s.preview_view().technique));
        align_choice(mode, dialog.pixels(area.fit()), dialog.pixels(area.mode()));
    }
    let button = (Class::Button, 0);
    preview_control(dialog, PREVIEW_FIT, button, wide_str!("Fit"), area.fit());
    create_pane(s, dialog, wide_str!("Object preview"), area.pane(false));
    let weights: &[u16] = if material {
        wide_str!("Vector")
    } else {
        wide_str!("Weights")
    };
    let options: [(i32, &[u16], bool); 3] = [
        (PREVIEW_ORBIT, wide_str!("Orbit"), true),
        (PREVIEW_COLOR, wide_str!("Color"), true),
        (
            PREVIEW_WEIGHT,
            weights,
            material && s.preview_view().weights,
        ),
    ];
    for (index, (id, name, on)) in (0..).zip(options) {
        let check = preview_control(dialog, id, (Class::Button, 3), name, area.option(index));
        if let Some(check) = check {
            check.ask(Ask::SetCheck(u64::from(on)));
        }
    }
    if material {
        enable_preview_options(s);
    }
    update_preview(s);
    if s.preview_view().room.valid {
        if let Some(mode) = s.control(PREVIEW_MODE) {
            mode.put(Put::Choice, wide_str!("Room Section"));
        }
        page_preview(s);
    }
}

/// Make room for a preview, beside the fields if the screen is wide enough.
fn setup_preview(s: &InspectorState) {
    let Some(dialog) = s.host() else {
        return;
    };
    let (rect, work) = (dialog.bounds(), dialog.work_area());
    let extra = dialog.pixels(unit_rect(0, 0, 206, 0)).right;
    let width = rect.right - rect.left + extra;
    let compact = width > work.right - work.left;
    s.columns.set(InspectorColumns {
        compact,
        ..s.columns.get()
    });
    if compact {
        place_children(dialog, [(11, dialog.pixels(unit_rect(8, 28, 136, 70)))]);
    } else {
        let left = clamp(
            f64::from(rect.left - extra / 2),
            f64::from(work.left),
            f64::from(work.right - width),
        );
        dialog.move_to(left as i32, rect.top, width, rect.bottom - rect.top);
    }
    preview_controls(s, PreviewArea::inside(compact));
}

/// Where the preview goes after the dialog has grown by this many pixels.
fn preview_places(
    pixels: impl Fn(tagRECT) -> tagRECT,
    c: &InspectorColumns,
    diagram: bool,
    dx: i32,
    dy: i32,
) -> Vec<(i32, tagRECT)> {
    let area = PreviewArea::inside(c.compact);
    let (grow, push, top) = if c.compact {
        (c.left, 0, dy / 2)
    } else {
        (dx - c.left - c.extra, c.left + c.extra, 0)
    };
    let mut pane = moved(pixels(area.pane(diagram)), push, 0);
    pane.right += grow;
    pane.top += top;
    pane.bottom += dy;
    let mut places = vec![(PREVIEW_PANE, pane)];
    if !diagram {
        let mut mode = moved(pixels(area.mode()), push, top);
        mode.right += grow;
        places.push((PREVIEW_MODE, mode));
        let fit = moved(pixels(area.fit()), push + grow, top);
        places.push((PREVIEW_FIT, fit));
        let row = moved(pixels(area.options()), push, dy);
        let span = row.right + grow - row.left;
        for (index, id) in [PREVIEW_ORBIT, PREVIEW_COLOR, PREVIEW_WEIGHT]
            .into_iter()
            .enumerate()
        {
            let edge = |i: i32| row.left + i * span / 3;
            let index = index as i32;
            let option = tagRECT {
                left: edge(index),
                right: edge(index + 1),
                ..row
            };
            places.push((id, option));
        }
    }
    if !c.compact {
        let mut bar = moved(pixels(unit_rect(432, 8, 4, 210)), push, 0);
        bar.bottom += dy;
        places.push((PREVIEW_SASH, bar));
    }
    places
}

/// The sizes, in pixels, that limit the width of each column.
#[derive(Clone, Copy)]
struct ColumnSpace {
    dpi: i32,
    /// How much wider the dialog is than its template.
    dx: i32,
    /// The preview has a column of its own.
    side: bool,
    list: i32,
    preview: i32,
    min_list: i32,
    min_preview: i32,
    /// What the fields can give up before they get too narrow.
    spare: i32,
}

impl InspectorColumns {
    /// Fit the remembered widths in the dialog. The divider being dragged
    /// stops first, and otherwise the preview gives way to the page list.
    fn fit(&mut self, space: ColumnSpace) {
        let fit = |width: i32, low: i32, high: i32| {
            let width = f64::from(MulDiv(width, space.dpi, 96));
            clamp(width, f64::from(low), f64::from(high)) as i32
        };
        let total = (space.list + space.preview + space.dx + space.spare)
            .max(space.min_list + space.min_preview);
        let mut list = fit(self.list_width, space.min_list, total - space.min_preview);
        let mut preview = if space.side {
            let most = total - space.min_list;
            fit(self.preview_width, space.min_preview, most)
        } else {
            0
        };
        if self.dragging == LIST_SASH {
            list = list.min(total - preview);
        } else {
            preview = preview.min(total - list);
        }
        self.left = list - space.list;
        self.extra = space.dx - self.left - (preview - space.preview);
    }
}

/// Where the search box, the page list, its divider and the title go.
fn column_places(
    pixels: impl Fn(tagRECT) -> tagRECT,
    c: &InspectorColumns,
    dy: i32,
) -> [(i32, tagRECT); 4] {
    let mut search = pixels(unit_rect(8, 8, 136, FIELD_HEIGHT));
    search.right += c.left;
    let (height, down) = if c.compact { (70, dy / 2) } else { (190, dy) };
    let mut pages = pixels(unit_rect(8, 28, 136, height));
    pages.right += c.left;
    pages.bottom += down;
    let mut bar = moved(pixels(unit_rect(147, 8, 4, 210)), c.left, 0);
    bar.bottom += dy;
    let mut header = moved(pixels(unit_rect(153, 8, 276, FIELD_HEIGHT)), c.left, 0);
    header.right += c.extra;
    [(10, search), (11, pages), (LIST_SASH, bar), (12, header)]
}

fn arrange_columns(s: &InspectorState) {
    let Some(dialog) = s.host() else {
        return;
    };
    let mut c = s.columns.get();
    let (client, dpi) = (dialog.client(), dialog.dpi());
    let dx = client.right - MulDiv(c.frame.size.cx, dpi, c.frame.dpi);
    let dy = client.bottom - MulDiv(c.frame.size.cy, dpi, c.frame.dpi);
    let pixels = |units: tagRECT| dialog.pixels(units);
    let width = |units: i32| pixels(unit_rect(0, 0, units, 0)).right;
    let side = s.pane.get().is_some() && !c.compact;
    c.fit(ColumnSpace {
        dpi,
        dx,
        side,
        list: width(136),
        preview: if side { width(197) } else { 0 },
        min_list: width(if c.compact { 126 } else { 76 }),
        min_preview: if side { width(136) } else { 0 },
        spare: width(56),
    });
    s.columns.set(c);
    place_children(dialog, column_places(pixels, &c, dy));
    for slot in 0..s.rows() {
        let Some(field) = s.visible(slot) else {
            return;
        };
        let at = field_bounds(pixels, &s.columns.get(), slot, field.kind);
        place_children(
            dialog,
            [(LABEL_ID + slot, at.label), (FIELD_ID + slot, at.input)],
        );
        if field.kind == CHOICE {
            if let Some(input) = dialog.child(FIELD_ID + slot) {
                align_choice(input, at.label, at.input);
            }
        }
        if field.kind == HEX_COLOR {
            place_children(dialog, [(SWATCH_ID + slot, at.picker)]);
        }
    }
    if s.pane.get().is_some() {
        let diagram = s.form.diagram.is_some();
        let places = preview_places(pixels, &s.columns.get(), diagram, dx, dy);
        place_children(dialog, places.iter().copied());
        if !diagram {
            let mode = places.iter().find(|(id, _)| *id == PREVIEW_MODE).map(|(_, r)| *r);
            let fit = places.iter().find(|(id, _)| *id == PREVIEW_FIT).map(|(_, r)| *r);
            if let (Some(control), Some(mode), Some(fit)) = (dialog.child(PREVIEW_MODE), mode, fit) {
                align_choice(control, fit, mode);
            }
        }
        s.redraw_pane();
    }
}

/// The messages that move a divider between two columns.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SashInput {
    Press((i32, i32)),
    Drag((i32, i32)),
    Release,
    /// The mouse was taken away, so the old width comes back.
    Cancel,
}

impl SashInput {
    fn decode((msg, _, lp): (u32, u64, i64)) -> Option<Self> {
        match msg {
            513 => Some(Self::Press(mouse_point(lp))),
            512 => Some(Self::Drag(mouse_point(lp))),
            514 => Some(Self::Release),
            533 | 31 => Some(Self::Cancel),
            _ => None,
        }
    }
}

impl InspectorColumns {
    /// Set the width that one divider changes.
    fn resize(&mut self, sash: i32, width: i32) {
        if sash == LIST_SASH {
            self.list_width = width;
        } else {
            self.preview_width = width;
        }
    }

    /// The width after the mouse has moved this far from where it started.
    fn dragged(&self, sash: i32, distance: i32) -> i32 {
        // The preview is on the right of its divider.
        let sign = if sash == LIST_SASH { 1 } else { -1 };
        self.start.saturating_add(distance.saturating_mul(sign))
    }
}

/// The current width of the column beside a divider, for any resolution.
fn column_width(dialog: Window, sash: i32) -> i32 {
    let id = if sash == LIST_SASH { 11 } else { PREVIEW_PANE };
    let r = dialog.child(id).map_or(tagRECT::default(), Window::bounds);
    MulDiv(r.right - r.left, 96, dialog.dpi())
}

/// Follow the mouse on a divider. False leaves the message to its default.
fn drag_sash(s: &InspectorState, bar: Window, sash: i32, input: SashInput) -> bool {
    let Some(dialog) = s.host() else {
        return false;
    };
    let mut c = s.columns.get();
    let dragging = c.dragging == sash;
    match input {
        SashInput::Press(at) => {
            c.origin = bar.point_in(dialog, at).0;
            c.start = column_width(dialog, sash);
            c.dragging = sash;
            s.columns.set(c);
            bar.capture();
        }
        SashInput::Drag(at) if dragging && bar.has_capture() => {
            let distance = bar.point_in(dialog, at).0.saturating_sub(c.origin);
            let width = c.dragged(sash, MulDiv(distance, 96, dialog.dpi()));
            c.resize(sash, width);
            s.columns.set(c);
            arrange_columns(s);
        }
        SashInput::Release if dragging => {
            let width = column_width(dialog, sash);
            c.dragging = 0;
            c.resize(sash, width);
            s.columns.set(c);
            remember_width(&s.form.title, sash, width);
            bar.release();
        }
        SashInput::Cancel if dragging => {
            c.dragging = 0;
            c.resize(sash, c.start);
            s.columns.set(c);
            arrange_columns(s);
            bar.release();
        }
        _ => return false,
    }
    true
}

/// # Safety
/// Windows calls this for a divider it was added to, with the arguments of
/// the message it is dispatching.
unsafe extern "C" fn column_sash(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    id: u64,
    ticket: u64,
) -> i64 {
    let dispatch = ();
    // SAFETY: the arguments are those of the message being dispatched.
    let message = unsafe { Message::borrow(&dispatch, child, msg, wp, lp) };
    let sash = id as i32;
    if message.event() == Event::Destroyed {
        message.unhook(Hook::Divider(sash, ticket));
        return message.forward();
    }
    let bar = message.window();
    let session = InspectorState::for_child(ticket, bar.and_then(Window::parent));
    let Some((bar, s)) = bar.zip(session) else {
        return message.forward();
    };
    let input = SashInput::decode(message.numbers());
    if input.is_some_and(|input| drag_sash(&s, bar, sash, input)) {
        return 0;
    }
    message.divider()
}

fn width_key(sash: i32) -> &'static CStr {
    if sash == LIST_SASH {
        c"listWidth"
    } else {
        c"previewWidth"
    }
}

/// What the preferences remember about the dialog with this title.
#[derive(Debug, Default, PartialEq)]
struct DialogMemory {
    list_width: Option<f64>,
    preview_width: Option<f64>,
    panel: CString,
}

impl DialogMemory {
    fn read(entry: PlanRef<'_>) -> Self {
        let width = |sash| {
            let value = entry.field(width_key(sash));
            (value.kind() == NUMBER).then(|| value.scalar_number())
        };
        Self {
            list_width: width(LIST_SASH),
            preview_width: width(PREVIEW_SASH),
            panel: entry.text(c"panel").to_owned(),
        }
    }

    fn load(title: &[u16]) -> Self {
        if !editor_available() || !title.contains(&0) {
            return Self::default();
        }
        // SAFETY: the title is terminated. The entry is null or belongs to
        // the preferences of this thread, and is copied before they change.
        let entry = unsafe { PlanRef::from_raw(dialog_details(title.as_ptr().cast_mut(), false)) };
        Self::read(entry)
    }
}

/// Keep one detail of a dialog. The preferences limit how many dialogs they
/// remember, and drop the oldest one when a new title would not fit.
fn remember_detail(title: &[u16], key: &CStr, value: json::Owned) {
    if !editor_available() || !title.contains(&0) {
        return;
    }
    // SAFETY: the title is terminated. The entry is null or belongs to the
    // preferences of this thread, which nothing else is reading now.
    let mut entry = unsafe { PlanEdit::from_raw(dialog_details(title.as_ptr().cast_mut(), true)) };
    entry.replace(key, value);
}

fn remember_width(title: &[u16], sash: i32, width: i32) {
    let value = json::Owned::number(f64::from(width));
    remember_detail(title, width_key(sash), value);
}

/// Add the dividers, and let every control use the keys that turn pages.
fn setup_columns(s: &InspectorState) {
    static ANCHORS: [DialogAnchor; 5] = [
        DialogAnchor {
            id: 14,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 13,
            flags: GROW_X | MOVE_Y,
        },
        DialogAnchor {
            id: 1,
            flags: MOVE_X | MOVE_Y,
        },
        DialogAnchor {
            id: 2,
            flags: MOVE_X | MOVE_Y,
        },
        DialogAnchor {
            id: 9,
            flags: MOVE_X | MOVE_Y,
        },
    ];
    let Some(dialog) = s.host() else {
        return;
    };
    let mut c = s.columns.get();
    c.frame = dialog.measure(&ANCHORS);
    let memory = DialogMemory::load(&s.form.title);
    let width = |saved: Option<f64>, units: i32| {
        let pixels = dialog.pixels(unit_rect(0, 0, units, 0)).right;
        let normal = f64::from(MulDiv(pixels, 96, dialog.dpi()));
        clamp(saved.unwrap_or(normal), 0., 32768.) as i32
    };
    c.list_width = width(memory.list_width, 136);
    c.preview_width = width(memory.preview_width, 197);
    s.columns.set(c);
    let side = s.pane.get().is_some() && !c.compact;
    for id in [LIST_SASH, PREVIEW_SASH] {
        if id == PREVIEW_SASH && !side {
            break;
        }
        let bar = dialog.create(&NewControl {
            class: Class::Label,
            caption: wide_str!(""),
            style: 256,
            sunken: false,
            at: tagRECT::default(),
            id,
        });
        if let Some(bar) = bar {
            bar.hook(Hook::Divider(id, s.ticket));
        }
    }
    for child in dialog.tab_stops() {
        child.hook(Hook::PageKeys(s.ticket));
    }
    arrange_columns(s);
}

/// Keep the view of a finish for the next time one is edited.
fn remember_sample_view(view: &SpecPreview) {
    if !editor_available() {
        return;
    }
    // SAFETY: the preferences are null or live on this thread, and nothing
    // else is reading them. A missing tree ignores the changes.
    let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
    if prefs.view().is_null() {
        return;
    }
    let mut saved = prefs.ensure_object(c"materials");
    saved.set_number(c"previewShape", f64::from(view.technique));
    saved.set_flag(c"previewVector", view.weights);
}

/// Handle the options around a preview. False for any other control.
fn preview_command(s: &InspectorState, command: Command) -> bool {
    let Command { id, event } = command;
    if s.pane.get().is_none() || !(PREVIEW_MODE..=PREVIEW_WEIGHT).contains(&id) {
        return false;
    }
    let material = s.form.material;
    if id == PREVIEW_MODE && event == 1 {
        let mode = s.control(id);
        let technique = mode.map_or(0, |mode| mode.ask(Ask::ChoiceIndex) as i32);
        {
            let mut preview = s.preview.borrow_mut();
            let old = std::mem::replace(&mut preview.view.technique, technique);
            if material || (old == 4) != (technique == 4) {
                preview.reset();
            }
        }
        if !material && technique < 3 {
            LAST_TECHNIQUE.set(technique);
        }
        enable_preview_options(s);
    }
    let (color, weights) = (s.check(PREVIEW_COLOR), s.check(PREVIEW_WEIGHT));
    let view = {
        let mut preview = s.preview.borrow_mut();
        if id == PREVIEW_FIT {
            preview.reset();
        }
        preview.view.monochrome = color == 0;
        preview.view.weights = weights != 0;
        preview.view
    };
    if material {
        remember_sample_view(&view);
    }
    s.redraw_pane();
    true
}

/// Opaque to native callers. Only the owner's handle is transferred through
/// the C interface. The subclass resolves a ticket and pins its own Rc.
pub struct MaterialPane(Rc<InspectorState>);

impl MaterialPane {
    /// # Safety
    /// The parent belongs to this editor thread and has a dialog font.
    pub(crate) unsafe fn attach(
        h: *mut c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Option<Self> {
        if !on_editor_thread() {
            return None;
        }
        let form = InspectorForm {
            material: true,
            ..Default::default()
        };
        let pane = Self(InspectorState::register(
            form,
            LentTrees::default(),
            Vec::new(),
            None,
        )?);
        let s = &pane.0;
        if !s.bind(Window::new(h)?) {
            return None;
        }
        let area = PreviewArea {
            x,
            y,
            width,
            height,
        };
        preview_controls(s, area);
        if s.closed.get() || s.pane.get().is_none() {
            return None;
        }
        Some(pane)
    }

    pub(crate) fn display(&self, material: PlanRef<'_>, image: PlanRef<'_>) {
        Self::show(&self.0, material, image);
    }

    pub(crate) fn dispatch(&self, h: *mut c_void, wp: u64) -> bool {
        Self::command(&self.0, h, wp)
    }

    fn show(s: &InspectorState, material: PlanRef<'_>, image: PlanRef<'_>) {
        if s.closed.get() {
            return;
        }
        let samples = Samples {
            material: material.duplicate(),
            image: image.duplicate(),
            maps: Default::default(),
        };
        let old = s.samples.replace(Rc::new(samples));
        std::mem::drop(old);
        s.redraw_pane();
    }

    fn command(s: &InspectorState, h: *mut c_void, wp: u64) -> bool {
        if h.is_null() || s.host() != Window::new(h) {
            return false;
        }
        let Some(_guard) = s.enter() else {
            return false;
        };
        preview_command(s, Command::decode(wp))
    }
}

impl Drop for MaterialPane {
    fn drop(&mut self) {
        self.0.close()
    }
}

/// # Safety
/// The dialog must be live on the editor thread. Release the returned
/// opaque handle once using dispose_sample on that same thread.
#[no_mangle]
pub unsafe extern "C" fn attach_sample(
    h: *mut c_void,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> *mut MaterialPane {
    // SAFETY: the caller vouches for the dialog.
    unsafe { MaterialPane::attach(h, x, y, width, height) }
        .map_or(null_mut(), |p| Box::into_raw(Box::new(p)))
}

/// # Safety
/// pane must be null or a live handle from attach_sample.
#[no_mangle]
pub unsafe extern "C" fn sample_command(h: *mut c_void, pane: *mut MaterialPane, wp: u64) -> bool {
    if pane.is_null() || !on_editor_thread() {
        return false;
    }
    // SAFETY: release the handle borrow before dispatch, which may dispose it.
    let state = Rc::clone(unsafe { &(*pane).0 });
    MaterialPane::command(&state, h, wp)
}

/// # Safety
/// The pane must be live on the calling editor thread. Each non-null
/// input is a readable tree for the duration of this call only.
#[no_mangle]
pub unsafe extern "C" fn show_sample(
    pane: *mut MaterialPane,
    material: *mut Json,
    image: *mut Json,
) {
    if pane.is_null() || !on_editor_thread() {
        return;
    }
    // SAFETY: the handle is live. Keep a reference of our own, because the
    // messages below may dispose the handle.
    let state = Rc::clone(unsafe { &(*pane).0 });
    // SAFETY: both trees are copied before the pane is notified.
    let (material, image) = unsafe { (PlanRef::from_raw(material), PlanRef::from_raw(image)) };
    MaterialPane::show(&state, material, image);
}

/// # Safety
/// pane must be null or an owned handle returned by attach_sample on this
/// thread. Call once. In-flight callbacks keep their own data alive.
#[no_mangle]
pub unsafe extern "C" fn dispose_sample(pane: *mut MaterialPane) {
    if !pane.is_null() && on_editor_thread() {
        // SAFETY: ownership was transferred by Box::into_raw.
        std::mem::drop(unsafe { Box::from_raw(pane) });
    }
}

/// The controls that a help message has to explain.
#[derive(Clone, Copy, Default)]
struct HelpTopics {
    numbers: bool,
    batch: bool,
    orbit: bool,
}

/// The caller's own help, or a note about settings saved as defaults.
fn help_topic<'a>(title: &[u16], help: Option<&'a [u16]>) -> Option<&'a [u16]> {
    let defaults = wide_content(wide_str!("Defaults"));
    help.or_else(|| {
        title
            .windows(defaults.len())
            .any(|part| part == defaults)
            .then_some(wide_str!(
                "These settings are saved with the plan and apply to new objects."
            ))
    })
}

fn help_text(topic: Option<&[u16]>, topics: HelpTopics) -> Vec<u16> {
    let when = |shown: bool, text: &'static [u16]| if shown { text } else { &[] };
    let parts = [
        topic.unwrap_or(&[]),
        when(topic.is_some(), wide_str!("\n\n")),
        wide_str!("Search by field or panel name. Use Ctrl+Tab or Ctrl+F6 to change panels. Hold Shift to go back. Drag the dividers to adjust the column widths."),
        when(topics.numbers, wide_str!("\n\nNumber style changes the display of distances and angles for this session. A length can include a calculation, such as 36 in + 6 in. Use spaces around a division sign.")),
        when(topics.batch, wide_str!("\n\nNo Change leaves each selected item as it was. Type N in a value field to restore No Change. A filled checkbox indicates that the selections differ.")),
        when(topics.orbit, wide_str!("\n\nDrag in the 3D preview to orbit. Use the mouse wheel to zoom and Fit to reset the view.")),
        wide_str!("\n\nChoose OK to keep your edits or Cancel to discard them."),
    ];
    joined_text(&parts, 2048)
}

fn settings_help(s: &InspectorState, dialog: Window) {
    let name = wide_content(&s.form.title);
    let title = joined_text(&[wide_str!("Help for "), &name[..name.len().min(280)]], 320);
    let style = dialog.child(14).map_or(0, Window::style);
    let topics = HelpTopics {
        numbers: style & 268435456 != 0,
        batch: s.lent.get().batch(),
        orbit: s.pane.get().is_some() && s.form.diagram.is_none(),
    };
    let topic = help_topic(name, s.form.help.as_deref());
    dialog.explain(&help_text(topic, topics), &title);
}

/// Swap the red and blue of a color between Windows and web notation.
fn swap_red_blue(color: u32) -> u32 {
    ((color >> 16) & 0xff) | (color & 0xff00) | ((color & 0xff) << 16)
}

/// The color that a picker starts with, for a field with this text.
fn color_seed(text: &[u16]) -> u32 {
    let digits = match wide_content(text) {
        [hash, digits @ ..] if *hash == u16::from(b'#') && digits.len() == 6 => digits,
        _ => return 0,
    };
    let rgb = digits
        .iter()
        .map_while(|&unit| char::from_u32(unit.into())?.to_digit(16))
        .fold(0, |rgb, digit| (rgb << 4) | digit);
    swap_red_blue(rgb)
}

fn color_text(color: u32) -> Vec<u16> {
    let text = format!("#{:06X}", swap_red_blue(color));
    text.encode_utf16().chain([0]).collect()
}

/// Choose a color for the field next to the button.
fn pick_color(s: &InspectorState, dialog: Window, slot: i32) {
    let text = s.input(slot).map_or([0; 32], Window::text::<32>);
    let Some(color) = dialog.choose_color(color_seed(&text)) else {
        return;
    };
    // The picker can outlive this dialog.
    if let Some(input) = s.input(slot) {
        input.set_text(&color_text(color));
        input.ask(Ask::MarkText(true));
    }
}

/// Collect the page without stopping at a value that is still being typed.
fn refresh_quietly(s: &InspectorState) {
    let _quiet = TemporaryCell::new(&s.quiet, true);
    if collect_fields(s) {
        update_preview(s);
    }
}

/// A button on the page is an edit that lasts for one callback.
fn run_action(s: &InspectorState, path: &CStr) {
    s.changes.borrow_mut().edit().set_flag(path, true);
    let ok = collect_fields(s);
    s.changes.borrow_mut().edit().unset(path);
    if !ok {
        return;
    }
    if s.form.material {
        s.clear_samples();
        update_texture_fields(s);
        page_list(s);
    }
    update_preview(s);
}

/// Show roof pitches in the other notation, after reading them in this one.
fn change_pitch_units(s: &InspectorState, slot: i32) {
    let id = FIELD_ID + slot;
    let degrees = s.check(id) == 1;
    if collect_fields(s) {
        s.pitch_degrees.set(degrees);
        show_page(s, s.page.get());
        if let Some(input) = s.control(id) {
            input.focus();
        }
        return;
    }
    let degrees = s.pitch_degrees.get();
    if let Some(input) = s.control(id) {
        input.ask(Ask::SetCheck(u64::from(degrees)));
    }
    if let Some(original) = usize::try_from(slot).ok().and_then(|i| s.original.get(i)) {
        original.set(i32::from(degrees));
    }
    let mut changes = s.changes.borrow_mut();
    changes.edit().set_flag(c"roofPitchDegrees", degrees);
}

/// Open the selected page. Go back to the current one if it has an error.
fn choose_page(s: &InspectorState, dialog: Window) {
    if collect_fields(s) {
        show_page(s, list_index(dialog));
        return;
    }
    let Some(list) = dialog.child(11).filter(|_| !s.closed.get()) else {
        return;
    };
    let count = list.ask(Ask::RowCount) as i32;
    let page = i64::from(s.page.get());
    for row in (0..count).filter(|&row| list.ask(Ask::RowTag(row)) == page) {
        list.ask(Ask::SelectRow(row));
    }
}

/// How the inspector follows a notification from one of its fields.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Follow {
    Never,
    /// Wait until the typing stops.
    Soon,
    Now,
}

impl Follow {
    /// The events are a click, a new selection, a change of the text and
    /// the loss of the focus.
    fn decode(event: i32, material: bool, callback: bool, pane: bool, room: bool) -> Self {
        let immediate = matches!(event, 0 | 1) || (material && event == 512);
        let delayed = matches!(event, 0 | 1 | 768) || (event == 512 && (room || material));
        if (material || callback) && immediate {
            Self::Now
        } else if (pane || callback) && delayed {
            Self::Soon
        } else {
            Self::Never
        }
    }
}

/// Handle a notification of a field on the page. None leaves the command
/// to the controls that every page has.
fn field_command(s: &InspectorState, dialog: Window, slot: i32, event: i32) -> Option<i64> {
    if event == 0 {
        let Some(f) = s.visible(slot) else {
            return Some(0);
        };
        if f.kind == ACTION_FIELD {
            run_action(s, &f.path);
            return Some(1);
        }
        if *f.path == *c"roofPitchDegrees" {
            change_pitch_units(s, slot);
            return Some(1);
        }
    }
    let (callback, pane) = (s.form.on_edit.is_some(), s.pane.get().is_some());
    let room = s.preview_view().room.valid;
    match Follow::decode(event, s.form.material, callback, pane, room) {
        Follow::Now => {
            refresh_quietly(s);
            return Some(1);
        }
        Follow::Soon => dialog.start_timer(PREVIEW_TIMER, 170),
        Follow::Never => {}
    }
    // Select "No Change" when a field is entered, so that typing replaces it.
    let lent = s.lent.get();
    if lent.batch() && event == 256 {
        let Some(f) = s.visible(slot) else {
            return Some(0);
        };
        if let Some(input) = s.input(slot).filter(|_| lent.varies(&f.path)) {
            if input.ask(Ask::TextChanged) == 0 {
                input.ask(Ask::SelectText);
            }
        }
    }
    None
}

fn settings_command(s: &InspectorState, dialog: Window, command: Command) -> i64 {
    let Command { id, event } = command;
    if let Some(slot) = s.slot_of(id, FIELD_ID) {
        return field_command(s, dialog, slot, event).unwrap_or(0);
    }
    match (id, event) {
        (9, _) => settings_help(s, dialog),
        (2, _) => dialog.end(0),
        (1, _) => {
            if collect_fields(s) {
                dialog.end(1);
            }
        }
        (14, 0) => {
            if collect_fields(s) {
                number_style(dialog);
                show_page(s, s.page.get());
            }
        }
        (10, 768) => filter_pages(s),
        (11, 1) => choose_page(s, dialog),
        _ => {
            let picker = s.slot_of(id, SWATCH_ID).filter(|_| event == 0);
            if let Some(slot) = picker {
                pick_color(s, dialog, slot);
            } else if !preview_command(s, command) {
                return 0;
            }
        }
    }
    1
}

/// Fill a new dialog before it is shown.
fn open_settings(s: &InspectorState, dialog: Window) {
    dialog.set_text(&s.form.title);
    if let Some(search) = dialog.child(10) {
        search.put(Put::Hint, wide_str!("Search settings"));
        search.ask(Ask::LimitText(255));
        search.hook(Hook::SearchKeys);
    }
    s.pitch_degrees.set(drawing_pitch_degrees());
    let measured = s.fields.borrow().iter().any(|f| {
        matches!(
            f.kind,
            DISTANCE | POSITIVE | DEGREES | ANGLE_VALUE | ROOF_PITCH
        )
    });
    if let Some(style) = dialog.child(14) {
        style.show(measured);
    }
    filter_pages(s);
    if s.closed.get() {
        return;
    }
    if s.schema.is_some() || s.form.material || s.form.diagram.is_some() {
        setup_preview(s);
    }
    setup_columns(s);
    focus_field(s);
}

/// Whether the open drawing gives roof pitches as angles.
fn drawing_pitch_degrees() -> bool {
    // SAFETY: plan() is null or the live drawing of this thread. Reading a
    // setting from it here cannot run other code.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    drawing.settings().flag(c"roofPitchDegrees")
}

fn settings_proc(window: DialogWindow<'_>, s: &InspectorState, message: &Message<'_>) -> i64 {
    let event = message.event();
    if event == Event::Destroyed {
        s.close();
        return 0;
    }
    let dialog = message.window().filter(|_| window.is_live());
    let Some(dialog) = dialog.filter(|_| !s.closed.get()) else {
        return 0;
    };
    if event == Event::Open {
        if s.bind(dialog) {
            if let Some(_dispatch) = s.enter() {
                open_settings(s, dialog);
            }
        }
        return 0;
    }
    if message.fit(s.columns.get().frame) {
        if event == Event::Resized {
            arrange_columns(s);
        }
        return 1;
    }
    if !matches!(event, Event::Command(_) | Event::Timer(_)) {
        return 0;
    }
    let Some(_dispatch) = s.enter() else {
        return 0;
    };
    let follows = s.pane.get().is_some() || s.form.on_edit.is_some();
    match event {
        Event::Timer(id) if id == PREVIEW_TIMER as u64 && follows => {
            dialog.stop_timer(PREVIEW_TIMER);
            refresh_quietly(s);
            1
        }
        Event::Command(command) if !s.updating.get() => settings_command(s, dialog, command),
        _ => 0,
    }
}

fn apply_changes(mut target: PlanEdit<'_>, changes: PlanRef<'_>, mixed: bool) {
    for change in changes.children() {
        let Some(path) = change.key() else { continue };
        if mixed {
            target.copy_value(path, change);
        } else {
            target.copy_property(path, change);
        }
    }
}

/// # Safety
/// For counts in 1..=i32::MAX - MAX_TEXTURE_FIELDS, a non-null fields
/// pointer must describe a consecutive, initialized table which
/// stays readable and unchanged for the duration of this borrow.
pub(crate) unsafe fn inspector_rows(ui: &Inspector) -> Option<&[Setting]> {
    if ui.target.is_null() || ui.fields.is_null() || ui.count <= 0 {
        return None;
    }
    ui.count.checked_add(MAX_TEXTURE_FIELDS)?;
    // SAFETY: the Windows ABI lends count records. The table is borrowed
    // only until we have a private copy or finish a synchronous visit.
    let rows = unsafe { std::slice::from_raw_parts(ui.fields, ui.count as usize) };
    rows.iter()
        .all(|f| !f.page.is_null() && !f.path.is_null())
        .then_some(rows)
}

/// The fields that the preview of a single dialog can change, if it has one.
///
/// # Safety
/// The description is being inspected, so its trees are readable.
unsafe fn preview_fields(ui: &Inspector) -> Option<json::Owned> {
    if ui.material || ui.diagram.is_some() || selection_count() == 0 {
        return None;
    }
    if ui.preview_fields.is_null() {
        // SAFETY: the current editor owns the active selection.
        Some(unsafe { selected_fields() })
    } else {
        // SAFETY: the caller lends this table, which is copied here.
        unsafe { PlanRef::from_raw(ui.preview_fields) }.duplicate()
    }
}

/// Whether dialogs open on the page that was used last.
fn remembers_panels() -> bool {
    if !editor_available() {
        return false;
    }
    // SAFETY: the preferences are null or live on this thread. Reading a
    // flag from them cannot run other code.
    unsafe { PlanRef::from_raw(app().prefs.get()) }.flag(c"dialogLastPanel")
}

/// The page that a dialog with this title showed last.
fn saved_panel(title: &[u16]) -> Option<Vec<u16>> {
    let mut panel = [0u16; 256];
    write_wide(&mut panel, &DialogMemory::load(title).panel);
    (panel[0] != 0).then(|| chooser_caption(&panel))
}

fn remember_panel(title: &[u16], page: &[u16]) {
    let page = String::from_utf16_lossy(wide_content(page));
    if let Some(name) = CString::new(page).ok().filter(|name| !name.is_empty()) {
        remember_detail(title, c"panel", json::Owned::text(&name));
    }
}

/// Show the dialog of a new session until it closes, and store its changes
/// if they were accepted. Nothing that the caller lent is kept afterwards.
fn run_settings(s: Rc<InspectorState>, owner: *mut c_void) -> bool {
    let session = ModalSession(s.clone());
    if s.form.material {
        update_texture_fields(&s);
    }
    let state = s.clone();
    let handler = move |window: DialogWindow<'_>, msg, wp, lp| {
        let dispatch = ();
        // SAFETY: the dialog host passes on the message that Windows is
        // dispatching to this window, with its own arguments.
        let message = unsafe { Message::borrow(&dispatch, window.handle, msg, wp, lp) };
        settings_proc(window, &state, &message)
    };
    // SAFETY: Windows looks the owner up by its handle, and refuses to open
    // a dialog for one that has closed. Resource 207 has the controls that
    // the handler expects. The handler owns its share of the session.
    let ok = unsafe { run_dialog(owner, 207, handler) } == 1;
    s.close();
    if ok {
        // Apply a private, independent edit set while the caller still
        // grants exclusive use of the target.
        s.lent.get().apply(s.changes.borrow().view());
    }
    std::mem::drop(session);
    ok
}

/// # Safety
/// The caller lends the descriptor, its strings, working tree and choice
/// lists for the entire synchronous call. A callback may set validation_error
/// or edit the supplied changes. It must not release these inputs or retain
/// the temporary changes after the dialog returns.
#[no_mangle]
pub unsafe extern "C" fn inspect_settings(options: *mut Inspector) -> bool {
    if options.is_null() {
        return false;
    }
    // SAFETY: snapshot the descriptor. Never borrow through a native edit
    // callback which may write its validation result back to the original.
    let ui = unsafe { options.read() };
    // SAFETY: the caller lends the field table that the descriptor names.
    let Some(rows) = (unsafe { inspector_rows(&ui) }) else {
        return false;
    };
    if visiting_specs() {
        // SAFETY: a batch edit is synchronous and does not open Windows.
        return unsafe { visit_settings(&ui, rows) };
    }
    if !on_editor_thread() {
        return false;
    }
    let _guard = EditorGuard::enter();
    // SAFETY: each string is null or terminated, and is copied here. The
    // choice lists and trees stay lent until this call returns. The session
    // forgets them before that.
    let (rows, lent, title, help, initial_page) = unsafe {
        let copy = |text: *mut u16| (!text.is_null()).then(|| chooser_caption(wide_units(text)));
        (
            rows.iter().map(|f| FieldRow::lend(f)).collect::<Vec<_>>(),
            LentTrees::lend(&ui, options),
            copy(ui.title).unwrap_or_else(|| vec![0]),
            copy(ui.help),
            copy(ui.initial_page),
        )
    };
    let remember = remembers_panels();
    let form = InspectorForm {
        modal: true,
        initial_page: match initial_page {
            None if remember => saved_panel(&title),
            page => page,
        },
        title,
        help,
        material: ui.material,
        diagram: ui.diagram,
        on_edit: ui.on_edit,
        context: ui.context,
    };
    let editor = app();
    let preview = editor.spec_edit.get();
    let _restore = TemporaryCell::new(&editor.spec_edit, false);
    let schema = if preview {
        // SAFETY: the caller lends the description for this whole call.
        unsafe { preview_fields(&ui) }
    } else {
        None
    };
    let Some(s) = InspectorState::register(form, lent, rows, schema) else {
        return false;
    };
    let owner = if ui.owner.is_null() {
        editor.main.get()
    } else {
        ui.owner
    };
    let ok = run_settings(s.clone(), owner);
    if remember {
        remember_panel(&s.form.title, &s.active_page.borrow());
    }
    ok
}

#[cfg(test)]
mod inspector_session_tests {
    use super::*;

    fn session(fields: Vec<FieldRow>) -> Rc<InspectorState> {
        let form = InspectorForm {
            modal: true,
            ..Default::default()
        };
        InspectorState::register(form, LentTrees::default(), fields, None).unwrap()
    }

    /// No window has this address, so every call on it fails harmlessly.
    fn fake_window() -> Window {
        Window::new(std::ptr::dangling_mut::<u8>().cast()).unwrap()
    }

    #[test]
    fn closed_child_tickets_do_not_cross_threads_or_follow_reused_handles() {
        let h = fake_window();
        let session = session(vec![]);
        assert!(session.bind(h));
        let ticket = session.ticket;
        let pinned = InspectorState::for_child(ticket, Some(h)).unwrap();
        let weak = Rc::downgrade(&session);
        assert!(InspectorState::for_child(ticket, None).is_none());
        std::thread::spawn(move || {
            assert!(InspectorState::for_child(ticket, Some(fake_window())).is_none());
        })
        .join()
        .unwrap();
        session.close();
        session.close();
        assert!(!session.bind(h));
        std::mem::drop(session);
        let newer = self::session(vec![]);
        assert!(newer.bind(h));
        assert!(InspectorState::for_child(ticket, Some(h)).is_none());
        assert!(Rc::ptr_eq(
            &newer,
            &InspectorState::for_host(h.raw()).unwrap()
        ));
        assert!(pinned.enter().is_none());
        assert!(weak.upgrade().is_some());
        std::mem::drop(pinned);
        assert!(weak.upgrade().is_none());
        std::mem::drop(newer);
        assert!(InspectorState::for_host(h.raw()).is_none());
    }

    #[test]
    fn dependent_updates_are_allowed_while_recursive_commands_are_blocked() {
        let field = FieldRow {
            page: wide_str!("Light").as_slice().into(),
            path: c"lumens".into(),
            label: wide_str!("Output").as_slice().into(),
            kind: POSITIVE,
            initial: 1500.,
            min: 0.,
            max: 200000.,
            choices: LentChoices::default(),
        };
        let s = session(vec![field.clone()]);
        assert!(s.bind(fake_window()));
        let h = fake_window().raw();
        s.shown.borrow_mut().push(field);
        s.page.set(0);
        {
            let _guard = s.enter().unwrap();
            assert!(s.enter().is_none());
            inspector_number_default(h, c"lumens", 2866., Some(400000.));
            assert_eq!(inspector_initial(h, c"lumens"), Some(2866.));
            assert_eq!(s.visible(0).unwrap().initial, 2866.);
            assert_eq!(s.visible(0).unwrap().max, 400000.);
            assert!(s.visible(-1).is_none());
            assert!(s.visible(1).is_none());
            assert!(s.visible(i32::MAX).is_none());
        }
        assert!(s.enter().is_some());
        {
            let _drawing = TemporaryCell::new(&s.painting, true);
            assert!(s.enter().is_none());
        }
        assert!(s.enter().is_some());
        let _drawing = s.preview.borrow_mut();
        assert!(s.enter().is_none());
    }

    #[test]
    fn section_preview_resolves_heights_using_the_actual_room_and_page() {
        let page = wide_content(wide_str!("Ceiling"));
        assert!(section_page(page));
        assert!(!section_page(&page_title(page, 2)));
        let room =
            json::Owned::from_bytes(br#"{"ceiling":{"height":96,"type":"cathedral"}}"#).unwrap();
        let mut edits = json::Owned::from_bytes(
            br#"{"_floorElevation":100,"_rough":90,"_finished":88,"_ceilingElevation":190}"#,
        )
        .unwrap();
        let d = RoomSection {
            base: 100.,
            floor: 2.,
            floor_finish: 0.75,
            ceiling: 90.,
            finish: 0.5,
            ..RoomSection::default()
        };
        set_room_heights(edits.edit(), room.view().field(c"ceiling"), d);
        assert_eq!(edits.view().count(), 2);
        assert_eq!(edits.view().num(c"structure.floorOffset"), 2.);
        assert_eq!(edits.view().num(c"ceiling.height"), 96.);
        assert_eq!(room_toggle(c"_flat", room.view()), Some(false));
        assert_eq!(section_length(c"_rough", d), Some(88.75));
        assert_eq!(section_length(c"_finished", d), Some(87.5));
        assert_eq!(section_length(c"_ceilingElevation", d), Some(190.));
        assert_eq!(section_length(c"_floorElevation", d), Some(102.));
    }

    #[test]
    fn changing_a_material_keeps_the_active_paint_source_alive() {
        let s =
            InspectorState::register(Default::default(), Default::default(), vec![], None).unwrap();
        let mut m = json::Owned::empty_object();
        let mut photo = json::Owned::empty_object();
        m.edit().set_text(c"texture", c"asset:red");
        photo.edit().set_text(c"id", c"red");
        MaterialPane::show(&s, m.view(), photo.view());
        let painting = s.samples.borrow().clone();
        m.edit().set_text(c"texture", c"asset:blue");
        photo.edit().set_text(c"id", c"blue");
        MaterialPane::show(&s, m.view(), photo.view());
        assert_eq!(
            s.samples.borrow().image.as_ref().unwrap().view().id(),
            c"blue"
        );
        std::mem::drop((s, m, photo));
        assert_eq!(
            painting.material.as_ref().unwrap().view().text(c"texture"),
            c"asset:red"
        );
        assert_eq!(painting.image.as_ref().unwrap().view().id(), c"red");
    }

    #[test]
    fn nested_paths_and_mixed_edits_use_their_original_key_semantics() {
        let mut changes = json::Owned::empty_object();
        changes.edit().set_number(c"ceiling.height", 102.);
        changes.edit().set_number(c"_rough", 120.);
        changes.edit().set_number(c"_floorElevation", 8.);
        record_room_change(changes.edit(), c"ceiling.height");
        assert!(changes.view().field(c"_rough").is_null());
        assert_eq!(changes.view().num(c"_floorElevation"), 8.);
        let mut single = json::Owned::empty_object();
        let mut mixed = json::Owned::empty_object();
        apply_changes(single.edit(), changes.view(), false);
        apply_changes(mixed.edit(), changes.view(), true);
        assert_eq!(single.view().field(c"ceiling").num(c"height"), 102.);
        assert!(single.view().field(c"ceiling.height").is_null());
        assert_eq!(mixed.view().num(c"ceiling.height"), 102.);
        assert!(mixed.view().field(c"ceiling").is_null());
    }

    #[test]
    fn saved_panel_titles_fit_without_splitting_a_surrogate_pair() {
        let title: Vec<_> = format!("{}🙂", "A".repeat(254)).encode_utf16().collect();
        let clipped = page_title(&title, 1);
        assert_eq!(clipped.len(), 255);
        assert_eq!(clipped.last(), Some(&0));
        assert!(String::from_utf16(&clipped).is_ok());
        let name: Vec<_> = "Details".encode_utf16().collect();
        assert_eq!(page_title(&name, 2), wide_str!("Details (2)"));
    }
}

#[cfg(test)]
mod prompt_tests {
    use super::*;

    #[test]
    fn only_a_live_enabled_item_can_be_returned_from_a_chooser() {
        let mut source = json::Owned::from_bytes(
            br#"[{"label":"Available","hint":"One"},{"label":"Disabled","disabled":true}]"#,
        )
        .unwrap();
        let prompt = ChoicePrompt::read(wide_str!("Pick"), source.view(), 0, wide_str!("Run"));
        source.edit().remove(0);
        std::mem::drop(source);
        let rows = &prompt.entries;
        assert_eq!(
            &*ListChoice::at(rows, 0).unwrap().title,
            wide_str!("Available")
        );
        assert_eq!(&*ListChoice::at(rows, 0).unwrap().hint, wide_str!("One"));
        assert_eq!(ListChoice::chosen(rows, 1), 0);
        for value in [i64::MIN, -1, 0, 2, 3, i64::MAX] {
            assert_eq!(ListChoice::chosen(rows, value), -1);
        }
        assert!(ListChoice::at(rows, -1).is_none());
    }

    #[test]
    fn the_native_filter_sees_empty_rows_and_a_terminated_query() {
        unsafe extern "C" fn filter(rows: *mut Json, query: *mut u16) {
            // SAFETY: only invoked below with a private empty array.
            unsafe {
                if count(rows) == 0 && wide_units(query) == [65, 66] {
                    list_row(rows, c"Found".as_ptr().cast_mut(), null_mut());
                }
            }
        }
        let mut rows = json::Owned::from_bytes(br#"[{"label":"Old"}]"#).unwrap();
        // SAFETY: the callback only appends to this local array, which is
        // not used again before the source has been dropped.
        let source = unsafe { native_rows::NativeRows::lend(rows.as_mut_ptr(), filter) };
        let found = source.rebuild_choices(&[65, 66, 0, 67]);
        assert_eq!(found.len(), 1);
        assert_eq!(&*found[0].title, wide_str!("Found"));
        assert!(source.rebuild_choices(&[65]).is_empty());
        assert_eq!(source.rebuild_choices(&[65, 66]).len(), 1);
        std::mem::drop(source);
        assert_eq!(rows.view().count(), 1);
        assert_eq!(rows.view().at(0).text(c"label"), c"Found");
    }
}

/// A modal inspector can dispatch another inspector before returning. Only
/// a number crosses the native boundary. Each callback pins its own state
/// and releases the registry borrow before it can send a window message.
mod contexts {
    use std::{
        any::Any,
        cell::RefCell,
        collections::HashMap,
        ffi::c_void,
        marker::PhantomData,
        rc::Rc,
        sync::atomic::{AtomicUsize, Ordering},
    };

    thread_local! {
        static LIVE:RefCell<HashMap<usize,Rc<dyn Any>>>=RefCell::new(HashMap::new());
    }
    static NEXT: AtomicUsize = AtomicUsize::new(1);

    pub(crate) struct InspectorContext<T: 'static> {
        ticket: usize,
        local: PhantomData<Rc<T>>,
    }

    impl<T: 'static> InspectorContext<T> {
        pub(crate) fn register(state: Rc<T>) -> Option<Self> {
            if !crate::on_editor_thread() {
                return None;
            }
            let ticket = NEXT
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .ok()?;
            LIVE.with_borrow_mut(|entries| entries.insert(ticket, state));
            Some(Self {
                ticket,
                local: PhantomData,
            })
        }
        pub(crate) fn token(&self) -> *mut c_void {
            std::ptr::without_provenance_mut(self.ticket)
        }
        pub(crate) fn lookup(token: *mut c_void) -> Option<Rc<T>> {
            if !crate::on_editor_thread() {
                return None;
            }
            LIVE.with_borrow(|entries| entries.get(&token.addr()).cloned())?
                .downcast()
                .ok()
        }
    }

    impl<T: 'static> Drop for InspectorContext<T> {
        fn drop(&mut self) {
            // State destruction may itself close a nested editor.
            let removed = LIVE.with_borrow_mut(|entries| entries.remove(&self.ticket));
            drop(removed);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn nested_inspectors_pin_only_live_contexts_of_the_right_type() {
            crate::with_test_editor(|| {
                let outer = InspectorContext::register(Rc::new(String::from("outer"))).unwrap();
                let token = outer.token();
                let active = InspectorContext::<String>::lookup(token).unwrap();
                let nested = InspectorContext::register(Rc::new(String::from("inner"))).unwrap();
                assert_ne!(token, nested.token());
                assert!(InspectorContext::<u8>::lookup(token).is_none());
                drop(outer);
                assert!(InspectorContext::<String>::lookup(token).is_none());
                assert_eq!(active.as_str(), "outer");
                assert_eq!(
                    InspectorContext::<String>::lookup(nested.token())
                        .unwrap()
                        .as_str(),
                    "inner"
                );
                let id = nested.token().addr();
                std::thread::spawn(move || {
                    crate::with_test_editor(|| {
                        let _other = InspectorContext::register(Rc::new(String::new())).unwrap();
                        assert!(InspectorContext::<String>::lookup(
                            std::ptr::without_provenance_mut(id)
                        )
                        .is_none());
                    })
                })
                .join()
                .unwrap();
            });
        }
    }
}

pub(crate) use contexts::InspectorContext;

/// Keep all inspector labels, paths and choice data in Rust storage until
/// the synchronous inspector returns. Growing the field list does not
/// invalidate a native descriptor because those are made only at dispatch.
#[derive(Default)]
pub(crate) struct InspectorFields(Vec<InspectorField>);

/// Choice rows whose root stays fixed while a modal action adds an item.
/// The descriptor and the registered callback each keep an owner. Only
/// the callback appends, after returning from any nested file dialogs.
#[derive(Clone)]
pub(crate) struct InspectorChoices(Rc<RefCell<json::Owned>>);

pub(crate) fn named_choice(id: &CStr, label: &CStr) -> json::Owned {
    let mut row = json::Owned::empty_object();
    row.edit().set_text(c"label", label);
    row.edit().set_text(c"id", id);
    row
}

impl InspectorChoices {
    pub(crate) fn new(items: json::Owned) -> Self {
        Self(Rc::new(RefCell::new(items)))
    }

    pub(crate) fn include(&self, id: &CStr, label: &CStr) -> bool {
        let Ok(mut items) = self.0.try_borrow_mut() else {
            return false;
        };
        if !items.view().find_id(id).is_null() {
            return true;
        }
        items.edit().append_owned(named_choice(id, label))
    }

    /// Replace the temporary image choice without invalidating the
    /// inspector's list root or disturbing the order of existing items.
    pub(crate) fn replace_choice(&self, remove: Option<&CStr>, id: &CStr, label: &CStr) -> bool {
        let Ok(mut items) = self.0.try_borrow_mut() else {
            return false;
        };
        if items.view().kind() != ARRAY {
            return false;
        }
        if let Some(old) = remove {
            items.edit().retain_rows(|item| !item.is(c"id", old));
        }
        items.edit().append_owned(named_choice(id, label))
    }

    pub(crate) fn find<R>(&self, id: &CStr, read: impl FnOnce(PlanRef<'_>) -> R) -> Option<R> {
        let items = self.0.try_borrow().ok()?;
        Some(read(items.view().find_id(id)))
    }

    /// Keep the list root that the modal inspector knows. No old item
    /// view can be live during the swap.
    pub(crate) fn replace_entries(&self, items: json::Owned) -> bool {
        let Ok(mut rows) = self.0.try_borrow_mut() else {
            return false;
        };
        if items.view().kind() != ARRAY {
            return false;
        }
        let ok = rows.edit().replace_contents(items);
        ok
    }

    pub(crate) fn root(&self) -> *mut Json {
        self.0.borrow_mut().as_mut_ptr()
    }
}

pub(crate) struct InspectorField {
    page: Vec<u16>,
    key: CString,
    label: Vec<u16>,
    kind: i32,
    initial: f64,
    min: f64,
    max: f64,
    options: Option<CString>,
    choices: Option<InspectorChoices>,
}

impl InspectorField {
    pub(crate) fn range(&mut self, initial: f64, min: f64, max: f64) -> &mut Self {
        self.initial = initial;
        self.min = min;
        self.max = max;
        self
    }
    pub(crate) fn initial(&mut self, initial: f64) -> &mut Self {
        self.initial = initial;
        self
    }
    pub(crate) fn options(&mut self, text: &CStr) -> &mut Self {
        self.options = Some(text.to_owned());
        self
    }
    pub(crate) fn items(&mut self, items: json::Owned) -> &mut Self {
        self.choices = Some(InspectorChoices::new(items));
        self
    }
    pub(crate) fn shared_items(&mut self, items: &InspectorChoices) -> &mut Self {
        self.choices = Some(items.clone());
        self
    }
    fn descriptor(&mut self) -> Setting {
        Setting {
            page: self.page.as_mut_ptr(),
            path: self.key.as_ptr().cast_mut(),
            label: self.label.as_mut_ptr(),
            type_: self.kind,
            initial: self.initial,
            min: self.min,
            max: self.max,
            options: self
                .options
                .as_ref()
                .map_or(null_mut(), |s| s.as_ptr().cast_mut()),
            items: self
                .choices
                .as_ref()
                .map_or(null_mut(), InspectorChoices::root),
        }
    }
}

impl InspectorFields {
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&CStr) -> bool) {
        self.0.retain(|field| keep(&field.key));
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &CStr> {
        self.0.iter().map(|field| field.key.as_c_str())
    }

    pub(crate) fn surface_slots(&mut self, choices: &InspectorChoices) -> Vec<CString> {
        self.0
            .iter_mut()
            .filter_map(|field| {
                let slot = finish_slot(field.kind, &field.key)?.to_owned();
                field.shared_items(choices);
                Some(slot)
            })
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn entry(&self, index: usize) -> Option<(&CStr, &[u16], i32, i32)> {
        let field = self.0.get(index)?;
        let count = field
            .choices
            .as_ref()
            .map_or(0, |list| list.0.borrow().view().count());
        Some((&field.key, &field.label, field.kind, count))
    }

    pub(crate) fn add(
        &mut self,
        page: &[u16],
        key: &CStr,
        label: &[u16],
        kind: i32,
    ) -> &mut InspectorField {
        self.0.push(InspectorField {
            page: chooser_caption(page),
            key: key.to_owned(),
            label: chooser_caption(label),
            kind,
            initial: 0.,
            min: 0.,
            max: 0.,
            options: None,
            choices: None,
        });
        self.0.last_mut().unwrap()
    }

    /// # Safety
    /// Run on the editor thread. Use the inspector's supported field kinds
    /// and lend only a private draft inaccessible to other callbacks.
    pub(crate) unsafe fn edit(&mut self, title: &[u16], draft: &mut json::Owned) -> bool {
        // SAFETY: the caller lends a private draft on the editor thread. The
        // default options have no addresses.
        unsafe { self.edit_using(title, draft, Inspector::default()) }
    }

    /// # Safety
    /// Same requirements as edit. The optional owner, defaults and callback
    /// context must remain valid until the modal dispatcher has returned.
    pub(crate) unsafe fn edit_using(
        &mut self,
        title: &[u16],
        draft: &mut json::Owned,
        options: Inspector,
    ) -> bool {
        // SAFETY: the draft stays allocated and exclusively borrowed until
        // the inspector returns. The caller vouches for the options.
        unsafe { self.inspect_live(title, draft.as_mut_ptr(), options) }
    }

    /// # Safety
    /// A live editor target must stay allocated until the inspector returns.
    /// Prevent replacement or teardown while callbacks are active. Release
    /// all views before dispatch and lend the other options as in edit_using.
    pub(crate) unsafe fn inspect_live(
        &mut self,
        title: &[u16],
        target: *mut Json,
        options: Inspector,
    ) -> bool {
        // SAFETY: the target, descriptors and borrowed options live for
        // the entire synchronous visit or modal inspector.
        self.with_descriptor(title, target, options, |ui| unsafe { inspect_settings(ui) })
    }

    /// Assemble the native table only for the duration of a synchronous
    /// visitor. The Rust fields own every choice list and string.
    pub(crate) fn with_descriptor(
        &mut self,
        title: &[u16],
        target: *mut Json,
        options: Inspector,
        visit: impl FnOnce(&mut Inspector) -> bool,
    ) -> bool {
        let mut title = chooser_caption(title);
        let mut fields: Vec<_> = self.0.iter_mut().map(InspectorField::descriptor).collect();
        let Ok(count) = i32::try_from(fields.len()) else {
            return false;
        };
        let mut ui = Inspector {
            title: title.as_mut_ptr(),
            target,
            fields: fields.as_mut_ptr(),
            count,
            ..options
        };
        visit(&mut ui)
    }
}

#[cfg(test)]
#[test]
fn inspector_fields_own_copied_text_and_choices_through_growth() {
    let mut fields = InspectorFields::default();
    let mut label = [65; 16];
    let mut choices = json::Owned::empty_array();
    choices.edit().append_owned(json::Owned::text(c"first"));
    fields
        .add(&label, c"name", &label, CHOICE)
        .items(choices)
        .options(c"old");
    label.fill(0);
    for _ in 0..100 {
        fields.add(&label, c"active", &label, CHECK_BOX);
    }
    let field = &fields.0[0];
    assert_eq!(field.label.len(), 17);
    assert_eq!(&field.page[..16], &[65; 16]);
    assert_eq!(field.label.last(), Some(&0));
    assert_eq!(field.options.as_deref(), Some(c"old"));
    assert_eq!(
        field
            .choices
            .as_ref()
            .unwrap()
            .0
            .borrow()
            .view()
            .at(0)
            .as_text(),
        c"first"
    );
}

#[test]
fn shared_choices_pin_the_same_list_through_growth_and_ignore_duplicate_ids() {
    let choices = InspectorChoices::new(json::Owned::empty_array());
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Plans"),
            c"template",
            wide_str!("Template"),
            CHOICE,
        )
        .shared_items(&choices);
    let first = fields.0[0].descriptor().items;
    assert!(!first.is_null());
    for i in 0..40 {
        let id = CString::new(i.to_string()).unwrap();
        assert!(choices.include(&id, c"Existing"));
        assert!(choices.include(&id, c"Ignored"));
    }
    let held = choices.0.borrow();
    assert_eq!(held.view().count(), 40);
    assert_eq!(held.view().at(37).text(c"label"), c"Existing");
    assert!(!choices.include(c"reentrant", c"Busy"));
    std::mem::drop(held);
    std::mem::drop(choices);
    assert_eq!(first, fields.0[0].descriptor().items);
    assert_eq!(
        fields.0[0]
            .choices
            .as_ref()
            .unwrap()
            .0
            .borrow()
            .view()
            .count(),
        40
    );
}

#[test]
fn inspector_updates_use_the_latest_pending_value_and_own_the_result() {
    let initial = json::Owned::from_bytes(br#"{"a":{"x":2,"y":4},"label":"original"}"#).unwrap();
    let changes = json::Owned::from_bytes(br#"{"a.x":7,"label":"pending"}"#).unwrap();
    let mut draft = edited_draft(initial.view(), changes.view()).unwrap();
    assert_eq!(draft.view().point(c"a").x, 7.);
    assert_eq!(draft.view().point(c"a").y, 4.);
    assert!(changed_value(initial.view(), changes.view(), draft.view(), c"a.x").is_none());
    draft.edit().field(c"a").set_number(c"x", 7.00000001);
    assert!(changed_value(initial.view(), changes.view(), draft.view(), c"a.x").is_none());
    draft.edit().field(c"a").set_number(c"x", 2.);
    let value = changed_value(initial.view(), changes.view(), draft.view(), c"a.x").unwrap();
    draft.edit().unset(c"a");
    assert_eq!(value.view().scalar_number(), 2.);
    assert_eq!(initial.view().point(c"a").x, 2.);
    assert_eq!(draft.view().text(c"label"), c"pending");
}

#[cfg(test)]
mod decoding_tests {
    use super::*;

    #[test]
    fn dialog_messages_are_read_from_the_documented_words() {
        let command = Command {
            id: 302,
            event: 768,
        };
        assert_eq!(Command::decode(302 | (768 << 16) | (9 << 32)), command);
        let event = Event::decode;
        assert_eq!(event(273, 302 | (768 << 16)), Event::Command(command));
        assert_eq!(event(272, 0), Event::Open);
        assert_eq!(event(5, 1), Event::Resized);
        assert_eq!(event(275, 36), Event::Timer(36));
        assert_eq!(event(130, 0), Event::Destroyed);
        // These lend an address, which decoding does not look at.
        for msg in [15, 36, 43, 78, 792] {
            assert_eq!(event(msg, u64::MAX), Event::Other);
        }
    }

    #[test]
    fn questions_to_a_control_carry_only_numbers() {
        assert_eq!(Ask::SelectText.parts(), (177, 0, -1));
        assert_eq!(Ask::SetFont(-7).parts(), (48, -7i64 as u64, 1));
        assert_eq!(Ask::Choose(-1).parts(), (334, u64::MAX, 0));
        assert_eq!(Ask::TagChoice(3, -2).parts(), (337, 3, -2));
        assert_eq!(Ask::TagRow(4, 18).parts(), (410, 4, 18));
        assert_eq!(Ask::MarkText(true).parts(), (185, 1, 0));
        assert_eq!(Ask::Redraw(false).parts(), (11, 0, 0));
    }

    #[test]
    fn mouse_positions_outside_the_window_keep_their_sign() {
        let at = i64::from(0x0005_fffeu32);
        assert_eq!(mouse_point(at), (-2, 5));
        assert_eq!(mouse_point(-1), (-1, -1));
        assert_eq!(mouse_point(0x7fff_8000), (-32768, 32767));
        assert_eq!(
            SashInput::decode((513, 0, at)),
            Some(SashInput::Press((-2, 5)))
        );
        assert_eq!(
            SashInput::decode((512, 1, at)),
            Some(SashInput::Drag((-2, 5)))
        );
        assert_eq!(SashInput::decode((514, 0, 0)), Some(SashInput::Release));
        for lost in [533, 31] {
            assert_eq!(SashInput::decode((lost, 0, 0)), Some(SashInput::Cancel));
        }
        assert_eq!(SashInput::decode((15, 0, 0)), None);
    }

    #[test]
    fn a_pane_prints_only_on_a_supplied_device() {
        let decode = |msg, wp| PaneInput::decode((msg, wp, 0));
        assert_eq!(decode(792, 0), None);
        assert_eq!(decode(792, 17), Some(PaneInput::Print));
        assert_eq!(decode(15, 0), Some(PaneInput::Paint));
        assert_eq!(decode(20, 17), Some(PaneInput::Erase));
        assert_eq!(decode(7, 0), decode(8, 0));
        assert_eq!(decode(135, 9), Some(PaneInput::Keys));
        assert_eq!(decode(522, 120 << 16), Some(PaneInput::Wheel(1.)));
        let back = u64::from(-240i16 as u16) << 16;
        assert_eq!(decode(522, back), Some(PaneInput::Wheel(-2.)));
        assert_eq!(decode(256, 36), Some(PaneInput::Key(36)));
        assert_eq!(decode(1024, 0), None);
    }

    #[test]
    fn page_keys_go_around_the_list_in_both_directions() {
        assert_eq!(PageKey::decode(135, 9), Some(PageKey::Claim));
        assert_eq!(PageKey::decode(256, 117), Some(PageKey::Turn));
        assert_eq!(PageKey::decode(256, 13), None);
        assert_eq!(PageKey::decode(257, 9), None);
        assert_eq!(next_row(2, 3, false), Some(0));
        assert_eq!(next_row(0, 3, true), Some(2));
        assert_eq!(next_row(1, 3, true), Some(0));
        assert_eq!(next_row(i32::MAX - 1, i32::MAX, true), Some(i32::MAX - 2));
        for (row, count) in [(-1, 3), (3, 3), (0, 1), (0, 0), (0, -1)] {
            assert_eq!(next_row(row, count, false), None);
        }
    }

    #[test]
    fn chooser_commands_and_list_keys_are_recognized() {
        let action = |id, event| ChooserAction::decode(Command { id, event });
        assert_eq!(action(10, 768), Some(ChooserAction::Filter));
        assert_eq!(action(10, 256), None);
        assert_eq!(action(11, 1), Some(ChooserAction::Describe));
        let accept = |button| Some(ChooserAction::Accept(button));
        assert_eq!(action(11, 2), accept(ChoiceButton::Primary));
        assert_eq!(action(1, 0), accept(ChoiceButton::Primary));
        assert_eq!(action(13, 0), accept(ChoiceButton::Left));
        assert_eq!(action(14, 0), accept(ChoiceButton::Right));
        assert_eq!(action(2, 1), Some(ChooserAction::Cancel));
        assert_eq!(action(3, 0), None);
        for key in [33, 34, 38, 40] {
            assert!(list_navigation(256, key));
            assert!(!list_navigation(257, key));
        }
        assert!(!list_navigation(256, 13));
    }

    #[test]
    fn a_field_is_followed_at_once_only_for_finishes_and_callbacks() {
        let follow = |event, material, callback, room| {
            Follow::decode(event, material, callback, material || room, room)
        };
        for event in [0, 1, 512] {
            assert_eq!(follow(event, true, false, false), Follow::Now);
            assert_eq!(follow(event, false, false, true), Follow::Soon);
        }
        assert_eq!(follow(1, false, true, false), Follow::Now);
        assert_eq!(follow(768, false, true, false), Follow::Soon);
        assert_eq!(follow(768, true, false, false), Follow::Soon);
        assert_eq!(follow(512, false, true, false), Follow::Never);
        assert_eq!(follow(0, false, false, false), Follow::Never);
        assert_eq!(follow(256, true, true, true), Follow::Never);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn edges(r: tagRECT) -> [i32; 4] {
        [r.left, r.top, r.right, r.bottom]
    }

    /// Two pixels for each unit, as on a larger dialog font.
    fn double(r: tagRECT) -> tagRECT {
        tagRECT {
            left: r.left * 2,
            top: r.top * 2,
            right: r.right * 2,
            bottom: r.bottom * 2,
        }
    }

    #[test]
    fn field_rows_share_the_extra_width_of_their_column() {
        let columns = InspectorColumns {
            left: 10,
            extra: 30,
            ..Default::default()
        };
        let at = field_bounds(double, &columns, 2, LABEL);
        assert_eq!(edges(at.label), [318, 140, 570, 164]);
        assert_eq!(edges(at.input), [576, 140, 898, 164]);
        let list = field_bounds(double, &columns, 0, CHOICE);
        assert_eq!(edges(list.label), [318, 56, 570, 80]);
        assert_eq!(edges(list.input), [576, 56, 898, 376]);
        let color = field_bounds(double, &columns, 0, HEX_COLOR);
        assert_eq!(edges(color.input), [576, 56, 828, 80]);
        assert_eq!(edges(color.picker), [834, 56, 898, 80]);
    }

    #[test]
    fn columns_stop_at_their_smallest_widths() {
        let space = ColumnSpace {
            dpi: 96,
            dx: 100,
            side: true,
            list: 136,
            preview: 197,
            min_list: 76,
            min_preview: 136,
            spare: 56,
        };
        let mut c = InspectorColumns {
            list_width: 136,
            preview_width: 197,
            ..Default::default()
        };
        c.fit(space);
        assert_eq!((c.left, c.extra), (0, 100));
        // A wide list first uses the spare room, and then the preview's.
        c.list_width = 5000;
        c.fit(space);
        assert_eq!((c.left, c.extra), (217, -56));
        c.preview_width = 5000;
        c.list_width = 0;
        c.dragging = LIST_SASH;
        c.fit(space);
        assert_eq!((c.left, c.extra), (-60, -56));
        // Without a preview its width has no effect, at any resolution.
        c = InspectorColumns {
            list_width: 136,
            preview_width: 5000,
            ..Default::default()
        };
        c.fit(ColumnSpace {
            dpi: 192,
            side: false,
            list: 272,
            preview: 0,
            min_preview: 0,
            ..space
        });
        assert_eq!((c.left, c.extra), (0, 100));
    }

    #[test]
    fn dividers_resize_the_column_on_their_own_side() {
        let mut c = InspectorColumns {
            start: 200,
            ..Default::default()
        };
        assert_eq!(c.dragged(LIST_SASH, 30), 230);
        assert_eq!(c.dragged(PREVIEW_SASH, 30), 170);
        assert_eq!(c.dragged(PREVIEW_SASH, i32::MIN), i32::MAX);
        c.resize(LIST_SASH, 230);
        c.resize(PREVIEW_SASH, 170);
        assert_eq!((c.list_width, c.preview_width), (230, 170));
        assert_ne!(width_key(LIST_SASH), width_key(PREVIEW_SASH));
    }

    #[test]
    fn a_small_screen_puts_the_preview_under_the_page_list() {
        let mut c = InspectorColumns {
            left: 12,
            extra: 20,
            ..Default::default()
        };
        let same = |r: tagRECT| r;
        let find = |places: &[(i32, tagRECT)], id| {
            places
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, r)| edges(*r))
        };
        let wide = preview_places(same, &c, false, 50, 10);
        assert_eq!(find(&wide, PREVIEW_PANE), Some([471, 28, 686, 211]));
        assert_eq!(find(&wide, PREVIEW_MODE), Some([471, 8, 645, 108]));
        assert_eq!(find(&wide, PREVIEW_FIT), Some([648, 8, 686, 20]));
        assert_eq!(find(&wide, PREVIEW_ORBIT), Some([471, 214, 542, 228]));
        assert_eq!(find(&wide, PREVIEW_WEIGHT), Some([614, 214, 686, 228]));
        assert_eq!(find(&wide, PREVIEW_SASH), Some([464, 8, 468, 228]));
        let list = column_places(same, &c, 10);
        assert_eq!(find(&list, 11), Some([8, 28, 156, 228]));
        assert_eq!(find(&list, 12), Some([165, 8, 461, 20]));
        let diagram = preview_places(same, &c, true, 50, 10);
        assert_eq!(diagram.len(), 2);
        assert_eq!(find(&diagram, PREVIEW_PANE), Some([471, 8, 686, 227]));
        c.compact = true;
        let compact = preview_places(same, &c, false, 50, 10);
        assert_eq!(find(&compact, PREVIEW_PANE), Some([8, 128, 156, 205]));
        assert_eq!(find(&compact, PREVIEW_SASH), None);
        let list = column_places(same, &c, 10);
        assert_eq!(find(&list, 11), Some([8, 28, 156, 103]));
    }

    #[test]
    fn preview_options_fill_the_whole_width() {
        let area = PreviewArea::inside(false);
        let options = [0, 1, 2].map(|i| area.option(i));
        assert_eq!(edges(options[0]), [439, 204, 504, 218]);
        assert_eq!(options[1].left, options[0].right);
        assert_eq!(options[2].left, options[1].right);
        assert_eq!(options[2].right, 439 + 197);
        assert_eq!(edges(area.fit()), [598, 8, 636, 20]);
    }

    #[test]
    fn previews_turn_models_but_only_move_flat_pictures() {
        let step = v(10., 4000.);
        let mut model = SpecPreview {
            scale: 1.,
            ..Default::default()
        };
        model.ground.valid = true;
        let mut turned = model;
        move_view(&mut turned, step, false, true);
        assert!((turned.yaw + 0.12).abs() < 1e-12);
        assert_eq!((turned.pitch, turned.pan.x), (1.55, 0.));
        let mut still = model;
        move_view(&mut still, step, false, false);
        assert_eq!((still.yaw, still.pan.x), (0., 0.));
        let mut moved = model;
        move_view(&mut moved, step, true, false);
        assert_eq!((moved.yaw, moved.pan.x), (0., 10.));
        model.technique = 4;
        move_view(&mut model, step, false, true);
        assert_eq!((model.yaw, model.pan.y), (0., 4000.));
        let mut frame = ModelPreview::default();
        frame.view = moved;
        assert_eq!(pane_key(&mut frame, 37).map(|v| v.x), Some(-15.));
        assert_eq!(pane_key(&mut frame, 40).map(|v| v.y), Some(15.));
        assert!(pane_key(&mut frame, 13).is_none());
        for _ in 0..100 {
            assert!(pane_key(&mut frame, 107).is_some());
        }
        assert_eq!(frame.view.scale, 30.);
        for _ in 0..100 {
            assert!(pane_key(&mut frame, 189).is_some());
        }
        assert_eq!(frame.view.scale, 0.1);
    }
}

#[cfg(test)]
mod form_tests {
    use super::*;

    fn row(page: &str, path: &CStr, label: &str, kind: i32) -> FieldRow {
        let text = |s: &str| s.encode_utf16().chain([0]).collect::<Rc<[u16]>>();
        FieldRow {
            page: text(page),
            path: path.into(),
            label: text(label),
            kind,
            initial: 0.,
            min: 0.,
            max: 0.,
            choices: LentChoices::default(),
        }
    }

    fn text(units: &[u16]) -> String {
        assert_eq!(units.last(), Some(&0));
        String::from_utf16(wide_content(units)).unwrap()
    }

    #[test]
    fn long_pages_continue_and_a_search_finds_labels_on_each_part() {
        let mut table: Vec<_> = (0..11)
            .map(|i| row("Size", c"w", &format!("Width {i}"), POSITIVE))
            .collect();
        table.push(row("Finish", c"f", "Color", HEX_COLOR));
        let titles = |query: &str| {
            let query: Vec<_> = query.encode_utf16().chain([0]).collect();
            page_captions(&table, &query)
                .into_iter()
                .map(|(first, title)| (first, text(&title)))
                .collect::<Vec<_>>()
        };
        let all = [(0, "Size"), (9, "Size (2)"), (11, "Finish")];
        assert_eq!(titles(""), all.map(|(i, s)| (i, s.to_owned())));
        assert_eq!(titles("SIZE").len(), 2);
        assert_eq!(titles("width 10"), [(9, "Size (2)".to_owned())]);
        assert_eq!(titles("color"), [(11, "Finish".to_owned())]);
        assert!(titles("height").is_empty());
        assert!(page_captions(&[], &[0]).is_empty());
        assert_eq!(page_rows(&table, 0).len(), 9);
        assert_eq!(page_rows(&table, 9).len(), 2);
        assert_eq!(page_rows(&table, 11).len(), 1);
        for missing in [-1, 12, i32::MAX] {
            assert!(page_rows(&table, missing).is_empty());
        }
    }

    #[test]
    fn captions_and_errors_use_the_notation_of_the_field() {
        let pitch = |degrees| text(&field_caption(wide_str!("Pitch"), ROOF_PITCH, degrees));
        assert_eq!(pitch(true), "Pitch (degrees)");
        assert_eq!(pitch(false), "Pitch (rise in 12)");
        let long = vec![65; 400];
        assert_eq!(field_caption(&long, ROOF_PITCH, true).len(), 128);
        assert_eq!(field_caption(&long, LABEL, true).len(), 401);
        let error = |kind, min, max| text(&setting_error(kind, min, max));
        assert_eq!(
            error(INTEGER, 1., 20.),
            "Enter a whole number from 1 to 20."
        );
        assert_eq!(
            error(REAL_VALUE, 0.5, 1234567.),
            "Enter a number from 0.5 to 1.23457e+06."
        );
        assert_eq!(
            error(PITCH_ANGLE, 0., 24.),
            "Enter a pitch from 0 to 63.435 degrees."
        );
        let general = "Check the measurement or number and its allowed range.";
        assert_eq!(error(DISTANCE, 1., 2.), general);
        assert_eq!(error(REAL_VALUE, 2., 2.), general);
        assert_eq!(error(HEX_COLOR, 0., 0.), "Enter a color such as #347ABC.");
        assert!(error(PAPER_HEIGHT, 0., 1.).contains("character height"));
        assert!(error(PAPER_LENGTH, 0., 1.).contains("paper measurement"));
    }

    #[test]
    fn input_controls_have_the_style_of_their_kind() {
        assert_eq!(input_style(CHECK_BOX, false), (Class::Button, 65539, false));
        assert_eq!(input_style(CHECK_BOX, true), (Class::Button, 65542, false));
        assert_eq!(input_style(ACTION_FIELD, true).1, 65536);
        assert_eq!(input_style(CHOICE, true), (Class::Choice, 2162691, false));
        assert_eq!(input_style(LABEL, true), (Class::Text, 65664, true));
        assert!(takes_focus(CHOICE) && takes_focus(LABEL));
        assert!(!takes_focus(READ_FIELD) && !takes_focus(CHECK_BOX));
    }

    #[test]
    fn help_mentions_only_the_controls_that_are_there() {
        let title = wide_content(wide_str!("Wall Defaults"));
        let own = wide_content(wide_str!("About walls."));
        assert_eq!(help_topic(title, Some(own)), Some(own));
        assert_eq!(help_topic(own, None), None);
        let saved = text(&help_text(help_topic(title, None), HelpTopics::default()));
        assert!(saved.starts_with("These settings are saved with the plan"));
        assert!(saved.contains("new objects.\n\nSearch by field"));
        assert!(saved.ends_with(
            "column widths.\n\nChoose OK to keep your edits or Cancel to discard them."
        ));
        let all = HelpTopics {
            numbers: true,
            batch: true,
            orbit: true,
        };
        let full = text(&help_text(None, all));
        assert!(full.starts_with("Search by field"));
        for part in ["Number style", "Type N in a value field", "Drag in the 3D"] {
            assert!(full.contains(part));
            assert!(!saved.contains(part));
        }
        let long = vec![65; 4000];
        assert_eq!(help_text(Some(&long), all).len(), 2048);
    }

    #[test]
    fn colors_are_converted_between_web_and_windows_order() {
        assert_eq!(color_seed(wide_str!("#3478BC")), 0x00bc7834);
        assert_eq!(text(&color_text(0x00bc7834)), "#3478BC");
        for bad in [
            wide_str!("").as_slice(),
            wide_str!("3478BC"),
            wide_str!("#347"),
        ] {
            assert_eq!(color_seed(bad), 0);
        }
        // Like the number prefix that the field has always accepted.
        assert_eq!(color_seed(wide_str!("#12zzzz")), swap_red_blue(0x12));
        assert_eq!(color_seed(&[35, 65, 65, 65, 65, 65, 65]), 0x00aaaaaa);
    }

    #[test]
    fn number_styles_survive_their_own_dialog() {
        for style in [
            NumberFormat::PLAN,
            NumberFormat {
                units: CM,
                fraction: 16,
                dms: true,
            },
        ] {
            assert_eq!(read_style(style_draft(style).view()), style);
        }
        let mut draft = style_draft(NumberFormat::PLAN);
        assert_eq!(draft.view().count(), 1);
        draft.edit().set_text(c"units", c"auto");
        draft.edit().set_text(c"fraction", c"none");
        assert_eq!(read_style(draft.view()), NumberFormat::PLAN);
        assert!(uses_fractions(c"", FEET) && uses_fractions(c"auto", INCHES));
        assert!(!uses_fractions(c"auto", MM) && !uses_fractions(c"mm", FEET));
        assert!(uses_fractions(c"ft-in", METERS) && uses_fractions(c"in", MM));
    }

    #[test]
    fn number_labels_follow_the_session_style() {
        let style = |units, dms| {
            DisplayFormat::new(
                PlanRef::empty(),
                NumberFormat {
                    units,
                    fraction: 0,
                    dms,
                },
            )
        };
        let mm = style(MM, true);
        assert_eq!(mm.unit, MM);
        assert_eq!(mm.label(POSITIVE, 10., false), mm.length(10.));
        assert_ne!(mm.length(10.), style(INCHES, true).length(10.));
        let label = |format: DisplayFormat, kind, x, degrees| text(&format.label(kind, x, degrees));
        assert_eq!(label(mm, REAL_VALUE, 0.1, true), "0.1");
        assert_eq!(label(mm, ROOF_PITCH, 12., false), "12");
        assert_eq!(label(mm, ROOF_PITCH, 12., true), dms_text(45.));
        assert_eq!(label(style(MM, false), ROOF_PITCH, 12., true), "45");
        let right = std::f64::consts::PI / 2.;
        assert_eq!(label(style(MM, false), DEGREES, right, false), "90");
        // Paper sizes use the units of the drawing, not of this session.
        let sheet = label(mm, PAPER_LENGTH, 1., false);
        assert_eq!(sheet, label(style(INCHES, true), PAPER_LENGTH, 1., false));
        assert_eq!(sheet, label(mm, PAPER_HEIGHT, 72. / 0.718, false));
    }

    #[test]
    fn finish_settings_depend_on_the_texture_and_pattern() {
        let read = |source: &[u8]| {
            let work = json::Owned::from_bytes(source).unwrap();
            FinishState::read(work.view())
        };
        assert_eq!(read(b"{}"), FinishState::default());
        assert!(!read(b"{}").enables(c"tint"));
        assert!(read(b"{}").enables(c"name"));
        let photo = read(br##"{"texture":"asset:a","imageColor":"#123456"}"##);
        assert!(photo.enables(c"_edit.useImage") && photo.enables(c"_edit.width"));
        assert!(!photo.enables(c"_edit.pattern.rowOffset"));
        let drawn =
            read(br#"{"texture":"oak","imageColor":"x","_edit":{"pattern":{"type":"grid-step"}}}"#);
        assert!(!drawn.enables(c"_edit.useImage"));
        assert!(drawn.enables(c"_edit.pattern.rowOffset") && drawn.enables(c"bump"));
    }

    #[test]
    fn room_fields_read_the_previewed_room() {
        let room = json::Owned::from_bytes(br#"{"ceiling":{"type":"vaulted"}}"#).unwrap();
        let d = RoomSection {
            ceiling: 96.,
            floor: 1.,
            ..Default::default()
        };
        let read = |kind, key, tag| RoomReading::new(kind, key, tag, d);
        let flat = read(CHECK_BOX, c"_flat", room.view());
        assert_eq!(flat, Some(RoomReading::Toggle(false)));
        let shape = read(CHOICE, c"ceiling.type", room.view());
        assert_eq!(shape, Some(RoomReading::Shape(c"vaulted".to_owned())));
        let missing = read(CHOICE, c"ceiling.type", PlanRef::empty());
        assert_eq!(missing, Some(RoomReading::Shape(c"flat".to_owned())));
        let height = read(POSITIVE, c"ceiling.height", room.view());
        assert_eq!(height, Some(RoomReading::Length(96.)));
        assert_eq!(read(REAL_VALUE, c"ceiling.height", room.view()), None);
        assert_eq!(read(CHECK_BOX, c"ceiling.height", room.view()), None);
        assert!(selected_room(&ModelPreview::default()).is_none());
    }

    #[test]
    fn remembered_details_have_safe_defaults() {
        let entry =
            json::Owned::from_bytes(br#"{"listWidth":120,"previewWidth":"x","panel":"Size"}"#)
                .unwrap();
        let memory = DialogMemory::read(entry.view());
        assert_eq!(
            (memory.list_width, memory.preview_width),
            (Some(120.), None)
        );
        assert_eq!(memory.panel.as_c_str(), c"Size");
        assert_eq!(DialogMemory::load(&[]), DialogMemory::default());
        assert_eq!(DialogMemory::load(&[0]), DialogMemory::default());
        assert!(saved_panel(&[0]).is_none());
        let prefs =
            json::Owned::from_bytes(br#"{"materials":{"previewShape":40,"previewVector":true}}"#)
                .unwrap();
        assert_eq!(saved_sample_view(prefs.view()), (5, true));
        assert_eq!(saved_sample_view(PlanRef::empty()), (0, false));
    }

    #[test]
    fn fields_show_edits_before_the_target_and_its_defaults() {
        let mut target = json::Owned::from_bytes(br#"{"a":{"x":3},"on":true,"n":"t"}"#).unwrap();
        let mut defaults = json::Owned::from_bytes(br#"{"b":7,"a":{"x":1}}"#).unwrap();
        let mut mixed = json::Owned::from_bytes(br#"{"on":true,"n":true}"#).unwrap();
        let mut ui = Inspector {
            target: target.as_mut_ptr(),
            defaults: defaults.as_mut_ptr(),
            ..Default::default()
        };
        let show = |ui: &Inspector, f: &FieldRow, edits: &[(&CStr, f64)]| {
            // SAFETY: the description and the local trees outlive the
            // session, and nothing edits them while it reads them.
            let lent = unsafe { LentTrees::lend(ui, ui) };
            let s = InspectorState::register(Default::default(), lent, vec![], None).unwrap();
            for &(key, x) in edits {
                s.changes.borrow_mut().edit().set_number(key, x);
            }
            FieldContent::capture(&s, f).unwrap()
        };
        let label = |content| match content {
            FieldContent::Text { label, .. } => text(&label),
            other => panic!("{other:?}"),
        };
        let x = row("P", c"a.x", "X", REAL_VALUE);
        assert_eq!(label(show(&ui, &x, &[])), "3");
        assert_eq!(label(show(&ui, &x, &[(c"a.x", 9.)])), "9");
        let b = row("P", c"b", "B", REAL_VALUE);
        assert_eq!(label(show(&ui, &b, &[])), "7");
        let mut none = row("P", c"none", "None", REAL_VALUE);
        none.initial = 2.5;
        assert_eq!(label(show(&ui, &none, &[])), "2.5");
        let on = row("P", c"on", "On", CHECK_BOX);
        assert_eq!(show(&ui, &on, &[]), FieldContent::Check(1));
        ui.mixed = mixed.as_mut_ptr();
        assert_eq!(show(&ui, &on, &[]), FieldContent::Check(2));
        assert_eq!(show(&ui, &on, &[(c"on", 0.)]), FieldContent::Check(0));
        let n = row("P", c"n", "N", READ_FIELD);
        let varied = show(&ui, &n, &[]);
        assert!(matches!(
            &varied,
            FieldContent::Text {
                read_only: false,
                ..
            }
        ));
        assert_eq!(label(varied), "No Change");
    }

    #[test]
    fn lent_choices_are_read_again_after_their_owner_changes_them() {
        let mut options = *b"a=First|bb=Second\0";
        let setting = Setting {
            page: wide_ptr!("P"),
            path: c"k".as_ptr().cast_mut(),
            label: wide_ptr!("L"),
            options: options.as_mut_ptr().cast(),
            ..Setting::EMPTY
        };
        // SAFETY: the local buffer outlives the row and stays terminated.
        let mut row = unsafe { FieldRow::lend(&setting) };
        let list = row.choices.dropdown(Some(c"bb"), 0, false, false);
        assert_eq!((list.rows.len(), list.selected), (2, Some(1)));
        assert_eq!(row.choices.key(1).as_deref(), Some(c"bb"));
        // SAFETY: no method of the row is running, and the text keeps its
        // length and terminator.
        unsafe { setting.options.cast::<u8>().write(b'c') };
        assert_eq!(row.choices.key(0).as_deref(), Some(c"c"));
        assert_eq!(row.choices.position(c"a"), None);
        assert_eq!(row.choices.position(c"bb"), Some(1));
        assert_eq!(row.choices.key(-1), None);
        row.choices.relabel(c"only");
        assert_eq!(row.choices.options().as_deref(), Some(c"only"));
        let empty = LentChoices::default();
        assert!(empty.options().is_none() && !empty.has_items());
        assert_eq!((empty.key(0), empty.position(c"")), (None, None));
        let unknown = empty.dropdown(Some(c"kept"), 0, true, false);
        assert_eq!((unknown.rows.len(), unknown.selected), (1, Some(0)));
    }
}

/// Every entry point that native code can reach with nothing to work on.
#[cfg(test)]
#[test]
fn native_entry_points_accept_missing_inputs() {
    let mut value = 5.;
    let mut tree = std::ptr::dangling_mut::<Json>();
    let mut key = [1i8; 4];
    let mut title = [1u16; 256];
    let mut f = Setting {
        type_: LABEL,
        options: c"one=1".as_ptr().cast_mut(),
        ..Setting::EMPTY
    };
    let path = c"a".as_ptr().cast_mut();
    let none = null_mut();
    // SAFETY: each argument is null or a live local value with the size
    // that the function documents. No call keeps one of them.
    unsafe {
        assert!(list_row(none, null_mut(), null_mut()).is_null());
        assert_eq!(choose_item(null_mut(), null_mut(), none, 0, null_mut()), -1);
        assert_eq!(
            choose_filtered(null_mut(), null_mut(), none, 0, null_mut(), None),
            -1
        );
        assert!(!read_field_number(null_mut(), DISTANCE, FEET, &mut value));
        assert!(!read_field_number(path, DISTANCE, FEET, null_mut()));
        assert!(!read_field_number(path, DISTANCE, FEET, &mut value));
        assert_eq!(value, 5.);
        assert!(!parse_setting(null_mut(), path, FEET, null_mut()));
        assert!(!parse_setting(null_mut(), path, FEET, &mut tree));
        assert!(tree.is_null());
        tree = std::ptr::dangling_mut();
        assert!(!parse_setting(&mut f, null_mut(), FEET, &mut tree));
        assert!(tree.is_null());
        assert!(parse_setting(&mut f, path, FEET, &mut tree));
        let parsed = json::Owned::take_root(tree).unwrap();
        assert_eq!(parsed.view().as_text(), c"a");
        assert!(!field_choice(
            null_mut(),
            0,
            key.as_mut_ptr(),
            4,
            title.as_mut_ptr()
        ));
        assert!(!field_choice(
            &mut f,
            0,
            key.as_mut_ptr(),
            3,
            title.as_mut_ptr()
        ));
        assert!(!field_choice(
            &mut f,
            1,
            key.as_mut_ptr(),
            4,
            title.as_mut_ptr()
        ));
        assert_eq!((key, title[0]), ([1; 4], 1));
        assert!(field_choice(
            &mut f,
            0,
            key.as_mut_ptr(),
            4,
            title.as_mut_ptr()
        ));
        assert_eq!(fixed_cstr(&key), c"one");
        assert_eq!(title[..3], [u16::from(b'1'), 0, 1]);
        refresh_inspector_field(null_mut(), path);
        refresh_inspector_field(null_mut(), null_mut());
        enable_inspector_field(null_mut(), path, true);
        enable_inspector_field(null_mut(), null_mut(), true);
        assert!(inspector_draft(none, none).is_null());
        sync_inspector_field(null_mut(), none, none, none, path);
        sync_inspector_field(null_mut(), none, none, none, null_mut());
        assert!(!no_change_text(null_mut()));
        assert!(!inspect_settings(null_mut()));
        assert!(!inspect_settings(&mut Inspector::default()));
        assert!(attach_sample(null_mut(), 0, 0, 10, 10).is_null());
        assert!(!sample_command(null_mut(), null_mut(), 0));
        show_sample(null_mut(), none, none);
        dispose_sample(null_mut());
    }
    assert!(inspector_initial(null_mut(), c"a").is_none());
    inspector_number_default(null_mut(), c"a", 1., None);
    with_test_editor(|| {
        // SAFETY: there is no parent window, so nothing is attached.
        assert!(unsafe { attach_sample(null_mut(), 0, 0, 10, 10) }.is_null());
        // SAFETY: an empty description is refused before it is used.
        assert!(!unsafe { inspect_settings(&mut Inspector::default()) });
    });
}

/// These use real controls in a window that is never shown. It stands in for
/// the dialog resource, which only the program itself contains.
#[cfg(test)]
mod window_tests {
    use super::*;

    /// A parent with the controls that every settings dialog has.
    struct Form(Window);

    impl Form {
        fn new() -> Self {
            // SAFETY: the class and title are terminated constants. The
            // window is hidden, has no owner and belongs to this thread.
            let parent = Window::new(unsafe {
                CreateWindowExW(
                    0,
                    wide_ptr!("STATIC"),
                    wide_ptr!(""),
                    0,
                    0,
                    0,
                    800,
                    400,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            })
            .unwrap();
            let form = Self(parent);
            for (class, id) in [
                (Class::Text, 10),
                (Class::Label, 12),
                (Class::Label, 13),
                (Class::Button, 1),
            ] {
                form.add(class, id);
            }
            // The list uses the same numbers as a list box with strings.
            // SAFETY: as above, with the parent made just now.
            let list = unsafe {
                CreateWindowExW(
                    0,
                    wide_ptr!("LISTBOX"),
                    wide_ptr!(""),
                    1073741824 | 1,
                    0,
                    0,
                    100,
                    100,
                    parent.raw(),
                    std::ptr::without_provenance_mut(11),
                    null_mut(),
                    null_mut(),
                )
            };
            assert!(!list.is_null());
            form
        }

        fn add(&self, class: Class, id: i32) {
            let new = NewControl {
                class,
                caption: wide_str!(""),
                style: 0,
                sunken: false,
                at: unit_rect(0, 0, 100, 20),
                id,
            };
            assert!(self.0.create(&new).is_some());
        }

        fn text(&self, id: i32) -> String {
            let text = self.0.child(id).unwrap().text::<256>();
            String::from_utf16(wide_content(&text)).unwrap()
        }

        /// Type in a field the way a person does, which marks it.
        fn enter(&self, id: i32, text: &str) {
            let text: Vec<_> = text.encode_utf16().chain([0]).collect();
            let input = self.0.child(id).unwrap();
            input.set_text(&text);
            input.ask(Ask::MarkText(true));
        }
    }

    impl Drop for Form {
        fn drop(&mut self) {
            self.0.destroy();
        }
    }

    const OPTIONS: &CStr = c"low=Low|high=High";

    fn fields() -> Vec<FieldRow> {
        let row = |page, path: &CStr, label, kind, options: Option<&'static CStr>| {
            let f = Setting {
                page,
                path: path.as_ptr().cast_mut(),
                label,
                type_: kind,
                max: if kind == INTEGER { 20. } else { 0. },
                options: options.map_or(null_mut(), |s| s.as_ptr().cast_mut()),
                ..Setting::EMPTY
            };
            // SAFETY: all of the text is static.
            unsafe { FieldRow::lend(&f) }
        };
        let mut rows = vec![
            row(
                wide_ptr!("General"),
                c"name",
                wide_ptr!("Name"),
                LABEL,
                None,
            ),
            row(
                wide_ptr!("General"),
                c"level",
                wide_ptr!("Level"),
                CHOICE,
                Some(OPTIONS),
            ),
            row(
                wide_ptr!("General"),
                c"on",
                wide_ptr!("Visible"),
                CHECK_BOX,
                None,
            ),
            row(
                wide_ptr!("General"),
                c"count",
                wide_ptr!("Copies"),
                INTEGER,
                None,
            ),
        ];
        rows.push(row(
            wide_ptr!("Finish"),
            c"color",
            wide_ptr!("Color"),
            HEX_COLOR,
            None,
        ));
        rows
    }

    fn open(form: &Form, ui: InspectorForm, lent: LentTrees) -> Rc<InspectorState> {
        let ui = InspectorForm { modal: true, ..ui };
        let s = InspectorState::register(ui, lent, fields(), None).unwrap();
        assert!(s.bind(form.0));
        filter_pages(&s);
        s
    }

    #[test]
    fn a_page_is_shown_searched_and_collected() {
        let form = Form::new();
        let s = open(&form, Default::default(), Default::default());
        assert_eq!((s.page.get(), s.rows()), (0, 4));
        assert_eq!(form.text(12), "General");
        assert_eq!(form.text(LABEL_ID + 1), "Level");
        assert!(collect_fields(&s));
        assert_eq!(s.changes.borrow().view().count(), 0);
        form.enter(FIELD_ID, "Back \u{1f3e0}");
        form.enter(FIELD_ID + 3, "12");
        s.input(1).unwrap().ask(Ask::Choose(1));
        s.input(2).unwrap().ask(Ask::SetCheck(1));
        assert!(collect_fields(&s));
        {
            let changes = s.changes.borrow();
            let name = CString::new("Back \u{1f3e0}").unwrap();
            assert_eq!(changes.view().text(c"name"), name.as_c_str());
            assert_eq!(changes.view().text(c"level"), c"high");
            assert!(changes.view().flag(c"on"));
            assert_eq!(changes.view().num(c"count"), 12.);
        }
        // The other page replaces these controls, and keeps the edits.
        form.enter(10, "color");
        filter_pages(&s);
        assert_eq!((s.page.get(), s.rows()), (4, 1));
        assert_eq!(form.text(12), "Finish");
        assert!(s.control(SWATCH_ID).is_some());
        assert!(s.control(FIELD_ID + 1).is_none());
        form.enter(10, "nothing");
        filter_pages(&s);
        assert_eq!((s.page.get(), s.rows()), (-1, 0));
        assert_eq!(form.text(12), "No matching settings");
        form.enter(10, "");
        filter_pages(&s);
        assert_eq!(form.text(FIELD_ID + 3), "12");
        assert_eq!(s.check(FIELD_ID + 2), 1);
    }

    #[test]
    fn an_error_keeps_the_page_and_explains_the_field() {
        let form = Form::new();
        let s = open(&form, Default::default(), Default::default());
        form.enter(FIELD_ID + 3, "21");
        {
            let _quiet = TemporaryCell::new(&s.quiet, true);
            assert!(!collect_fields(&s));
        }
        assert_eq!(form.text(13), "");
        let search = Command { id: 10, event: 768 };
        assert_eq!(settings_command(&s, form.0, search), 1);
        assert_eq!(form.text(13), "Enter a whole number from 0 to 20.");
        assert_eq!(form.text(FIELD_ID + 3), "21");
        assert!(!s.changes.borrow().view().has(c"count"));
        // An unpaired surrogate is not text that a drawing can store.
        let input = s.input(0).unwrap();
        input.set_text(&[0xd800, 65, 0]);
        input.ask(Ask::MarkText(true));
        assert!(!collect_fields(&s));
        assert!(!s.changes.borrow().view().has(c"name"));
        assert_eq!(
            settings_command(&s, form.0, Command { id: 77, event: 0 }),
            0
        );
    }

    #[test]
    fn different_values_stay_until_one_is_entered() {
        let form = Form::new();
        let mut target = json::Owned::from_bytes(br#"{"name":"A"}"#).unwrap();
        let mut mixed =
            json::Owned::from_bytes(br#"{"name":true,"level":true,"on":true}"#).unwrap();
        let ui = Inspector {
            target: target.as_mut_ptr(),
            mixed: mixed.as_mut_ptr(),
            ..Default::default()
        };
        // SAFETY: the description and its trees outlive the session, which
        // is retired below before one of them is used again.
        let lent = unsafe { LentTrees::lend(&ui, &ui) };
        let s = open(&form, Default::default(), lent);
        assert_eq!(form.text(FIELD_ID), "No Change");
        assert_eq!(s.check(FIELD_ID + 2), 2);
        let level = s.input(1).unwrap();
        let unchanged = level.ask(Ask::ChoiceIndex) as i32;
        assert_eq!(level.ask(Ask::ChoiceTag(unchanged)), -2);
        assert!(collect_fields(&s));
        assert_eq!(s.changes.borrow().view().count(), 0);
        form.enter(FIELD_ID, "Both");
        level.ask(Ask::Choose(0));
        assert!(collect_fields(&s));
        assert_eq!(s.changes.borrow().view().text(c"name"), c"Both");
        assert_eq!(s.changes.borrow().view().text(c"level"), c"low");
        form.enter(FIELD_ID, " n ");
        level.ask(Ask::Choose(unchanged));
        assert!(collect_fields(&s));
        assert_eq!(s.changes.borrow().view().count(), 0);
        ModalSession::retire(&s);
        assert!(!s.lent.get().batch());
        std::mem::drop(target);
    }

    /// Follow one field from another, as the callers of an inspector do.
    extern "C" fn double_count(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
        let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
            return;
        };
        // A nested edit may refresh fields, but not collect the page.
        let s = InspectorState::for_host(h).unwrap();
        assert!(s.updating.get());
        let count = ui.edit(|changes| changes.view().num(c"count")).unwrap();
        ui.edit(|mut changes| changes.set_text(c"name", c"Copied"));
        ui.refresh(c"name");
        ui.readout(c"missing", c"ignored");
        ui.enable(c"level", count < 10.);
        ui.choice_labels(c"level", c"low=Few|high=Many");
        ui.allow_accept(count < 10.);
        ui.validation((count > 10.).then_some(wide_str!("Too many.").as_slice()));
        if count == 13. {
            s.close();
        }
    }

    #[test]
    fn a_callback_can_update_other_fields_reject_or_close_the_dialog() {
        let form = Form::new();
        let ui = InspectorForm {
            on_edit: Some(double_count),
            ..Default::default()
        };
        let s = open(&form, ui, Default::default());
        assert_eq!(form.text(FIELD_ID), "Copied");
        let enabled = |id| form.0.child(id).unwrap().is_enabled();
        form.enter(FIELD_ID + 3, "5");
        assert!(collect_fields(&s));
        assert!(enabled(FIELD_ID + 1) && enabled(1));
        form.enter(FIELD_ID + 3, "12");
        assert!(!collect_fields(&s));
        assert_eq!(form.text(13), "Too many.");
        assert!(!enabled(FIELD_ID + 1) && !enabled(LABEL_ID + 1) && !enabled(1));
        assert!(!s.updating.get());
        form.enter(FIELD_ID + 3, "13");
        assert!(!collect_fields(&s));
        assert!(s.closed.get() && s.host().is_none() && s.enter().is_none());
        // Nothing can reach the window through a closed inspector.
        form.enter(FIELD_ID, "Later");
        InspectorUpdate(s.clone()).refresh(c"name");
        show_page(&s, 0);
        page_list(&s);
        arrange_columns(&s);
        update_preview(&s);
        s.notify();
        assert!(!collect_fields(&s));
        assert_eq!(form.text(FIELD_ID), "Later");
        assert!(InspectorState::for_host(form.0.raw()).is_none());
    }

    #[test]
    fn a_native_callback_reports_through_the_original_description() {
        let form = Form::new();
        let mut native = Inspector::default();
        let address = &raw mut native;
        // SAFETY: the description outlives the session. It is only changed
        // below, while no method of the session is running.
        let s = unsafe {
            let lent = LentTrees::lend(&Inspector::default(), address);
            open(&form, Default::default(), lent)
        };
        assert!(s.lent.get().reported_error().is_none());
        // SAFETY: as above. The message is static.
        unsafe { (*address).validation_error = wide_ptr!("Not here.") };
        let error = s.lent.get().reported_error().unwrap();
        assert_eq!(error, wide_str!("Not here."));
        ModalSession::retire(&s);
        assert!(s.lent.get().reported_error().is_none());
        assert!(s.fields.borrow().is_empty() && s.shown.borrow().is_empty());
        assert!(s.lent.get().draft(PlanRef::empty()).is_none());
        assert!(s.lent.get().value(c"name").is_none());
    }

    #[test]
    fn a_nested_update_of_one_control_is_finished_by_the_outer_one() {
        let form = Form::new();
        let s = open(&form, Default::default(), Default::default());
        let queue = &s.fills[0];
        let f = s.visible(0).unwrap();
        s.changes.borrow_mut().edit().set_text(c"name", c"Nested");
        {
            let _busy = TemporaryCell::new(&queue.busy, true);
            fill_control(&s, 0, &f);
            assert_eq!(form.text(FIELD_ID), "");
            assert!(queue.pending.borrow().is_some());
            // The outer update sees the newer one and stops.
            let stale = ControlFill {
                input: s.input(0).unwrap(),
                page: 0,
                content: FieldContent::Text {
                    label: wide_str!("Stale").as_slice().into(),
                    read_only: false,
                },
            };
            assert!(stale.display(&s, 0, queue).is_none());
            assert_eq!(form.text(FIELD_ID), "");
            let next = queue.pending.take().unwrap();
            assert!(next.display(&s, 0, queue).is_some());
        }
        assert_eq!(form.text(FIELD_ID), "Nested");
        fill_control(&s, -1, &f);
        fill_control(&s, 9, &f);
    }

    #[test]
    fn page_turns_and_the_chooser_ignore_nested_messages() {
        let form = Form::new();
        let s = open(&form, Default::default(), Default::default());
        {
            let _command = s.enter().unwrap();
            assert!(s.enter().is_none());
            let inside = MaterialPane::command(&s, form.0.raw(), 0);
            assert!(!inside);
        }
        // This parent does not pass the command on, so the page stays.
        turn_page(&s);
        assert_eq!(s.page.get(), 0);
        assert_eq!(list_index(form.0), 4);
        choose_page(&s, form.0);
        assert_eq!(s.page.get(), 4);
        let rows = vec![ListChoice::new(c"One", c"First", 8, true)];
        let prompt = ChoicePrompt::new(wide_str!("Pick"), rows, 0, wide_str!("OK"));
        let chooser = Chooser::new(prompt, None);
        let held = chooser.rows();
        let busy = chooser.enter().unwrap();
        assert!(chooser.enter().is_none());
        std::mem::drop(busy);
        assert!(chooser.enter().is_some());
        chooser.entries.replace(Rc::new([]));
        assert_eq!(ListChoice::chosen(&held, 1), 8);
        assert_eq!(ListChoice::chosen(&chooser.rows(), 1), -1);
    }
}
