//! Import, export and personal storage of one reusable CAD definition at a time.
//! Personal copies are snapshots. Linked instances always belong to the plan.
use super::*;
use crate::dxf::DecodedDxf;
use std::{cell::Cell, rc::Rc};

const PACK_LIMIT: usize = 16 * 1024 * 1024;
const LIBRARY_LIMIT: usize = 32 * 1024 * 1024;
const MAX_SAVED: i32 = 512;
const FILE_KIND: &CStr = c"HomeCraft detail";
const LIBRARY_KIND: &CStr = c"HomeCraft detail library";
pub(crate) type DetailResult<T> = Result<T, &'static str>;

pub(crate) fn definition(pack: PlanRef<'_>) -> PlanRef<'_> {
    pack.field(c"cadBlockDefs").at(0)
}

pub(crate) fn checked_pack(pack: PlanRef<'_>) -> bool {
    let def = definition(pack);
    pack.is(c"format", FILE_KIND)
        && pack.num(c"version") == 1.
        && pack.field(c"cadBlockDefs").kind() == ARRAY
        && pack.field(c"cadBlockDefs").count() == 1
        && !def.id().is_empty()
        && !def.text(c"name").is_empty()
        && pack.settings().kind() == OBJECT
        && matches!(macro_list(pack).kind(), NIL | ARRAY)
        && macro_list(pack).count() <= MACRO_LIMIT
        && [c"textures", c"customMaterials", c"userLayers"]
            .iter()
            .all(|k| matches!(pack.field(k).kind(), NIL | ARRAY))
        && matches!(pack.settings().field(c"textStyles").kind(), NIL | ARRAY)
        && usable_detail(def)
}

/// Use the same dependency expansion as cross-plan transfer. Do not save
/// unrelated sheets, plans, text styles, layers, macros or temporary blocks.
pub(crate) fn package(library: PlanRef<'_>, source: PlanRef<'_>, index: i32) -> DetailResult<json::Owned> {
    let mut target = json::Owned::empty_object();
    target.edit().replace_object(c"settings");
    let transfer = Transfer::prepare(library, source, target.view(), &[index], &[])?;
    let mut pack = transfer.clip;
    let mut edit = pack.edit();
    edit.unset(c"instance");
    edit.unset(c"cadBlocks");
    edit.set_text(c"format", FILE_KIND);
    edit.set_number(c"version", 1.);
    edit.field(c"settings")
        .replace(c"textMacros", transfer.macros);
    let def = definition(edit.view());
    let mut layers = HashSet::new();
    let mut styles = HashSet::new();
    for kind in [c"shapes", c"texts"] {
        for member in def.field(kind).children() {
            if let Some(layer) = user_layer(source, member.text(c"layer")) {
                layers.insert(layer.id().to_owned());
            }
            if kind == c"texts" {
                styles.insert(member.text(c"style").to_owned());
            }
        }
    }
    edit.field(c"userLayers")
        .retain_rows(|l| layers.contains(l.id()));
    edit.field(c"settings")
        .field(c"textStyles")
        .retain_rows(|s| styles.contains(s.id()));
    if !checked_pack(pack.view()) {
        return Err("This detail is empty or cannot be saved.");
    }
    if pack.view().encode_bounded(PACK_LIMIT).is_none() {
        return Err(
            "A single detail can use up to 16 MB. Reduce the number or size of its images.",
        );
    }
    Ok(pack)
}

fn library_path() -> Option<DrawingPath> {
    let settings = ProfileFile::Settings.path();
    let path = wide_content(&settings);
    let end = path.iter().rposition(|&c| c == 92 || c == 47)?;
    let mut result = path[..=end].to_vec();
    result.extend("HomeCraft-details.json".encode_utf16());
    DrawingPath::new(&result)
}

struct Personal {
    data: json::Owned,
    original: Option<u64>,
}

impl Personal {
    fn empty() -> Self {
        let mut data = json::Owned::empty_object();
        data.edit().set_text(c"format", LIBRARY_KIND);
        data.edit().set_number(c"version", 1.);
        data.edit().replace(c"details", json::Owned::empty_array());
        Self {
            data,
            original: None,
        }
    }
    fn rows(&self) -> PlanRef<'_> {
        self.data.view().field(c"details")
    }

    fn load_at(path: &DrawingPath) -> DetailResult<Self> {
        if !path.exists() {
            return Ok(Self::empty());
        }
        let data = read_bounded_json(path.units(), LIBRARY_LIMIT).ok_or(
            "Cannot read My Details. The file may be damaged or larger than 32 MB. It was left untouched.",
        )?;
        let rows = data.view().field(c"details");
        if !data.view().is(c"format", LIBRARY_KIND)
            || data.view().num(c"version") != 1.
            || rows.kind() != ARRAY
            || rows.count() > MAX_SAVED
            || !rows.children().all(checked_pack)
        {
            return Err("My Details contains invalid or newer data. It was left untouched.");
        }
        let original = Some(data.view().stamp(0));
        Ok(Self { data, original })
    }
    fn load() -> DetailResult<Self> {
        Self::load_at(&library_path().ok_or("My Details needs a writable HomeCraft profile.")?)
    }

    fn save_at(&self, path: &DrawingPath) -> DetailResult<()> {
        let now = Self::load_at(path)?;
        if self.original != now.original {
            return Err("My Details changed in another window. Reopen it before saving.");
        }
        if !save_json(path.units(), self.data.view(), LIBRARY_LIMIT) {
            return Err(
                "Cannot save My Details. Check the profile folder and the 32 MB library limit.",
            );
        }
        Ok(())
    }

    fn save(&self) -> DetailResult<()> {
        self.save_at(&library_path().ok_or("My Details needs a writable HomeCraft profile.")?)
    }

    fn index(&self, name: &CStr) -> Option<i32> {
        let needle = name.to_string_lossy().to_lowercase();
        (0..self.rows().count()).find(|&i| {
            detail_name(definition(self.rows().at(i)))
                .to_string_lossy()
                .to_lowercase()
                == needle
        })
    }

    fn store(&mut self, pack: json::Owned) -> DetailResult<()> {
        if !checked_pack(pack.view()) {
            return Err("Cannot store this detail.");
        }
        let name = detail_name(definition(pack.view()));
        if let Some(i) = self.index(&name) {
            self.data.edit().field(c"details").exchange(i, pack);
        } else if self.rows().count() >= MAX_SAVED {
            return Err("My Details can hold 512 entries. Remove an unused detail first.");
        } else {
            self.data.edit().field(c"details").append_owned(pack);
        }
        Ok(())
    }
}

