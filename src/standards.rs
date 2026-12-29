//! Project standards: shared designations, saved view presets, live
//! schedules, area analysis and transfer of details from another plan.
//!
//! Every command reads what it needs into owned storage before a dialog
//! opens. It checks the drawing again before one undoable edit.
use crate::*;
#[path = "detail_library.rs"]
pub(crate) mod detail_library;
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    ffi::{CStr, CString},
};

pub(crate) const MACRO_LIMIT: i32 = 1024;
const DETAIL_LIMIT: i32 = 4096;
const TRANSFER_LIMIT: usize = 512;
const MEMBER_LIMIT: usize = 20_000;
const COORDINATE_LIMIT: f64 = 1e7;

pub(crate) fn owned_text(text: impl Into<Vec<u8>>) -> CString {
    CString::new(text).unwrap_or_default()
}

pub(crate) fn wide_text(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn label(text: &CStr) -> [u16; 512] {
    let mut out = [0; 512];
    write_wide_label(&mut out, text);
    out
}

pub(crate) fn plural(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

pub(crate) unsafe fn tell(text: &str) {
    let mut text = wide_text(text);
    unsafe { notice(text.as_mut_ptr()) };
}

/// Commit one named undo step. False means the document was left as it was.
pub(crate) unsafe fn publish(name: &CStr, ok: bool) -> bool {
    let before = app().doc.get();
    app().action.set(fixed_text(name));
    unsafe { changed(ok) };
    let after = app().doc.get();
    ok && after.instance == before.instance
        && after.revision != before.revision
        && after.edit_error.is_null()
}

/// Show the plan for a new item. Changing views can run other callbacks,
/// so confirm that the drawing is still the one that opened the command.
unsafe fn enter_plan(mark: &PropertyMark) -> bool {
    if !unsafe { mark.current() } {
        return false;
    }
    if app().view.get() == PLAN_VIEW && workspace_active().is_null() {
        return true;
    }
    let Some(drawing) = DrawingMark::capture() else {
        return false;
    };
    let stamp = unsafe { PlanRef::from_raw(plan()) }.stamp(0);
    unsafe { show_view(PLAN_VIEW) };
    app().view.get() == PLAN_VIEW
        && workspace_active().is_null()
        && drawing.current()
        && unsafe { PlanRef::from_raw(plan()) }.stamp(0) == stamp
}

/// # Safety
/// Run as a desktop command on the editor thread, with a live drawing and
/// catalog and no outstanding borrows of either.
pub(crate) unsafe fn manage_standards() {
    if !on_editor_thread() || unsafe { plan() }.is_null() {
        return;
    }
    let rows: [(&CStr, &CStr); 6] = [
        (
            c"Area analysis by category",
            c"Compare living, garage, porch and other areas on every floor.",
        ),
        (
            c"Area analysis by room type",
            c"Total each room type across every floor.",
        ),
        (
            c"Project designations and notes...",
            c"Set shared project text and add general notes for use in labels.",
        ),
        (
            c"Add saved view presets...",
            c"Add standard plan views with their own layer visibility.",
        ),
        (
            c"Place standard schedules...",
            c"Add live schedules beside the current floor plan.",
        ),
        (
            c"Transfer from another plan...",
            c"Copy CAD details and text designations from a .house file.",
        ),
    ];
    let rows = rows
        .iter()
        .enumerate()
        .map(|(i, (name, hint))| ListChoice::new(name, hint, i as i32, true))
        .collect();
    let prompt = ChoicePrompt::new(
        wide_str!("Project Standards and Analysis"),
        rows,
        0,
        wide_str!("Continue"),
    );
    unsafe {
        match prompt.show(null_mut()) {
            0 => analyze_areas(Grouping::Category),
            1 => analyze_areas(Grouping::RoomType),
            2 => edit_designations(),
            3 => add_views(),
            4 => place_schedules(),
            5 => transfer_standards(),
            _ => {}
        }
    }
}

// Area analysis

#[derive(Clone, Copy, PartialEq, Eq)]
enum Grouping {
    Category,
    RoomType,
}

const CATEGORIES: [&CStr; 6] = [
    c"Living area",
    c"Garage",
    c"Porches",
    c"Decks and patios",
    c"Other",
    c"Open below (not in totals)",
];
const OPEN_BELOW: usize = 5;

struct AreaRoom {
    name: CString,
    group: CString,
    order: usize,
    floor: usize,
    size: CString,
    interior: f64,
    standard: f64,
    living: bool,
    conditioned: bool,
    counted: bool,
}

struct AreaGroup {
    name: CString,
    order: usize,
    rooms: Vec<usize>,
    floors: Vec<f64>,
    interior: f64,
    standard: f64,
}

impl AreaGroup {
    fn new(name: CString, order: usize, floors: usize) -> Self {
        Self {
            name,
            order,
            rooms: Vec::new(),
            floors: vec![0.; floors],
            interior: 0.,
            standard: 0.,
        }
    }

    fn include(&mut self, index: usize, room: &AreaRoom) {
        self.rooms.push(index);
        self.interior += room.interior;
        self.standard += room.standard;
        self.floors[room.floor] += room.standard;
    }
}

fn category(room: PlanRef<'_>) -> usize {
    match room.text(c"kind").to_bytes() {
        b"open-below" => OPEN_BELOW,
        _ if room.num(c"living") > 0. => 0,
        b"garage" => 1,
        b"porch" => 2,
        b"exterior" => 3,
        _ => 4,
    }
}

fn type_label(library: PlanRef<'_>, drawing: PlanRef<'_>, key: &CStr) -> CString {
    if key.is_empty() || key == c"unspecified" {
        return c"Unspecified".to_owned();
    }
    let types = library.field(c"rooms");
    let edit = drawing.field(c"roomTypeEdits").field(key);
    [
        edit.text(c"label"),
        types.find_id(key).text(c"label"),
        types.find_id(edit.text(c"from")).text(c"label"),
        key,
    ]
    .into_iter()
    .find(|name| !name.is_empty())
    .unwrap_or(c"Room")
    .to_owned()
}

/// An owned report of the drawing at the moment the command started.
struct AreaAnalysis {
    floors: Vec<CString>,
    rooms: Vec<AreaRoom>,
    groups: Vec<AreaGroup>,
    living: f64,
    conditioned: f64,
    metric: bool,
    layout: DialogFrame,
    shown: i32,
}

impl AreaAnalysis {
    /// The summary comes from room_areas, which detects rooms on each floor.
    fn new(library: PlanRef<'_>, drawing: PlanRef<'_>, summary: PlanRef<'_>, by: Grouping) -> Self {
        let source = summary.field(c"floors");
        let floors: Vec<_> = source
            .children()
            .map(|floor| floor.text(c"name").to_owned())
            .collect();
        let mut rooms = Vec::new();
        for (floor, row) in source.children().enumerate() {
            for room in row.field(c"rooms").children() {
                let kind = category(room);
                let counted = kind != OPEN_BELOW;
                let (group, order) = if by == Grouping::Category || !counted {
                    (CATEGORIES[kind].to_owned(), kind)
                } else {
                    (type_label(library, drawing, room.text(c"type")), 0)
                };
                rooms.push(AreaRoom {
                    name: room.text(c"name").to_owned(),
                    group,
                    order,
                    floor,
                    size: room.text(c"dims").to_owned(),
                    interior: room.num(c"interior"),
                    standard: room.num(c"standard"),
                    living: room.num(c"living") > 0.,
                    conditioned: room.num(c"conditioned") > 0.,
                    counted,
                });
            }
        }
        let mut groups: Vec<AreaGroup> = Vec::new();
        let mut total = AreaGroup::new(c"Total".to_owned(), usize::MAX, floors.len());
        let (mut living, mut conditioned) = (0., 0.);
        for (index, room) in rooms.iter().enumerate() {
            let at = groups
                .iter()
                .position(|group| group.order == room.order && group.name == room.group)
                .unwrap_or_else(|| {
                    let name = room.group.clone();
                    groups.push(AreaGroup::new(name, room.order, floors.len()));
                    groups.len() - 1
                });
            groups[at].include(index, room);
            if room.counted {
                total.include(index, room);
                living += if room.living { room.standard } else { 0. };
                conditioned += if room.conditioned { room.standard } else { 0. };
            }
        }
        for group in &mut groups {
            group.rooms.sort_by(|&a, &b| {
                let (a, b) = (&rooms[a], &rooms[b]);
                (a.floor.cmp(&b.floor)).then(b.standard.total_cmp(&a.standard))
            });
        }
        groups.sort_by(|a, b| {
            let size = || match by {
                Grouping::Category => std::cmp::Ordering::Equal,
                Grouping::RoomType => b.standard.total_cmp(&a.standard),
            };
            a.order.cmp(&b.order).then_with(size)
        });
        groups.push(total);
        Self {
            floors,
            rooms,
            groups,
            living,
            conditioned,
            metric: plan_units(drawing) >= MM,
            layout: DialogFrame::default(),
            shown: -1,
        }
    }

    fn total(&self) -> f64 {
        self.groups.last().map_or(0., |group| group.standard)
    }

    fn area(&self, value: f64) -> CString {
        owned_text(area_text(value, self.metric).as_bytes())
    }

    fn share(&self, group: &AreaGroup) -> CString {
        let total = self.total();
        if group.order == OPEN_BELOW || total <= 0. {
            return CString::default();
        }
        owned_text(format!("{:.1}%", 100. * group.standard / total))
    }

    fn headings(&self) -> Vec<CString> {
        let fixed = |names: [&CStr; 2]| names.map(CStr::to_owned);
        let mut names = fixed([c"Area", c"Rooms"]).to_vec();
        names.extend(self.floors.iter().cloned());
        names.push(c"All Floors".to_owned());
        names.extend(fixed([c"Share", c"Interior"]));
        names
    }

    fn group_cells(&self, group: &AreaGroup) -> Vec<CString> {
        let mut cells = vec![
            group.name.clone(),
            owned_text(group.rooms.len().to_string()),
        ];
        cells.extend(group.floors.iter().map(|&area| {
            if area > 0. {
                self.area(area)
            } else {
                CString::default()
            }
        }));
        cells.push(self.area(group.standard));
        cells.push(self.share(group));
        cells.push(self.area(group.interior));
        cells
    }

    fn room_cells(&self, room: &AreaRoom) -> [CString; 8] {
        let answer = |yes| if yes { c"Yes" } else { c"No" }.to_owned();
        [
            room.name.clone(),
            self.floors[room.floor].clone(),
            room.group.clone(),
            room.size.clone(),
            self.area(room.interior),
            self.area(room.standard),
            answer(room.living),
            answer(room.conditioned),
        ]
    }

    fn overview(&self) -> CString {
        let text = |value| area_text(value, self.metric);
        owned_text(
            format!(
                "Total {}. Living {}. Conditioned {}. Areas run to the outside of exterior walls and the center of interior walls.",
                text(self.total()),
                text(self.living),
                text(self.conditioned)
            )
            .into_bytes(),
        )
    }

    fn text(&self) -> CString {
        let clean = |cell: &CString| {
            let mut bytes = cell.to_bytes().to_vec();
            for byte in &mut bytes {
                if matches!(byte, b'\t' | b'\r' | b'\n') {
                    *byte = b' ';
                }
            }
            bytes
        };
        let mut out = Vec::new();
        let mut line = |cells: &[CString]| {
            out.extend(cells.iter().map(clean).collect::<Vec<_>>().join(&b'\t'));
            out.extend_from_slice(b"\r\n");
        };
        line(&self.headings());
        for group in &self.groups {
            line(&self.group_cells(group));
        }
        line(&[]);
        line(&ROOM_HEADINGS.map(CStr::to_owned));
        for room in &self.rooms {
            line(&self.room_cells(room));
        }
        owned_text(out)
    }

    /// One row per room, with plain numbers for use in a spreadsheet.
    fn csv(&self) -> Option<Vec<u8>> {
        let (unit, scale) = if self.metric {
            ("m2", 0.0254 * 0.0254)
        } else {
            ("sq ft", 1. / 144.)
        };
        let mut out = "\u{feff}".as_bytes().to_vec();
        out.extend(format!(
            "Room,Floor,Group,Size,Interior ({unit}),Standard ({unit}),Living,Conditioned,In Total\r\n"
        ).into_bytes());
        let answer = |yes| if yes { "Yes" } else { "No" };
        for room in &self.rooms {
            for cell in [
                &room.name,
                &self.floors[room.floor],
                &room.group,
                &room.size,
            ] {
                csv_text(&mut out, cell).ok()?;
                out.push(b',');
            }
            out.extend(
                format!(
                    "{:.2},{:.2},{},{},{}\r\n",
                    room.interior * scale,
                    room.standard * scale,
                    answer(room.living),
                    answer(room.conditioned),
                    answer(room.counted)
                )
                .into_bytes(),
            );
        }
        Some(out)
    }

    fn fill<'a>(list: ReportList<'_>, rows: impl Iterator<Item = &'a [CString]>) -> Option<()> {
        for (index, cells) in rows.enumerate() {
            let first = cells.first()?;
            let row = list.insert_row(index as i32, &label(first), None)?;
            for (column, cell) in cells.iter().enumerate().skip(1) {
                list.set_cell(row, column as i32, &label(cell));
            }
        }
        list.live().then_some(())
    }

    fn open(
        &self,
        window: DialogWindow<'_>,
        totals: ReportList<'_>,
        rooms: ReportList<'_>,
    ) -> Option<()> {
        totals.configure();
        rooms.configure();
        totals.single_selection(true);
        rooms.single_selection(true);
        let headings = self.headings();
        let columns: Vec<_> = headings
            .iter()
            .enumerate()
            .map(|(i, title)| ReportColumn {
                title,
                width: match i {
                    0 => 180,
                    1 => 60,
                    _ => 105,
                },
                align: if i == 0 {
                    ColumnAlign::Left
                } else {
                    ColumnAlign::Right
                },
            })
            .collect();
        let details: Vec<_> = ROOM_HEADINGS
            .into_iter()
            .zip([165, 120, 145, 130, 95, 95, 60, 85])
            .enumerate()
            .map(|(i, (title, width))| ReportColumn {
                title,
                width,
                align: if matches!(i, 4 | 5) {
                    ColumnAlign::Right
                } else {
                    ColumnAlign::Left
                },
            })
            .collect();
        if !totals.replace_columns(&columns) || !rooms.replace_columns(&details) {
            return None;
        }
        window.title(wide_str!("Area Analysis"));
        window.child_text(14, &label(&self.overview()));
        window.child_text(
            16,
            wide_str!("Select an area to list its rooms on every floor."),
        );
        window.child_text(1, wide_str!("Export CSV..."));
        window.enable_child(1, !self.rooms.is_empty());
        let rows: Vec<_> = self.groups.iter().map(|g| self.group_cells(g)).collect();
        Self::fill(totals, rows.iter().map(Vec::as_slice))
    }

    fn show(&mut self, window: DialogWindow<'_>, list: ReportList<'_>, index: i32) -> Option<()> {
        self.shown = index;
        let redraw = list.refill()?;
        let group = usize::try_from(index)
            .ok()
            .and_then(|i| self.groups.get(i))?;
        let caption = format!(
            "{}   ({})",
            group.name.to_string_lossy(),
            plural(group.rooms.len(), "room")
        );
        window.child_text(15, &label(&owned_text(caption)));
        let rows: Vec<_> = group
            .rooms
            .iter()
            .map(|&i| self.room_cells(&self.rooms[i]))
            .collect();
        Self::fill(list, rows.iter().map(|row| row.as_slice()))?;
        std::mem::drop(redraw);
        Some(())
    }

    /// # Safety
    /// Resource 235 dispatches its own messages to this handler.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        const INIT: u32 = 272;
        const COMMAND: u32 = 273;
        const NOTIFY: u32 = 78;
        const SIZE: u32 = 5;
        const LEAST_SIZE: u32 = 36;
        if !matches!(msg, INIT | COMMAND | NOTIFY | SIZE | LEAST_SIZE) {
            return 0;
        }
        if msg == COMMAND && wp as u16 == 2 {
            window.end_with(2);
            return 1;
        }
        // SAFETY: resource 235 owns both standard list views.
        let lists = unsafe {
            (
                ReportList::attach(window, 10),
                ReportList::attach(window, 11),
            )
        };
        let (Some(totals), Some(rooms)) = lists else {
            if msg == INIT {
                window.end_with(2);
            }
            return 0;
        };
        match msg {
            INIT => {
                self.layout = unsafe { dialog_layout(window.handle, &AREA_ANCHORS) };
                let last = self.groups.len() as i32 - 1;
                if self.open(window, totals, rooms).is_none()
                    || self.show(window, rooms, last).is_none()
                {
                    window.end_with(2);
                    return 0;
                }
                totals.select(last);
                totals.focus();
                0
            }
            SIZE | LEAST_SIZE => {
                i64::from(unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) })
            }
            NOTIFY => {
                if let Some(ReportEvent::Changed) = unsafe { totals.event(wp, lp) } {
                    if let Some(index) = totals.selected().filter(|&i| i != self.shown) {
                        if self.show(window, rooms, index).is_none() {
                            window.end_with(2);
                        }
                    }
                }
                0
            }
            _ => match wp as u16 {
                1 => {
                    window.end_with(1);
                    1
                }
                12 => {
                    let copied = ClipboardBlock::text(&self.text()).is_some_and(|block| {
                        // SAFETY: the block is independent of the editor and
                        // the clipboard owns it only on success.
                        window.is_live() && unsafe { block.give_to(window.handle) }
                    });
                    window.child_text(
                        16,
                        if copied {
                            wide_str!("Copied the area analysis.")
                        } else {
                            wide_str!("Could not copy the area analysis.")
                        },
                    );
                    1
                }
                _ => 0,
            },
        }
    }
}

