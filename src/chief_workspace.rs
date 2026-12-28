//! Translate known Chief file command numbers, never native window messages.
//! Unknown entries stay visible for review and manual assignment.
use super::*;

fn action(id: u32) -> Option<&'static str> {
    Some(match id {
        101 => "file.new",
        102 => "file.open",
        105 => "file.save",
        106 => "cad.exportDxf",
        109 => "layout.print",
        112 => "layout.sendToLayout",
        113 => "cad.exportPlanImage",
        115 => "window.closeView",
        202 => "cad-line",
        203 => "cad-arc",
        204 => "cad.arcMode.about",
        207 => "cad-circle",
        218 => "cad-rect",
        230 => "roof-plane",
        231 => "roofs.join",
        237 => "edit.parallel",
        240 => "levels.down",
        241 => "levels.up",
        263 => "cad.import",
        265 => "edit.p2pMove",
        275 => "edit.addBreak",
        283 => "cad-spline",
        330 => "cabinet-base",
        331 => "cabinet-tall",
        332 => "cabinet-wall",
        335 => "door",
        341 => "window",
        359 => "select",
        360 => "wall",
        382 => "framing.settings",
        394 => "cameras.orthoFloorOverview",
        395 => "cameras.perspectiveOverview",
        400 => "view.refresh",
        401 => "window-zoom",
        403 => "window.zoomOut",
        404 => "view.fit",
        409 => "cad.detailManagement",
        410 => "levels.reference",
        422 => "materials.edit",
        426 => "cameras.viewDefaults",
        427 => "view.color",
        431 => "camera",
        434 => "window.swap",
        438 => "interior.library",
        439 => "edit.prefs",
        471 => "cad.blockManagement",
        474 => "view.crosshairs",
        479 => "build.rebuild",
        505 => "tools.objectSnaps",
        507 => "tools.angleSnaps",
        516 => "cabinets.defaults",
        518 => "levels.settings",
        519 => "defaults.foundation",
        520 => "electrical.defaults",
        546 => "stair-straight",
        564 => "estimating.export",
        569 => "estimating.prices",
        575 => "estimating.toMaster",
        576 => "estimating.fromMaster",
        590 => "window.zoomIn",
        644 => "edit.deleteObjects",
        648 => "annotate.autoExterior",
        650 => "edit.selectNext",
        651 => "edit.openObject",
        652 => "edit.copyPaste",
        654 => "edit.delete",
        655 => "edit.undo",
        663 => "edit.center",
        667 => "edit.redo",
        668 => "cad.toWalls",
        680 => "levels.addAbove",
        685 => "levels.change",
        686 => "layout.changePage",
        716 => "section",
        717 => "section-back-clipped",
        757 => "dim-manual",
        803 => "help.launch",
        820 => "view3d.orbit",
        821 => "view3d.pan",
        822 => "view3d.dolly",
        880 => "tools.gridSnaps",
        918 => "window.side.layers",
        20016 => "layout.draw.pageTable",
        20034 => "layout.exchangeNext",
        20035 => "layout.exchangePrev",
        20041 => "paint-eyedropper",
        20043 => "window-pan",
        20056 => "layout.nextSheet",
        20057 => "layout.prevSheet",
        20059 => "window.side.project-browser",
        20064 => "view.drawingSheet",
        20092 => "arrow",
        20093 => "annotate.tempDims",
        20105 => "file.printPreview",
        20108 => "view.grid",
        20109 => "cad.arcMode.startEndOn",
        20110 => "cad.arcMode.center",
        20111 => "cad.arcMode.tangent",
        20122 => "edit.defaults",
        20130 => "layout.newSheet",
        20136 => "window.fillBuilding",
        20137 => "layout.insertBefore",
        20138 => "layout.deleteSheet",
        20150 => "view3d.spin",
        20168 => "defaults.generalWall",
        20185 => "view3d.tilt",
        20187 => "view3d.keyOrbit",
        20188 => "view3d.keyTilt",
        20189 => "view3d.keyDolly",
        20190 => "view3d.keyPan",
        20194 => "edit.cut",
        20195 => "edit.copy",
        20196 => "edit.paste",
        20199 => "edit.pasteHold",
        20229 => "leader-line",
        20249 => "revision-cloud",
        20300 => "layout.addRevision",
        20301 => "layout.draw.revisionTable",
        20329 => "view.saveActive",
        20351 => "view.editActive",
        20356 => "layout.duplicateSheet",
        21000 => "foundation.build",
        23428 => "edit.selectAll",
        23431 => "cad.arcMode.free",
        23454 => "paint",
        23806 => "window.fillSelected",
        23912 => "tools.toolSearch",
        _ => return None,
    })
}
fn button(id: u32) -> Option<&'static str> {
    Some(match id {
        20221 => "family.wall",
        20218 => "family.railing",
        376 => "family.door",
        377 => "family.window",
        378 => "family.roof",
        379 => "family.framing",
        385 => "family.stairs",
        386 => "family.cabinet",
        387 => "family.electrical",
        388 => "family.dimension",
        389 => "family.text",
        398 => "family.cad",
        399 => "cad-arc",
        423 => "annotate.autoExterior",
        542 => "family.trim",
        543 => "family.floor",
        547 => "cad-rect",
        549 => "cad-circle",
        709 => "family.overview",
        710 => "family.camera",
        724 => "family.technique",
        759 => "family.walkthrough",
        760 => "cad-point",
        839 => "site.terrainSpec",
        828 => "family.elevationData",
        20030 => "family.terrainModifier",
        829 => "family.terrainFeature",
        20127 => "family.plant",
        20212 => "family.gardenBed",
        20369 => "family.grassRegion",
        20213 => "family.waterFeature",
        20214 => "family.sidewalk",
        20215 => "family.terrainWall",
        273 => "family.driveway",
        358 => "family.slab",
        20183 => "family.structure",
        _ => return action(id),
    })
}
fn section(group: &str) -> Option<&'static str> {
    Some(match group {
        "File Management" => "standard",
        "Zoom" => "view",
        "Resources" => "sideWindows",
        "Snap Toggles" => "snaps",
        "Floor Up/Down" => "floor",
        "Cameras and Navigation" | "Camera Tools" => "3d",
        "Ray Trace" => "rendering",
        "Edit" | "Edit Modes" => "edit",
        "Plan Setup" => "planView",
        "Page Management" => "layoutViews",
        "Architectural Features" | "Architectural Tools" => "architectural",
        "Annotate" | "Annotations & CAD" | "Arc Creation Modes" => "annotation",
        "Terrain Features" => "terrain",
        "Terrain" => "extendedBuild",
        "Layout" => "pages",
        "Materials List" => "materialsList",
        "Toggle Modes" => "view",
        "Active Saved Plans"
        | "Active Saved Plan Views"
        | "Saved Plan Views"
        | "Active Default Set Control"
        | "Active Default Sets"
        | "Active Default Set Control Toolbar"
        | "Active Layer Set Control Toolbar" => "viewTab",
        _ => return None,
    })
}
impl Input {
    pub(super) fn chief_keys(&mut self, text: &str) -> Result<(), &'static str> {
        if text.contains("<!") || !text.contains("<UserHotkeys") || !text.contains("</UserHotkeys>")
        {
            return Err("Choose a Chief Architect hotkey XML export.");
        }
        let field = |part: &str, name: &str| {
            part.split_once(&format!("<{name}>"))
                .and_then(|(_, s)| s.split_once(&format!("</{name}>")))
                .map(|(s, _)| s.trim().to_string())
        };
        for part in text.split("<command>").skip(1).take(8193) {
            let Some((body, _)) = part.split_once("</command>") else {
                return Err("Incomplete hotkey XML.");
            };
            let Some(keys) = field(body, "keyCodes").filter(|s| !s.is_empty()) else {
                continue;
            };
            let id = field(body, "id")
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or("Invalid command number.")?;
            let name = action(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Chief #{id}"));
            let keys = match keys.as_str() {
                "Num++" => "NumAdd",
                "Num+-" => "NumSub",
                _ => &keys,
            };
            if keys.len() > 512 || self.len() >= 2048 {
                return Err("Too many or oversized shortcuts.");
            }
            self.keys.push((name, keys.to_owned()));
        }
        Ok(())
    }
    pub(super) fn chief_bar(&mut self, name: &str, text: &str) -> Result<(), &'static str> {
        let mut lines = text.lines().skip(3);
        let mut groups = Vec::new();
        while let Some(label) = lines.next() {
            let label = label.trim();
            if label.is_empty() || label == "Buttons" {
                break;
            }
            if label.len() > 180 || groups.len() >= 128 {
                return Err("This toolbar configuration is too large.");
            }
            let _views = lines.next().ok_or("Missing toolbar views.")?;
            let ids = lines.next().ok_or("Missing toolbar commands.")?;
            if ids.len() > 8192 {
                return Err("This toolbar has too many buttons.");
            }
            groups.push((label, ids));
        }
        let config = if groups.iter().any(|(s, _)| *s == "Terrain Features") {
            "terrain"
        } else if groups.iter().any(|(s, _)| *s == "Terrain") {
            "extended"
        } else {
            "default"
        };
        if self.configuration.is_some() {
            return Err("Select one toolbar configuration at a time.");
        }
        self.configuration = Some((name.to_owned(), config.to_string()));
        for (label, ids) in groups {
            for id in ids.split_ascii_whitespace() {
                if self.len() >= 2048 {
                    return Err("Limit the import to 2,048 entries.");
                }
                let id = id.parse::<u32>().map_err(|_| "Invalid toolbar command.")?;
                let Some(group) = section(label) else {
                    self.skipped.push(format!("{label}   Chief #{id}"));
                    continue;
                };
                let target = button(id)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Chief #{id}"));
                self.buttons.push((group.to_string(), target));
            }
        }
        Ok(())
    }
}

