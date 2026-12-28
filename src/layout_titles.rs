//! Sheet labels are derived at draw time. The source name and the scale
//! used to draw the view are never replaced by formatted text.
use crate::*;
use std::ffi::CStr;

const LISTS: [(&CStr, &CStr); 3] = [
    (c"removeCondition", c"schedule, legend, site, plot, render"),
    (c"removeStory", c"roof, plot, elevation, section, landscape, window, site, schedule, legend, render, detail, perspective"),
    (c"removeScale", c"schedule, legend, render, perspective, window, landscape"),
];
const BAR: &CStr = c"\u{2015}";
const BAR_LENGTH: f64 = 17.;

pub(crate) fn options(fields: &mut InspectorFields, draft: &mut json::Owned) {
    // A missing field gets the default. An empty list deliberately excludes nothing.
    for (key, value) in LISTS.into_iter().chain([(c"scaleBarChar", BAR)]) {
        if !draft.view().has(key) {
            draft.edit().set_text(key, value);
        }
    }
    let page = wide_str!("Layout Options");
    fields.add(
        page,
        c"autoTitles",
        wide_str!("Automatic view titles"),
        CHECK_BOX,
    );
    fields
        .add(
            page,
            c"projectCondition",
            wide_str!("Existing / Proposed"),
            CHOICE,
        )
        .options(
            c"file=From file name (-AB / -N)|existing=Existing|proposed=Proposed|none=No prefix",
        );
    fields.add(
        page,
        c"removeCondition",
        wide_str!("Remove Existing/Proposed"),
        LABEL,
    );
    fields.add(page, c"removeStory", wide_str!("Remove floor name"), LABEL);
    fields.add(page, c"removeScale", wide_str!("Remove scale"), LABEL);
    fields
        .add(
            page,
            c"_matchHelp",
            wide_str!("View or layer set"),
            READ_FIELD,
        )
        .options(c"Comma-separated words. Clear to apply to all.");
    fields.add(
        page,
        c"useScaleBar",
        wide_str!("Line before scale"),
        CHECK_BOX,
    );
    fields.add(page, c"scaleBarChar", wide_str!("Line character"), LABEL);
    fields
        .add(page, c"scaleBarLength", wide_str!("Line length"), INTEGER)
        .range(BAR_LENGTH, 1., 64.);
}

pub(crate) fn item_fields(fields: &mut InspectorFields, is_3d: bool) {
    let page = wide_str!("Title");
    fields
        .add(page, c"titleMode", wide_str!("View title"), CHOICE)
        .options(c"project=Project rules|manual=Keep typed title|auto=Generate from source");
    fields
        .add(page, c"condition", wide_str!("Existing / Proposed"), CHOICE)
        .options(c"project=Project rules|existing=Existing|proposed=Proposed|none=No prefix");
    if !is_3d {
        fields
            .add(page, c"scaleMode", wide_str!("Scale label"), CHOICE)
            .options(c"project=Project rules|show=Always show|hide=Always hide");
    }
    fields
        .add(page, c"_editHelp", wide_str!("Custom titles"), READ_FIELD)
        .options(c"Editing the title on the Item tab keeps it as typed.");
}

pub(crate) fn track_edit(mut item: PlanEdit<'_>, before: PlanRef<'_>) {
    if !matches!(
        before.text(c"kind").to_bytes(),
        b"view3d" | b"plan" | b"elevation"
    ) {
        return;
    }
    if !item.view().is(c"title", before.text(c"title")) {
        item.set_text(c"titleMode", c"manual");
        item.unset(c"generatedTitle");
    } else if before.is(c"titleMode", c"manual") && !item.view().is(c"titleMode", c"manual") {
        item.set_flag(c"generatedTitle", true);
    }
}

