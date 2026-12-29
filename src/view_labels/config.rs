//! Which objects get labels in each kind of view, and what the labels say.
//! The plan stores only what differs from the starting choices.
use super::*;
use crate::smart_macros::View;
use std::ffi::{CStr, CString};

/// Where the plan keeps the choices, inside its settings.
pub(super) const FIELD: &CStr = c"viewLabels";
/// Longest template, in bytes.
pub(crate) const MAX_TEMPLATE: usize = 2048;
/// Text height in inches of the building, like other plan text.
pub(super) const USUAL_SIZE: f64 = 5.;
const SIZES: std::ops::RangeInclusive<f64> = 1.0..=96.0;

/// The kinds of object that can have labels, in the order of the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Walls,
    Doors,
    Windows,
    Openings,
    Rooms,
    Roofs,
    Floors,
    Slabs,
    Cabinets,
    Objects,
    Stairs,
    Beams,
}

/// A name and a template the dialog offers.
pub(super) type Start = (&'static str, &'static str);

pub(super) struct ClassInfo {
    pub(super) class: Class,
    key: &'static CStr,
    pub(super) title: &'static str,
    /// Finishes "This plan has no ... yet."
    pub(super) none: &'static str,
    /// Starting templates for the plan, an elevation and a section. None if
    /// the object is not labeled in that view.
    usual: [Option<&'static str>; 3],
    /// Other templates to choose from.
    more: &'static [Start],
}

const SIZE_AND_TYPE: &str = r##"join(compact([size, try(type, "")]), "\n")"##;
const ROUGH: &str = r##""RO #{rough_opening}\nHDR (#{header_count}) #{header}""##;
const TYPE_AND_THICKNESS: &str = r##"join(compact([type, thickness]), "\n")"##;
const OUTSIDE: &str = "try(layer(1).material, type)";
const RAFTERS: &str =
    r##"trusses ? "Trusses at #{framing_spacing} O.C." : "Rafters #{framing}""##;
const NAME: &str = "name";
const OPENING_STARTS: &[Start] = &[
    ("Size and type", SIZE_AND_TYPE),
    ("Rough opening and header", ROUGH),
    ("Size only", "size"),
    ("Schedule mark", "mark"),
    ("Sill and head height", r##""Sill #{sill}\nHead #{head}""##),
    ("Head height", r##""Head #{head}""##),
];

pub(super) const CLASSES: [ClassInfo; 12] = [
    ClassInfo {
        class: Class::Walls,
        key: c"walls",
        title: "Walls",
        none: "walls",
        usual: [
            Some(TYPE_AND_THICKNESS),
            Some(OUTSIDE),
            Some(r##"join(compact([type, thickness, try(framing, "")]), "\n")"##),
        ],
        more: &[
            ("Type and thickness", TYPE_AND_THICKNESS),
            ("Outside material", OUTSIDE),
            ("All layers", r##"join(layers, "\n")"##),
            ("Framing", r##"try(framing, "")"##),
            ("Height", r##""Height #{height}""##),
        ],
    },
    ClassInfo {
        class: Class::Doors,
        key: c"doors",
        title: "Doors",
        none: "doors",
        usual: [Some(ROUGH), Some(SIZE_AND_TYPE), Some(r##""Head #{head}""##)],
        more: OPENING_STARTS,
    },
    ClassInfo {
        class: Class::Windows,
        key: c"windows",
        title: "Windows",
        none: "windows",
        usual: [
            Some(ROUGH),
            Some(SIZE_AND_TYPE),
            Some(r##""Sill #{sill}\nHead #{head}""##),
        ],
        more: OPENING_STARTS,
    },
    ClassInfo {
        class: Class::Openings,
        key: c"openings",
        title: "Wall Openings",
        none: "wall openings",
        usual: [Some(ROUGH), Some("size"), Some(r##""Head #{head}""##)],
        more: OPENING_STARTS,
    },
    ClassInfo {
        class: Class::Rooms,
        key: c"rooms",
        title: "Rooms",
        none: "rooms",
        usual: [
            Some(r##""Ceiling #{ceiling_height}""##),
            None,
            Some(r##""#{name}\nCeiling #{ceiling_height}""##),
        ],
        more: &[
            ("Name and ceiling", r##""#{name}\nCeiling #{ceiling_height}""##),
            ("Ceiling height", r##""Ceiling #{ceiling_height}""##),
            ("Name and area", r##""#{name}\n#{area}""##),
            (
                "Finishes",
                r##"join(compact([try(floor_finish, ""), try(wall_finish, ""), try(ceiling_finish, "")]), "\n")"##,
            ),
        ],
    },
    ClassInfo {
        class: Class::Roofs,
        key: c"roofs",
        title: "Roof Planes",
        none: "roof planes",
        usual: [
            Some(RAFTERS),
            Some(r##""Roof #{pitch}:12""##),
            Some(r##""Roof #{pitch}:12\n#{trusses ? "Trusses" : "Rafters #{framing}"}""##),
        ],
        more: &[
            ("Framing", RAFTERS),
            ("Pitch", r##""Roof #{pitch}:12""##),
            ("Area", r##""Roof #{area}""##),
        ],
    },
    ClassInfo {
        class: Class::Floors,
        key: c"floors",
        title: "Floors",
        none: "floors",
        usual: [
            None,
            Some(r##""#{name}\n#{elevation}""##),
            Some(r##""#{name}\n#{elevation}""##),
        ],
        more: &[
            ("Name and elevation", r##""#{name}\n#{elevation}""##),
            ("Name only", NAME),
            ("Name and framing", r##""#{name}\nFloor #{floor_framing}""##),
        ],
    },
    ClassInfo {
        class: Class::Slabs,
        key: c"slabs",
        title: "Slabs",
        none: "slabs",
        usual: [
            Some(r##""#{thickness} slab""##),
            None,
            Some(r##""#{thickness} slab""##),
        ],
        more: &[
            ("Thickness", r##""#{thickness} slab""##),
            ("Thickness and area", r##""#{thickness} slab\n#{area}""##),
        ],
    },
    ClassInfo {
        class: Class::Cabinets,
        key: c"cabinets",
        title: "Cabinets",
        none: "cabinets",
        usual: [
            Some("size"),
            Some(r##""#{width} x #{height}""##),
            Some(r##""#{width} x #{height}""##),
        ],
        more: OBJECT_STARTS,
    },
    ClassInfo {
        class: Class::Objects,
        key: c"objects",
        title: "Other Objects",
        none: "other objects",
        usual: [Some(NAME), Some(NAME), Some(NAME)],
        more: OBJECT_STARTS,
    },
    ClassInfo {
        class: Class::Stairs,
        key: c"stairs",
        title: "Stairs",
        none: "stairs",
        usual: [
            Some(r##""#{width} wide""##),
            None,
            Some(r##""Stairs\n#{width} wide""##),
        ],
        more: &[
            ("Width", r##""#{width} wide""##),
            ("Name and width", r##""Stairs\n#{width} wide""##),
        ],
    },
    ClassInfo {
        class: Class::Beams,
        key: c"beams",
        title: "Beams",
        none: "beams",
        usual: [Some(r##""#{length} long""##), None, Some("size")],
        more: &[
            ("Size", "size"),
            ("Length", r##""#{length} long""##),
            ("Size and length", r##""#{size}\n#{length} long""##),
        ],
    },
];

const OBJECT_STARTS: &[Start] = &[
    ("Name", NAME),
    ("Size", "size"),
    ("Width and height", r##""#{width} x #{height}""##),
    ("Name and size", r##""#{name}\n#{size}""##),
];

/// Rows among the walls that are not walls: the line between two rooms and
/// the footing under a slab.
pub(super) fn is_mark(wall: PlanRef<'_>) -> bool {
    wall.is(c"kind", c"divider") || wall.is(c"kind", c"slab-footing")
}

impl ClassInfo {
    pub(super) fn usual(&self, view: View) -> Option<&'static str> {
        self.usual[view as usize]
    }

    pub(super) fn starts(&self) -> &'static [Start] {
        self.more
    }

    pub(super) fn group(&self) -> &'static CStr {
        match self.class {
            Class::Walls => c"walls",
            Class::Doors | Class::Windows | Class::Openings => c"openings",
            Class::Rooms => c"roomTags",
            Class::Roofs => c"roofPlanes",
            Class::Floors => c"levels",
            Class::Slabs => c"slabs",
            Class::Cabinets | Class::Objects => c"objects",
            Class::Stairs => c"stairs",
            Class::Beams => c"beams",
        }
    }

    /// Whether a row of this group belongs to the class.
    pub(super) fn holds(&self, lib: PlanRef<'_>, row: PlanRef<'_>) -> bool {
        let cabinet = || {
            let category = catalog_definition(lib, row).text(c"category").to_bytes();
            category == b"Cabinets" || category.starts_with(b"Cabinets/")
        };
        match self.class {
            Class::Walls => !is_mark(row),
            Class::Doors => row.is(c"kind", c"door"),
            Class::Windows => row.is(c"kind", c"window"),
            Class::Openings => !row.is(c"kind", c"door") && !row.is(c"kind", c"window"),
            Class::Slabs => !row.flag(c"hole") && row.field(c"pts").count() >= 3,
            Class::Cabinets => cabinet(),
            Class::Objects => !cabinet(),
            _ => true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Choice {
    pub(super) on: bool,
    pub(super) text: String,
}

/// The choices for one kind of view.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Style {
    pub(super) size: f64,
    pub(super) rows: [Choice; CLASSES.len()],
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Config {
    pub(super) views: [Style; 3],
}

impl Style {
    /// Read untrusted choices. Anything odd falls back to the usual one.
    pub(super) fn read(settings: PlanRef<'_>, view: View) -> Self {
        let stored = settings.field(FIELD).field(name_of(view));
        let size = stored.number(c"size", USUAL_SIZE);
        Self {
            size: if SIZES.contains(&size) { size } else { USUAL_SIZE },
            rows: std::array::from_fn(|i| {
                let info = &CLASSES[i];
                let Some(usual) = info.usual(view) else {
                    return Choice::default();
                };
                let row = stored.field(info.key);
                let text = row.text(c"text").to_str().unwrap_or_default().trim();
                let valid = !text.is_empty() && text.len() <= MAX_TEMPLATE;
                Choice {
                    on: row.flag(c"on"),
                    text: if valid { text } else { usual }.to_owned(),
                }
            }),
        }
    }

    pub(super) fn any(&self) -> bool {
        self.rows.iter().any(|row| row.on)
    }

    fn write(&self, mut target: PlanEdit<'_>, view: View) {
        if self.size != USUAL_SIZE {
            target.set_number(c"size", self.size);
        }
        for (info, choice) in CLASSES.iter().zip(&self.rows) {
            let Some(usual) = info.usual(view) else {
                continue;
            };
            let own = choice.text != usual;
            if !choice.on && !own {
                continue;
            }
            target.replace_object(info.key);
            let mut row = target.field(info.key);
            if choice.on {
                row.set_flag(c"on", true);
            }
            if own {
                let text = CString::new(choice.text.as_str()).unwrap_or_default();
                row.set_text(c"text", &text);
            }
        }
    }
}

pub(super) fn name_of(view: View) -> &'static CStr {
    match view {
        View::Plan => c"plan",
        View::Elevation => c"elevation",
        View::Section => c"section",
    }
}

pub(super) fn valid_size(size: f64) -> bool {
    SIZES.contains(&size)
}

impl Config {
    pub(super) fn read(settings: PlanRef<'_>) -> Self {
        Self {
            views: View::ALL.map(|view| Style::read(settings, view)),
        }
    }

    /// Store only what differs, so a plan without labels stays as it was.
    pub(super) fn write(&self, mut settings: PlanEdit<'_>) {
        let mut stored = json::Owned::empty_object();
        for (view, style) in View::ALL.into_iter().zip(&self.views) {
            let mut part = json::Owned::empty_object();
            style.write(part.edit(), view);
            if part.view().count() != 0 {
                stored.edit().replace(name_of(view), part);
            }
        }
        if stored.view().count() != 0 {
            settings.replace(FIELD, stored);
        } else if settings.view().has(FIELD) {
            settings.unset(FIELD);
        }
    }
}

/// Templates that an edit of the text macros can change.
pub(crate) fn label_templates(plan: PlanRef<'_>) -> impl Iterator<Item = PlanRef<'_>> {
    let stored = plan.settings().field(FIELD);
    View::ALL
        .into_iter()
        .flat_map(move |view| CLASSES.iter().map(move |info| (view, info)))
        .map(move |(view, info)| stored.field(name_of(view)).field(info.key))
}

/// Replace the templates that differ, in the order of `label_templates`.
pub(crate) fn set_label_templates<'t>(
    mut plan: PlanEdit<'_>,
    mut texts: impl Iterator<Item = &'t CStr>,
) {
    let mut settings = plan.field(c"settings");
    let mut stored = settings.field(FIELD);
    for view in View::ALL {
        let mut part = stored.field(name_of(view));
        for info in &CLASSES {
            let Some(text) = texts.next() else {
                return;
            };
            let old = part.view().field(info.key).text(c"text");
            if !text.is_empty() && !old.is_empty() && old != text {
                part.field(info.key).set_text(c"text", text);
            }
        }
    }
}

/// Clean the choices of a file that was just opened. Unknown fields, long
/// text and choices that match the usual ones are not kept.
pub(crate) fn normalize_view_labels(mut plan: PlanEdit<'_>) {
    if !plan.view().settings().has(FIELD) {
        return;
    }
    let config = Config::read(plan.view().settings());
    config.write(plan.field(c"settings"));
}
