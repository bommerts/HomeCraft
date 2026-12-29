//! What the plan keeps: a packed copy of the existing condition in one field,
//! and the small choices about it in another. The undo history shares a field
//! that did not change, so the copy is held once however many edits follow.
use super::classify::{Choices, State, GROUPS};
use super::quantities::subset;
use crate::*;
use std::{
    cell::RefCell,
    ffi::{CStr, CString},
    rc::Rc,
};

pub(super) const FIELD: &CStr = c"renovation";
pub(super) const BASE: &CStr = c"renovationBase";
/// Most packed text one plan may hold, and most data it may unpack to.
const PACKED_LIMIT: usize = 6 * 1024 * 1024;
const DATA_LIMIT: usize = 24 * 1024 * 1024;
const CHOICE_LIMIT: usize = 4000;

/// Settings and lists that the compared items depend on.
pub(super) const CONTEXT: [&CStr; 14] = [
    c"version",
    c"levels",
    c"settings",
    c"wallTypes",
    c"materials",
    c"customMaterials",
    c"roomTags",
    c"roomTypeEdits",
    c"foundation",
    c"gableLines",
    c"wallRegions",
    c"wallCoverings",
    c"estimateSettings",
    c"ifcProjectId",
];
/// Lists whose rows can sit on a wall.
pub(super) const HOSTED: [&CStr; 2] = [c"openings", c"wallRegions"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Off,
    Existing,
    Demolition,
    Proposed,
    Combined,
}

impl View {
    pub(super) const ALL: [Self; 5] =
        [Self::Off, Self::Existing, Self::Demolition, Self::Proposed, Self::Combined];
    pub(super) fn key(self) -> &'static CStr {
        [c"off", c"existing", c"demolition", c"proposed", c"combined"][self as usize]
    }
    pub(super) fn label(self) -> &'static str {
        ["Off", "Existing", "Demolition", "Proposed", "Combined"][self as usize]
    }
    pub(super) fn read(overlay: PlanRef<'_>) -> Self {
        let key = overlay.text(c"view");
        Self::ALL.into_iter().find(|v| v.key() == key).unwrap_or_default()
    }
    /// Whether the plan itself is drawn from the existing condition.
    pub(super) fn uses_existing(self) -> bool {
        matches!(self, Self::Existing | Self::Demolition)
    }
    pub(super) fn shows_old(self) -> bool {
        matches!(self, Self::Demolition | Self::Combined)
    }
    pub(super) fn shows_work(self) -> bool {
        matches!(self, Self::Proposed | Self::Combined)
    }
}

pub(super) fn read_choices(overlay: PlanRef<'_>) -> Choices {
    overlay
        .field(c"items")
        .children()
        .take(CHOICE_LIMIT)
        .filter_map(|row| Some((row.id().to_owned(), State::read(row.text(c"as"))?)))
        .collect()
}

/// Store or remove one choice. False when there is no room for another.
pub(super) fn set_choice(overlay: &mut json::Owned, id: &CStr, choice: Option<State>) -> bool {
    let mut root = overlay.edit();
    let mut list = root.ensure_array(c"items");
    list.retain_rows(|row| row.id() != id);
    let room = list.view().count() < CHOICE_LIMIT as i32;
    if let (Some(state), true) = (choice, room) {
        let mut row = list.append_object();
        row.set_text(c"id", id);
        row.set_text(c"as", state.key());
    }
    if list.view().count() == 0 {
        root.unset(c"items");
    }
    room || choice.is_none()
}

