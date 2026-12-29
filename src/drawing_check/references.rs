//! Links between views, details, sheets, schedules and pictures, and what
//! falls outside the paper.
use super::engine::*;
use crate::construction::{has_level_link, level_link, LevelLink};
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::CStr,
};

const BROKEN: (Severity, Category) = (Severity::Problem, Category::References);
const STALE: (Severity, Category) = (Severity::Review, Category::References);

/// Items may touch the edge of the paper without being cut off.
const EDGE: f64 = 0.05;

fn plan_links(check: &mut Check<'_>) {
    let plan = check.plan;
    for note in check.rows(c"annotations") {
        if annotations::callout_reference(plan, note).is_some_and(|r| r.1.as_c_str() == c"?") {
            check.add(
                ("callout", &[note.id()]),
                BROKEN,
                "Callout points to something that was deleted".into(),
                check.floor(note.text(c"levelId")),
                "It prints a question mark. Link it to another detail, sheet or view, or remove the link.".into(),
                object(c"annotations", note),
            );
        }
        let target = note.field(c"target");
        if note.is(c"kind", c"label")
            && !target.id().is_empty()
            && notes::linked_item(plan, note).is_null()
        {
            check.add(
                ("label", &[note.id()]),
                STALE,
                "Label belongs to an object that was deleted".into(),
                check.floor(note.text(c"levelId")),
                "Check whether this label is still needed.".into(),
                object(c"annotations", note),
            );
        }
    }
    let defs = plan.field(c"cadBlockDefs");
    let known: HashSet<&CStr> = defs.children().map(|d| d.id()).collect();
    for block in check.rows(c"cadBlocks") {
        let def = block.text(c"def");
        if !def.is_empty() && !known.contains(def) {
            check.add(
                ("block", &[block.id()]),
                BROKEN,
                "CAD block has lost its drawing".into(),
                check.floor(block.text(c"levelId")),
                "The CAD detail it shows was deleted, so nothing is drawn here.".into(),
                object(c"cadBlocks", block),
            );
        }
    }
}

fn pictures(check: &mut Check<'_>) {
    const MISSING: (Severity, Category) = (Severity::Problem, Category::Pictures);
    let plan = check.plan;
    let known: HashSet<&CStr> = plan.field(c"textures").children().map(|t| t.id()).collect();
    let lost = |row: PlanRef<'_>| {
        let id = row.text(c"imageId");
        !id.is_empty() && !known.contains(id)
    };
    let detail =
        "The picture is no longer stored in this plan. Insert it again or delete the frame.";
    for shape in check.rows(c"cadShapes").filter(|s| lost(*s)) {
        check.add(
            ("picture", &[shape.id()]),
            MISSING,
            "Picture is missing".into(),
            check.floor(shape.text(c"levelId")),
            detail.into(),
            object(c"cadShapes", shape),
        );
    }
    for def in check.rows(c"cadBlockDefs") {
        if def.field(c"shapes").children().take(ROW_LIMIT).any(lost) {
            check.add(
                ("detail-picture", &[def.id()]),
                MISSING,
                "Picture is missing".into(),
                format!("CAD detail {}", string(def.text(c"name"))),
                detail.into(),
                Target::Detail(def.id().to_owned()),
            );
        }
    }
    for material in check.rows(c"customMaterials") {
        if materials::picture_id(material).is_some_and(|id| !known.contains(id)) {
            check.add(
                ("material-picture", &[material.id()]),
                (Severity::Review, Category::Pictures),
                "Material has lost its picture".into(),
                string(material.text(c"name")),
                "3D views show a plain color for this material.".into(),
                Target::Nowhere,
            );
        }
    }
}