unsafe fn confirm(message: &str) -> bool {
    let mut text = wide_text(message);
    unsafe {
        native_prompt(
            app().main.get(),
            text.as_mut_ptr(),
            wide_ptr!("Detail Browser"),
            4 | 32 | 256,
        ) == 6
    }
}

unsafe fn active_package(index: i32) -> DetailResult<json::Owned> {
    unsafe {
        package(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            index,
        )
    }
}

pub(crate) unsafe fn save_personal(index: i32) -> DetailResult<()> {
    let pack = unsafe { active_package(index) }?;
    let name = detail_name(definition(pack.view()));
    let mut personal = Personal::load()?;
    if personal.index(&name).is_some()
        && !unsafe {
            confirm(&format!(
                "Replace '{}' in My Details? Copies in existing projects will stay as they are.",
                name.to_string_lossy()
            ))
        }
    {
        return Ok(());
    }
    personal.store(pack)?;
    personal.save()
}

unsafe fn export_pack(pack: PlanRef<'_>) -> DetailResult<()> {
    let rows = vec![
        ListChoice::new(
            c"HomeCraft detail (.hcdetail)",
            c"Reusable detail with its notes, text designations, styles and images.",
            0,
            true,
        ),
        ListChoice::new(
            c"CAD drawing (.dxf)",
            c"Full-size 2D CAD in inches. Notes become text. Pictures and live links are not included.",
            1,
            true,
        ),
    ];
    let ask = ChoicePrompt::new(wide_str!("Export Detail"), rows, 0, wide_str!("Continue"));
    let (extension, filter) = match unsafe { ask.show(null_mut()) } {
        0 => ("hcdetail", "HomeCraft Detail (*.hcdetail)\0*.hcdetail\0"),
        1 => ("dxf", "AutoCAD DXF (*.dxf)\0*.dxf\0"),
        _ => return Ok(()),
    };
    let suffix = format!(".{extension}");
    let suggested = export_name(
        &DrawingPath::current(&app()),
        &detail_name(definition(pack)),
        c"",
        &suffix.encode_utf16().collect::<Vec<_>>(),
    )
    .ok_or("Cannot make a file name for this detail.")?;
    let Some(path) = (unsafe { choose_file(suggested.units(), true, extension, filter) }) else {
        return Ok(());
    };
    if !path.has_extension(&suffix) || path.same_file_name(&DrawingPath::current(&app())) {
        return Err("Choose a new file with the selected detail format.");
    }
    let ok = if extension == "dxf" {
        unsafe { write_detail_dxf(&path, pack) }
    } else {
        save_json(path.units(), pack, PACK_LIMIT)
    };
    if !ok {
        return Err("Could not write the detail. Check the destination folder and file size.");
    }
    Ok(())
}

pub(crate) unsafe fn export_index(index: i32) -> DetailResult<()> {
    let pack = unsafe { active_package(index) }?;
    unsafe { export_pack(pack.view()) }
}

unsafe fn export_command() -> DetailResult<()> {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return Ok(());
    };
    let rows = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cadBlockDefs")
        .children()
        .enumerate()
        .map(|(i, def)| {
            ListChoice::new(
                &detail_name(def),
                c"Save this project detail to a file.",
                i as i32,
                usable_detail(def),
            )
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return Err("This plan has no details. Use CAD Detail Management to create one first.");
    }
    let prompt = ChoicePrompt::new(
        wide_str!("Choose Detail to Export"),
        rows,
        0,
        wide_str!("Export..."),
    );
    let index = unsafe { prompt.show(null_mut()) };
    if index >= 0 && unsafe { mark.current() } {
        unsafe { export_index(index) }?;
    }
    Ok(())
}

fn file_title(path: &DrawingPath) -> CString {
    let leaf = String::from_utf16_lossy(path_leaf(path.units()));
    let stem = leaf.rsplit_once('.').map_or(leaf.as_str(), |pair| pair.0);
    owned_text(if stem.trim().is_empty() {
        "Imported detail"
    } else {
        stem.trim()
    })
}

unsafe fn read_dxf_detail(path: &DrawingPath) -> DetailResult<Option<json::Owned>> {
    let file = DecodedDxf::read(path.units())
        .ok_or("Cannot decode this DXF. Choose an ASCII DXF drawing.")?;
    let guess = crate::dxf::guess_unit(&file.header);
    let mut selected = 0;
    let rows = crate::dxf::dxf_units
        .iter()
        .enumerate()
        .map(|(i, unit)| {
            if unit.code == guess.code {
                selected = i as i32;
            }
            let label = [
                c"Inches",
                c"Feet",
                c"Millimeters",
                c"Centimeters",
                c"Meters",
                c"Yards",
            ][i];
            let hint = owned_text(format!(
                "{}{} entities, {} skipped. Check the units before importing.",
                if unit.code == guess.code {
                    "Suggested. "
                } else {
                    ""
                },
                file.shapes.len(),
                file.header.skipped
            ));
            ListChoice::new(label, &hint, i as i32, true)
        })
        .collect();
    let choose = ChoicePrompt::new(
        wide_str!("DXF Detail Units"),
        rows,
        selected,
        wide_str!("Import"),
    );
    let Some(unit) = crate::dxf::dxf_units.get(unsafe { choose.show(null_mut()) } as usize) else {
        return Ok(None);
    };
    let mut drawing = crate::dxf_model::detail_source(&file, unit.id.text())
        .ok_or("No editable detail was found. Check the DXF file and its size.")?;
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    crate::blocks::collect_detail(lib, drawing.edit(), 0, &file_title(path), true)
        .ok_or("Use a DXF with up to 4,096 CAD shapes and text notes.")?;
    Ok(Some(drawing))
}