const ROOM_HEADINGS: [&CStr; 8] = [
    c"Room",
    c"Floor",
    c"Group",
    c"Interior Size",
    c"Interior",
    c"Standard",
    c"Living",
    c"Conditioned",
];

static AREA_ANCHORS: [DialogAnchor; 8] = [
    DialogAnchor {
        id: 10,
        flags: GROW_X,
    },
    DialogAnchor {
        id: 11,
        flags: GROW_X | GROW_Y,
    },
    DialogAnchor {
        id: 14,
        flags: GROW_X,
    },
    DialogAnchor {
        id: 15,
        flags: GROW_X,
    },
    DialogAnchor {
        id: 16,
        flags: GROW_X | MOVE_Y,
    },
    DialogAnchor {
        id: 12,
        flags: MOVE_X | MOVE_Y,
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

unsafe fn analyze_areas(by: Grouping) {
    let report = {
        let (library, drawing) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        };
        let summary = room_areas(library, drawing);
        AreaAnalysis::new(library, drawing, summary.view(), by)
    };
    if report.rooms.is_empty() {
        unsafe {
            tell("No enclosed rooms were found. Close the walls around a room, then try again.")
        };
        return;
    }
    // SAFETY: the report owns its rows. Resource 235 matches the handler.
    let (result, report) =
        unsafe { run_form(app().main.get(), 235, report, AreaAnalysis::message) };
    if result != 1 {
        return;
    }
    let extension: Vec<_> = ".csv".encode_utf16().collect();
    let name = export_name(
        &DrawingPath::current(&app()),
        c"",
        c"Area Analysis",
        &extension,
    )
    .unwrap_or_default();
    let target = unsafe { choose_file(name.units(), true, "csv", "Spreadsheet (*.csv)\0*.csv\0") };
    let Some(target) = target else {
        return;
    };
    let saved = report.csv().is_some_and(|bytes| {
        StagedFile::create(&target).is_some_and(|file| file.write_all(&bytes))
    });
    if !saved {
        unsafe {
            tell("Could not save the area analysis. Check that the file is not open and the folder is writable.")
        };
    }
}

// Shared project text

pub(crate) const DESIGNATIONS: [(&CStr, &str); 6] = [
    (c"project_name", "Project name"),
    (c"project_number", "Project number"),
    (c"client_name", "Client"),
    (c"site_address", "Site address"),
    (c"designer_name", "Designer"),
    (c"issue_status", "Issue status"),
];

const GENERAL_NOTES: [(&CStr, &str, &CStr); 6] = [
    (
        c"note_dimensions",
        "Check dimensions on site",
        c"Check all dimensions on site before starting work. Do not scale from this drawing.",
    ),
    (
        c"note_conflicts",
        "Report conflicts",
        c"Report any conflict between drawings to the designer before continuing.",
    ),
    (
        c"note_codes",
        "Follow local codes",
        c"All work must meet the local building code and permit conditions.",
    ),
    (
        c"note_existing",
        "Protect existing work",
        c"Protect existing finishes and services that will remain.",
    ),
    (
        c"note_structure",
        "Confirm structural work",
        c"Have structural sizes and connections confirmed by a qualified professional.",
    ),
    (
        c"note_openings",
        "Confirm rough openings",
        c"Confirm rough openings with the manufacturer before framing.",
    ),
];

pub(crate) fn macro_list(drawing: PlanRef<'_>) -> PlanRef<'_> {
    drawing.settings().field(c"textMacros")
}

pub(crate) fn find_macro<'a>(list: PlanRef<'a>, name: &CStr) -> Option<PlanRef<'a>> {
    list.children().find(|row| row.is(c"name", name))
}