// Translate a small data-only subset. Never pass expressions to an interpreter.
pub(super) fn macro_value(row: PlanRef) -> Option<String> {
    let raw = row.text(c"Value").to_str().ok()?;
    let body = raw.trim();
    if body.is_empty() || raw.len() > 32768 {
        return None;
    }
    let template = |s: &str| {
        if s.contains("%(") || s.contains("% ") || s.contains("#{") {
            return None;
        }
        Some(
            s.replace("%client.name%", "%client_name%")
                .replace("%designer.company_name%", "%designer_name%")
                .replace("%owner.", "%")
                .replace("%referenced.", "%"),
        )
    };
    if !row.flag(c"ShouldEval") {
        return template(raw);
    }
    let lines: Vec<_> = body
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect();
    let core = lines
        .iter()
        .copied()
        .skip_while(|s| *s == "begin")
        .take_while(|s| !s.starts_with("rescue"))
        .collect::<Vec<_>>();
    if let [one] = core.as_slice() {
        if let Some(name) = one
            .strip_prefix("macros.")
            .filter(|s| valid_macro_name(s.as_bytes()))
        {
            return Some(format!("%{name}%"));
        }
        if one.starts_with('%')
            && one.ends_with('%')
            && one.split('%').enumerate().all(|(i, s)| {
                if i % 2 == 1 {
                    valid_macro_name(s.as_bytes())
                } else {
                    s.chars().all(|ch| "x X.-/".contains(ch))
                }
            })
        {
            return template(one);
        }
        if let Some(s) = one
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .filter(|s| !s.contains('"'))
        {
            return template(&s.replace("\\n", "\n"));
        }
    }
    if body.contains("$mados_schedule_values") {
        for line in core.iter().copied() {
            if let Some(key) = line
                .strip_prefix("macros.")
                .filter(|s| s.starts_with("MADOS_TOP_") && valid_macro_name(s.as_bytes()))
            {
                return Some(format!("%{key}%"));
            }
            if let Some((name, value)) = line.split_once('=') {
                let value = value.trim().trim_matches('"');
                if matches!(name.trim(), "channel" | "c")
                    && (2..=16).contains(&value.len())
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                {
                    return Some(format!("%schedule.{value}%"));
                }
            }
        }
    }
    for field in ["width", "height", "depth"] {
        let mode = if body.contains(&format!("obj.{field}.to_in.round.divmod(12)")) {
            "opening"
        } else if body.contains(&format!("obj.{field}.round('in')")) {
            "inch"
        } else if body.contains("nf.denominator = 16")
            && body.contains(&format!("nf.apply(obj.{field})"))
        {
            "fraction"
        } else {
            continue;
        };
        return Some(format!("%hc.{mode}.{field}%"));
    }
    if body == "(internal_area * (ceiling_elevation - floor_elevation) ).to_cu_ft" {
        return Some("%hc.room_volume%".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_workspace_formats() {
        let mut input = Input::default();
        input.read("keys.xml","<UserHotkeys><command><id>360</id><keyCodes>W, A</keyCodes></command><command><id>99999</id><keyCodes>G</keyCodes></command></UserHotkeys>").unwrap();
        assert_eq!(input.keys[0].0, "wall");
        assert!(input.keys[1].0.starts_with("Chief #"));
        input.read("One.toolbar","Chief Toolbar File: 9.0\nProduct\nff\nArchitectural Features\n0\n359 20221 376\n\nButtons\n").unwrap();
        assert_eq!(input.buttons[1].1, "family.wall");
        input.read("macros.json",r#"{"Macros":[{"Name":"alias","ShouldEval":true,"Value":"macros.project_name"},{"Name":"size","ShouldEval":true,"Value":"obj.width.round('in')"},{"Name":"unsafe","ShouldEval":true,"Value":"system('ignored')"}]}"#).unwrap();
        assert_eq!(input.notes[0].1, "%project_name%");
        assert_eq!(input.notes[1].1, "%hc.inch.width%");
        assert_eq!(input.skipped.len(), 1);
    }
    #[test]
    fn local_workspace_samples() {
        let Some(root) = std::env::var_os("HOMECRAFT_TEST_PROJECTS") else {
            return;
        };
        let library = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
        let mut seen = 0;
        for dir in [
            std::path::PathBuf::from(&root),
            std::path::PathBuf::from(&root).join("Toolbars"),
        ] {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if !(name.ends_with(".xml")
                    || name.ends_with(".toolbar")
                    || name.ends_with("MACROS.json"))
                {
                    continue;
                }
                let mut data = Input::default();
                data.read(&name, &std::fs::read_to_string(path).unwrap())
                    .unwrap();
                let mapped = data
                    .keys
                    .iter()
                    .filter(|(key, _)| !key.starts_with("Chief #"))
                    .count();
                let multi = data
                    .keys
                    .iter()
                    .filter(|(key, k)| !key.starts_with("Chief #") && k.contains(", "))
                    .count();
                eprintln!("Workspace sample {seen}: {} bindings ({mapped} mapped, {multi} sequences), {} toolbar entries, {} macro translations, {} skipped",data.keys.len(),data.buttons.len(),data.notes.len(),data.skipped.len());
                for (key, _) in data
                    .keys
                    .iter()
                    .filter(|(key, _)| !key.starts_with("Chief #"))
                {
                    let id = CString::new(key.as_str()).unwrap();
                    assert!(
                        !library.view().field(c"actions").find_id(&id).is_null(),
                        "{key}"
                    );
                }
                assert!(data.len() > 0);
                let empty = json::Owned::empty_object();
                let tables = Tables {
                    library: library.view(),
                    prefs: empty.view(),
                };
                let count = data.len();
                let review = Review::new(tables, data, empty.view(), c"plan");
                assert_eq!(review.rows.len(), count);
                eprintln!(
                    "Ready for import: {} tools, {} macros",
                    review.changes,
                    review.notes.len()
                );
                seen += 1;
            }
        }
        assert!(seen > 0);
    }
}