#[cfg(test)]
pub(crate) fn check_detail_transfer(library: PlanRef, source: PlanRef) {
    with_test_editor(|| {
        let mut dest = library
            .field(c"templates")
            .at(0)
            .field(c"plan")
            .duplicate()
            .unwrap();
        let editor = app();
        let doc = Document {
            plan: dest.as_mut_ptr(),
            instance: 7,
            ..editor.doc.get()
        };
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let initial = dest.view().field(c"cadBlockDefs").count();
        let all: Vec<_> = (0..source.field(c"cadBlockDefs").count()).collect();
        let ready = Transfer::prepare(library, source, dest.view(), &all, &[]).unwrap();
        let added = ready.details as i32;
        assert!(added > 0 && unsafe { ready.apply() });
        unsafe { normalize_cad(dest.as_mut_ptr()) };
        assert_eq!(dest.view().field(c"cadBlockDefs").count(), initial + added);
        eprintln!("Converted {added} details transferred and retained");
    });
}

unsafe fn read_plan_detail(path: &DrawingPath) -> DetailResult<Option<json::Owned>> {
    let source = if path.has_extension(".caproj") {
        let Some(bytes) = (unsafe { crate::binary_plan::project_choice(path) }) else {
            return Ok(None);
        };
        crate::binary_plan::detail_bytes(&bytes)
    } else {
        crate::binary_plan::read_detail_source(path.units())
    };
    let mut drawing = match source {
        Ok(drawing) => drawing,
        Err(reason) => {
            unsafe { tell(&String::from_utf16_lossy(wide_content(reason))) };
            return Ok(None);
        }
    };
    let levels = drawing.view().field(c"levels");
    let mut counts = HashMap::<CString, (usize, usize)>::new();
    for key in [c"cadShapes", c"annotations"] {
        for member in drawing.view().field(key).children() {
            let entry = counts
                .entry(member.text(c"levelId").to_owned())
                .or_default();
            if key == c"cadShapes" {
                entry.0 += 1;
            } else if member.is(c"kind", c"text") {
                entry.1 += 1;
            }
        }
    }
    let mut rows = vec![];
    let mut views = vec![];
    for (i, floor) in levels.children().enumerate() {
        let Some(&(shapes, notes)) = counts.get(floor.id()) else {
            continue;
        };
        if shapes + notes == 0 {
            continue;
        }
        if floor.flag(c"detailView") && shapes + notes <= 4096 {
            views.push((i as i32, floor.text(c"name").to_owned()));
        }
        let hint = owned_text(format!(
            "{shapes} CAD shapes and {notes} text notes. {}",
            if shapes + notes > 4096 {
                "More than 4,096 items."
            } else {
                "Other plan objects are omitted."
            }
        ));
        rows.push(ListChoice::new(
            floor.text(c"name"),
            &hint,
            i as i32,
            shapes + notes <= 4096,
        ));
    }
    if rows.is_empty() {
        return Err("No supported CAD shapes or text notes were found. Export the detail as DXF and import that file.");
    }
    if views.len() > 1 {
        rows.insert(
            0,
            ListChoice::new(
                c"All named detail views",
                c"Review the details together or choose one in the next step.",
                levels.count(),
                true,
            ),
        );
    }
    let choose = ChoicePrompt::new(
        wide_str!("Import Floor CAD and Text as a Detail"),
        rows,
        0,
        wide_str!("Review"),
    );
    let floor = unsafe { choose.show(null_mut()) };
    if floor < 0 {
        return Ok(None);
    }
    if floor == levels.count() {
        let lib = unsafe { PlanRef::from_raw(scene_library().data) };
        for (i, name) in views {
            crate::blocks::collect_detail(lib, drawing.edit(), i, &name, false)
                .ok_or("A detail view could not be converted. Choose one view instead.")?;
        }
        return Ok(Some(drawing));
    }
    let name = if levels.at(floor).flag(c"detailView") {
        levels.at(floor).text(c"name").to_owned()
    } else {
        owned_text(format!(
            "{} - {}",
            file_title(path).to_string_lossy(),
            levels.at(floor).text(c"name").to_string_lossy()
        ))
    };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    crate::blocks::collect_detail(lib, drawing.edit(), floor, &name, false)
        .ok_or("This floor could not be converted into a detail.")?;
    Ok(Some(drawing))
}

