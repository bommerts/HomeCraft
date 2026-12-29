//! Revision clouds around chosen changes, with an optional row in the
//! revision table of the sheets. The draft is ready before anything changes.
use super::words::string;
use crate::redlines::count_text;
use crate::*;
use std::ffi::{CStr, CString};

/// More clouds than this hide the drawing they are meant to explain.
pub(super) const CLOUDS: usize = 200;
const PAGE_ITEMS: i32 = 2048;
const REVISIONS: i32 = 2048;
const PAD: f64 = 12.;
const LEAST: f64 = 24.;
const PAPER_PAD: f64 = 0.15;
const PAPER_LEAST: f64 = 0.5;

/// One place to mark, on a floor or sheet of the open drawing.
pub(super) struct Area {
    pub(super) sheet: bool,
    pub(super) id: CString,
    pub(super) lo: V,
    pub(super) hi: V,
}

impl Area {
    fn padded(mut self) -> Self {
        let (pad, least) = if self.sheet {
            (PAPER_PAD, PAPER_LEAST)
        } else {
            (PAD, LEAST)
        };
        let middle = mul(add(self.lo, self.hi), 0.5);
        let half = |a: f64, b: f64| ((b - a) / 2. + pad).max(least / 2.);
        let size = v(half(self.lo.x, self.hi.x), half(self.lo.y, self.hi.y));
        self.lo = sub(middle, size);
        self.hi = add(middle, size);
        self
    }
    fn touches(&self, other: &Self) -> bool {
        self.sheet == other.sheet
            && self.id == other.id
            && self.lo.x <= other.hi.x
            && other.lo.x <= self.hi.x
            && self.lo.y <= other.hi.y
            && other.lo.y <= self.hi.y
    }
}

/// Room around each change. Clouds that would overlap become one.
pub(super) fn merged(areas: impl IntoIterator<Item = Area>) -> Vec<Area> {
    let mut out: Vec<Area> = vec![];
    for area in areas {
        let mut area = area.padded();
        // Growing can reach clouds that were clear of it before.
        while let Some(i) = out.iter().position(|other| other.touches(&area)) {
            let other = out.swap_remove(i);
            area.lo = v(area.lo.x.min(other.lo.x), area.lo.y.min(other.lo.y));
            area.hi = v(area.hi.x.max(other.hi.x), area.hi.y.max(other.hi.y));
        }
        out.push(area);
    }
    out.sort_by(|a, b| {
        let key = |a: &Area| (a.sheet, a.id.clone());
        key(a)
            .cmp(&key(b))
            .then(a.lo.x.total_cmp(&b.lo.x))
            .then(a.lo.y.total_cmp(&b.lo.y))
    });
    out
}

/// The next number after those in use, such as 4 or C.
fn next_number(layout: PlanRef<'_>) -> CString {
    let rows = layout.field(c"revisions");
    let last = rows.at(rows.count() - 1).text(c"number").to_owned();
    let bytes = last.to_bytes();
    let next = match (string(&last).trim().parse::<u32>(), bytes) {
        (Ok(n), _) => n.saturating_add(1).to_string(),
        (_, [c @ (b'A'..=b'Y' | b'a'..=b'y')]) => char::from(c + 1).to_string(),
        _ => (rows.count() + 1).to_string(),
    };
    CString::new(next).unwrap_or_default()
}

