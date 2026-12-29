//! Construction Assemblies: one definition for details, schedules and quantities.
//!
//! A wall assembly names a wall type and keeps no layers of its own. Floor and
//! roof assemblies own their layers, and levels point to them. Every link is a
//! permanent ID, so marks can be changed or reordered freely.
mod dialog;
mod model;
mod output;
#[cfg(test)]
mod tests;

pub(crate) use model::{
    assembly_layers, assembly_of, assembly_title, clean, fit_roofs, has_type, keep_layer_ids,
    layer_label, put_assembly,
};
pub(crate) use output::{
    add_definitions, add_structure, is_schedule, nominal_total, part_schedule, price_link,
    schedule_rows, token_text, wall_part, Part,
};
pub(crate) use model::{assembly_name, has_level_link, level_link, LevelLink};

/// # Safety
/// Run on the editor thread with no borrow of the drawing.
pub(crate) unsafe fn show() {
    unsafe { dialog::show() }
}