unsafe fn import_command() -> DetailResult<()> {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return Ok(());
    };
    let filter = concat!(
        "Details and plans (*.hcdetail, *.dxf, *.house, *.plan, *.caproj)\0*.hcdetail;*.dxf;*.house;*.plan;*.caproj\0",
        "HomeCraft Detail (*.hcdetail)\0*.hcdetail\0AutoCAD DXF (*.dxf)\0*.dxf\0",
        "HomeCraft Plan (*.house)\0*.house\0Plan and project details (*.plan, *.caproj)\0*.plan;*.caproj\0"
    );
    let Some(path) = (unsafe { choose_file(&[], false, "hcdetail", filter) }) else {
        return Ok(());
    };
    if !unsafe { mark.current() } {
        return Ok(());
    }
    let source = if path.has_extension(".hcdetail") {
        read_bounded_json(path.units(), PACK_LIMIT)
            .filter(|data| checked_pack(data.view()))
            .ok_or("Choose a valid HomeCraft detail file up to 16 MB.")?
    } else if path.has_extension(".house") {
        let data = read_json_file(path.units()).ok_or("This HomeCraft plan could not be read.")?;
        check_source(data.view())?;
        data
    } else if path.has_extension(".dxf") {
        let Some(data) = (unsafe { read_dxf_detail(&path) })? else {
            return Ok(());
        };
        data
    } else if path.has_extension(".plan") || path.has_extension(".caproj") {
        let Some(data) = (unsafe { read_plan_detail(&path) })? else {
            return Ok(());
        };
        data
    } else {
        return Err("Choose a .hcdetail, .house, .plan, .caproj or DXF file.");
    };
    if !unsafe { mark.current() } {
        return Ok(());
    }
    let defs = source.view().field(c"cadBlockDefs");
    if defs.count() == 0 {
        return Err("This file contains no reusable CAD details.");
    }
    let mut selection = vec![0];
    if defs.count() > 1 {
        let mut rows = vec![ListChoice::new(
            c"All details",
            c"Import up to 512 details in one step.",
            0,
            defs.count() <= TRANSFER_LIMIT as i32,
        )];
        for (i, def) in defs.children().enumerate() {
            rows.push(ListChoice::new(
                &detail_name(def),
                c"Include the notes and resources used by this detail.",
                i as i32 + 1,
                usable_detail(def),
            ));
        }
        let ask = ChoicePrompt::new(wide_str!("Import Details"), rows, 0, wide_str!("Review"));
        match unsafe { ask.show(null_mut()) } {
            i if i < 0 => return Ok(()),
            0 => selection = (0..defs.count()).collect(),
            i => selection = vec![i - 1],
        }
    }
    if !unsafe { mark.current() } {
        return Ok(());
    }
    let transfer = unsafe {
        Transfer::prepare(
            PlanRef::from_raw(scene_library().data),
            source.view(),
            PlanRef::from_raw(plan()),
            &selection,
            &[],
        )
    }?;
    if transfer.is_empty() {
        return Err("These details are already in the plan.");
    }
    let mut prompt = transfer.summary();
    if selection.len() == 1 {
        let name = detail_name(defs.at(selection[0]));
        prompt = format!("{}\n\n{prompt}", name.to_string_lossy());
    }
    if path.has_extension(".plan") || path.has_extension(".caproj") {
        prompt.push_str(
            "\n\nOnly supported CAD shapes and text notes in the selected floor or view are included. \
             Check the result against the original.",
        );
    }
    if !unsafe { confirm(&prompt) } || !unsafe { mark.current() } {
        return Ok(());
    }
    let applied = unsafe { transfer.apply() };
    if !unsafe { publish(c"Import details", applied) } {
        return Err("HomeCraft could not import these details. No changes were saved.");
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Plan,
    Personal,
}

#[derive(Clone)]
struct Entry {
    origin: Origin,
    index: i32,
    key: CString,
    name: CString,
    stamp: u64,
}

impl Entry {
    fn read(origin: Origin, index: i32, def: PlanRef<'_>) -> Option<Self> {
        if def.id().is_empty() || !usable_detail(def) {
            return None;
        }
        Some(Self {
            origin,
            index,
            key: def.id().to_owned(),
            name: detail_name(def),
            stamp: def.stamp(0),
        })
    }
    fn matches(&self, def: PlanRef<'_>) -> bool {
        def.id() == self.key.as_c_str() && def.stamp(0) == self.stamp
    }
}

fn already_here(library: PlanRef<'_>, drawing: PlanRef<'_>, pack: PlanRef<'_>) -> Option<CString> {
    let here = Fingerprint::new(library, drawing);
    let there = Fingerprint::new(library, pack);
    let needle = there.detail(definition(pack));
    drawing
        .field(c"cadBlockDefs")
        .children()
        .find(|d| !d.id().is_empty() && here.detail(*d) == needle)
        .map(|d| d.id().to_owned())
}

/// Dragging a personal detail adds its definition and instance in one undo
/// step. Later placements reuse that definition without editing the library.
unsafe fn place(entry: &Entry, pack: PlanRef<'_>, drop: Option<V>) -> DetailResult<()> {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return Ok(());
    };
    if !unsafe { enter_plan(&mark) } {
        return Ok(());
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return Ok(());
    };
    if !unsafe { switch_tool(SELECT_TOOL) && mark.current() } {
        return Ok(());
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let floor = drawing
        .field(c"levels")
        .at(app().level.get())
        .id()
        .to_owned();
    if floor.is_empty() {
        return Err("Choose a floor before placing a detail.");
    }
    let mut added = false;
    let key = if entry.origin == Origin::Plan {
        if !entry.matches(drawing.field(c"cadBlockDefs").at(entry.index)) {
            return Err("The selected detail changed. Select it again.");
        }
        entry.key.clone()
    } else if let Some(key) = already_here(library, drawing, pack) {
        key
    } else {
        let transfer = Transfer::prepare(library, pack, drawing, &[0], &[])?;
        let key = definition(transfer.clip.view()).id().to_owned();
        if key.is_empty()
            || !unsafe { transfer.apply() }
            || unsafe { PlanRef::from_raw(plan()) }
                .field(c"cadBlockDefs")
                .find_id(&key)
                .is_null()
        {
            unsafe { publish(c"Import detail", false) };
            return Err("Could not add this personal detail to the plan.");
        }
        added = true;
        key
    };
    if let Some(at) = drop {
        let q = unsafe { snap_position(at, false, keydown(17), keydown(83), keydown(16)) };
        app().snap_active.set(false);
        let index =
            crate::blocks::insert_block(unsafe { PlanEdit::from_raw(plan()) }, &key, &floor, q);
        app().clear_selection();
        if let Some(index) = index {
            unsafe {
                select_placed(&[PlacedRow {
                    group: c"cadBlocks",
                    index,
                }]);
            }
        }
        if !unsafe { publish(c"Place CAD detail", index.is_some()) } {
            return Err("This detail could not be placed on the plan.");
        }
    } else {
        if added && !unsafe { publish(c"Import detail", true) } {
            return Err("This detail could not be added to the plan.");
        }
        if !unsafe { PlanRef::from_raw(plan()) }
            .field(c"cadBlockDefs")
            .find_id(&key)
            .is_null()
        {
            unsafe { crate::blocks::begin_insert(&key, false) };
        }
    }
    Ok(())
}