/// What to ask for. The table row is offered if there are sheets to show it.
pub(super) fn form(drawing: PlanRef<'_>) -> (InspectorFields, json::Owned) {
    let layout = drawing.field(c"layout");
    let rows =
        layout.field(c"sheets").count() > 0 && layout.field(c"revisions").count() < REVISIONS;
    let number = next_number(layout);
    let mut draft = json::Owned::empty_object();
    let mut edit = draft.edit();
    edit.set_text(c"number", &number);
    let tab = wide_str!("Revision");
    let mut fields = InspectorFields::default();
    fields.add(tab, c"number", wide_str!("Revision number"), LABEL);
    if rows {
        let date = CString::new(local_calendar_date()).unwrap_or_default();
        edit.set_text(c"date", &date);
        edit.set_flag(c"row", true);
        fields.add(
            tab,
            c"row",
            wide_str!("Add to the revision table"),
            CHECK_BOX,
        );
        fields.add(tab, c"date", wide_str!("Date"), LABEL);
        fields.add(tab, c"description", wide_str!("Description"), LABEL);
        fields.add(tab, c"by", wide_str!("By"), LABEL);
    }
    (fields, draft)
}

/// Everything to add, checked and complete.
pub(super) struct Draft {
    notes: Vec<json::Owned>,
    layout: Option<json::Owned>,
}

/// Prepare the clouds and the table row without editing the drawing.
pub(super) fn prepare(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    areas: &[Area],
    form: PlanRef<'_>,
) -> Result<Draft, String> {
    if areas.is_empty() {
        return Err(
            "The chosen changes are not on a floor or page of the open drawing.".to_owned(),
        );
    }
    if areas.len() > CLOUDS {
        return Err(format!(
            "This would add {}. Choose fewer changes, up to {CLOUDS} clouds at a time.",
            count_text(areas.len(), "cloud")
        ));
    }
    let number = form.text(c"number");
    let arc = drawing
        .settings()
        .field(c"textDefaults")
        .number(c"cloudArc", 15.)
        .clamp(1., 1000.);
    let mut notes = vec![];
    for area in areas.iter().filter(|a| !a.sheet) {
        let mut note = json::Owned::empty_object();
        let mut edit = note.edit();
        edit.set_text(c"kind", c"cloud");
        edit.set_text(c"levelId", &area.id);
        edit.set_number(c"arc", arc);
        if !number.is_empty() {
            edit.set_text(c"tag", number);
        }
        let corners = [
            area.lo,
            v(area.hi.x, area.lo.y),
            area.hi,
            v(area.lo.x, area.hi.y),
        ];
        edit.replace(c"pts", owned_ring(corners));
        if group_locked(library, drawing, c"annotations", note.view()) {
            return Err(
                "The layer for revision clouds is locked. Unlock it in Layers first.".to_owned(),
            );
        }
        notes.push(note);
    }
    let row = form.flag(c"row");
    if !row && areas.iter().all(|a| !a.sheet) {
        return Ok(Draft {
            notes,
            layout: None,
        });
    }
    let failed = || "The pages could not be prepared. The drawing was not changed.".to_owned();
    let mut layout = draft_layout(library, drawing).ok_or_else(failed)?;
    for area in areas.iter().filter(|a| a.sheet) {
        let sheets = layout.view().field(c"sheets");
        let page = sheets.id_index(&area.id).ok_or_else(failed)?;
        if sheets.at(page).field(c"items").count() >= PAGE_ITEMS {
            return Err("One of the pages is full. It already has 2,048 items.".to_owned());
        }
        add_sheet_shape(layout.edit(), page, LY_CLOUD, area.lo, area.hi).ok_or_else(failed)?;
    }
    if row {
        if layout.view().field(c"revisions").count() >= REVISIONS {
            return Err("This layout already has 2,048 revisions.".to_owned());
        }
        let mut edit = layout.edit();
        let mut entry = edit.append_entity(c"revisions", None);
        for key in [c"number", c"date", c"description", c"by"] {
            if !form.text(key).is_empty() {
                entry.set_text(key, form.text(key));
            }
        }
        // Clouds on a single page make this a revision of that page.
        if let Some(first) = areas.first().filter(|a| a.sheet) {
            if areas.iter().all(|a| a.sheet && a.id == first.id) {
                entry.set_text(c"sheetId", &first.id);
            }
        }
        if !number.is_empty() {
            edit.field(c"titleBlock").set_text(c"revision", number);
        }
    }
    Ok(Draft {
        notes,
        layout: Some(layout),
    })
}

