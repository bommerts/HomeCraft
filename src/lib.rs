//! HomeCraft. The editor retains the C ABI for Win32 callbacks, plugins and
//! the independent regression harness. All application logic is compiled by Rust.
#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused,
    unreachable_code
)]
#![deny(static_mut_refs)]
pub use core::{
    ffi::c_void,
    mem::{offset_of, size_of, zeroed},
    ptr::null_mut,
};

/// Encode static dialog text at compile time, adding the trailing NUL.
pub const fn utf16<const N: usize>(s: &str) -> [u16; N] {
    let bytes = s.as_bytes();
    let mut out = [0; N];
    let mut i = 0;
    let mut j = 0;
    while i < bytes.len() {
        let b = bytes[i] as u32;
        i += 1;
        let (mut ch, mut tail) = if b < 128 {
            (b, 0)
        } else if b < 224 {
            (b & 31, 1)
        } else if b < 240 {
            (b & 15, 2)
        } else {
            (b & 7, 3)
        };
        while tail > 0 {
            ch = ch * 64 + (bytes[i] & 63) as u32;
            i += 1;
            tail -= 1;
        }
        if ch > 65535 {
            ch -= 65536;
            out[j] = 0xd800 + (ch >> 10) as u16;
            j += 1;
            ch = 0xdc00 + (ch & 1023);
        }
        out[j] = ch as u16;
        j += 1;
    }
    out
}
#[macro_export]
macro_rules! wide_str {
    ($s:literal) => {{
        static TEXT: [u16; $s.len() + 1] = $crate::utf16($s);
        &TEXT
    }};
}

#[macro_export]
macro_rules! wide_ptr {
    ($s:literal) => {{
        $crate::wide_str!($s).as_ptr().cast_mut()
    }};
}

#[inline]
pub fn fpclassify(nan: i32, infinite: i32, normal: i32, subnormal: i32, zero: i32, x: f64) -> i32 {
    match x.classify() {
        core::num::FpCategory::Normal => normal,
        core::num::FpCategory::Zero => zero,
        core::num::FpCategory::Nan => nan,
        core::num::FpCategory::Infinite => infinite,
        core::num::FpCategory::Subnormal => subnormal,
    }
}

/// FNV-1a over bytes or UTF-16 code units. Multiplication wraps modulo 2^64.
pub(crate) fn fnv64<T: Into<u64>>(h: u64, units: impl IntoIterator<Item = T>) -> u64 {
    units
        .into_iter()
        .fold(h, |h, unit| (h ^ unit.into()).wrapping_mul(1099511628211))
}

#[test]
fn hashing_can_resume_at_a_buffer_boundary() {
    let basis = 14695981039346656037;
    let first = fnv64(basis, *b"foo");
    assert_eq!(fnv64(first, *b"bar"), 0x85944171f73967e8);
    assert_eq!(fnv64(basis, "foobar".encode_utf16()), 0x85944171f73967e8);
}

/// Drop incomplete characters from precision-limited printf fields. Preserve
/// valid text after a truncated multibyte character, including suffixes.
#[no_mangle]
pub unsafe extern "C" fn repair_utf8(ptr: *mut i8, cap: usize, n: i32) {
    if cap == 0 || ptr.is_null() {
        return;
    }
    if n < 0 {
        *ptr = 0;
        return;
    }
    let bytes = (n as usize).min(cap - 1) + 1;
    let data = core::slice::from_raw_parts_mut(ptr.cast::<u8>(), bytes);
    let mut tail = 0;
    let mut i = 0;
    let len = data.iter().position(|&b| b == 0).unwrap_or(bytes - 1);
    while i < len {
        let (valid, skip) = match core::str::from_utf8(&data[i..len]) {
            Ok(_) => (len - i, 0),
            Err(e) => (
                e.valid_up_to(),
                e.error_len().unwrap_or(len - i - e.valid_up_to()),
            ),
        };
        if tail != i {
            data.copy_within(i..i + valid, tail);
        }
        tail += valid;
        i += valid + skip;
    }
    data[tail] = 0;
}

#[macro_export]
macro_rules! format_utf8 {
    ($dst:expr,$cap:expr,$fmt:expr $(,$arg:expr)*)=>{{
        let dst=$dst;
        let cap=$cap;
        if !dst.is_null() && cap!=0 {
            let n=$crate::snprintf(dst,cap,$fmt $(,$arg)*);
            $crate::repair_utf8(dst,cap,n);
        }
    }};
}

