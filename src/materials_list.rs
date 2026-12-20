use crate::estimate::{caseless_order, cost_categories};
use crate::*;
use std::cmp::Ordering;
use std::ffi::{CStr, CString};
const MAX_LISTS: i32 = 128;
const MAX_COST_ROWS: i32 = 4096;
const MAX_PRICE_FIELD: i32 = 4096;
const COST_UNITS: [&CStr; 10] = [
    c"ea", c"lf", c"sf", c"sy", c"cy", c"bf", c"sq", c"gal", c"lb", c"hr",
];
fn live_list(label: &CStr, scope: json::Owned) -> json::Owned {
    let mut list = json::Owned::empty_object();
    let mut row = list.edit();
    row.replace(c"scope", scope);
    row.set_text(c"kind", c"live");
    row.set_text(c"scopeLabel", label);
    row.set_text(c"name", label);
    list
}

fn list_scope(kind: &CStr) -> json::Owned {
    let mut scope = json::Owned::empty_object();
    scope.edit().set_text(c"kind", kind);
    scope
}

fn all_floors() -> json::Owned {
    live_list(c"All floors", list_scope(c"all"))
}

pub(crate) fn floor_list(floor: PlanRef) -> json::Owned {
    let mut scope = list_scope(c"level");
    scope.edit().set_text(c"levelId", floor.id());
    live_list(floor.text(c"name"), scope)
}

fn room_list(label: &CStr, id: &CStr, point: Option<(&CStr, V)>) -> json::Owned {
    let mut scope = list_scope(c"room");
    scope.edit().set_text(c"roomId", id);
    if let Some((level, at)) = point {
        scope.edit().set_text(c"levelId", level);
        scope.edit().set_point(c"at", at);
    }
    live_list(label, scope)
}

/// Selection addresses are lookup keys only. A room without a saved tag
/// belongs to the editor's temporary room table until the next rebuild.
#[derive(Clone, Copy)]
struct CostSelection<'a> {
    drawing: PlanRef<'a>,
    temporary: PlanRef<'a>,
    items: &'a [*mut Json],
}

impl<'a> CostSelection<'a> {
    fn room(self) -> Option<(PlanRef<'a>, bool)> {
        let tags = self.drawing.field(c"roomTags");
        self.items.iter().find_map(|&key| {
            let transient = self.temporary.resolve_child(key);
            if transient.has(c"at") {
                return Some((transient, true));
            }
            let row = tags.resolve_child(key);
            (row.has(c"at") && tags.find_id(row.id()).as_ptr() == key).then_some((row, false))
        })
    }

    fn room_source(self, library: PlanRef) -> Option<json::Owned> {
        let (tag, automatic) = self.room()?;
        let label = RoomProfiles::new(library, library, self.drawing).room_name(tag);
        Some(room_list(
            label,
            tag.id(),
            automatic.then(|| (tag.text(c"levelId"), tag.point(c"at"))),
        ))
    }

    fn selected_source(self) -> Option<json::Owned> {
        let mut refs = json::Owned::empty_array();
        for &key in self.items {
            let temp = self.temporary.resolve_child(key);
            let (kind, row) = if !temp.is_null() {
                (c"room", temp)
            } else if let Some((group, _, row)) = stored_entity(self.drawing, key) {
                (type_for_group(group), row)
            } else {
                continue;
            };
            let id = match row.id() {
                s if !s.is_empty() => s,
                _ if kind == c"terrain" => c"terrain",
                _ => continue,
            };
            let mut rows = refs.edit();
            let mut row_ref = rows.append_object();
            row_ref.set_text(c"type", kind);
            row_ref.set_text(c"id", id);
            if !temp.is_null() {
                row_ref.set_text(c"levelId", temp.text(c"levelId"));
                row_ref.set_point(c"at", temp.point(c"at"));
            }
        }
        if refs.view().count() == 0 {
            return None;
        }
        let mut scope = list_scope(c"selection");
        scope.edit().replace(c"refs", refs);
        Some(live_list(c"Selected items", scope))
    }
}

/// # Safety
/// The active drawing, temporary labels and library are readable on this
/// thread. No source row or label is borrowed by the returned list.
pub(crate) unsafe fn current_list(cmd: i32) -> Option<json::Owned> {
    if !editor_available() {
        return None;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    match cmd {
        COST_FLOOR => Some(floor_list(drawing.field(c"levels").at(app().level.get()))),
        COST_ROOM | COST_SELECTED => {
            let items: Vec<_> = (0..selection_count()).map(|i| selected_at(i)).collect();
            let selection = CostSelection {
                drawing,
                temporary: unsafe { PlanRef::from_raw(app().room_refs.get()) }.field(c"roomTags"),
                items: &items,
            };
            if cmd == COST_ROOM {
                selection.room_source(unsafe { PlanRef::from_raw(scene_library().data) })
            } else {
                selection.selected_source()
            }
        }
        _ => Some(all_floors()),
    }
}

/// # Safety
/// Call on the editor thread with the current plan readable. The caller
/// owns the returned root, or receives null for an unavailable scope.
#[no_mangle]
pub unsafe extern "C" fn list_source(cmd: i32) -> *mut Json {
    unsafe { current_list(cmd) }.map_or(null_mut(), json::Owned::into_raw)
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CostColumn {
    pub id: *mut i8,
    pub key: *mut i8,
    pub label: *mut i8,
    pub width: i32,
    pub numeric: bool,
    pub hidden: bool,
}
const columns: &[CostColumn; 19] = &[
    CostColumn {
        id: c"category".as_ptr().cast_mut(),
        key: c"category".as_ptr().cast_mut(),
        label: c"Category".as_ptr().cast_mut(),
        width: 120,
        numeric: false,
        hidden: false,
    },
    CostColumn {
        id: c"subcategory".as_ptr().cast_mut(),
        key: c"subcategory".as_ptr().cast_mut(),
        label: c"Subcategory".as_ptr().cast_mut(),
        width: 120,
        numeric: false,
        hidden: true,
    },
    CostColumn {
        id: c"floor".as_ptr().cast_mut(),
        key: c"floor".as_ptr().cast_mut(),
        label: c"Floor".as_ptr().cast_mut(),
        width: 92,
        numeric: false,
        hidden: false,
    },
    CostColumn {
        id: c"label".as_ptr().cast_mut(),
        key: c"label".as_ptr().cast_mut(),
        label: c"Label".as_ptr().cast_mut(),
        width: 104,
        numeric: false,
        hidden: true,
    },
    CostColumn {
        id: c"supplier".as_ptr().cast_mut(),
        key: c"supplier".as_ptr().cast_mut(),
        label: c"Supplier".as_ptr().cast_mut(),
        width: 120,
        numeric: false,
        hidden: true,
    },
    CostColumn {
        id: c"manufacturer".as_ptr().cast_mut(),
        key: c"manufacturer".as_ptr().cast_mut(),
        label: c"Manufacturer".as_ptr().cast_mut(),
        width: 125,
        numeric: false,
        hidden: true,
    },
    CostColumn {
        id: c"code".as_ptr().cast_mut(),
        key: c"code".as_ptr().cast_mut(),
        label: c"Code".as_ptr().cast_mut(),
        width: 154,
        numeric: false,
        hidden: false,
    },
    CostColumn {
        id: c"size".as_ptr().cast_mut(),
        key: c"size".as_ptr().cast_mut(),
        label: c"Size".as_ptr().cast_mut(),
        width: 100,
        numeric: false,
        hidden: true,
    },
    CostColumn {
        id: c"item".as_ptr().cast_mut(),
        key: c"description".as_ptr().cast_mut(),
        label: c"Description".as_ptr().cast_mut(),
        width: 222,
        numeric: false,
        hidden: false,
    },
    CostColumn {
        id: c"qty".as_ptr().cast_mut(),
        key: c"qty".as_ptr().cast_mut(),
        label: c"Count".as_ptr().cast_mut(),
        width: 78,
        numeric: true,
        hidden: false,
    },
    CostColumn {
        id: c"extra".as_ptr().cast_mut(),
        key: c"extra".as_ptr().cast_mut(),
        label: c"Extra".as_ptr().cast_mut(),
        width: 74,
        numeric: true,
        hidden: false,
    },
    CostColumn {
        id: c"unit".as_ptr().cast_mut(),
        key: c"unit".as_ptr().cast_mut(),
        label: c"Units".as_ptr().cast_mut(),
        width: 48,
        numeric: false,
        hidden: false,
    },
    CostColumn {
        id: c"unitCost".as_ptr().cast_mut(),
        key: c"unitCost".as_ptr().cast_mut(),
        label: c"Price".as_ptr().cast_mut(),
        width: 88,
        numeric: true,
        hidden: false,
    },
    CostColumn {
        id: c"markup".as_ptr().cast_mut(),
        key: c"markup".as_ptr().cast_mut(),
        label: c"Markup %".as_ptr().cast_mut(),
        width: 78,
        numeric: true,
        hidden: false,
    },
    CostColumn {
        id: c"labor".as_ptr().cast_mut(),
        key: c"labor".as_ptr().cast_mut(),
        label: c"Labor".as_ptr().cast_mut(),
        width: 82,
        numeric: true,
        hidden: false,
    },
    CostColumn {
        id: c"equipment".as_ptr().cast_mut(),
        key: c"equipment".as_ptr().cast_mut(),
        label: c"Equipment".as_ptr().cast_mut(),
        width: 86,
        numeric: true,
        hidden: true,
    },
    CostColumn {
        id: c"total".as_ptr().cast_mut(),
        key: c"subtotal".as_ptr().cast_mut(),
        label: c"Total".as_ptr().cast_mut(),
        width: 98,
        numeric: true,
        hidden: false,
    },
    CostColumn {
        id: c"notes".as_ptr().cast_mut(),
        key: c"notes".as_ptr().cast_mut(),
        label: c"Comment".as_ptr().cast_mut(),
        width: 204,
        numeric: false,
        hidden: false,
    },
    CostColumn {
        id: c"waste".as_ptr().cast_mut(),
        key: c"waste".as_ptr().cast_mut(),
        label: c"Waste %".as_ptr().cast_mut(),
        width: 78,
        numeric: true,
        hidden: true,
    },
];
unsafe fn column_index(key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)) {
            if strcmp(columns[i as usize].id, key) == 0 {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn show_column(spec: *mut Json, k: i32) -> bool {
    let cols: *mut Json = get(spec, c"columns".as_ptr().cast_mut());
    let field: *mut Json = find_id(cols, columns[k as usize].id);
    return (if !field.is_null() {
        (option(field, c"visible".as_ptr().cast_mut(), true) as i32)
    } else {
        ((count(cols) == 0 && !columns[k as usize].hidden) as i32)
    }) != 0;
}

unsafe fn shown_columns(spec: *mut Json, order: *mut i32, exporting: bool) -> i32 {
    let cols: *mut Json = get(spec, c"columns".as_ptr().cast_mut());
    let mut seen: [bool; 19] = [false; 19];
    let mut n: i32 = 0;
    if exporting {
        (*order.offset({
            let old = n;
            n += 1;
            old
        } as isize)) = 0;
        seen[0] = true;
    }
    {
        let mut i: i32 = 0;
        while i < count(cols) {
            {
                let k: i32 = column_index(id(at(cols, i)));
                if k >= 0
                    && !seen[k as usize]
                    && (option(at(cols, i), c"visible".as_ptr().cast_mut(), true) as i32) != 0
                {
                    (*order.offset({
                        let old = n;
                        n += 1;
                        old
                    } as isize)) = k;
                    seen[k as usize] = true;
                }
            }
            i += 1;
        }
    }
    if count(cols) == 0 {
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)) {
                if !seen[k as usize] && !columns[k as usize].hidden {
                    (*order.offset({
                        let old = n;
                        n += 1;
                        old
                    } as isize)) = k;
                }
                k += 1;
            }
        }
    }
    if n == 0 {
        (*order.offset({
            let old = n;
            n += 1;
            old
        } as isize)) = column_index(c"item".as_ptr().cast_mut());
    }
    return n;
}

/// The text shown in a column. A calculated line shows its SKU as the code.
fn shown_text<'a>(r: PlanRef<'a>, key: &CStr) -> &'a CStr {
    if key == c"code" && !r.flag(c"_master") && !r.text(c"sku").is_empty() {
        return r.text(c"sku");
    }
    r.text(key)
}

unsafe fn item_text(r: *mut Json, key: *mut i8) -> *mut i8 {
    // SAFETY: the caller passes a live row and a terminated key. The text
    // stays valid for as long as the row is unchanged, as before.
    shown_text(PlanRef::from_raw(r), CStr::from_ptr(key))
        .as_ptr()
        .cast_mut()
}

unsafe fn has_word(mut s: *mut i8, word: *mut i8, n: usize) -> bool {
    while (*s) != 0 {
        if _strnicmp(s, word, n) == 0 {
            return true;
        }
        s = s.add(1);
    }
    return false;
}

unsafe fn matches(r: *mut Json, mut query: *mut i8) -> bool {
    'cycle1: while !query.is_null() && (*query as i32) != 0 {
        {
            let place = &raw mut query;
            *place = (*place).offset(strspn(query, c" \t\r\n".as_ptr().cast_mut()) as isize);
            *place
        };
        let n: usize = strcspn(query, c" \t\r\n".as_ptr().cast_mut());
        if n == 0 {
            break 'cycle1;
        }
        let mut hit: bool = false;
        {
            let mut k: i32 = 0;
            'cycle2: while k < count(r) {
                {
                    let v: *mut Json = at(r, k);
                    if (*v).kind == STRING && (has_word(str(v), query, n) as i32) != 0 {
                        hit = true;
                        break 'cycle2;
                    }
                }
                k += 1;
            }
        }
        if !hit {
            return false;
        }
        {
            let place = &raw mut query;
            *place = (*place).offset(n as isize);
            *place
        };
    }
    return true;
}

/// The chosen list order. Without a column the rows keep the report order.
struct SortCost<'a> {
    /// The field to compare and whether it holds numbers.
    column: Option<(&'a CStr, bool)>,
    reverse: bool,
    levels: PlanRef<'a>,
}

/// The position of a row's floor in the plan. Unknown floors sort last.
fn cost_floor(levels: PlanRef<'_>, row: PlanRef<'_>) -> i32 {
    let mut key = row.text(c"levelId");
    if key.is_empty() {
        key = row.text(c"_firstLevel");
    }
    let found = levels.children().position(|level| {
        if key.is_empty() {
            level.is(c"name", row.text(c"floor"))
        } else {
            level.is(c"id", key)
        }
    });
    found.map_or(levels.count(), |i| i as i32)
}

/// Built-in categories come first in their fixed order, then other names
/// alphabetically. Names match without regard to ASCII case.
fn cost_category_order(a: &CStr, b: &CStr) -> Ordering {
    let named = caseless_order(a, b);
    if named.is_eq() {
        return named;
    }
    for known in cost_categories() {
        if caseless_order(known, a).is_eq() {
            return Ordering::Less;
        }
        if caseless_order(known, b).is_eq() {
            return Ordering::Greater;
        }
    }
    named
}

fn compare_cost(sort: &SortCost<'_>, a: PlanRef<'_>, b: PlanRef<'_>) -> Ordering {
    let step = |order: Ordering| f64::from(order as i8);
    if let Some((key, numeric)) = sort.column {
        let mut diff = 0.0;
        if key == c"floor" {
            diff = f64::from(cost_floor(sort.levels, a) - cost_floor(sort.levels, b));
        } else if key == c"category" {
            diff = step(cost_category_order(a.text(key), b.text(key)));
        }
        if diff == 0.0 {
            diff = if numeric {
                a.num(key) - b.num(key)
            } else {
                step(caseless_order(shown_text(a, key), shown_text(b, key)))
            };
        }
        // A difference that is not a number counts as greater, as it always has.
        if diff != 0.0 {
            let up = if diff < 0.0 {
                Ordering::Less
            } else {
                Ordering::Greater
            };
            return if sort.reverse { up.reverse() } else { up };
        }
    }
    if !a.flag(c"_master") {
        let manual = |r: PlanRef<'_>| !r.field(c"manualIndex").is_null();
        let order = cost_category_order(a.text(c"category"), b.text(c"category"))
            .then_with(|| manual(a).cmp(&manual(b)))
            .then_with(|| caseless_order(a.text(c"description"), b.text(c"description")))
            .then_with(|| cost_floor(sort.levels, a).cmp(&cost_floor(sort.levels, b)))
            .then_with(|| caseless_order(a.text(c"notes"), b.text(c"notes")));
        if order.is_ne() {
            return order;
        }
    }
    (a.num(c"rowIndex") as i32).cmp(&(b.num(c"rowIndex") as i32))
}

unsafe fn hidden_category(spec: *mut Json, category: *mut i8) -> bool {
    let hidden: *mut Json = get(spec, c"hiddenCategories".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(hidden) {
            if strcmp(str(at(hidden, i)), category) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn filtered_materials(
    raw: *mut Json,
    spec: *mut Json,
    query: *mut i8,
    sort: *mut i8,
    reverse: bool,
    exporting: bool,
    snapshot: bool,
) -> *mut Json {
    let out: *mut Json = node(OBJECT);
    let shown: *mut Json = put(out, c"rows".as_ptr().cast_mut(), node(ARRAY));
    let rows: *mut Json = get(raw, c"rows".as_ptr().cast_mut());
    if flag(raw, c"limited".as_ptr().cast_mut()) {
        setbool(out, c"limited".as_ptr().cast_mut(), true);
    }
    let filter: *mut i8 = text(spec, c"supplier".as_ptr().cast_mut());
    let mut keys: [*mut i8; 4] = [
        c"extra".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
    ];
    let mut disabled: [bool; 4] = [false; 4];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            disabled[k as usize] = !snapshot && !show_column(spec, column_index(keys[k as usize]));
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                if (!exporting
                    && (hidden_category(spec, text(r, c"category".as_ptr().cast_mut())) as i32)
                        != 0)
                    || !matches(r, query)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if (*filter as i32) != 0
                    && (if strcmp(filter, c"#none".as_ptr().cast_mut()) == 0 {
                        (((*text(r, c"supplier".as_ptr().cast_mut()) as i32) != 0) as i32)
                    } else {
                        ((_stricmp(text(r, c"supplier".as_ptr().cast_mut()), filter) != 0) as i32)
                    }) != 0
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let item: *mut Json = push(shown, copy(r));
                setnum(item, c"rowIndex".as_ptr().cast_mut(), i as f64);
                if flag(r, c"_master".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                        if disabled[k as usize] {
                            setnum(item, keys[k as usize], 0.0f64);
                        }
                        k += 1;
                    }
                }
                line_amounts(item);
            }
            i += 1;
        }
    }
    let k: i32 = column_index(if !sort.is_null() {
        sort
    } else {
        c"".as_ptr().cast_mut()
    });
    if count(shown) > 1 && (k >= 0 || !flag(at(shown, 0), c"_master".as_ptr().cast_mut())) {
        // SAFETY: column keys are string literals. The new list is ours alone,
        // and the plan's levels are only read while it is sorted.
        let order = SortCost {
            column: if k >= 0 {
                let c: CostColumn = columns[k as usize];
                Some((CStr::from_ptr(c.key), c.numeric))
            } else {
                None
            },
            reverse,
            levels: PlanRef::from_raw(get(plan(), c"levels".as_ptr().cast_mut())),
        };
        PlanEdit::from_raw(shown).sort_rows(|a, b| compare_cost(&order, a, b));
    }
    setnum(
        out,
        c"hidden".as_ptr().cast_mut(),
        (count(rows) - count(shown)) as f64,
    );
    list_summary(out, num(raw, c"taxRate".as_ptr().cast_mut()));
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn materials_view(
    raw: *mut Json,
    spec: *mut Json,
    query: *mut i8,
    sort: *mut i8,
    reverse: bool,
) -> *mut Json {
    return filtered_materials(raw, spec, query, sort, reverse, false, false);
}

const LISTS: &CStr = c"materialsLists";
const MANUAL_ROWS: &CStr = c"materialsListRows";
const PRICE_NUMBERS: [&CStr; 5] = [c"unitCost", c"labor", c"equipment", c"markup", c"waste"];
const PRICE_INFO: [&CStr; 5] = [c"supplier", c"manufacturer", c"size", c"sku", c"notes"];

fn copy_cost_fields(dest: &mut PlanEdit<'_>, source: PlanRef<'_>, fields: &[&CStr]) {
    for &key in fields {
        let value = source.field(key);
        if value.kind() == NUMBER || !value.as_text().is_empty() {
            dest.copy_value(key, value);
        }
    }
}

fn saved_line(row: PlanRef<'_>) -> json::Owned {
    let mut line = json::Owned::empty_object();
    let mut dest = line.edit();
    copy_cost_fields(
        &mut dest,
        row,
        &[
            c"category",
            c"subcategory",
            c"floor",
            c"label",
            c"supplier",
            c"manufacturer",
            c"size",
            c"qty",
            c"extra",
            c"unit",
            c"unitCost",
            c"markup",
            c"labor",
            c"equipment",
            c"notes",
        ],
    );
    dest.set_text(c"item", row.text(c"description"));
    dest.set_text(c"code", shown_text(row, c"code"));
    line
}

/// The source may itself be a saved list in the destination drawing.
/// Collect just the fields we save before adding an item to that drawing.
struct StoredList {
    name: CString,
    scope_label: CString,
    scope: json::Owned,
    spec: Option<json::Owned>,
    lines: Option<Vec<json::Owned>>,
}

impl StoredList {
    fn capture(source: PlanRef<'_>, report: PlanRef<'_>, name: &CStr) -> Option<Self> {
        let rows = report.field(c"rows");
        if name.is_empty() || report.flag(c"limited") || rows.count() > MAX_COST_ROWS {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            scope_label: source.text(c"scopeLabel").to_owned(),
            scope: source.field(c"scope").duplicate()?,
            spec: source.field(c"spec").duplicate(),
            lines: (!report.is_null()).then(|| rows.children().map(saved_line).collect()),
        })
    }

    fn append(self, drawing: PlanEdit<'_>) -> Option<PlanEdit<'_>> {
        let lists = drawing.view().field(LISTS);
        if lists.count() >= MAX_LISTS
            || (!lists.is_null() && lists.kind() != ARRAY)
            || lists
                .children()
                .any(|row| caseless_order(row.text(c"name"), &self.name) == Ordering::Equal)
        {
            return None;
        }
        let mut dest = drawing.into_new_entity(LISTS, None);
        if dest.view().is_null() {
            return None;
        }
        dest.set_text(c"name", &self.name);
        dest.set_text(
            c"kind",
            if self.lines.is_some() {
                c"report"
            } else {
                c"live"
            },
        );
        dest.set_text(c"scopeLabel", &self.scope_label);
        dest.replace(c"scope", self.scope);
        if let Some(spec) = self.spec {
            dest.replace(c"spec", spec)
        }
        dest.set_text(c"created", &crate::templates::timestamp());
        if let Some(lines) = self.lines {
            dest.replace(c"rows", json::Owned::empty_array());
            for line in lines {
                dest.append_entity(c"rows", None).merge(line)
            }
        }
        Some(dest)
    }
}

/// # Safety
/// Lend a writable plan, live optional source and report trees and a null
/// or terminated name. The plan owns the returned list.
#[no_mangle]
pub unsafe extern "C" fn store_list(
    p: *mut Json,
    src: *mut Json,
    report: *mut Json,
    name: *mut i8,
) -> *mut Json {
    if p.is_null() || name.is_null() {
        return null_mut();
    }
    let candidate = unsafe {
        StoredList::capture(
            PlanRef::from_raw(src),
            PlanRef::from_raw(report),
            CStr::from_ptr(name),
        )
    };
    candidate
        .and_then(|list| list.append(unsafe { PlanEdit::from_raw(p) }))
        .map_or(null_mut(), |mut item| item.as_mut_ptr())
}

fn price_code(code: &CStr) -> bool {
    !code.is_empty()
        && code.count_bytes() < MAX_PRICE_FIELD as usize
        && !matches!(
            code.to_bytes(),
            b"__proto__" | b"prototype" | b"constructor"
        )
}