fn file_condition(file: &str) -> &'static str {
    let leaf = file.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = leaf.rsplit_once('.').map_or(leaf, |(name, _)| name);
    let lower = stem.to_ascii_lowercase();
    let mut previous = "";
    let mut condition = "";
    let mut position = 0;
    for word in lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let start = position + lower[position..].find(word).unwrap();
        let hyphen = lower[..start].ends_with('-');
        condition = match word {
            "existing" => "Existing",
            "ab" if hyphen => "Existing",
            "built" if previous == "as" => "Existing",
            "new" | "proposed" => "Proposed",
            "n" if hyphen => "Proposed",
            _ => condition,
        };
        position = start + word.len();
        previous = word;
    }
    condition
}

fn words(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

fn contains(haystack: &[&str], needle: &str) -> bool {
    let parts = words(needle);
    !parts.is_empty()
        && haystack.windows(parts.len()).any(|slice| {
            slice.iter().zip(&parts).all(|(word, expected)| {
                word.eq_ignore_ascii_case(expected)
                    || word
                        .strip_suffix(['s', 'S'])
                        .is_some_and(|root| root.eq_ignore_ascii_case(expected))
                    || (expected.eq_ignore_ascii_case("render")
                        && (word.eq_ignore_ascii_case("rendering")
                            || word.eq_ignore_ascii_case("renderings")))
            })
        })
}

fn source_name<'a>(drawing: PlanRef<'a>, key: &CStr, id: &CStr) -> &'a CStr {
    if id.is_empty() {
        c""
    } else {
        drawing.field(key).find_id(id).text(c"name")
    }
}

pub(crate) struct Caption {
    pub(crate) title: String,
    pub(crate) show_scale: bool,
    pub(crate) bar: String,
}

impl Caption {
    fn stored(item: PlanRef<'_>) -> Self {
        Self {
            title: item.text(c"title").to_string_lossy().into_owned(),
            show_scale: !item.is(c"scaleMode", c"hide"),
            bar: String::new(),
        }
    }