/// Longer or multiline text belongs in the full macro editor.
fn fits_field(value: &CStr) -> bool {
    let bytes = value.to_bytes();
    bytes.len() <= 1000 && !bytes.iter().any(|b| matches!(b, b'\r' | b'\n'))
}

/// Add or update named values in one step. Refuse the whole change if the
/// list has an unexpected type or would pass its limit.
pub(crate) fn set_macros(mut drawing: PlanEdit<'_>, values: &[(CString, CString)]) -> bool {
    if values.is_empty() || drawing.view().settings().kind() != OBJECT {
        return false;
    }
    let list = macro_list(drawing.view());
    let added = values
        .iter()
        .filter(|(name, _)| find_macro(list, name).is_none())
        .count() as i32;
    if !matches!(list.kind(), ARRAY | NIL) || list.count() + added > MACRO_LIMIT {
        return false;
    }
    let mut settings = drawing.field(c"settings");
    let mut list = settings.ensure_array(c"textMacros");
    for (name, value) in values {
        let old = list.view().children().position(|row| row.is(c"name", name));
        let mut row = match old {
            Some(index) => list.at(index as i32),
            None => list.append_object(),
        };
        if old.is_none() {
            row.set_text(c"name", name);
        }
        let live = smart_macros::live_source(value);
        let bytes = value.to_bytes_with_nul();
        let plain = bytes
            .strip_prefix(smart_macros::LIVE_SIGN.as_bytes())
            .and_then(|rest| CStr::from_bytes_with_nul(rest).ok());
        row.set_text(c"value", live.or(plain).unwrap_or(value));
        if live.is_some() {
            row.set_flag(smart_macros::LIVE, true);
        } else {
            row.unset(smart_macros::LIVE);
        }
        row.unset(smart_macros::OBJECT);
    }
    true
}

unsafe fn edit_designations() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let mut fields = InspectorFields::default();
    let mut draft = json::Owned::empty_object();
    let mut original = Vec::new();
    let mut notes = Vec::new();
    {
        let list = macro_list(unsafe { PlanRef::from_raw(plan()) });
        for (name, title) in DESIGNATIONS {
            let old = find_macro(list, name).map_or(c"", |row| row.text(c"value"));
            if fits_field(old) {
                draft.edit().set_text(name, old);
                fields.add(wide_str!("Project"), name, &wide_text(title), LABEL);
                original.push((name, old.to_owned()));
            }
        }
        for (name, title, value) in GENERAL_NOTES {
            if find_macro(list, name).is_none() {
                draft.edit().set_flag(name, false);
                fields.add(
                    wide_str!("General Notes"),
                    name,
                    &wide_text(title),
                    CHECK_BOX,
                );
                notes.push((name, value));
            }
        }
    }
    if original.is_empty() && notes.is_empty() {
        unsafe { tell("These designations are already set. Edit them with Text Macros.") };
        return;
    }
    if !unsafe { fields.edit(wide_str!("Project Designations"), &mut draft) }
        || !unsafe { mark.current() }
    {
        return;
    }
    let draft = draft.view();
    let mut values: Vec<_> = original
        .into_iter()
        .filter(|(name, old)| draft.text(name) != old.as_c_str())
        .map(|(name, _)| (name.to_owned(), draft.text(name).to_owned()))
        .collect();
    values.extend(
        notes
            .into_iter()
            .filter(|(name, _)| draft.flag(name))
            .map(|(name, value)| (name.to_owned(), value.to_owned())),
    );
    if values.is_empty() {
        return;
    }
    if !set_macros(unsafe { PlanEdit::from_raw(plan()) }, &values) {
        unsafe { tell("The plan can hold up to 1,024 text designations. Nothing was changed.") };
        return;
    }
    unsafe { publish(c"Project designations", true) };
}

// Saved view presets

type Visibility = &'static [(&'static CStr, bool)];
const VIEW_PRESETS: [(&CStr, Visibility); 5] = [
    (
        c"Presentation Plan",
        &[
            (c"rooms", true),
            (c"room-labels", true),
            (c"furniture", true),
            (c"objects", true),
            (c"plants", true),
            (c"dimensions", false),
            (c"dimensions-auto", false),
            (c"door-labels", false),
            (c"window-labels", false),
            (c"opening-headers", false),
            (c"cad-construction", false),
            (c"schedules", false),
            (c"cameras", false),
            (c"walk-paths", false),
            (c"section-markers", false),
            (c"framing", false),
            (c"framing-labels", false),
            (c"framing-lines", false),
            (c"electrical", false),
            (c"electrical-wiring", false),
            (c"plumbing", false),
            (c"hvac", false),
            (c"roof", false),
            (c"roof-trim", false),
        ],
    ),
    (
        c"Area Plan",
        &[
            (c"rooms", true),
            (c"room-labels", true),
            (c"room-dims", true),
            (c"living-area", true),
            (c"schedules", true),
            (c"objects", false),
            (c"furniture", false),
            (c"plants", false),
            (c"cabinet-labels", false),
            (c"cameras", false),
            (c"walk-paths", false),
            (c"framing", false),
            (c"framing-labels", false),
            (c"framing-lines", false),
            (c"electrical", false),
            (c"electrical-wiring", false),
            (c"plumbing", false),
            (c"hvac", false),
            (c"roof", false),
            (c"roof-trim", false),
        ],
    ),
    (
        c"Opening Plan",
        &[
            (c"doors", true),
            (c"windows", true),
            (c"door-labels", true),
            (c"window-labels", true),
            (c"opening-headers", true),
            (c"schedules", true),
            (c"rooms", false),
            (c"objects", false),
            (c"furniture", false),
            (c"plants", false),
            (c"cameras", false),
            (c"electrical", false),
            (c"electrical-wiring", false),
            (c"plumbing", false),
            (c"hvac", false),
            (c"roof", false),
            (c"roof-trim", false),
        ],
    ),
    (
        c"Ceiling and Lighting Plan",
        &[
            (c"ceiling-lines", true),
            (c"ceiling-planes", true),
            (c"electrical", true),
            (c"electrical-wiring", true),
            (c"light-sources", true),
            (c"rooms", false),
            (c"objects", false),
            (c"furniture", false),
            (c"plumbing", false),
            (c"hvac", false),
            (c"roof", false),
            (c"roof-trim", false),
        ],
    ),
    (
        c"Site and Planting Plan",
        &[
            (c"site", true),
            (c"terrain", true),
            (c"contours", true),
            (c"plants", true),
            (c"plant-labels", true),
            (c"decks", true),
            (c"rooms", false),
            (c"room-labels", false),
            (c"room-dims", false),
            (c"furniture", false),
            (c"cabinets", false),
            (c"cabinet-labels", false),
            (c"electrical", false),
            (c"electrical-wiring", false),
            (c"plumbing", false),
            (c"hvac", false),
        ],
    ),
];

fn same_name(a: &CStr, b: &CStr) -> bool {
    a.to_bytes().eq_ignore_ascii_case(b.to_bytes())
}