fn unpack_base64(text: &[u8]) -> Option<Vec<u8>> {
    let text = text.strip_suffix(b"==").or(text.strip_suffix(b"=")).unwrap_or(text);
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let (mut bits, mut count) = (0u32, 0);
    for &c in text {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6 | u32::from(value)) & 0xff_ffff;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

/// Pack the parts of a drawing that are compared. None if it is too large.
pub(super) fn pack(plan: PlanRef<'_>) -> Option<json::Owned> {
    let copy = subset(plan, |_| true);
    let data = copy.view().encode_bounded(DATA_LIMIT)?;
    let text = data_url(b"", &deflate(data.as_bytes()))?;
    if text.count_bytes() > PACKED_LIMIT {
        return None;
    }
    let mut base = json::Owned::empty_object();
    base.edit().set_number(c"size", data.as_bytes().len() as f64);
    base.edit().set_text(c"data", &text);
    Some(base)
}

fn unpack(base: PlanRef<'_>) -> Option<json::Owned> {
    let (size, data) = (base.num(c"size"), base.text(c"data").to_bytes());
    if !(2. ..=DATA_LIMIT as f64).contains(&size) || data.len() > PACKED_LIMIT {
        return None;
    }
    let bytes = crate::project_import::archive::inflate(&unpack_base64(data)?, size as usize)?;
    let saved = json::Owned::from_bytes(&bytes)?;
    // Only the known fields, whatever else the file says.
    Some(subset(saved.view(), |_| true))
}

/// The existing condition, ready to compare, draw and estimate.
pub(super) struct Existing {
    /// As it was saved.
    pub(super) saved: json::Owned,
    /// Checked and updated the same way as a plan that is opened.
    pub(super) plan: json::Owned,
}

impl Existing {
    /// # Safety
    /// Run on the editor thread with the catalog available.
    unsafe fn read(base: PlanRef<'_>) -> Option<Self> {
        let saved = unpack(base)?;
        let copy = saved.view().duplicate()?;
        // SAFETY: the copy is detached, and the caller provides the catalog.
        let doc = unsafe { PreviewDocument::load(copy) }?;
        let plan = doc.drawing().duplicate()?;
        Some(Self { saved, plan })
    }
}

type Kept = (CString, Option<Rc<Existing>>);

thread_local! {
    /// Only the last one read. Its text shows whether it is still current.
    static EXISTING: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

/// The existing condition of a plan, or None if it has none that can be read.
///
/// # Safety
/// Run on the editor thread with the catalog available.
pub(super) unsafe fn existing(plan: PlanRef<'_>) -> Option<Rc<Existing>> {
    let base = plan.field(BASE);
    let text = base.text(c"data");
    if text.is_empty() {
        return None;
    }
    let known = EXISTING.with_borrow(|kept| {
        let (old, value) = kept.as_ref()?;
        (old.as_c_str() == text).then(|| value.clone())
    });
    if let Some(known) = known {
        return known;
    }
    // SAFETY: the caller vouches for the thread and the catalog.
    let value = unsafe { Existing::read(base) }.map(Rc::new);
    EXISTING.set(Some((text.to_owned(), value.clone())));
    value
}

pub(super) fn forget() {
    EXISTING.set(None);
}

/// Give the floors of an imported drawing the IDs of the same floors in the
/// open one, by ID, then name, then height. Returns how many had no match.
pub(super) fn match_floors(existing: &mut json::Owned, open: PlanRef<'_>) -> usize {
    let here = open.field(c"levels");
    let mut taken: Vec<CString> = vec![];
    let mut renamed: Vec<(CString, Option<CString>)> = vec![];
    let floors: Vec<_> = existing.view().field(c"levels").children().take(1000).collect();
    let rules: [fn(PlanRef<'_>, PlanRef<'_>) -> bool; 3] = [
        |a, b| a.id() == b.id(),
        |a, b| {
            !a.text(c"name").is_empty()
                && a.text(c"name").to_bytes().eq_ignore_ascii_case(b.text(c"name").to_bytes())
        },
        |a, b| (a.num(c"elevation") - b.num(c"elevation")).abs() <= 1.,
    ];
    let mut found: Vec<Option<CString>> = vec![None; floors.len()];
    for same in rules {
        for (floor, found) in floors.iter().zip(&mut found) {
            if found.is_none() {
                let free = |l: &PlanRef<'_>| !taken.iter().any(|t| t.as_c_str() == l.id());
                let level = here.children().find(|l| free(l) && same(*floor, *l));
                *found = level.map(|l| l.id().to_owned());
                taken.extend(found.clone());
            }
        }
    }
    for (floor, found) in floors.iter().zip(found) {
        renamed.push((floor.id().to_owned(), found));
    }
    let missing = renamed.iter().filter(|(_, new)| new.is_none()).count();
    // A floor without a match must not end up with the ID of another one.
    let target = |id: &CStr| -> Option<CString> {
        let (index, (_, new)) =
            renamed.iter().enumerate().find(|(_, (old, _))| old.as_c_str() == id)?;
        let other = || CString::new(format!("asbuilt-floor-{index}")).unwrap_or_default();
        Some(new.clone().unwrap_or_else(other)).filter(|new| new.as_c_str() != id)
    };
    if renamed.iter().all(|(old, _)| target(old).is_none()) {
        return missing;
    }
    let mut root = existing.edit();
    let mut levels = root.field(c"levels");
    for i in 0..levels.view().count() {
        if let Some(id) = target(levels.view().at(i).id()) {
            levels.at(i).set_text(c"id", &id);
        }
    }
    let lists = GROUPS.iter().map(|(key, _)| *key).chain([c"roomTags", c"gableLines", c"wallRegions"]);
    for list in lists {
        let mut rows = root.field(list);
        for i in 0..rows.view().count() {
            let mut row = rows.at(i);
            for key in [c"levelId", c"toLevelId", c"baseLevelId", c"topLevelId"] {
                if let Some(id) = target(row.view().text(key)) {
                    row.set_text(key, &id);
                }
            }
        }
    }
    missing
}