#[derive(Default)]
struct Browser {
    layout: DialogFrame,
    personal: Option<Personal>,
    entries: Vec<Entry>,
    mark: Option<DrawingMark>,
    dragging: Option<Entry>,
    problem: Option<&'static str>,
}

fn row_at(list: ReportList<'_>, row: i32, len: usize) -> Option<usize> {
    usize::try_from(list.tag(row)?).ok().filter(|&i| i < len)
}

impl Browser {
    unsafe fn reload(&mut self, w: DialogWindow<'_>, list: ReportList<'_>, disk: bool) {
        let selected = self.selected(list).cloned();
        if disk {
            let result = Personal::load();
            self.problem = result.as_ref().err().copied();
            self.personal = result.ok();
        }
        self.mark = DrawingMark::capture();
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        self.entries = drawing
            .field(c"cadBlockDefs")
            .children()
            .take(DETAIL_LIMIT as usize)
            .enumerate()
            .filter_map(|(i, d)| Entry::read(Origin::Plan, i as i32, d))
            .collect();
        if let Some(personal) = &self.personal {
            self.entries.extend(
                personal
                    .rows()
                    .children()
                    .enumerate()
                    .filter_map(|(i, p)| Entry::read(Origin::Personal, i as i32, definition(p))),
            );
        }
        self.entries
            .sort_by_cached_key(|entry| entry.name.to_string_lossy().to_lowercase());
        self.filter(w, list, selected.as_ref());
    }

    fn filter(&self, w: DialogWindow<'_>, list: ReportList<'_>, selected: Option<&Entry>) {
        let mut query = [0; 256];
        let value = String::from_utf16_lossy(w.read_child(10, &mut query).unwrap_or_default())
            .to_lowercase();
        let origin = match w.combo_index(11) {
            Some(1) => Some(Origin::Plan),
            Some(2) => Some(Origin::Personal),
            _ => None,
        };
        let Some(refresh) = list.refill() else {
            return;
        };
        let mut n = 0;
        let mut selection = 0;
        for (i, entry) in self.entries.iter().enumerate() {
            if origin.is_some_and(|source| source != entry.origin) {
                continue;
            }
            let name = entry.name.to_string_lossy().to_lowercase();
            if !value.split_whitespace().all(|term| name.contains(term)) {
                continue;
            }
            let kind: &[u16] = if entry.origin == Origin::Plan {
                wide_str!("This plan")
            } else {
                wide_str!("My Details")
            };
            if let Some(row) = list.insert([&label(&entry.name), kind], i as i64) {
                if selected.is_some_and(|old| {
                    old.origin == entry.origin
                        && match entry.origin {
                            Origin::Plan => old.key == entry.key,
                            Origin::Personal => old.name == entry.name,
                        }
                }) {
                    selection = row;
                }
                n += 1;
            }
        }
        std::mem::drop(refresh);
        if n > 0 {
            list.select(selection);
        }
        let status = if let Some(message) = self.problem {
            message.to_owned()
        } else if self.entries.is_empty() {
            "Use Manage Plan Details to create a detail or load examples.".into()
        } else if n == 0 {
            "No matching details.".into()
        } else {
            format!(
                "{}  |  Drag onto a plan or double-click to insert.",
                plural(n, "detail")
            )
        };
        w.child_text(20, &wide_text(&status));
        self.update(w, list);
    }

    fn selected(&self, list: ReportList<'_>) -> Option<&Entry> {
        self.entries
            .get(row_at(list, list.selected()?, self.entries.len())?)
    }

    fn update(&self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let entry = self.selected(list);
        let personal = entry.is_some_and(|e| e.origin == Origin::Personal);
        w.child_text(
            15,
            if personal {
                wide_str!("&Remove Copy...")
            } else {
                wide_str!("&Save to My Details")
            },
        );
        w.enable_child(15, entry.is_some() && self.personal.is_some());
        w.enable_child(1, entry.is_some());
        w.enable_child(17, entry.is_some());
        w.child_text(14, &entry.map(|e| label(&e.name)).unwrap_or([0; 512]));
        w.invalidate_child(13);
    }