/// Presets whose names are not used yet, including the supplied views of a
/// blank plan. Each entry owns its layer choices.
fn missing_views(library: PlanRef<'_>, drawing: PlanRef<'_>) -> Vec<(CString, json::Owned)> {
    let sets = drawing.field(c"layerSets");
    let used = |name: &CStr| {
        sets.children()
            .any(|set| same_name(set.text(c"name"), name))
    };
    let mut views = Vec::new();
    for (name, layers) in VIEW_PRESETS {
        let mut overrides = json::Owned::empty_object();
        for (layer, visible) in layers {
            overrides.edit().set_flag(layer, *visible);
        }
        views.push((name.to_owned(), overrides));
    }
    let stock = library
        .field(c"templates")
        .find_id(c"blank")
        .property(c"plan.layerSets");
    for set in stock.children().filter(|set| set.id() != c"working") {
        let name = set.text(c"name");
        if let Some(overrides) = set.field(c"overrides").duplicate() {
            if !name.is_empty() && !views.iter().any(|(other, _)| same_name(other, name)) {
                views.push((name.to_owned(), overrides));
            }
        }
    }
    views.retain(|(name, _)| !used(name));
    views
}

fn append_views(mut drawing: PlanEdit<'_>, views: Vec<(CString, json::Owned)>) -> bool {
    let sets = drawing.view().field(c"layerSets");
    if views.is_empty()
        || !matches!(sets.kind(), ARRAY | NIL)
        || sets.count() as usize + views.len() > MAX_LAYER_SETS as usize
    {
        return false;
    }
    for (name, overrides) in views {
        let mut set = drawing.append_entity(c"layerSets", None);
        if set.view().is_null() {
            return false;
        }
        set.set_text(c"name", &name);
        set.replace(c"overrides", overrides);
    }
    true
}

fn slot(index: usize) -> CString {
    owned_text(format!("item{index}"))
}

unsafe fn add_views() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let views = unsafe {
        missing_views(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    if views.is_empty() {
        unsafe { tell("This plan already has every standard view.") };
        return;
    }
    let mut fields = InspectorFields::default();
    let mut draft = json::Owned::empty_object();
    for (i, (name, _)) in views.iter().enumerate() {
        let key = slot(i);
        draft.edit().set_flag(
            &key,
            VIEW_PRESETS
                .iter()
                .any(|(preset, _)| *preset == name.as_c_str()),
        );
        fields.add(wide_str!("Views"), &key, &label(name), CHECK_BOX);
    }
    if !unsafe { fields.edit(wide_str!("Add Saved View Presets"), &mut draft) }
        || !unsafe { mark.current() }
    {
        return;
    }
    let chosen: Vec<_> = views
        .into_iter()
        .enumerate()
        .filter(|(i, _)| draft.view().flag(&slot(*i)))
        .map(|(_, view)| view)
        .collect();
    if chosen.is_empty() {
        return;
    }
    let count = chosen.len();
    let ok = append_views(unsafe { PlanEdit::from_raw(plan()) }, chosen);
    if unsafe { publish(c"Add saved view presets", ok) } {
        unsafe {
            tell(&format!(
                "Added {}. Switch to one with Saved Plan Views.",
                plural(count, "saved view")
            ))
        };
    }
}

// Live schedules

fn missing_schedules(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: &CStr,
) -> Vec<(CString, CString)> {
    let placed = drawing.field(c"planSchedules");
    library
        .field(c"schedules")
        .children()
        .filter(|row| !row.id().is_empty())
        .filter(|row| {
            !placed
                .children()
                .any(|item| item.is(c"levelId", level) && item.is(c"scheduleId", row.id()))
        })
        .map(|row| (row.id().to_owned(), row.text(c"title").to_owned()))
        .collect()
}

unsafe fn place_schedules() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let (level, choices) = {
        let (library, drawing) = unsafe {
            (
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            )
        };
        let level = drawing.field(c"levels").at(app().level.get()).id();
        (level.to_owned(), missing_schedules(library, drawing, level))
    };
    if level.is_empty() || choices.is_empty() {
        unsafe { tell("Every standard schedule is already on this floor.") };
        return;
    }
    let mut fields = InspectorFields::default();
    let mut draft = json::Owned::empty_object();
    for (i, (key, title)) in choices.iter().enumerate() {
        let usual = matches!(
            key.to_bytes(),
            b"door-schedule" | b"window-schedule" | b"room-schedule"
        );
        draft.edit().set_flag(&slot(i), usual);
        fields.add(wide_str!("Schedules"), &slot(i), &label(title), CHECK_BOX);
    }
    if !unsafe { fields.edit(wide_str!("Place Standard Schedules"), &mut draft) } {
        return;
    }
    let chosen: Vec<_> = choices
        .into_iter()
        .enumerate()
        .filter(|(i, _)| draft.view().flag(&slot(*i)))
        .map(|(_, (key, _))| key)
        .collect();
    if chosen.is_empty() || !unsafe { enter_plan(&mark) } {
        return;
    }
    let ok = chosen.iter().all(|key| {
        // Keep each room on its own row. Combine matching items elsewhere.
        let combine = !key.to_bytes().starts_with(b"room-");
        // SAFETY: both names are owned here and the plan is editable. Each
        // call measures the previous tables, so none of them overlap.
        !unsafe {
            plan_schedule(
                plan(),
                level.as_ptr().cast_mut(),
                key.as_ptr().cast_mut(),
                combine,
            )
        }
        .is_null()
    });
    if unsafe { publish(c"Place standard schedules", ok) } {
        unsafe {
            fit_plan();
            redraw();
        }
    }
}

// Transfer from another plan

/// Names inside `%name%`, in the order that text expansion resolves them.
pub(crate) fn references(text: &CStr) -> Vec<CString> {
    let mut names = Vec::new();
    let mut rest = text.to_bytes();
    while let Some(start) = rest.iter().position(|&c| c == b'%') {
        rest = &rest[start + 1..];
        let Some(end) = rest.iter().position(|&c| c == b'%') else {
            break;
        };
        if valid_macro_name(&rest[..end]) {
            names.push(owned_text(&rest[..end]));
            rest = &rest[end + 1..];
        }
    }
    names
}

/// Built-in names expand even without a plan.
fn built_in(name: &CStr) -> bool {
    let token = owned_text(macro_reference(name.to_bytes()));
    expanded_text(PlanRef::empty(), c"", &token) != token
}

pub(crate) fn transferable_macro(row: PlanRef<'_>) -> bool {
    let (name, value) = (row.text(c"name"), row.text(c"value"));
    valid_macro_name(name.to_bytes())
        && !built_in(name)
        && value.to_string_lossy().encode_utf16().count() <= NOTE_MAX_TEXT as usize
}

/// What a macro stands for. A live one is compared by its expression, since
/// its text depends on the object it describes.
fn meaning(plan: PlanRef<'_>, row: PlanRef<'_>) -> (bool, CString) {
    let value = row.text(c"value");
    if row.flag(smart_macros::LIVE) {
        (true, value.to_owned())
    } else {
        (false, expanded_text(plan, c"", value))
    }
}

struct MacroMerge {
    /// New rows only, already using their final names.
    added: json::Owned,
    /// Old and new names for references in the incoming content.
    renames: Vec<(CString, CString)>,
}

/// Decide a name for every wanted designation and everything it refers to.
/// An existing name is never overwritten.
fn merge_macros(
    source: PlanRef<'_>,
    dest: PlanRef<'_>,
    wanted: impl IntoIterator<Item = CString>,
) -> Result<MacroMerge, &'static str> {
    let mut incoming: HashMap<&CStr, PlanRef<'_>> = HashMap::new();
    for row in macro_list(source)
        .children()
        .filter(|&row| transferable_macro(row))
    {
        incoming
            .entry(row.text(c"name"))
            .or_insert(row);
    }
    let list = macro_list(dest);
    if !matches!(list.kind(), ARRAY | NIL) || dest.settings().kind() != OBJECT {
        return Err("This plan's text designations could not be read. Nothing was changed.");
    }
    let mut current: HashMap<&CStr, PlanRef<'_>> = HashMap::new();
    for row in list.children() {
        current
            .entry(row.text(c"name"))
            .or_insert(row);
    }
    let mut queue: Vec<_> = wanted.into_iter().collect();
    let mut names = BTreeSet::new();
    while let Some(name) = queue.pop() {
        if let Some(row) = incoming.get(name.as_c_str()) {
            if names.insert(name) {
                queue.extend(references(row.text(c"value")));
            }
        }
    }
    let mut taken: HashSet<CString> = incoming
        .keys()
        .chain(current.keys())
        .map(|&name| name.to_owned())
        .collect();
    let mut added = json::Owned::empty_array();
    let mut renames = Vec::new();
    for name in names {
        let row = incoming[name.as_c_str()];
        let value = row.text(c"value");
        let mut target = name.clone();
        if let Some(old) = current.get(name.as_c_str()) {
            let wanted = meaning(source, row);
            if old.is(c"value", value) && meaning(dest, *old) == wanted {
                continue;
            }
            let base = &name.to_bytes()[..name.to_bytes().len().min(240)];
            let numbered = |other: &CStr| {
                other
                    .to_bytes()
                    .strip_prefix(base)
                    .and_then(|s| s.strip_prefix(b"_"))
                    .is_some_and(|s| !s.is_empty() && s.iter().all(u8::is_ascii_digit))
            };
            // Reuse the copy made by an earlier transfer.
            let earlier = current
                .iter()
                .filter(|(other, _)| numbered(other) && !incoming.contains_key(*other))
                .filter(|(_, row)| meaning(dest, **row) == wanted)
                .map(|(&other, _)| other)
                .min();
            if let Some(other) = earlier {
                renames.push((name, other.to_owned()));
                continue;
            }
            target = (2..)
                .map(|n| owned_text([base, format!("_{n}").as_bytes()].concat()))
                .find(|next| !taken.contains(next))
                .expect("the counter always finds a free name");
            taken.insert(target.clone());
            renames.push((name, target.clone()));
        }
        let mut rows = added.edit();
        let mut copy = rows.append_object();
        copy.set_text(c"name", &target);
        copy.set_text(c"value", value);
        if row.flag(smart_macros::LIVE) {
            copy.set_flag(smart_macros::LIVE, true);
            // A chosen object only makes sense in a plan that has it.
            let object = row.field(smart_macros::OBJECT);
            if !object.is_null() && target_row(dest, object).is_some() {
                copy.copy_value(smart_macros::OBJECT, object);
            }
        }
    }
    if list.count() + added.view().count() > MACRO_LIMIT {
        return Err("The plan can hold up to 1,024 text designations. Nothing was changed.");
    }
    let mut none = json::Owned::empty_array();
    for (old, new) in &renames {
        if !rename_references(none.edit(), added.edit(), old, new) {
            return Err("A renamed designation makes its text too long. Nothing was changed.");
        }
    }
    Ok(MacroMerge { added, renames })
}