/// Entries without a code use their trimmed description. Match the C
/// locale's whitespace and case folding without altering UTF-8 bytes.
fn master_key(row: PlanRef<'_>) -> std::borrow::Cow<'_, CStr> {
    use std::borrow::Cow;
    let code = row.text(c"code");
    if !code.is_empty() {
        return Cow::Borrowed(code);
    }
    let mut description = row.text(c"description").to_bytes();
    let space = |&b: &u8| matches!(b, b' ' | b'\t'..=b'\r');
    while description.first().is_some_and(space) {
        description = &description[1..]
    }
    while description.last().is_some_and(space) {
        description = &description[..description.len() - 1]
    }
    let prefix = b"desc:";
    if description.is_empty() || description.len() >= MAX_PRICE_FIELD as usize - prefix.len() {
        return Cow::Borrowed(c"");
    }
    let mut key = Vec::with_capacity(prefix.len() + description.len());
    key.extend_from_slice(prefix);
    key.extend(description.iter().map(u8::to_ascii_lowercase));
    Cow::Owned(CString::new(key).expect("folding C string bytes preserves nonzero bytes"))
}

fn push_prices(costs: PlanRef<'_>, mut master: PlanEdit<'_>, rows: PlanRef<'_>) -> i32 {
    if master.view().kind() != OBJECT {
        return 0;
    }
    let mut applied = 0;
    for row in rows.children() {
        let key = master_key(row);
        if !price_code(&key) {
            continue;
        }
        let mut entry = if master.view().has(&key) {
            master.field(&key)
        } else {
            if master.view().count() >= MAX_COST_ROWS {
                return -1;
            }
            master.ensure_object(&key)
        };
        copy_cost_fields(
            &mut entry,
            row,
            &[c"description", c"unit", c"unitCost", c"labor"],
        );
        copy_cost_fields(&mut entry, row, &PRICE_INFO);
        let equipment = row.num(c"equipment");
        if equipment != 0.0 {
            entry.set_number(c"equipment", equipment)
        }
        if row.has(c"reportIndex")
            || row.has(c"manualIndex")
            || costs.field(row.text(c"overrideKey")).has(c"markup")
        {
            entry.set_number(c"markup", row.num(c"markup"));
        }
        applied += 1;
    }
    applied
}

fn pull_prices(mut drawing: PlanEdit<'_>, master: PlanRef<'_>, rows: PlanRef<'_>) -> i32 {
    if master.kind() != OBJECT {
        return 0;
    }
    let mut applied = 0;
    for row in rows.children() {
        if row.has(c"reportIndex") {
            continue;
        }
        let key = master_key(row);
        if !price_code(&key) {
            continue;
        }
        let mut entry = master.field(&key);
        if entry.is_null() {
            entry = master.field(row.text(c"masterKey"))
        }
        if entry.is_null() {
            continue;
        }
        let manual = row.has(c"manualIndex");
        let mut costs;
        let mut dest = if manual {
            let index = row.num(c"manualIndex").clamp(0.0, f64::from(MAX_COST_ROWS)) as i32;
            drawing.field(MANUAL_ROWS).into_at(index)
        } else {
            costs = drawing.ensure_object(c"costs");
            costs.ensure_object(&key)
        };
        if dest.view().is_null() {
            continue;
        }
        // Manual items don't store waste and use their code for the SKU.
        let fields = if manual {
            &PRICE_NUMBERS[..4]
        } else {
            &PRICE_NUMBERS[..]
        };
        copy_cost_fields(&mut dest, entry, fields);
        copy_cost_fields(&mut dest, entry, &PRICE_INFO);
        if manual && dest.view().has(c"sku") {
            if dest.view().text(c"code").is_empty() {
                let sku = dest.view().text(c"sku").to_owned();
                dest.set_text(c"code", &sku)
            }
            dest.unset(c"sku");
        }
        applied += 1;
    }
    applied
}

/// # Safety
/// The old interface lends live optional trees and exclusive write
/// access to the destination. Rows, prices and costs can overlap it.
/// Finish copying those inputs before beginning the write.
#[no_mangle]
pub unsafe extern "C" fn transfer_costs(
    p: *mut Json,
    master: *mut Json,
    rows: *mut Json,
    to_master: bool,
) -> i32 {
    let prices = unsafe { PlanRef::from_raw(master) };
    if prices.kind() != OBJECT {
        return 0;
    }
    let Some(lines) = unsafe { PlanRef::from_raw(rows) }.duplicate() else {
        return 0;
    };
    if to_master {
        let costs = unsafe { PlanRef::from_raw(p) }.field(c"costs").duplicate();
        push_prices(
            costs
                .as_ref()
                .map_or_else(PlanRef::empty, json::Owned::view),
            unsafe { PlanEdit::from_raw(master) },
            lines.view(),
        )
    } else {
        let Some(snapshot) = prices.duplicate() else {
            return 0;
        };
        pull_prices(
            unsafe { PlanEdit::from_raw(p) },
            snapshot.view(),
            lines.view(),
        )
    }
}

const PRICE_COLUMNS: [&CStr; 13] = [
    c"code",
    c"description",
    c"unit",
    c"unitCost",
    c"labor",
    c"equipment",
    c"markup",
    c"waste",
    c"supplier",
    c"manufacturer",
    c"notes",
    c"size",
    c"sku",
];

fn price_rows(out: &mut impl std::io::Write, prices: PlanRef<'_>) -> std::io::Result<()> {
    if prices.count() > MAX_COST_ROWS {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    out.write_all(b"\xef\xbb\xbf")?;
    for (index, column) in PRICE_COLUMNS.iter().enumerate() {
        if index != 0 {
            out.write_all(b",")?;
        }
        out.write_all(column.to_bytes())?;
    }
    out.write_all(b"\r\n")?;
    for item in prices.children() {
        let Some(code) = item.key().filter(|k| price_code(k)) else {
            continue;
        };
        csv_text(out, code)?;
        for key in &PRICE_COLUMNS[1..] {
            out.write_all(b",")?;
            let value = item.field(key);
            if value.kind() == NUMBER {
                out.write_all(significant_text(value.as_number(0.), 15).as_bytes())?;
            } else {
                csv_text(out, value.as_text())?;
            }
        }
        out.write_all(b"\r\n")?;
    }
    Ok(())
}

/// # Safety
/// The caller lends a writable stream and an immutable price table.
#[no_mangle]
pub unsafe extern "C" fn write_price_list(f: *mut c_void, prices: *mut Json) -> bool {
    let prices = unsafe { PlanRef::from_raw(prices) };
    (unsafe {
        NativeOutput::with(f, |mut out| {
            price_rows(&mut out, prices).is_ok() && out.ok()
        })
    }) == Some(true)
}

#[test]
fn price_exports_preserve_header_order_limits_and_escape_text() {
    let prices = json::Owned::from_bytes(br#"{"__proto__":{"unitCost":3},"+42":{"description":"a \"b\"","unit":"LF","unitCost":0.000012345,"sku":"=abc"}}"#).unwrap();
    let mut out = Vec::new();
    price_rows(&mut out, prices.view()).unwrap();
    let text = std::str::from_utf8(&out).unwrap();
    assert!(text.starts_with("\u{feff}code,description,unit,unitCost,labor,equipment,markup,waste,supplier,manufacturer,notes,size,sku\r\n"));
    assert!(text.contains("\"'+42\",\"a \"\"b\"\"\",\"LF\",1.2345e-05,"));
    assert!(text.ends_with("\"'=abc\"\r\n"));
    assert!(!text.contains("__proto__"));
    let mut short = vec![0; out.len() - 1];
    assert!(price_rows(&mut short.as_mut_slice(), prices.view()).is_err());
}

const PRICE_FILE_LIMIT: usize = 4 * 1024 * 1024;
const PRICE_CELL_LIMIT: usize = 64;

fn price_unit(value: &[u8]) -> Option<&'static CStr> {
    if let Some(&unit) = COST_UNITS
        .iter()
        .find(|s| s.to_bytes().eq_ignore_ascii_case(value))
    {
        return Some(unit);
    }
    const ALIASES: &[(&[u8], &CStr)] = &[
        (b"each", c"ea"),
        (b"pc", c"ea"),
        (b"pcs", c"ea"),
        (b"piece", c"ea"),
        (b"sq ft", c"sf"),
        (b"sqft", c"sf"),
        (b"ft2", c"sf"),
        (b"lin ft", c"lf"),
        (b"ft", c"lf"),
        (b"sq yd", c"sy"),
        (b"cu yd", c"cy"),
        (b"gallon", c"gal"),
        (b"gallons", c"gal"),
        (b"hour", c"hr"),
        (b"hours", c"hr"),
        (b"square", c"sq"),
        (b"squares", c"sq"),
    ];
    ALIASES
        .iter()
        .find_map(|&(name, unit)| name.eq_ignore_ascii_case(value).then_some(unit))
}

fn price_column(value: &[u8]) -> Option<usize> {
    const ALIASES: &[(&[u8], usize)] = &[
        (b"item code", 0),
        (b"desc", 1),
        (b"item", 1),
        (b"name", 1),
        (b"uom", 2),
        (b"units", 2),
        (b"unit cost", 3),
        (b"price", 3),
        (b"price/unit", 3),
        (b"cost", 3),
        (b"material", 3),
        (b"labour", 4),
        (b"labor/unit", 4),
        (b"labor cost", 4),
        (b"equipment cost", 5),
        (b"markup %", 6),
        (b"% markup", 6),
        (b"waste %", 7),
        (b"extra %", 7),
        (b"vendor", 8),
        (b"brand", 9),
        (b"note", 10),
        (b"comment", 10),
    ];
    PRICE_COLUMNS
        .iter()
        .position(|name| name.to_bytes().eq_ignore_ascii_case(value))
        .or_else(|| {
            ALIASES
                .iter()
                .find_map(|&(name, index)| name.eq_ignore_ascii_case(value).then_some(index))
        })
}

fn clean_price_text(mut bytes: &[u8]) -> &[u8] {
    while let [9..=13 | 32, rest @ ..] = bytes {
        bytes = rest;
    }
    while let [rest @ .., 9..=13 | 32] = bytes {
        bytes = rest;
    }
    if let [b'\'', second, ..] = bytes {
        if b"=+-@'\t\r".contains(second) {
            return &bytes[1..];
        }
    }
    bytes
}

struct PriceInput<'a> {
    rest: &'a [u8],
    separator: u8,
}

impl<'a> PriceInput<'a> {
    fn new(input: &'a [u8]) -> Option<Self> {
        if input.is_empty()
            || input.len() > PRICE_FILE_LIMIT
            || input.contains(&0)
            || std::str::from_utf8(input).is_err()
        {
            return None;
        }
        let rest = input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input);
        let mut quoted = false;
        let mut separator = b',';
        for &byte in rest {
            match byte {
                b'\n' | b'\r' => break,
                b'"' => quoted = !quoted,
                b',' | b'\t' | b';' if !quoted => {
                    separator = byte;
                    break;
                }
                _ => {}
            }
        }
        Some(Self { rest, separator })
    }

    fn take(&mut self, byte: u8) -> bool {
        if let Some(rest) = self.rest.strip_prefix(&[byte]) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    /// Newlines inside quotes are data. Reuse the row's storage only
    /// after all of its cells have been copied into the resulting table.
    fn row(&mut self, cells: &mut Vec<std::ffi::CString>) -> Option<()> {
        cells.clear();
        if self.rest.is_empty() {
            return None;
        }
        let mut text = Vec::new();
        loop {
            if cells.len() >= PRICE_CELL_LIMIT {
                return None;
            }
            text.clear();
            let mut quoted = self.take(b'"');
            while let Some((&byte, rest)) = self.rest.split_first() {
                if quoted && byte == b'"' {
                    self.rest = rest;
                    if !self.take(b'"') {
                        quoted = false;
                        break;
                    }
                } else {
                    if !quoted && (byte == self.separator || matches!(byte, b'\r' | b'\n')) {
                        break;
                    }
                    self.rest = rest;
                }
                if text.len() >= MAX_PRICE_FIELD as usize - 1 {
                    return None;
                }
                text.push(byte);
            }
            if quoted {
                return None;
            }
            while self.take(b' ') || (self.separator != b'\t' && self.take(b'\t')) {}
            cells.push(std::ffi::CString::new(clean_price_text(&text)).ok()?);
            if self.take(self.separator) {
                continue;
            }
            if self.take(b'\r') {
                self.take(b'\n');
            } else if !self.take(b'\n') && !self.rest.is_empty() {
                return None;
            }
            return Some(());
        }
    }
}

fn price_number(value: &CStr) -> Option<f64> {
    let bytes: Vec<_> = value
        .to_bytes()
        .iter()
        .copied()
        .filter(|c| !b"$,% \t\r\n".contains(c))
        .collect();
    let text = std::ffi::CString::new(bytes).ok()?;
    let (number, rest) = numeric_prefix(&text)?;
    (rest.is_empty() && number.is_finite()).then_some(number)
}

fn price_record<'a>(
    row: &'a [std::ffi::CString],
    map: &[Option<usize>],
) -> Option<(&'a CStr, json::Owned)> {
    let mut code: &CStr = c"";
    let mut record = json::Owned::empty_object();
    let mut has_value = false;
    for (field, &column) in row.iter().zip(map) {
        if field.is_empty() {
            continue;
        }
        let Some(column) = column else { continue };
        let key = *PRICE_COLUMNS.get(column)?;
        match column {
            0 => code = field,
            2 => {
                if let Some(unit) = price_unit(field.to_bytes()) {
                    record.edit().set_text(key, unit)
                }
            }
            3..=7 => {
                if let Some(number) = price_number(field) {
                    record.edit().set_number(key, number);
                    has_value = true;
                }
            }
            _ => {
                record.edit().set_text(key, field);
                has_value |= column != 1;
            }
        }
    }
    (has_value && price_code(code)).then_some((code, record))
}

fn parse_prices(input: &[u8], skipped: &mut i32) -> Option<json::Owned> {
    *skipped = 0;
    let mut reader = PriceInput::new(input)?;
    let mut prices = json::Owned::empty_object();
    let mut row = Vec::new();
    let mut map = vec![
        Some(0),
        Some(1),
        Some(2),
        Some(3),
        Some(4),
        Some(6),
        Some(7),
        Some(10),
    ];
    let mut first = true;
    while !reader.rest.is_empty() {
        reader.row(&mut row)?;
        if row.iter().all(|s| s.is_empty()) {
            continue;
        }
        if first {
            first = false;
            let mut header: Vec<_> = row.iter().map(|s| price_column(s.to_bytes())).collect();
            let code = header.contains(&Some(0));
            if code || header.contains(&Some(12)) {
                if !code {
                    for key in &mut header {
                        if *key == Some(12) {
                            *key = Some(0);
                        }
                    }
                }
                map = header;
                continue;
            }
        }
        let Some((code, entry)) = price_record(&row, &map) else {
            *skipped += 1;
            continue;
        };
        if prices.view().count() >= MAX_COST_ROWS && !prices.view().has(code) {
            return None;
        }
        prices.edit().replace(code, entry);
    }
    Some(prices)
}

/// # Safety
/// The caller lends a seekable CRT stream and a writable skipped-row
/// counter. Ownership of a successful result transfers to the caller.
#[no_mangle]
pub unsafe extern "C" fn read_price_list(f: *mut c_void, skipped: *mut i32) -> *mut Json {
    if skipped.is_null() {
        return null_mut();
    }
    unsafe { skipped.write(0) };
    if f.is_null() || unsafe { fseek(f, 0, 2) } != 0 {
        return null_mut();
    }
    let size = unsafe { ftell(f) };
    if !(1..=PRICE_FILE_LIMIT as i32).contains(&size) || unsafe { fseek(f, 0, 0) } != 0 {
        return null_mut();
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: data owns exactly the checked byte count for this read.
    if unsafe { fread(data.as_mut_ptr().cast(), 1, data.len(), f) } != data.len() {
        return null_mut();
    }
    let mut count = 0;
    let result = parse_prices(&data, &mut count);
    unsafe { skipped.write(count) };
    result.map_or(null_mut(), json::Owned::into_raw)
}

#[test]
fn price_cells_keep_embedded_newlines_and_match_aliases() {
    let mut skipped = -1;
    let prices = parse_prices(
        b"\xef\xbb\xbfSKU;desc;uom;material;vendor;comment;Waste %\r\n\
        '@xy;\"A \"\"label\"\"\";lin FT;\"$1,245.50\";Test;\"multi\r\nline\";12%\r\n\
        constructor;item;ea;5;;;\r\nincomplete;item;lf;nan;;;",
        &mut skipped,
    )
    .unwrap();
    assert_eq!(skipped, 2);
    let row = prices.view().field(c"@xy");
    assert!(row.is(c"unit", c"lf") && row.is(c"description", c"A \"label\""));
    assert!(row.is(c"notes", c"multi\r\nline"));
    assert_eq!(row.num(c"unitCost"), 1245.50);
    assert_eq!(row.num(c"waste"), 12.);
    let tabbed = parse_prices(
        b"code\tuom\tprice\nt\tSqFt\t0x1p4\nt\thour\t1.25e2",
        &mut skipped,
    )
    .unwrap();
    assert_eq!(skipped, 0);
    assert_eq!(tabbed.view().count(), 1);
    let item = tabbed.view().field(c"t");
    assert!(item.is(c"unit", c"hr"));
    assert_eq!(item.num(c"unitCost"), 125.);
}

#[test]
fn price_input_rejects_bad_rows_and_honors_exact_limits() {
    let mut skipped = 0;
    for text in [
        b"a,b\0".as_slice(),
        b"invalid,\xff",
        b"name,\"unterminated",
        b"\"end\"extra\n",
        b"",
    ] {
        assert!(parse_prices(text, &mut skipped).is_none());
    }
    assert!(parse_prices(b"code,price\nbad,nan\ngood,12\nbad,\"price", &mut skipped).is_none());
    assert_eq!(skipped, 1);
    for (n, ok) in [(4095, true), (4096, false)] {
        let data = format!("code,price\n{},3", "a".repeat(n));
        assert_eq!(parse_prices(data.as_bytes(), &mut skipped).is_some(), ok);
    }
    for (n, ok) in [(64, true), (65, false)] {
        let line = vec!["field"; n].join(",");
        assert_eq!(parse_prices(line.as_bytes(), &mut skipped).is_some(), ok);
    }
    let input = vec![b'x'; PRICE_FILE_LIMIT + 1];
    assert!(PriceInput::new(&input[..PRICE_FILE_LIMIT]).is_some());
    assert!(PriceInput::new(&input).is_none());
    let mut data = String::from("code,price\n");
    for i in 0..MAX_COST_ROWS {
        data.push_str(&format!("c{i},1\n"))
    }
    data.push_str("c0,9\n");
    let table = parse_prices(data.as_bytes(), &mut skipped).unwrap();
    assert_eq!(table.view().field(c"c0").num(c"unitCost"), 9.);
    data.push_str("another,1\n");
    assert!(parse_prices(data.as_bytes(), &mut skipped).is_none());
}

unsafe fn display_unit(row: *mut Json, metric: bool, factor: *mut f64) -> *mut i8 {
    let s: *mut i8 = text(row, c"unit".as_ptr().cast_mut());
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct MaterialsListRecord589 {
        pub unit: *mut i8,
        pub metric: *mut i8,
        pub scale: f64,
    }
    const map: &[MaterialsListRecord589; 6] = &[
        MaterialsListRecord589 {
            unit: c"lf".as_ptr().cast_mut(),
            metric: c"m".as_ptr().cast_mut(),
            scale: 0.3048f64,
        },
        MaterialsListRecord589 {
            unit: c"sf".as_ptr().cast_mut(),
            metric: c"m\xc2\xb2".as_ptr().cast_mut(),
            scale: 0.09290304f64,
        },
        MaterialsListRecord589 {
            unit: c"sy".as_ptr().cast_mut(),
            metric: c"m\xc2\xb2".as_ptr().cast_mut(),
            scale: 0.83612736f64,
        },
        MaterialsListRecord589 {
            unit: c"cy".as_ptr().cast_mut(),
            metric: c"m\xc2\xb3".as_ptr().cast_mut(),
            scale: 0.764554858f64,
        },
        MaterialsListRecord589 {
            unit: c"gal".as_ptr().cast_mut(),
            metric: c"L".as_ptr().cast_mut(),
            scale: 3.785411784f64,
        },
        MaterialsListRecord589 {
            unit: c"lb".as_ptr().cast_mut(),
            metric: c"kg".as_ptr().cast_mut(),
            scale: 0.45359237f64,
        },
    ];
    if metric {
        {
            let mut k: i32 = 0;
            while (k
                < ((size_of::<[MaterialsListRecord589; 6]>() / size_of::<MaterialsListRecord589>())
                    as i32))
            {
                if strcmp(s, map[k as usize].unit) == 0 {
                    (*factor) = map[k as usize].scale;
                    return map[k as usize].metric;
                }
                k += 1;
            }
        }
    }
    (*factor) = 1.0f64;
    return s;
}

unsafe fn money_field(key: *mut i8) -> bool {
    return strcmp(key, c"subtotal".as_ptr().cast_mut()) == 0
        || strcmp(key, c"unitCost".as_ptr().cast_mut()) == 0
        || strcmp(key, c"equipment".as_ptr().cast_mut()) == 0
        || strcmp(key, c"labor".as_ptr().cast_mut()) == 0;
}

unsafe fn field_number(r: *mut Json, key: *mut i8, factor: f64) -> f64 {
    let n: f64 = num(r, key);
    if strcmp(key, c"extra".as_ptr().cast_mut()) == 0
        || strcmp(key, c"qty".as_ptr().cast_mut()) == 0
    {
        return n * factor;
    }
    return if (money_field(key) as i32) != 0 && !(strcmp(key, c"subtotal".as_ptr().cast_mut()) == 0)
    {
        (n / factor)
    } else {
        n
    };
}

unsafe fn cell_string(r: *mut Json, col: CostColumn, metric: bool, buf: *mut i8) -> *mut i8 {
    let mut factor: f64 = 0.0;
    let unit: *mut i8 = display_unit(r, metric, &raw mut factor);
    if strcmp(col.key, c"unit".as_ptr().cast_mut()) == 0 {
        return unit;
    }
    if !col.numeric {
        return item_text(r, col.key);
    }
    if (flag(r, c"_master".as_ptr().cast_mut()) as i32) != 0 && get(r, col.key).is_null() {
        return c"".as_ptr().cast_mut();
    }
    if strcmp(col.key, c"unitCost".as_ptr().cast_mut()) == 0
        && (flag(r, c"missing".as_ptr().cast_mut()) as i32) != 0
    {
        return c"Missing".as_ptr().cast_mut();
    }
    let x: f64 = field_number(r, col.key, factor);
    snprintf(
        buf,
        96usize,
        if (money_field(col.key) as i32) != 0 {
            c"$%.2f".as_ptr().cast_mut()
        } else {
            c"%.8g".as_ptr().cast_mut()
        },
        x,
    );
    return buf;
}

unsafe fn index_of(order: *mut i32, n: i32, key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while i < n {
            if strcmp(columns[*order.offset(i as isize) as usize].id, key) == 0 {
                return i + 1;
            }
            i += 1;
        }
    }
    return 0;
}

unsafe fn row_formula(order: *mut i32, n: i32, out: *mut i8) {
    let qty: i32 = index_of(order, n, c"qty".as_ptr().cast_mut());
    let price: i32 = index_of(order, n, c"unitCost".as_ptr().cast_mut());
    if qty == 0 || price == 0 {
        return;
    }
    let mut keys: [*mut i8; 4] = [
        c"extra".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
    ];
    let mut ref_: [[i8; 32]; 4] = [[0; 32]; 4];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let k: i32 = index_of(order, n, keys[i as usize]);
                if k != 0 {
                    snprintf(
                        (&raw mut ref_ as *mut [i8; 32]).offset(i as isize) as *mut i8,
                        32usize,
                        c"RC%d".as_ptr().cast_mut(),
                        k,
                    );
                } else {
                    strcpy(
                        (&raw mut ref_ as *mut [i8; 32]).offset(i as isize) as *mut i8,
                        c"0".as_ptr().cast_mut(),
                    );
                }
            }
            i += 1;
        }
    }
    snprintf(
        out,
        256usize,
        c"=(RC%d+%s)*(RC%d*(1+%s/100)+%s+%s)".as_ptr().cast_mut(),
        qty,
        (&raw mut ref_ as *mut [i8; 32]).offset(0isize) as *mut i8,
        price,
        (&raw mut ref_ as *mut [i8; 32]).offset(1isize) as *mut i8,
        (&raw mut ref_ as *mut [i8; 32]).offset(2isize) as *mut i8,
        (&raw mut ref_ as *mut [i8; 32]).offset(3isize) as *mut i8,
    );
}

