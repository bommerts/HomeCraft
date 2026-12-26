//! Uses a molding from the X18 inventory with the native trim tools.
//!
//! tools/x_trim.rs adds every section to the ordinary `trim.profiles`
//! catalog, so the paths and room courses made here save, load, undo,
//! schedule and edit like any other molding.

use crate::inventory::{Destination, Row};
use crate::*;
use std::ffi::{CStr, CString};

const COURSES: [&CStr; 3] = [c"base", c"chair", c"crown"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Line,
    Polyline,
    Replace,
    Rooms,
}

impl Use {
    const ALL: [Self; 4] = [Self::Line, Self::Polyline, Self::Replace, Self::Rooms];

    fn label(self) -> [&'static CStr; 2] {
        match self {
            Self::Line => [c"Draw a molding line", c"Drag along a wall or edge in plan"],
            Self::Polyline => [c"Draw a closed molding", c"Drag a rectangle in plan"],
            Self::Replace => [c"Replace existing moldings", c"Click a room or molding"],
            Self::Rooms => [c"Apply to selected rooms", c"Select unlocked rooms first"],
        }
    }

    /// The base tool and its variant. Rooms change at once, without a tool.
    fn tool(self) -> Option<(i32, i32)> {
        match self {
            Self::Line => Some((LINE_TOOL, MOLD_LINE)),
            Self::Polyline => Some((RECT_TOOL, MOLD_PATH)),
            Self::Replace => Some((SELECT_TOOL, MOLD_REPLACE)),
            Self::Rooms => None,
        }
    }
}

/// The course that a profile fills in a room. As in the native editor, any
/// section other than a chair rail or crown stands on the floor.
fn course(profile: PlanRef) -> &'static CStr {
    COURSES
        .into_iter()
        .find(|key| profile.is(c"kind", key))
        .unwrap_or(c"base")
}

/// Replace one course and leave the other two as they are.
fn room_choices(profile: PlanRef) -> json::Owned {
    let mut choices = json::Owned::empty_object();
    for key in COURSES {
        choices.edit().set_text(key, c"keep");
    }
    choices.edit().set_text(course(profile), profile.id());
    choices
}

fn tool_options(profile: &CStr) -> json::Owned {
    let mut options = json::Owned::empty_object();
    options.edit().set_text(c"profile", profile);
    options
}

/// A section taller than the room would be stored but never drawn.
fn fits(profile: PlanRef, level: PlanRef) -> bool {
    profile.num(c"size") <= level.number(c"height", 96.)
}

/// Offer the native ways to use this molding, then start the chosen one.
/// Returns false if the row is not a molding or moldings cannot be edited.
///
/// # Safety
/// Run on the editor thread with a live plan. No borrow of the drawing,
/// library or selection may span this call, as it shows a dialog.
pub(crate) unsafe fn activate(row: Row) -> bool {
    if row.destination() != Destination::Trim
        || !editor_available()
        || unsafe { layer_locked(c"moldings".as_ptr().cast_mut()) }
    {
        return false;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return false;
    };
    let id = CString::new(row.id()).unwrap();
    // Detach the profile. Nothing below points into the shared catalog.
    let profile = unsafe { PlanRef::from_raw(scene_library().data) }
        .field(c"trim")
        .field(c"profiles")
        .find_id(&id)
        .duplicate();
    let Some(profile) = profile else {
        return false;
    };
    let rooms =
        unsafe { can_trim_rooms() && fits(profile.view(), PlanRef::from_raw(floor_data())) };
    let entries = Use::ALL
        .into_iter()
        .enumerate()
        .map(|(i, choice)| {
            let [title, hint] = choice.label();
            ListChoice::new(title, hint, i as i32, choice != Use::Rooms || rooms)
        })
        .collect();
    let prompt = ChoicePrompt::new(wide_str!("Use Molding"), entries, 0, wide_str!("Use"));
    let picked = usize::try_from(unsafe { prompt.show(null_mut()) })
        .ok()
        .and_then(|i| Use::ALL.get(i));
    // Canceling is a complete answer, not a molding that cannot be used.
    let Some(&choice) = picked else {
        return true;
    };
    if !unsafe { mark.current() } {
        return true;
    }
    if let Some((base, variant)) = choice.tool() {
        unsafe { begin_variant(base, variant, Some(tool_options(&id))) };
        return true;
    }
    let mut choices = room_choices(profile.view());
    let applied = rooms && unsafe { apply_room_moldings(choices.edit().as_mut_ptr()) };
    if applied {
        unsafe { changed(true) };
    }
    applied
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(kind: &str) -> json::Owned {
        let text = format!(r#"{{"id":"x18-test","kind":"{kind}","size":30}}"#);
        json::Owned::from_bytes(text.as_bytes()).unwrap()
    }

    #[test]
    fn inventory_has_every_molding() {
        let rows = inventory::rows().filter(|row| row.destination() == Destination::Trim);
        assert_eq!(rows.count(), 374);
    }

    #[test]
    fn other_rows_are_declined_without_a_dialog() {
        let row = inventory::rows()
            .find(|row| row.destination() != Destination::Trim)
            .unwrap();
        assert!(!unsafe { activate(row) });
    }

    #[test]
    fn a_room_keeps_its_other_courses() {
        for (kind, changed) in [
            ("base", c"base"),
            ("chair", c"chair"),
            ("crown", c"crown"),
            ("exterior", c"base"),
        ] {
            let choices = room_choices(profile(kind).view());
            for key in COURSES {
                let expected = if key == changed { c"x18-test" } else { c"keep" };
                assert_eq!(choices.view().text(key), expected, "{kind}");
            }
        }
    }

    #[test]
    fn tools_receive_the_selected_profile() {
        assert!(tool_options(c"x18-test").view().is(c"profile", c"x18-test"));
        let tools: Vec<_> = Use::ALL.into_iter().filter_map(Use::tool).collect();
        assert_eq!(
            tools,
            [
                (LINE_TOOL, MOLD_LINE),
                (RECT_TOOL, MOLD_PATH),
                (SELECT_TOOL, MOLD_REPLACE)
            ]
        );
    }

    #[test]
    fn a_section_must_fit_below_the_ceiling() {
        let profile = profile("base");
        let level = |height| {
            json::Owned::from_bytes(format!(r#"{{"height":{height}}}"#).as_bytes()).unwrap()
        };
        assert!(fits(profile.view(), level(30).view()));
        assert!(!fits(profile.view(), level(29).view()));
        assert!(fits(profile.view(), PlanRef::empty()));
    }
}
