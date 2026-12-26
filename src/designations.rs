//! Detail designations: text macros whose value can differ on each floor.
//!
//! Floor text lives in the macro's own row, keyed by floor ID, so a rename
//! or a copy of the macro keeps it. Every use of the macro on that floor,
//! including one inside another macro, shows it instead of the default.
use crate::*;
use std::{
    collections::HashSet,
    ffi::{CStr, CString},
};

/// Longest summary of one macro in the chooser, in characters. Its title
/// buffer holds 1,024 UTF-16 units and shows nothing if the text is longer.
const SUMMARY_LIMIT: usize = 480;

fn owned_text(text: impl Into<Vec<u8>>) -> CString {
    CString::new(text).unwrap_or_default()
}

/// One line of at most `limit` characters.
fn one_line(text: &CStr, limit: usize) -> String {
    let text = text.to_string_lossy();
    let mut chars = text.chars().map(|c| if c.is_control() { ' ' } else { c });
    let mut line: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        line.push_str("...");
    }
    line
}

fn floor_name(level: PlanRef<'_>) -> String {
    let name = one_line(level.text(c"name"), 80);
    if name.trim().is_empty() {
        "(Unnamed)".to_owned()
    } else {
        name
    }
}

/// Floors that can own text. The ID must be present and unambiguous.
fn named_floors(drawing: PlanRef<'_>) -> Vec<(CString, String)> {
    let mut seen = HashSet::new();
    drawing
        .field(c"levels")
        .children()
        .filter(|level| !level.id().is_empty() && seen.insert(level.id()))
        .map(|level| (level.id().to_owned(), floor_name(level)))
        .collect()
}

/// Rows that a reference can reach. Expansion uses the first of each name.
fn designation_rows(macros: PlanRef<'_>) -> Vec<i32> {
    let mut seen = HashSet::new();
    macros
        .children()
        .enumerate()
        .filter(|(_, row)| {
            let name = row.text(c"name");
            valid_macro_name(name.to_bytes()) && seen.insert(name)
        })
        .map(|(index, _)| index as i32)
        .collect()
}

fn summary(row: PlanRef<'_>, floors: &[(CString, String)]) -> CString {
    let value = one_line(row.text(c"value"), 80);
    let mut text = if value.trim().is_empty() {
        "Default: (blank)".to_owned()
    } else {
        format!("Default: {value}")
    };
    let mut any = false;
    for (id, name) in floors {
        if let Some(value) = floor_text(row, id) {
            any = true;
            text.push_str(&format!("; {name}: {}", one_line(value, 80)));
        }
    }
    if !any {
        text.push_str("; same on every floor");
    }
    owned_text(one_line(&owned_text(text), SUMMARY_LIMIT))
}

/// Remove text for floors that are gone, and rows left without any. Undo
/// restores it together with a deleted floor.
pub(crate) fn prune_floor_text(mut drawing: PlanEdit<'_>) {
    let live: HashSet<CString> = drawing
        .view()
        .field(c"levels")
        .children()
        .map(|level| level.id().to_owned())
        .collect();
    if drawing.view().settings().field(c"textMacros").kind() != ARRAY {
        return;
    }
    let mut settings = drawing.field(c"settings");
    let mut macros = settings.field(c"textMacros");
    for index in 0..macros.view().count() {
        let mut row = macros.at(index);
        if !row.view().has(FLOOR_TEXT) {
            continue;
        }
        row.field(FLOOR_TEXT)
            .retain_fields(|id| !id.is_empty() && live.contains(id));
        let texts = row.view().field(FLOOR_TEXT);
        if texts.kind() != OBJECT || texts.count() == 0 {
            row.unset(FLOOR_TEXT);
        }
    }
}

/// What the dialog depends on. A change that did not advance the undo
/// history still prevents a stale form from being saved.
fn inputs(drawing: PlanRef<'_>) -> u64 {
    let levels = drawing.field(c"levels").stamp(0);
    drawing.settings().field(c"textMacros").stamp(levels)
}

/// Inspector paths may not contain an ID, which could include dots.
fn floor_key(index: usize) -> CString {
    owned_text(format!("floor{index}"))
}

struct FloorForm {
    row: i32,
    inputs: u64,
    floors: Vec<(CString, String)>,
}

impl FloorForm {
    fn read(drawing: PlanRef<'_>, row: i32) -> Option<(Self, json::Owned)> {
        let item = drawing.settings().field(c"textMacros").at(row);
        if item.is_null() {
            return None;
        }
        let form = Self {
            row,
            inputs: inputs(drawing),
            floors: named_floors(drawing),
        };
        let mut draft = json::Owned::empty_object();
        let mut edit = draft.edit();
        edit.set_text(c"_name", item.text(c"name"));
        edit.set_text(
            c"_default",
            &owned_text(one_line(item.text(c"value"), SUMMARY_LIMIT)),
        );
        for (index, (id, _)) in form.floors.iter().enumerate() {
            if let Some(text) = floor_text(item, id) {
                edit.set_text(&floor_key(index), text);
            }
        }
        Some((form, draft))
    }