/// Compare details by meaning. Layer, picture, style and designation names
/// can receive new IDs in another plan without changing the drawing.
pub(crate) struct Fingerprint<'a> {
    library: PlanRef<'a>,
    plan: PlanRef<'a>,
    pictures: RefCell<HashMap<CString, u64>>,
    /// Compare notes as written, with the names of their designations.
    literal: bool,
}

pub(crate) const HASH_START: u64 = 14695981039346656037;

/// Add every byte, so that a small difference reaches the whole hash.
fn hash_number(seed: u64, value: u64) -> u64 {
    fnv64(seed, value.to_le_bytes())
}

pub(crate) fn hash_bytes(seed: u64, bytes: &[u8]) -> u64 {
    fnv64(hash_number(seed, bytes.len() as u64), bytes.iter().copied())
}

impl<'a> Fingerprint<'a> {
    fn new(library: PlanRef<'a>, plan: PlanRef<'a>) -> Self {
        Self {
            library,
            plan,
            pictures: RefCell::default(),
            literal: false,
        }
    }

    pub(crate) fn literal(library: PlanRef<'a>, plan: PlanRef<'a>) -> Self {
        Self {
            literal: true,
            ..Self::new(library, plan)
        }
    }

    pub(crate) fn object(mut fields: Vec<(&[u8], u64)>) -> u64 {
        fields.sort_unstable();
        fields.iter().fold(HASH_START, |hash, (key, value)| {
            hash_number(hash_bytes(hash, key), *value)
        })
    }

    pub(crate) fn value(node: PlanRef<'_>, skip: &[&CStr]) -> u64 {
        let kind = hash_number(HASH_START, node.kind() as u64);
        match node.kind() {
            OBJECT => Self::object(
                node.children()
                    .filter_map(|child| Some((child.key()?, child)))
                    .filter(|(key, _)| !skip.contains(key))
                    .map(|(key, child)| (key.to_bytes(), Self::value(child, &[])))
                    .collect(),
            ),
            ARRAY => node
                .children()
                .fold(kind, |hash, child| hash_number(hash, Self::value(child, &[]))),
            STRING => hash_bytes(kind, node.as_text().to_bytes()),
            // Adding zero turns -0 into 0, as saving does.
            _ => hash_number(kind, (node.scalar_number() + 0.).to_bits()),
        }
    }

    fn picture(&self, id: &CStr) -> u64 {
        if let Some(&hash) = self.pictures.borrow().get(id) {
            return hash;
        }
        let row = self.plan.field(c"textures").find_id(id);
        let hash = Self::value(row, &[c"id"]);
        self.pictures.borrow_mut().insert(id.to_owned(), hash);
        hash
    }

    fn member(&self, row: PlanRef<'_>) -> u64 {
        let text = |value: &CStr| hash_bytes(HASH_START, value.to_bytes());
        let mut fields = Vec::new();
        for field in row.children() {
            let Some(key) = field.key() else { continue };
            let value = match key.to_bytes() {
                b"id" | b"levelId" | b"style" => continue,
                b"layer" => match user_layer(self.plan, field.as_text()) {
                    Some(layer) if !layer.is_null() => text(layer.text(c"name")),
                    // The transfer drops a layer that its plan does not define.
                    Some(_) => continue,
                    None => text(field.as_text()),
                },
                b"imageId" => {
                    let id = field.as_text();
                    if self.plan.field(c"textures").find_id(id).is_null() {
                        continue;
                    }
                    self.picture(id)
                }
                _ if MACRO_FIELDS.contains(&key) && field.kind() == STRING && !self.literal => {
                    text(&expanded_text(self.plan, c"", field.as_text()))
                }
                _ => Self::value(field, &[]),
            };
            fields.push((key.to_bytes(), value));
        }
        if row.is(c"kind", c"text") {
            let style = text_style(self.library, self.plan, row);
            fields.push((b"style", text(style.text(c"name"))));
        }
        Self::object(fields)
    }

    pub(crate) fn detail(&self, def: PlanRef<'_>) -> u64 {
        [c"shapes", c"texts"]
            .iter()
            .fold(HASH_START, |hash, group| {
                let rows = def.field(group);
                rows.children()
                    .fold(hash_number(hash, rows.count() as u64), |hash, row| {
                        hash_number(hash, self.member(row))
                    })
            })
    }
}

/// None for a standard layer. A missing custom layer gives an empty row.
fn user_layer<'a>(plan: PlanRef<'a>, layer: &CStr) -> Option<PlanRef<'a>> {
    let id = layer.to_bytes_with_nul().strip_prefix(b"user:")?;
    let id = CStr::from_bytes_with_nul(id).ok()?;
    let rows = plan.field(c"userLayers");
    Some(rows.find_id(id))
}

fn small(value: f64) -> bool {
    value.abs() < COORDINATE_LIMIT
}

fn sound_point(point: PlanRef<'_>) -> bool {
    point.kind() == OBJECT
        && [c"x", c"y"]
            .iter()
            .all(|key| small(point.number(key, f64::INFINITY)))
}

/// Check a definition from a file before any geometry code reads it.
pub(crate) fn usable_detail(def: PlanRef<'_>) -> bool {
    let groups = [def.field(c"shapes"), def.field(c"texts")];
    let members: usize = groups.iter().map(|rows| rows.count() as usize).sum();
    if def.kind() != OBJECT
        || !(1..=MEMBER_LIMIT).contains(&members)
        || groups
            .iter()
            .any(|rows| !matches!(rows.kind(), ARRAY | NIL))
    {
        return false;
    }
    let numbers = |row: PlanRef<'_>| {
        [c"r", c"rx", c"ry", c"size", c"width"]
            .iter()
            .all(|key| small(row.num(key)))
    };
    groups[0].children().all(|row| {
        let points = row.field(c"pts");
        row.kind() == OBJECT
            && points.kind() == ARRAY
            && points.count() > 0
            && points.children().all(sound_point)
            && numbers(row)
    }) && groups[1].children().all(|row| {
        row.kind() == OBJECT
            && row.is(c"kind", c"text")
            && sound_point(row.field(c"at"))
            && row
                .field(c"leaders")
                .children()
                .all(|leader| leader.field(c"pts").children().all(sound_point))
            && numbers(row)
    })
}

fn detail_texts(def: PlanRef<'_>) -> impl Iterator<Item = &CStr> {
    def.field(c"texts")
        .children()
        .flat_map(|row| MACRO_FIELDS.into_iter().map(move |key| row.text(key)))
}

pub(crate) fn detail_name(def: PlanRef<'_>) -> CString {
    let name = trimmed_name(def.text(c"name"));
    if name.is_empty() {
        return c"CAD detail".to_owned();
    }
    let mut end = name.to_bytes().len().min(400);
    while end < name.to_bytes().len() && name.to_bytes()[end] & 0xc0 == 0x80 {
        end -= 1;
    }
    owned_text(&name.to_bytes()[..end])
}

pub(crate) fn free_name(used: &HashSet<CString>, base: CString) -> CString {
    if !used.contains(&base) {
        return base;
    }
    (2..)
        .map(|n| owned_text([base.to_bytes(), format!(" ({n})").as_bytes()].concat()))
        .find(|name| !used.contains(name))
        .expect("the counter always finds a free name")
}

/// Copy only the finishes and pictures that the chosen details can reach.
fn copy_resources(source: PlanRef<'_>, clip: &mut json::Owned) {
    let mut wanted: HashSet<CString> = HashSet::new();
    let mut fresh: Vec<PlanRef<'_>> = Vec::new();
    let strings = |node: PlanRef<'_>, wanted: &mut HashSet<CString>| {
        for text in node.subtree().map(PlanRef::as_text) {
            let bytes = text.to_bytes();
            let bytes = bytes.strip_prefix(b"asset:").unwrap_or(bytes);
            if (1..=256).contains(&bytes.len()) {
                wanted.insert(owned_text(bytes));
            }
        }
    };
    strings(clip.view().field(c"cadBlockDefs"), &mut wanted);
    let finishes = source.field(c"customMaterials");
    let mut used = vec![false; finishes.count().max(0) as usize];
    loop {
        for (i, row) in finishes.children().enumerate() {
            if !used[i] && wanted.contains(row.id()) {
                used[i] = true;
                fresh.push(row);
            }
        }
        if fresh.is_empty() {
            break;
        }
        for row in fresh.drain(..) {
            strings(row, &mut wanted);
            if let Some(copy) = row.duplicate() {
                clip.edit()
                    .ensure_array(c"customMaterials")
                    .append_owned(copy);
            }
        }
    }
    for row in source.field(c"textures").children() {
        if wanted.contains(row.id()) {
            if let Some(copy) = row.duplicate() {
                clip.edit().ensure_array(c"textures").append_owned(copy);
            }
        }
    }
    clip.edit().copy_field(source, c"userLayers");
}

