//! Catalog items stay immutable. Store just the key and placement overrides.
use super::*;
const PRESETS: &CStr = c"libraryPresets";

pub(crate) fn apply_library_size(mut row: PlanEdit, options: PlanRef, id: &CStr) {
    if id.is_empty() || !options.is(c"presetSource", id) {
        return;
    }
    for key in [c"width", c"height", c"depth", c"elevation"] {
        if options.has(key) {
            row.set_number(key, options.num(key));
        }
    }
}

fn placement(row: PlanRef, source: AssetSource) -> Option<json::Owned> {
    let item = unsafe { read_catalogs(|data| data.resolve(row).duplicate()) }?;
    let mut draft = json::Owned::empty_object();
    let mut d = draft.edit();
    d.set_text(c"ref", row.text(c"ref"));
    d.set_number(c"source", source as i32 as f64);
    d.set_text(c"name", asset_name(item.view(), source as i32));
    if source == AssetSource::Style {
        let base = item.view().field(c"defaults");
        for k in [c"width", c"height", c"sill"] {
            d.set_number(k, base.num(k));
        }
    } else {
        let size = unsafe {
            read_catalogs(|data| ObjectDimensions::for_item(data.library, data.plan, item.view()))
        }
        .unwrap_or_else(|| ObjectDimensions::read(item.view()));
        size.apply(d);
    }
    Some(draft)
}

unsafe fn place(draft: PlanRef) {
    let key = draft.text(c"ref");
    let Some(source) = AssetSource::from_id(draft.num(c"source") as i32) else {
        return;
    };
    if !matches!(source, AssetSource::Object | AssetSource::Style) {
        return;
    }
    unsafe { activate_asset(draft, true) };
    let editor = app();
    let selected = if source == AssetSource::Object {
        if editor.tool.get() != PLACE {
            return;
        }
        editor.item.get()
    } else {
        editor.style.get()
    };
    if selected.is_null()
        || !unsafe {
            read_catalogs(|data| {
                data.collection(source)
                    .resolve_child(selected)
                    .is(c"id", key)
            })
        }
    {
        return;
    }
    if editor.tool_options.get().is_null() {
        editor
            .tool_options
            .set(json::Owned::empty_object().into_raw())
    }
    let mut options = unsafe { PlanEdit::from_raw(editor.tool_options.get()) };
    options.set_text(c"presetSource", key);
    for k in [c"width", c"height", c"depth", c"sill", c"elevation"] {
        if draft.has(k) {
            options.set_number(k, draft.num(k))
        }
    }
    unsafe {
        update_ui();
        redraw()
    }
}

fn save_preset(list: PlanRef, replace: Option<i32>, draft: PlanRef) -> Option<json::Owned> {
    let mut next = list.duplicate().unwrap_or_else(json::Owned::empty_array);
    if next.view().kind() != ARRAY {
        return None;
    }
    let name = draft.text(c"name").to_string_lossy().trim().to_string();
    if name.is_empty()
        || name.len() > 128
        || next.view().children().enumerate().any(|(i, x)| {
            Some(i as i32) != replace
                && x.text(c"name")
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&name)
        })
    {
        return None;
    }
    let mut clean = draft.duplicate()?;
    clean.edit().set_text(c"name", &CString::new(name).ok()?);
    clean.edit().unset(c"next");
    if let Some(i) = replace {
        next.edit().exchange(i, clean)?;
    } else {
        next.edit().append_owned(clean);
    }
    if next.view().count() > 256 {
        return None;
    }
    next.view().encode_bounded(128 * 1024)?;
    Some(next)
}

