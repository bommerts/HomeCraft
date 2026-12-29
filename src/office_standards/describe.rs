//! Puts an item into words, for the before and after panes.
use super::*;

const LINE_LIMIT: usize = 400;
const CLIP: usize = 160;

fn clip(text: &str) -> String {
    let mut out: String = text.chars().take(CLIP).collect();
    if text.chars().nth(CLIP).is_some() {
        out += "...";
    }
    out
}

/// Turn a field name such as `textSize` into "Text size".
fn words(key: &str) -> String {
    let mut out = String::new();
    for c in key.chars().take(60) {
        if out.is_empty() {
            out.extend(c.to_uppercase());
        } else if c.is_uppercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(if matches!(c, '-' | '_') { ' ' } else { c });
        }
    }
    out
}

fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn scalar(node: PlanRef<'_>) -> String {
    match node.kind() {
        STRING if node.as_text().to_bytes().starts_with(b"data:") => "(picture)".into(),
        STRING => clip(&string(node.as_text())),
        NUMBER => number(node.scalar_number()),
        J_BOOL => if node.scalar_number() != 0. { "Yes" } else { "No" }.into(),
        _ => "None".into(),
    }
}

fn flatten(node: PlanRef<'_>, lead: &str, depth: usize, out: &mut Vec<String>) {
    for (i, field) in node.children().enumerate() {
        if out.len() >= LINE_LIMIT || depth > 12 {
            return;
        }
        let name = match field.key() {
            Some(key) if key == c"id" => continue,
            Some(key) => words(&string(key)),
            None => format!("{}", i + 1),
        };
        let name = if lead.is_empty() { name } else { format!("{lead}, {name}") };
        if matches!(field.kind(), ARRAY | OBJECT) {
            flatten(field, &name, depth + 1, out);
        } else {
            out.push(format!("{name}: {}", scalar(field)));
        }
    }
}

fn text_lines(text: &CStr) -> Vec<String> {
    string(text).lines().take(LINE_LIMIT).map(str::to_owned).collect()
}

fn material_name(stock: PlanRef<'_>, content: PlanRef<'_>, id: &CStr) -> String {
    let own = content.field(c"customMaterials").find_id(id);
    let row = if own.is_null() { stock.field(c"materials").find_id(id) } else { own };
    let name = row.text(c"name");
    if name.is_empty() { words(&string(id)) } else { clip(&string(name)) }
}

/// One line for each layer, and then its other settings.
fn layer_lines(
    stock: PlanRef<'_>,
    content: PlanRef<'_>,
    layers: PlanRef<'_>,
) -> (Vec<String>, Vec<String>) {
    const SETTINGS: [(&CStr, &str); 11] = [
        (c"role", "Role"),
        (c"stud", "Stud"),
        (c"spacing", "Spacing"),
        (c"area", "Measured on"),
        (c"insulation", "Insulation"),
        (c"r", "R-value"),
        (c"code", "Reference"),
        (c"note", "Note"),
        (c"unitCost", "Unit cost"),
        (c"costUnit", "Cost unit"),
        (c"costCode", "Cost code"),
    ];
    let (mut lines, mut settings) = (vec![], vec![]);
    for (i, layer) in layers.children().take(100).enumerate() {
        lines.push(format!(
            "{} in, {} ({})",
            number(layer.num(c"thickness")),
            clip(&string(layer.text(c"name"))),
            material_name(stock, content, layer.text(c"material"))
        ));
        for (key, label) in SETTINGS.iter().filter(|(key, _)| layer.has(key)) {
            settings.push(format!("Layer {}, {label}: {}", i + 1, scalar(layer.field(key))));
        }
    }
    (lines, settings)
}