/// A complete, detached change. Preparing one never edits either plan.
pub(crate) struct Transfer {
    /// The clipboard form that the normal external paste accepts.
    pub(crate) clip: json::Owned,
    macros: json::Owned,
    renamed: usize,
    details: usize,
    present: usize,
}

impl Transfer {
    fn prepare(
        library: PlanRef<'_>,
        source: PlanRef<'_>,
        dest: PlanRef<'_>,
        details: &[i32],
        names: &[CString],
    ) -> Result<Self, &'static str> {
        Self::prepare_with(library, source, dest, details, names, false)
    }

    /// A repeat adds a detail even if this plan already has a matching one.
    pub(crate) fn prepare_with(
        library: PlanRef<'_>,
        source: PlanRef<'_>,
        dest: PlanRef<'_>,
        details: &[i32],
        names: &[CString],
        repeat: bool,
    ) -> Result<Self, &'static str> {
        let stored = dest.field(c"cadBlockDefs");
        if ![stored, dest.field(c"cadBlocks")]
            .iter()
            .all(|rows| matches!(rows.kind(), ARRAY | NIL))
        {
            return Err("This plan's CAD details could not be read. Nothing was changed.");
        }
        let here = Fingerprint::new(library, dest);
        let there = Fingerprint::new(library, source);
        let mut known: HashSet<u64> = stored.children().map(|def| here.detail(def)).collect();
        let mut used: HashSet<CString> = stored
            .children()
            .map(|def| def.text(c"name").to_owned())
            .collect();
        let mut wanted = names.to_vec();
        let mut defs = json::Owned::empty_array();
        let mut present = 0;
        for &index in details {
            let def = source.field(c"cadBlockDefs").at(index);
            if !usable_detail(def) {
                return Err("A selected CAD detail is empty or damaged. Nothing was changed.");
            }
            if !known.insert(there.detail(def)) && !repeat {
                present += 1;
                continue;
            }
            let mut copy = def.duplicate().ok_or("Could not copy a CAD detail.")?;
            wanted.extend(detail_texts(def).flat_map(references));
            let name = free_name(&used, detail_name(def));
            copy.edit().set_text(c"name", &name);
            used.insert(name);
            // A fresh ID can never select a different definition here.
            let id = std::iter::repeat_with(|| entity_name(b'c'))
                .find(|id| stored.find_id(id).is_null())
                .expect("new names are unique");
            copy.edit().set_text(c"id", &id);
            // Standalone details stay in the plan without a placed copy.
            copy.edit().set_flag(c"detail", true);
            for group in [c"shapes", c"texts"] {
                let mut edit = copy.edit();
                let mut rows = edit.field(group);
                for i in 0..rows.view().count() {
                    let mut row = rows.at(i);
                    // A dangling link must not pick up an unrelated item
                    // that happens to use the same ID in this plan.
                    if user_layer(source, row.view().text(c"layer")).is_some_and(PlanRef::is_null) {
                        row.unset(c"layer");
                    }
                    let image = row.view().text(c"imageId");
                    if !image.is_empty() && source.field(c"textures").find_id(image).is_null() {
                        row.unset(c"imageId");
                    }
                    if group == c"texts" {
                        let style = text_style(library, source, row.view()).id().to_owned();
                        if !style.is_empty() {
                            row.set_text(c"style", &style);
                        }
                    }
                }
            }
            defs.edit().append_owned(copy);
        }
        let count = defs.view().count();
        if count as usize > TRANSFER_LIMIT {
            return Err("Transfer up to 512 CAD details at a time. Nothing was changed.");
        }
        if stored.count() + count > DETAIL_LIMIT {
            return Err("This plan can hold up to 4,096 CAD details. Nothing was changed.");
        }
        let merged = merge_macros(source, dest, wanted)?;
        let mut none = json::Owned::empty_array();
        for i in 0..count {
            for (old, new) in &merged.renames {
                let mut list = defs.edit();
                let mut def = list.at(i);
                if def.view().field(c"texts").is_null() {
                    continue;
                }
                if !rename_references(def.field(c"texts"), none.edit(), old, new) {
                    return Err(
                        "A renamed designation makes a note too long. Nothing was changed.",
                    );
                }
            }
        }
        let mut clip = json::Owned::empty_object();
        let mut edit = clip.edit();
        // No document uses a negative number, so the paste treats every
        // layer, style, picture and finish as coming from another plan.
        edit.set_number(c"instance", -1.);
        edit.replace_object(c"settings");
        let mut settings = edit.field(c"settings");
        settings.copy_value(c"textStyles", text_styles(library, source));
        // The paste follows placed blocks to their definitions and layers.
        // These temporary blocks are removed before the edit is committed.
        for (i, def) in defs.view().children().enumerate() {
            let mut rows = edit.ensure_array(c"cadBlocks");
            let mut block = rows.append_object();
            block.set_text(c"id", &slot(i));
            block.set_text(c"levelId", c"source");
            block.set_text(c"def", def.id());
            block.set_point(c"at", V::default());
        }
        edit.replace(c"cadBlockDefs", defs);
        copy_resources(source, &mut clip);
        Ok(Self {
            clip,
            renamed: merged.renames.len(),
            macros: merged.added,
            details: count as usize,
            present,
        })
    }

    fn is_empty(&self) -> bool {
        self.details == 0 && self.macros.view().count() == 0
    }

    fn summary(&self) -> String {
        let mut text = format!(
            "Add {} and {} to this plan?",
            plural(self.details, "CAD detail"),
            plural(self.macros.view().count() as usize, "text designation")
        );
        if self.details > 0 {
            text += "\n\nInsert the new details with CAD Detail Management.";
        }
        if self.renamed > 0 {
            text += &format!(
                "\n\n{} with different text will use a numbered name. Existing text will not change.",
                plural(self.renamed, "designation")
            );
        }
        if self.present > 0 {
            text += &format!(
                "\n\n{} already in this plan will be skipped.",
                plural(self.present, "detail")
            );
        }
        text
    }

    /// # Safety
    /// The active drawing is exclusively editable. On false, the caller must
    /// restore the current history step.
    pub(crate) unsafe fn apply(mut self) -> bool {
        if self.macros.view().count() > 0 {
            let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
            let mut settings = drawing.field(c"settings");
            let mut list = settings.ensure_array(c"textMacros");
            if list.view().is_null() {
                return false;
            }
            list.append_rows(self.macros);
        }
        if self.details == 0 {
            return true;
        }
        let Some(rows) = (unsafe { paste_entities(self.clip.edit(), V::default(), false) }) else {
            return false;
        };
        // The paste selected the temporary blocks. Forget their addresses
        // before removing the rows, starting with the last one.
        app().clear_selection();
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let mut blocks = drawing.field(c"cadBlocks");
        for row in rows.iter().rev() {
            if row.group != c"cadBlocks" || row.index + 1 != blocks.view().count() {
                return false;
            }
            blocks.remove(row.index);
        }
        rows.len() == self.details
    }
}