    fn personal_pack(&self, entry: &Entry) -> PlanRef<'_> {
        self.personal
            .as_ref()
            .map_or(PlanRef::empty(), |p| p.rows().at(entry.index))
    }

    unsafe fn action(&mut self, entry: &Entry, cmd: i32, drop: Option<V>) -> DetailResult<()> {
        if !self.mark.is_some_and(DrawingMark::current) {
            return Err("The active plan changed. Select the detail again.");
        }
        let pack = self.personal_pack(entry);
        if entry.origin == Origin::Personal && !entry.matches(definition(pack)) {
            return Err("My Details changed. Refresh the browser and select the detail again.");
        }
        match (cmd, entry.origin) {
            (1, _) => unsafe { place(entry, pack, drop) },
            (15, Origin::Plan) => unsafe { save_personal(entry.index) },
            (15, Origin::Personal) => {
                if unsafe {
                    confirm(&format!(
                        "Remove '{}' from My Details? Copies in projects will stay in place.",
                        entry.name.to_string_lossy()
                    ))
                } {
                    let mut current = Personal::load()?;
                    if !entry.matches(definition(current.rows().at(entry.index))) {
                        return Err("My Details changed. Select the detail again.");
                    }
                    current.data.edit().field(c"details").remove(entry.index);
                    current.save()?;
                }
                Ok(())
            }
            (17, Origin::Plan) => unsafe { export_index(entry.index) },
            (17, Origin::Personal) => unsafe { export_pack(pack) },
            _ => Ok(()),
        }
    }

    unsafe fn act(
        &mut self,
        w: DialogWindow<'_>,
        list: ReportList<'_>,
        entry: Entry,
        id: i32,
        drop: Option<V>,
    ) {
        if editor_busy() || app().printing.get() || visiting_specs() {
            return;
        }
        let answer = unsafe { self.action(&entry, id, drop) };
        if let Err(message) = answer {
            unsafe { tell(message) };
        }
        if !w.is_live() {
            return;
        }
        if id == 15 || self.mark != DrawingMark::capture() {
            unsafe {
                self.reload(w, list, id == 15);
            }
        }
        if id == 1 && answer.is_ok() && w.is_live() {
            unsafe {
                SetForegroundWindow(app().main.get());
                SetFocus(app().canvas.get());
            }
        }
    }

    unsafe fn cancel(&mut self, w: DialogWindow<'_>) {
        self.dragging = None;
        if unsafe { GetCapture() } == w.handle {
            unsafe {
                ReleaseCapture();
            }
        }
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        let Some(list) = (unsafe { ReportList::attach(w, 12) }) else {
            return 0;
        };
        if msg == 272 {
            const ANCHORS: &[DialogAnchor] = &[
                DialogAnchor {
                    id: 10,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 11,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 12,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 13,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 16,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 20,
                    flags: GROW_X | MOVE_Y,
                },
            ];
            self.layout = unsafe { dialog_layout(w.handle, ANCHORS) };
            w.edit_limit(10, 255);
            unsafe {
                w.edit_cue(10, wide_str!("Find a detail"));
            }
            w.combo(
                11,
                [
                    &wide_str!("All details")[..],
                    &wide_str!("This plan")[..],
                    &wide_str!("My Details")[..],
                ],
                0,
            );
            list.configure_grid(false);
            list.columns([wide_str!("Name"), wide_str!("Source")], [72, 28]);
            unsafe {
                self.reload(w, list, true);
            }
            w.restart_timer(1, 600);
            w.focus_edit(10, false);
            return 0;
        }
        if unsafe { resize_dialog(w.handle, self.layout, msg, wp, lp) } {
            if msg == 5 {
                list.columns([wide_str!("Name"), wide_str!("Source")], [72, 28]);
            }
            return 1;
        }
        match msg {
            16 => {
                unsafe {
                    self.cancel(w);
                    DestroyWindow(w.handle);
                }
                return 1;
            }
            2 => {
                w.stop_timer(1);
                unsafe {
                    self.cancel(w);
                }
            }
            275 if wp == 1
                && self.dragging.is_none()
                && !editor_busy()
                && !app().printing.get() =>
            {
                if self.mark != DrawingMark::capture() {
                    unsafe {
                        self.reload(w, list, false);
                    }
                }
            }
            43 if wp == 13 => {
                let Some(item) = (unsafe { w.draw_item(wp, lp) }) else {
                    return 0;
                };
                let mut source = PlanRef::empty();
                let mut def = PlanRef::empty();
                if let Some(entry) = self
                    .selected(list)
                    .filter(|_| self.mark == DrawingMark::capture())
                {
                    if entry.origin == Origin::Plan {
                        source = unsafe { PlanRef::from_raw(plan()) };
                        def = source.field(c"cadBlockDefs").at(entry.index);
                    } else {
                        source = self.personal_pack(entry);
                        def = definition(source);
                    }
                }
                unsafe {
                    preview_detail(item.hDC, item.rcItem, source, def);
                }
                return 1;
            }
            78 if wp == 12 && lp != 0 => {
                let header = unsafe { (lp as *const tagNMHDR).read() };
                // LVN_BEGINDRAG lends an NMLISTVIEW from this report.
                if header.code as i32 == -109
                    && header.idFrom == wp
                    && list.from_grid(header.hwndFrom)
                {
                    let row = unsafe { (*(lp as *const tagNMLISTVIEW)).iItem };
                    if let Some(i) = row_at(list, row, self.entries.len()) {
                        list.select(row);
                        self.update(w, list);
                        unsafe {
                            SetCapture(w.handle);
                        }
                        if w.is_live() && unsafe { GetCapture() } == w.handle {
                            self.dragging = Some(self.entries[i].clone());
                        }
                    }
                    return 1;
                }
                match unsafe { list.event(wp, lp) } {
                    Some(ReportEvent::Changed) => self.update(w, list),
                    Some(ReportEvent::Return | ReportEvent::Click { twice: true, .. }) => {
                        if let Some(entry) = self.selected(list).cloned() {
                            unsafe {
                                self.act(w, list, entry, 1, None);
                            }
                        }
                    }
                    _ => return 0,
                }
            }
            512 if self.dragging.is_some() => {
                let cursor = if unsafe { drop_point(w.handle, lp) }.is_some() {
                    32515
                } else {
                    32648
                };
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), cursor as *mut u16));
                }
                return 1;
            }
            514 if self.dragging.is_some() => {
                let point = unsafe { drop_point(w.handle, lp) };
                let entry = self.dragging.take();
                unsafe {
                    self.cancel(w);
                }
                if let (Some(entry), Some(position)) = (entry, point) {
                    if w.is_live() {
                        unsafe {
                            self.act(w, list, entry, 1, Some(position));
                        }
                    }
                }
                return 1;
            }
            31 | 533 | 516 if self.dragging.is_some() => unsafe {
                self.cancel(w);
            },
            273 => {
                let id = (wp & 65535) as i32;
                match (id, wp >> 16) {
                    (2, _) if self.dragging.is_some() => unsafe { self.cancel(w) },
                    (2, _) => unsafe {
                        DestroyWindow(w.handle);
                    },
                    (10, 768) | (11, 1) => self.filter(w, list, None),
                    (1 | 15 | 17, 0) => {
                        if let Some(entry) = self.selected(list).cloned() {
                            unsafe {
                                self.act(w, list, entry, id, None);
                            }
                        }
                    }
                    (16 | 18 | 19, 0) if !editor_busy() => {
                        if id == 16 {
                            if let Err(message) = unsafe { import_command() } {
                                unsafe { tell(message) };
                            }
                        }
                        if id == 18 {
                            unsafe { crate::blocks::manage_details() };
                        }
                        if w.is_live() {
                            unsafe {
                                self.reload(w, list, true);
                            }
                        }
                    }
                    _ => return 0,
                }
                return 1;
            }
            _ => {}
        }
        0
    }
}