unsafe fn summary_formula(
    order: *mut i32,
    n: i32,
    last: i32,
    k: i32,
    lines: i32,
    tax: f64,
    out: *mut i8,
) {
    if k == 5 {
        snprintf(
            out,
            512usize,
            c"=SUM(R[-%d]C:R[-1]C)".as_ptr().cast_mut(),
            lines,
        );
        return;
    }
    if k == 4 {
        snprintf(
            out,
            512usize,
            c"=R[-%d]C*%.10g/100".as_ptr().cast_mut(),
            lines,
            tax,
        );
        return;
    }
    let mut rates: [*mut i8; 4] = [
        c"unitCost".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
    ];
    let qty: i32 = index_of(order, n, c"qty".as_ptr().cast_mut());
    let extra: i32 = index_of(order, n, c"extra".as_ptr().cast_mut());
    let rate: i32 = index_of(order, n, rates[k as usize]);
    let price: i32 = index_of(order, n, c"unitCost".as_ptr().cast_mut());
    if qty == 0 || (price == 0 && k < 2) {
        return;
    }
    if rate == 0 || last < 2 {
        strcpy(out, c"=0".as_ptr().cast_mut());
        return;
    }
    let mut product: [i8; 96] = [0; 96];
    let mut rest: [i8; 192] = [0; 192];
    if k == 1 {
        snprintf(
            &raw mut product as *mut i8,
            size_of::<[i8; 96]>(),
            c"R2C%d:R%dC%d,".as_ptr().cast_mut(),
            price,
            last,
            price,
        );
    }
    if extra != 0 {
        snprintf(
            &raw mut rest as *mut i8,
            size_of::<[i8; 192]>(),
            c"+SUMPRODUCT(R2C%d:R%dC%d,%sR2C%d:R%dC%d)"
                .as_ptr()
                .cast_mut(),
            extra,
            last,
            extra,
            &raw mut product as *mut i8,
            rate,
            last,
            rate,
        );
    }
    snprintf(
        out,
        512usize,
        c"=(SUMPRODUCT(R2C%d:R%dC%d,%sR2C%d:R%dC%d)%s)%s"
            .as_ptr()
            .cast_mut(),
        qty,
        last,
        qty,
        &raw mut product as *mut i8,
        rate,
        last,
        rate,
        &raw mut rest as *mut i8,
        if k == 1 {
            c"/100".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
    );
}

const SUMMARY_KEYS: [*mut i8; 6] = [
    c"material".as_ptr().cast_mut(),
    c"markupAmount".as_ptr().cast_mut(),
    c"laborAmount".as_ptr().cast_mut(),
    c"equipmentAmount".as_ptr().cast_mut(),
    c"tax".as_ptr().cast_mut(),
    c"total".as_ptr().cast_mut(),
];
const SUMMARY_LABELS: [*mut i8; 6] = [
    c"Materials".as_ptr().cast_mut(),
    c"Markup".as_ptr().cast_mut(),
    c"Labor".as_ptr().cast_mut(),
    c"Equipment".as_ptr().cast_mut(),
    c"Tax on materials".as_ptr().cast_mut(),
    c"Grand total (USD)".as_ptr().cast_mut(),
];
/// One exported line: its place in the list and its category group.
#[derive(Copy, Clone, Debug, PartialEq)]
struct ExportItem {
    group: i32,
    index: i32,
}

/// Export order. Groups appear in order of first use and keep the list order
/// inside each group.
fn export_items(rows: PlanRef<'_>, groups: bool) -> Vec<ExportItem> {
    let mut seen: Vec<&CStr> = Vec::new();
    let mut out = Vec::with_capacity(rows.count().max(0) as usize);
    for (index, row) in (0..rows.count()).zip(rows.children()) {
        let mut group = 0;
        if groups {
            let name = row.text(c"category");
            group = seen
                .iter()
                .position(|&known| known == name)
                .unwrap_or_else(|| {
                    seen.push(name);
                    seen.len() - 1
                });
        }
        out.push(ExportItem {
            group: group as i32,
            index,
        });
    }
    if seen.len() > 1 {
        crt_sort(&mut out, |a, b| {
            a.group.cmp(&b.group).then(a.index.cmp(&b.index))
        });
    }
    out
}

unsafe fn cost_total(
    t: *mut TableWriter,
    label: i32,
    amount: i32,
    name: *mut i8,
    value: f64,
    formula: *mut i8,
) {
    {
        let mut i: i32 = 0;
        while i < (*t).count {
            {
                if i == amount {
                    table_number(t, value, true, formula);
                } else {
                    table_text(
                        t,
                        if i == label {
                            name
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
    table_end_row(t);
}

unsafe fn include_summary(k: i32, order: *mut i32, n: i32, report: *mut Json) -> bool {
    if k == 3 {
        return index_of(order, n, c"equipment".as_ptr().cast_mut()) > 0;
    }
    if k == 4 {
        return num(report, c"taxRate".as_ptr().cast_mut()) > 0.0f64;
    }
    return true;
}

unsafe fn cost_summary_label(report: *mut Json, k: i32, rate: *mut i8) -> *mut i8 {
    if k != 4 {
        return SUMMARY_LABELS[k as usize];
    }
    snprintf(
        rate,
        80usize,
        c"Sales tax (%g%% of materials)".as_ptr().cast_mut(),
        num(report, c"taxRate".as_ptr().cast_mut()),
    );
    return rate;
}

#[no_mangle]
pub unsafe extern "C" fn write_materials(
    f: *mut c_void,
    report: *mut Json,
    spec: *mut Json,
    title: *mut i8,
    format: *mut i8,
) -> bool {
    if f.is_null() || report.is_null() || (flag(report, c"limited".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    let mut order: [i32; 19] = [0; 19];
    let mut widths: [i32; 19] = [0; 19];
    let n: i32 = shown_columns(spec, &raw mut order as *mut i32, true);
    let mut labels: [*mut i8; 19] = [null_mut::<i8>(); 19];
    {
        let mut i: i32 = 0;
        while i < n {
            {
                labels[i as usize] = columns[order[i as usize] as usize].label;
                widths[i as usize] = columns[order[i as usize] as usize].width;
            }
            i += 1;
        }
    }
    let mut t: TableWriter = TableWriter::default();
    start_table(
        &raw mut t,
        f,
        format,
        title,
        n,
        &raw mut labels as *mut *mut i8,
        &raw mut widths as *mut i32,
    );
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let metric: bool = units(plan()) >= MM;
    let styled: bool = (t.excel as i32) != 0 || (t.html as i32) != 0;
    let groups: bool =
        (styled as i32) != 0 && (option(report, c"group".as_ptr().cast_mut(), true) as i32) != 0;
    let mut amount: i32 = index_of(&raw mut order as *mut i32, n, c"total".as_ptr().cast_mut()) - 1;
    let mut label: i32 = index_of(&raw mut order as *mut i32, n, c"item".as_ptr().cast_mut()) - 1;
    if amount < 0 {
        amount = n - 1;
    }
    if label < 0 || label == amount {
        label = 0;
    }
    // SAFETY: the rows are live and unchanged while their order is read.
    let items: Vec<ExportItem> = export_items(PlanRef::from_raw(rows), groups);
    let mut line: [i8; 256] = [0; 256];
    row_formula(&raw mut order as *mut i32, n, &raw mut line as *mut i8);
    let mut first: i32 = 0;
    let mut subtotal: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, items[i as usize].index);
                let mut factor: f64 = 0.0;
                let unit: *mut i8 = display_unit(r, metric, &raw mut factor);
                let cat: *mut i8 = if (groups as i32) != 0 {
                    text(r, c"category".as_ptr().cast_mut())
                } else {
                    c"All items".as_ptr().cast_mut()
                };
                if (styled as i32) != 0 && i == first {
                    table_heading(&raw mut t, cat);
                }
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let c: CostColumn = columns[order[j as usize] as usize];
                            if c.numeric {
                                table_number(
                                    &raw mut t,
                                    field_number(r, c.key, factor),
                                    money_field(c.key),
                                    (if strcmp(c.id, c"total".as_ptr().cast_mut()) == 0 {
                                        (&raw mut line as *mut i8)
                                    } else {
                                        null_mut::<i8>()
                                    }),
                                );
                            } else {
                                table_text(
                                    &raw mut t,
                                    if strcmp(c.id, c"unit".as_ptr().cast_mut()) == 0 {
                                        unit
                                    } else {
                                        item_text(r, c.key)
                                    },
                                );
                            }
                        }
                        j += 1;
                    }
                }
                table_end_row(&raw mut t);
                subtotal += num(r, c"subtotal".as_ptr().cast_mut());
                if i + 1 == count(rows) || items[i as usize].group != items[(i + 1) as usize].group
                {
                    if (styled as i32) != 0
                        && index_of(&raw mut order as *mut i32, n, c"total".as_ptr().cast_mut())
                            != 0
                    {
                        let mut formula: [i8; 80] = [0; 80];
                        let mut caption: [i8; 512] = [0; 512];
                        snprintf(
                            &raw mut formula as *mut i8,
                            size_of::<[i8; 80]>(),
                            c"=SUM(R[-%d]C:R[-1]C)".as_ptr().cast_mut(),
                            (i + 1) - first,
                        );
                        snprintf(
                            &raw mut caption as *mut i8,
                            size_of::<[i8; 512]>(),
                            c"%s subtotal".as_ptr().cast_mut(),
                            cat,
                        );
                        cost_total(
                            &raw mut t,
                            label,
                            amount,
                            &raw mut caption as *mut i8,
                            subtotal,
                            &raw mut formula as *mut i8,
                        );
                    }
                    first = i + 1;
                    subtotal = 0.0f64;
                }
            }
            i += 1;
        }
    }
    let last: i32 = t.row;
    let mut lines: i32 = 0;
    if n > 1 {
        {
            let mut i: i32 = 0;
            'cycle4: while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if !include_summary(i, &raw mut order as *mut i32, n, report) {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let mut formula: [i8; 512] = [0; 512];
                    let mut rate: [i8; 80] = [0; 80];
                    summary_formula(
                        &raw mut order as *mut i32,
                        n,
                        last,
                        i,
                        {
                            let old = lines;
                            lines += 1;
                            old
                        },
                        num(report, c"taxRate".as_ptr().cast_mut()),
                        &raw mut formula as *mut i8,
                    );
                    cost_total(
                        &raw mut t,
                        label,
                        amount,
                        cost_summary_label(report, i, &raw mut rate as *mut i8),
                        num(report, SUMMARY_KEYS[i as usize]),
                        &raw mut formula as *mut i8,
                    );
                }
                i += 1;
            }
        }
    }
    return end_table(
        &raw mut t,
        c"Quantities and prices are estimates. Review them before ordering."
            .as_ptr()
            .cast_mut(),
    );
}

unsafe fn printed_amount(lines: *mut Json, column: i32, label: *mut i8, total: f64) {
    let line: *mut Json = push(lines, node(ARRAY));
    let mut buf: [i8; 80] = [0; 80];
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 80]>(),
        c"$%.2f".as_ptr().cast_mut(),
        total,
    );
    push(line, string_value(label));
    while count(line) < column {
        push(line, string_value(c"".as_ptr().cast_mut()));
    }
    push(line, string_value(&raw mut buf as *mut i8));
}

unsafe fn print_materials(
    h: *mut c_void,
    report: *mut Json,
    spec: *mut Json,
    title: *mut u16,
) -> bool {
    if report.is_null() || (flag(report, c"limited".as_ptr().cast_mut()) as i32) != 0 {
        return false;
    }
    let headers: *mut Json = node(ARRAY);
    let lines: *mut Json = node(ARRAY);
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let mut order: [i32; 19] = [0; 19];
    let n: i32 = shown_columns(spec, &raw mut order as *mut i32, true);
    {
        let mut i: i32 = 0;
        while i < n {
            push(
                headers,
                string_value(columns[order[i as usize] as usize].label),
            );
            i += 1;
        }
    }
    let metric: bool = units(plan()) >= MM;
    let groups: bool = option(report, c"group".as_ptr().cast_mut(), true);
    // SAFETY: the rows are live and unchanged while their order is read.
    let items: Vec<ExportItem> = export_items(PlanRef::from_raw(rows), groups);
    let column: i32 = index_of(&raw mut order as *mut i32, n, c"total".as_ptr().cast_mut()) - 1;
    let mut subtotal: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let line: *mut Json = push(lines, node(ARRAY));
                let row: *mut Json = at(rows, items[i as usize].index);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let mut buf: [i8; 96] = [0; 96];
                            push(
                                line,
                                string_value(cell_string(
                                    row,
                                    columns[order[j as usize] as usize],
                                    metric,
                                    &raw mut buf as *mut i8,
                                )),
                            );
                        }
                        j += 1;
                    }
                }
                subtotal += num(row, c"subtotal".as_ptr().cast_mut());
                if column > 0
                    && (i + 1 == count(rows)
                        || items[i as usize].group != items[(i + 1) as usize].group)
                {
                    let mut label: [i8; 512] = [0; 512];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s subtotal".as_ptr().cast_mut(),
                        if (groups as i32) != 0 {
                            text(row, c"category".as_ptr().cast_mut())
                        } else {
                            c"All items".as_ptr().cast_mut()
                        },
                    );
                    printed_amount(lines, column, &raw mut label as *mut i8, subtotal);
                    subtotal = 0.0f64;
                }
            }
            i += 1;
        }
    }
    if n > 1 {
        {
            let mut i: i32 = 0;
            'cycle4: while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if !include_summary(i, &raw mut order as *mut i32, n, report) {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let mut rate: [i8; 80] = [0; 80];
                    printed_amount(
                        lines,
                        if column < 1 { (n - 1) } else { column },
                        cost_summary_label(report, i, &raw mut rate as *mut i8),
                        num(report, SUMMARY_KEYS[i as usize]),
                    );
                }
                i += 1;
            }
        }
    }
    let names: Vec<_> = PlanRef::from_raw(headers)
        .children()
        .map(PlanRef::as_text)
        .collect();
    let ok = !title.is_null()
        && print_rows(
            h,
            wide_units(title),
            &names,
            PlanRef::from_raw(lines),
            PlanRef::empty(),
        );
    drop(headers);
    drop(lines);
    return ok;
}

/// The tab owns its source and its two derived reports. The native
/// controls borrow text only while filling a row and the font only until
/// replacement or window destruction.
struct ListEditor {
    // Menu queries can arrive during a source change. They read just this
    // bit and do not need a second borrow of the editor or its report.
    live: std::rc::Rc<std::cell::Cell<bool>>,
    src: json::Owned,
    raw: json::Owned,
    shown: json::Owned,
    master_spec: json::Owned,
    order: [i32; 19],
    n: i32,
    initial: i32,
    master: bool,
    reverse: bool,
    sum: bool,
    group: bool,
    updating: bool,
    sort: *mut i8,
    query: [i8; 1024],
    font: Option<crate::gdi::DrawingObject>,
    frame: DialogLayout,
    edit: *mut c_void,
    row: i32,
    column: i32,
    original_choice: i32,
    show: i32,
    combo: bool,
    original: [u16; 4096],
    plan: *mut Json,
    revision: u64,
    prices: u64,
}

impl ListEditor {
    fn new(src: json::Owned, prefs: PlanRef<'_>, cmd: i32) -> Self {
        let mut master_spec = json::Owned::empty_object();
        let mut fields = json::Owned::empty_array();
        for key in [
            c"code",
            c"item",
            c"unit",
            c"unitCost",
            c"labor",
            c"equipment",
            c"markup",
            c"waste",
            c"supplier",
            c"manufacturer",
            c"size",
            c"notes",
            c"category",
        ] {
            let mut field = json::Owned::empty_object();
            field.edit().set_text(c"id", key);
            fields.edit().append_owned(field);
        }
        master_spec.edit().replace(c"columns", fields);
        Self {
            live: std::rc::Rc::new(std::cell::Cell::new(!src.view().is(c"kind", c"report"))),
            src,
            master_spec,
            raw: json::Owned::empty_object(),
            shown: json::Owned::empty_object(),
            initial: if cmd == COST_MANAGE { 0 } else { cmd },
            master: cmd == COST_MASTER,
            sum: prefs.option(c"sumSimilar", true),
            group: prefs.option(c"group", true),
            order: [0; 19],
            n: 0,
            reverse: false,
            updating: false,
            sort: null_mut(),
            query: [0; 1024],
            font: None,
            frame: DialogLayout::default(),
            edit: null_mut(),
            row: 0,
            column: 0,
            original_choice: 0,
            show: 0,
            combo: false,
            original: [0; 4096],
            plan: null_mut(),
            revision: 0,
            prices: 0,
        }
    }

    fn replace_source(&mut self, src: json::Owned) {
        self.live.set(!src.view().is(c"kind", c"report"));
        self.src = src;
    }
    fn set_source(&mut self, src: json::Owned) {
        self.replace_source(src);
        self.plan = null_mut();
        self.master = false;
        self.query.fill(0);
    }
}

/// Commands from another window must reacquire the registration. A busy
/// editor cannot be entered again while a popup pumps Windows messages.
struct ListHost {
    editor: std::cell::RefCell<ListEditor>,
    live: std::rc::Rc<std::cell::Cell<bool>>,
    closed: std::cell::Cell<bool>,
}

impl ListHost {
    fn new(editor: ListEditor) -> Self {
        Self {
            live: editor.live.clone(),
            editor: std::cell::RefCell::new(editor),
            closed: std::cell::Cell::new(false),
        }
    }
    fn update<T>(&self, action: impl FnOnce(&mut ListEditor) -> T) -> Option<T> {
        if self.closed.get() {
            return None;
        }
        let mut editor = self.editor.try_borrow_mut().ok()?;
        Some(action(&mut editor))
    }
    /// # Safety
    /// Called for a registered tab on its owning thread. Windows supplies
    /// the notification payloads. Destroy must work even during another edit.
    unsafe fn message(&self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if matches!(msg, 2 | 130) {
            self.closed.set(true);
            if EDITING_LIST.get() == window.handle {
                EDITING_LIST.set(null_mut());
            }
            return i64::from(msg == 2);
        }
        if !window.is_live() {
            return 0;
        }
        self.update(|editor| unsafe { list_dialog(editor, window, msg, wp, lp) })
            .unwrap_or(0)
    }
}

fn list_source_with_defaults(mut source: json::Owned, prefs: PlanRef<'_>) -> json::Owned {
    if !source.view().has(c"spec") && !source.view().is(c"kind", c"report") {
        if let Some(spec) = prefs.field(c"estimatingListSpec").duplicate() {
            source.edit().replace(c"spec", spec);
        }
    }
    source
}

unsafe fn saved_list(e: &mut ListEditor) -> *mut Json {
    return (if (*id(e.src.as_mut_ptr()) as i32) != 0 {
        find_id(
            get(plan(), c"materialsLists".as_ptr().cast_mut()),
            id(e.src.as_mut_ptr()),
        )
    } else {
        null_mut::<Json>()
    });
}

fn saved_source(drawing: PlanRef<'_>, source: PlanRef<'_>) -> Option<json::Owned> {
    if source.id().is_empty() {
        return None;
    }
    Some(
        drawing
            .field(LISTS)
            .find_id(source.id())
            .duplicate()
            .unwrap_or_else(all_floors),
    )
}

/// # Safety
/// Called just after writing the active drawing. Read its current list
/// again after commit, which may dispatch to other parts of the editor.
unsafe fn commit_list(e: &mut ListEditor) {
    let original = DrawingMark::capture();
    unsafe { changed(true) };
    if original.is_some_and(DrawingMark::same_drawing) {
        if let Some(source) = saved_source(unsafe { PlanRef::from_raw(plan()) }, e.src.view()) {
            e.replace_source(source)
        }
    }
}

unsafe fn active_spec(e: &mut ListEditor) -> *mut Json {
    let spec: *mut Json = if (e.master as i32) != 0 {
        e.master_spec.as_mut_ptr()
    } else {
        get(e.src.as_mut_ptr(), c"spec".as_ptr().cast_mut())
    };
    return if !spec.is_null() && (*spec).kind == OBJECT {
        spec
    } else {
        null_mut::<Json>()
    };
}

const PRICE_BOOK: &CStr = c"estimatingMasterList";

/// A list command can start in the main menu or in a workspace tab.
/// Keep the tab's identity, since Windows can reuse a closed handle.
struct ListAction {
    owner: *mut c_void,
    host: Option<std::rc::Rc<ListHost>>,
    drawing: DocumentMark,
}

impl ListAction {
    /// # Safety
    /// The editor lends its current document and main window.
    unsafe fn capture(owner: *mut c_void) -> Option<Self> {
        let drawing = unsafe { DocumentMark::capture() }?;
        let host = if owner == app().main.get() {
            None
        } else {
            Some(workspace_state::<ListHost>(owner)?)
        };
        Some(Self {
            owner,
            host,
            drawing,
        })
    }

    fn open(&self) -> bool {
        match &self.host {
            Some(host) => {
                !host.closed.get()
                    && workspace_state::<ListHost>(self.owner)
                        .is_some_and(|current| std::rc::Rc::ptr_eq(&current, host))
            }
            None => on_editor_thread() && self.owner == app().main.get(),
        }
    }

    /// # Safety
    /// Recheck the current editor after a dialog or message.
    unsafe fn current(&self) -> bool {
        self.open() && unsafe { self.drawing.current() }
    }
}

/// A price answer belongs to one open tab and one version of the shared
/// prices. Edits to unrelated preferences need not cancel the operation.
struct PricePrompt {
    action: ListAction,
    keys: json::Owned,
    profile: ProfileRevision,
}

impl PricePrompt {
    /// # Safety
    /// The current drawing and profile must be readable on the UI thread.
    unsafe fn capture(owner: *mut c_void) -> Option<Self> {
        let action = unsafe { ListAction::capture(owner) }?;
        let mut keys = json::Owned::empty_object();
        keys.edit().set_flag(PRICE_BOOK, true);
        let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
        let profile = ProfileRevision::capture_fields(ProfileFile::Settings, prefs, keys.view());
        Some(Self {
            action,
            keys,
            profile,
        })
    }

    /// # Safety
    /// Read only the current profile and drawing after dispatch returns.
    unsafe fn current(&self) -> bool {
        unsafe { self.action.current() && self.profile.current_fields(self.keys.view()) }
    }
}

fn store_prices(
    mut prefs: PlanEdit<'_>,
    prices: json::Owned,
    persist: impl FnOnce(PlanRef<'_>) -> bool,
) -> bool {
    if prices.view().kind() != OBJECT
        || prices.view().count() > MAX_COST_ROWS
        || prices.view().encode_bounded(768 * 1024).is_none()
        || prefs.view().kind() != OBJECT
    {
        return false;
    }
    // Write a detached candidate. Even the identity and order of the
    // old fields stay intact if the settings file cannot be replaced.
    let Some(mut proposed) = prefs.view().duplicate() else {
        return false;
    };
    let Some(copy) = prices.view().duplicate() else {
        return false;
    };
    proposed.edit().replace(PRICE_BOOK, copy);
    if !persist(proposed.view()) {
        return false;
    }
    prefs.replace(PRICE_BOOK, prices);
    true
}

/// # Safety
/// The editor owns its current preferences. Notify other controls only
/// after the file and the in-memory price book agree.
unsafe fn save_prices(h: *mut c_void, prices: json::Owned) -> bool {
    if store_prices(
        unsafe { PlanEdit::from_raw(app().prefs.get()) },
        prices,
        persist_preferences,
    ) {
        unsafe { browser_refresh(P_ESTIMATE, true) };
        for kind in [ESTIMATE, COST_MASTER] {
            let other = workspace_find(kind);
            if !other.is_null() && other != h {
                unsafe {
                    PostMessageW(other, 32768 + 50, 0, 0);
                }
            }
        }
        return true;
    }
    unsafe {
        native_prompt(h,wide_ptr!("The master list could not be saved. Check the settings folder and the limits of 4,096 prices and 768 KB."),wide_ptr!("Master List"),48)
    };
    false
}

/// # Safety
/// The editor lends its current preferences while making a private copy.
unsafe fn draft_prices() -> json::Owned {
    let prices = unsafe { PlanRef::from_raw(app().prefs.get()) }.field(PRICE_BOOK);
    if prices.kind() == OBJECT {
        if let Some(copy) = prices.duplicate() {
            return copy;
        }
    }
    json::Owned::empty_object()
}

/// Prices used by the plan come first, then by cost code.
fn master_order(a: PlanRef<'_>, b: PlanRef<'_>) -> Ordering {
    b.flag(c"_used")
        .cmp(&a.flag(c"_used"))
        .then_with(|| caseless_order(a.text(c"code"), b.text(c"code")))
}

fn master_rows(
    mut rows: PlanEdit<'_>,
    show: i32,
    book: PlanRef<'_>,
    built: PlanRef<'_>,
    local_prices: PlanRef<'_>,
) {
    const OMIT: [&CStr; 10] = [
        c"qty",
        c"extra",
        c"floor",
        c"equipment",
        c"markup",
        c"supplier",
        c"manufacturer",
        c"notes",
        c"size",
        c"sku",
    ];
    for i in (0..rows.view().count()).rev() {
        if show == 1 && !rows.view().at(i).key().is_some_and(|key| book.has(key)) {
            rows.remove(i);
            continue;
        }
        let mut row = rows.at(i);
        row.set_flag(c"_used", true);
        row.retain_fields(|key| !OMIT.contains(&key));
    }
    for item in built.children() {
        let code = item.text(c"code");
        if !price_code(code) || rows.view().has(code) || (show != 2 && !book.has(code)) {
            continue;
        }
        let mut row = rows.ensure_object(code);
        row.set_text(c"description", item.text(c"description"));
        row.set_text(c"unit", item.text(c"unit"));
        copy_cost_fields(&mut row, item, &PRICE_NUMBERS);
        row.set_text(c"source", c"Built-in");
    }
    for item in book.children() {
        let Some(key) = item.key().filter(|code| price_code(code)) else {
            continue;
        };
        if item.kind() != OBJECT {
            continue;
        }
        let mut row = rows.ensure_object(key);
        if !row.view().flag(c"_used") && !item.text(c"unit").is_empty() {
            row.set_text(c"unit", item.text(c"unit"))
        }
        if !item.text(c"description").is_empty() {
            row.set_text(c"description", item.text(c"description"))
        }
        copy_cost_fields(&mut row, item, &PRICE_NUMBERS);
        copy_cost_fields(&mut row, item, &PRICE_INFO);
        if item.has(c"unitCost") {
            row.set_text(c"source", c"Master");
            row.unset(c"missing");
        }
    }
    for i in 0..rows.view().count() {
        let mut row = rows.at(i);
        let Some(key) = row.view().key().map(CStr::to_owned) else {
            continue;
        };
        let local = local_prices.field(&key);
        row.set_flag(c"_master", true);
        row.set_text(c"code", &key);
        if row.view().text(c"description").is_empty() {
            row.set_text(c"description", &key)
        }
        if row.view().text(c"unit").is_empty() {
            row.set_text(c"unit", c"ea")
        }
        if row.view().text(c"source").is_empty() {
            row.set_text(c"source", c"Missing");
            row.set_flag(c"missing", true);
        }
        let own = local.has(c"unitCost");
        let suffix = if own { c" + plan" } else { c"" };
        let label = bounded_label(&[row.view().text(c"source"), suffix], 127);
        row.set_text(c"category", &label);
        if own {
            row.set_number(c"_planPrice", local.num(c"unitCost"))
        }
    }
    rows.sort_rows(master_order)
}

/// # Safety
/// Called on the editor thread with the drawing, catalog and preferences
/// stable. Only the new catalog report is modified.
unsafe fn master_table(show: i32) -> json::Owned {
    let drawing = unsafe { plan() };
    let Some(mut report) = (unsafe { json::Owned::take_root(catalog_estimate(drawing)) }) else {
        return json::Owned::empty_object();
    };
    let book = unsafe { PlanRef::from_raw(app().prefs.get()) }.field(PRICE_BOOK);
    let built = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"prices");
    let local = unsafe { PlanRef::from_raw(drawing) }.field(c"costs");
    master_rows(report.edit().field(c"rows"), show, book, built, local);
    report
}