fn check_source(source: PlanRef<'_>) -> Result<(), &'static str> {
    if source.kind() != OBJECT
        || !matches!(source.num(c"version"), 1.0 | 2.0)
        || source.field(c"walls").kind() != ARRAY
    {
        return Err("This file is not a supported HomeCraft plan.");
    }
    let (details, macros) = (source.field(c"cadBlockDefs"), macro_list(source));
    if !matches!(details.kind(), ARRAY | NIL) || !matches!(macros.kind(), ARRAY | NIL) {
        return Err("The details in this file could not be read.");
    }
    if details.count() > DETAIL_LIMIT || macros.count() > MACRO_LIMIT {
        return Err("This file has too many details or text designations to transfer.");
    }
    Ok(())
}

/// What each row of the transfer list copies.
#[derive(Default)]
struct Selection {
    details: Vec<i32>,
    names: Vec<CString>,
}

fn transfer_choices(
    library: PlanRef<'_>,
    source: PlanRef<'_>,
    dest: PlanRef<'_>,
) -> (Vec<ListChoice>, Vec<Selection>) {
    let here = Fingerprint::new(library, dest);
    let there = Fingerprint::new(library, source);
    let known: HashSet<u64> = dest
        .field(c"cadBlockDefs")
        .children()
        .map(|def| here.detail(def))
        .collect();
    let mut all = Selection::default();
    let mut rows = Vec::new();
    let mut picks = Vec::new();
    let mut add_row = |name: &CStr, hint: &CStr, on: bool, pick: Selection| {
        // Leave room for the three general rows.
        rows.push(ListChoice::new(name, hint, picks.len() as i32 + 3, on));
        picks.push(pick);
    };
    for (i, def) in source.field(c"cadBlockDefs").children().enumerate() {
        let usable = usable_detail(def);
        let fresh = usable && !known.contains(&there.detail(def));
        let hint = if fresh {
            format!(
                "CAD detail: {}, {}",
                plural(def.field(c"shapes").count() as usize, "shape"),
                plural(def.field(c"texts").count() as usize, "text note")
            )
        } else if usable {
            "CAD detail: already in this plan".into()
        } else {
            "CAD detail: empty or damaged".into()
        };
        let mut pick = Selection::default();
        if fresh {
            pick.details.push(i as i32);
            all.details.push(i as i32);
        }
        add_row(&detail_name(def), &owned_text(hint), fresh, pick);
    }
    let mut seen = HashSet::new();
    for row in macro_list(source).children() {
        let name = row.text(c"name");
        if !transferable_macro(row) || !seen.insert(name) {
            continue;
        }
        let value = row.text(c"value");
        let old = find_macro(macro_list(dest), name);
        let same = old.is_some_and(|old| {
            old.is(c"value", value) && meaning(dest, old) == meaning(source, row)
        });
        let preview: String = value.to_string_lossy().chars().take(160).collect();
        let hint = if same {
            "Text designation: already in this plan".into()
        } else if old.is_some() {
            format!("Text designation, will be renamed: {preview}")
        } else {
            format!("Text designation: {preview}")
        };
        let mut pick = Selection::default();
        if !same {
            pick.names.push(name.to_owned());
            all.names.push(name.to_owned());
        }
        add_row(name, &owned_text(hint), !same, pick);
    }
    let details = plural(all.details.len(), "CAD detail");
    let names = plural(all.names.len(), "text designation");
    let (some_details, some_names) = (!all.details.is_empty(), !all.names.is_empty());
    let general = [
        (
            c"Everything new",
            format!("{details} and {names}"),
            some_details || some_names,
        ),
        (
            c"All new CAD details",
            format!("{details}, with the text designations they use"),
            some_details,
        ),
        (c"All new text designations", names, some_names),
    ];
    let mut choices: Vec<_> = general
        .into_iter()
        .enumerate()
        .map(|(i, (name, hint, on))| ListChoice::new(name, &owned_text(hint), i as i32, on))
        .collect();
    choices.extend(rows);
    let mut selections = vec![
        Selection {
            details: all.details.clone(),
            names: all.names.clone(),
        },
        Selection {
            details: all.details,
            names: Vec::new(),
        },
        Selection {
            details: Vec::new(),
            names: all.names,
        },
    ];
    selections.extend(picks);
    (choices, selections)
}

unsafe fn transfer_standards() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let path = unsafe { choose_file(&[], false, "house", "HomeCraft Plan (*.house)\0*.house\0") };
    let Some(path) = path else {
        return;
    };
    if !unsafe { mark.current() } {
        return;
    }
    if !path.has_extension(".house") {
        unsafe { tell("Choose a HomeCraft .house file.") };
        return;
    }
    let current = DrawingPath::current(&app());
    if !current.is_empty() && path.same_file_name(&current) {
        unsafe { tell("This plan is already open. Choose a different .house file.") };
        return;
    }
    // The file is read once into private storage. Later changes to it, or
    // to the open drawing, cannot affect the values being compared.
    let Some(source) = read_json_file(path.units()) else {
        unsafe {
            tell("Could not read this plan. Check the file format and the 32 MB size limit.")
        };
        return;
    };
    if let Err(message) = check_source(source.view()) {
        unsafe { tell(message) };
        return;
    }
    let (choices, picks) = unsafe {
        transfer_choices(
            PlanRef::from_raw(scene_library().data),
            source.view(),
            PlanRef::from_raw(plan()),
        )
    };
    if picks[0].details.is_empty() && picks[0].names.is_empty() {
        unsafe { tell("This file has no new CAD details or text designations.") };
        return;
    }
    let prompt = ChoicePrompt::new(
        wide_str!("Transfer from Another Plan"),
        choices,
        0,
        wide_str!("Review"),
    );
    let choice = unsafe { prompt.show(null_mut()) };
    let Some(pick) = usize::try_from(choice).ok().and_then(|i| picks.get(i)) else {
        return;
    };
    if !unsafe { mark.current() } {
        return;
    }
    let transfer = unsafe {
        Transfer::prepare(
            PlanRef::from_raw(scene_library().data),
            source.view(),
            PlanRef::from_raw(plan()),
            &pick.details,
            &pick.names,
        )
    };
    let transfer = match transfer {
        Ok(transfer) => transfer,
        Err(message) => {
            unsafe { tell(message) };
            return;
        }
    };
    if transfer.is_empty() {
        unsafe { tell("These items are already in this plan.") };
        return;
    }
    let mut message = wide_text(&transfer.summary());
    // OK and Cancel, with the information icon.
    let answer = unsafe {
        native_prompt(
            app().main.get(),
            message.as_mut_ptr(),
            wide_ptr!("Transfer from Another Plan"),
            1 | 64,
        )
    };
    if answer != 1 || !unsafe { mark.current() } {
        return;
    }
    let ok = unsafe { transfer.apply() };
    unsafe { publish(c"Transfer project standards", ok) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(source: &str) -> json::Owned {
        json::Owned::from_bytes(source.as_bytes()).unwrap()
    }

    fn names(list: PlanRef<'_>) -> Vec<String> {
        list.children()
            .map(|row| row.text(c"name").to_string_lossy().into_owned())
            .collect()
    }

    const NONE: PlanRef<'static> = PlanRef::empty();

    fn source() -> json::Owned {
        tree(
            r#"{"version":2,"walls":[],"levels":[{"id":"L"}],
            "userLayers":[{"id":"in","name":"Interior"}],
            "textures":[{"id":"t","name":"trace"},{"id":"other","name":"unused"}],
            "settings":{"textStyles":[{"id":"default","name":"Source","size":4}],
              "textMacros":[{"name":"job","value":"Mill %town%"},{"name":"town","value":"Leeds"},
                {"name":"date","value":"never"},{"name":"bad name","value":"x"},{"name":"free","value":"F"}]},
            "cadBlockDefs":[
              {"id":"d","name":"Sill","shapes":[
                {"kind":"line","layer":"user:in","imageId":"t","pts":[{"x":0,"y":0},{"x":10,"y":4}]},
                {"kind":"line","layer":"user:lost","imageId":"lost","pts":[{"x":0,"y":0},{"x":3,"y":4}]}]},
              {"id":"n","name":"Head","shapes":[{"kind":"line","pts":[{"x":0,"y":0},{"x":600,"y":4}]}],
                "texts":[{"kind":"text","text":"See %job%","size":4,"at":{"x":1,"y":1}}]}]}"#,
        )
    }

    fn dest() -> json::Owned {
        tree(
            r#"{"version":2,"walls":[],"levels":[{"id":"F","name":"Main"}],
            "userLayers":[{"id":"in","name":"Exterior"}],
            "settings":{"textMacros":[{"name":"town","value":"York"}]},
            "cadBlockDefs":[{"id":"d","name":"Sill","shapes":[{"kind":"line","pts":[{"x":0,"y":0},{"x":1,"y":1}]}]}],
            "cadBlocks":[{"id":"b","levelId":"F","def":"d","at":{"x":0,"y":0}}]}"#,
        )
    }

    #[test]
    fn references_follow_the_text_expansion_rules() {
        let found = |s: &CStr| references(s);
        assert_eq!(
            found(c"%a% and %b.c%"),
            [c"a".to_owned(), c"b.c".to_owned()]
        );
        assert_eq!(found(c"5% of %a%"), [c"a".to_owned()]);
        assert!(found(c"100% %1x% %").is_empty());
    }

    #[test]
    fn designations_keep_existing_text_and_rename_dependencies() {
        let (source, dest) = (source(), dest());
        let stamps = [source.view().stamp(0), dest.view().stamp(0)];
        let merged = merge_macros(source.view(), dest.view(), [c"job".to_owned()]).unwrap();
        assert_eq!(names(merged.added.view()), ["job", "town_2"]);
        assert!(merged.added.view().at(0).is(c"value", c"Mill %town_2%"));
        assert!(merged.added.view().at(1).is(c"value", c"Leeds"));
        assert_eq!(merged.renames, [(c"town".to_owned(), c"town_2".to_owned())]);
        assert_eq!(stamps, [source.view().stamp(0), dest.view().stamp(0)]);

        // A second transfer reuses the numbered copy.
        let mut after = dest.view().duplicate().unwrap();
        after
            .edit()
            .into_field(c"settings")
            .into_field(c"textMacros")
            .append_rows(merged.added);
        let again = merge_macros(source.view(), after.view(), [c"town".to_owned()]).unwrap();
        assert_eq!(again.added.view().count(), 0);
        assert_eq!(again.renames[0].1.as_c_str(), c"town_2");
    }

    #[test]
    fn renamed_designations_avoid_names_from_both_plans() {
        let source = tree(
            r#"{"settings":{"textMacros":[{"name":"a","value":"new"},{"name":"a_2","value":"two"}]}}"#,
        );
        let dest = tree(
            r#"{"settings":{"textMacros":[{"name":"a","value":"old"},{"name":"a_2","value":"new"},{"name":"a_3","value":"x"}]}}"#,
        );
        let wanted = [c"a".to_owned(), c"a_2".to_owned()];
        let merged = merge_macros(source.view(), dest.view(), wanted).unwrap();
        // a_2 is also an incoming name, so it cannot stand in for a.
        assert_eq!(names(merged.added.view()), ["a_4", "a_2_2"]);
    }

    #[test]
    fn built_in_invalid_and_excess_designations_are_refused() {
        let (source, mut dest) = (source(), dest());
        let wanted = [c"date".to_owned(), c"bad name".to_owned()];
        let merged = merge_macros(source.view(), dest.view(), wanted).unwrap();
        assert_eq!(merged.added.view().count(), 0);
        {
            let mut list = dest
                .edit()
                .into_field(c"settings")
                .into_field(c"textMacros");
            while list.view().count() < MACRO_LIMIT {
                let name = owned_text(format!("m{}", list.view().count()));
                list.append_object().set_text(c"name", &name);
            }
        }
        assert!(merge_macros(source.view(), dest.view(), [c"free".to_owned()]).is_err());
        let full = dest.view().stamp(0);
        let one = |name: &CStr| [(name.to_owned(), c"v".to_owned())];
        assert!(!set_macros(dest.edit(), &one(c"extra")));
        assert_eq!(dest.view().stamp(0), full);
        assert!(set_macros(dest.edit(), &one(c"town")));
        assert_eq!(macro_list(dest.view()).count(), MACRO_LIMIT);
        dest.edit()
            .field(c"settings")
            .set_text(c"textMacros", c"broken");
        assert!(!set_macros(dest.edit(), &one(c"town")));
        assert!(merge_macros(source.view(), dest.view(), [c"free".to_owned()]).is_err());
    }

    #[test]
    fn prepared_details_have_new_ids_and_only_the_resources_they_use() {
        with_test_editor(|| {
            let (source, dest) = (source(), dest());
            let stamps = [source.view().stamp(0), dest.view().stamp(0)];
            let ready = Transfer::prepare(NONE, source.view(), dest.view(), &[0, 1], &[]).unwrap();
            assert_eq!(stamps, [source.view().stamp(0), dest.view().stamp(0)]);
            assert_eq!((ready.details, ready.present, ready.renamed), (2, 0, 1));
            let clip = ready.clip.view();
            let defs = clip.field(c"cadBlockDefs");
            assert_eq!(names(defs), ["Sill (2)", "Head"]);
            assert!(defs.find_id(c"d").is_null() && defs.find_id(c"n").is_null());
            let shapes = defs.at(0).field(c"shapes");
            assert!(shapes.at(0).is(c"layer", c"user:in"));
            assert!(!shapes.at(1).has(c"layer") && !shapes.at(1).has(c"imageId"));
            assert_eq!(names(clip.field(c"textures")), ["trace"]);
            assert_eq!(names(ready.macros.view()), ["job", "town_2"]);
            assert!(defs.children().all(|def| def.flag(c"detail")));
        });
    }

    #[test]
    fn details_are_added_through_the_editor_without_id_conflicts() {
        with_test_editor(|| {
            let source = source();
            let mut dest = dest();
            let editor = app();
            let doc = Document {
                plan: dest.as_mut_ptr(),
                instance: 7,
                ..editor.doc.get()
            };
            let _restore = TemporaryCell::new(&editor.doc, doc);
            let ready = Transfer::prepare(NONE, source.view(), dest.view(), &[0, 1], &[]).unwrap();
            assert!(unsafe { ready.apply() });
            let plan = dest.view();
            assert_eq!(
                names(plan.field(c"cadBlockDefs")),
                ["Sill", "Sill (2)", "Head"]
            );
            // Only the block that was already placed remains. The new details
            // survive the cleanup that runs with every edit.
            assert_eq!(plan.field(c"cadBlocks").count(), 1);
            unsafe { normalize_cad(dest.as_mut_ptr()) };
            let plan = dest.view();
            let defs = plan.field(c"cadBlockDefs");
            assert_eq!(names(defs), ["Sill", "Sill (2)", "Head"]);
            assert!(!defs.at(0).has(c"detail"));
            assert!(defs.at(1).flag(c"detail") && defs.at(2).flag(c"detail"));
            // The colliding layer ID keeps both layers.
            assert_eq!(names(plan.field(c"userLayers")), ["Exterior", "Interior"]);
            let line = plan.field(c"cadBlockDefs").at(1).field(c"shapes").at(0);
            let layer = user_layer(plan, line.text(c"layer")).unwrap();
            assert!(layer.is(c"name", c"Interior"));
            let note = plan.field(c"cadBlockDefs").at(2).field(c"texts").at(0);
            assert_eq!(
                expanded_text(plan, c"", note.text(c"text")).as_c_str(),
                c"See Mill Leeds"
            );
            assert!(find_macro(macro_list(plan), c"town")
                .unwrap()
                .is(c"value", c"York"));

            // The same file has nothing new the second time.
            let again = Transfer::prepare(NONE, source.view(), plan, &[0, 1], &[]).unwrap();
            assert!(again.is_empty());
            assert_eq!(again.present, 2);
            app().clear_selection();
        });
    }

    #[test]
    fn damaged_files_and_details_are_refused() {
        assert!(check_source(source().view()).is_ok());
        for text in [
            r#"[]"#,
            r#"{"version":3,"walls":[]}"#,
            r#"{"version":2}"#,
            r#"{"version":2,"walls":[],"cadBlockDefs":{}}"#,
            r#"{"version":2,"walls":[],"settings":{"textMacros":"x"}}"#,
        ] {
            assert!(check_source(tree(text).view()).is_err(), "{text}");
        }
        for text in [
            r#"{"id":"a"}"#,
            r#"{"shapes":[]}"#,
            r#"{"shapes":{}}"#,
            r#"{"shapes":[1]}"#,
            r#"{"shapes":[{"kind":"line"}]}"#,
            r#"{"shapes":[{"kind":"line","pts":[{"x":1e9,"y":0}]}]}"#,
            r#"{"shapes":[{"kind":"line","pts":[{"x":1}]}]}"#,
            r#"{"texts":[{"kind":"text"}]}"#,
        ] {
            assert!(!usable_detail(tree(text).view()), "{text}");
        }
        let source = source();
        let broken = tree(r#"{"settings":{},"cadBlockDefs":"x"}"#);
        assert!(Transfer::prepare(NONE, source.view(), broken.view(), &[0], &[]).is_err());
        assert!(Transfer::prepare(NONE, source.view(), dest().view(), &[9], &[]).is_err());
    }

    #[test]
    fn areas_group_rooms_across_floors_and_leave_openings_out_of_totals() {
        let summary = tree(
            r#"{"floors":[
            {"name":"Main","rooms":[
              {"name":"Den","kind":"interior","type":"den","interior":14000,"standard":14400,"living":14400,"conditioned":14400},
              {"name":"=Shop","kind":"garage","type":"garage","interior":28000,"standard":28800,"living":0,"conditioned":0}]},
            {"name":"Upper","rooms":[
              {"name":"Study","kind":"interior","type":"den","interior":7000,"standard":7200,"living":7200,"conditioned":7200},
              {"name":"Hall","kind":"open-below","type":"void","interior":1400,"standard":1440,"living":1440,"conditioned":1440}]}]}"#,
        );
        let plan = tree(r#"{"roomTypeEdits":{"den":{"label":"Quiet room"}}}"#);
        let make = |by| AreaAnalysis::new(NONE, plan.view(), summary.view(), by);
        let report = make(Grouping::Category);
        let groups: Vec<_> = report.groups.iter().map(|g| g.name.as_c_str()).collect();
        assert_eq!(
            groups,
            [CATEGORIES[0], CATEGORIES[1], CATEGORIES[5], c"Total"]
        );
        assert_eq!(report.groups[0].floors, [14400., 7200.]);
        assert_eq!(report.total(), 50400.);
        assert_eq!((report.living, report.conditioned), (21600., 21600.));
        assert_eq!(report.groups[3].rooms.len(), 3);
        assert_eq!(report.share(&report.groups[0]).as_c_str(), c"42.9%");
        assert!(report.share(&report.groups[2]).is_empty());
        assert_eq!(
            report.headings().len(),
            report.group_cells(&report.groups[0]).len()
        );

        let types = make(Grouping::RoomType);
        assert_eq!(types.groups[0].name.as_c_str(), c"garage");
        assert_eq!(types.groups[1].name.as_c_str(), c"Quiet room");
        assert_eq!(types.groups[1].rooms.len(), 2);

        let csv = String::from_utf8(report.csv().unwrap()).unwrap();
        assert_eq!(csv.lines().count(), 5);
        assert!(csv.contains("100.00,Yes,Yes,Yes"));
        assert!(csv.contains("\"'=Shop\""));
        assert!(report
            .text()
            .to_str()
            .unwrap()
            .contains("Den\tMain\tLiving area"));
    }

    #[test]
    fn view_presets_use_known_layers_and_keep_existing_views() {
        let library = tree(include_str!("../native/library.json"));
        let layers = library.view().field(c"layers");
        for (name, visibility) in VIEW_PRESETS {
            let mut seen = HashSet::new();
            for (layer, _) in visibility {
                assert!(!layers.find_id(layer).is_null(), "{name:?} {layer:?}");
                assert!(seen.insert(layer), "{name:?} {layer:?}");
            }
        }
        let mut plan = tree(
            r#"{"activeLayerSet":"a","layerSets":[{"id":"a","name":"area plan","overrides":{"walls":true}}]}"#,
        );
        let views = missing_views(library.view(), plan.view());
        assert!(!views.iter().any(|(name, _)| same_name(name, c"Area Plan")));
        assert!(views
            .iter()
            .any(|(name, _)| name.as_c_str() == c"Floor Plan"));
        let count = views.len() as i32;
        assert!(append_views(plan.edit(), views));
        assert!(plan.view().is(c"activeLayerSet", c"a"));
        let sets = plan.view().field(c"layerSets");
        assert_eq!(sets.count(), count + 1);
        assert!(sets.at(0).field(c"overrides").flag(c"walls"));
        assert!(missing_views(library.view(), plan.view()).is_empty());
    }

    #[test]
    fn schedules_are_offered_once_per_floor() {
        let library = tree(r#"{"schedules":[{"id":"a","title":"A"},{"id":"b","title":"B"}]}"#);
        let plan = tree(r#"{"planSchedules":[{"levelId":"one","scheduleId":"a"}]}"#);
        let count = |level| missing_schedules(library.view(), plan.view(), level).len();
        assert_eq!((count(c"one"), count(c"two")), (1, 2));
    }
}