    fn fields(&self) -> InspectorFields {
        let page = wide_str!("Floors");
        let mut fields = InspectorFields::default();
        fields.add(page, c"_name", wide_str!("Text macro"), READ_FIELD);
        fields.add(page, c"_default", wide_str!("Default text"), READ_FIELD);
        fields
            .add(page, c"_blank", wide_str!("Blank floors"), READ_FIELD)
            .options(c"Use the default text");
        for (index, (_, name)) in self.floors.iter().enumerate() {
            let label: Vec<u16> = name.encode_utf16().collect();
            fields.add(page, &floor_key(index), &label, LABEL);
        }
        fields
    }

    /// Save every edited floor, or nothing. False means nothing changed.
    fn apply(&self, mut drawing: PlanEdit<'_>, before: PlanRef<'_>, after: PlanRef<'_>) -> bool {
        if inputs(drawing.view()) != self.inputs {
            return false;
        }
        let mut changes = Vec::new();
        for (index, (id, _)) in self.floors.iter().enumerate() {
            let key = floor_key(index);
            let mut text = after.text(&key);
            if trimmed_name(text).is_empty() {
                text = c"";
            }
            if text == before.text(&key) {
                continue;
            }
            if has_macro_token(text.to_bytes()) {
                return false;
            }
            changes.push((id, text));
        }
        if changes.is_empty() {
            return false;
        }
        {
            let mut settings = drawing.field(c"settings");
            let mut macros = settings.field(c"textMacros");
            let mut row = macros.at(self.row);
            if row.view().field(FLOOR_TEXT).kind() != OBJECT {
                row.replace_object(FLOOR_TEXT);
            }
            let mut texts = row.field(FLOOR_TEXT);
            for (id, text) in changes {
                if text.is_empty() {
                    texts.unset(id);
                } else {
                    texts.set_text(id, text);
                }
            }
        }
        prune_floor_text(drawing);
        true
    }
}

fn form_error(edits: PlanRef<'_>) -> Option<&'static [u16]> {
    let message: &'static [u16] =
        wide_str!("Floor text is shown as typed. Remove the %name% macro.");
    let mut values = edits.children().map(|value| value.as_text().to_bytes());
    values.any(has_macro_token).then_some(message)
}

extern "C" fn floor_text_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    if let Some(error) = ui.edit(|changes| form_error(changes.view())) {
        ui.validation(error);
    }
}

