//! Public X18 inventory keys, shared by the resource compiler and the picker.
//! The labels identify independent HomeCraft designs. No source meshes,
//! textures or executable macros are loaded by the app.
use std::borrow::Cow;

/// Keep the source spelling for preset dispatch and stable IDs. Only the
/// built-in catalog and newly placed labels use the shorter display text.
pub(crate) fn display(value: &str) -> Cow<'_, str> {
    if !value.contains('R') {
        return Cow::Borrowed(value);
    }
    let mut label = Cow::Borrowed(value);
    for brand in ["Rabbitt Design", "Rabbitts", "RABBITTS", "Rabs", "RABS"] {
        if !label.contains(brand) {
            continue;
        }
        for separator in [' ', '-'] {
            let prefix = format!("{brand}{separator}");
            if label.contains(&prefix) {
                label = Cow::Owned(label.replace(&prefix, ""));
            }
            let suffix = format!("{separator}{brand}");
            if let Some(end) = label.strip_suffix(&suffix) {
                label = Cow::Owned(end.to_owned());
            }
        }
    }
    label
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Row {
    pub index: usize,
    pub uuid: &'static str,
    pub kind: &'static str,
    pub name: &'static str,
    pub folder: &'static str,
    pub scientific: &'static str,
    pub common: &'static str,
    pub variety: &'static str,
    pub aliases: &'static str,
}

impl Row {
    pub fn id(self) -> String {
        format!("x18-{}", self.uuid)
    }

    pub fn label(self) -> Cow<'static, str> {
        display(self.name)
    }

    pub fn path(self) -> Cow<'static, str> {
        display(self.folder)
    }
}

pub(crate) fn rows() -> impl Iterator<Item = Row> {
    include_str!("../native/x18.tsv")
        .lines()
        .enumerate()
        .map(|(index, line)| {
            let mut columns = line.split('\t');
            let mut next = || columns.next().expect("Incomplete inventory row");
            let row = Row {
                index,
                uuid: next(),
                kind: next(),
                name: next(),
                folder: next(),
                scientific: columns.next().unwrap_or_default(),
                common: columns.next().unwrap_or_default(),
                variety: columns.next().unwrap_or_default(),
                aliases: columns.next().unwrap_or_default(),
            };
            assert!(columns.next().is_none());
            row
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    Object,
    Material,
    Opening,
    Trim,
    Block,
    Annotation,
    Surface,
    Preset,
}

impl Row {
    pub fn destination(self) -> Destination {
        use Destination::*;
        match self.kind {
            "Material" | "3D Cladding" | "Material Region" | "Backdrop" => Material,
            "Door Style" | "Door / Opening" | "Window" => Opening,
            "Molding" => Trim,
            "CAD Block" => Block,
            "Macro" | "Text" | "CAD Annotation" | "Marker" | "Callout" => Annotation,
            "Wall / Railing Type" | "Line Style" | "Fill Pattern" => Surface,
            "Style Palette / Tool" | "Schedule" => Preset,
            "Plant"
            | "Distribution Path"
            | "Cabinet"
            | "Furniture / Interior Object"
            | "Cabinet Door / Drawer"
            | "Fixture"
            | "Electrical"
            | "Architectural Block"
            | "Millwork"
            | "Hardware"
            | "3D Object"
            | "Object Assembly"
            | "Solid"
            | "Stair"
            | "3D Detail Object"
            | "Terrain Feature" => Object,
            kind => panic!("Unmapped inventory type {kind}"),
        }
    }
}

#[test]
fn inventory_has_unique_ids_and_known_destinations() {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    let mut kinds = HashSet::new();
    let mut totals = [0; 8];
    for row in rows() {
        for label in [row.label(), row.path()] {
            assert!(!label.trim().is_empty());
            let lower = label.to_ascii_lowercase();
            assert!(!lower.contains("rabs") && !lower.contains("rabbitt"), "{label}");
        }
        assert_eq!(seen.len(), row.index);
        assert!(seen.insert(row.uuid));
        assert!(!row.name.is_empty() && !row.folder.is_empty());
        kinds.insert(row.kind);
        totals[row.destination() as usize] += 1;
    }
    assert_eq!(seen.len(), 6792);
    assert_eq!(kinds.len(), 35);
    assert_eq!(totals, [2659, 2656, 109, 374, 358, 196, 167, 273]);
}