pub(super) unsafe fn edit_asset(row: PlanRef, which: i32, index: Option<i32>) {
    let Some(source) = AssetSource::from_id(row.num(c"source") as i32) else {
        return;
    };
    if source.replacement_group().is_none() {
        let key = row.text(c"ref").to_owned();
        if key.is_empty() {
            return;
        }
        unsafe {
            match which {
                47 => crate::materials::save_to_catalog(Some(key)),
                45 if source == AssetSource::User => {
                    catalog_item_action(key.as_ptr().cast_mut(), false)
                }
                _ => crate::materials::library_finish(key, which == 46),
            }
        }
        return;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let Some(mut draft) = (if index.is_some() {
        row.duplicate()
    } else {
        placement(row, source)
    }) else {
        return;
    };
    if index.is_none() && which == 47 {
        let copy = CString::new(format!(
            "{} copy",
            draft.view().text(c"name").to_string_lossy()
        ))
        .unwrap();
        draft.edit().set_text(c"name", &copy);
    }
    draft.edit().set_text(
        c"next",
        if which == 47 || index.is_some() {
            c"save"
        } else {
            c"place"
        },
    );
    let mut f = InspectorFields::default();
    let p = wide_str!("Object");
    f.add(p, c"name", wide_str!("Preset name"), LABEL);
    for (k, label) in [
        (c"width", &wide_str!("Width")[..]),
        (c"height", &wide_str!("Height")[..]),
        (c"depth", &wide_str!("Depth")[..]),
        (c"elevation", &wide_str!("Elevation")[..]),
        (c"sill", &wide_str!("Sill")[..]),
    ] {
        if draft.view().has(k) {
            let offset = k == c"elevation" || k == c"sill";
            f.add(p, k, label, if offset { DISTANCE } else { POSITIVE })
                .range(
                    draft.view().num(k),
                    if offset { -1200. } else { 0.01 },
                    12000.,
                );
        }
    }
    f.add(p, c"next", wide_str!("On OK"), CHOICE)
        .options(c"place=Place in plan|save=Save to My Library|both=Save and place");
    f.add(p, c"info", wide_str!("Catalog"), READ_FIELD)
        .options(c"Original items stay unchanged.");
    let stamp = unsafe { PlanRef::from_raw(app().prefs.get()) }
        .field(PRESETS)
        .stamp(0);
    loop {
        if !unsafe { f.edit(wide_str!("Object Properties"), &mut draft) && mark.current() } {
            return;
        }
        if !draft.view().is(c"next", c"place") {
            let list = unsafe { PlanRef::from_raw(app().prefs.get()) }.field(PRESETS);
            if list.stamp(0) != stamp {
                unsafe { notice(wide_ptr!("My Library changed. Open the item again.")) };
                return;
            }
            let Some(next) = save_preset(list, index, draft.view()) else {
                unsafe {
                    notice(wide_ptr!(
                        "Use a unique preset name. My Library holds up to 256 objects."
                    ))
                };
                continue;
            };
            if !crate::toolbars::save_profile_changes(|mut prefs| prefs.replace(PRESETS, next)) {
                unsafe { notice(wide_ptr!("Could not save My Library.")) };
                return;
            }
        }
        if !draft.view().is(c"next", c"save") {
            unsafe { place(draft.view()) }
        }
        break;
    }
}

pub(crate) unsafe fn personal_library() {
    let Some(data) = unsafe { PlanRef::from_raw(app().prefs.get()) }
        .field(PRESETS)
        .duplicate()
    else {
        unsafe {
            notice(wide_ptr!(
                "Right-click an object in the Library Browser and choose Save Copy to My Library."
            ))
        };
        return;
    };
    let rows = data
        .view()
        .children()
        .enumerate()
        .map(|(i, row)| ListChoice::new(row.text(c"name"), row.text(c"ref"), i as i32, true))
        .collect();
    let idx = unsafe {
        ChoicePrompt::new(wide_str!("My Library"), rows, 0, wide_str!("Choose")).show(null_mut())
    };
    if idx < 0 {
        return;
    }
    let buttons = vec![
        ListChoice::new(c"Place in Plan", c"Use the saved dimensions.", 1, true),
        ListChoice::new(c"Edit...", c"Change the saved preset.", 2, true),
        ListChoice::new(c"Remove...", c"Keep existing objects in drawings.", 3, true),
    ];
    let op = unsafe {
        ChoicePrompt::new(wide_str!("My Library"), buttons, 0, wide_str!("Continue"))
            .show(null_mut())
    };
    if op == 3
        && unsafe {
            native_prompt(
                app().main.get(),
                wide_ptr!("Remove this preset from My Library?"),
                wide_ptr!("My Library"),
                36,
            )
        } != 6
    {
        return;
    }
    if unsafe { PlanRef::from_raw(app().prefs.get()) }
        .field(PRESETS)
        .stamp(0)
        != data.view().stamp(0)
    {
        return;
    }
    match op {
        1 => unsafe { place(data.view().at(idx)) },
        2 => unsafe { edit_asset(data.view().at(idx), 45, Some(idx)) },
        3 => {
            if !crate::toolbars::save_profile_changes(|mut p| {
                p.field(PRESETS).remove(idx);
                if p.view().field(PRESETS).count() == 0 {
                    p.unset(PRESETS)
                }
            }) {
                unsafe { notice(wide_ptr!("Could not update My Library.")) }
            }
        }
        _ => {}
    }
}

#[test]
fn preset_copies_keep_the_source_and_target_separate() {
    let initial = json::Owned::from_bytes(br#"{"ref":"oak","name":"Chair","width":31}"#).unwrap();
    let saved = save_preset(PlanRef::empty(), None, initial.view()).unwrap();
    assert!(save_preset(saved.view(), None, initial.view()).is_none());
    let mut settings = initial.view().duplicate().unwrap();
    settings.edit().set_text(c"presetSource", c"oak");
    let mut row = json::Owned::empty_object();
    apply_library_size(row.edit(), settings.view(), c"pine");
    assert!(!row.view().has(c"width"));
    apply_library_size(row.edit(), settings.view(), c"oak");
    assert_eq!(row.view().num(c"width"), 31.);
    assert_eq!(saved.view().at(0).num(c"width"), 31.);
}