/// Choose a text macro, then review or change its text on each floor.
///
/// # Safety
/// Called on the editor thread with a drawing loaded. No view of it is held
/// while a dialog is open. The drawing is checked again before one edit.
pub(crate) unsafe fn manage_designations() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let (rows, choices, original) = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let macros = drawing.settings().field(c"textMacros");
        let floors = named_floors(drawing);
        let rows = designation_rows(macros);
        if rows.is_empty() || floors.is_empty() {
            unsafe {
                notice(if rows.is_empty() {
                    wide_ptr!(
                        "Create a text macro first. You can then set its text for each floor here."
                    )
                } else {
                    wide_ptr!("This plan has no floors to set text for.")
                });
            }
            return;
        }
        let choices: Vec<_> = (0..)
            .zip(&rows)
            .map(|(value, &index)| {
                let row = macros.at(index);
                ListChoice::new(row.text(c"name"), &summary(row, &floors), value, true)
            })
            .collect();
        (rows, choices, inputs(drawing))
    };
    let prompt = ChoicePrompt::new(
        wide_str!("Detail Designations"),
        choices,
        0,
        wide_str!("Edit"),
    );
    let choice = unsafe { prompt.show(null_mut()) };
    let Some(&row) = usize::try_from(choice).ok().and_then(|i| rows.get(i)) else {
        return;
    };
    if !mark.current() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if inputs(drawing) != original {
        return;
    }
    let Some((form, mut draft)) = FloorForm::read(drawing, row) else {
        return;
    };
    let Some(before) = draft.view().duplicate() else {
        return;
    };
    let options = Inspector {
        on_edit: Some(floor_text_changed),
        ..Inspector::default()
    };
    // SAFETY: the inspector edits a detached draft. The callback uses only
    // the live dialog's own changes and needs no context.
    let accepted = unsafe {
        form.fields()
            .edit_using(wide_str!("Detail Designation"), &mut draft, options)
    };
    if !accepted || !mark.current() {
        return;
    }
    if form.apply(
        unsafe { PlanEdit::from_raw(plan()) },
        before.view(),
        draft.view(),
    ) {
        app().action.set(fixed_text(c"Detail designations"));
        unsafe { changed(true) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"levels":[{"id":"L.1","name":"Main"},{"id":"L2","name":""},{"name":"No ID"},{"id":"L2","name":"Twin"}],
            "settings":{"textMacros":[
            {"name":"9bad","value":"x"},
            {"name":"sill","value":"Oak\nsill","floorText":{"L2":"Pine","gone":"Elm"}},
            {"name":"cap","value":"%sill% cap","floorText":{"gone":"Old"}},
            {"name":"sill","value":"Hidden"}]}}"#,
        )
        .unwrap()
    }

    fn sill(p: &json::Owned) -> PlanRef<'_> {
        p.view().settings().field(c"textMacros").at(1)
    }

    #[test]
    fn floor_edits_are_keyed_by_id_and_drop_text_of_missing_floors() {
        let mut p = sample();
        let (form, mut draft) = FloorForm::read(p.view(), 1).unwrap();
        let before = draft.view().duplicate().unwrap();
        assert_eq!(form.floors.len(), 2);
        assert_eq!(form.fields().paths().count(), 5);
        assert_eq!(draft.view().text(c"_default"), c"Oak sill");
        assert_eq!(draft.view().text(c"floor0"), c"");
        assert_eq!(draft.view().text(c"floor1"), c"Pine");
        assert!(!form.apply(p.edit(), before.view(), draft.view()));
        draft.edit().set_text(c"floor0", c"100% maple");
        draft.edit().set_text(c"floor1", c"  ");
        assert!(form.apply(p.edit(), before.view(), draft.view()));
        let texts = sill(&p).field(FLOOR_TEXT);
        assert_eq!(texts.count(), 1);
        assert_eq!(texts.text(c"L.1"), c"100% maple");
        assert_eq!(sill(&p).text(c"value"), c"Oak\nsill");
        let macros = p.view().settings().field(c"textMacros");
        assert!(!macros.at(2).has(FLOOR_TEXT));
        assert_eq!(
            expanded_text(p.view(), c"L.1", c"%cap%").as_c_str(),
            c"100% maple cap"
        );
        assert_eq!(
            expanded_text(p.view(), c"L2", c"%cap%").as_c_str(),
            c"Oak\nsill cap"
        );
        // The form was read before that edit, so it cannot be saved again.
        assert!(!form.apply(p.edit(), before.view(), draft.view()));
    }

    #[test]
    fn clearing_the_last_floor_removes_the_stored_object() {
        let mut p = sample();
        let (form, mut draft) = FloorForm::read(p.view(), 1).unwrap();
        let before = draft.view().duplicate().unwrap();
        draft.edit().set_text(c"floor1", c"");
        assert!(form.apply(p.edit(), before.view(), draft.view()));
        assert!(!sill(&p).has(FLOOR_TEXT));
    }

    #[test]
    fn macro_references_are_refused_without_a_partial_edit() {
        let mut p = sample();
        let (form, mut draft) = FloorForm::read(p.view(), 1).unwrap();
        let before = draft.view().duplicate().unwrap();
        draft.edit().set_text(c"floor0", c"Ash");
        assert!(form_error(draft.view()).is_none());
        draft.edit().set_text(c"floor1", c"%cap%");
        assert!(form_error(draft.view()).is_some());
        let stamp = p.view().stamp(0);
        assert!(!form.apply(p.edit(), before.view(), draft.view()));
        assert_eq!(p.view().stamp(0), stamp);
    }

    #[test]
    fn renaming_a_floor_or_macro_keeps_its_text() {
        let mut p = sample();
        p.edit()
            .field(c"levels")
            .at(1)
            .set_text(c"name", c"Upstairs");
        p.edit()
            .field(c"settings")
            .field(c"textMacros")
            .at(1)
            .set_text(c"name", c"ledge");
        assert_eq!(
            expanded_text(p.view(), c"L2", c"%ledge%").as_c_str(),
            c"Pine"
        );
        assert!(FloorForm::read(p.view(), 99).is_none());
    }

    #[test]
    fn the_chooser_lists_reachable_macros_with_bounded_summaries() {
        let p = sample();
        let macros = p.view().settings().field(c"textMacros");
        let floors = named_floors(p.view());
        assert_eq!(designation_rows(macros), [1, 2]);
        assert_eq!(
            summary(macros.at(1), &floors).as_c_str(),
            c"Default: Oak sill; (Unnamed): Pine"
        );
        assert_eq!(
            summary(macros.at(2), &floors).as_c_str(),
            c"Default: %sill% cap; same on every floor"
        );
        let many: Vec<_> = (0..256)
            .map(|_| (c"L2".to_owned(), "\u{1f3e0}".repeat(80)))
            .collect();
        let long = summary(macros.at(1), &many);
        assert!(windows_units(&long).count() < 1024);
    }
}