unsafe fn drop_point(owner: *mut c_void, lp: i64) -> Option<V> {
    if app().view.get() != PLAN_VIEW || !workspace_active().is_null() || app().drag.get() != 0 {
        return None;
    }
    let mut p = tagPOINT {
        x: lp as i16 as i32,
        y: (lp >> 16) as i16 as i32,
    };
    let canvas = app().canvas.get();
    let mut area = tagRECT::default();
    if canvas.is_null()
        || unsafe {
            ClientToScreen(owner, &mut p) == 0
                || native_drop_target(p) != canvas
                || ScreenToClient(canvas, &mut p) == 0
                || GetClientRect(canvas, &mut area) == 0
                || PtInRect(&mut area, p) == 0
        }
    {
        return None;
    }
    Some(world(v(p.x as f64, p.y as f64)))
}

thread_local! {
    static BROWSER: RefCell<Option<Rc<ModelessDialog>>> = const { RefCell::new(None) };
}

fn active() -> Option<Rc<ModelessDialog>> {
    BROWSER.with_borrow(|slot| {
        slot.as_ref()
            .filter(|dialog| dialog.window().is_some())
            .cloned()
    })
}

/// # Safety
/// Pass an unmodified queued message on the active editor thread. Any
/// native payload must remain valid through the dialog dispatch.
pub unsafe fn route(mut event: tagMSG) -> Option<bool> {
    let host = active()?;
    let w = host.window()?;
    if event.hwnd == w.handle || unsafe { IsChild(w.handle, event.hwnd) } != 0 {
        return Some(unsafe { IsDialogMessageW(w.handle, &mut event) != 0 });
    }
    None
}

unsafe fn show() {
    if let Some(dialog) = active() {
        if let Some(w) = dialog.window() {
            unsafe {
                SetForegroundWindow(w.handle);
            }
            w.focus_edit(10, true);
        }
        return;
    }
    let state = RefCell::new(Browser::default());
    let Some(dialog) = ModelessDialog::new(240, move |w, msg, wp, lp| {
        if msg == 130 {
            let old = BROWSER.with_borrow_mut(|slot| slot.take());
            std::mem::drop(old);
            return 0;
        }
        let Ok(mut state) = state.try_borrow_mut() else {
            return 0;
        };
        unsafe { state.dispatch(w, msg, wp, lp) }
    }) else {
        return;
    };
    let dialog = Rc::new(dialog);
    if !unsafe { dialog.open(app().main.get()) } {
        return;
    }
    let Some(w) = dialog.window() else {
        return;
    };
    BROWSER.with_borrow_mut(|slot| *slot = Some(dialog.clone()));
    unsafe {
        theme_apply(w.handle);
    }
    if w.is_live() {
        unsafe {
            ShowWindow(w.handle, 5);
        }
    }
    if w.is_live() {
        w.focus_edit(10, false);
    }
}