pub(super) fn describe(stock: PlanRef<'_>, kind: Kind, content: PlanRef<'_>) -> Vec<String> {
    let mut out = vec![];
    match kind {
        Kind::Macro => {
            if content.field(c"value").kind() == STRING {
                if content.flag(smart_macros::LIVE) {
                    out.push("Live expression:".into());
                }
                out.extend(text_lines(content.text(c"value")));
            } else {
                out.push("Imported expression that has to be rewritten by hand:".into());
                out.extend(text_lines(content.field(c"source").text(c"text")));
            }
        }
        Kind::WallType => {
            let row = content.field(c"walls").at(0);
            let layers = row.field(c"layers");
            let (lines, settings) = layer_lines(stock, content, layers);
            out.extend(lines);
            out.push(format!("Total thickness: {} in", number(wall_width(row))));
            if let Some(mut rest) = row.duplicate() {
                rest.edit().unset(c"layers");
                flatten(rest.view(), "", 0, &mut out);
            }
            out.extend(settings);
        }
        Kind::Assembly => {
            let row = content.field(c"walls").at(0);
            out.push(format!("Type: {}", words(&string(row.text(c"kind")))));
            if wall_assembly(kind, content) {
                let wall = content.field(c"wallTypes").find_id(row.text(c"typeId"));
                out.push(format!("Wall type: {}", clip(&string(wall.text(c"name")))));
            }
            for (key, label) in
                [(c"name", "Name"), (c"description", "Description"), (c"code", "Reference")]
            {
                if row.has(key) {
                    out.push(format!("{label}: {}", scalar(row.field(key))));
                }
            }
            let (lines, settings) = layer_lines(stock, content, row.field(c"layers"));
            out.extend(lines);
            out.extend(settings);
        }
        Kind::LayerSet => {
            for field in content.field(c"overrides").children().take(LINE_LIMIT) {
                let Some(key) = field.key() else { continue };
                let own = key.to_bytes_with_nul().strip_prefix(b"user:");
                let own = own.and_then(|id| CStr::from_bytes_with_nul(id).ok());
                let row = match own {
                    Some(id) => content.field(c"userLayers").find_id(id),
                    None => stock.field(c"layers").find_id(key),
                };
                let name = match string(row.text(c"name")) {
                    name if name.is_empty() => words(&string(key)),
                    name => clip(&name),
                };
                let shown = field.scalar_number() != 0.;
                out.push(format!("{name}: {}", if shown { "shown" } else { "hidden" }));
            }
            out.sort();
            if out.is_empty() {
                out.push("Every layer uses its normal setting.".into());
            }
        }
        Kind::Detail => {
            let def = definition(content);
            out.push(plural(def.field(c"shapes").count().max(0) as usize, "shape"));
            out.push(plural(def.field(c"texts").count().max(0) as usize, "text note"));
            for note in def.field(c"texts").children().take(LINE_LIMIT) {
                out.extend(text_lines(note.text(c"text")).iter().map(|line| clip(line)));
            }
        }
        Kind::Template => {
            let plan = content.field(c"plan");
            out.push(format!("Units: {}", words(&string(template_units(plan)))));
            out.extend(text_lines(content.text(c"description")));
            for (name, key) in [
                ("Floors", c"levels"),
                ("Walls", c"walls"),
                ("Doors and windows", c"openings"),
                ("Objects", c"objects"),
                ("Notes", c"annotations"),
                ("CAD details", c"cadBlockDefs"),
                ("Wall types", c"wallTypes"),
                ("Assemblies", c"assemblies"),
                ("Layer sets", c"layerSets"),
            ] {
                out.push(format!("{name}: {}", plan.field(key).count().max(0)));
            }
            out.push(format!("Sheets: {}", plan.property(c"layout.sheets").count().max(0)));
            out.push(format!("Text macros: {}", macro_list(plan).count().max(0)));
            flatten(plan.settings(), "Settings", 0, &mut out);
        }
        Kind::Note => {
            let row = content.field(c"annotations").at(0);
            out.extend(text_lines(row.text(c"text")));
            if let Some(mut rest) = row.duplicate() {
                rest.edit().unset(c"text");
                flatten(rest.view(), "", 0, &mut out);
            }
        }
        Kind::Dimensions => flatten(content.field(c"dimensions").at(0), "", 0, &mut out),
        Kind::TextDefaults => {
            let row = content.field(c"annotations").at(0);
            let styles = content.settings().field(c"textStyles");
            let style = styles.find_id(row.text(c"style")).text(c"name");
            if !style.is_empty() {
                out.push(format!("Text style: {}", clip(&string(style))));
            }
            if let Some(mut rest) = row.duplicate() {
                rest.edit().retain_fields(|key| key != c"kind" && key != c"style");
                flatten(rest.view(), "", 0, &mut out);
            }
        }
        Kind::TextStyle | Kind::NoteType => flatten(content.field(c"row"), "", 0, &mut out),
        Kind::TitleBlock => {
            flatten(content.field(c"defaults"), "Page", 0, &mut out);
            flatten(content.field(c"titleBlock"), "Title block", 0, &mut out);
            let master = content.field(c"master");
            out.push(format!("Items on every sheet: {}", master.count().max(0)));
            for item in master.children() {
                out.extend(text_lines(item.text(c"text")).iter().map(|line| clip(line)));
            }
            flatten(master, "Item", 0, &mut out);
        }
    }
    out.truncate(LINE_LIMIT);
    out
}

/// The lines that only one side has, in plain words.
pub(super) fn differences(before: &[String], after: &[String]) -> Vec<String> {
    const SHOWN: usize = 60;
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for line in before {
        *counts.entry(line).or_default() += 1;
    }
    let mut added = vec![];
    for line in after {
        let left = counts.entry(line).or_default();
        if *left > 0 {
            *left -= 1;
        } else {
            added.push(format!("Added: {}", clip(line)));
        }
    }
    let mut out = vec![];
    for line in before {
        if let Some(left) = counts.get_mut(line.as_str()).filter(|left| **left > 0) {
            *left -= 1;
            out.push(format!("Removed: {}", clip(line)));
        }
    }
    // Pair up a changed setting, so that it reads as one line.
    let label = |line: &str| line.split_once(": ").and_then(|r| r.1.split_once(": ")).map(|r| r.0.to_owned());
    let mut paired = vec![];
    for old in out {
        let name = label(&old);
        let other = name.as_ref().and_then(|name| {
            added.iter().position(|new| label(new).as_ref() == Some(name))
        });
        match (name, other) {
            (Some(name), Some(at)) => {
                let new = added.remove(at);
                let value = |line: &str| line.splitn(3, ": ").nth(2).unwrap_or("").to_owned();
                paired.push(format!("{name}: {} becomes {}", value(&old), value(&new)));
            }
            _ => paired.push(old),
        }
    }
    paired.extend(added);
    let more = paired.len().saturating_sub(SHOWN);
    paired.truncate(SHOWN);
    if more > 0 {
        paired.push(format!("and {more} more"));
    }
    paired
}