fn sheet_links(check: &mut Check<'_>, sheet: PlanRef<'_>, items: PlanRef<'_>, item: PlanRef<'_>) {
    let plan = check.plan;
    let missing = |list: &CStr, key: &CStr| {
        let id = item.text(key);
        !id.is_empty() && plan.field(list).find_id(id).is_null()
    };
    let mut found = |rule, kind, title: &str, detail: &str| {
        check.add(
            (rule, &[sheet.id(), item.id()]),
            kind,
            title.into(),
            check.sheet_item(sheet, item),
            detail.into(),
            sheet_target(sheet, item),
        );
    };
    let redo = "The frame prints a message instead of a drawing. Choose another source or delete the frame.";
    match item.text(c"kind").to_bytes() {
        b"plan" if is_detail(item) => {
            if missing(c"cadBlockDefs", c"detailId") {
                found("frame-detail", BROKEN, "CAD detail was deleted", redo);
            }
        }
        b"plan" => {
            let set = item.text(c"layerSetId");
            let linked = follows_plan(item)
                .then(|| SavedPlanView::read(plan, set))
                .flatten();
            if linked.is_none() && missing(c"levels", c"levelId") {
                found("frame-floor", BROKEN, "Floor was deleted", redo);
            } else if missing(c"layerSets", c"layerSetId") {
                found(
                    "frame-view",
                    STALE,
                    "Saved plan view was deleted",
                    "The frame shows the working layers instead. Choose the view again.",
                );
            }
        }
        b"elevation" | b"view3d" if missing(c"cameras", c"cameraId") => found(
            "frame-camera",
            STALE,
            "Camera was deleted",
            "The frame keeps its last position, but no longer follows a camera in the plan.",
        ),
        b"image" if !plan.field(c"layoutImages").has(item.text(c"imageId")) => found(
            "frame-picture",
            (Severity::Problem, Category::Pictures),
            "Picture is missing",
            "The picture is no longer stored in this plan. Insert it again or delete the frame.",
        ),
        b"callout" if section_label(items, item).as_c_str() == c"?" => found(
            "bubble",
            BROKEN,
            "Callout points to something that was deleted",
            "It prints a question mark. The detail is no longer on this sheet.",
        ),
        _ => {}
    }
}

/// Parts of a sheet that would be cut off or sit outside its border.
fn outside(check: &mut Check<'_>, sheet: PlanRef<'_>, items: &[PlanRef<'_>]) {
    let frame = frame_of(check.layout, sheet);
    let beyond = |b: Bounds, m: f64| {
        b.valid
            && (b.lo.x < m - EDGE
                || b.lo.y < m - EDGE
                || b.hi.x > frame.w - m + EDGE
                || b.hi.y > frame.h - m + EDGE)
    };
    let (mut near, mut beside) = (vec![], vec![]);
    for &item in items {
        if check.late() {
            return;
        }
        let bounds = (check.facts.size)(check.layout, sheet, item);
        let shape = matches!(
            item.text(c"kind").to_bytes(),
            b"line" | b"rect" | b"circle" | b"cloud"
        );
        let apart = bounds.lo.x >= frame.w
            || bounds.lo.y >= frame.h
            || bounds.hi.x <= 0.
            || bounds.hi.y <= 0.;
        if beyond(bounds, 0.) {
            // Notes kept beside the paper and oversized shapes are often
            // meant that way. A view or note cut in half is not.
            if apart || shape {
                beside.push(item);
                continue;
            }
            check.add(
                ("off-paper", &[sheet.id(), item.id()]),
                (Severity::Problem, Category::SheetLayout),
                "Runs off the paper".into(),
                check.sheet_item(sheet, item),
                "The part outside the paper will not print. Move the item or make it smaller."
                    .into(),
                sheet_target(sheet, item),
            );
        } else if beyond(bounds, frame.m) && !shape {
            near.push(item);
        }
    }
    let margin = format!(
        "The margin is {:.2} in. Some printers cannot print closer to the edge.",
        frame.m
    );
    let outside =
        "These do not print, or only in part. Move them onto the sheet if they belong there.";
    for (rule, found, what, detail) in [
        ("beside", beside, "outside the paper", outside),
        ("margin", near, "past the print margin", &margin),
    ] {
        if let Some(&first) = found.first() {
            check.add(
                (rule, &[sheet.id()]),
                (Severity::Review, Category::SheetLayout),
                format!("{} {what}", count_text(found.len(), "item")),
                check.sheet_item(sheet, first),
                detail.into(),
                sheet_target(sheet, first),
            );
        }
    }
}

fn numbers(check: &mut Check<'_>, sheets: &[PlanRef<'_>]) {
    let mut used: HashMap<String, PlanRef<'_>> = HashMap::new();
    for &sheet in sheets {
        let number = string(sheet.text(c"number")).trim().to_lowercase();
        if number.is_empty() {
            continue;
        }
        if let Some(first) = used.get(&number) {
            check.add(
                ("sheet-number", &[sheet.id()]),
                BROKEN,
                format!(
                    "Sheet number {} is used twice",
                    string(sheet.text(c"number")).trim()
                ),
                check.sheet(sheet),
                format!(
                    "\"{}\" and \"{}\" have the same number, so references to it are unclear.",
                    string(first.text(c"name")),
                    string(sheet.text(c"name"))
                ),
                sheet_target(sheet, PlanRef::empty()),
            );
        } else {
            used.insert(number, sheet);
        }
    }
    for &sheet in sheets {
        let mut used: HashSet<String> = HashSet::new();
        for item in sheet.field(c"items").children().take(ROW_LIMIT) {
            if is_hidden(check.layout, item) {
                continue;
            }
            // Only details print their number.
            if !is_detail(item) {
                continue;
            }
            let number = string(&detail_number(item.text(c"detailNumber")));
            if !number.is_empty() && !used.insert(number.to_lowercase()) {
                check.add(
                    ("detail-number", &[sheet.id(), &cstring(&number)]),
                    BROKEN,
                    format!("Detail number {number} is used twice"),
                    check.sheet_item(sheet, item),
                    "Callouts to this number could mean either one.".into(),
                    sheet_target(sheet, item),
                );
            }
        }
    }
}