pub(crate) unsafe fn command(cmd: i32) {
    if !on_editor_thread() || visiting_specs() || plan().is_null() {
        return;
    }
    let result = match cmd {
        DETAIL_BROWSER => {
            unsafe { show() };
            return;
        }
        IMPORT_DETAILS => unsafe { import_command() },
        EXPORT_DETAIL => unsafe { export_command() },
        _ => return,
    };
    if let Err(message) = result {
        unsafe { tell(message) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    const NONE: PlanRef<'static> = PlanRef::empty();

    fn source() -> json::Owned {
        json::Owned::from_bytes(br#"{
            "version":2,"walls":[{"private":"private-job"}],"levels":[{"id":"L1"}],
            "userLayers":[{"id":"1","name":"CAD"},{"id":"2","name":"private-layer"}],
            "settings":{"textStyles":[{"id":"normal","name":"Normal","size":4},{"id":"other","name":"private-style"}],
            "textMacros":[{"name":"town","value":"Leeds"},{"name":"label","value":"See %town%"},
               {"name":"unused","value":"private-macro"}]},
            "cadBlockDefs":[{"id":"a","name":"Sill","detail":true,
             "shapes":[{"kind":"line","layer":"user:1","pts":[{"x":-4,"y":0},{"x":32,"y":0}]}],
             "texts":[{"kind":"text","text":"%label%","at":{"x":0,"y":4},"style":"normal","size":2}]},
             {"id":"b","name":"private-detail","shapes":[{"kind":"line","pts":[{"x":5,"y":8}]}]}]
        }"#).unwrap()
    }

    struct Temp(std::path::PathBuf, DrawingPath);
    impl Temp {
        fn new(extension: &str) -> Self {
            let file = std::env::temp_dir().join(format!(
                "HomeCraft-detail-{}-{}.{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                extension
            ));
            let path =
                DrawingPath::new(&file.as_os_str().encode_wide().collect::<Vec<_>>()).unwrap();
            Self(file, path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn packages_are_private_portable_and_deduplicated_by_content() {
        with_test_editor(|| {
            let source = source();
            let pack = package(NONE, source.view(), 0).unwrap();
            let bytes = pack.view().encode_bounded(PACK_LIMIT).unwrap();
            assert!(!String::from_utf8_lossy(bytes.as_bytes()).contains("private-"));
            let restored = json::Owned::from_bytes(bytes.as_bytes()).unwrap();
            assert!(checked_pack(restored.view()));
            assert_eq!(macro_list(restored.view()).count(), 2);
            assert_eq!(
                expanded_text(restored.view(), c"", c"%label%").as_c_str(),
                c"See Leeds"
            );
            assert_eq!(
                already_here(NONE, source.view(), restored.view()).as_deref(),
                Some(c"a")
            );
            let mut dest =
                json::Owned::from_bytes(br#"{"settings":{},"levels":[{"id":"L"}],"walls":[]}"#)
                    .unwrap();
            let editor = app();
            let _hold = TemporaryCell::new(
                &editor.doc,
                Document {
                    plan: dest.as_mut_ptr(),
                    instance: 21,
                    ..editor.doc.get()
                },
            );
            let transfer =
                Transfer::prepare(NONE, restored.view(), dest.view(), &[0], &[]).unwrap();
            assert!(unsafe { transfer.apply() });
            let key = already_here(NONE, dest.view(), restored.view()).unwrap();
            assert_eq!(
                crate::blocks::insert_block(dest.edit(), &key, c"L", v(2., 3.)),
                Some(0)
            );
            assert!(dest.view().field(c"cadBlocks").at(0).is(c"def", &key));
            assert_eq!(dest.view().field(c"cadBlockDefs").count(), 1);
            assert_eq!(dest.view().field(c"userLayers").count(), 1);
        });
    }

    #[test]
    fn personal_file_is_atomic_and_refuses_stale_or_invalid_contents() {
        let path = Temp::new("json");
        let mut store = Personal::load_at(&path.1).unwrap();
        let source = source();
        let pack = || package(NONE, source.view(), 0).unwrap();
        store.store(pack()).unwrap();
        store.store(pack()).unwrap();
        assert_eq!(store.rows().count(), 1);
        store.save_at(&path.1).unwrap();
        assert!(store.save_at(&path.1).is_err());
        let reloaded = Personal::load_at(&path.1).unwrap();
        assert_eq!(reloaded.index(c"SILL"), Some(0));
        std::fs::write(&path.0, b"damaged").unwrap();
        assert!(Personal::load_at(&path.1).is_err());
        assert!(reloaded.save_at(&path.1).is_err());
        assert_eq!(std::fs::read(&path.0).unwrap(), b"damaged");
    }

    #[test]
    fn imported_floor_only_takes_its_own_cad_and_text() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
            "levels":[{"id":"a"},{"id":"b"}],"settings":{},
            "cadShapes":[{"kind":"line","levelId":"a","pts":[{"x":10,"y":40},{"x":30,"y":40}]},
              {"kind":"line","levelId":"b","pts":[{"x":500,"y":0},{"x":510,"y":0}]}],
            "annotations":[{"kind":"text","levelId":"a","text":"Plate","at":{"x":20,"y":28}},
            {"kind":"callout","levelId":"a","at":{"x":14,"y":20}}]}"#,
        )
        .unwrap();
        assert_eq!(
            crate::blocks::collect_detail(NONE, drawing.edit(), 0, c"Plate", false),
            Some(0)
        );
        let def = definition(drawing.view());
        assert_eq!(def.field(c"texts").count(), 1);
        assert_eq!(def.field(c"shapes").count(), 1);
        assert!(!def.field(c"shapes").at(0).has(c"levelId"));
        assert!(usable_detail(def));
    }

    #[test]
    fn dxf_exchange_preserves_geometry_and_expands_text_without_the_floor() {
        with_test_editor(|| {
            let mut drawing = source();
            let pack = package(NONE, drawing.view(), 0).unwrap();
            let path = Temp::new("dxf");
            let editor = app();
            let _hold = TemporaryCell::new(
                &editor.doc,
                Document {
                    plan: drawing.as_mut_ptr(),
                    instance: 22,
                    ..editor.doc.get()
                },
            );
            assert!(unsafe { write_detail_dxf(&path.1, pack.view()) });
            let file = DecodedDxf::read(path.1.units()).unwrap();
            assert_eq!(file.header.units, 1);
            let mut imported = crate::dxf_model::detail_source(&file, c"in").unwrap();
            let raw = imported.view();
            assert_eq!(raw.field(c"cadShapes").count(), 1);
            let line = raw.field(c"cadShapes").at(0).field(c"pts");
            assert!((line.at(0).xy().x + 4.).abs() < 0.001);
            assert!((line.at(1).xy().x - 32.).abs() < 0.001);
            assert!(raw.field(c"annotations").at(0).is(c"text", c"See Leeds"));
            assert_eq!(
                crate::blocks::collect_detail(NONE, imported.edit(), 0, c"DXF", true),
                Some(0)
            );
            assert!(checked_pack(
                package(NONE, imported.view(), 0).unwrap().view()
            ));
        });
    }
}