unsafe fn edit_defaults(h: *mut c_void, e: Option<&mut ListEditor>) {
    let s: *mut Json = get(plan(), c"estimateSettings".as_ptr().cast_mut());
    let draft: *mut Json = if !s.is_null() && (*s).kind == OBJECT {
        copy(s)
    } else {
        node(OBJECT)
    };
    let mut fields: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"markup".as_ptr().cast_mut(),
            label: wide_ptr!("Markup (%)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -100i32 as f64,
            max: 1000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"taxRate".as_ptr().cast_mut(),
            label: wide_ptr!("Material tax (%)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 100.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"flooringWaste".as_ptr().cast_mut(),
            label: wide_ptr!("Floor waste (%)"),
            type_: REAL_VALUE,
            initial: 10.0f64,
            min: 0.0f64,
            max: 100.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"paintCoverage".as_ptr().cast_mut(),
            label: wide_ptr!("Paint coverage (sq ft/gal)"),
            type_: REAL_VALUE,
            initial: 350.0f64,
            min: 50.0f64,
            max: 2000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"paintCoats".as_ptr().cast_mut(),
            label: wide_ptr!("Paint coats"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 6.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"primer".as_ptr().cast_mut(),
            label: wide_ptr!("Include drywall primer"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Estimating Defaults"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32),
        owner: h,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        put(plan(), c"estimateSettings".as_ptr().cast_mut(), draft);
        if let Some(e) = e {
            commit_list(e);
        } else {
            changed(true);
        }
    } else {
        drop(draft);
    }
}

#[no_mangle]
pub unsafe extern "C" fn estimate_defaults() {
    edit_defaults(app().main.get(), None);
}

impl ListEditor {
    fn row_view(&self, index: i32) -> PlanRef<'_> {
        let index = self
            .shown
            .view()
            .field(c"rows")
            .at(index)
            .number(c"rowIndex", -1.);
        if !index.is_finite() || index.fract() != 0. || index < 0. {
            return PlanRef::empty();
        }
        self.raw.view().field(c"rows").at(index as i32)
    }
}

/// # Safety
/// The editor owns the list control. Borrowed rows expire on the next
/// refresh. Only a request for the current selection sends a message.
unsafe fn raw_row(h: *mut c_void, e: &ListEditor, i: i32) -> *mut Json {
    let index = if i < 0 {
        unsafe { SendMessageW(GetDlgItem(h, 10), 4096 + 12, u64::MAX, 2) as i32 }
    } else {
        i
    };
    e.row_view(index).as_ptr().cast_mut()
}

unsafe fn edit_cost(h: *mut c_void, e: &mut ListEditor, add: bool) {
    let Some(before) = PricePrompt::capture(h) else {
        return;
    };
    let r: *mut Json = (if (add as i32) != 0 {
        null_mut::<Json>()
    } else {
        raw_row(h, e, -1i32)
    });
    if r.is_null() && !add {
        return;
    }
    let report: bool = !e.master
        && (is(
            e.src.as_mut_ptr(),
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let manual: bool = !e.master
        && !report
        && ((add as i32) != 0 || !get(r, c"manualIndex".as_ptr().cast_mut()).is_null());
    if (add as i32) != 0
        && (manual as i32) != 0
        && ((is(
            get(e.src.as_mut_ptr(), c"scope".as_ptr().cast_mut()),
            c"kind".as_ptr().cast_mut(),
            c"room".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                get(e.src.as_mut_ptr(), c"scope".as_ptr().cast_mut()),
                c"kind".as_ptr().cast_mut(),
                c"selection".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        native_prompt(h, wide_ptr!("Manual items belong to a floor, the whole plan, or a saved report. Generate a report to add a row to this selection."), wide_ptr!("Materials"),  64u32 );
        return;
    }
    let pricebook: *mut Json = get(
        app().prefs.get(),
        c"estimatingMasterList".as_ptr().cast_mut(),
    );
    let owner: *mut Json = if (report as i32) != 0 {
        saved_list(e)
    } else {
        plan()
    };
    let collection: *mut i8 = if (report as i32) != 0 {
        c"rows".as_ptr().cast_mut()
    } else {
        c"materialsListRows".as_ptr().cast_mut()
    };
    let typed: *mut Json = get(owner, collection);
    let index: i32 = clamp(
        num(
            r,
            if (report as i32) != 0 {
                c"reportIndex".as_ptr().cast_mut()
            } else {
                c"manualIndex".as_ptr().cast_mut()
            },
        ),
        0.0f64,
        MAX_COST_ROWS as f64,
    ) as i32;
    let old: *mut Json = (if (add as i32) != 0 {
        null_mut::<Json>()
    } else {
        (if (report as i32) != 0 || (manual as i32) != 0 {
            at(typed, index)
        } else {
            get(
                if (e.master as i32) != 0 {
                    pricebook
                } else {
                    get(plan(), c"costs".as_ptr().cast_mut())
                },
                text(r, c"code".as_ptr().cast_mut()),
            )
        })
    });
    if ((report as i32) != 0 || (manual as i32) != 0)
        && (owner.is_null() || ((add as i32) != 0 && count(typed) >= MAX_COST_ROWS))
    {
        return;
    }
    let draft: *mut Json = if !old.is_null() && (*old).kind == OBJECT {
        copy(old)
    } else {
        node(OBJECT)
    };
    let defaults: *mut Json = if !r.is_null() { copy(r) } else { node(OBJECT) };
    if add {
        setstr(
            draft,
            c"unit".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
        );
        if !e.master {
            setstr(
                draft,
                c"category".as_ptr().cast_mut(),
                c"General".as_ptr().cast_mut(),
            );
            setnum(draft, c"qty".as_ptr().cast_mut(), 1.0f64);
            setnum(
                draft,
                c"markup".as_ptr().cast_mut(),
                num(
                    get(plan(), c"estimateSettings".as_ptr().cast_mut()),
                    c"markup".as_ptr().cast_mut(),
                ),
            );
            if (manual as i32) != 0
                && (is(
                    get(e.src.as_mut_ptr(), c"scope".as_ptr().cast_mut()),
                    c"kind".as_ptr().cast_mut(),
                    c"level".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                setstr(
                    draft,
                    c"levelId".as_ptr().cast_mut(),
                    text(
                        get(e.src.as_mut_ptr(), c"scope".as_ptr().cast_mut()),
                        c"levelId".as_ptr().cast_mut(),
                    ),
                );
            }
        }
    }
    let live: bool = !e.master && !report && !manual;
    if live {
        setstr(
            defaults,
            c"descriptionEdit".as_ptr().cast_mut(),
            text(r, c"description".as_ptr().cast_mut()),
        );
        setstr(
            defaults,
            c"sku".as_ptr().cast_mut(),
            item_text(r, c"code".as_ptr().cast_mut()),
        );
    }
    let name: *mut i8 = if (report as i32) != 0 {
        c"item".as_ptr().cast_mut()
    } else {
        (if (live as i32) != 0 {
            c"descriptionEdit".as_ptr().cast_mut()
        } else {
            c"description".as_ptr().cast_mut()
        })
    };
    let levels: *mut Json = node(ARRAY);
    let floors: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    setstr(
        list_row(levels, c"All floors".as_ptr().cast_mut(), null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    {
        let mut j: i32 = 0;
        while j < count(floors) {
            push(levels, copy(at(floors, j)));
            j += 1;
        }
    }
    let mut fields: [Setting; 24] = [Setting::default(); 24];
    let mut n: i32 = 0;
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Item"),
        path: name,
        label: wide_ptr!("Description"),
        type_: LABEL,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Item"),
        path: if (live as i32) != 0 {
            c"sku".as_ptr().cast_mut()
        } else {
            c"code".as_ptr().cast_mut()
        },
        label: wide_ptr!("Code"),
        type_: if (e.master as i32) != 0 && !add {
            READ_FIELD
        } else {
            LABEL
        },
        ..Default::default()
    };
    if !e.master {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Item"),
            path: c"category".as_ptr().cast_mut(),
            label: wide_ptr!("Category"),
            type_: LABEL,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Item"),
            path: c"subcategory".as_ptr().cast_mut(),
            label: wide_ptr!("Subcategory"),
            type_: LABEL,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Item"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Plan label"),
            type_: LABEL,
            ..Default::default()
        };
        if manual {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Item"),
                path: c"levelId".as_ptr().cast_mut(),
                label: wide_ptr!("Floor"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: null_mut::<i8>(),
                items: levels,
            };
        }
        if report {
            fields[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Item"),
                path: c"floor".as_ptr().cast_mut(),
                label: wide_ptr!("Floor"),
                type_: LABEL,
                ..Default::default()
            };
        }
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Item"),
            path: c"qty".as_ptr().cast_mut(),
            label: wide_ptr!("Count"),
            type_: if (live as i32) != 0 {
                READ_FIELD
            } else {
                REAL_VALUE
            },
            initial: 0.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Item"),
            path: c"extra".as_ptr().cast_mut(),
            label: wide_ptr!("Extra"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..Default::default()
        };
    }
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Item"),
        path: c"unit".as_ptr().cast_mut(),
        label: wide_ptr!("Pricing unit"),
        type_: if (live as i32) != 0 {
            READ_FIELD
        } else {
            CHOICE
        },
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: (if (live as i32) != 0 {
            null_mut::<i8>()
        } else {
            c"ea|lf|sf|sy|cy|bf|sq|gal|lb|hr".as_ptr().cast_mut()
        }),
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Costs"),
        path: c"unitCost".as_ptr().cast_mut(),
        label: wide_ptr!("Price per pricing unit"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Costs"),
        path: c"markup".as_ptr().cast_mut(),
        label: wide_ptr!("Markup (%)"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: -100i32 as f64,
        max: 1000.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Costs"),
        path: c"labor".as_ptr().cast_mut(),
        label: wide_ptr!("Labor per pricing unit"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Costs"),
        path: c"equipment".as_ptr().cast_mut(),
        label: wide_ptr!("Equipment per pricing unit"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..Default::default()
    };
    if (live as i32) != 0 || (e.master as i32) != 0 {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Costs"),
            path: c"waste".as_ptr().cast_mut(),
            label: wide_ptr!("Waste (%)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000.0f64,
            ..Default::default()
        };
    }
    if live {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Costs"),
            path: c"source".as_ptr().cast_mut(),
            label: wide_ptr!("Price source"),
            type_: READ_FIELD,
            ..Default::default()
        };
    }
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Supplier"),
        path: c"supplier".as_ptr().cast_mut(),
        label: wide_ptr!("Supplier"),
        type_: LABEL,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Supplier"),
        path: c"manufacturer".as_ptr().cast_mut(),
        label: wide_ptr!("Manufacturer"),
        type_: LABEL,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Supplier"),
        path: c"size".as_ptr().cast_mut(),
        label: wide_ptr!("Size"),
        type_: LABEL,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Supplier"),
        path: c"notes".as_ptr().cast_mut(),
        label: wide_ptr!("Comment"),
        type_: LABEL,
        ..Default::default()
    };
    if e.master {
        fields[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Supplier"),
            path: c"sku".as_ptr().cast_mut(),
            label: wide_ptr!("Supplier SKU"),
            type_: LABEL,
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: if (e.master as i32) != 0 {
            wide_ptr!("Master Price")
        } else {
            (if (report as i32) != 0 {
                wide_ptr!("Report Item")
            } else {
                (if (manual as i32) != 0 {
                    wide_ptr!("Manual Item")
                } else {
                    wide_ptr!("Plan Item Costs")
                })
            })
        },
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        owner: h,
        defaults: defaults,
        ..Default::default()
    };
    'cycle2: while before.current() && inspect_settings(&raw mut ui) && before.current() {
        if (((manual as i32) != 0 || (report as i32) != 0)
            && ((*text(draft, name)) == 0 || num(draft, c"qty".as_ptr().cast_mut()) < 0.0f64))
        {
            native_prompt(
                h,
                wide_ptr!("Enter an item description and a valid count."),
                ui.title,
                48u32,
            );
            {
                continue 'cycle2;
            }
        }
        if e.master {
            let code: *mut i8 = if (add as i32) != 0 {
                text(draft, c"code".as_ptr().cast_mut())
            } else {
                text(r, c"code".as_ptr().cast_mut())
            };
            let code = CStr::from_ptr(code);
            let mut prices = draft_prices();
            if !price_code(code) || (add && prices.view().has(code)) {
                native_prompt(h, wide_ptr!("Enter a unique item code."), ui.title, 48);
                continue 'cycle2;
            }
            let Some(mut entry) = PlanRef::from_raw(draft).duplicate() else {
                break;
            };
            entry.edit().unset(c"code");
            for field in [c"description", c"unit"] {
                if entry.view().text(field).is_empty() {
                    entry
                        .edit()
                        .set_text(field, PlanRef::from_raw(defaults).text(field));
                }
            }
            prices.edit().replace(code, entry);
            save_prices(h, prices);
        } else if (manual as i32) != 0 || (report as i32) != 0 {
            // The prompt may have rebuilt an identical row with a new address.
            let current = if report { saved_list(e) } else { plan() };
            let dest = if add {
                create(current, collection, null_mut())
            } else {
                at(get(current, collection), index)
            };
            if dest.is_null() {
                break;
            }
            merge_fields(dest, draft);
            if (manual as i32) != 0 && (*text(dest, c"levelId".as_ptr().cast_mut())) == 0 {
                unset(dest, c"levelId".as_ptr().cast_mut());
            }
            commit_list(e);
        } else {
            let costs: *mut Json = ensure(plan(), c"costs".as_ptr().cast_mut(), OBJECT);
            if count(draft) != 0 {
                put(costs, text(r, c"code".as_ptr().cast_mut()), copy(draft));
            }
            commit_list(e);
        }
        break 'cycle2;
    }
    drop(levels);
    drop(draft);
    drop(defaults);
}

unsafe fn update_spec(h: *mut c_void, e: &mut ListEditor) {
    let spec: *mut Json = active_spec(e);
    let draft: *mut Json = if !spec.is_null() {
        copy(spec)
    } else {
        node(OBJECT)
    };
    let rows: *mut Json = get(e.raw.as_mut_ptr(), c"rows".as_ptr().cast_mut());
    let cats: *mut Json = node(ARRAY);
    let suppliers: *mut Json = node(ARRAY);
    const MAX_CATEGORIES: i32 = 96;
    const CHOICES: i32 = 115;
    put(draft, c"_included".as_ptr().cast_mut(), node(OBJECT));
    let grid: *mut Json = get(draft, c"grid".as_ptr().cast_mut());
    if !grid.is_null() && (*grid).kind != OBJECT {
        unset(draft, c"grid".as_ptr().cast_mut());
    }
    setstr(
        list_row(
            suppliers,
            c"All suppliers".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    setstr(
        list_row(
            suppliers,
            c"No supplier".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"#none".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let s: *mut i8 = text(at(rows, i), c"category".as_ptr().cast_mut());
                let vendor: *mut i8 = text(at(rows, i), c"supplier".as_ptr().cast_mut());
                if ((*s as i32) != 0 && find_id(cats, s).is_null() && count(cats) < MAX_CATEGORIES)
                {
                    setstr(
                        list_row(cats, s, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        s,
                    );
                }
                if ((*vendor as i32) != 0
                    && find_id(suppliers, vendor).is_null()
                    && count(suppliers) < 1000)
                {
                    setstr(
                        list_row(suppliers, vendor, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        vendor,
                    );
                }
            }
            i += 1;
        }
    }
    let mut fields: [Setting; 121] = [Setting::default(); 121];
    let labels: *mut [u16; 128] = (resize(
        null_mut::<c_void>(),
        (size_of::<[u16; 128]>()
            * ((((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32) + count(cats))
                as usize)),
    ) as *mut [u16; 128]);
    let mut keys: [[i8; 40]; 115] = [[0; 40]; 115];
    let mut n: i32 = 0;
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Display"),
        path: c"supplier".as_ptr().cast_mut(),
        label: wide_ptr!("Supplier"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: suppliers,
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Display"),
        path: c"fontSize".as_ptr().cast_mut(),
        label: wide_ptr!("Text size"),
        type_: CHOICE,
        initial: 1.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"small=Small|normal=Normal|large=Large".as_ptr().cast_mut(),
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Display"),
        path: c"grid.horizontal".as_ptr().cast_mut(),
        label: wide_ptr!("Horizontal grid"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Display"),
        path: c"grid.vertical".as_ptr().cast_mut(),
        label: wide_ptr!("Vertical grid"),
        type_: CHECK_BOX,
        initial: 0.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Display"),
        path: c"grid.solid".as_ptr().cast_mut(),
        label: wide_ptr!("Solid lines"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..Default::default()
    };
    fields[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("Display"),
        path: c"_note".as_ptr().cast_mut(),
        label: wide_ptr!("Excluded from totals"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Hidden extra, labor, markup and equipment"
            .as_ptr()
            .cast_mut(),
        ..Default::default()
    };
    {
        let mut i: i32 = 0;
        'cycle2: while (i
            < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32) + count(cats))
        {
            {
                let column: bool =
                    (i < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32));
                if (column as i32) != 0
                    && ((!e.master
                        && strcmp(columns[i as usize].id, c"waste".as_ptr().cast_mut()) == 0)
                        || ((e.master as i32) != 0
                            && !show_column(e.master_spec.as_mut_ptr(), i)
                            && find_id(
                                get(e.master_spec.as_mut_ptr(), c"columns".as_ptr().cast_mut()),
                                columns[i as usize].id,
                            )
                            .is_null()))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let label: *mut i8 = (if (column as i32) != 0 {
                    columns[i as usize].label
                } else {
                    id(at(
                        cats,
                        (i - ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)),
                    ))
                });
                wide(
                    labels.offset(i as isize) as *mut u16,
                    ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
                    label,
                );
                snprintf(
                    (&raw mut keys as *mut [i8; 40]).offset(i as isize) as *mut i8,
                    size_of::<[i8; 40]>(),
                    c"_included.%d".as_ptr().cast_mut(),
                    i,
                );
                let value: *mut Json = node(J_BOOL);
                (*value).number = (if (column as i32) != 0 {
                    (show_column(spec, i) as i32)
                } else {
                    (!hidden_category(spec, label) as i32)
                }) as f64;
                assign_property(
                    draft,
                    (&raw mut keys as *mut [i8; 40]).offset(i as isize) as *mut i8,
                    value,
                );
                fields[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = Setting {
                    page: if (column as i32) != 0 {
                        wide_ptr!("Columns")
                    } else {
                        wide_ptr!("Categories")
                    },
                    path: (&raw mut keys as *mut [i8; 40]).offset(i as isize) as *mut i8,
                    label: labels.offset(i as isize) as *mut u16,
                    type_: CHECK_BOX,
                    ..Default::default()
                };
            }
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Materials List Settings"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        owner: h,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let ordered: *mut Json = put(draft, c"columns".as_ptr().cast_mut(), node(ARRAY));
        let old: *mut Json = get(spec, c"columns".as_ptr().cast_mut());
        let mut visible0: bool = false;
        {
            let mut i: i32 = 0;
            'cycle3: while (i < count(old)
                + ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32))
            {
                {
                    let k: i32 = if i < count(old) {
                        column_index(id(at(old, i)))
                    } else {
                        (i - count(old))
                    };
                    if (k < 0
                        || (*((&raw mut keys as *mut [i8; 40]).offset(k as isize) as *mut i8)) == 0
                        || !find_id(ordered, columns[k as usize].id).is_null())
                    {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let value: *mut Json = property(
                        draft,
                        (&raw mut keys as *mut [i8; 40]).offset(k as isize) as *mut i8,
                    );
                    let shown: bool = !value.is_null() && (*value).number != 0.0f64;
                    let a: *mut Json = push(ordered, node(OBJECT));
                    setstr(a, c"id".as_ptr().cast_mut(), columns[k as usize].id);
                    setbool(a, c"visible".as_ptr().cast_mut(), shown);
                    {
                        let place = &raw mut visible0;
                        *place = ((*place as i32) | (shown as i32)) != 0;
                        *place
                    };
                }
                i += 1;
            }
        }
        if !visible0 {
            setbool(
                find_id(ordered, c"item".as_ptr().cast_mut()),
                c"visible".as_ptr().cast_mut(),
                true,
            );
        }
        let hidden: *mut Json = put(draft, c"hiddenCategories".as_ptr().cast_mut(), node(ARRAY));
        let prev: *mut Json = get(spec, c"hiddenCategories".as_ptr().cast_mut());
        {
            let mut j: i32 = 0;
            while j < count(prev) {
                if find_id(cats, str(at(prev, j))).is_null() {
                    push(hidden, copy(at(prev, j)));
                }
                j += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(cats) {
                {
                    let value: *mut Json = property(
                        draft,
                        ((&raw mut keys as *mut [i8; 40]).offset(
                            (((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32) + i)
                                as isize,
                        ) as *mut i8),
                    );
                    if !value.is_null() && (*value).number == 0.0 {
                        push(hidden, string_value(id(at(cats, i))));
                    }
                }
                i += 1;
            }
        }
        if !get(spec, c"_included".as_ptr().cast_mut()).is_null() {
            put(
                draft,
                c"_included".as_ptr().cast_mut(),
                copy(get(spec, c"_included".as_ptr().cast_mut())),
            );
        } else {
            unset(draft, c"_included".as_ptr().cast_mut());
        }
        if e.master {
            e.master_spec = json::Owned::take_root(draft).unwrap_or_else(json::Owned::empty_object);
        } else {
            put(e.src.as_mut_ptr(), c"spec".as_ptr().cast_mut(), draft);
            let saved: *mut Json = saved_list(e);
            if !saved.is_null() {
                put(saved, c"spec".as_ptr().cast_mut(), copy(draft));
                commit_list(e);
            } else if native_prompt(
                h,
                wide_ptr!("Use these settings for new materials lists too?"),
                ui.title,
                (4 | 256) as u32,
            ) == 6
            {
                put(
                    app().prefs.get(),
                    c"estimatingListSpec".as_ptr().cast_mut(),
                    copy(draft),
                );
                if !preferences_save() {
                    native_prompt(
                        h,
                        wide_ptr!("Could not save the default list settings."),
                        ui.title,
                        48u32,
                    );
                }
            }
        }
    } else {
        drop(draft);
    }
    free(labels as *mut c_void);
    drop(cats);
    drop(suppliers);
}

fn unique_list_name(lists: PlanRef<'_>, draft: PlanRef<'_>) -> bool {
    let name = draft.text(c"name");
    name.to_bytes()
        .iter()
        .any(|b| !matches!(b, b' ' | b'\r' | b'\n' | b'\t'))
        && !lists.children().any(|row| {
            row.id() != draft.id() && caseless_order(row.text(c"name"), name) == Ordering::Equal
        })
}

/// # Safety
/// The supplied owner and editor belong to this UI thread. The name
/// draft is independent of the tab and any saved list being renamed.
unsafe fn name_list(
    action: &ListAction,
    title: &'static [u16],
    mut draft: json::Owned,
) -> Option<CString> {
    let mut fields = InspectorFields::default();
    fields.add(
        wide_str!("Materials list"),
        c"name",
        wide_str!("Name"),
        LABEL,
    );
    while unsafe { action.current() } {
        let dialog = Inspector {
            owner: action.owner,
            ..Default::default()
        };
        if !unsafe { fields.edit_using(title, &mut draft, dialog) } || !unsafe { action.current() }
        {
            break;
        }
        let lists = unsafe { PlanRef::from_raw(plan()) }.field(LISTS);
        if unique_list_name(lists, draft.view()) {
            return Some(draft.view().text(c"name").to_owned());
        }
        unsafe {
            native_prompt(
                action.owner,
                wide_ptr!("Enter a unique list name."),
                title.as_ptr().cast_mut(),
                48,
            )
        };
    }
    None
}

unsafe fn export_costs(e: &mut ListEditor, report: bool) -> *mut Json {
    let data: *mut Json = filtered_materials(
        e.raw.as_mut_ptr(),
        active_spec(e),
        if (report as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            (&raw mut e.query as *mut i8)
        },
        e.sort,
        e.reverse,
        true,
        report,
    );
    setbool(data, c"group".as_ptr().cast_mut(), e.group);
    return data;
}

fn suggested_name(source: PlanRef<'_>, report: bool) -> json::Owned {
    let name = if !report && !source.id().is_empty() {
        let base = bounded_label(&[source.text(c"name")], 520);
        bounded_label(&[&base, c" copy"], 639)
    } else {
        let prefix = if report {
            c"Report - "
        } else {
            c"Materials List - "
        };
        let scope = bounded_label(&[source.text(c"scopeLabel")], 520);
        bounded_label(&[prefix, &scope], 639)
    };
    let mut draft = json::Owned::empty_object();
    draft.edit().set_text(c"name", &name);
    draft
}

/// # Safety
/// This tab belongs to the UI thread. Snapshot the rows and edit the
/// drawing only after checking the response against the original tab.
unsafe fn save_as(h: *mut c_void, e: &mut ListEditor, report: bool) {
    let Some(before) = (unsafe { PricePrompt::capture(h) }) else {
        return;
    };
    let title: &[u16] = if report {
        wide_str!("Generate Report")
    } else {
        wide_str!("Save Materials List")
    };
    let draft = suggested_name(e.src.view(), report);
    let Some(name) = (unsafe { name_list(&before.action, title, draft) }) else {
        return;
    };
    if !unsafe { before.current() } {
        return;
    }
    let data = if report {
        unsafe { json::Owned::take_root(export_costs(e, true)) }
    } else {
        None
    };
    let lines = if report {
        let Some(data) = data.as_ref() else { return };
        data.view()
    } else if e.src.view().is(c"kind", c"report") {
        e.raw.view()
    } else {
        PlanRef::empty()
    };
    let saved = StoredList::capture(e.src.view(), lines, &name)
        .and_then(|list| list.append(unsafe { PlanEdit::from_raw(plan()) }))
        .and_then(|item| item.view().duplicate());
    if let Some(saved) = saved {
        e.replace_source(saved);
        unsafe { commit_list(e) }
        if before.action.open() {
            // This action holds the tab's only editor borrow. Reset the
            // filter without relying on a recursive EN_CHANGE notification.
            e.query.fill(0);
            unsafe { SetDlgItemTextW(h, 22, wide_ptr!("")) };
        }
    } else {
        unsafe {
            native_prompt(
                h,
                wide_ptr!("Cannot save an incomplete list or more than 128 lists in one plan."),
                wide_ptr!("Materials"),
                48,
            )
        };
    }
}

fn saved_choices(lists: PlanRef<'_>) -> Vec<ListChoice> {
    lists
        .children()
        .enumerate()
        .map(|(i, row)| {
            let kind = if row.is(c"kind", c"report") {
                c"Report"
            } else {
                c"Live list"
            };
            let date = bounded_label(&[row.text(c"created")], 10);
            let hint = bounded_label(&[kind, c"   ", row.text(c"scopeLabel"), c"   ", &date], 511);
            ListChoice::new(row.text(c"name"), &hint, i as i32, !row.is_null())
        })
        .collect()
}

enum ListChange<'a> {
    Rename(&'a CStr),
    Duplicate(&'a CStr),
    Delete,
}

fn change_saved_list(
    mut drawing: PlanEdit<'_>,
    index: i32,
    mut source: json::Owned,
    change: ListChange<'_>,
) -> bool {
    let lists = drawing.view().field(LISTS);
    if lists.kind() != ARRAY
        || source.view().kind() != OBJECT
        || !lists.at(index).same_value(source.view())
    {
        return false;
    }
    match change {
        ListChange::Delete => drawing.field(LISTS).remove(index),
        ListChange::Rename(name) => drawing.field(LISTS).at(index).set_text(c"name", name),
        ListChange::Duplicate(name) => {
            if lists.count() >= MAX_LISTS {
                return false;
            }
            source.edit().unset(c"id");
            source.edit().set_text(c"name", name);
            let mut copy = drawing.append_entity(LISTS, None);
            if copy.view().is_null() {
                return false;
            }
            copy.merge(source);
        }
    }
    true
}

/// # Safety
/// Called for the current editor or its live materials tab. No references
/// into the drawing survive the choice, name or confirmation dialogs.
unsafe fn manage_lists(h: *mut c_void) -> Option<json::Owned> {
    let original = DrawingMark::capture()?;
    while original.same_drawing() {
        let action = unsafe { ListAction::capture(h) }?;
        let rows = saved_choices(unsafe { PlanRef::from_raw(plan()) }.field(LISTS));
        if rows.is_empty() {
            unsafe {
                native_prompt(
                    h,
                    wide_ptr!("No saved lists. Use Save as or Report in the materials list."),
                    wide_ptr!("Materials List Management"),
                    64,
                )
            };
            return None;
        }
        let prompt = ChoicePrompt::new(
            wide_str!("Materials List Management"),
            rows,
            0,
            wide_str!("Choose"),
        );
        let index = unsafe { prompt.show(h) };
        if index < 0 || !unsafe { action.current() } {
            return None;
        }
        let source = unsafe { PlanRef::from_raw(plan()) }
            .field(LISTS)
            .at(index)
            .duplicate()?;
        let actions = [c"Open", c"Rename", c"Duplicate", c"Delete"]
            .into_iter()
            .enumerate()
            .map(|(i, item)| {
                let hint = if i == 0 {
                    source.view().text(c"name")
                } else {
                    c""
                };
                ListChoice::new(item, hint, i as i32, true)
            })
            .collect();
        let dialog = ChoicePrompt::new(wide_str!("Saved List"), actions, 0, wide_str!("OK"));
        let op = unsafe { dialog.show(h) };
        if !unsafe { action.current() } {
            return None;
        }
        let name;
        let change = match op {
            0 => return Some(source),
            3 => {
                let answer = unsafe {
                    native_prompt(
                        h,
                        wide_ptr!("Delete this saved list from the plan?"),
                        wide_ptr!("Materials"),
                        4 | 256,
                    )
                };
                if !unsafe { action.current() } {
                    return None;
                }
                if answer != 6 {
                    continue;
                }
                ListChange::Delete
            }
            1 | 2 => {
                let mut draft = json::Owned::empty_object();
                if op == 1 {
                    draft.edit().set_text(c"id", source.view().id())
                }
                draft.edit().set_text(c"name", source.view().text(c"name"));
                let title: &[u16] = if op == 1 {
                    wide_str!("Rename List")
                } else {
                    wide_str!("Duplicate List")
                };
                let answer = unsafe { name_list(&action, title, draft) };
                if !unsafe { action.current() } {
                    return None;
                }
                let Some(answer) = answer else { continue };
                name = answer;
                if op == 1 {
                    ListChange::Rename(&name)
                } else {
                    if unsafe { PlanRef::from_raw(plan()) }.field(LISTS).count() >= MAX_LISTS {
                        unsafe {
                            native_prompt(
                                h,
                                wide_ptr!("This plan already has 128 saved lists."),
                                wide_ptr!("Materials"),
                                48,
                            )
                        };
                        if !unsafe { action.current() } {
                            return None;
                        }
                        continue;
                    }
                    ListChange::Duplicate(&name)
                }
            }
            _ => continue,
        };
        if change_saved_list(unsafe { PlanEdit::from_raw(plan()) }, index, source, change) {
            unsafe { changed(true) };
            if !action.open() {
                return None;
            }
        }
    }
    None
}

/// # Safety
/// The editor owns its preferences and the indicated list controls.
unsafe fn change_source(h: *mut c_void, e: &mut ListEditor, src: json::Owned) {
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    e.set_source(list_source_with_defaults(src, prefs));
    unsafe {
        SetDlgItemTextW(h, 22, wide_ptr!(""));
    }
}

struct ScopePicker {
    rows: Vec<ListChoice>,
    sources: Vec<Option<json::Owned>>,
}

impl ScopePicker {
    fn add(&mut self, label: &CStr, hint: &CStr, source: Option<json::Owned>) {
        let Ok(index) = i32::try_from(self.sources.len()) else {
            return;
        };
        self.rows.push(ListChoice::new(label, hint, index, true));
        self.sources.push(source);
    }

    fn prepare(
        library: PlanRef,
        drawing: PlanRef,
        items: Option<json::Owned>,
        selected_room: Option<json::Owned>,
    ) -> Self {
        let mut result = Self {
            rows: Vec::new(),
            sources: Vec::new(),
        };
        result.add(c"All floors", c"", Some(all_floors()));
        result.add(c"Current selection", c"", items);
        result.add(c"Selected room", c"", selected_room);
        for level in drawing.field(c"levels").children() {
            result.add(level.text(c"name"), c"Floor", Some(floor_list(level)));
        }
        let metric = plan_units(drawing) >= MM;
        let summary = room_areas(library, drawing);
        for (i, floor) in summary.view().field(c"floors").children().enumerate() {
            for (j, room) in floor.field(c"rooms").children().enumerate() {
                let area =
                    std::ffi::CString::new(area_text(room.num(c"interior"), metric).as_bytes())
                        .unwrap_or_default();
                let hint = bounded_label(&[c"Room   ", floor.text(c"name"), c"   ", &area], 511);
                let label = room.text(c"name");
                let source = if room.id().is_empty() {
                    let key = std::ffi::CString::new(format!("auto-estimate-{i}-{j}"))
                        .unwrap_or_default();
                    room_list(label, &key, Some((floor.id(), room.point(c"at"))))
                } else {
                    room_list(label, room.id(), None)
                };
                result.add(label, &hint, Some(source));
            }
        }
        result
    }
}

/// # Safety
/// The owner is a live window on the editor thread. Read the plan only
/// before and after the modal loop, never through a retained child pointer.
unsafe fn choose_scope(h: *mut c_void) -> Option<json::Owned> {
    let mark = DrawingMark::capture()?;
    let view = ViewMark::capture();
    let (ScopePicker { rows, mut sources }, stamp) = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let (items, room) = unsafe { (current_list(COST_SELECTED), current_list(COST_ROOM)) };
        (
            ScopePicker::prepare(library, drawing, items, room),
            RoomTarget::stamp(drawing),
        )
    };
    let prompt = ChoicePrompt::new(
        wide_str!("Calculate Materials"),
        rows,
        0,
        wide_str!("Calculate"),
    );
    let index = usize::try_from(unsafe { prompt.show(h) }).ok()?;
    if !mark.current()
        || !view.current()
        || RoomTarget::stamp(unsafe { PlanRef::from_raw(plan()) }) != stamp
    {
        return None;
    }
    let source = sources.get_mut(index)?.take();
    if index == 1 || index == 2 {
        let Some(source) = source else {
            let message = if index == 2 {
                wide_ptr!("Select a room in the plan first.")
            } else {
                wide_ptr!("Select items in the plan first.")
            };
            unsafe { native_prompt(h, message, wide_ptr!("Materials"), 64) };
            return None;
        };
        let live = unsafe { current_list(if index == 2 { COST_ROOM } else { COST_SELECTED }) }?;
        return live.view().same_value(source.view()).then_some(source);
    }
    source
}

/// A command uses the original selection, even if a nested message moves
/// the focus while the user reads the confirmation.
struct PriceSelection {
    prompt: PricePrompt,
    indices: Vec<i32>,
    selected: bool,
}

impl PriceSelection {
    /// # Safety
    /// The registered tab owns a Unicode list view at control 10.
    unsafe fn read(window: DialogWindow<'_>, editor: &ListEditor) -> Option<Self> {
        let prompt = unsafe { PricePrompt::capture(window.handle) }?;
        let list = unsafe { ReportList::attach(window, 10) }?;
        let n = editor.shown.view().field(c"rows").count();
        let mut indices: Vec<_> = list.selections().take(n as usize + 1).collect();
        if indices.iter().any(|i| !(0..n).contains(i))
            || !list.live()
            || !unsafe { prompt.current() }
        {
            return None;
        }
        let selected = !indices.is_empty();
        if !selected {
            indices.extend(0..n);
        }
        Some(Self {
            prompt,
            indices,
            selected,
        })
    }
    fn rows(&self, e: &ListEditor) -> Option<json::Owned> {
        let mut result = json::Owned::empty_array();
        for &i in &self.indices {
            if !result.edit().append_owned(e.row_view(i).duplicate()?) {
                return None;
            }
        }
        Some(result)
    }
    fn overrides(
        &self,
        e: &ListEditor,
        costs: PlanRef<'_>,
    ) -> (Vec<std::ffi::CString>, Vec<std::ffi::CString>) {
        let mut exact = Vec::new();
        let mut prefixes = Vec::new();
        let rows = e.shown.view().field(c"rows");
        for &i in &self.indices {
            let row = rows.at(i);
            if row.has(c"manualIndex") {
                continue;
            }
            let key = row.text(c"code");
            let fallback = row.text(c"overrideKey");
            if costs.has(key) {
                exact.push(key.to_owned());
            }
            if !fallback.is_empty() && key != fallback && costs.has(fallback) {
                prefixes.push(fallback.to_owned());
            }
        }
        (exact, prefixes)
    }
}

/// # Safety
/// The editor owns this tab, its drawing and the current price profile.
unsafe fn update_prices(window: DialogWindow<'_>, e: &mut ListEditor, out: bool) {
    if !out && e.src.view().is(c"kind", c"report") {
        return;
    }
    let Some(selection) = (unsafe { PriceSelection::read(window, e) }) else {
        return;
    };
    let Some(rows) = selection.rows(e) else {
        return;
    };
    let h = window.handle;
    let what = if selection.selected {
        "selected prices"
    } else {
        "all visible prices"
    };
    let where_to = if out {
        "in the master list"
    } else {
        "from the master list"
    };
    let effect = if out {
        "The shared prices apply to other plans."
    } else {
        "Matching prices in this plan will be replaced."
    };
    let mut message = [0u16; 384];
    if !append_wide(&mut message, &format!("Update {what} {where_to}? {effect}")) {
        return;
    }
    if unsafe {
        native_prompt(
            h,
            message.as_mut_ptr(),
            wide_ptr!("Materials List"),
            4 | 256,
        )
    } != 6
        || !unsafe { selection.prompt.current() }
    {
        return;
    }
    let mut master = unsafe { draft_prices() };
    let applied = if out {
        let costs = unsafe { PlanRef::from_raw(plan()) }.field(c"costs");
        push_prices(costs, master.edit(), rows.view())
    } else {
        pull_prices(
            unsafe { PlanEdit::from_raw(plan()) },
            master.view(),
            rows.view(),
        )
    };
    if out && applied > 0 {
        unsafe {
            save_prices(h, master);
        }
    } else if applied > 0 {
        unsafe { commit_list(e) }
    } else {
        let note = if applied < 0 {
            wide_ptr!("The master list has a limit of 4,096 prices.")
        } else {
            wide_ptr!("No matching prices were found.")
        };
        unsafe {
            native_prompt(h, note, wide_ptr!("Materials List"), 64);
        }
    }
}

/// # Safety
/// As for update_prices. No borrowed price key survives either prompt.
unsafe fn reset_prices(window: DialogWindow<'_>, e: &mut ListEditor) {
    if e.master || e.src.view().is(c"kind", c"report") {
        return;
    }
    let Some(selection) = (unsafe { PriceSelection::read(window, e) }) else {
        return;
    };
    let (mut keys, prefixes) =
        selection.overrides(e, unsafe { PlanRef::from_raw(plan()) }.field(c"costs"));
    if keys.is_empty() && prefixes.is_empty() {
        window.child_text(30, wide_str!("No project prices to reset."));
        return;
    }
    let question = if selection.selected {
        wide_ptr!("Clear this plan's overrides for the selected calculated items?")
    } else {
        wide_ptr!("Clear this plan's overrides for all visible calculated items?")
    };
    if unsafe { native_prompt(window.handle, question, wide_ptr!("Materials"), 4 | 256) } != 6
        || !unsafe { selection.prompt.current() }
    {
        return;
    }
    if !prefixes.is_empty() {
        let answer = unsafe {
            native_prompt(
                window.handle,
                wide_ptr!(
                    "Also remove matching price rules? This can affect other rows in this plan."
                ),
                wide_ptr!("Materials"),
                4 | 256,
            )
        };
        if !unsafe { selection.prompt.current() } {
            return;
        }
        if answer == 6 {
            keys.extend(prefixes)
        }
    }
    if !keys.is_empty() {
        let mut costs = unsafe { PlanEdit::from_raw(plan()) }.into_field(c"costs");
        for key in keys {
            costs.unset(&key)
        }
        unsafe { commit_list(e) }
    }
}

enum PriceRemoval {
    Master(json::Owned),
    Manual(Vec<bool>),
    Report(std::ffi::CString, Vec<bool>),
}

impl PriceRemoval {
    fn read(
        e: &ListEditor,
        indices: &[i32],
        drawing: PlanRef<'_>,
        prefs: PlanRef<'_>,
    ) -> Option<Self> {
        let rows = e.shown.view().field(c"rows");
        if e.master {
            let mut prices = prefs.field(PRICE_BOOK).duplicate()?;
            let original = prices.view().count();
            for &i in indices {
                prices.edit().unset(rows.at(i).text(c"code"));
            }
            return (prices.view().count() != original).then_some(Self::Master(prices));
        }
        let source = e.src.view();
        let report = source.is(c"kind", c"report");
        let collection = if report {
            drawing
                .field(c"materialsLists")
                .find_id(source.id())
                .field(c"rows")
        } else {
            drawing.field(c"materialsListRows")
        };
        if collection.kind() != ARRAY {
            return None;
        }
        let mut keep = vec![true; collection.count() as usize];
        let key = if report {
            c"reportIndex"
        } else {
            c"manualIndex"
        };
        for &i in indices {
            let index = rows.at(i).number(key, -1.);
            if index >= 0. && index.fract() == 0. {
                *keep.get_mut(index as usize)? = false;
            }
        }
        if !keep.contains(&false) {
            return None;
        }
        Some(if report {
            Self::Report(source.id().to_owned(), keep)
        } else {
            Self::Manual(keep)
        })
    }
    fn question(&self) -> *mut u16 {
        match self {
            Self::Master(_) => wide_ptr!("Remove the selected master prices?"),
            Self::Report(..) => wide_ptr!("Remove the selected items from this report?"),
            Self::Manual(_) => {
                wide_ptr!("Remove the selected manual items? Calculated items will be kept.")
            }
        }
    }
}

/// # Safety
/// The tab and model are current on entry. Collect checked row positions
/// before prompting. Reacquire the collection only for the confirmed edit.
unsafe fn remove_rows(window: DialogWindow<'_>, e: &mut ListEditor) {
    let Some(selection) = (unsafe { PriceSelection::read(window, e) }) else {
        return;
    };
    if !selection.selected {
        return;
    }
    let h = window.handle;
    let Some(edit) = PriceRemoval::read(
        e,
        &selection.indices,
        unsafe { PlanRef::from_raw(plan()) },
        unsafe { PlanRef::from_raw(app().prefs.get()) },
    ) else {
        let message = if e.master {
            wide_ptr!("These items have no saved shared price.")
        } else {
            wide_ptr!(
                "Calculated lines follow the plan. Use Reset prices to clear their overrides."
            )
        };
        unsafe {
            native_prompt(h, message, wide_ptr!("Materials"), 64);
        }
        return;
    };
    if unsafe { native_prompt(h, edit.question(), wide_ptr!("Materials"), 4 | 256) } != 6
        || !unsafe { selection.prompt.current() }
    {
        return;
    }
    match edit {
        PriceRemoval::Master(prices) => {
            unsafe {
                save_prices(h, prices);
            }
            return;
        }
        PriceRemoval::Manual(keep) => unsafe { PlanEdit::from_raw(plan()) }
            .field(c"materialsListRows")
            .retain_slots(&keep),
        PriceRemoval::Report(id, keep) => {
            let mut lists = unsafe { PlanEdit::from_raw(plan()) }.into_field(c"materialsLists");
            let Some(index) = lists.view().id_index(&id) else {
                return;
            };
            lists.at(index).field(c"rows").retain_slots(&keep);
        }
    }
    unsafe { commit_list(e) }
}

/// # Safety
/// The registered master list owns the input dialog and confirmation.
unsafe fn import_prices(h: *mut c_void) {
    let Some(before) = (unsafe { PricePrompt::capture(h) }) else {
        return;
    };
    let Some(path) = (unsafe {
        choose_file(
            &[],
            false,
            "csv",
            "Price lists (*.csv, *.txt)\0*.csv;*.txt\0",
        )
    }) else {
        return;
    };
    if !unsafe { before.current() } {
        return;
    }
    let mut skipped = 0;
    let entries = read_bounded_file(path.units(), PRICE_FILE_LIMIT)
        .and_then(|data| parse_prices(&data, &mut skipped))
        .filter(|items| items.view().count() > 0);
    let Some(entries) = entries else {
        unsafe {
            native_prompt(h,wide_ptr!("Could not read any prices. Use a UTF-8 CSV file up to 4 MB with a code and price column."),wide_ptr!("Master List"),48)
        };
        return;
    };
    let mut note = [0u16; 256];
    if !append_wide(&mut note,&format!("Merge {} prices into the master list? Matching fields will be replaced. {skipped} rows skipped.",entries.view().count())) {return}
    if unsafe { native_prompt(h, note.as_mut_ptr(), wide_ptr!("Master List"), 4 | 256) } == 6
        && unsafe { before.current() }
    {
        let mut book = unsafe { draft_prices() };
        book.edit().merge(entries);
        unsafe {
            save_prices(h, book);
        }
    }
}

/// # Safety
/// The current editor owns this tab. Reject a reply to a retired tab or
/// to a prompt for a list that changed while the question was open.
unsafe fn clear_master_prices(h: *mut c_void) {
    let Some(before) = (unsafe { PricePrompt::capture(h) }) else {
        return;
    };
    if unsafe {
        native_prompt(
            h,
            wide_ptr!("Remove all saved master prices? This applies to every plan."),
            wide_ptr!("Master List"),
            4 | 256 | 48,
        )
    } == 6
        && unsafe { before.current() }
    {
        unsafe {
            save_prices(h, json::Owned::empty_object());
        }
    }
}

unsafe fn export_materials(h: *mut c_void, e: &mut ListEditor) {
    if !e.master && (flag(e.shown.as_mut_ptr(), c"limited".as_ptr().cast_mut()) as i32) != 0 {
        native_prompt(
            h,
            wide_ptr!("An incomplete list cannot be exported. Reduce the scope first."),
            wide_ptr!("Materials"),
            48u32,
        );
        return;
    }
    const EXT: [*mut u16; 4] = [
        wide_ptr!("xls"),
        wide_ptr!("csv"),
        wide_ptr!("html"),
        wide_ptr!("txt"),
    ];
    const FILTERS: [*mut u16; 4] = [
        wide_ptr!("Excel XML spreadsheet (*.xls)\0*.xls\0"),
        wide_ptr!("CSV files (*.csv)\0*.csv\0"),
        wide_ptr!("Web page (*.html)\0*.html\0"),
        wide_ptr!("Tab-delimited text (*.txt)\0*.txt\0"),
    ];
    const FORMATS: [*mut i8; 4] = [
        c"xls".as_ptr().cast_mut(),
        c"csv".as_ptr().cast_mut(),
        c"html".as_ptr().cast_mut(),
        c"txt".as_ptr().cast_mut(),
    ];
    let mut format: i32 = 1;
    if !e.master {
        let rows: *mut Json = node(ARRAY);
        list_row(
            rows,
            c"Excel spreadsheet (.xls)".as_ptr().cast_mut(),
            c"Spreadsheet XML with formulas for counts and costs"
                .as_ptr()
                .cast_mut(),
        );
        list_row(
            rows,
            c"CSV (.csv)".as_ptr().cast_mut(),
            c"Comma-separated values".as_ptr().cast_mut(),
        );
        list_row(
            rows,
            c"Web page (.html)".as_ptr().cast_mut(),
            c"Printable table".as_ptr().cast_mut(),
        );
        list_row(
            rows,
            c"Text (.txt)".as_ptr().cast_mut(),
            c"Tab-delimited values".as_ptr().cast_mut(),
        );
        format = ChoicePrompt::read(
            wide_str!("Export Materials List"),
            PlanRef::from_raw(rows),
            0,
            wide_str!("Export"),
        )
        .show(h);
        drop(rows);
        if format < 0 {
            return;
        }
    }
    let path: *mut u16 = select_path(true, EXT[format as usize], FILTERS[format as usize]);
    if path.is_null() {
        return;
    }
    let mut output: FileOutput = FileOutput::default();
    let f: *mut c_void = begin_output(&raw mut output, path);
    let data: *mut Json = (if (e.master as i32) != 0 {
        null_mut::<Json>()
    } else {
        export_costs(e, false)
    });
    let mut ok: bool = !f.is_null()
        && (if (e.master as i32) != 0 {
            (write_price_list(f, get(e.shown.as_mut_ptr(), c"rows".as_ptr().cast_mut())) as i32)
        } else {
            (write_materials(
                f,
                data,
                active_spec(e),
                text(e.src.as_mut_ptr(), c"name".as_ptr().cast_mut()),
                FORMATS[format as usize],
            ) as i32)
        }) != 0;
    drop(data);
    ok = end_output(&raw mut output, ok);
    free(path as *mut c_void);
    if !ok {
        native_prompt(
            h,
            wide_ptr!("Could not write the complete list."),
            wide_ptr!("Materials"),
            48u32,
        );
    }
}

unsafe fn list_status(h: *mut c_void, e: &mut ListEditor) {
    let r: *mut Json = raw_row(h, e, -1i32);
    EnableWindow(
        GetDlgItem(h, 13),
        ((r != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 15),
        ((r != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    let grid: *mut c_void = GetDlgItem(h, 10);
    let mut find: bool = false;
    if !e.master {
        {
            let mut i: i32 = (SendMessageW(
                grid,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            while i >= 0 && !find {
                find = count(get(raw_row(h, e, i), c"refs".as_ptr().cast_mut())) > 0;
                i = (SendMessageW(
                    grid,
                    (4096 + 12) as u32,
                    i as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
            }
        }
    }
    EnableWindow(GetDlgItem(h, 29), find as i32);
    let mut value: [u16; 256] = [0; 256];
    write_wide(&mut value, PlanRef::from_raw(r).text(c"source"));
    if (e.master as i32) != 0 && !get(r, c"_planPrice".as_ptr().cast_mut()).is_null() {
        let mut factor: f64 = 0.0;
        let mut unit: [u16; 32] = [0; 32];
        wide_source(
            &mut unit,
            display_unit(r, units(plan()) >= MM, &raw mut factor),
        );
        swprintf(
            &raw mut value as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("This plan uses $%.2f per %ls"),
            num(r, c"_planPrice".as_ptr().cast_mut()) / factor,
            &raw mut unit as *mut u16,
        );
    }
    SetDlgItemTextW(
        h,
        30,
        if !r.is_null() {
            (&raw mut value as *mut u16)
        } else {
            wide_ptr!("Select rows to act on those items only")
        },
    );
}

unsafe fn style_list(h: *mut c_void, e: &mut ListEditor) {
    let list: *mut c_void = GetDlgItem(h, 10);
    let spec: *mut Json = active_spec(e);
    let font: *mut c_void = SendMessageW(h, 49u32, 0u64, 0i64) as *mut c_void;
    SendMessageW(list, 48u32, font as u64, 0i64);
    e.font = None;
    let mut lf: tagLOGFONTW = tagLOGFONTW::default();
    if (GetObjectW(
        font,
        (size_of::<tagLOGFONTW>() as i32),
        &raw mut lf as *mut c_void,
    ) != 0
        && !is(
            spec,
            c"fontSize".as_ptr().cast_mut(),
            c"normal".as_ptr().cast_mut(),
        )
        && (*text(spec, c"fontSize".as_ptr().cast_mut()) as i32) != 0)
    {
        lf.lfHeight = MulDiv(
            lf.lfHeight,
            if (is(
                spec,
                c"fontSize".as_ptr().cast_mut(),
                c"large".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                125
            } else {
                85
            },
            100,
        );
        e.font = crate::gdi::DrawingObject::from_logfont(lf);
        if let Some(font) = &e.font {
            SendMessageW(list, 48, font.raw() as u64, 0);
        }
    }
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        (((32 | 65536) | 16) | 16384) as i64,
    ) as u32);
}

unsafe fn fill_list(h: *mut c_void, e: &mut ListEditor, recalculate: bool) {
    let list: *mut c_void = GetDlgItem(h, 10);
    e.updating = true;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    SendMessageW(list, (4096 + 160) as u32, 0u64, 0i64);
    let groups: bool = (e.group as i32) != 0 && !e.master;
    SendMessageW(list, (4096 + 157) as u32, groups as u64, 0i64);
    let spec: *mut Json = active_spec(e);
    let metric: bool = units(plan()) >= MM;
    if recalculate {
        e.raw = if e.master {
            master_table(e.show)
        } else {
            json::Owned::take_root(materials_list(plan(), e.src.as_mut_ptr(), e.sum))
                .unwrap_or_else(json::Owned::empty_object)
        };
        e.plan = plan();
        e.revision = app().current_snapshot().map_or(0, |s| s.revision);
        e.prices = json_stamp(
            0u64,
            get(
                app().prefs.get(),
                c"estimatingMasterList".as_ptr().cast_mut(),
            ),
        );
        style_list(h, e);
        let mut next: [i32; 19] = [0; 19];
        let n: i32 = shown_columns(spec, &raw mut next as *mut i32, false);
        if (n != e.n
            || memcmp(
                (&raw mut next as *mut i32) as *mut c_void,
                (&raw mut e.order as *mut i32) as *mut c_void,
                ((n as usize) * size_of::<i32>()),
            ) != 0)
        {
            'cycle1: while (SendMessageW(
                SendMessageW(list, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void,
                (4608 + 0) as u32,
                0u64,
                0i64,
            ) as i32)
                > 0
            {
                if (SendMessageW(list, (4096 + 28) as u32, 0u64, 0i64) as i32) == 0 {
                    break 'cycle1;
                }
            }
            e.n = shown_columns(spec, &raw mut e.order as *mut i32, false);
            {
                let mut i: i32 = 0;
                while i < e.n {
                    {
                        let c: CostColumn = columns[e.order[i as usize] as usize];
                        let mut name: [u16; 120] = [0; 120];
                        wide_source(
                            &mut name,
                            if (e.master as i32) != 0
                                && strcmp(c.id, c"category".as_ptr().cast_mut()) == 0
                            {
                                c"Source".as_ptr().cast_mut()
                            } else {
                                c.label
                            },
                        );
                        let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                            mask: ((4 | 2) | 1) as u32,
                            fmt: if (c.numeric as i32) != 0 { 1 } else { 0 },
                            cx: MulDiv(c.width, GetDpiForWindow(h) as i32, 96),
                            pszText: &raw mut name as *mut u16,
                            ..Default::default()
                        };
                        (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut col as i64)
                            as i32);
                    }
                    i += 1;
                }
            }
        }
    }
    let header: *mut c_void = SendMessageW(list, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void;
    {
        let mut k: i32 = 0;
        while k < e.n {
            {
                let mut item: _HD_ITEMW = _HD_ITEMW {
                    mask: 4u32,
                    ..Default::default()
                };
                if (SendMessageW(header, (4608 + 11) as u32, k as u64, &raw mut item as i64) as i32)
                    != 0
                {
                    item.fmt &= !(1024 | 512);
                    if !e.sort.is_null()
                        && strcmp(columns[e.order[k as usize] as usize].id, e.sort) == 0
                    {
                        item.fmt |= if (e.reverse as i32) != 0 { 512 } else { 1024 };
                    }
                    (SendMessageW(header, (4608 + 12) as u32, k as u64, &raw mut item as i64)
                        as i32);
                }
            }
            k += 1;
        }
    }
    e.shown = json::Owned::take_root(materials_view(
        e.raw.as_mut_ptr(),
        spec,
        e.query.as_mut_ptr(),
        e.sort,
        e.reverse,
    ))
    .unwrap_or_else(json::Owned::empty_object);
    setbool(e.shown.as_mut_ptr(), c"group".as_ptr().cast_mut(), groups);
    let rows: *mut Json = get(e.shown.as_mut_ptr(), c"rows".as_ptr().cast_mut());
    let by_cat: *mut Json = node(ARRAY);
    if groups {
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                {
                    let r: *mut Json = at(rows, i);
                    let cat: *mut i8 = text(r, c"category".as_ptr().cast_mut());
                    let mut g: *mut Json = find_id(by_cat, cat);
                    if g.is_null() {
                        g = push(by_cat, node(OBJECT));
                        setstr(g, c"id".as_ptr().cast_mut(), cat);
                        setnum(g, c"index".as_ptr().cast_mut(), count(by_cat) as f64);
                    }
                    setnum(
                        g,
                        c"cost".as_ptr().cast_mut(),
                        num(g, c"cost".as_ptr().cast_mut())
                            + num(r, c"subtotal".as_ptr().cast_mut()),
                    );
                }
                i += 1;
            }
        }
        // SAFETY: the group list was made above and nothing else holds it.
        PlanEdit::from_raw(by_cat).sort_rows(|a, b| cost_category_order(a.id(), b.id()));
        let reverse: bool = (e.reverse as i32) != 0
            && !e.sort.is_null()
            && strcmp(e.sort, c"category".as_ptr().cast_mut()) == 0;
        {
            let mut i: i32 = 0;
            while i < count(by_cat) {
                {
                    let g: *mut Json = at(
                        by_cat,
                        if (reverse as i32) != 0 {
                            (count(by_cat) - i - 1)
                        } else {
                            i
                        },
                    );
                    setnum(g, c"index".as_ptr().cast_mut(), (i + 1) as f64);
                    let mut label: [u16; 256] = [0; 256];
                    let mut title: [u16; 384] = [0; 384];
                    wide_source(&mut label, id(g));
                    swprintf(
                        &raw mut title as *mut u16,
                        (((size_of::<[u16; 384]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls     $%.2f"),
                        &raw mut label as *mut u16,
                        num(g, c"cost".as_ptr().cast_mut()),
                    );
                    let mut lg: tagLVGROUP = tagLVGROUP {
                        cbSize: (size_of::<tagLVGROUP>() as u32),
                        mask: ((1 | 16) | 4) as u32,
                        pszHeader: &raw mut title as *mut u16,
                        iGroupId: i + 1,
                        stateMask: 8u32,
                        state: 8u32,
                        ..Default::default()
                    };
                    SendMessageW(list, (4096 + 145) as u32, -1i32 as u64, &raw mut lg as i64);
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let mut pos: i32 = -1i32;
                {
                    let mut j: i32 = 0;
                    while j < e.n {
                        {
                            let mut buf: [i8; 96] = [0; 96];
                            let mut value: [u16; 4096] = [0; 4096];
                            label_source(
                                &mut value,
                                cell_string(
                                    r,
                                    columns[e.order[j as usize] as usize],
                                    metric,
                                    &raw mut buf as *mut i8,
                                ),
                            );
                            if j == 0 {
                                let mut li: tagLVITEMW = tagLVITEMW {
                                    mask: 1u32,
                                    iItem: i,
                                    pszText: &raw mut value as *mut u16,
                                    ..Default::default()
                                };
                                if groups {
                                    li.mask |= 256u32;
                                    li.iGroupId = num(
                                        find_id(by_cat, text(r, c"category".as_ptr().cast_mut())),
                                        c"index".as_ptr().cast_mut(),
                                    ) as i32;
                                }
                                pos = SendMessageW(
                                    list,
                                    (4096 + 77) as u32,
                                    0u64,
                                    &raw mut li as i64,
                                ) as i32;
                            } else if pos >= 0 {
                                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                                _macro_lvi.iSubItem = j;
                                _macro_lvi.pszText = &raw mut value as *mut u16;
                                SendMessageW(
                                    list,
                                    (4096 + 116) as u32,
                                    pos as u64,
                                    &raw mut _macro_lvi as i64,
                                );
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(by_cat);
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    let mut title: [u16; 512] = [0; 512];
    let mut summary: [u16; 640] = [0; 640];
    let mut name: [u16; 320] = [0; 320];
    let report: bool = is(
        e.src.as_mut_ptr(),
        c"kind".as_ptr().cast_mut(),
        c"report".as_ptr().cast_mut(),
    );
    write_wide(
        &mut name,
        PlanRef::from_raw(e.src.as_mut_ptr()).text(c"name"),
    );
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls%ls"),
        if (e.master as i32) != 0 {
            wide_ptr!("Master List")
        } else {
            (if (report as i32) != 0 {
                wide_ptr!("Materials Report - ")
            } else {
                wide_ptr!("Materials List - ")
            })
        },
        if (e.master as i32) != 0 {
            wide_ptr!("")
        } else {
            (&raw mut name as *mut u16)
        },
    );
    SetWindowTextW(h, &raw mut title as *mut u16);
    workspace_label(
        h,
        if (e.master as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            text(e.src.as_mut_ptr(), c"name".as_ptr().cast_mut())
        },
    );
    let s: *mut Json = e.shown.as_mut_ptr();
    if e.master {
        swprintf(  &raw mut summary  as *mut u16 , (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%d saved prices. Showing %d entries from the master list, this plan, and built-in prices.\nPrice edits apply to all plans. Explicit prices in a plan take precedence."), count(get( app().prefs.get(), c"estimatingMasterList".as_ptr().cast_mut())), count(rows));
    } else {
        swprintf(  &raw mut summary  as *mut u16 , (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("Materials $%.2f     Markup $%.2f     Labor $%.2f     Equipment $%.2f     Tax $%.2f     Total $%.2f\n%ls%d rows. %.0f hidden. %.0f missing prices. Check quantities before ordering."), num(s, c"material".as_ptr().cast_mut()), num(s, c"markupAmount".as_ptr().cast_mut()), num(s, c"laborAmount".as_ptr().cast_mut()), num(s, c"equipmentAmount".as_ptr().cast_mut()), num(s, c"tax".as_ptr().cast_mut()), num(s, c"total".as_ptr().cast_mut()),  if  (flag(s, c"limited".as_ptr().cast_mut()) as i32) != 0  { wide_ptr!("Plan limit reached. List incomplete.  ") } else { wide_ptr!("") } , count(rows), num(s, c"hidden".as_ptr().cast_mut()), num(s, c"missing".as_ptr().cast_mut()));
    }
    SetDlgItemTextW(h, 12, &raw mut summary as *mut u16);
    EnableWindow(GetDlgItem(h, 11), !e.master as i32);
    if e.master {
        {
            let mut i: i32 = 18;
            while i <= 20 {
                ShowWindow(GetDlgItem(h, i), 0);
                i += 1;
            }
        }
        ShowWindow(GetDlgItem(h, 11), 0);
        ShowWindow(GetDlgItem(h, 33), 8);
    }
    EnableWindow(GetDlgItem(h, 18), !e.master as i32);
    SetDlgItemTextW(
        h,
        21,
        if (e.master as i32) != 0 {
            wide_ptr!("Back to list")
        } else {
            wide_ptr!("Master list...")
        },
    );
    SetDlgItemTextW(
        h,
        24,
        if (e.master as i32) != 0 {
            wide_ptr!("Import prices...")
        } else {
            wide_ptr!("Update from master")
        },
    );
    SetDlgItemTextW(
        h,
        25,
        if (e.master as i32) != 0 {
            wide_ptr!("Reset master...")
        } else {
            wide_ptr!("Update to master")
        },
    );
    SetDlgItemTextW(
        h,
        17,
        if (e.master as i32) != 0 {
            wide_ptr!("Export CSV...")
        } else {
            wide_ptr!("Export...")
        },
    );
    EnableWindow(GetDlgItem(h, 19), !e.master as i32);
    EnableWindow(GetDlgItem(h, 20), (!e.master && !report) as i32);
    EnableWindow(GetDlgItem(h, 34), (!e.master && !report) as i32);
    EnableWindow(
        GetDlgItem(h, 24),
        ((e.master as i32) != 0 || !report) as i32,
    );
    EnableWindow(
        GetDlgItem(h, 26),
        (!e.master && !flag(s, c"limited".as_ptr().cast_mut())) as i32,
    );
    EnableWindow(GetDlgItem(h, 27), (!e.master && !report) as i32);
    EnableWindow(GetDlgItem(h, 28), !e.master as i32);
    CheckDlgButton(h, 27, (if (e.sum as i32) != 0 { 1 } else { 0 }) as u32);
    CheckDlgButton(h, 28, (if (e.group as i32) != 0 { 1 } else { 0 }) as u32);
    e.updating = false;
    list_status(h, e);
}

thread_local! {static EDITING_LIST: std::cell::Cell<*mut c_void>=const { std::cell::Cell::new(null_mut()) };}
fn cost_editable(master: bool, row: PlanRef<'_>, field: &CStr) -> bool {
    if row.is_null() || field == c"total" {
        return false;
    }
    if master {
        return !matches!(
            field.to_bytes(),
            b"category"
                | b"code"
                | b"floor"
                | b"qty"
                | b"extra"
                | b"unit"
                | b"label"
                | b"subcategory"
        );
    }
    field != c"waste"
        && (row.has(c"reportIndex")
            || row.has(c"manualIndex")
            || !matches!(field.to_bytes(), b"qty" | b"floor" | b"unit"))
}

unsafe fn cost_current(e: &mut ListEditor) -> bool {
    return plan() == e.plan
        && e.revision == app().current_snapshot().map_or(0, |s| s.revision)
        && e.prices
            == json_stamp(
                0u64,
                get(
                    app().prefs.get(),
                    c"estimatingMasterList".as_ptr().cast_mut(),
                ),
            );
}

unsafe fn select_cost(list: *mut c_void, row: i32) {
    if (row < 0 || row >= (SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32)) {
        return;
    }
    {
        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
        _macro_lvi.stateMask = (1 | 2) as u32;
        _macro_lvi.state = 0u32;
        SendMessageW(
            list,
            (4096 + 43) as u32,
            -1i32 as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    {
        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
        _macro_lvi.stateMask = (1 | 2) as u32;
        _macro_lvi.state = (1 | 2) as u32;
        SendMessageW(
            list,
            (4096 + 43) as u32,
            row as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    (SendMessageW(list, (4096 + 67) as u32, 0u64, row as i64) as i32);
    (SendMessageW(
        list,
        (4096 + 19) as u32,
        row as u64,
        (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
}

unsafe fn cost_choices(edit: *mut c_void, r: *mut Json, field: *mut i8, initial: *mut i32) -> bool {
    let unit: bool = strcmp(field, c"unit".as_ptr().cast_mut()) == 0;
    let floor: bool = strcmp(field, c"floor".as_ptr().cast_mut()) == 0;
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let value: *mut i8 = text(
        r,
        if (floor as i32) != 0 {
            c"levelId".as_ptr().cast_mut()
        } else {
            field
        },
    );
    (*initial) = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: loop {
            {
                let mut key: *mut i8 = null_mut::<i8>();
                let mut name: *mut i8 = null_mut::<i8>();
                if floor {
                    if i > count(levels) {
                        break 'cycle1;
                    }
                    key = if i != 0 {
                        id(at(levels, i - 1))
                    } else {
                        c"".as_ptr().cast_mut()
                    };
                    name = if i != 0 {
                        text(at(levels, i - 1), c"name".as_ptr().cast_mut())
                    } else {
                        c"All floors".as_ptr().cast_mut()
                    };
                } else if unit {
                    let Some(unit) = COST_UNITS.get(i as usize) else {
                        break 'cycle1;
                    };
                    key = unit.as_ptr().cast_mut();
                } else {
                    key = cost_category(i);
                    if key.is_null() {
                        if (*initial) >= 0 || (*value) == 0 {
                            break 'cycle1;
                        }
                        key = value;
                    }
                }
                let mut label: [u16; 512] = [0; 512];
                wide_source(&mut label, if !name.is_null() { name } else { key });
                if SendMessageW(edit, 323u32, 0u64, (&raw mut label as *mut u16) as i64)
                    != (i as i64)
                {
                    return false;
                }
                if strcmp(key, value) == 0 {
                    (*initial) = i;
                }
            }
            i += 1;
        }
    }
    SendMessageW(edit, 334u32, *initial as u64, 0i64);
    return true;
}

unsafe fn start_cost_edit(h: *mut c_void, e: &mut ListEditor, row: i32, col: i32) -> bool {
    if !EDITING_LIST.get().is_null() || col < 0 || col >= e.n || row < 0 || !cost_current(e) {
        return false;
    }
    let list: *mut c_void = GetDlgItem(h, 10);
    let r: *mut Json = raw_row(h, e, row);
    let c: CostColumn = columns[e.order[col as usize] as usize];
    if !cost_editable(e.master, e.row_view(row), CStr::from_ptr(c.id)) {
        return false;
    }
    let combo: bool = strcmp(c.id, c"category".as_ptr().cast_mut()) == 0
        || strcmp(c.id, c"unit".as_ptr().cast_mut()) == 0
        || (strcmp(c.id, c"floor".as_ptr().cast_mut()) == 0
            && !get(r, c"manualIndex".as_ptr().cast_mut()).is_null());
    select_cost(list, row);
    let edit: *mut c_void = report_editor(list, row, col, combo);
    if edit.is_null() {
        return false;
    }
    if combo {
        if !cost_choices(edit, r, c.id, &raw mut e.original_choice) {
            DestroyWindow(edit);
            return false;
        }
    } else {
        let mut buf: [i8; 96] = [0; 96];
        let mut initial: *mut i8 = cell_string(r, c, units(plan()) >= MM, &raw mut buf as *mut i8);
        if c.numeric {
            let mut factor: f64 = 0.0;
            display_unit(r, units(plan()) >= MM, &raw mut factor);
            snprintf(
                &raw mut buf as *mut i8,
                size_of::<[i8; 96]>(),
                c"%.12g".as_ptr().cast_mut(),
                field_number(r, c.key, factor),
            );
            initial = if !get(r, c.key).is_null()
                && !(strcmp(c.key, c"unitCost".as_ptr().cast_mut()) == 0
                    && (flag(r, c"missing".as_ptr().cast_mut()) as i32) != 0)
            {
                (&raw mut buf as *mut i8)
            } else {
                c"".as_ptr().cast_mut()
            };
        }
        if (strlen(initial) >= (MAX_PRICE_FIELD as usize)
            || MultiByteToWideChar(
                65001u32,
                8u32,
                initial,
                -1i32,
                &raw mut e.original as *mut u16,
                ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
            ) == 0)
        {
            DestroyWindow(edit);
            return false;
        }
        SendMessageW(edit, 197u32, (MAX_PRICE_FIELD - 1) as u64, 0i64);
        SetWindowTextW(edit, &raw mut e.original as *mut u16);
        SendMessageW(edit, 177u32, 0u64, -1i32 as i64);
    }
    e.combo = combo;
    e.row = row;
    e.column = col;
    EDITING_LIST.set(h);
    e.edit = edit;
    SetWindowPos(
        edit,
        null_mut::<c_void>(),
        0,
        0,
        0,
        0,
        (((2 | 1) | 64) | 16) as u32,
    );
    SetFocus(edit);
    return true;
}

unsafe fn parse_cost_number(s: *mut i8, amount: *mut f64) -> bool {
    let mut tail: *mut i8 = s;
    {
        let mut p: *mut i8 = s;
        while (*p) != 0 {
            if strchr(c"$,% \t\r\n".as_ptr().cast_mut(), *p as i32).is_null() {
                (*{
                    let place = &raw mut tail;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = *p;
            }
            p = p.add(1);
        }
    }
    (*tail) = 0 as i8;
    if (*s) == 0 || strspn(s, c"0123456789+-eE.".as_ptr().cast_mut()) != strlen(s) {
        return false;
    }
    (*amount) = strtod(s, &raw mut tail);
    return (tail != s && (*tail) == 0 && fpclassify(2, 1, -1i32, -2i32, 0, *amount as f64) <= 0);
}

unsafe fn apply_cost_edit(
    h: *mut c_void,
    e: &mut ListEditor,
    r: *mut Json,
    c: CostColumn,
    mut value: *mut i8,
    mut amount: f64,
) -> bool {
    let manual: bool =
        (get(r, c"manualIndex".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let report: bool =
        (get(r, c"reportIndex".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let code: *mut i8 = text(r, c"code".as_ptr().cast_mut());
    let mut key: *mut i8 = c.key;
    let mut book = None;
    let mut dest: *mut Json = null_mut::<Json>();
    if e.master {
        if !price_code(PlanRef::from_raw(r).text(c"code")) {
            return false;
        }
        let prices = book.insert(draft_prices()).as_mut_ptr();
        dest = get(prices, code);
        if dest.is_null() {
            dest = ensure(prices, code, OBJECT);
            setstr(
                dest,
                c"description".as_ptr().cast_mut(),
                text(r, c"description".as_ptr().cast_mut()),
            );
            setstr(
                dest,
                c"unit".as_ptr().cast_mut(),
                text(r, c"unit".as_ptr().cast_mut()),
            );
        }
    } else if manual {
        dest = at(
            get(plan(), c"materialsListRows".as_ptr().cast_mut()),
            num(r, c"manualIndex".as_ptr().cast_mut()) as i32,
        );
        if strcmp(c.id, c"floor".as_ptr().cast_mut()) == 0 {
            key = c"levelId".as_ptr().cast_mut();
        }
    } else if report {
        dest = at(
            get(saved_list(e), c"rows".as_ptr().cast_mut()),
            num(r, c"reportIndex".as_ptr().cast_mut()) as i32,
        );
        if strcmp(c.id, c"item".as_ptr().cast_mut()) == 0 {
            key = c"item".as_ptr().cast_mut();
        }
    } else {
        if !price_code(PlanRef::from_raw(r).text(c"code")) {
            return false;
        }
        dest = ensure(
            ensure(plan(), c"costs".as_ptr().cast_mut(), OBJECT),
            code,
            OBJECT,
        );
        if strcmp(c.id, c"code".as_ptr().cast_mut()) == 0 {
            key = c"sku".as_ptr().cast_mut();
            if strcmp(value, code) == 0 {
                value = c"".as_ptr().cast_mut();
            }
        } else if strcmp(c.id, c"item".as_ptr().cast_mut()) == 0 {
            key = c"descriptionEdit".as_ptr().cast_mut();
        } else if strcmp(c.id, c"extra".as_ptr().cast_mut()) == 0
            && (*value as i32) != 0
            && !e.sum
            && num(r, c"qty".as_ptr().cast_mut()) > 0.0f64
        {
            let mut total: f64 = 0.0f64;
            let rows: *mut Json = get(e.raw.as_mut_ptr(), c"rows".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(rows) {
                    {
                        let part: *mut Json = at(rows, i);
                        if get(part, c"manualIndex".as_ptr().cast_mut()).is_null()
                            && (is(part, c"code".as_ptr().cast_mut(), code) as i32) != 0
                        {
                            total += num(part, c"qty".as_ptr().cast_mut());
                        }
                    }
                    i += 1;
                }
            }
            if total > num(r, c"qty".as_ptr().cast_mut()) {
                amount *= total / num(r, c"qty".as_ptr().cast_mut());
            }
        }
    }
    if (dest.is_null()
        || (*dest).kind != OBJECT
        || !(fpclassify(2, 1, -1i32, -2i32, 0, amount as f64) <= 0))
    {
        return false;
    }
    if (c.numeric as i32) != 0
        && ((*value as i32) != 0
            || (report as i32) != 0
            || ((manual as i32) != 0 && strcmp(key, c"qty".as_ptr().cast_mut()) == 0))
    {
        setnum(dest, key, amount);
    } else if (*value as i32) != 0
        || (((manual as i32) != 0 || (report as i32) != 0)
            && strcmp(c.id, c"item".as_ptr().cast_mut()) == 0)
        || ((report as i32) != 0
            && (strcmp(key, c"code".as_ptr().cast_mut()) == 0
                || strcmp(key, c"floor".as_ptr().cast_mut()) == 0))
    {
        setstr(dest, key, value);
    } else {
        unset(dest, key);
    }
    if e.master {
        let mut used: bool = false;
        {
            let mut k: i32 = 0;
            while k < count(dest) {
                {
                    let item: *mut Json = at(dest, k);
                    if !(*item).key.is_null()
                        && !(strcmp((*item).key, c"unit".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*item).key, c"description".as_ptr().cast_mut()) == 0)
                    {
                        used = true;
                    }
                }
                k += 1;
            }
        }
        let Some(mut prices) = book else { return false };
        if !used && (*value) == 0 {
            prices.edit().unset(CStr::from_ptr(code))
        }
        return save_prices(h, prices);
    }
    if !manual && !report && count(dest) == 0 {
        unset(get(plan(), c"costs".as_ptr().cast_mut()), code);
    }
    snprintf(
        app().action.as_ptr().cast::<i8>(),
        size_of::<[i8; 128]>(),
        c"Edit materials list %s".as_ptr().cast_mut(),
        c.label,
    );
    commit_list(e);
    return true;
}

unsafe fn same_cost_row(r: *mut Json, prev: *mut Json) -> bool {
    if !get(prev, c"manualIndex".as_ptr().cast_mut()).is_null()
        || !get(prev, c"reportIndex".as_ptr().cast_mut()).is_null()
    {
        return (if (*id(prev) as i32) != 0 {
            (is(r, c"id".as_ptr().cast_mut(), id(prev)) as i32)
        } else {
            ((number(r, c"manualIndex".as_ptr().cast_mut(), -1i32 as f64)
                == number(prev, c"manualIndex".as_ptr().cast_mut(), -1i32 as f64)
                && number(r, c"reportIndex".as_ptr().cast_mut(), -1i32 as f64)
                    == number(prev, c"reportIndex".as_ptr().cast_mut(), -1i32 as f64))
                as i32)
        }) != 0;
    }
    return get(r, c"manualIndex".as_ptr().cast_mut()).is_null()
        && get(r, c"reportIndex".as_ptr().cast_mut()).is_null()
        && (is(
            r,
            c"code".as_ptr().cast_mut(),
            text(prev, c"code".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && strcmp(
            text(r, c"levelId".as_ptr().cast_mut()),
            text(prev, c"levelId".as_ptr().cast_mut()),
        ) == 0
        && json_stamp(0u64, get(r, c"refs".as_ptr().cast_mut()))
            == json_stamp(0u64, get(prev, c"refs".as_ptr().cast_mut()));
}

unsafe fn end_cost_edit(h: *mut c_void, e: &mut ListEditor, move_: i32, back: bool, apply: bool) {
    if e.edit.is_null() {
        return;
    }
    let edit: *mut c_void = e.edit;
    let list: *mut c_void = GetDlgItem(h, 10);
    let mut row: i32 = e.row;
    let mut col: i32 = e.column;
    let r: *mut Json = raw_row(h, e, row);
    let c: CostColumn = columns[e.order[col as usize] as usize];
    let mut valid: bool = true;
    let mut edited: bool = false;
    let current: bool = cost_current(e);
    let mut data: [i8; 4096] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut value: *mut i8 = &raw mut data as *mut i8;
    let mut amount: f64 = 0.0f64;
    if (apply as i32) != 0 && (current as i32) != 0 && !r.is_null() && IsWindow(edit) != 0 {
        if e.combo {
            let pos: i32 = SendMessageW(edit, 327u32, 0u64, 0i64) as i32;
            edited = pos >= 0 && pos != e.original_choice;
            if edited {
                if strcmp(c.id, c"unit".as_ptr().cast_mut()) == 0 {
                    value = COST_UNITS
                        .get(pos as usize)
                        .map_or(null_mut(), |unit| unit.as_ptr().cast_mut());
                } else if strcmp(c.id, c"floor".as_ptr().cast_mut()) == 0 {
                    value = if pos != 0 {
                        id(at(get(plan(), c"levels".as_ptr().cast_mut()), pos - 1))
                    } else {
                        c"".as_ptr().cast_mut()
                    };
                } else {
                    value = cost_category(pos);
                }
                valid = (value != (null_mut::<c_void>() as *mut i8));
            }
        } else {
            let mut input: [u16; 4096] = [0; 4096];
            GetWindowTextW(
                edit,
                &raw mut input as *mut u16,
                ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
            );
            edited = wcscmp(&raw mut e.original as *mut u16, &raw mut input as *mut u16) != 0;
            if edited {
                valid = (WideCharToMultiByte(
                    65001u32,
                    128u32,
                    &raw mut input as *mut u16,
                    -1i32,
                    &raw mut data as *mut i8,
                    (size_of::<[i8; 4096]>() as i32),
                    null_mut::<i8>(),
                    null_mut::<i32>(),
                ) != 0);
                let trimmed: *mut i8 = (&raw mut data as *mut i8).offset(strspn(
                    &raw mut data as *mut i8,
                    c" \t\r\n".as_ptr().cast_mut(),
                )
                    as isize);
                let mut n: usize = strlen(trimmed);
                while n != 0 && isspace((*trimmed.offset((n - 1usize) as isize) as u8) as i32) != 0
                {
                    (*trimmed.offset({
                        n -= 1;
                        n
                    } as isize)) = 0 as i8;
                }
                value = trimmed;
                if (c.numeric as i32) != 0 && (*value as i32) != 0 {
                    let mut factor: f64 = 0.0;
                    display_unit(r, units(plan()) >= MM, &raw mut factor);
                    valid = (valid as i32) != 0
                        && (parse_cost_number(trimmed, &raw mut amount) as i32) != 0
                        && (strcmp(c.id, c"markup".as_ptr().cast_mut()) == 0 || amount >= 0.0f64);
                    if strcmp(c.id, c"qty".as_ptr().cast_mut()) == 0
                        || strcmp(c.id, c"extra".as_ptr().cast_mut()) == 0
                    {
                        amount /= factor;
                    } else if money_field(c.key) {
                        amount *= factor;
                    }
                    valid = ((valid as i32) != 0
                        && fpclassify(2, 1, -1i32, -2i32, 0, amount as f64) <= 0);
                }
            }
        }
    }
    if !valid && move_ != 0 {
        SendMessageW(edit, 177u32, 0u64, -1i32 as i64);
        SetDlgItemTextW(
            h,
            30,
            wide_ptr!("Enter a valid value or press Esc to cancel."),
        );
        return;
    }
    e.edit = null_mut::<c_void>();
    EDITING_LIST.set(null_mut());
    DestroyWindow(edit);
    if (edited as i32) != 0 && (valid as i32) != 0 {
        let before: *mut Json = copy(r);
        if apply_cost_edit(h, e, r, c, value, amount) {
            fill_list(h, e, true);
            let mut new_row: i32 = -1i32;
            let rows: *mut Json = get(e.shown.as_mut_ptr(), c"rows".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(rows) {
                    {
                        if same_cost_row(raw_row(h, e, i), before) {
                            if new_row < 0 || abs(i - row) < abs(new_row - row) {
                                new_row = i;
                            }
                        }
                    }
                    i += 1;
                }
            }
            row = new_row;
            select_cost(list, row);
        }
        drop(before);
    } else if !valid {
        SetDlgItemTextW(h, 30, wide_ptr!("Invalid value. The original was kept."));
    }
    if move_ != 0 && (current as i32) != 0 && row >= 0 {
        let step: i32 = if (back as i32) != 0 { (-1i32) } else { 1 };
        let n: i32 = SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32;
        'cycle3: loop {
            if move_ == 13 {
                row += step;
            } else {
                col += step;
                if col < 0 || col >= e.n {
                    col = if (back as i32) != 0 { (e.n - 1) } else { 0 };
                    row += step;
                }
            }
            if row < 0 || row >= n {
                break 'cycle3;
            }
            if cost_editable(
                e.master,
                e.row_view(row),
                CStr::from_ptr(columns[e.order[col as usize] as usize].id),
            ) {
                if start_cost_edit(h, e, row, col) {
                    return;
                }
                break 'cycle3;
            }
        }
    }
    if move_ != 0 || !apply {
        SetFocus(list);
    }
}

/// # Safety
/// The active editor owns its list control, drawing and prices.
#[no_mangle]
pub unsafe extern "C" fn finish_cost_edit() {
    let h = EDITING_LIST.get();
    let Some(host) = workspace_state::<ListHost>(h) else {
        return;
    };
    if EDITING_LIST.get() == h {
        host.update(|e| unsafe { end_cost_edit(h, e, 0, false, true) });
    }
}

/// # Safety
/// Windows lends one message during the editor thread's input loop.
#[no_mangle]
pub unsafe extern "C" fn materials_input(msg: *mut tagMSG) -> bool {
    let h = EDITING_LIST.get();
    let Some(host) = workspace_state::<ListHost>(h) else {
        return false;
    };
    let Some(mut message) = (unsafe { msg.as_ref() }).copied() else {
        return false;
    };
    let Some((edit, combo)) = host.update(|e| (e.edit, e.combo)) else {
        return false;
    };
    if edit.is_null() {
        return false;
    }
    if message.hwnd == edit {
        if message.message == 256 {
            let k = message.wParam as i32;
            if matches!(k, 27 | 13 | 9) {
                let shift = unsafe { GetKeyState(16) } < 0;
                host.update(|e| unsafe {
                    end_cost_edit(h, e, if k == 27 { 0 } else { k }, shift, k != 27)
                });
                return true;
            }
            if unsafe { GetKeyState(17) < 0 && !alt_graph() } {
                match k {
                    65 if !combo => {
                        unsafe {
                            SendMessageW(edit, 177, 0, -1);
                        }
                        return true;
                    }
                    70 => {
                        unsafe { finish_cost_edit() };
                        if !host.closed.get() {
                            unsafe {
                                SetFocus(GetDlgItem(h, 22));
                                SendDlgItemMessageW(h, 22, 177, 0, -1);
                            }
                        }
                        return true;
                    }
                    83 | 87 => {
                        unsafe { finish_cost_edit() };
                        if !host.closed.get() {
                            let cmd = unsafe {
                                shortcut_for_view(ESTIMATE, k, true, GetKeyState(16) < 0, false)
                            };
                            if cmd != 0 {
                                unsafe {
                                    SendMessageW(app().main.get(), 273, cmd as u64, 0);
                                }
                            }
                        }
                        return true;
                    }
                    _ => {}
                }
            }
        }
        if matches!(message.message, 256..=258) {
            // No form borrow survives dispatch to the in-place edit.
            unsafe {
                TranslateMessage(&mut message);
                DispatchMessageW(&mut message);
            }
            return true;
        }
    } else if matches!(message.message, 513 | 516 | 519 | 161 | 522 | 526) {
        let mut info = tagCOMBOBOXINFO {
            cbSize: size_of::<tagCOMBOBOXINFO>() as u32,
            ..Default::default()
        };
        if combo
            && unsafe { GetComboBoxInfo(edit, &mut info) } != 0
            && info.hwndList == message.hwnd
        {
            return false;
        }
        unsafe { finish_cost_edit() };
    }
    false
}

unsafe fn draw_grid(h: *mut c_void, e: &mut ListEditor, draw: *mut tagNMLVCUSTOMDRAW) -> i64 {
    let mut result: i64 = 0i64;
    if (*draw).nmcd.dwDrawStage == 1u32 {
        result = 32i64;
    } else if (*draw).nmcd.dwDrawStage == ((65536 | 1) as u32) {
        result = 16i64;
    } else if (*draw).nmcd.dwDrawStage == ((65536 | 2) as u32) {
        let grid: *mut Json = get(active_spec(e), c"grid".as_ptr().cast_mut());
        let dc: *mut c_void = (*draw).nmcd.hdc;
        let pen: *mut c_void = CreatePen(
            if (option(grid, c"solid".as_ptr().cast_mut(), true) as i32) != 0 {
                0
            } else {
                2
            },
            1,
            GetSysColor(22),
        );
        let old: *mut c_void = SelectObject(dc, pen);
        let r: tagRECT = (*draw).nmcd.rc;
        if option(grid, c"horizontal".as_ptr().cast_mut(), true) {
            MoveToEx(dc, r.left, r.bottom - 1, null_mut::<tagPOINT>());
            LineTo(dc, r.right, r.bottom - 1);
        }
        if flag(grid, c"vertical".as_ptr().cast_mut()) {
            let header: *mut c_void =
                SendMessageW((*draw).nmcd.hdr.hwndFrom, (4096 + 31) as u32, 0u64, 0i64)
                    as *mut c_void;
            {
                let mut i: i32 = 0;
                'cycle1: while i < e.n {
                    {
                        let mut cell: tagRECT = tagRECT::default();
                        if (SendMessageW(header, (4608 + 7) as u32, i as u64, &raw mut cell as i64)
                            as i32)
                            == 0
                        {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        MapWindowPoints(
                            header,
                            (*draw).nmcd.hdr.hwndFrom,
                            &raw mut cell as *mut tagPOINT,
                            2u32,
                        );
                        MoveToEx(dc, cell.right - 1, r.top, null_mut::<tagPOINT>());
                        LineTo(dc, cell.right - 1, r.bottom);
                    }
                    i += 1;
                }
            }
        }
        SelectObject(dc, old);
        DeleteObject(pen);
    }
    SetWindowLongPtrW(h, 0, result);
    return 1i64;
}

unsafe fn reorder_columns(h: *mut c_void, e: &mut ListEditor) {
    let mut order: [i32; 19] = [0; 19];
    let list: *mut c_void = GetDlgItem(h, 10);
    if (SendMessageW(
        list,
        (4096 + 59) as u32,
        e.n as u64,
        (&raw mut order as *mut i32) as i64,
    ) as i32)
        == 0
    {
        return;
    }
    let mut spec: *mut Json = active_spec(e);
    let cols: *mut Json = node(ARRAY);
    if spec.is_null() {
        spec = put(
            e.src.as_mut_ptr(),
            c"spec".as_ptr().cast_mut(),
            node(OBJECT),
        );
    }
    {
        let mut i: i32 = 0;
        while i < e.n {
            {
                let c: *mut Json = push(cols, node(OBJECT));
                setstr(
                    c,
                    c"id".as_ptr().cast_mut(),
                    columns[e.order[order[i as usize] as usize] as usize].id,
                );
                setbool(c, c"visible".as_ptr().cast_mut(), true);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)) {
            if (find_id(cols, columns[i as usize].id).is_null()
                && (if (e.master as i32) != 0 {
                    ((find_id(
                        get(spec, c"columns".as_ptr().cast_mut()),
                        columns[i as usize].id,
                    ) != (null_mut::<c_void>() as *mut Json)) as i32)
                } else {
                    (!(strcmp(columns[i as usize].id, c"waste".as_ptr().cast_mut()) == 0) as i32)
                }) != 0)
            {
                let c: *mut Json = push(cols, node(OBJECT));
                setstr(c, c"id".as_ptr().cast_mut(), columns[i as usize].id);
                setbool(c, c"visible".as_ptr().cast_mut(), false);
            }
            i += 1;
        }
    }
    put(spec, c"columns".as_ptr().cast_mut(), cols);
    if !e.master && !saved_list(e).is_null() {
        put(saved_list(e), c"spec".as_ptr().cast_mut(), copy(spec));
        commit_list(e);
    } else if !e.master {
        put(
            app().prefs.get(),
            c"estimatingListSpec".as_ptr().cast_mut(),
            copy(spec),
        );
        preferences_save();
    }
}

unsafe fn list_controls(h: *mut c_void, e: &mut ListEditor) {
    static anchors: [DialogAnchor; 18] = [
        DialogAnchor {
            id: 10,
            flags: GROW_X | GROW_Y,
        },
        DialogAnchor {
            id: 12,
            flags: GROW_X | MOVE_Y,
        },
        DialogAnchor {
            id: 30,
            flags: GROW_X | MOVE_Y,
        },
        DialogAnchor {
            id: 22,
            flags: GROW_X,
        },
        DialogAnchor {
            id: 23,
            flags: MOVE_X,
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
            id: 15,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 16,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 17,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 24,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 25,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 26,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 27,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 28,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 29,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 34,
            flags: MOVE_Y,
        },
        DialogAnchor {
            id: 1,
            flags: MOVE_X | MOVE_Y,
        },
    ];
    e.frame = dialog_layout(h, &anchors);
}

fn list_action(cmd: i32) -> i32 {
    'cases1: {
        match cmd {
            COST_REPORT => {
                return 20;
            }
            COST_MANAGE => {
                return 18;
            }
            COST_PUSH => {
                return 25;
            }
            COST_PULL => {
                return 24;
            }
            SPEC => {
                return 13;
            }
            DELETE_ITEM => {
                return 15;
            }
            ESTIMATE_FILE => {
                return 17;
            }
            PRINT_PLAN => {
                return 26;
            }
            _ => {
                return 0;
            }
        }
    }
}

/// # Safety
/// The binding pins the tab for this message. Nested messages use
/// ListHost::message, which cannot obtain a second mutable borrow.
unsafe fn list_dialog(
    e: &mut ListEditor,
    window: DialogWindow<'_>,
    msg: u32,
    wp: u64,
    lp: i64,
) -> i64 {
    let h = window.handle;
    if msg == 272 {
        SendDlgItemMessageW(h, 22, 197u32, 255u64, 0i64);
        if e.master {
            SendDlgItemMessageW(
                h,
                33,
                323u32,
                0u64,
                wide_ptr!("Items in this plan and the master list") as i64,
            );
            SendDlgItemMessageW(
                h,
                33,
                323u32,
                0u64,
                wide_ptr!("Master list entries only") as i64,
            );
            SendDlgItemMessageW(
                h,
                33,
                323u32,
                0u64,
                wide_ptr!("Everything including built-in prices") as i64,
            );
            SendDlgItemMessageW(h, 33, 334u32, e.show as u64, 0i64);
        }
        fill_list(h, e, true);
        list_controls(h, e);
        let command: i32 = list_action(e.initial);
        if command != 0 {
            PostMessageW(h, 273u32, command as u64, 0i64);
        }
        return 1i64;
    }
    if e.updating {
        return 0i64;
    }
    if msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 32 {
        if !e.edit.is_null()
            && e.edit == (lp as *mut c_void)
            && (((((wp >> 16) & 65535u64) as u16) as i32) == 512
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 4
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 9)
        {
            PostMessageW(h, (32768 + 54) as u32, 0u64, lp);
        }
        return 1i64;
    }
    if msg == ((32768 + 54) as u32) {
        if !e.edit.is_null() && e.edit == (lp as *mut c_void) {
            end_cost_edit(h, e, 0, false, true);
        }
        return 1i64;
    }
    if msg == 5u32 && wp != 1u64 && !e.edit.is_null() {
        end_cost_edit(h, e, 0, false, true);
    }
    if resize_dialog(h, e.frame, msg, wp, lp) {
        return 1i64;
    }
    if msg == ((32768 + 50) as u32) {
        if cost_current(e) {
            return 1i64;
        }
        if !e.edit.is_null() {
            end_cost_edit(h, e, 0, false, false);
        }
        if (*id(e.src.as_mut_ptr())) != 0 {
            let saved: *mut Json = saved_list(e);
            let newsrc: *mut Json = if !saved.is_null() {
                copy(saved)
            } else {
                all_floors().into_raw()
            };
            e.replace_source(json::Owned::take_root(newsrc).unwrap_or_else(all_floors));
        }
        fill_list(h, e, true);
        return 1i64;
    }
    if msg == ((32768 + 51) as u32) {
        if wp == (SELECT_TOOL as u64)
            || wp == (CUT as u64)
            || wp == (COPY_ITEM as u64)
            || wp == (PASTE as u64)
            || wp == (PASTE_HOLD as u64)
            || wp == (DUPLICATE_ITEM as u64)
            || wp == (ZOOM_IN as u64)
            || wp == (ZOOM_OUT as u64)
            || wp == (FIT as u64)
            || wp == (ROTATE_ITEM as u64)
        {
            SetWindowLongPtrW(h, 0, 1i64);
            return 1i64;
        }
        if (e.master as i32) != 0
            && (wp == (COST_PULL as u64) || wp == (COST_PUSH as u64) || wp == (COST_MANAGE as u64))
        {
            return 0i64;
        }
        let command: i32 = list_action(wp as i32);
        if wp == (SELECT_ALL as u64) {
            e.updating = true;
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = 2u32;
                _macro_lvi.state = 2u32;
                SendMessageW(
                    GetDlgItem(h, 10),
                    (4096 + 43) as u32,
                    -1i32 as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
            e.updating = false;
            list_status(h, e);
        } else if command != 0 {
            if IsWindowEnabled(GetDlgItem(h, command)) != 0 {
                list_dialog(e, window, 273, command as u64, 0);
            }
        } else {
            return 0i64;
        }
        SetWindowLongPtrW(h, 0, 1i64);
        return 1i64;
    }
    if msg == 16u32 {
        PostMessageW(app().main.get(), (32768 + 52) as u32, h as u64, 0i64);
        return 1i64;
    }
    let mut cmd: i32 = 0;
    if msg == 78u32 {
        if lp == 0 {
            return 0;
        }
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).hwndFrom
            == (SendMessageW(GetDlgItem(h, 10), (4096 + 31) as u32, 0u64, 0i64) as *mut c_void)
            && (*n).code == (-311i32 as u32)
        {
            PostMessageW(h, 273u32, 31u64, 0i64);
        }
        if (*n).idFrom != 10u64 {
            return 0i64;
        }
        if (*n).code == (-12i32 as u32) {
            return draw_grid(h, e, lp as *mut tagNMLVCUSTOMDRAW);
        }
        if (*n).code == (-101i32 as u32) {
            list_status(h, e);
            return 0i64;
        }
        if (*n).code == (-2i32 as u32) {
            let click: *mut tagNMITEMACTIVATE = lp as *mut tagNMITEMACTIVATE;
            if ((*click).uKeyFlags & (((2 | 4) | 1) as u32)) == 0 {
                start_cost_edit(h, e, (*click).iItem, (*click).iSubItem);
            }
            return 1i64;
        }
        if (*n).code == (-3i32 as u32) {
            cmd = if !e.master && count(get(raw_row(h, e, -1i32), c"refs".as_ptr().cast_mut())) != 0
            {
                29
            } else {
                13
            };
        }
        if (*n).code == (-108i32 as u32) {
            let k: i32 = (*(lp as *mut tagNMLISTVIEW)).iSubItem;
            if k >= 0 && k < e.n {
                if !e.edit.is_null() {
                    end_cost_edit(h, e, 0, false, true);
                }
                let key: *mut i8 = columns[e.order[k as usize] as usize].id;
                let same: bool = !e.sort.is_null() && strcmp(key, e.sort) == 0;
                e.sort = (if (same as i32) != 0 && (e.reverse as i32) != 0 {
                    null_mut::<i8>()
                } else {
                    key
                });
                e.reverse = (same as i32) != 0 && !e.reverse;
                if !e.master {
                    let prefs: *mut Json = ensure(
                        app().prefs.get(),
                        c"estimatingList".as_ptr().cast_mut(),
                        OBJECT,
                    );
                    if !e.sort.is_null() {
                        let sort: *mut Json = put(prefs, c"sort".as_ptr().cast_mut(), node(OBJECT));
                        setstr(sort, c"key".as_ptr().cast_mut(), e.sort);
                        setnum(
                            sort,
                            c"dir".as_ptr().cast_mut(),
                            (if (e.reverse as i32) != 0 { (-1i32) } else { 1 }) as f64,
                        );
                    } else {
                        unset(prefs, c"sort".as_ptr().cast_mut());
                    }
                    preferences_save();
                }
                fill_list(h, e, false);
            }
            return 1i64;
        }
        if (*n).code == (-155i32 as u32) {
            let key: i32 = (*(lp as *mut tagLVKEYDOWN)).wVKey as i32;
            if key == 46 || key == 8 {
                cmd = 15;
            }
            if key == 45 {
                cmd = 14;
            }
            if key == 13 || key == 113 {
                cmd = 13;
            }
            if (key == 65 && (GetKeyState(17) as i32) < 0) {
                e.updating = true;
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 2u32;
                    _macro_lvi.state = 2u32;
                    SendMessageW(
                        (*n).hwndFrom,
                        (4096 + 43) as u32,
                        -1i32 as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                e.updating = false;
                list_status(h, e);
                return 1i64;
            }
        }
    } else if msg == 273u32 {
        cmd = ((wp & 65535u64) as u16) as i32;
    } else {
        return 0i64;
    }
    if !e.edit.is_null() {
        end_cost_edit(h, e, 0, false, cmd != 2);
        if cmd == 2 {
            return 1i64;
        }
    }
    if cmd == 2 {
        e.updating = true;
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = 0u32;
            SendMessageW(
                GetDlgItem(h, 10),
                (4096 + 43) as u32,
                -1i32 as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        e.updating = false;
        list_status(h, e);
        SetFocus(GetDlgItem(h, 10));
        return 1i64;
    }
    if cmd == 1 {
        PostMessageW(app().main.get(), (32768 + 52) as u32, h as u64, 0i64);
        return 1i64;
    }
    if cmd == 22 {
        if ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
            let mut query: [u16; 256] = [0; 256];
            GetDlgItemTextW(
                h,
                22,
                &raw mut query as *mut u16,
                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            );
            WideCharToMultiByte(
                65001u32,
                0u32,
                &raw mut query as *mut u16,
                -1i32,
                &raw mut e.query as *mut i8,
                ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
                null_mut::<i8>(),
                null_mut::<i32>(),
            );
            fill_list(h, e, false);
        }
        return 1i64;
    }
    'cases1: {
        match cmd {
            11 => {
                let Some(source) = choose_scope(h) else {
                    return 1;
                };
                if workspace_find(ESTIMATE) != h {
                    return 1;
                }
                change_source(h, e, source);
            }
            13 | 14 => {
                edit_cost(h, e, cmd == 14);
            }
            15 => {
                remove_rows(window, e);
            }
            16 => {
                edit_defaults(h, Some(e));
            }
            17 => {
                export_materials(h, e);
                return 1i64;
            }
            18 => {
                let original = DrawingMark::capture();
                let chosen = manage_lists(h);
                if window.is_live() && original.is_some_and(DrawingMark::same_drawing) {
                    if let Some(source) =
                        chosen.or_else(|| saved_source(PlanRef::from_raw(plan()), e.src.view()))
                    {
                        change_source(h, e, source)
                    }
                }
                break 'cases1;
            }
            19 | 20 => {
                save_as(h, e, cmd == 20);
            }
            21 => {
                if !workspace_show(if (e.master as i32) != 0 {
                    ESTIMATE
                } else {
                    COST_MASTER
                }) {
                    costs_command(if (e.master as i32) != 0 {
                        ESTIMATE
                    } else {
                        COST_MASTER
                    });
                }
                return 1i64;
            }
            23 => {
                update_spec(h, e);
            }
            24 => {
                if e.master {
                    import_prices(h);
                } else {
                    update_prices(window, e, false);
                }
            }
            25 => {
                if !e.master {
                    update_prices(window, e, true);
                } else {
                    clear_master_prices(h)
                }
            }
            26 => {
                if (e.master as i32) != 0
                    || (flag(e.shown.as_mut_ptr(), c"limited".as_ptr().cast_mut()) as i32) != 0
                {
                    return 1i64;
                }
                let mut name: [u16; 512] = [0; 512];
                GetWindowTextW(
                    h,
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                );
                let report: *mut Json = export_costs(e, false);
                if !print_materials(h, report, active_spec(e), &raw mut name as *mut u16) {
                    native_prompt(
                        h,
                        wide_ptr!("Could not print this materials list."),
                        wide_ptr!("Print"),
                        48u32,
                    );
                }
                drop(report);
                return 1i64;
            }
            27 | 28 => {
                e.sum = IsDlgButtonChecked(h, 27) == 1u32;
                e.group = IsDlgButtonChecked(h, 28) == 1u32;
                let prefs: *mut Json = ensure(
                    app().prefs.get(),
                    c"estimatingList".as_ptr().cast_mut(),
                    OBJECT,
                );
                setbool(prefs, c"sumSimilar".as_ptr().cast_mut(), e.sum);
                setbool(prefs, c"group".as_ptr().cast_mut(), e.group);
                preferences_save();
                break 'cases1;
            }
            29 => {
                let refs: *mut Json = node(ARRAY);
                let seen: *mut Json = node(OBJECT);
                let grid: *mut c_void = GetDlgItem(h, 10);
                {
                    let mut i: i32 = (SendMessageW(
                        grid,
                        (4096 + 12) as u32,
                        -1i32 as u64,
                        (((((((2u64 & 65535u64) as u16) as u32)
                            | ((((0u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    ) as i32);
                    while (i >= 0
                        && count(refs)
                            <= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32))
                    {
                        {
                            let items: *mut Json =
                                get(raw_row(h, e, i), c"refs".as_ptr().cast_mut());
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < count(items) {
                                    {
                                        let key: *mut i8 = str(at(items, k));
                                        if (*key as i32) != 0 && get(seen, key).is_null() {
                                            setbool(seen, key, true);
                                            push(refs, string_value(key));
                                            if (count(refs)
                                                > ((size_of::<[*mut Json; 4095]>()
                                                    / size_of::<*mut Json>())
                                                    as i32))
                                            {
                                                break 'cycle3;
                                            }
                                        }
                                    }
                                    k += 1;
                                }
                            }
                        }
                        i = (SendMessageW(
                            grid,
                            (4096 + 12) as u32,
                            i as u64,
                            (((((((2u64 & 65535u64) as u16) as u32)
                                | ((((0u64 & 65535u64) as u16) as u32) << 16))
                                as i32) as u32) as i64),
                        ) as i32);
                    }
                }
                drop(seen);
                if count(refs) != 0 {
                    locate_cost(refs);
                }
                drop(refs);
                return 1i64;
            }
            34 => {
                reset_prices(window, e);
            }
            31 => {
                reorder_columns(h, e);
            }
            33 => {
                if !e.master || ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
                    return 0i64;
                }
                e.show = SendDlgItemMessageW(h, 33, 327u32, 0u64, 0i64) as i32;
            }
            _ => {
                return 0i64;
            }
        }
    }
    if window.is_live() {
        fill_list(h, e, true);
    }
    return 1i64;
}

unsafe fn locate_cost(refs: *mut Json) {
    let p: *mut Json = plan();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut floor: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(refs) {
            {
                let ref_: *mut i8 = str(at(refs, i));
                let o: *mut Json = drawing_entity(p, ref_);
                if o.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let base: *mut Json = if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
                    host(p, o)
                } else {
                    o
                };
                let mut target: *mut i8 = text(base, c"levelId".as_ptr().cast_mut());
                if (*target) == 0 {
                    target = id(site_floor(p));
                }
                {
                    let mut j: i32 = 0;
                    while j < count(levels) {
                        if strcmp(target, id(at(levels, j))) == 0 {
                            if floor < 0 {
                                set_tool(SELECT_TOOL);
                                show_view(PLAN_VIEW);
                                if j != app().level.get() {
                                    change_floor(j);
                                }
                                select_one(null_mut::<Json>());
                                floor = j;
                            }
                            if j == floor && !selected(o) {
                                toggle_selection(o);
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if floor >= 0 {
        zoom_to_selection();
        update_ui();
        refresh();
    }
}

/// # Safety
/// The caller lends a live menu for this editor thread.
#[no_mangle]
pub unsafe extern "C" fn cost_checks(menu: *mut c_void) {
    if !on_editor_thread() || menu.is_null() {
        return;
    }
    let active = workspace_active();
    let list = (active == workspace_find(ESTIMATE))
        .then(|| workspace_state::<ListHost>(active))
        .flatten();
    let live = list.as_ref().is_some_and(|list| list.live.get());
    for (command, enabled) in [
        (COST_SELECTED, active.is_null() && selection_count() != 0),
        (
            COST_ROOM,
            active.is_null() && unsafe { current_list(COST_ROOM) }.is_some(),
        ),
        (COST_REPORT, live),
        (COST_PULL, live),
        (COST_PUSH, list.is_some()),
    ] {
        unsafe {
            EnableMenuItem(menu, command as u32, u32::from(!enabled));
        }
    }
}

/// # Safety
/// Called on the editor thread with a live drawing. The tab owns the
/// new source even if the synchronous control update closes the tab.
unsafe fn change_open_list(h: *mut c_void, source: json::Owned) -> bool {
    let Some(host) = workspace_state::<ListHost>(h) else {
        return false;
    };
    if host
        .update(|e| unsafe { change_source(h, e, source) })
        .is_none()
        || host.closed.get()
    {
        return false;
    }
    unsafe { workspace_show(ESTIMATE) }
}

/// # Safety
/// The desktop owns its current document and workspace on this thread.
#[no_mangle]
pub unsafe extern "C" fn costs_command(cmd: i32) -> bool {
    if !on_editor_thread()
        || (cmd != ESTIMATE && cmd != ESTIMATE_FILE && !(COST_FLOOR..=COST_PUSH).contains(&cmd))
    {
        return false;
    }
    let kind = if cmd == COST_MASTER {
        COST_MASTER
    } else {
        ESTIMATE
    };
    let open = workspace_find(kind);
    if !open.is_null() && matches!(cmd, COST_MASTER | COST_REPORT | COST_PUSH | COST_PULL) {
        if unsafe { workspace_show(kind) } && cmd != COST_MASTER && workspace_active() == open {
            unsafe {
                workspace_command(cmd);
            }
        }
        return true;
    }
    let source = match cmd {
        COST_MANAGE => unsafe { manage_lists(app().main.get()) },
        ESTIMATE_FILE => unsafe { choose_scope(app().main.get()) },
        _ => unsafe { current_list(cmd) },
    };
    let Some(source) = source else {
        if cmd == COST_MANAGE && !open.is_null() && workspace_find(kind) == open {
            unsafe {
                SendMessageW(open, 32768 + 50, 0, 0);
            }
        }
        if matches!(cmd, COST_SELECTED | COST_ROOM) {
            unsafe {
                notice(if cmd == COST_ROOM {
                    wide_ptr!("Select a room in the floor plan first.")
                } else {
                    wide_ptr!("Select one or more items in the plan first.")
                })
            };
        }
        return true;
    };
    if !open.is_null() && cmd != ESTIMATE_FILE {
        unsafe {
            change_open_list(open, source);
        }
        return true;
    }
    let preferences = unsafe { PlanRef::from_raw(app().prefs.get()) };
    let source = list_source_with_defaults(source, preferences);
    let prefs = preferences.field(c"estimatingList");
    let mut editor = ListEditor::new(source, prefs, cmd);
    let sort = prefs.field(c"sort");
    let sorted = unsafe { column_index(sort.text(c"key").as_ptr().cast_mut()) };
    if let Some(column) = columns.get(sorted as usize).filter(|_| !editor.master) {
        editor.sort = column.id;
        editor.reverse = sort.num(c"dir") < 0.;
    }
    if cmd == ESTIMATE_FILE {
        // A one-shot export has no live tab. Its reports have this scope.
        unsafe {
            editor.raw =
                json::Owned::take_root(materials_list(plan(), editor.src.as_mut_ptr(), editor.sum))
                    .unwrap_or_else(json::Owned::empty_object);
            let spec = active_spec(&mut editor);
            editor.shown = json::Owned::take_root(materials_view(
                editor.raw.as_mut_ptr(),
                spec,
                c"".as_ptr().cast_mut(),
                null_mut(),
                false,
            ))
            .unwrap_or_else(json::Owned::empty_object);
            export_materials(app().main.get(), &mut editor);
        }
        return true;
    }
    let label = editor.src.view().text(c"name").to_owned();
    let host = std::rc::Rc::new(ListHost::new(editor));
    if !unsafe { open_workspace(kind, 203, host.clone(), ListHost::message) } {
        unsafe {
            notice(wide_ptr!(
                "Could not open the materials tab. Close an unused view and try again."
            ))
        };
    } else if kind == ESTIMATE && !host.closed.get() {
        unsafe { workspace_label(workspace_find(kind), label.as_ptr().cast_mut()) };
    }
    true
}

/// # Safety
/// The caller lends a terminated list ID and a readable drawing. Snapshot
/// the source before opening a tab can run another command.
#[no_mangle]
pub unsafe extern "C" fn show_materials_list(list_id: *mut i8) -> bool {
    if !on_editor_thread() || list_id.is_null() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(src) = drawing
        .field(c"materialsLists")
        .find_id(unsafe { CStr::from_ptr(list_id) })
        .duplicate()
    else {
        return false;
    };
    if workspace_find(ESTIMATE).is_null() {
        unsafe {
            costs_command(ESTIMATE);
        }
    }
    unsafe { change_open_list(workspace_find(ESTIMATE), src) }
}

#[cfg(test)]
mod order_tests {
    use super::*;
    #[test]
    fn saved_actions_reject_changed_rows_and_allow_case_only_renames() {
        let mut drawing = json::Owned::from_bytes(
            br#"{"materialsLists":[{"id":"1","name":"Bid","rows":[{}]},{"id":"2","name":"Memo"}]}"#,
        )
        .unwrap();
        let lists = drawing.view().field(LISTS);
        let old = lists.at(0).duplicate().unwrap();
        let mut name = old.view().duplicate().unwrap();
        for (text, allowed) in [(c"BID", true), (c"MEMO", false), (c"\r\t ", false)] {
            name.edit().set_text(c"name", text);
            assert_eq!(unique_list_name(lists, name.view()), allowed)
        }
        drawing.edit().field(LISTS).at(0).set_text(c"name", c"New");
        assert!(!change_saved_list(
            drawing.edit(),
            0,
            old,
            ListChange::Delete
        ));
        let saved = drawing.view().field(LISTS).at(0).duplicate().unwrap();
        assert!(change_saved_list(
            drawing.edit(),
            0,
            saved,
            ListChange::Duplicate(c"Copy")
        ));
        let copy = drawing.view().field(LISTS).at(2);
        assert!(!copy.id().is_empty() && copy.id() != c"1");
        assert_eq!(copy.text(c"name"), c"Copy");
        assert_eq!(copy.field(c"rows").count(), 1);
        let saved = copy.duplicate().unwrap();
        assert!(change_saved_list(
            drawing.edit(),
            2,
            saved,
            ListChange::Rename(c"COPY")
        ));
        assert_eq!(drawing.view().field(LISTS).at(2).text(c"name"), c"COPY");
    }

    #[test]
    fn prices_keep_manual_codes_and_skip_missing_and_frozen_rows() {
        let book=json::Owned::from_bytes(br#"{"a":{"unitCost":5,"sku":"A-1","waste":10},"desc:mixed":{"labor":2,"supplier":"Shop"}}"#).unwrap();
        let mut drawing =
            json::Owned::from_bytes(br#"{"materialsListRows":[{},{"code":"keep"}]}"#).unwrap();
        let rows = json::Owned::from_bytes(
            br#"[
            {"code":"a","manualIndex":0},{"code":"a","manualIndex":1},
            {"code":"a","manualIndex":8192},{"code":"a","reportIndex":0},
            {"description":"\t\u000bMiXeD \r\n"},{"code":"missing","masterKey":"a"},
            {"code":"__proto__","masterKey":"a"}]"#,
        )
        .unwrap();
        assert_eq!(pull_prices(drawing.edit(), book.view(), rows.view()), 4);
        let manual = drawing.view().field(MANUAL_ROWS);
        assert_eq!(manual.at(0).text(c"code"), c"A-1");
        assert_eq!(manual.at(1).text(c"code"), c"keep");
        assert!(manual
            .children()
            .all(|row| row.num(c"unitCost") == 5.0 && !row.has(c"waste") && !row.has(c"sku")));
        let costs = drawing.view().field(c"costs");
        assert_eq!(costs.count(), 2);
        assert_eq!(costs.field(c"desc:mixed").text(c"supplier"), c"Shop");
        assert_eq!(costs.field(c"missing").num(c"waste"), 10.0);
    }

    #[test]
    fn master_prices_copy_only_explicit_overrides_and_fit_the_key_limit() {
        let rows=json::Owned::from_bytes(br#"[{"code":"a","markup":11,"overrideKey":"x"},{"code":"b","markup":12,"equipment":17},{"code":"c","manualIndex":1,"markup":13},{"code":"constructor"},{"description":"\r \t"}]"#).unwrap();
        let costs = json::Owned::from_bytes(br#"{"x":{"markup":1}}"#).unwrap();
        let mut master = json::Owned::empty_object();
        assert_eq!(push_prices(costs.view(), master.edit(), rows.view()), 3);
        assert_eq!(master.view().field(c"a").num(c"markup"), 11.0);
        assert!(!master.view().field(c"b").has(c"markup"));
        assert_eq!(master.view().field(c"b").num(c"equipment"), 17.0);
        assert_eq!(master.view().field(c"c").num(c"markup"), 13.0);
        let mut row = json::Owned::empty_object();
        for (n, ok) in [(4090, true), (4091, false)] {
            row.edit()
                .set_text(c"description", &CString::new(vec![b'X'; n]).unwrap());
            assert_eq!(price_code(&master_key(row.view())), ok)
        }
    }

    #[test]
    fn report_copies_detach_before_the_source_list_grows() {
        let mut drawing=json::Owned::from_bytes(br#"{"materialsLists":[{"name":"First","scope":{"kind":"room"},"spec":{"order":"a"},"rows":[{"description":"Oak","code":"a","sku":"A-1","unitCost":0,"notes":"","private":7}]}]}"#).unwrap();
        let source = drawing.view().field(LISTS).at(0);
        let snapshot = StoredList::capture(source, source, c"Saved").unwrap();
        let duplicate = StoredList::capture(source, PlanRef::empty(), c"FIRST").unwrap();
        assert!(duplicate.append(drawing.edit()).is_none());
        assert!(snapshot.append(drawing.edit()).is_some());
        drawing.edit().field(LISTS).remove(0);
        let saved = drawing.view().field(LISTS).at(0);
        assert_eq!(saved.text(c"kind"), c"report");
        assert_eq!(saved.field(c"scope").text(c"kind"), c"room");
        assert_eq!(saved.field(c"spec").text(c"order"), c"a");
        let line = saved.field(c"rows").at(0);
        assert!(line.has(c"unitCost") && !line.has(c"notes") && !line.has(c"private"));
        assert_eq!(line.text(c"code"), c"A-1");
        assert_eq!(line.text(c"item"), c"Oak");
        assert!(!line.id().is_empty());
    }

    #[test]
    fn master_rows_resolve_three_sources_and_preserve_plan_units() {
        let built =
            json::Owned::from_bytes(br#"[{"code":"B","unitCost":2},{"code":"C","unit":"sf"}]"#)
                .unwrap();
        let book = json::Owned::from_bytes(
            br#"{"A":{"unitCost":3,"unit":"lf"},"C":{"labor":5},"D":{"unitCost":6}}"#,
        )
        .unwrap();
        let costs = json::Owned::from_bytes(br#"{"A":{"unitCost":0}}"#).unwrap();
        for (show, keys) in [(0, "ACDZ"), (1, "ACD"), (2, "ABCDZ")] {
            let mut rows =
                json::Owned::from_bytes(br#"{"Z":{"qty":2},"A":{"qty":4,"unit":"ea"}}"#).unwrap();
            master_rows(rows.edit(), show, book.view(), built.view(), costs.view());
            assert_eq!(rows.view().count(), keys.len() as i32);
            assert!(rows
                .view()
                .children()
                .all(
                    |r| keys.as_bytes().contains(&r.text(c"code").to_bytes()[0]) && !r.has(c"qty")
                ));
            let a = rows.view().at(0);
            assert_eq!(a.text(c"unit"), c"ea");
            assert_eq!(a.text(c"category"), c"Master + plan");
            assert!(a.has(c"_planPrice"));
            assert_eq!(rows.view().field(c"C").text(c"source"), c"Built-in");
        }
    }

    #[test]
    fn saving_prices_does_not_replace_rows_on_failure_or_exceed_the_profile_limit() {
        let mut prefs =
            json::Owned::from_bytes(br#"{"estimatingMasterList":{"x":{"unitCost":3}},"other":5}"#)
                .unwrap();
        let old = prefs.view().field(PRICE_BOOK).as_ptr();
        let stamp = prefs.view().stamp(0);
        let next = || json::Owned::from_bytes(br#"{"y":{"unitCost":7}}"#).unwrap();
        assert!(!store_prices(prefs.edit(), next(), |candidate| {
            assert!(candidate.field(PRICE_BOOK).has(c"y"));
            false
        }));
        assert_eq!(prefs.view().field(PRICE_BOOK).as_ptr(), old);
        assert_eq!(prefs.view().stamp(0), stamp);
        let mut large = next();
        let note = std::ffi::CString::new(vec![b'a'; 768 * 1024]).unwrap();
        large.edit().set_text(c"notes", &note);
        assert!(!store_prices(prefs.edit(), large, |_| panic!(
            "over budget"
        )));
        assert!(store_prices(prefs.edit(), next(), |_| true));
        assert_eq!(prefs.view().num(c"other"), 5.);
        assert_eq!(
            prefs.view().field(PRICE_BOOK).field(c"y").num(c"unitCost"),
            7.
        );
    }

    #[test]
    fn tab_holds_one_edit_and_filters_only_live_rows() {
        let host = ListHost::new(ListEditor::new(all_floors(), PlanRef::empty(), ESTIMATE));
        assert_eq!(
            host.update(|editor| {
                assert!(host.update(|_| panic!("second borrow")).is_none());
                editor.raw = json::Owned::from_bytes(br#"{"rows":[{"key":"target"}]}"#).unwrap();
                editor.shown = json::Owned::from_bytes(
                    br#"{"rows":[{"rowIndex":0},{"rowIndex":4},{"rowIndex":0.5},{}]}"#,
                )
                .unwrap();
                assert!(editor.row_view(0).is(c"key", c"target"));
                for i in [i32::MIN, -1, 1, 2, 3, i32::MAX] {
                    assert!(editor.row_view(i).is_null())
                }
                host.closed.set(true);
                editor.row_view(0).text(c"key").to_owned()
            })
            .as_deref(),
            Some(c"target")
        );
        assert!(host.update(|_| ()).is_none());
    }

    #[test]
    fn selection_skips_retired_addresses_and_owns_room_coordinates() {
        let (room, items) = {
            let plan=json::Owned::from_bytes(br#"{"objects":[{"id":"s"}],"terrain":{},"roomTags":[{"id":"b","at":{"x":5,"y":6}}]}"#).unwrap();
            let temp = json::Owned::from_bytes(
                br#"[{"id":"a","at":{"x":17,"y":32},"levelId":"up","name":"Office"}]"#,
            )
            .unwrap();
            let invalid = std::ptr::dangling_mut();
            let drawing = plan.view();
            let temporary = temp.view();
            let keys = [
                invalid,
                drawing.field(c"objects").at(0).as_ptr().cast_mut(),
                temporary.at(0).as_ptr().cast_mut(),
                drawing.field(c"terrain").as_ptr().cast_mut(),
                drawing.field(c"roomTags").at(0).as_ptr().cast_mut(),
            ];
            let selected = CostSelection {
                drawing,
                temporary,
                items: &keys,
            };
            let missing = CostSelection {
                items: &keys[..1],
                ..selected
            };
            assert!(missing.selected_source().is_none());
            assert!(missing.room().is_none());
            (
                selected.room_source(PlanRef::empty()).unwrap(),
                selected.selected_source().unwrap(),
            )
        };
        assert!(room.view().is(c"name", c"Office"));
        let scope = room.view().field(c"scope");
        assert!(scope.is(c"roomId", c"a") && scope.is(c"levelId", c"up"));
        assert_eq!(scope.point(c"at").x, 17.);
        let refs = items.view().field(c"scope").field(c"refs");
        assert_eq!(refs.count(), 4);
        assert!(refs.at(0).is(c"type", c"object"));
        assert_eq!(refs.at(1).point(c"at").y, 32.);
        assert!(refs.at(2).is(c"id", c"terrain"));
        assert!(!refs.at(3).has(c"at"));
    }

    struct Tree(*mut Json);

    impl Tree {
        fn new(input: &str) -> Self {
            // SAFETY: the parser copies what it needs from the input.
            let p = unsafe { parse(input.as_ptr().cast_mut().cast(), input.len()) };
            assert!(!p.is_null());
            Self(p)
        }

        fn view(&self) -> PlanRef<'_> {
            // SAFETY: we own the tree, and edits need an exclusive borrow.
            unsafe { PlanRef::from_raw(self.0) }
        }

        fn edit(&mut self) -> PlanEdit<'_> {
            // SAFETY: we own the tree and lend it for one exclusive borrow.
            unsafe { PlanEdit::from_raw(self.0) }
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            // SAFETY: the tree is ours and no view outlives it.
            unsafe { super::drop(self.0) }
        }
    }

    const LEVELS: &str = r#"[{"id":"L1","name":"First"},{"id":"L2","name":"Second"}]"#;

    fn sorted(rows: &str, column: Option<(&CStr, bool)>, reverse: bool) -> Vec<i32> {
        let levels = Tree::new(LEVELS);
        let mut rows = Tree::new(rows);
        let order = SortCost {
            column,
            reverse,
            levels: levels.view(),
        };
        rows.edit().sort_rows(|a, b| compare_cost(&order, a, b));
        let result = rows.view().children();
        result.map(|row| row.num(c"rowIndex") as i32).collect()
    }

    #[test]
    fn known_categories_lead_in_their_fixed_order() {
        assert_eq!(cost_category_order(c"framing", c"Framing"), Ordering::Equal);
        assert_eq!(
            cost_category_order(c"Roofing", c"Framing"),
            Ordering::Greater
        );
        assert_eq!(cost_category_order(c"General", c"Apple"), Ordering::Less);
        assert_eq!(cost_category_order(c"Zebra", c"apple"), Ordering::Greater);
        assert_eq!(cost_category_order(c"", c"Pool"), Ordering::Less);
    }

    #[test]
    fn floors_resolve_by_id_then_name() {
        let levels = Tree::new(LEVELS);
        let rows = Tree::new(
            r#"[{"levelId":"L2"},{"_firstLevel":"L1"},{"floor":"Second"},{"levelId":"L9"},{}]"#,
        );
        let floors: Vec<i32> = rows
            .view()
            .children()
            .map(|row| cost_floor(levels.view(), row))
            .collect();
        assert_eq!(floors, [1, 0, 1, 2, 2]);
    }

    #[test]
    fn the_report_order_groups_categories_and_keeps_manual_rows_last() {
        let rows = r#"[
            {"rowIndex":0,"category":"Roofing","description":"Felt"},
            {"rowIndex":1,"category":"Framing","description":"Stud","manualIndex":0},
            {"rowIndex":2,"category":"Framing","description":"Stud","levelId":"L2"},
            {"rowIndex":3,"category":"Framing","description":"stud","levelId":"L1"},
            {"rowIndex":4,"category":"Framing","description":"Plate"},
            {"rowIndex":5,"category":"Framing","description":"Plate"}]"#;
        assert_eq!(sorted(rows, None, false), [4, 5, 3, 2, 1, 0]);
    }

    #[test]
    fn a_column_sorts_first_and_can_be_reversed() {
        let rows = r#"[
            {"rowIndex":0,"category":"Framing","description":"b","qty":2,"code":"x","sku":"M"},
            {"rowIndex":1,"category":"Framing","description":"a","qty":5,"code":"n"},
            {"rowIndex":2,"category":"Framing","description":"c","qty":2,"code":"a"}]"#;
        assert_eq!(sorted(rows, Some((c"qty", true)), false), [0, 2, 1]);
        assert_eq!(sorted(rows, Some((c"qty", true)), true), [1, 0, 2]);
        // A calculated line sorts by its SKU in the code column.
        assert_eq!(sorted(rows, Some((c"code", false)), false), [2, 0, 1]);
    }

    #[test]
    fn master_prices_keep_their_order_without_a_column() {
        let rows = r#"[
            {"rowIndex":0,"_master":true,"category":"Roofing"},
            {"rowIndex":2,"_master":true,"category":"Framing"},
            {"rowIndex":1,"_master":true,"category":"Framing"}]"#;
        assert_eq!(sorted(rows, None, false), [0, 1, 2]);
    }

    #[test]
    fn used_prices_lead_the_master_list() {
        let rows = Tree::new(
            r#"{"b":{"code":"b"},"C":{"code":"C","_used":true},"a":{"code":"a","_used":true}}"#,
        );
        // SAFETY: the test owns the rows and holds no view during the sort.
        unsafe { PlanEdit::from_raw(rows.0).sort_rows(master_order) };
        let order: Vec<&CStr> = rows.view().children().filter_map(PlanRef::key).collect();
        assert_eq!(order, [c"a", c"C", c"b"]);
    }

    #[test]
    fn export_groups_follow_first_use() {
        let rows = Tree::new(
            r#"[{"category":"B"},{"category":"A"},{"category":"B"},{},{"category":"A"}]"#,
        );
        let item = |group, index| ExportItem { group, index };
        assert_eq!(
            export_items(rows.view(), true),
            [item(0, 0), item(0, 2), item(1, 1), item(1, 4), item(2, 3)]
        );
        assert_eq!(
            export_items(rows.view(), false),
            [item(0, 0), item(0, 1), item(0, 2), item(0, 3), item(0, 4)]
        );
        assert!(export_items(Tree::new("[]").view(), true).is_empty());
    }
}