/// Put a prepared draft in the drawing. Returns false if nothing changed.
pub(super) fn install(library: PlanRef<'_>, mut drawing: PlanEdit<'_>, draft: Draft) -> bool {
    if let Some(layout) = draft.layout {
        if !install_layout(drawing.reborrow(), library, layout) {
            return false;
        }
    }
    for note in draft.notes {
        let level = note.view().text(c"levelId").to_owned();
        drawing
            .append_entity(c"annotations", Some(&level))
            .merge(note);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(sheet: bool, id: &CStr, x: f64, y: f64, size: f64) -> Area {
        Area {
            sheet,
            id: id.to_owned(),
            lo: v(x, y),
            hi: v(x + size, y + size),
        }
    }

    #[test]
    fn overlapping_clouds_merge_and_small_ones_stay_readable() {
        let list = merged([
            area(false, c"L", 0., 0., 10.),
            area(false, c"L", 60., 0., 10.),
            area(false, c"L", 30., 0., 10.),
            area(false, c"M", 0., 0., 0.),
            area(true, c"L", 1., 1., 0.),
        ]);
        assert_eq!(list.len(), 3);
        let flat = |p: V| [p.x, p.y];
        assert_eq!(
            [flat(list[0].lo), flat(list[0].hi)],
            [[-12., -12.], [82., 22.]]
        );
        assert_eq!(list[1].hi.x - list[1].lo.x, 24.);
        assert_eq!(list[2].hi.x - list[2].lo.x, 0.5);
    }

    #[test]
    fn a_draft_adds_clouds_and_one_row_without_touching_the_drawing() {
        let text = br#"{"levels":[{"id":"L"}],"annotations":[],"layout":{"sheets":[{"id":"s","items":[]}],"revisions":[{"id":"r","number":"B"}],"titleBlock":{}}}"#;
        let mut drawing = json::Owned::from_bytes(text).unwrap();
        let library = json::Owned::empty_object();
        let (_, form) = form(drawing.view());
        assert!(form.view().is(c"number", c"C") && form.view().flag(c"row"));
        let before = drawing.view().duplicate().unwrap();
        let areas = merged([area(false, c"L", 0., 0., 40.), area(true, c"s", 2., 2., 1.)]);
        let draft = prepare(library.view(), drawing.view(), &areas, form.view())
            .ok()
            .unwrap();
        assert!(drawing.view().same_value(before.view()));
        assert!(install(library.view(), drawing.edit(), draft));
        let view = drawing.view();
        let cloud = view.field(c"annotations").at(0);
        assert!(
            cloud.is(c"kind", c"cloud") && cloud.is(c"tag", c"C") && cloud.is(c"levelId", c"L")
        );
        assert_eq!(cloud.field(c"pts").count(), 4);
        let layout = view.field(c"layout");
        assert!(layout
            .field(c"sheets")
            .at(0)
            .field(c"items")
            .at(0)
            .is(c"kind", c"cloud"));
        assert_eq!(layout.field(c"revisions").count(), 2);
        let row = layout.field(c"revisions").at(1);
        assert!(row.is(c"number", c"C") && !row.has(c"sheetId"));
        assert!(layout.field(c"titleBlock").is(c"revision", c"C"));
        // Without a number, the title block keeps the one it has.
        let mut plain = form.view().duplicate().unwrap();
        plain.edit().set_text(c"number", c"");
        let draft = prepare(library.view(), view, &areas, plain.view()).ok().unwrap();
        let block = draft.layout.as_ref().unwrap().view().field(c"titleBlock");
        assert!(block.is(c"revision", c"C"));
        assert!(prepare(library.view(), view, &[], form.view()).is_err());
        let many: Vec<_> = (0..201)
            .map(|i| area(false, c"L", f64::from(i) * 100., 0., 1.))
            .collect();
        assert!(prepare(library.view(), view, &many, form.view()).is_err());
    }
}