/// Links between construction assemblies, wall types and floors.
fn assemblies(check: &mut Check<'_>) {
    let plan = check.plan;
    if plan.field(c"assemblies").count() == 0 && !check.rows(c"levels").any(has_level_link) {
        return;
    }
    let types: HashSet<&CStr> = plan.field(c"wallTypes").children().map(|t| t.id()).collect();
    for row in check.rows(c"assemblies").filter(|r| r.is(c"kind", c"wall")) {
        if !types.contains(row.text(c"typeId")) {
            check.add(
                ("assembly-type", &[row.id()]),
                BROKEN,
                "Construction assembly has lost its wall type".into(),
                format!("Assembly {}", string(row.text(c"mark"))),
                "The wall type was deleted, so its layers print empty. Delete the assembly and make a new one.".into(),
                Target::Assemblies,
            );
        }
    }
    for level in check.rows(c"levels") {
        if check.late() {
            return;
        }
        for (roof, what) in [(false, "Floor"), (true, "Roof")] {
            let (rule, kind, title, detail) = match level_link(plan, level, roof) {
                Some(LevelLink::Missing) => (
                    "assembly-link",
                    BROKEN,
                    format!("{what} assembly was deleted"),
                    "Schedules and materials no longer describe it. Choose an assembly again.",
                ),
                Some(LevelLink::Changed) => (
                    "assembly-changed",
                    STALE,
                    format!("{what} no longer matches its construction assembly"),
                    "The thickness or framing in the plan is different. Check which one is right.",
                ),
                _ => continue,
            };
            check.add(
                (rule, &[level.id(), if roof { c"roof" } else { c"floor" }]),
                kind,
                title,
                check.floor(level.id()),
                detail.into(),
                Target::Assemblies,
            );
        }
    }
}

pub(super) fn run(check: &mut Check<'_>) {
    plan_links(check);
    assemblies(check);
    pictures(check);
    let sheets = check.sheets();
    numbers(check, &sheets);
    let master = json::Owned::from_bytes(br#"{"id":"__master__"}"#);
    let master = master.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    let repeated = sheets.iter().any(|s| !s.flag(c"noMaster"));
    for page in repeated.then_some(master).into_iter().chain(sheets) {
        let items = page_items(check.layout, page);
        let shown: Vec<_> = items
            .children()
            .take(ROW_LIMIT)
            .filter(|i| !is_hidden(check.layout, *i))
            .collect();
        for &item in &shown {
            sheet_links(check, page, items, item);
        }
        // The master has no paper of its own.
        if !page.same_node(master) {
            outside(check, page, &shown);
        }
    }
}