    pub(crate) fn resolve(
        block: PlanRef<'_>,
        drawing: PlanRef<'_>,
        item: PlanRef<'_>,
        file: &str,
    ) -> Self {
        let mut label = Self::stored(item);
        let enabled = block.flag(c"autoTitles");
        let force = item.is(c"titleMode", c"auto");
        let override_condition = matches!(
            item.text(c"condition").to_bytes(),
            b"existing" | b"proposed" | b"none"
        );
        if !enabled && !force && !override_condition {
            return label;
        }
        let camera_id = item.text(c"cameraId");
        let camera = if camera_id.is_empty() {
            PlanRef::empty()
        } else {
            drawing.field(c"cameras").find_id(camera_id)
        };
        let pose = item.field(c"pose");
        let first = |key: &CStr| {
            [item, camera, pose]
                .into_iter()
                .map(|source| source.text(key))
                .find(|s| !s.is_empty())
                .unwrap_or(c"")
        };
        let layer = first(c"layerSetId");
        let set = source_name(drawing, c"layerSets", layer).to_string_lossy();
        let saved = follows_plan(item)
            .then(|| SavedPlanView::read(drawing, layer))
            .flatten();
        let level = saved
            .as_ref()
            .map_or_else(|| first(c"levelId"), |v| &v.level);
        let level_name = source_name(drawing, c"levels", level);
        let floor = floor_title(level_name);
        let floor = floor.to_string_lossy();
        let story = floor.strip_suffix(" Plan").unwrap_or(&floor);
        let plan_view = item.is(c"kind", c"plan") && !is_detail(item);
        let original = label.title.trim();
        let matches = |name: &str| !name.is_empty() && original.eq_ignore_ascii_case(name);
        let mut source = original;
        let camera_name = camera.text(c"name").to_string_lossy();
        let detail =
            source_name(drawing, c"cadBlockDefs", item.text(c"detailId")).to_string_lossy();
        // New frames record whether the source supplied the title. For
        // older ones only recognize names the editor itself generated.
        let mut automatic = original.is_empty() || item.flag(c"generatedTitle");
        if plan_view {
            let original_level = source_name(drawing, c"levels", item.text(c"levelId"));
            automatic |= matches(&floor)
                || matches("Floor Plan")
                || matches(&set)
                || (!original_level.is_empty()
                    && matches(&floor_title(original_level).to_string_lossy()));
            if (automatic || force) && (!level_name.is_empty() || !set.is_empty()) {
                source = if !set.trim().is_empty()
                    && !set.eq_ignore_ascii_case("Working Plan")
                    && !set.eq_ignore_ascii_case("Floor Plan")
                    && (follows_plan(item) || layer != c"working")
                {
                    set.trim()
                } else if level_name.is_empty() && !original.is_empty() {
                    original
                } else {
                    "Floor Plan"
                };
            }
        } else if is_detail(item) {
            automatic |= matches(&detail);
            if (force || automatic) && !detail.is_empty() {
                source = detail.trim();
            }
        } else {
            automatic |= matches(&camera_name)
                || matches(&pose.text(c"name").to_string_lossy())
                || matches("3D View")
                || matches("Front Perspective")
                || matches("Rear Perspective")
                || (item.is(c"kind", c"elevation")
                    && matches(&side_title(item.text(c"side")).to_string_lossy()));
            if force || automatic {
                if !camera_name.is_empty() {
                    source = camera_name.trim();
                } else if item.is(c"kind", c"elevation") && !item.text(c"side").is_empty() {
                    source = side_title(item.text(c"side")).to_str().unwrap();
                } else if camera_id.is_empty() && force && item.is(c"kind", c"view3d") {
                    source = pose
                        .text(c"name")
                        .to_str()
                        .ok()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("3D View");
                }
            }
        }

        let layer_words = words(&set);
        let name_words = words(source);
        let stored_words = (source != original).then(|| words(original));
        let excluded = |idx: usize| {
            let (key, default) = LISTS[idx];
            let list = if block.has(key) {
                block.text(key)
            } else {
                default
            };
            list.to_string_lossy().split([',', ';', '\n']).any(|s| {
                contains(&name_words, s)
                    || contains(&layer_words, s)
                    || stored_words.as_ref().is_some_and(|text| contains(text, s))
            })
        };
        if enabled {
            if !item.is(c"scaleMode", c"show") && excluded(2) {
                label.show_scale = false;
            }
            if label.show_scale && block.flag(c"useScaleBar") {
                let ch = block
                    .text(c"scaleBarChar")
                    .to_string_lossy()
                    .chars()
                    .find(|c| !c.is_control())
                    .unwrap_or('\u{2015}');
                let length = block.number(c"scaleBarLength", BAR_LENGTH).clamp(1., 64.) as usize;
                label.bar = ch.to_string().repeat(length);
            }
        }
        if item.is(c"titleMode", c"manual") || (!automatic && !force && !override_condition) {
            return label;
        }
        let condition = if override_condition {
            item.text(c"condition")
        } else if excluded(0) {
            c"none"
        } else {
            block.text(c"projectCondition")
        };
        let prefix = match condition.to_bytes() {
            b"none" => "",
            b"existing" => "Existing",
            b"proposed" => "Proposed",
            _ => file_condition(file),
        };
        let mut parts = Vec::with_capacity(3);
        if !prefix.is_empty()
            && !contains(&name_words, "existing")
            && !contains(&name_words, "proposed")
        {
            parts.push(prefix);
        }
        if plan_view && !level_name.is_empty() && !excluded(1) && !contains(&name_words, story) {
            parts.push(story);
            if source.eq_ignore_ascii_case("Floor Plan") {
                source = "Plan";
            }
        }
        if !source.is_empty() {
            parts.push(source);
        }
        label.title = parts.join(" ");
        label
    }
}