mod gl;
pub use gl::{init_gl, release_gl, release_texture_names};
mod gdi;
pub use gdi::*;
mod state;
pub use state::*;
mod sys;
pub use sys::*;
mod types;
pub use types::*;
mod anchors;
pub use anchors::*;
mod annotations;
pub use annotations::*;
mod archives;
pub use archives::*;
mod auto_dims;
pub use auto_dims::*;
mod binary_plan;
pub use binary_plan::*;
mod blocks;
mod details;
mod designations;
mod detail_sheets;
mod palettes;
mod inventory;
mod x_cad;
mod x_notes;
mod x_presets;
mod x_surfaces;
mod x_trim;
mod standards;
pub use standards::detail_library::route as detail_browser_input;
pub use blocks::*;
mod browsers;
pub use browsers::*;
mod cabinet_model;
pub use cabinet_model::*;
mod cabinets;
pub use cabinets::*;
mod cad;
pub use cad::*;
mod cad_edit;
pub use cad_edit::*;
mod cad_import;
pub use cad_import::*;
mod cad_walls;
pub use cad_walls::*;
mod camera_tools;
pub use camera_tools::*;
mod cameras;
pub use cameras::*;
mod chimneys;
pub use chimneys::*;
mod clipboard;
pub use clipboard::*;
mod commands;
pub use commands::*;
mod contours;
pub use contours::*;
mod corner_trim;
pub use corner_trim::*;
mod counters;
pub use counters::*;
mod decks;
pub use decks::*;
mod defaults;
pub use defaults::*;
mod dim_edit;
pub use dim_edit::*;
mod dim_tools;
pub use dim_tools::*;
mod dimensions;
pub use dimensions::*;
mod docks;
pub use docks::*;
mod dwg;
pub use dwg::*;
mod dxf;
pub use dxf::*;
mod dxf_model;
pub use dxf_model::*;
mod dxf_write;
pub use dxf_write::*;
mod edges;
pub use edges::*;
mod editor;
pub use editor::*;
mod effects;
pub use effects::*;
mod el_place;
pub use el_place::*;
mod electrical;
pub use electrical::*;
mod estimate;
pub use estimate::*;
mod files;
pub use files::*;
mod fixtures;
mod floor_import;
mod project_import;
mod pdf_read;
mod redlines;
mod insulation;
mod material_generator;
mod assistant;
mod price_import;
mod smart_macros;
mod compare;
mod property_browser;
mod view_labels;
mod construction;
mod drawing_check;
mod office_standards;
mod revisions;
mod renovation;
mod sheet_sets;
mod estimate_review;
pub use assistant::{clean_assistant_files, serve_design_agent};
pub use fixtures::*;
mod foundations;
pub use foundations::*;
mod frame_build;
pub use frame_build::*;
mod framing;
pub use framing::*;
mod generators;
pub use generators::*;
mod geometry;
pub use geometry::*;
mod ifc;
pub use ifc::*;
mod images;
pub use images::*;
mod inspector;
pub use inspector::*;
mod json;
pub use json::*;
mod landscape;
pub use landscape::*;
mod layers;
pub use layers::*;
mod layout;
pub use layout::*;
mod layout_editor;
pub use layout_editor::*;
mod layout_titles;
mod legacy;
pub use legacy::*;
mod levels;
pub use levels::*;
mod lighting;
pub use lighting::*;
mod materials;
pub use materials::*;
mod materials_list;
pub use materials_list::*;
mod measure;
pub use measure::*;
mod menus;
pub use menus::*;
mod mep;
pub use mep::*;
mod mesh;
pub use mesh::*;
mod model;
pub use model::*;
mod moldings;
pub use moldings::*;
mod movie;
pub use movie::*;
mod navigation;
pub use navigation::*;
mod notes;
pub use notes::*;
mod opening_model;
pub use opening_model::*;
mod openings;
pub use openings::*;
mod painter;
pub use painter::*;
mod pdf;
pub use pdf::*;
mod plan;
pub use plan::*;
mod plant_model;
pub use plant_model::*;
mod plants;
pub use plants::*;
mod plots;
pub use plots::*;
mod design_preview;
mod preview;
pub use preview::*;
mod railings;
pub use railings::*;
mod render;
pub use render::*;
mod render_settings;
pub use render_settings::*;
mod roofs;
pub use roofs::*;
mod rooms;
pub use rooms::*;
mod routing;
pub use routing::*;
mod scene;
pub use scene::*;
mod schedule_rows;
pub use schedule_rows::*;
mod schedules;
pub use schedules::*;
mod section_notes;
pub use section_notes::*;
mod sections;
pub use sections::*;
mod selection;
pub use selection::*;
mod settings;
pub use settings::*;
mod shadows;
pub use shadows::*;
mod sheets;
pub use sheets::*;
mod site;
pub use site::*;
mod skeleton;
pub use skeleton::*;
mod solar;
pub use solar::*;
mod spec;
pub use spec::*;
mod status;
pub use status::*;
mod stairs;
pub use stairs::*;
mod structure;
pub use structure::*;
mod survey;
pub use survey::*;
mod svg;
pub use svg::*;
mod table;
pub use table::*;
mod takeoff;
pub use takeoff::*;
mod templates;
pub use templates::*;
mod terrain;
pub use terrain::*;
mod textures;
pub use textures::*;
mod theme;
pub use theme::*;
mod toolbars;
pub use toolbars::*;
mod units;
pub use units::*;
pub mod updates;
mod view3d;
pub use view3d::*;
mod views;
pub use views::*;
mod vr;
pub use vr::*;
mod walking;
pub use walking::*;
mod walkthrough;
pub use walkthrough::*;
mod wall_edit;
pub use wall_edit::*;
mod walls;
pub use walls::*;
mod webm;
pub use webm::*;
mod webp;
pub use webp::*;

// Supply the ordinary desktop callbacks when libtest links the editor.
// The test harness runs its own main and never starts the message loop.
#[cfg(test)]
extern crate self as homecraft;
#[cfg(test)]
#[path = "main.rs"]
mod test_host;