/// The builder is also used by the sheet list. Read live data only on
/// the owning thread, and never keep a reference into the live drawing.
pub(crate) fn current(layout: PlanRef<'_>, item: PlanRef<'_>) -> Caption {
    if !on_editor_thread()
        || !matches!(
            item.text(c"kind").to_bytes(),
            b"plan" | b"elevation" | b"view3d"
        )
    {
        return Caption::stored(item);
    }
    let file = DrawingPath::current(&app());
    Caption::resolve(
        layout.field(c"titleBlock"),
        unsafe { PlanRef::from_raw(plan()) },
        item,
        &String::from_utf16_lossy(path_leaf(file.units())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> json::Owned {
        json::Owned::from_bytes(br#"{
          "levels":[{"id":"one","name":"Floor 1"},{"id":"two","name":"Floor 2"}],
          "layerSets":[{"id":"power","name":"Electrical Plan","planPosition":{"levelId":"two","cx":4,"cy":8,"zoom":1}},
             {"id":"window","name":"Window Schedules"},{"id":"roof","name":"Roof Plan"},
             {"id":"plot","name":"Plot Plan"},{"id":"ground","name":"Landscape"},
             {"id":"e","name":"Elevations"},{"id":"base","name":"Floor Plan"}],
          "cameras":[{"id":"east","name":"Courtyard","layerSetId":"e"},{"id":"ariel","name":"Site rendering"}],
          "cadBlockDefs":[{"id":"detail","name":"Eave"}]
        }"#).unwrap()
    }
    fn settings() -> json::Owned {
        json::Owned::from_bytes(br#"{"autoTitles":true}"#).unwrap()
    }

    #[test]
    fn filename_markers_only_match_whole_words_in_the_filename() {
        for name in [
            r"C:\new\Smith-North.house",
            "Newport.plan",
            "Jones-Renewed",
            "ProposedX.house",
            "NotExisting.house",
            "Newly built",
            "ab.plan",
            "Smith-N32",
            "Model-ABC",
            "N",
            "new/project.house",
        ] {
            assert_eq!(file_condition(name), "", "{name}");
        }
        for name in [
            "Smith-AB.house",
            "JoHn - existing.plan",
            "Riverside_AS BUILT_2026",
            "As-built.house",
            "A-AB.05.house",
        ] {
            assert_eq!(file_condition(name), "Existing", "{name}");
        }
        for name in [
            "Lee-n.house",
            "Frost_NeW_2.plan",
            "Martinez proposed",
            "D-N-Rev-1",
            "new.house",
        ] {
            assert_eq!(file_condition(name), "Proposed", "{name}");
        }
    }

    #[test]
    fn saved_view_uses_the_live_floor_and_current_set_without_mutating_the_frame() {
        let drawing = sample();
        let settings = settings();
        let mut view = json::Owned::from_bytes(
            br#"{"kind":"plan","title":"First Floor Plan","levelId":"one",
                 "layerSetId":"power","followView":true,"scale":"1/4"}"#,
        )
        .unwrap();
        let show = |item: PlanRef<'_>| {
            Caption::resolve(settings.view(), drawing.view(), item, "Client-N.house").title
        };
        assert_eq!(show(view.view()), "Proposed Second Floor Electrical Plan");
        assert!(view.view().is(c"title", c"First Floor Plan") && view.view().is(c"scale", c"1/4"));
        for (set, expected) in [
            (c"roof", "Proposed Roof Plan"),
            (c"window", "Window Schedules"),
            (c"plot", "Plot Plan"),
            (c"ground", "Proposed Landscape"),
            (c"base", "Proposed First Floor Plan"),
            (c"missing", "Proposed First Floor Plan"),
        ] {
            view.edit().set_text(c"layerSetId", set);
            assert_eq!(show(view.view()), expected);
        }
    }

    #[test]
    fn empty_lists_restore_prefixes_and_scale_and_manual_modes_survive() {
        let drawing = sample();
        let mut settings = settings();
        let mut item = json::Owned::from_bytes(
            br#"{"kind":"plan","title":"First Floor Plan","levelId":"one","layerSetId":"window"}"#,
        )
        .unwrap();
        let resolve = |block: PlanRef<'_>, frame: PlanRef<'_>| {
            Caption::resolve(block, drawing.view(), frame, "Original-AB.house")
        };
        let first = resolve(settings.view(), item.view());
        assert_eq!(first.title, "Window Schedules");
        assert!(!first.show_scale);
        settings.edit().set_text(c"removeCondition", c"");
        settings.edit().set_text(c"removeScale", c"");
        options(&mut InspectorFields::default(), &mut settings);
        let second = resolve(settings.view(), item.view());
        assert_eq!(second.title, "Existing Window Schedules");
        assert!(second.show_scale);
        settings.edit().set_text(c"removeStory", c"");
        item.edit().set_text(c"condition", c"proposed");
        assert_eq!(
            resolve(settings.view(), item.view()).title,
            "Proposed First Floor Window Schedules"
        );
        let before = item.view().duplicate().unwrap();
        item.edit().set_text(c"title", c"Shop list");
        track_edit(item.edit(), before.view());
        item.edit().set_text(c"scaleMode", c"hide");
        let custom = resolve(settings.view(), item.view());
        assert_eq!(custom.title, "Shop list");
        assert!(!custom.show_scale);
        item.edit().set_text(c"titleMode", c"auto");
        item.edit().set_text(c"scaleMode", c"show");
        settings.edit().set_text(c"removeScale", c"window");
        assert!(resolve(settings.view(), item.view()).show_scale);
    }

    #[test]
    fn layer_and_view_keywords_work_independently_with_missing_and_renamed_sources() {
        let drawing = sample();
        let mut block = settings();
        block
            .edit()
            .set_text(c"removeCondition", c"elevation, site");
        let mut view = json::Owned::from_bytes(
            br#"{"kind":"elevation","cameraId":"east","title":"Courtyard"}"#,
        )
        .unwrap();
        let show =
            |frame: PlanRef<'_>| Caption::resolve(block.view(), drawing.view(), frame, "New.house");
        assert_eq!(show(view.view()).title, "Courtyard");
        view.edit().set_text(c"cameraId", c"ariel");
        view.edit().set_text(c"title", c"Site rendering");
        let label = show(view.view());
        assert_eq!(label.title, "Site rendering");
        assert!(!label.show_scale);
        view.edit().set_text(c"title", c"Courtyard at noon");
        view.edit().set_text(c"cameraId", c"gone");
        assert_eq!(show(view.view()).title, "Courtyard at noon");
        view.edit().set_text(c"titleMode", c"manual");
        view.edit().set_text(c"title", c"Front Elevation");
        assert_eq!(show(view.view()).title, "Front Elevation");
    }

    #[test]
    fn earlier_layouts_are_unchanged_and_scale_bar_is_optional_and_bounded() {
        let drawing = sample();
        let detail = json::Owned::from_bytes(
            br#"{"kind":"plan","title":"Eave","detailId":"detail","levelId":"one"}"#,
        )
        .unwrap();
        let show =
            |b: PlanRef<'_>| Caption::resolve(b, drawing.view(), detail.view(), "Smith-AB.house");
        assert_eq!(show(PlanRef::empty()).title, "Eave");
        let mut block = settings();
        assert_eq!(show(block.view()).title, "Existing Eave");
        assert!(show(block.view()).bar.is_empty());
        block.edit().set_flag(c"useScaleBar", true);
        assert_eq!(show(block.view()).bar, "\u{2015}".repeat(17));
        block.edit().set_text(c"scaleBarChar", c"=more");
        block.edit().set_number(c"scaleBarLength", 100000.);
        assert_eq!(show(block.view()).bar, "=".repeat(64));
    }
}
