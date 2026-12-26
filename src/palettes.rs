//! Architectural style palettes and practical rendering presets.
//!
//! Style palettes update matching unlocked elements in the active selection
//! (windows, doors, mulled units, stairs, railings, cabinetry, and fixtures)
//! in a single undoable edit without altering placement or structural fit.
//! Rendering presets apply curated combinations of supported rendering
//! settings to the active 3D view, saved camera, or plan rendering defaults.
//!
//! Every modal entry point copies what it needs before displaying a dialog
//! and validates document, view, selection, and lock state again before
//! writing.

use crate::*;
use std::{
    collections::HashSet,
    ffi::{CStr, CString},
};

#[derive(Clone, Copy)]
struct WindowPalette {
    casing_style: &'static CStr,
    casing_width: f64,
    casing_interior: bool,
    casing_exterior: bool,
    ext_casing_style: &'static CStr,
    ext_casing_width: f64,
    sill_trim: &'static CStr,
    frame_width: f64,
    sash_width: f64,
    lites: &'static CStr,
    lite_cols: Option<f64>,
    lite_rows: Option<f64>,
    muntin_width: f64,
    top_sash_only: bool,
    hardware: &'static CStr,
    shutters_style: &'static CStr,
    lintel_interior: bool,
    lintel_exterior: bool,
    lintel_width: f64,
    lintel_extend: f64,
    frame_mat: &'static CStr,
    casing_mat: &'static CStr,
    leaf_mat: &'static CStr,
    shutter_mat: &'static CStr,
}

#[derive(Clone, Copy)]
struct DoorPalette {
    casing_style: &'static CStr,
    casing_width: f64,
    casing_interior: bool,
    casing_exterior: bool,
    ext_casing_style: &'static CStr,
    ext_casing_width: f64,
    frame_width: f64,
    hardware: &'static CStr,
    lites: &'static CStr,
    muntin_width: f64,
    lintel_interior: bool,
    lintel_exterior: bool,
    lintel_width: f64,
    lintel_extend: f64,
    leaf_mat: &'static CStr,
    frame_mat: &'static CStr,
    casing_mat: &'static CStr,
}

#[derive(Clone, Copy)]
struct StairPalette {
    stringers: &'static CStr,
    open_risers: bool,
    nosing: f64,
    tread_thickness: f64,
    rail_style: &'static CStr,
    newels: bool,
    newel_width: f64,
    baluster_width: f64,
    handrail_width: f64,
    handrail_height: f64,
    tread_mat: &'static CStr,
    riser_mat: &'static CStr,
    stringer_mat: &'static CStr,
    rail_mat: &'static CStr,
    baluster_mat: &'static CStr,
    newel_mat: &'static CStr,
    panel_mat: &'static CStr,
}

#[derive(Clone, Copy)]
struct RailingPalette {
    rail_style: &'static CStr,
    deck_style: &'static CStr,
    newels: bool,
    newel_width: f64,
    baluster_width: f64,
    baluster_spacing: f64,
    handrail_width: f64,
    handrail_height: f64,
    rail_mat: &'static CStr,
    baluster_mat: &'static CStr,
    newel_mat: &'static CStr,
    panel_mat: &'static CStr,
    deck_rail_mat: &'static CStr,
    deck_baluster_mat: &'static CStr,
}

#[derive(Clone, Copy)]
struct CabinetPalette {
    door_style: &'static CStr,
    drawer_style: &'static CStr,
    hardware: &'static CStr,
    construction: &'static CStr,
    overlay: &'static CStr,
    crown: bool,
    light_rail: bool,
    base_molding: bool,
    counter_edge: &'static CStr,
    backsplash: &'static CStr,
    box_mat: &'static CStr,
    door_mat: &'static CStr,
    hardware_mat: &'static CStr,
    countertop_mat: &'static CStr,
    backsplash_mat: &'static CStr,
    sink_mat: &'static CStr,
    faucet_mat: &'static CStr,
}

#[derive(Clone, Copy)]
struct FixturePalette {
    metal_mat: &'static CStr,
    ceramic_mat: &'static CStr,
    kitchen_sink_mat: &'static CStr,
    appliance_body_mat: &'static CStr,
    appliance_trim_mat: &'static CStr,
    fireplace_mantel_mat: &'static CStr,
    fireplace_surround_mat: &'static CStr,
    fireplace_metal_mat: &'static CStr,
    shade_mat: &'static CStr,
    plate_mat: &'static CStr,
}

#[derive(Clone, Copy)]
struct StylePalette {
    id: &'static CStr,
    name: &'static CStr,
    summary: &'static CStr,
    window: WindowPalette,
    door: DoorPalette,
    stair: StairPalette,
    railing: RailingPalette,
    cabinet: CabinetPalette,
    fixture: FixturePalette,
}

#[derive(Clone, Copy)]
enum RenderValue {
    Text(&'static CStr),
    Num(f64),
    Flag(bool),
}

#[derive(Clone, Copy)]
struct RenderPreset {
    id: &'static CStr,
    name: &'static CStr,
    technique: &'static CStr,
    summary: &'static CStr,
    fields: &'static [(&'static CStr, RenderValue)],
}

const STYLE_PALETTES: [StylePalette; 10] = [
    StylePalette {
        id: c"modern-minimalist",
        name: c"Modern Minimalist",
        summary: c"Slim black frames, flush slab doors and frameless white cabinetry, open white-oak stairs with glass rails, matte black fixtures.",
        window: WindowPalette {
            casing_style: c"none",
            casing_width: 2.0,
            casing_interior: false,
            casing_exterior: false,
            ext_casing_style: c"none",
            ext_casing_width: 2.0,
            sill_trim: c"none",
            frame_width: 1.0,
            sash_width: 1.25,
            lites: c"none",
            lite_cols: None,
            lite_rows: None,
            muntin_width: 0.625,
            top_sash_only: false,
            hardware: c"black",
            shutters_style: c"none",
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            frame_mat: c"window-frame-black",
            casing_mat: c"trim-black",
            leaf_mat: c"window-frame-black",
            shutter_mat: c"paint-ext-black",
        },
        door: DoorPalette {
            casing_style: c"flat",
            casing_width: 2.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 2.0,
            frame_width: 1.25,
            hardware: c"black",
            lites: c"none",
            muntin_width: 0.625,
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            leaf_mat: c"door-black",
            frame_mat: c"trim-black",
            casing_mat: c"trim-black",
        },
        stair: StairPalette {
            stringers: c"center",
            open_risers: true,
            nosing: 0.25,
            tread_thickness: 2.0,
            rail_style: c"glass",
            newels: false,
            newel_width: 2.5,
            baluster_width: 0.75,
            handrail_width: 2.0,
            handrail_height: 1.5,
            tread_mat: c"wood-white-oak",
            riser_mat: c"paint-white",
            stringer_mat: c"metal-black",
            rail_mat: c"metal-black",
            baluster_mat: c"metal-black",
            newel_mat: c"metal-black",
            panel_mat: c"glass-clear",
        },
        railing: RailingPalette {
            rail_style: c"glass",
            deck_style: c"glass",
            newels: true,
            newel_width: 2.5,
            baluster_width: 0.75,
            baluster_spacing: 4.0,
            handrail_width: 2.0,
            handrail_height: 1.5,
            rail_mat: c"metal-black",
            baluster_mat: c"metal-black",
            newel_mat: c"metal-black",
            panel_mat: c"glass-clear",
            deck_rail_mat: c"metal-black",
            deck_baluster_mat: c"metal-black",
        },
        cabinet: CabinetPalette {
            door_style: c"slab",
            drawer_style: c"slab",
            hardware: c"bar",
            construction: c"frameless",
            overlay: c"full",
            crown: false,
            light_rail: false,
            base_molding: false,
            counter_edge: c"square",
            backsplash: c"full",
            box_mat: c"cabinet-white",
            door_mat: c"cabinet-white",
            hardware_mat: c"metal-black",
            countertop_mat: c"counter-quartz-white",
            backsplash_mat: c"tile-subway-white",
            sink_mat: c"metal-stainless",
            faucet_mat: c"metal-black",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-black",
            ceramic_mat: c"porcelain-white",
            kitchen_sink_mat: c"metal-stainless",
            appliance_body_mat: c"metal-stainless",
            appliance_trim_mat: c"metal-black",
            fireplace_mantel_mat: c"wood-white-oak",
            fireplace_surround_mat: c"concrete-polished",
            fireplace_metal_mat: c"metal-black",
            shade_mat: c"fabric-white",
            plate_mat: c"plastic-white",
        },
    },
    StylePalette {
        id: c"craftsman",
        name: c"Arts and Crafts (Craftsman)",
        summary: c"Wide craftsman casing with lintels, bronze windows with upper grids, solid oak stairs, inset cherry shaker cabinets, oil-rubbed bronze fixtures.",
        window: WindowPalette {
            casing_style: c"craftsman",
            casing_width: 4.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"craftsman",
            ext_casing_width: 4.5,
            sill_trim: c"both",
            frame_width: 1.75,
            sash_width: 1.75,
            lites: c"craftsman",
            lite_cols: None,
            lite_rows: None,
            muntin_width: 0.875,
            top_sash_only: true,
            hardware: c"bronze",
            shutters_style: c"none",
            lintel_interior: true,
            lintel_exterior: true,
            lintel_width: 5.0,
            lintel_extend: 1.5,
            frame_mat: c"window-frame-bronze",
            casing_mat: c"trim-wood",
            leaf_mat: c"window-frame-bronze",
            shutter_mat: c"wood-cedar",
        },
        door: DoorPalette {
            casing_style: c"craftsman",
            casing_width: 4.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"craftsman",
            ext_casing_width: 4.5,
            frame_width: 1.75,
            hardware: c"bronze",
            lites: c"craftsman",
            muntin_width: 0.875,
            lintel_interior: true,
            lintel_exterior: true,
            lintel_width: 5.0,
            lintel_extend: 1.5,
            leaf_mat: c"door-oak",
            frame_mat: c"trim-wood",
            casing_mat: c"trim-wood",
        },
        stair: StairPalette {
            stringers: c"closed",
            open_risers: false,
            nosing: 1.25,
            tread_thickness: 1.25,
            rail_style: c"balusters",
            newels: true,
            newel_width: 5.0,
            baluster_width: 1.5,
            handrail_width: 3.0,
            handrail_height: 2.0,
            tread_mat: c"wood-oak",
            riser_mat: c"wood-oak",
            stringer_mat: c"wood-oak",
            rail_mat: c"wood-oak",
            baluster_mat: c"wood-oak",
            newel_mat: c"wood-oak",
            panel_mat: c"wood-oak",
        },
        railing: RailingPalette {
            rail_style: c"balusters",
            deck_style: c"balusters",
            newels: true,
            newel_width: 5.0,
            baluster_width: 1.5,
            baluster_spacing: 4.0,
            handrail_width: 3.0,
            handrail_height: 2.0,
            rail_mat: c"wood-oak",
            baluster_mat: c"wood-oak",
            newel_mat: c"wood-oak",
            panel_mat: c"wood-oak",
            deck_rail_mat: c"wood-oak",
            deck_baluster_mat: c"wood-oak",
        },
        cabinet: CabinetPalette {
            door_style: c"shaker",
            drawer_style: c"shaker",
            hardware: c"cup",
            construction: c"framed",
            overlay: c"inset",
            crown: true,
            light_rail: true,
            base_molding: true,
            counter_edge: c"eased",
            backsplash: c"full",
            box_mat: c"cabinet-cherry",
            door_mat: c"cabinet-cherry",
            hardware_mat: c"metal-bronze",
            countertop_mat: c"counter-soapstone",
            backsplash_mat: c"tile-zellige-green",
            sink_mat: c"porcelain-biscuit",
            faucet_mat: c"metal-bronze",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-bronze",
            ceramic_mat: c"porcelain-biscuit",
            kitchen_sink_mat: c"porcelain-biscuit",
            appliance_body_mat: c"metal-stainless",
            appliance_trim_mat: c"metal-bronze",
            fireplace_mantel_mat: c"wood-oak",
            fireplace_surround_mat: c"stone-river-rock",
            fireplace_metal_mat: c"metal-bronze",
            shade_mat: c"fabric-cream",
            plate_mat: c"metal-bronze",
        },
    },
    StylePalette {
        id: c"coastal-new-england",
        name: c"Coastal New England",
        summary: c"Crisp white colonial trim, slate-blue louvered shutters, driftwood treads with white risers, blue-gray shaker cabinets, polished nickel fixtures.",
        window: WindowPalette {
            casing_style: c"colonial",
            casing_width: 3.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"colonial",
            ext_casing_width: 3.5,
            sill_trim: c"both",
            frame_width: 1.5,
            sash_width: 1.5,
            lites: c"colonial",
            lite_cols: Some(2.0),
            lite_rows: Some(2.0),
            muntin_width: 0.75,
            top_sash_only: false,
            hardware: c"nickel",
            shutters_style: c"louvered",
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            frame_mat: c"window-frame-white",
            casing_mat: c"trim-white",
            leaf_mat: c"window-frame-white",
            shutter_mat: c"paint-ext-slate-blue",
        },
        door: DoorPalette {
            casing_style: c"colonial",
            casing_width: 3.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"colonial",
            ext_casing_width: 3.5,
            frame_width: 1.5,
            hardware: c"nickel",
            lites: c"colonial",
            muntin_width: 0.75,
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            leaf_mat: c"door-navy",
            frame_mat: c"trim-white",
            casing_mat: c"trim-white",
        },
        stair: StairPalette {
            stringers: c"closed",
            open_risers: false,
            nosing: 1.0,
            tread_thickness: 1.125,
            rail_style: c"balusters",
            newels: true,
            newel_width: 4.0,
            baluster_width: 1.25,
            handrail_width: 2.5,
            handrail_height: 1.75,
            tread_mat: c"wood-driftwood",
            riser_mat: c"trim-white",
            stringer_mat: c"trim-white",
            rail_mat: c"wood-driftwood",
            baluster_mat: c"trim-white",
            newel_mat: c"trim-white",
            panel_mat: c"trim-white",
        },
        railing: RailingPalette {
            rail_style: c"balusters",
            deck_style: c"balusters",
            newels: true,
            newel_width: 4.0,
            baluster_width: 1.25,
            baluster_spacing: 4.0,
            handrail_width: 2.5,
            handrail_height: 1.75,
            rail_mat: c"wood-driftwood",
            baluster_mat: c"trim-white",
            newel_mat: c"trim-white",
            panel_mat: c"trim-white",
            deck_rail_mat: c"trim-white",
            deck_baluster_mat: c"trim-white",
        },
        cabinet: CabinetPalette {
            door_style: c"shaker",
            drawer_style: c"shaker",
            hardware: c"knob",
            construction: c"framed",
            overlay: c"full",
            crown: true,
            light_rail: false,
            base_molding: true,
            counter_edge: c"eased",
            backsplash: c"full",
            box_mat: c"cabinet-white",
            door_mat: c"cabinet-blue-gray",
            hardware_mat: c"metal-nickel-polished",
            countertop_mat: c"counter-quartz-calacatta",
            backsplash_mat: c"tile-subway-white",
            sink_mat: c"porcelain-white",
            faucet_mat: c"metal-nickel-polished",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-nickel-polished",
            ceramic_mat: c"porcelain-white",
            kitchen_sink_mat: c"porcelain-white",
            appliance_body_mat: c"metal-stainless",
            appliance_trim_mat: c"metal-chrome",
            fireplace_mantel_mat: c"trim-white",
            fireplace_surround_mat: c"brick-painted-white",
            fireplace_metal_mat: c"metal-nickel-polished",
            shade_mat: c"fabric-linen",
            plate_mat: c"plastic-white",
        },
    },
    StylePalette {
        id: c"classic-colonial",
        name: c"Classic Colonial",
        summary: c"6-over-6 colonial lites, brickmould exterior and black panel shutters, mahogany and cream stairs, raised-panel cream cabinetry, warm brass fixtures.",
        window: WindowPalette {
            casing_style: c"colonial",
            casing_width: 4.0,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"brickmould",
            ext_casing_width: 2.25,
            sill_trim: c"both",
            frame_width: 1.5,
            sash_width: 1.75,
            lites: c"colonial",
            lite_cols: Some(3.0),
            lite_rows: Some(2.0),
            muntin_width: 0.75,
            top_sash_only: false,
            hardware: c"brass",
            shutters_style: c"panel",
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            frame_mat: c"window-frame-white",
            casing_mat: c"trim-cream",
            leaf_mat: c"window-frame-white",
            shutter_mat: c"paint-ext-black",
        },
        door: DoorPalette {
            casing_style: c"colonial",
            casing_width: 4.0,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"brickmould",
            ext_casing_width: 2.25,
            frame_width: 1.5,
            hardware: c"brass",
            lites: c"colonial",
            muntin_width: 0.75,
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            leaf_mat: c"door-red",
            frame_mat: c"trim-cream",
            casing_mat: c"trim-cream",
        },
        stair: StairPalette {
            stringers: c"open",
            open_risers: false,
            nosing: 1.125,
            tread_thickness: 1.125,
            rail_style: c"balusters",
            newels: true,
            newel_width: 3.75,
            baluster_width: 1.25,
            handrail_width: 2.75,
            handrail_height: 1.75,
            tread_mat: c"wood-mahogany",
            riser_mat: c"trim-cream",
            stringer_mat: c"trim-cream",
            rail_mat: c"wood-mahogany",
            baluster_mat: c"trim-cream",
            newel_mat: c"wood-mahogany",
            panel_mat: c"trim-cream",
        },
        railing: RailingPalette {
            rail_style: c"balusters",
            deck_style: c"balusters",
            newels: true,
            newel_width: 3.75,
            baluster_width: 1.25,
            baluster_spacing: 4.0,
            handrail_width: 2.75,
            handrail_height: 1.75,
            rail_mat: c"wood-mahogany",
            baluster_mat: c"trim-cream",
            newel_mat: c"wood-mahogany",
            panel_mat: c"trim-cream",
            deck_rail_mat: c"trim-cream",
            deck_baluster_mat: c"trim-cream",
        },
        cabinet: CabinetPalette {
            door_style: c"raised",
            drawer_style: c"raised",
            hardware: c"knob",
            construction: c"framed",
            overlay: c"traditional",
            crown: true,
            light_rail: true,
            base_molding: true,
            counter_edge: c"bullnose",
            backsplash: c"full",
            box_mat: c"cabinet-cream",
            door_mat: c"cabinet-cream",
            hardware_mat: c"metal-brass",
            countertop_mat: c"counter-marble",
            backsplash_mat: c"tile-mosaic-marble",
            sink_mat: c"porcelain-white",
            faucet_mat: c"metal-brass",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-brass",
            ceramic_mat: c"porcelain-white",
            kitchen_sink_mat: c"porcelain-white",
            appliance_body_mat: c"metal-stainless",
            appliance_trim_mat: c"metal-brass",
            fireplace_mantel_mat: c"trim-cream",
            fireplace_surround_mat: c"stone-marble-white",
            fireplace_metal_mat: c"metal-brass",
            shade_mat: c"fabric-cream",
            plate_mat: c"metal-brass",
        },
    },
    StylePalette {
        id: c"industrial-loft",
        name: c"Industrial Loft",
        summary: c"Factory-grid black steel openings, open walnut treads with iron stringers and cable rails, matte black slab cabinetry with concrete counters, gunmetal fixtures.",
        window: WindowPalette {
            casing_style: c"flat",
            casing_width: 2.0,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 2.0,
            sill_trim: c"none",
            frame_width: 1.25,
            sash_width: 1.25,
            lites: c"colonial",
            lite_cols: Some(3.0),
            lite_rows: Some(3.0),
            muntin_width: 0.875,
            top_sash_only: false,
            hardware: c"black",
            shutters_style: c"none",
            lintel_interior: false,
            lintel_exterior: true,
            lintel_width: 6.0,
            lintel_extend: 3.0,
            frame_mat: c"window-frame-black",
            casing_mat: c"metal-iron",
            leaf_mat: c"window-frame-black",
            shutter_mat: c"metal-iron",
        },
        door: DoorPalette {
            casing_style: c"flat",
            casing_width: 2.0,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 2.0,
            frame_width: 1.25,
            hardware: c"black",
            lites: c"colonial",
            muntin_width: 0.875,
            lintel_interior: false,
            lintel_exterior: true,
            lintel_width: 6.0,
            lintel_extend: 3.0,
            leaf_mat: c"metal-iron",
            frame_mat: c"metal-iron",
            casing_mat: c"metal-iron",
        },
        stair: StairPalette {
            stringers: c"open",
            open_risers: true,
            nosing: 0.5,
            tread_thickness: 2.0,
            rail_style: c"cable",
            newels: true,
            newel_width: 2.5,
            baluster_width: 0.75,
            handrail_width: 2.0,
            handrail_height: 1.5,
            tread_mat: c"wood-walnut",
            riser_mat: c"metal-iron",
            stringer_mat: c"metal-iron",
            rail_mat: c"metal-iron",
            baluster_mat: c"metal-stainless",
            newel_mat: c"metal-iron",
            panel_mat: c"metal-iron",
        },
        railing: RailingPalette {
            rail_style: c"cable",
            deck_style: c"cable",
            newels: true,
            newel_width: 2.5,
            baluster_width: 0.75,
            baluster_spacing: 4.0,
            handrail_width: 2.0,
            handrail_height: 1.5,
            rail_mat: c"metal-iron",
            baluster_mat: c"metal-stainless",
            newel_mat: c"metal-iron",
            panel_mat: c"metal-iron",
            deck_rail_mat: c"metal-iron",
            deck_baluster_mat: c"metal-stainless",
        },
        cabinet: CabinetPalette {
            door_style: c"slab",
            drawer_style: c"slab",
            hardware: c"bar",
            construction: c"frameless",
            overlay: c"full",
            crown: false,
            light_rail: false,
            base_molding: false,
            counter_edge: c"square",
            backsplash: c"full",
            box_mat: c"cabinet-black",
            door_mat: c"cabinet-black",
            hardware_mat: c"metal-gunmetal",
            countertop_mat: c"counter-concrete",
            backsplash_mat: c"tile-subway-black",
            sink_mat: c"metal-stainless",
            faucet_mat: c"metal-gunmetal",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-gunmetal",
            ceramic_mat: c"ceramic-black",
            kitchen_sink_mat: c"metal-stainless",
            appliance_body_mat: c"metal-black",
            appliance_trim_mat: c"metal-gunmetal",
            fireplace_mantel_mat: c"wood-walnut",
            fireplace_surround_mat: c"brick-red",
            fireplace_metal_mat: c"metal-iron",
            shade_mat: c"metal-black",
            plate_mat: c"metal-gunmetal",
        },
    },
    StylePalette {
        id: c"warm-scandinavian",
        name: c"Warm Scandinavian",
        summary: c"Bright white gridless windows, pale ash doors and open treads, frameless light oak slab cabinetry, brushed metal and crisp porcelain fixtures.",
        window: WindowPalette {
            casing_style: c"flat",
            casing_width: 2.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 2.0,
            sill_trim: c"stool-apron",
            frame_width: 1.25,
            sash_width: 1.5,
            lites: c"none",
            lite_cols: None,
            lite_rows: None,
            muntin_width: 0.625,
            top_sash_only: false,
            hardware: c"stainless",
            shutters_style: c"none",
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            frame_mat: c"window-frame-white",
            casing_mat: c"trim-white",
            leaf_mat: c"window-frame-white",
            shutter_mat: c"trim-white",
        },
        door: DoorPalette {
            casing_style: c"flat",
            casing_width: 2.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 2.0,
            frame_width: 1.25,
            hardware: c"stainless",
            lites: c"none",
            muntin_width: 0.625,
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            leaf_mat: c"wood-ash",
            frame_mat: c"trim-white",
            casing_mat: c"trim-white",
        },
        stair: StairPalette {
            stringers: c"open",
            open_risers: true,
            nosing: 0.5,
            tread_thickness: 1.5,
            rail_style: c"balusters",
            newels: true,
            newel_width: 3.0,
            baluster_width: 1.0,
            handrail_width: 2.25,
            handrail_height: 1.5,
            tread_mat: c"wood-ash",
            riser_mat: c"paint-white",
            stringer_mat: c"paint-white",
            rail_mat: c"wood-ash",
            baluster_mat: c"trim-white",
            newel_mat: c"wood-ash",
            panel_mat: c"trim-white",
        },
        railing: RailingPalette {
            rail_style: c"balusters",
            deck_style: c"horizontal",
            newels: true,
            newel_width: 3.0,
            baluster_width: 1.0,
            baluster_spacing: 4.0,
            handrail_width: 2.25,
            handrail_height: 1.5,
            rail_mat: c"wood-ash",
            baluster_mat: c"trim-white",
            newel_mat: c"wood-ash",
            panel_mat: c"trim-white",
            deck_rail_mat: c"wood-ash",
            deck_baluster_mat: c"trim-white",
        },
        cabinet: CabinetPalette {
            door_style: c"slab",
            drawer_style: c"slab",
            hardware: c"bar",
            construction: c"frameless",
            overlay: c"full",
            crown: false,
            light_rail: false,
            base_molding: false,
            counter_edge: c"eased",
            backsplash: c"4in",
            box_mat: c"cabinet-white",
            door_mat: c"cabinet-oak",
            hardware_mat: c"metal-brushed",
            countertop_mat: c"counter-solid-white",
            backsplash_mat: c"tile-zellige-white",
            sink_mat: c"porcelain-white",
            faucet_mat: c"metal-brushed",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-brushed",
            ceramic_mat: c"porcelain-white",
            kitchen_sink_mat: c"porcelain-white",
            appliance_body_mat: c"metal-white",
            appliance_trim_mat: c"metal-brushed",
            fireplace_mantel_mat: c"wood-ash",
            fireplace_surround_mat: c"stucco-white",
            fireplace_metal_mat: c"metal-black",
            shade_mat: c"fabric-white",
            plate_mat: c"plastic-white",
        },
    },
    StylePalette {
        id: c"modern-farmhouse",
        name: c"Modern Farmhouse",
        summary: c"Black sashes with wide white flat trim and cedar board shutters, oak and black-baluster stairs, sage shaker cabinets with butcher block, matte black fixtures.",
        window: WindowPalette {
            casing_style: c"flat",
            casing_width: 4.0,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 3.5,
            sill_trim: c"both",
            frame_width: 1.5,
            sash_width: 1.5,
            lites: c"colonial",
            lite_cols: Some(2.0),
            lite_rows: Some(2.0),
            muntin_width: 0.75,
            top_sash_only: true,
            hardware: c"black",
            shutters_style: c"board",
            lintel_interior: true,
            lintel_exterior: true,
            lintel_width: 4.5,
            lintel_extend: 1.0,
            frame_mat: c"window-frame-black",
            casing_mat: c"trim-white",
            leaf_mat: c"window-frame-black",
            shutter_mat: c"wood-cedar",
        },
        door: DoorPalette {
            casing_style: c"flat",
            casing_width: 4.0,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 3.5,
            frame_width: 1.5,
            hardware: c"black",
            lites: c"colonial",
            muntin_width: 0.75,
            lintel_interior: true,
            lintel_exterior: true,
            lintel_width: 4.5,
            lintel_extend: 1.0,
            leaf_mat: c"door-black",
            frame_mat: c"trim-white",
            casing_mat: c"trim-white",
        },
        stair: StairPalette {
            stringers: c"closed",
            open_risers: false,
            nosing: 1.0,
            tread_thickness: 1.25,
            rail_style: c"balusters",
            newels: true,
            newel_width: 4.5,
            baluster_width: 0.875,
            handrail_width: 2.5,
            handrail_height: 1.75,
            tread_mat: c"wood-oak",
            riser_mat: c"trim-white",
            stringer_mat: c"trim-white",
            rail_mat: c"wood-oak",
            baluster_mat: c"metal-black",
            newel_mat: c"trim-white",
            panel_mat: c"trim-white",
        },
        railing: RailingPalette {
            rail_style: c"balusters",
            deck_style: c"metal",
            newels: true,
            newel_width: 4.5,
            baluster_width: 0.875,
            baluster_spacing: 4.0,
            handrail_width: 2.5,
            handrail_height: 1.75,
            rail_mat: c"wood-oak",
            baluster_mat: c"metal-black",
            newel_mat: c"trim-white",
            panel_mat: c"trim-white",
            deck_rail_mat: c"metal-black",
            deck_baluster_mat: c"metal-black",
        },
        cabinet: CabinetPalette {
            door_style: c"shaker",
            drawer_style: c"shaker",
            hardware: c"cup",
            construction: c"framed",
            overlay: c"full",
            crown: true,
            light_rail: false,
            base_molding: true,
            counter_edge: c"eased",
            backsplash: c"full",
            box_mat: c"cabinet-sage",
            door_mat: c"cabinet-sage",
            hardware_mat: c"metal-black",
            countertop_mat: c"counter-butcher-block",
            backsplash_mat: c"tile-subway-white",
            sink_mat: c"porcelain-white",
            faucet_mat: c"metal-black",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-black",
            ceramic_mat: c"porcelain-white",
            kitchen_sink_mat: c"porcelain-white",
            appliance_body_mat: c"metal-stainless",
            appliance_trim_mat: c"metal-black",
            fireplace_mantel_mat: c"wood-cedar",
            fireplace_surround_mat: c"brick-painted-white",
            fireplace_metal_mat: c"metal-black",
            shade_mat: c"fabric-linen",
            plate_mat: c"plastic-white",
        },
    },
    StylePalette {
        id: c"mid-century-modern",
        name: c"Mid-Century Modern",
        summary: c"Bronze-framed gridless windows, teak and walnut doors, open walnut stairs with bronze horizontal rails, frameless walnut slab cabinetry, warm brass fixtures.",
        window: WindowPalette {
            casing_style: c"flat",
            casing_width: 2.0,
            casing_interior: true,
            casing_exterior: false,
            ext_casing_style: c"none",
            ext_casing_width: 2.0,
            sill_trim: c"none",
            frame_width: 1.25,
            sash_width: 1.25,
            lites: c"none",
            lite_cols: None,
            lite_rows: None,
            muntin_width: 0.625,
            top_sash_only: false,
            hardware: c"bronze",
            shutters_style: c"none",
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            frame_mat: c"window-frame-bronze",
            casing_mat: c"wood-walnut",
            leaf_mat: c"window-frame-bronze",
            shutter_mat: c"wood-walnut",
        },
        door: DoorPalette {
            casing_style: c"flat",
            casing_width: 2.25,
            casing_interior: true,
            casing_exterior: false,
            ext_casing_style: c"none",
            ext_casing_width: 2.0,
            frame_width: 1.25,
            hardware: c"brass",
            lites: c"none",
            muntin_width: 0.625,
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            leaf_mat: c"wood-teak",
            frame_mat: c"wood-walnut",
            casing_mat: c"wood-walnut",
        },
        stair: StairPalette {
            stringers: c"center",
            open_risers: true,
            nosing: 0.25,
            tread_thickness: 2.0,
            rail_style: c"middle",
            newels: true,
            newel_width: 2.5,
            baluster_width: 1.0,
            handrail_width: 2.5,
            handrail_height: 1.5,
            tread_mat: c"wood-walnut",
            riser_mat: c"wood-walnut",
            stringer_mat: c"metal-bronze",
            rail_mat: c"wood-walnut",
            baluster_mat: c"metal-bronze",
            newel_mat: c"metal-bronze",
            panel_mat: c"wood-walnut",
        },
        railing: RailingPalette {
            rail_style: c"middle",
            deck_style: c"horizontal",
            newels: true,
            newel_width: 2.5,
            baluster_width: 1.0,
            baluster_spacing: 4.5,
            handrail_width: 2.5,
            handrail_height: 1.5,
            rail_mat: c"wood-walnut",
            baluster_mat: c"metal-bronze",
            newel_mat: c"metal-bronze",
            panel_mat: c"wood-walnut",
            deck_rail_mat: c"metal-bronze",
            deck_baluster_mat: c"metal-bronze",
        },
        cabinet: CabinetPalette {
            door_style: c"slab",
            drawer_style: c"slab",
            hardware: c"bar",
            construction: c"frameless",
            overlay: c"full",
            crown: false,
            light_rail: false,
            base_molding: false,
            counter_edge: c"bevel",
            backsplash: c"full",
            box_mat: c"cabinet-walnut",
            door_mat: c"cabinet-walnut",
            hardware_mat: c"metal-brass",
            countertop_mat: c"counter-quartz-white",
            backsplash_mat: c"tile-zellige-white",
            sink_mat: c"metal-stainless",
            faucet_mat: c"metal-brass",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-brass",
            ceramic_mat: c"porcelain-white",
            kitchen_sink_mat: c"metal-stainless",
            appliance_body_mat: c"metal-stainless",
            appliance_trim_mat: c"metal-brass",
            fireplace_mantel_mat: c"wood-walnut",
            fireplace_surround_mat: c"stone-stacked-slate",
            fireplace_metal_mat: c"metal-bronze",
            shade_mat: c"fabric-white",
            plate_mat: c"metal-brass",
        },
    },
    StylePalette {
        id: c"mediterranean-villa",
        name: c"Mediterranean Villa",
        summary: c"Wood frames with diamond grids and panel shutters, travertine and terracotta stairs with wrought iron rails, espresso raised-panel cabinets, bronze and copper fixtures.",
        window: WindowPalette {
            casing_style: c"colonial",
            casing_width: 3.5,
            casing_interior: true,
            casing_exterior: false,
            ext_casing_style: c"none",
            ext_casing_width: 2.0,
            sill_trim: c"exterior",
            frame_width: 1.75,
            sash_width: 1.75,
            lites: c"diamond",
            lite_cols: None,
            lite_rows: None,
            muntin_width: 0.625,
            top_sash_only: false,
            hardware: c"bronze",
            shutters_style: c"panel",
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            frame_mat: c"window-frame-wood",
            casing_mat: c"trim-cream",
            leaf_mat: c"window-frame-wood",
            shutter_mat: c"wood-walnut",
        },
        door: DoorPalette {
            casing_style: c"colonial",
            casing_width: 3.5,
            casing_interior: true,
            casing_exterior: false,
            ext_casing_style: c"none",
            ext_casing_width: 2.0,
            frame_width: 1.75,
            hardware: c"bronze",
            lites: c"diamond",
            muntin_width: 0.625,
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            leaf_mat: c"wood-walnut",
            frame_mat: c"wood-walnut",
            casing_mat: c"trim-cream",
        },
        stair: StairPalette {
            stringers: c"closed",
            open_risers: false,
            nosing: 1.0,
            tread_thickness: 1.5,
            rail_style: c"balusters",
            newels: true,
            newel_width: 4.0,
            baluster_width: 0.75,
            handrail_width: 2.75,
            handrail_height: 1.75,
            tread_mat: c"stone-travertine",
            riser_mat: c"tile-terracotta",
            stringer_mat: c"stucco-tan",
            rail_mat: c"wood-walnut",
            baluster_mat: c"metal-iron",
            newel_mat: c"metal-iron",
            panel_mat: c"stucco-tan",
        },
        railing: RailingPalette {
            rail_style: c"balusters",
            deck_style: c"metal",
            newels: true,
            newel_width: 4.0,
            baluster_width: 0.75,
            baluster_spacing: 4.0,
            handrail_width: 2.75,
            handrail_height: 1.75,
            rail_mat: c"wood-walnut",
            baluster_mat: c"metal-iron",
            newel_mat: c"metal-iron",
            panel_mat: c"stucco-tan",
            deck_rail_mat: c"metal-iron",
            deck_baluster_mat: c"metal-iron",
        },
        cabinet: CabinetPalette {
            door_style: c"raised",
            drawer_style: c"raised",
            hardware: c"knob",
            construction: c"framed",
            overlay: c"traditional",
            crown: true,
            light_rail: true,
            base_molding: true,
            counter_edge: c"bullnose",
            backsplash: c"full",
            box_mat: c"cabinet-espresso",
            door_mat: c"cabinet-espresso",
            hardware_mat: c"metal-bronze",
            countertop_mat: c"counter-granite-brown",
            backsplash_mat: c"tile-travertine",
            sink_mat: c"metal-copper",
            faucet_mat: c"metal-bronze",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-bronze",
            ceramic_mat: c"porcelain-biscuit",
            kitchen_sink_mat: c"metal-copper",
            appliance_body_mat: c"metal-stainless",
            appliance_trim_mat: c"metal-bronze",
            fireplace_mantel_mat: c"stone-limestone",
            fireplace_surround_mat: c"stone-travertine",
            fireplace_metal_mat: c"metal-iron",
            shade_mat: c"fabric-beige",
            plate_mat: c"metal-bronze",
        },
    },
    StylePalette {
        id: c"dark-transitional",
        name: c"Dark Transitional",
        summary: c"Black prairie-grid windows with tailored gray trim, ebony and black-baluster stairs, inset navy shaker cabinets with calacatta quartz, brushed brass fixtures.",
        window: WindowPalette {
            casing_style: c"flat",
            casing_width: 3.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 3.0,
            sill_trim: c"stool-apron",
            frame_width: 1.5,
            sash_width: 1.5,
            lites: c"prairie",
            lite_cols: None,
            lite_rows: None,
            muntin_width: 0.75,
            top_sash_only: false,
            hardware: c"brass",
            shutters_style: c"none",
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            frame_mat: c"window-frame-black",
            casing_mat: c"trim-gray",
            leaf_mat: c"window-frame-black",
            shutter_mat: c"paint-ext-charcoal",
        },
        door: DoorPalette {
            casing_style: c"flat",
            casing_width: 3.5,
            casing_interior: true,
            casing_exterior: true,
            ext_casing_style: c"flat",
            ext_casing_width: 3.0,
            frame_width: 1.5,
            hardware: c"brass",
            lites: c"prairie",
            muntin_width: 0.75,
            lintel_interior: false,
            lintel_exterior: false,
            lintel_width: 4.0,
            lintel_extend: 0.0,
            leaf_mat: c"door-black",
            frame_mat: c"trim-gray",
            casing_mat: c"trim-gray",
        },
        stair: StairPalette {
            stringers: c"closed",
            open_risers: false,
            nosing: 1.0,
            tread_thickness: 1.25,
            rail_style: c"balusters",
            newels: true,
            newel_width: 4.0,
            baluster_width: 1.0,
            handrail_width: 2.75,
            handrail_height: 1.75,
            tread_mat: c"wood-ebony",
            riser_mat: c"trim-gray",
            stringer_mat: c"trim-gray",
            rail_mat: c"wood-ebony",
            baluster_mat: c"metal-black",
            newel_mat: c"wood-ebony",
            panel_mat: c"trim-gray",
        },
        railing: RailingPalette {
            rail_style: c"balusters",
            deck_style: c"metal",
            newels: true,
            newel_width: 4.0,
            baluster_width: 1.0,
            baluster_spacing: 4.0,
            handrail_width: 2.75,
            handrail_height: 1.75,
            rail_mat: c"wood-ebony",
            baluster_mat: c"metal-black",
            newel_mat: c"wood-ebony",
            panel_mat: c"trim-gray",
            deck_rail_mat: c"metal-black",
            deck_baluster_mat: c"metal-black",
        },
        cabinet: CabinetPalette {
            door_style: c"shaker",
            drawer_style: c"shaker",
            hardware: c"bar",
            construction: c"framed",
            overlay: c"inset",
            crown: true,
            light_rail: true,
            base_molding: true,
            counter_edge: c"bevel",
            backsplash: c"full",
            box_mat: c"cabinet-navy",
            door_mat: c"cabinet-navy",
            hardware_mat: c"metal-brass",
            countertop_mat: c"counter-quartz-calacatta",
            backsplash_mat: c"tile-mosaic-marble",
            sink_mat: c"porcelain-white",
            faucet_mat: c"metal-brass",
        },
        fixture: FixturePalette {
            metal_mat: c"metal-brass",
            ceramic_mat: c"porcelain-white",
            kitchen_sink_mat: c"metal-stainless",
            appliance_body_mat: c"metal-black",
            appliance_trim_mat: c"metal-brass",
            fireplace_mantel_mat: c"trim-black",
            fireplace_surround_mat: c"stone-granite-black",
            fireplace_metal_mat: c"metal-brass",
            shade_mat: c"fabric-gray",
            plate_mat: c"metal-black",
        },
    },
];

const RENDER_PRESETS: [RenderPreset; 14] = [
    RenderPreset {
        id: c"daylight-presentation",
        name: c"Daylight Presentation (Standard)",
        technique: c"standard",
        summary: c"Balanced real-time shaded view with generated sky, soft shadows, subtle ambient occlusion, reflections, and ACES tone mapping.",
        fields: &[
            (c"technique", RenderValue::Text(c"standard")),
            (c"backdrop", RenderValue::Text(c"sky")),
            (c"sky", RenderValue::Flag(true)),
            (c"clouds", RenderValue::Num(0.25)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.55)),
            (c"reflections", RenderValue::Flag(true)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(0.85)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"shadingContrast", RenderValue::Flag(true)),
            (c"exposure", RenderValue::Num(1.05)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"aces")),
            (c"daytimeAmbient", RenderValue::Num(1.05)),
            (c"interiorAmbient", RenderValue::Num(1.0)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-42.0)),
            (c"sunDirection", RenderValue::Num(40.0)),
            (c"sunIntensity", RenderValue::Num(1.1)),
            (c"sunColor", RenderValue::Text(c"#fff8ee")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.05)),
            (c"brightness", RenderValue::Num(1.0)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"photorealistic-daylight",
        name: c"Photorealistic Daylight (PBR)",
        technique: c"pbr",
        summary: c"Physically based ray tracing with AgX tone mapping, denoising, 8 diffuse bounces, natural daylight sky, and crisp sunlight.",
        fields: &[
            (c"technique", RenderValue::Text(c"pbr")),
            (c"backdrop", RenderValue::Text(c"sky")),
            (c"sky", RenderValue::Flag(true)),
            (c"clouds", RenderValue::Num(0.3)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.65)),
            (c"reflections", RenderValue::Flag(true)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.0)),
            (c"bloom", RenderValue::Flag(true)),
            (c"bloomStrength", RenderValue::Num(0.25)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.0)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"agx")),
            (c"daytimeAmbient", RenderValue::Num(1.0)),
            (c"interiorAmbient", RenderValue::Num(1.0)),
            (c"ptBounces", RenderValue::Num(8.0)),
            (c"ptTransBounces", RenderValue::Num(10.0)),
            (c"ptMaxSamples", RenderValue::Num(600.0)),
            (c"ptEnvironment", RenderValue::Num(1.1)),
            (c"ptDenoise", RenderValue::Flag(true)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-38.0)),
            (c"sunDirection", RenderValue::Num(45.0)),
            (c"sunIntensity", RenderValue::Num(1.25)),
            (c"sunColor", RenderValue::Text(c"#fffaf0")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.0)),
            (c"brightness", RenderValue::Num(1.0)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"golden-hour-exterior",
        name: c"Golden Hour Exterior (PBR)",
        technique: c"pbr",
        summary: c"Low warm late-afternoon sun, atmospheric haze, soft highlight bloom, glowing interior lights, and dramatic long shadows.",
        fields: &[
            (c"technique", RenderValue::Text(c"pbr")),
            (c"backdrop", RenderValue::Text(c"sky")),
            (c"sky", RenderValue::Flag(true)),
            (c"clouds", RenderValue::Num(0.4)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.72)),
            (c"reflections", RenderValue::Flag(true)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.0)),
            (c"bloom", RenderValue::Flag(true)),
            (c"bloomStrength", RenderValue::Num(0.55)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(true)),
            (c"depthStart", RenderValue::Num(360.0)),
            (c"depthEnd", RenderValue::Num(2400.0)),
            (c"depthOpacity", RenderValue::Num(0.22)),
            (c"depthColor", RenderValue::Text(c"#f7d4a8")),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.15)),
            (c"autoExposure", RenderValue::Flag(false)),
            (c"toneMapping", RenderValue::Text(c"aces")),
            (c"daytimeAmbient", RenderValue::Num(0.85)),
            (c"interiorAmbient", RenderValue::Num(1.2)),
            (c"ptBounces", RenderValue::Num(6.0)),
            (c"ptTransBounces", RenderValue::Num(8.0)),
            (c"ptMaxSamples", RenderValue::Num(500.0)),
            (c"ptEnvironment", RenderValue::Num(0.9)),
            (c"ptDenoise", RenderValue::Flag(true)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-14.0)),
            (c"sunDirection", RenderValue::Num(-65.0)),
            (c"sunIntensity", RenderValue::Num(1.65)),
            (c"sunColor", RenderValue::Text(c"#ffb86c")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.12)),
            (c"brightness", RenderValue::Num(1.02)),
            (c"nightLights", RenderValue::Flag(true)),
        ],
    },
    RenderPreset {
        id: c"warm-evening-interior",
        name: c"Warm Evening Interior (PBR)",
        technique: c"pbr",
        summary: c"Dusk interior ray tracing with night fixtures enabled, 10 bounces for smooth indirect light, shallow lens depth of field, and gentle bloom.",
        fields: &[
            (c"technique", RenderValue::Text(c"pbr")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#1a2233")),
            (c"clouds", RenderValue::Num(0.15)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.6)),
            (c"reflections", RenderValue::Flag(true)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.1)),
            (c"bloom", RenderValue::Flag(true)),
            (c"bloomStrength", RenderValue::Num(0.45)),
            (c"dof", RenderValue::Flag(true)),
            (c"fStop", RenderValue::Num(2.8)),
            (c"focusDistance", RenderValue::Num(0.0)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.35)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"agx")),
            (c"interiorAmbient", RenderValue::Num(1.25)),
            (c"nighttimeAmbient", RenderValue::Num(0.75)),
            (c"ptBounces", RenderValue::Num(10.0)),
            (c"ptTransBounces", RenderValue::Num(10.0)),
            (c"ptMaxSamples", RenderValue::Num(800.0)),
            (c"ptEnvironment", RenderValue::Num(0.45)),
            (c"ptNightEnvironment", RenderValue::Num(0.85)),
            (c"ptDenoise", RenderValue::Flag(true)),
            (c"sunlight", RenderValue::Flag(false)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-8.0)),
            (c"sunDirection", RenderValue::Num(-110.0)),
            (c"sunIntensity", RenderValue::Num(0.25)),
            (c"sunColor", RenderValue::Text(c"#ffd2a6")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.05)),
            (c"brightness", RenderValue::Num(1.0)),
            (c"nightLights", RenderValue::Flag(true)),
        ],
    },
    RenderPreset {
        id: c"overcast-soft-daylight",
        name: c"Overcast Soft Daylight (PBR)",
        technique: c"pbr",
        summary: c"Diffused high-cloud daylight with gentle shadows, elevated ambient fill, and neutral tone mapping for true-to-life finish evaluation.",
        fields: &[
            (c"technique", RenderValue::Text(c"pbr")),
            (c"backdrop", RenderValue::Text(c"sky")),
            (c"sky", RenderValue::Flag(true)),
            (c"clouds", RenderValue::Num(0.85)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.3)),
            (c"reflections", RenderValue::Flag(true)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.2)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.1)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"neutral")),
            (c"daytimeAmbient", RenderValue::Num(1.35)),
            (c"interiorAmbient", RenderValue::Num(1.15)),
            (c"ptBounces", RenderValue::Num(8.0)),
            (c"ptTransBounces", RenderValue::Num(8.0)),
            (c"ptMaxSamples", RenderValue::Num(500.0)),
            (c"ptEnvironment", RenderValue::Num(1.35)),
            (c"ptDenoise", RenderValue::Flag(true)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-55.0)),
            (c"sunDirection", RenderValue::Num(20.0)),
            (c"sunIntensity", RenderValue::Num(0.45)),
            (c"sunColor", RenderValue::Text(c"#e8f0ff")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(0.94)),
            (c"brightness", RenderValue::Num(1.02)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"night-architectural-drama",
        name: c"Night Architectural Drama (Standard)",
        technique: c"standard",
        summary: c"Real-time twilight exterior with deep navy sky, illuminated fixtures, moonlight elevation, strong contrast shadows, and warm bloom.",
        fields: &[
            (c"technique", RenderValue::Text(c"standard")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#0e1526")),
            (c"clouds", RenderValue::Num(0.1)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.75)),
            (c"reflections", RenderValue::Flag(true)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.15)),
            (c"bloom", RenderValue::Flag(true)),
            (c"bloomStrength", RenderValue::Num(0.65)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.2)),
            (c"autoExposure", RenderValue::Flag(false)),
            (c"toneMapping", RenderValue::Text(c"aces")),
            (c"nighttimeAmbient", RenderValue::Num(0.65)),
            (c"interiorAmbient", RenderValue::Num(1.35)),
            (c"sunlight", RenderValue::Flag(false)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-25.0)),
            (c"sunDirection", RenderValue::Num(135.0)),
            (c"sunIntensity", RenderValue::Num(0.2)),
            (c"sunColor", RenderValue::Text(c"#9ab4e8")),
            (c"moonElevation", RenderValue::Num(42.0)),
            (c"moonAzimuth", RenderValue::Num(140.0)),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.08)),
            (c"brightness", RenderValue::Num(1.0)),
            (c"nightLights", RenderValue::Flag(true)),
        ],
    },
    RenderPreset {
        id: c"crisp-vector-elevation",
        name: c"Crisp Vector Elevation",
        technique: c"lines",
        summary: c"Clean architectural vector lines on pure white background with light sun shadows for elevations, sections, and layout sheets.",
        fields: &[
            (c"technique", RenderValue::Text(c"lines")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#ffffff")),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.35)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(false)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"shadingContrast", RenderValue::Flag(true)),
            (c"lineWidth", RenderValue::Num(1.25)),
            (c"exposure", RenderValue::Num(1.0)),
            (c"autoExposure", RenderValue::Flag(false)),
            (c"toneMapping", RenderValue::Text(c"neutral")),
            (c"daytimeAmbient", RenderValue::Num(1.2)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-45.0)),
            (c"sunDirection", RenderValue::Num(45.0)),
            (c"sunIntensity", RenderValue::Num(0.95)),
            (c"sunColor", RenderValue::Text(c"#ffffff")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(0.95)),
            (c"brightness", RenderValue::Num(1.02)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"studio-white-clay",
        name: c"Studio White Clay",
        technique: c"clay",
        summary: c"Monochrome architectural massing model with strong ambient occlusion, opaque glazing, and crisp studio lighting.",
        fields: &[
            (c"technique", RenderValue::Text(c"clay")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#f4f2ee")),
            (c"clayColor", RenderValue::Text(c"#ebe7df")),
            (c"clayUseMaterial", RenderValue::Flag(false)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.6)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.45)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(true)),
            (c"shadingContrast", RenderValue::Flag(true)),
            (c"exposure", RenderValue::Num(1.05)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"neutral")),
            (c"daytimeAmbient", RenderValue::Num(1.15)),
            (c"interiorAmbient", RenderValue::Num(1.1)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-42.0)),
            (c"sunDirection", RenderValue::Num(35.0)),
            (c"sunIntensity", RenderValue::Num(1.15)),
            (c"sunColor", RenderValue::Text(c"#ffffff")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.0)),
            (c"brightness", RenderValue::Num(1.02)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"material-tinted-clay",
        name: c"Material-Tinted Clay Study",
        technique: c"clay",
        summary: c"Soft material-tinted clay model with subtle hand-drawn edge overlay and ambient occlusion for schematic design reviews.",
        fields: &[
            (c"technique", RenderValue::Text(c"clay")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#f7f5f0")),
            (c"clayColor", RenderValue::Text(c"#edeae4")),
            (c"clayUseMaterial", RenderValue::Flag(true)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.5)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.25)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(true)),
            (c"hdColor", RenderValue::Text(c"#3b3732")),
            (c"hdThickness", RenderValue::Num(1.1)),
            (c"hdExtend", RenderValue::Num(2.0)),
            (c"hdAmplitude", RenderValue::Num(0.35)),
            (c"hdFrequency", RenderValue::Num(0.85)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.05)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"neutral")),
            (c"daytimeAmbient", RenderValue::Num(1.1)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-40.0)),
            (c"sunDirection", RenderValue::Num(50.0)),
            (c"sunIntensity", RenderValue::Num(1.05)),
            (c"sunColor", RenderValue::Text(c"#fffaf2")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(0.9)),
            (c"brightness", RenderValue::Num(1.02)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"glass-house-xray",
        name: c"Glass House X-Ray Study",
        technique: c"glass",
        summary: c"Translucent blue glass surfaces over a dark slate backdrop with depth cueing to inspect interior structure, stairs, and routing.",
        fields: &[
            (c"technique", RenderValue::Text(c"glass")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#141d29")),
            (c"glassColor", RenderValue::Text(c"#6fb3e8")),
            (c"glassOpacity", RenderValue::Num(0.24)),
            (c"shadows", RenderValue::Flag(false)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(false)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(true)),
            (c"depthStart", RenderValue::Num(120.0)),
            (c"depthEnd", RenderValue::Num(1440.0)),
            (c"depthOpacity", RenderValue::Num(0.45)),
            (c"depthColor", RenderValue::Text(c"#141d29")),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"lineWidth", RenderValue::Num(1.15)),
            (c"exposure", RenderValue::Num(1.05)),
            (c"autoExposure", RenderValue::Flag(false)),
            (c"toneMapping", RenderValue::Text(c"neutral")),
            (c"sunlight", RenderValue::Flag(false)),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.0)),
            (c"brightness", RenderValue::Num(1.05)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"technical-blueprint",
        name: c"Technical Blueprint Illustration",
        technique: c"technical",
        summary: c"Warm-to-cool technical shading with crisp dark edge lines and gentle shadows for detail diagrams and client review packets.",
        fields: &[
            (c"technique", RenderValue::Text(c"technical")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#f6f8fb")),
            (c"warmColor", RenderValue::Text(c"#ffe2a8")),
            (c"coolColor", RenderValue::Text(c"#5e85c8")),
            (c"warmBlend", RenderValue::Num(0.28)),
            (c"coolBlend", RenderValue::Num(0.48)),
            (c"lineWidth", RenderValue::Num(1.4)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.35)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(0.85)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"shadingContrast", RenderValue::Flag(true)),
            (c"exposure", RenderValue::Num(1.0)),
            (c"autoExposure", RenderValue::Flag(false)),
            (c"toneMapping", RenderValue::Text(c"neutral")),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-45.0)),
            (c"sunDirection", RenderValue::Num(45.0)),
            (c"sunIntensity", RenderValue::Num(1.0)),
            (c"sunColor", RenderValue::Text(c"#ffffff")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.0)),
            (c"brightness", RenderValue::Num(1.0)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"architectural-watercolor",
        name: c"Architectural Watercolor Wash",
        technique: c"watercolor",
        summary: c"Warm paper watercolor wash with pigment edge pooling, fine paper grain, and light hand-drawn ink linework on top.",
        fields: &[
            (c"technique", RenderValue::Text(c"watercolor")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#faf6ee")),
            (c"watercolorEdges", RenderValue::Num(1.35)),
            (c"watercolorGrain", RenderValue::Num(1.25)),
            (c"watercolorBleed", RenderValue::Num(1.15)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.42)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(0.8)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(true)),
            (c"hdColor", RenderValue::Text(c"#3a322b")),
            (c"hdThickness", RenderValue::Num(1.2)),
            (c"hdExtend", RenderValue::Num(3.5)),
            (c"hdAmplitude", RenderValue::Num(0.55)),
            (c"hdFrequency", RenderValue::Num(1.0)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.08)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"hable")),
            (c"daytimeAmbient", RenderValue::Num(1.2)),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-35.0)),
            (c"sunDirection", RenderValue::Num(50.0)),
            (c"sunIntensity", RenderValue::Num(1.05)),
            (c"sunColor", RenderValue::Text(c"#fff6e5")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.08)),
            (c"brightness", RenderValue::Num(1.04)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"ink-sketch-handdrawn",
        name: c"Ink Sketch (Hand Drawn Lines)",
        technique: c"handdrawn",
        summary: c"Expressive architectural pen-and-ink sketch with corner overruns and subtle line wobble on warm drafting paper.",
        fields: &[
            (c"technique", RenderValue::Text(c"handdrawn")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#fdfbf7")),
            (c"hdColor", RenderValue::Text(c"#24211e")),
            (c"hdThickness", RenderValue::Num(1.65)),
            (c"hdExtend", RenderValue::Num(5.0)),
            (c"hdAmplitude", RenderValue::Num(0.85)),
            (c"hdFrequency", RenderValue::Num(1.25)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.35)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(false)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(false)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"shadingContrast", RenderValue::Flag(true)),
            (c"exposure", RenderValue::Num(1.0)),
            (c"autoExposure", RenderValue::Flag(false)),
            (c"toneMapping", RenderValue::Text(c"neutral")),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-40.0)),
            (c"sunDirection", RenderValue::Num(40.0)),
            (c"sunIntensity", RenderValue::Num(1.0)),
            (c"sunColor", RenderValue::Text(c"#ffffff")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(0.85)),
            (c"brightness", RenderValue::Num(1.05)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
    RenderPreset {
        id: c"vintage-sepia-duotone",
        name: c"Vintage Sepia Duotone",
        technique: c"duotone",
        summary: c"Warm cream-and-espresso duotone presentation with subtle ambient occlusion and fine ink linework for concept boards.",
        fields: &[
            (c"technique", RenderValue::Text(c"duotone")),
            (c"backdrop", RenderValue::Text(c"color")),
            (c"sky", RenderValue::Flag(false)),
            (c"backgroundColor", RenderValue::Text(c"#f7ecd9")),
            (c"duoLight", RenderValue::Text(c"#fff3db")),
            (c"duoDark", RenderValue::Text(c"#382619")),
            (c"duoDesaturation", RenderValue::Num(0.95)),
            (c"duoTone", RenderValue::Num(0.68)),
            (c"shadows", RenderValue::Flag(true)),
            (c"shadowIntensity", RenderValue::Num(0.55)),
            (c"reflections", RenderValue::Flag(false)),
            (c"ao", RenderValue::Flag(true)),
            (c"aoIntensity", RenderValue::Num(1.0)),
            (c"bloom", RenderValue::Flag(false)),
            (c"dof", RenderValue::Flag(false)),
            (c"depthCue", RenderValue::Flag(false)),
            (c"handDrawnOnTop", RenderValue::Flag(true)),
            (c"hdColor", RenderValue::Text(c"#382619")),
            (c"hdThickness", RenderValue::Num(1.15)),
            (c"hdExtend", RenderValue::Num(2.5)),
            (c"hdAmplitude", RenderValue::Num(0.45)),
            (c"hdFrequency", RenderValue::Num(0.9)),
            (c"opaqueGlass", RenderValue::Flag(false)),
            (c"exposure", RenderValue::Num(1.05)),
            (c"autoExposure", RenderValue::Flag(true)),
            (c"toneMapping", RenderValue::Text(c"hable")),
            (c"sunlight", RenderValue::Flag(true)),
            (c"sunMode", RenderValue::Text(c"fixed")),
            (c"sunSource", RenderValue::Text(c"generic")),
            (c"sunTilt", RenderValue::Num(-30.0)),
            (c"sunDirection", RenderValue::Num(55.0)),
            (c"sunIntensity", RenderValue::Num(1.1)),
            (c"sunColor", RenderValue::Text(c"#ffe8c8")),
            (c"hue", RenderValue::Num(0.0)),
            (c"saturation", RenderValue::Num(1.0)),
            (c"brightness", RenderValue::Num(1.0)),
            (c"nightLights", RenderValue::Flag(false)),
        ],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetKind {
    Window,
    Door,
    MulledOpening,
    Stair,
    Railing,
    DeckRailing,
    Cabinet,
    Fixture,
}

#[derive(Default, Debug, PartialEq, Eq)]
struct SelectionSummary {
    total_selected: usize,
    windows: usize,
    doors: usize,
    mulled: usize,
    stairs: usize,
    railings: usize,
    cabinets: usize,
    fixtures: usize,
    locked_matching: usize,
}

impl SelectionSummary {
    fn ready(&self) -> usize {
        self.windows
            + self.doors
            + self.mulled
            + self.stairs
            + self.railings
            + self.cabinets
            + self.fixtures
    }

    fn record(&mut self, kind: TargetKind, locked: bool) {
        if locked {
            self.locked_matching += 1;
            return;
        }
        match kind {
            TargetKind::Window => self.windows += 1,
            TargetKind::Door => self.doors += 1,
            TargetKind::MulledOpening => self.mulled += 1,
            TargetKind::Stair => self.stairs += 1,
            TargetKind::Railing | TargetKind::DeckRailing => self.railings += 1,
            TargetKind::Cabinet => self.cabinets += 1,
            TargetKind::Fixture => self.fixtures += 1,
        }
    }

    fn breakdown(&self) -> String {
        let mut parts = Vec::new();
        for (count, one, many) in [
            (self.windows, "window", "windows"),
            (self.doors, "door", "doors"),
            (self.mulled, "mulled unit", "mulled units"),
            (self.stairs, "stair", "stairs"),
            (self.railings, "railing", "railings"),
            (self.cabinets, "cabinet", "cabinets"),
            (self.fixtures, "fixture", "fixtures"),
        ] {
            if count > 0 {
                parts.push(format!("{count} {}", if count == 1 { one } else { many }));
            }
        }
        parts.join(", ")
    }

    fn hint_suffix(&self) -> String {
        let ready = self.ready();
        if ready > 0 && self.locked_matching > 0 {
            format!(
                "Selection: {} ready ({}); {} locked skipped.",
                ready,
                self.breakdown(),
                self.locked_matching
            )
        } else if ready > 0 {
            format!("Selection: {} ready ({}).", ready, self.breakdown())
        } else if self.locked_matching > 0 {
            format!(
                "Selection: {} matching {} on locked layers.",
                self.locked_matching,
                if self.locked_matching == 1 {
                    "item is"
                } else {
                    "items are"
                }
            )
        } else {
            "Select windows, doors, stairs, railings, cabinets, or fixtures to apply.".to_string()
        }
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
struct StyleApplyReport {
    applied: usize,
    unchanged: usize,
    skipped_locked: usize,
    skipped_other: usize,
}

fn wide_text(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

unsafe fn tell(text: &str) {
    let mut wide = wide_text(text);
    // SAFETY: wide is NUL-terminated and lives through the synchronous notice call.
    unsafe { notice(wide.as_mut_ptr()) };
}

/// Commit one named undo step and report whether history advanced cleanly.
unsafe fn publish(name: &CStr, ok: bool) -> bool {
    let before = app().doc.get();
    app().action.set(fixed_text(name));
    // SAFETY: no borrows of the plan or selection exist while publishing.
    unsafe { changed(ok) };
    let after = app().doc.get();
    ok && after.instance == before.instance
        && after.revision != before.revision
        && after.edit_error.is_null()
}

fn fixture_spec<'a>(library: PlanRef<'a>, item: PlanRef<'_>) -> PlanRef<'a> {
    library.field(c"items").field(item.text(c"catalogId"))
}

fn is_styleable_fixture(library: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    let spec = fixture_spec(library, item);
    if spec.is_null() || spec.field(c"slots").count() == 0 {
        return false;
    }
    !spec.field(c"fx").is_null()
        || matches!(
            spec.text(c"layer").to_bytes(),
            b"fixtures" | b"fireplaces" | b"electrical"
        )
}

fn mulled_has_styleable_parts(item: PlanRef<'_>) -> bool {
    let parts = item.property(c"mulled.components");
    parts.kind() == ARRAY
        && parts
            .children()
            .any(|part| part.is(c"kind", c"window") || part.is(c"kind", c"door"))
}

fn classify_item(library: PlanRef<'_>, group: &CStr, row: PlanRef<'_>) -> Option<TargetKind> {
    if row.is_null() {
        return None;
    }
    match group.to_bytes() {
        b"openings" => {
            if !row.field(c"mulled").is_null() {
                mulled_has_styleable_parts(row).then_some(TargetKind::MulledOpening)
            } else if row.is(c"kind", c"window") {
                Some(TargetKind::Window)
            } else if row.is(c"kind", c"door") {
                Some(TargetKind::Door)
            } else {
                None
            }
        }
        b"stairs" => Some(TargetKind::Stair),
        b"walls" => {
            if row.is(c"kind", c"railing") {
                Some(TargetKind::Railing)
            } else if row.is(c"kind", c"deck-railing") {
                Some(TargetKind::DeckRailing)
            } else {
                None
            }
        }
        b"objects" => {
            if !cabinet_spec(library, row).is_null() {
                Some(TargetKind::Cabinet)
            } else if is_styleable_fixture(library, row) {
                Some(TargetKind::Fixture)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn opening_is_exterior(drawing: PlanRef<'_>, opening: PlanRef<'_>) -> bool {
    if opening.is(c"location", c"exterior") {
        return true;
    }
    if opening.is(c"location", c"interior") {
        return false;
    }
    let wall = drawing.field(c"walls").find_id(opening.text(c"wallId"));
    !wall.is_null() && wall.is(c"kind", c"exterior")
}

fn material_available(
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    name: &CStr,
) -> bool {
    if name.is_empty() {
        return false;
    }
    if !material_named(library, drawing, name).is_null()
        || !catalog.field(c"customMaterials").find_id(name).is_null()
    {
        return true;
    }
    // When no material catalog is loaded (for example, in minimal synthetic
    // unit tests), allow stock material identifiers rather than failing closed.
    library.field(c"materials").count() == 0
        && catalog.field(c"customMaterials").count() == 0
        && drawing.field(c"customMaterials").count() == 0
}

fn set_validated_surface(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    owner_id: &CStr,
    slot: &CStr,
    material: &CStr,
) -> bool {
    if owner_id.is_empty() || slot.is_empty() || material.is_empty() {
        return false;
    }
    if library.field(c"materials").count() != 0
        || catalog.field(c"customMaterials").count() != 0
        || drawing.view().field(c"customMaterials").count() != 0
    {
        return apply_surface_choice(drawing, library, catalog, owner_id, slot, material);
    }
    let Some(key) = paint_key(owner_id, slot) else {
        return false;
    };
    set_surface(drawing, &key, Some(material))
}

fn clear_surface_slot(mut drawing: PlanEdit<'_>, owner_id: &CStr, slot: &CStr) {
    if let Some(key) = paint_key(owner_id, slot) {
        drawing.field(c"materials").unset(&key);
    }
}

fn apply_window_props(mut row: PlanEdit<'_>, w: &WindowPalette, exterior: bool) {
    row.set_number(c"frameWidth", clamp(w.frame_width, 0.5, 6.0));
    row.set_number(c"sashWidth", clamp(w.sash_width, 0.5, 6.0));
    row.set_text(c"sillTrim", w.sill_trim);
    row.set_text(c"lites", w.lites);
    row.set_number(c"muntinWidth", clamp(w.muntin_width, 0.25, 3.0));
    row.set_flag(c"topSashOnly", w.top_sash_only);
    if w.lites == c"colonial" {
        if let Some(cols) = w.lite_cols {
            row.set_number(c"liteCols", clamp(cols.round(), 1.0, 12.0));
        }
        if let Some(rows) = w.lite_rows {
            row.set_number(c"liteRows", clamp(rows.round(), 1.0, 12.0));
        }
    } else {
        row.unset(c"liteCols");
        row.unset(c"liteRows");
    }
    row.set_text(c"hardware", w.hardware);

    {
        let mut casing = row.ensure_object(c"casing");
        casing.set_text(c"style", w.casing_style);
        casing.set_number(c"width", clamp(w.casing_width, 0.5, 16.0));
        casing.set_flag(c"interior", w.casing_interior);
        casing.set_flag(c"exterior", w.casing_exterior);
        casing.set_text(c"extStyle", w.ext_casing_style);
        casing.set_number(c"extWidth", clamp(w.ext_casing_width, 0.5, 16.0));
    }
    {
        let mut lintel = row.ensure_object(c"lintel");
        lintel.set_flag(c"interior", w.lintel_interior);
        lintel.set_flag(c"exterior", w.lintel_exterior);
        lintel.set_number(c"width", clamp(w.lintel_width, 0.01, 100.0));
        lintel.set_number(c"extend", clamp(w.lintel_extend, 0.0, 100.0));
    }
    if exterior {
        let mut shutters = row.ensure_object(c"shutters");
        shutters.set_text(c"style", w.shutters_style);
    } else if row.view().has(c"shutters") {
        row.ensure_object(c"shutters").set_text(c"style", c"none");
    }
}

fn apply_door_props(mut row: PlanEdit<'_>, d: &DoorPalette) {
    row.set_number(c"frameWidth", clamp(d.frame_width, 0.5, 6.0));
    row.set_text(c"hardware", d.hardware);
    row.set_text(c"lites", d.lites);
    row.set_number(c"muntinWidth", clamp(d.muntin_width, 0.25, 3.0));
    {
        let mut casing = row.ensure_object(c"casing");
        casing.set_text(c"style", d.casing_style);
        casing.set_number(c"width", clamp(d.casing_width, 0.5, 16.0));
        casing.set_flag(c"interior", d.casing_interior);
        casing.set_flag(c"exterior", d.casing_exterior);
        casing.set_text(c"extStyle", d.ext_casing_style);
        casing.set_number(c"extWidth", clamp(d.ext_casing_width, 0.5, 16.0));
    }
    {
        let mut lintel = row.ensure_object(c"lintel");
        lintel.set_flag(c"interior", d.lintel_interior);
        lintel.set_flag(c"exterior", d.lintel_exterior);
        lintel.set_number(c"width", clamp(d.lintel_width, 0.01, 100.0));
        lintel.set_number(c"extend", clamp(d.lintel_extend, 0.0, 100.0));
    }
}

fn apply_window_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let (id, exterior) = {
        let view = drawing.view();
        let row = view.field(c"openings").at(index);
        (row.id().to_owned(), opening_is_exterior(view, row))
    };
    let w = &palette.window;
    apply_window_props(drawing.field(c"openings").into_at(index), w, exterior);
    if !id.is_empty() {
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"frame", w.frame_mat);
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"casing", w.casing_mat);
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"leaf", w.leaf_mat);
        if exterior && w.shutters_style != c"none" {
            set_validated_surface(drawing.reborrow(), library, catalog, &id, c"shutter", w.shutter_mat);
        }
        clear_surface_slot(drawing.reborrow(), &id, c"hardware");
    }
}

fn apply_door_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let id = drawing.view().field(c"openings").at(index).id().to_owned();
    let d = &palette.door;
    apply_door_props(drawing.field(c"openings").into_at(index), d);
    if !id.is_empty() {
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"leaf", d.leaf_mat);
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"frame", d.frame_mat);
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"casing", d.casing_mat);
        clear_surface_slot(drawing.reborrow(), &id, c"hardware");
    }
}

fn apply_mulled_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let (id, exterior, part_kinds) = {
        let view = drawing.view();
        let row = view.field(c"openings").at(index);
        let kinds: Vec<Option<bool>> = row
            .property(c"mulled.components")
            .children()
            .map(|c| {
                if c.is(c"kind", c"window") {
                    Some(true)
                } else if c.is(c"kind", c"door") {
                    Some(false)
                } else {
                    None
                }
            })
            .collect();
        (row.id().to_owned(), opening_is_exterior(view, row), kinds)
    };
    for (part_index, kind) in part_kinds.into_iter().enumerate() {
        let Some(is_window) = kind else {
            continue;
        };
        let mut comp = drawing
            .field(c"openings")
            .into_at(index)
            .into_field(c"mulled")
            .into_field(c"components")
            .into_at(part_index as i32);
        if is_window {
            apply_window_props(comp, &palette.window, exterior);
        } else {
            apply_door_props(comp, &palette.door);
        }
        if id.is_empty() {
            continue;
        }
        let slot_for = |name: &str| cstring(&format!("c{part_index}:{name}"));
        if is_window {
            let w = &palette.window;
            set_validated_surface(
                drawing.reborrow(),
                library,
                catalog,
                &id,
                &slot_for("frame"),
                w.frame_mat,
            );
            set_validated_surface(
                drawing.reborrow(),
                library,
                catalog,
                &id,
                &slot_for("casing"),
                w.casing_mat,
            );
            set_validated_surface(
                drawing.reborrow(),
                library,
                catalog,
                &id,
                &slot_for("leaf"),
                w.leaf_mat,
            );
            if exterior && w.shutters_style != c"none" {
                set_validated_surface(
                    drawing.reborrow(),
                    library,
                    catalog,
                    &id,
                    &slot_for("shutter"),
                    w.shutter_mat,
                );
            }
        } else {
            let d = &palette.door;
            set_validated_surface(
                drawing.reborrow(),
                library,
                catalog,
                &id,
                &slot_for("leaf"),
                d.leaf_mat,
            );
            set_validated_surface(
                drawing.reborrow(),
                library,
                catalog,
                &id,
                &slot_for("frame"),
                d.frame_mat,
            );
            set_validated_surface(
                drawing.reborrow(),
                library,
                catalog,
                &id,
                &slot_for("casing"),
                d.casing_mat,
            );
        }
        clear_surface_slot(drawing.reborrow(), &id, &slot_for("hardware"));
    }
}

fn apply_stair_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let (id, ramp, landing, spiral) = {
        let row = drawing.view().field(c"stairs").at(index);
        let shape = row.text(c"type");
        (
            row.id().to_owned(),
            shape == c"ramp",
            shape == c"landing",
            shape == c"spiral",
        )
    };
    let regular = !ramp && !landing;
    let s = &palette.stair;
    {
        let mut row = drawing.field(c"stairs").into_at(index);
        if regular {
            if !spiral {
                row.set_text(c"stringers", s.stringers);
            }
            row.set_flag(c"openRisers", s.open_risers);
            row.set_number(c"nosing", clamp(s.nosing, 0.0, 3.0));
            row.set_number(c"treadThickness", clamp(s.tread_thickness, 0.5, 4.0));
        }
        row.set_text(c"railStyle", s.rail_style);
        row.set_flag(c"newels", s.newels);
        row.set_number(c"newelWidth", clamp(s.newel_width, 1.0, 12.0));
        row.set_number(c"balusterWidth", clamp(s.baluster_width, 0.5, 6.0));
        row.set_number(c"handrailWidth", clamp(s.handrail_width, 1.0, 8.0));
        row.set_number(c"handrailHeight", clamp(s.handrail_height, 0.75, 8.0));
    }
    if !id.is_empty() {
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"tread", s.tread_mat);
        if !ramp {
            set_validated_surface(drawing.reborrow(), library, catalog, &id, c"riser", s.riser_mat);
        }
        if regular && !spiral {
            set_validated_surface(
                drawing.reborrow(),
                library,
                catalog,
                &id,
                c"stringer",
                s.stringer_mat,
            );
        }
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"rail", s.rail_mat);
        set_validated_surface(
            drawing.reborrow(),
            library,
            catalog,
            &id,
            c"baluster",
            s.baluster_mat,
        );
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"newel", s.newel_mat);
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"panel", s.panel_mat);
    }
}

fn apply_railing_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let id = drawing.view().field(c"walls").at(index).id().to_owned();
    let r = &palette.railing;
    {
        let mut row = drawing.field(c"walls").into_at(index);
        row.set_text(c"railStyle", r.rail_style);
        row.set_flag(c"newels", r.newels);
        row.set_number(c"newelWidth", clamp(r.newel_width, 1.0, 12.0));
        row.set_number(c"balusterWidth", clamp(r.baluster_width, 0.5, 6.0));
        row.set_number(c"balusterSpacing", clamp(r.baluster_spacing, 1.0, 72.0));
        row.set_number(c"handrailWidth", clamp(r.handrail_width, 1.0, 8.0));
        row.set_number(c"handrailHeight", clamp(r.handrail_height, 0.75, 8.0));
    }
    if !id.is_empty() {
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"rail", r.rail_mat);
        set_validated_surface(
            drawing.reborrow(),
            library,
            catalog,
            &id,
            c"baluster",
            r.baluster_mat,
        );
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"newel", r.newel_mat);
        set_validated_surface(drawing.reborrow(), library, catalog, &id, c"panel", r.panel_mat);
    }
}

fn apply_deck_railing_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let id = drawing.view().field(c"walls").at(index).id().to_owned();
    let r = &palette.railing;
    let valid_deck_mat = material_available(drawing.view(), library, catalog, r.deck_rail_mat);
    {
        let mut row = drawing.field(c"walls").into_at(index);
        row.ensure_object(c"deckRail").set_text(c"style", r.deck_style);
        if valid_deck_mat {
            row.set_text(c"railingMaterial", r.deck_rail_mat);
        }
    }
    if !id.is_empty() {
        set_validated_surface(
            drawing.reborrow(),
            library,
            catalog,
            &id,
            c"railing",
            r.deck_rail_mat,
        );
        set_validated_surface(
            drawing.reborrow(),
            library,
            catalog,
            &id,
            c"balusters",
            r.deck_baluster_mat,
        );
    }
}

fn apply_cabinet_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let (id, family, kind, has_top) = {
        let view = drawing.view();
        let row = view.field(c"objects").at(index);
        let spec = cabinet_spec(library, row);
        if spec.is_null() {
            return;
        }
        let fam = spec.text(c"family").to_owned();
        let kind = spec.text(c"type").to_owned();
        let top = matches!(fam.to_bytes(), b"base" | b"island" | b"vanity")
            && row.field(c"props").option(c"countertop", true);
        (row.id().to_owned(), fam, kind, top)
    };
    let c = &palette.cabinet;
    let open = matches!(kind.to_bytes(), b"wall-open" | b"shelf-end");
    let filler = kind.as_c_str() == c"filler";
    let has_sink_area =
        kind.as_c_str() == c"sink" || matches!(family.to_bytes(), b"vanity" | b"island");
    let is_wall = family.as_c_str() == c"wall";
    let is_tall = family.as_c_str() == c"tall";
    let is_floor = matches!(family.to_bytes(), b"base" | b"island" | b"vanity");

    let mut mat_entries: Vec<(&'static CStr, &'static CStr)> = Vec::new();
    mat_entries.push((c"box", c.box_mat));
    if !filler {
        mat_entries.push((c"door", c.door_mat));
        mat_entries.push((c"hardware", c.hardware_mat));
    }
    if has_top {
        mat_entries.push((c"countertop", c.countertop_mat));
        mat_entries.push((c"backsplash", c.backsplash_mat));
    }
    if has_sink_area {
        mat_entries.push((c"sink", c.sink_mat));
        mat_entries.push((c"faucet", c.faucet_mat));
    }

    let valid_mats: Vec<(&'static CStr, &'static CStr)> = mat_entries
        .into_iter()
        .filter(|&(_, mat)| material_available(drawing.view(), library, catalog, mat))
        .collect();

    {
        let mut row = drawing.field(c"objects").into_at(index);
        let mut props = row.ensure_object(c"props");
        if !filler {
            if !open {
                props.set_text(c"doorStyle", c.door_style);
                props.set_text(c"drawerStyle", c.drawer_style);
            }
            props.set_text(c"hardware", c.hardware);
        }
        props.set_text(c"construction", c.construction);
        props.set_text(c"overlay", c.overlay);
        if is_wall || is_tall {
            props.set_flag(c"crown", c.crown);
        }
        if is_wall {
            props.set_flag(c"lightRail", c.light_rail);
        }
        if is_floor || is_tall {
            props.set_flag(c"baseMolding", c.base_molding);
        }
        if has_top {
            props.set_text(c"counterEdge", c.counter_edge);
            props.set_text(c"backsplash", c.backsplash);
        }
        if !valid_mats.is_empty() {
            let mut mat = props.ensure_object(c"mat");
            for &(slot, name) in &valid_mats {
                mat.set_text(slot, name);
            }
        }
    }

    // Clear conflicting per-slot surface paint overrides so props.mat controls
    // the cabinet finishes consistently across 3D, schedules, and specification.
    if !id.is_empty() {
        for &(slot, _) in &valid_mats {
            clear_surface_slot(drawing.reborrow(), &id, slot);
        }
    }
}

fn fixture_slot_material(
    palette: &StylePalette,
    layer: &CStr,
    fx_kind: &CStr,
    fx_family: &CStr,
    slot: &CStr,
) -> Option<&'static CStr> {
    let f = &palette.fixture;
    let c = &palette.cabinet;
    let s = &palette.stair;
    match fx_kind.to_bytes() {
        b"Plumbing" => match slot.to_bytes() {
            b"faucet" | b"chrome" | b"fittings" | b"drain" | b"handle" | b"feet" | b"legs" => {
                Some(f.metal_mat)
            }
            b"sink" => Some(if matches!(fx_family.to_bytes(), b"kitchen-sink" | b"bar-sink") {
                f.kitchen_sink_mat
            } else {
                f.ceramic_mat
            }),
            b"porcelain" | b"basin" | b"tub" | b"shell" | b"pan" => Some(f.ceramic_mat),
            b"deck" | b"deckTop" | b"top" => Some(c.countertop_mat),
            b"walls" => Some(c.backsplash_mat),
            b"cabinet" => Some(c.door_mat),
            _ => None,
        },
        b"Appliance" => match slot.to_bytes() {
            b"body" | b"door" | b"panel" | b"lid" => Some(f.appliance_body_mat),
            b"handle" | b"knobs" => Some(f.appliance_trim_mat),
            _ => None,
        },
        b"Fireplace" => match slot.to_bytes() {
            b"mantel" | b"crown" => Some(f.fireplace_mantel_mat),
            b"surround" | b"masonry" | b"hearth" | b"chase" | b"pad" => {
                Some(f.fireplace_surround_mat)
            }
            b"trim" | b"grate" | b"pipe" | b"body" => Some(f.fireplace_metal_mat),
            _ => None,
        },
        _ if layer == c"electrical" => match slot.to_bytes() {
            b"metal" | b"trim" => Some(f.metal_mat),
            b"shade" => Some(f.shade_mat),
            b"blade" => Some(s.tread_mat),
            b"plate" | b"cover" => Some(f.plate_mat),
            _ => None,
        },
        _ => None,
    }
}

fn apply_fixture_style(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    palette: &StylePalette,
) {
    let (id, assignments) = {
        let row = drawing.view().field(c"objects").at(index);
        let id = row.id().to_owned();
        if id.is_empty() {
            return;
        }
        let spec = fixture_spec(library, row);
        let layer = spec.text(c"layer");
        let fx = spec.field(c"fx");
        let fx_kind = fx.text(c"kind");
        let fx_family = fx.text(c"family");
        let mut out = Vec::new();
        for slot in spec.field(c"slots").children() {
            let Some(name) = slot.key() else {
                continue;
            };
            if let Some(mat) = fixture_slot_material(palette, layer, fx_kind, fx_family, name) {
                out.push((name.to_owned(), mat));
            }
        }
        (id, out)
    };
    for (slot, mat) in assignments {
        set_validated_surface(drawing.reborrow(), library, catalog, &id, &slot, mat);
    }
}

fn apply_style_to_targets(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    targets: &[(&'static CStr, i32)],
    palette: &StylePalette,
) -> StyleApplyReport {
    let mut report = StyleApplyReport::default();
    let mut visited = HashSet::new();
    for &(group, index) in targets {
        if index < 0 || !visited.insert((group.to_bytes(), index)) {
            continue;
        }
        let (kind, locked) = {
            let view = drawing.view();
            let list = view.field(group);
            if index >= list.count() {
                report.skipped_other += 1;
                continue;
            }
            let row = list.at(index);
            let Some(kind) = classify_item(library, group, row) else {
                report.skipped_other += 1;
                continue;
            };
            (kind, group_locked(library, view, group, row))
        };
        if locked {
            report.skipped_locked += 1;
            continue;
        }
        let before_row = drawing.view().field(group).at(index).stamp(0);
        let before_mats = drawing.view().field(c"materials").stamp(0);
        match kind {
            TargetKind::Window => {
                apply_window_style(drawing.reborrow(), library, catalog, index, palette)
            }
            TargetKind::Door => {
                apply_door_style(drawing.reborrow(), library, catalog, index, palette)
            }
            TargetKind::MulledOpening => {
                apply_mulled_style(drawing.reborrow(), library, catalog, index, palette)
            }
            TargetKind::Stair => {
                apply_stair_style(drawing.reborrow(), library, catalog, index, palette)
            }
            TargetKind::Railing => {
                apply_railing_style(drawing.reborrow(), library, catalog, index, palette)
            }
            TargetKind::DeckRailing => {
                apply_deck_railing_style(drawing.reborrow(), library, catalog, index, palette)
            }
            TargetKind::Cabinet => {
                apply_cabinet_style(drawing.reborrow(), library, catalog, index, palette)
            }
            TargetKind::Fixture => {
                apply_fixture_style(drawing.reborrow(), library, catalog, index, palette)
            }
        }
        let after_row = drawing.view().field(group).at(index).stamp(0);
        let after_mats = drawing.view().field(c"materials").stamp(0);
        if after_row != before_row || after_mats != before_mats {
            report.applied += 1;
        } else {
            report.unchanged += 1;
        }
    }
    report
}

fn build_render_patch(preset: &RenderPreset, library: PlanRef<'_>) -> json::Owned {
    let mut patch = json::Owned::empty_object();
    let schema = library.property(c"render.settings");
    let filter_schema = schema.count() != 0;
    {
        let mut edit = patch.edit();
        for &(key, value) in preset.fields {
            if filter_schema && !schema.has(key) {
                continue;
            }
            match value {
                RenderValue::Text(s) => edit.set_text(key, s),
                RenderValue::Num(n) => edit.set_number(key, n),
                RenderValue::Flag(b) => edit.set_flag(key, b),
            }
        }
    }
    // SAFETY: patch is an exclusively owned root separate from any catalog.
    unsafe { render_sanitize(patch.as_mut_ptr()) };
    patch
}

fn apply_render_defaults(
    mut drawing: PlanEdit<'_>,
    mut tabs: PlanEdit<'_>,
    tab: &CStr,
    saved_camera: Option<&CStr>,
    preset: &RenderPreset,
    library: PlanRef<'_>,
) -> bool {
    let patch = build_render_patch(preset, library);
    if patch.view().count() == 0 {
        return false;
    }
    let before = drawing.view().stamp(0);
    {
        let mut rendering = drawing.ensure_object(c"rendering");
        rendering.merge_from(patch.view());
        let mode = patch.view().text(c"technique");
        if !mode.is_empty() {
            let mut techniques = rendering.ensure_object(c"techniques");
            techniques.set_text(c"camera", mode);
            techniques.set_text(c"overview", mode);
            let elevation_mode = if mode == c"pbr" { c"standard" } else { mode };
            techniques.set_text(c"elevation", elevation_mode);
        }
    }
    // Clear shadowed keys on the active view so the new plan defaults are
    // immediately visible without creating a second undo step.
    if let Some(camera) = saved_camera {
        let mut view = drawing.field(c"renderViews").into_field(camera);
        if view.view().kind() == OBJECT {
            for field in patch.view().children() {
                if let Some(key) = field.key() {
                    view.unset(key);
                }
            }
        }
    } else if !tab.is_empty() && tabs.view().kind() == OBJECT {
        let mut view = tabs.field(tab);
        if view.view().kind() == OBJECT {
            for field in patch.view().children() {
                if let Some(key) = field.key() {
                    view.unset(key);
                }
            }
        }
    }
    drawing.view().stamp(0) != before
}

struct CapturedSelection {
    summary: SelectionSummary,
    rows: Vec<(&'static CStr, DrawingRow)>,
}

impl CapturedSelection {
    /// # Safety
    /// Call on the editor thread while the active drawing and library are live.
    unsafe fn capture(drawing: PlanRef<'_>, library: PlanRef<'_>) -> Self {
        let mut summary = SelectionSummary::default();
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        let editor = app();
        // SAFETY: drawing and editor temporary stores are live during this synchronous read.
        let picked = unsafe { selected_items(drawing, &editor) }.unwrap_or_default();
        for item in picked {
            if item.source != SelectionOrigin::Stored || item.index < 0 {
                continue;
            }
            if !seen.insert((item.group.to_bytes(), item.index)) {
                continue;
            }
            summary.total_selected += 1;
            let Some(kind) = classify_item(library, item.group, item.row) else {
                continue;
            };
            let locked = group_locked(library, drawing, item.group, item.row);
            summary.record(kind, locked);
            if !locked {
                if let Some(handle) =
                    DrawingRow::capture(drawing, item.group, item.row.as_ptr().cast_mut())
                {
                    rows.push((item.group, handle));
                }
            }
        }
        Self { summary, rows }
    }

    fn locate_all(&self, drawing: PlanRef<'_>) -> Option<Vec<(&'static CStr, i32)>> {
        let mut out = Vec::with_capacity(self.rows.len());
        for &(group, handle) in &self.rows {
            let index = handle.locate(drawing)?;
            out.push((group, index));
        }
        Some(out)
    }
}

fn preset_details_text(choice: usize, summary: &SelectionSummary, in_plan_view: bool) -> String {
    if let Some(palette) = STYLE_PALETTES.get(choice) {
        let w = &palette.window;
        let d = &palette.door;
        let s = &palette.stair;
        let r = &palette.railing;
        let c = &palette.cabinet;
        let f = &palette.fixture;
        return format!(
            "Architectural Style Palette: {}\n\n{}\n\n\
             Windows: {} casing, {} grids, {} frame, {} hardware\n\
             Doors: {} casing, {} leaf, {} hardware\n\
             Stairs: {} stringers, {} treads, {} railing\n\
             Railings: {} interior / {} deck, {} rail\n\
             Cabinetry: {} {} ({}, {} overlay), {} doors, {} top, {} pulls\n\
             Fixtures: {} plumbing metal, {} appliances, {} fireplace surround\n\n\
             {}",
            palette.name.to_string_lossy(),
            palette.summary.to_string_lossy(),
            w.casing_style.to_string_lossy(),
            w.lites.to_string_lossy(),
            w.frame_mat.to_string_lossy(),
            w.hardware.to_string_lossy(),
            d.casing_style.to_string_lossy(),
            d.leaf_mat.to_string_lossy(),
            d.hardware.to_string_lossy(),
            s.stringers.to_string_lossy(),
            s.tread_mat.to_string_lossy(),
            s.rail_style.to_string_lossy(),
            r.rail_style.to_string_lossy(),
            r.deck_style.to_string_lossy(),
            r.rail_mat.to_string_lossy(),
            c.door_style.to_string_lossy(),
            c.construction.to_string_lossy(),
            c.overlay.to_string_lossy(),
            c.hardware.to_string_lossy(),
            c.door_mat.to_string_lossy(),
            c.countertop_mat.to_string_lossy(),
            c.hardware_mat.to_string_lossy(),
            f.metal_mat.to_string_lossy(),
            f.appliance_body_mat.to_string_lossy(),
            f.fireplace_surround_mat.to_string_lossy(),
            summary.hint_suffix(),
        );
    }
    let Some(preset) = RENDER_PRESETS.get(choice - STYLE_PALETTES.len()) else {
        return String::new();
    };
    let target_note = if in_plan_view {
        "Current view is 2D Plan: Apply saves this preset as Plan Defaults."
    } else {
        "Apply updates the current 3D view. As Default saves it to Plan Defaults."
    };
    format!(
        "Rendering Preset: {}\n\n{}\n\n\
         Technique: {}\n\
         Settings updated: {} supported rendering parameters\n\n\
         {}",
        preset.name.to_string_lossy(),
        preset.summary.to_string_lossy(),
        preset.technique.to_string_lossy(),
        preset.fields.len(),
        target_note,
    )
}

fn build_chooser_rows(summary: &SelectionSummary, in_plan_view: bool) -> Vec<ListChoice> {
    let mut rows = Vec::with_capacity(STYLE_PALETTES.len() + RENDER_PRESETS.len());
    let selection_note = summary.hint_suffix();
    for (index, palette) in STYLE_PALETTES.iter().enumerate() {
        let title = cstring(&format!("Style: {}", palette.name.to_string_lossy()));
        let hint = cstring(&format!(
            "{} {}",
            palette.summary.to_string_lossy(),
            selection_note
        ));
        rows.push(ListChoice::new(&title, &hint, index as i32, true));
    }
    let render_target = if in_plan_view {
        "In 2D Plan view, Apply saves as Plan Defaults."
    } else {
        "Apply updates the active 3D view; As Default saves to Plan Defaults."
    };
    for (offset, preset) in RENDER_PRESETS.iter().enumerate() {
        let index = STYLE_PALETTES.len() + offset;
        let title = cstring(&format!("Render: {}", preset.name.to_string_lossy()));
        let hint = cstring(&format!(
            "{} {}",
            preset.summary.to_string_lossy(),
            render_target
        ));
        rows.push(ListChoice::new(&title, &hint, index as i32, true));
    }
    rows
}

fn active_saved_camera(drawing: PlanRef<'_>, lens: PlanRef<'_>) -> Option<CString> {
    let id = lens.id();
    (!id.is_empty() && !drawing.field(c"cameras").find_id(id).is_null()).then(|| id.to_owned())
}

/// Open the Style and Rendering Presets dialog from Tools > Style and Rendering Presets.
///
/// # Safety
/// Must be called on the desktop editor thread with a live editor, drawing,
/// and catalog, and with no borrowed drawing references held across the call.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub(crate) unsafe fn manage_palettes() {
    if !on_editor_thread()
        || visiting_specs()
        || editor_busy()
        || preview_in_use()
        || plan().is_null()
    {
        return;
    }

    let mut initial = 0i32;
    loop {
        let Some(mark) = (unsafe { PropertyMark::capture() }) else {
            return;
        };
        let (captured, in_plan_view) = {
            // SAFETY: drawing and catalog are live for this synchronous snapshot.
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
            let saved = active_saved_camera(drawing, lens);
            let plan_view = app().view.get() == PLAN_VIEW && saved.is_none();
            (unsafe { CapturedSelection::capture(drawing, library) }, plan_view)
        };

        let rows = build_chooser_rows(&captured.summary, in_plan_view);
        let prompt = ChoicePrompt::new(
            wide_str!("Style and Rendering Presets"),
            rows,
            initial,
            wide_str!("Apply"),
        );
        // SAFETY: no drawing or catalog borrow crosses the modal dialog.
        let (chosen, button) = unsafe {
            prompt.show_actions(
                null_mut(),
                Some([wide_str!("As Default"), wide_str!("Details...")]),
            )
        };
        if chosen < 0 {
            return;
        }
        initial = chosen;
        let choice = chosen as usize;

        if button == ChoiceButton::Right {
            let details = preset_details_text(choice, &captured.summary, in_plan_view);
            // SAFETY: details is owned text; no plan borrows are live.
            unsafe { tell(&details) };
            if !unsafe { mark.current() } {
                return;
            }
            continue;
        }

        // Re-validate document, view, revision, and selection after the modal loop.
        if !unsafe { mark.current() } {
            return;
        }

        if let Some(palette) = STYLE_PALETTES.get(choice) {
            if button == ChoiceButton::Left {
                // SAFETY: notice runs with no plan borrows.
                unsafe {
                    tell(
                        "As Default applies to rendering presets. Choose Apply to style matching selected elements.",
                    );
                }
                if !unsafe { mark.current() } {
                    return;
                }
                continue;
            }

            let Some(targets) = captured.locate_all(unsafe { PlanRef::from_raw(plan()) }) else {
                return;
            };
            if targets.is_empty() {
                let message = if captured.summary.locked_matching > 0 {
                    format!(
                        "No items were updated: {} matching {} on locked layers.",
                        captured.summary.locked_matching,
                        if captured.summary.locked_matching == 1 {
                            "item is"
                        } else {
                            "items are"
                        }
                    )
                } else {
                    "Select one or more windows, doors, stairs, railings, cabinets, or fixtures before applying a style palette.".to_string()
                };
                // SAFETY: notice runs with no plan borrows.
                unsafe { tell(&message) };
                return;
            }

            let report = {
                // SAFETY: plan, library, and catalog are distinct live roots.
                let drawing = unsafe { PlanEdit::from_raw(plan()) };
                let library = unsafe { PlanRef::from_raw(scene_library().data) };
                let catalog = unsafe { PlanRef::from_raw(app().catalog.get()) };
                apply_style_to_targets(drawing, library, catalog, &targets, palette)
            };
            let locked_total = captured.summary.locked_matching + report.skipped_locked;
            if report.applied > 0 {
                let action = cstring(&format!("Apply {} style", palette.name.to_string_lossy()));
                // SAFETY: all borrows of plan ended above before publishing one undo step.
                let committed = unsafe { publish(&action, true) };
                if committed && locked_total > 0 {
                    let message = format!(
                        "Applied {} to {} {}. Skipped {} locked {}.",
                        palette.name.to_string_lossy(),
                        report.applied,
                        if report.applied == 1 { "item" } else { "items" },
                        locked_total,
                        if locked_total == 1 { "item" } else { "items" }
                    );
                    unsafe { tell(&message) };
                }
            } else {
                let message = if locked_total > 0 {
                    format!(
                        "No changes were made. {} locked {} skipped.",
                        locked_total,
                        if locked_total == 1 {
                            "item was"
                        } else {
                            "items were"
                        }
                    )
                } else {
                    format!(
                        "All matching selected elements already match the {} style.",
                        palette.name.to_string_lossy()
                    )
                };
                // SAFETY: notice runs with no plan borrows.
                unsafe { tell(&message) };
            }
            return;
        }

        let Some(preset) = RENDER_PRESETS.get(choice - STYLE_PALETTES.len()) else {
            return;
        };
        let as_default = button == ChoiceButton::Left || in_plan_view;
        let action = cstring(&format!(
            "Apply {} rendering preset",
            preset.name.to_string_lossy()
        ));

        if !as_default && preset.technique == c"pbr" && unsafe { orthographic_view() } {
            // SAFETY: notice runs with no plan borrows.
            unsafe {
                tell(
                    "Physically Based (PBR) presets require a perspective view. Switch to a perspective view or choose As Default.",
                );
            }
            if !unsafe { mark.current() } {
                return;
            }
            continue;
        }

        if as_default {
            let saved = {
                let drawing = unsafe { PlanRef::from_raw(plan()) };
                let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
                active_saved_camera(drawing, lens)
            };
            let tab = render_slot_name();
            let edited = {
                // SAFETY: plan, render_tabs, and library are distinct live roots.
                let drawing = unsafe { PlanEdit::from_raw(plan()) };
                let tabs = unsafe { PlanEdit::from_raw(app().render_tabs.get()) };
                let library = unsafe { PlanRef::from_raw(scene_library().data) };
                apply_render_defaults(drawing, tabs, &tab, saved.as_deref(), preset, library)
            };
            app().rebuild.set(true);
            if edited {
                // SAFETY: all borrows ended above; commits one undoable step.
                unsafe { publish(&action, true) };
            } else {
                unsafe {
                    update_ui();
                    redraw();
                }
            }
            if in_plan_view {
                let message = format!(
                    "Saved '{}' as the plan rendering defaults.",
                    preset.name.to_string_lossy()
                );
                unsafe { tell(&message) };
            }
            return;
        }

        let patch = {
            // SAFETY: scene library is live and read synchronously.
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            build_render_patch(preset, library)
        };
        app().action.set(fixed_text(&action));
        // SAFETY: patch is detached and validated; change_render_settings updates
        // the saved camera (with undo) or active 3D tab cleanly.
        unsafe { change_render_settings(patch) };
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn load_library() -> json::Owned {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/native/library.json");
        let bytes = std::fs::read(path).expect("native/library.json should be readable");
        json::Owned::from_bytes(&bytes).expect("native/library.json should parse")
    }

    fn no_em_dash(text: &CStr) {
        let s = text.to_string_lossy();
        assert!(!s.contains('\u{2014}'), "unexpected em dash in {s:?}");
    }

    #[test]
    fn style_palettes_reference_valid_library_materials_and_valid_ranges() {
        let library = load_library();
        let lib = library.view();
        let mats = lib.field(c"materials");
        assert!(STYLE_PALETTES.len() >= 8);

        let mut ids = HashSet::new();
        for p in &STYLE_PALETTES {
            assert!(ids.insert(p.id), "duplicate style palette id {:?}", p.id);
            assert!(!p.name.is_empty() && !p.summary.is_empty());
            no_em_dash(p.name);
            no_em_dash(p.summary);

            // Check window and door enums and numeric ranges.
            assert!(matches!(
                p.window.casing_style.to_bytes(),
                b"flat" | b"none" | b"colonial" | b"craftsman" | b"brickmould"
            ));
            assert!(matches!(
                p.window.ext_casing_style.to_bytes(),
                b"flat" | b"none" | b"colonial" | b"craftsman" | b"brickmould"
            ));
            assert!(matches!(
                p.window.sill_trim.to_bytes(),
                b"auto" | b"none" | b"stool-apron" | b"exterior" | b"both"
            ));
            assert!(matches!(
                p.window.lites.to_bytes(),
                b"none" | b"colonial" | b"prairie" | b"craftsman" | b"diamond"
            ));
            assert!(matches!(
                p.window.shutters_style.to_bytes(),
                b"none" | b"louvered" | b"panel" | b"board"
            ));
            assert!(matches!(
                p.window.hardware.to_bytes(),
                b"nickel" | b"chrome" | b"black" | b"bronze" | b"brass" | b"stainless" | b"galvanized"
            ));
            assert!(matches!(
                p.door.hardware.to_bytes(),
                b"nickel" | b"chrome" | b"black" | b"bronze" | b"brass" | b"stainless" | b"galvanized"
            ));
            assert!((0.5..=6.0).contains(&p.window.frame_width));
            assert!((0.5..=6.0).contains(&p.window.sash_width));
            assert!((0.25..=3.0).contains(&p.window.muntin_width));

            // Check stair, railing, and cabinet enums.
            assert!(matches!(
                p.stair.stringers.to_bytes(),
                b"closed" | b"open" | b"center"
            ));
            assert!(matches!(
                p.stair.rail_style.to_bytes(),
                b"balusters" | b"open" | b"middle" | b"solid" | b"glass" | b"cable"
            ));
            assert!(matches!(
                p.railing.rail_style.to_bytes(),
                b"balusters" | b"open" | b"middle" | b"solid" | b"glass" | b"cable"
            ));
            assert!(matches!(
                p.railing.deck_style.to_bytes(),
                b"balusters" | b"metal" | b"cable" | b"glass" | b"horizontal"
            ));
            assert!(matches!(
                p.cabinet.door_style.to_bytes(),
                b"slab" | b"shaker" | b"raised" | b"glass" | b"open"
            ));
            assert!(matches!(
                p.cabinet.drawer_style.to_bytes(),
                b"slab" | b"shaker" | b"raised" | b"glass"
            ));
            assert!(matches!(
                p.cabinet.hardware.to_bytes(),
                b"bar" | b"knob" | b"cup" | b"none"
            ));
            assert!(matches!(
                p.cabinet.construction.to_bytes(),
                b"framed" | b"frameless"
            ));
            assert!(matches!(
                p.cabinet.overlay.to_bytes(),
                b"full" | b"traditional" | b"inset"
            ));
            assert!(matches!(
                p.cabinet.counter_edge.to_bytes(),
                b"square" | b"eased" | b"bevel" | b"bullnose"
            ));
            assert!(matches!(
                p.cabinet.backsplash.to_bytes(),
                b"none" | b"4in" | b"full"
            ));

            // Every referenced material must exist in native/library.json.
            let all_mats = [
                p.window.frame_mat,
                p.window.casing_mat,
                p.window.leaf_mat,
                p.window.shutter_mat,
                p.door.leaf_mat,
                p.door.frame_mat,
                p.door.casing_mat,
                p.stair.tread_mat,
                p.stair.riser_mat,
                p.stair.stringer_mat,
                p.stair.rail_mat,
                p.stair.baluster_mat,
                p.stair.newel_mat,
                p.stair.panel_mat,
                p.railing.rail_mat,
                p.railing.baluster_mat,
                p.railing.newel_mat,
                p.railing.panel_mat,
                p.railing.deck_rail_mat,
                p.railing.deck_baluster_mat,
                p.cabinet.box_mat,
                p.cabinet.door_mat,
                p.cabinet.hardware_mat,
                p.cabinet.countertop_mat,
                p.cabinet.backsplash_mat,
                p.cabinet.sink_mat,
                p.cabinet.faucet_mat,
                p.fixture.metal_mat,
                p.fixture.ceramic_mat,
                p.fixture.kitchen_sink_mat,
                p.fixture.appliance_body_mat,
                p.fixture.appliance_trim_mat,
                p.fixture.fireplace_mantel_mat,
                p.fixture.fireplace_surround_mat,
                p.fixture.fireplace_metal_mat,
                p.fixture.shade_mat,
                p.fixture.plate_mat,
            ];
            for mat in all_mats {
                assert!(
                    !mats.field(mat).is_null(),
                    "palette {:?} references unknown material {:?}",
                    p.id,
                    mat
                );
            }
        }
    }

    #[test]
    fn render_presets_cover_all_techniques_and_survive_sanitization() {
        let library = load_library();
        let lib = library.view();
        let schema = lib.property(c"render.settings");
        assert!(RENDER_PRESETS.len() >= 10);

        let mut ids = HashSet::new();
        let mut techniques = HashSet::new();
        for preset in &RENDER_PRESETS {
            assert!(ids.insert(preset.id), "duplicate render preset {:?}", preset.id);
            assert!(!preset.name.is_empty() && !preset.summary.is_empty());
            no_em_dash(preset.name);
            no_em_dash(preset.summary);
            techniques.insert(preset.technique);

            for &(key, value) in preset.fields {
                assert!(
                    schema.has(key),
                    "preset {:?} uses unsupported setting {:?}",
                    preset.id,
                    key
                );
                let expected = schema.field(key);
                match value {
                    RenderValue::Text(_) => assert_eq!(expected.kind(), STRING, "{key:?}"),
                    RenderValue::Num(n) => {
                        assert_eq!(expected.kind(), NUMBER, "{key:?}");
                        assert!(n.is_finite(), "{key:?}");
                    }
                    RenderValue::Flag(_) => assert_eq!(expected.kind(), J_BOOL, "{key:?}"),
                }
            }

            let patch = build_render_patch(preset, lib);
            assert_eq!(patch.view().text(c"technique"), preset.technique);
            for &(key, value) in preset.fields {
                let got = patch.view().field(key);
                match value {
                    RenderValue::Text(s) => assert_eq!(got.as_text(), s, "{:?} {:?}", preset.id, key),
                    RenderValue::Num(n) => {
                        assert!(
                            (got.scalar_number() - n).abs() < 1e-6,
                            "{:?} {:?}: {} != {}",
                            preset.id,
                            key,
                            got.scalar_number(),
                            n
                        );
                    }
                    RenderValue::Flag(b) => {
                        assert_eq!(got.scalar_number() != 0.0, b, "{:?} {:?}", preset.id, key);
                    }
                }
            }
        }
        for required in [
            c"standard",
            c"lines",
            c"pbr",
            c"clay",
            c"glass",
            c"technical",
            c"watercolor",
            c"handdrawn",
            c"duotone",
        ] {
            assert!(
                techniques.contains(required),
                "missing render technique {required:?}"
            );
        }
    }

    #[test]
    fn style_palette_applies_to_all_matching_types_and_preserves_geometry() {
        let library = load_library();
        let lib = library.view();
        let mut drawing = json::Owned::from_bytes(
            br#"{
                "walls": [
                    {"id": "w1", "kind": "exterior"},
                    {"id": "r1", "kind": "railing", "height": 36},
                    {"id": "dr1", "kind": "deck-railing", "deckRail": {"edge": "railing"}}
                ],
                "openings": [
                    {"id": "win1", "kind": "window", "wallId": "w1", "style": "double-hung", "width": 36, "height": 48, "sill": 32, "offset": 60},
                    {"id": "door1", "kind": "door", "wallId": "w1", "style": "hinged", "width": 36, "height": 80, "sill": 0, "offset": 120},
                    {"id": "mul1", "wallId": "w1", "offset": 200, "mulled": {"components": [
                        {"kind": "window", "style": "double-hung", "width": 30, "height": 48},
                        {"kind": "door", "style": "hinged", "width": 36, "height": 80}
                    ]}}
                ],
                "stairs": [
                    {"id": "st1", "type": "straight", "width": 40},
                    {"id": "sp1", "type": "spiral", "width": 36},
                    {"id": "rm1", "type": "ramp", "width": 42}
                ],
                "objects": [
                    {"id": "cb1", "catalogId": "cab-base", "width": 30, "depth": 24, "height": 34.5, "x": 10, "y": 20},
                    {"id": "cw1", "catalogId": "cab-wall-open", "width": 24, "depth": 12, "height": 30, "x": 10, "y": 20},
                    {"id": "cf1", "catalogId": "cab-filler-base", "width": 3, "depth": 24, "height": 34.5, "x": 40, "y": 20},
                    {"id": "fx1", "catalogId": "fx-fridge-french-36", "x": 80, "y": 20},
                    {"id": "fx2", "catalogId": "fx-sink-kitchen-double-33", "x": 120, "y": 20},
                    {"id": "fp1", "catalogId": "fx-fireplace-masonry", "x": 160, "y": 20},
                    {"id": "el1", "catalogId": "el-light-pendant", "x": 200, "y": 20}
                ],
                "materials": {
                    "win1:hardware": "metal-chrome",
                    "cb1:door": "cabinet-black"
                }
            }"#,
        )
        .unwrap();

        let targets = [
            (c"walls", 0), // ordinary wall: should be skipped as non-matching
            (c"walls", 1),
            (c"walls", 2),
            (c"openings", 0),
            (c"openings", 1),
            (c"openings", 2),
            (c"stairs", 0),
            (c"stairs", 1),
            (c"stairs", 2),
            (c"objects", 0),
            (c"objects", 1),
            (c"objects", 2),
            (c"objects", 3),
            (c"objects", 4),
            (c"objects", 5),
            (c"objects", 6),
        ];

        let craftsman = &STYLE_PALETTES[1];
        let report = apply_style_to_targets(
            drawing.edit(),
            lib,
            PlanRef::empty(),
            &targets,
            craftsman,
        );
        assert_eq!(report.applied, 15);
        assert_eq!(report.skipped_other, 1);
        assert_eq!(report.skipped_locked, 0);

        let v = drawing.view();
        let mats = v.field(c"materials");

        // Window keeps dimensions and gets craftsman trim + bronze hardware.
        let win = v.field(c"openings").at(0);
        assert_eq!(win.num(c"width"), 36.0);
        assert_eq!(win.num(c"offset"), 60.0);
        assert_eq!(win.text(c"lites"), c"craftsman");
        assert!(win.flag(c"topSashOnly"));
        assert_eq!(win.text(c"hardware"), c"bronze");
        assert_eq!(win.property(c"casing.style").as_text(), c"craftsman");
        assert!(win.property(c"lintel.exterior").scalar_number() != 0.0);
        assert_eq!(mats.text(c"win1:frame"), c"window-frame-bronze");
        assert!(!mats.has(c"win1:hardware"));

        // Door keeps dimensions and style.
        let door = v.field(c"openings").at(1);
        assert_eq!(door.text(c"style"), c"hinged");
        assert_eq!(door.num(c"width"), 36.0);
        assert_eq!(mats.text(c"door1:leaf"), c"door-oak");

        // Mulled components get per-component properties and indexed slots.
        let mul = v.field(c"openings").at(2).property(c"mulled.components");
        assert_eq!(mul.at(0).text(c"lites"), c"craftsman");
        assert_eq!(mul.at(1).text(c"hardware"), c"bronze");
        assert_eq!(mats.text(c"mul1:c0:frame"), c"window-frame-bronze");
        assert_eq!(mats.text(c"mul1:c1:leaf"), c"door-oak");

        // Stairs respect shape constraints (spiral has no stringers, ramp has no risers).
        let straight = v.field(c"stairs").at(0);
        assert_eq!(straight.text(c"stringers"), c"closed");
        assert_eq!(mats.text(c"st1:tread"), c"wood-oak");
        assert_eq!(mats.text(c"st1:stringer"), c"wood-oak");
        let spiral = v.field(c"stairs").at(1);
        assert!(!spiral.has(c"stringers"));
        assert!(!mats.has(c"sp1:stringer"));
        let ramp = v.field(c"stairs").at(2);
        assert!(!ramp.has(c"openRisers"));
        assert!(!mats.has(c"rm1:riser"));
        assert_eq!(mats.text(c"rm1:tread"), c"wood-oak");

        // Interior and deck railings updated appropriately.
        let rail = v.field(c"walls").at(1);
        assert_eq!(rail.text(c"railStyle"), c"balusters");
        assert_eq!(mats.text(c"r1:rail"), c"wood-oak");
        let deck_rail = v.field(c"walls").at(2);
        assert_eq!(deck_rail.property(c"deckRail.style").as_text(), c"balusters");
        assert_eq!(deck_rail.text(c"railingMaterial"), c"wood-oak");
        assert_eq!(mats.text(c"dr1:railing"), c"wood-oak");

        // Base cabinet gets shaker doors, props.mat finishes, and clears stale paint override.
        let cab = v.field(c"objects").at(0);
        assert_eq!(cab.num(c"width"), 30.0);
        assert_eq!(cab.property(c"props.doorStyle").as_text(), c"shaker");
        assert_eq!(cab.property(c"props.overlay").as_text(), c"inset");
        assert_eq!(cab.property(c"props.mat.door").as_text(), c"cabinet-cherry");
        assert_eq!(
            cab.property(c"props.mat.countertop").as_text(),
            c"counter-soapstone"
        );
        assert!(!mats.has(c"cb1:door"));

        // Open wall cabinet does not gain a doorStyle override; filler does not gain hardware.
        let open_cab = v.field(c"objects").at(1);
        assert!(!open_cab.field(c"props").has(c"doorStyle"));
        let filler = v.field(c"objects").at(2);
        assert!(!filler.field(c"props").has(c"doorStyle"));
        assert!(!filler.field(c"props").has(c"hardware"));

        // Fixtures only write slots present in their catalog definition.
        assert_eq!(mats.text(c"fx1:body"), c"metal-stainless");
        assert_eq!(mats.text(c"fx1:handle"), c"metal-bronze");
        assert!(!mats.has(c"fx1:faucet"));
        assert_eq!(mats.text(c"fx2:faucet"), c"metal-bronze");
        assert_eq!(mats.text(c"fx2:sink"), c"porcelain-biscuit");
        assert_eq!(mats.text(c"fp1:mantel"), c"wood-oak");
        assert_eq!(mats.text(c"fp1:surround"), c"stone-river-rock");
        assert_eq!(mats.text(c"el1:metal"), c"metal-bronze");
        assert_eq!(mats.text(c"el1:shade"), c"fabric-cream");

        // Re-applying the same palette is idempotent (no redundant undo step).
        let repeat = apply_style_to_targets(
            drawing.edit(),
            lib,
            PlanRef::empty(),
            &targets,
            craftsman,
        );
        assert_eq!(repeat.applied, 0);
        assert_eq!(repeat.unchanged, 15);
    }

    #[test]
    fn locked_layers_are_skipped_while_unlocked_items_update() {
        let library = load_library();
        let lib = library.view();
        let mut drawing = json::Owned::from_bytes(
            br#"{
                "layerLocks": {"windows": true, "cabinets": true},
                "walls": [{"id": "w1", "kind": "exterior"}],
                "openings": [
                    {"id": "win1", "kind": "window", "wallId": "w1", "style": "double-hung"},
                    {"id": "door1", "kind": "door", "wallId": "w1", "style": "hinged"}
                ],
                "objects": [
                    {"id": "cb1", "catalogId": "cab-base"}
                ]
            }"#,
        )
        .unwrap();

        let targets = [(c"openings", 0), (c"openings", 1), (c"objects", 0)];
        let report = apply_style_to_targets(
            drawing.edit(),
            lib,
            PlanRef::empty(),
            &targets,
            &STYLE_PALETTES[0],
        );
        assert_eq!(report.applied, 1);
        assert_eq!(report.skipped_locked, 2);

        let v = drawing.view();
        assert!(!v.field(c"openings").at(0).has(c"hardware"));
        assert_eq!(v.field(c"openings").at(1).text(c"hardware"), c"black");
        assert!(!v.field(c"objects").at(0).has(c"props"));
        assert!(!v.field(c"materials").has(c"win1:frame"));
        assert_eq!(v.field(c"materials").text(c"door1:leaf"), c"door-black");
    }

    #[test]
    fn render_defaults_update_techniques_and_clear_shadowed_view_overrides() {
        let library = load_library();
        let lib = library.view();
        let mut drawing = json::Owned::from_bytes(
            br#"{
                "cameras": [{"id": "cam1"}],
                "renderViews": {"cam1": {"technique": "clay", "exposure": 2.5, "sliceX": true}}
            }"#,
        )
        .unwrap();
        let mut tabs = json::Owned::from_bytes(
            br#"{"overview": {"technique": "lines", "sliceZ": true}}"#,
        )
        .unwrap();

        let pbr = &RENDER_PRESETS[1];
        assert!(apply_render_defaults(
            drawing.edit(),
            tabs.edit(),
            c"overview",
            Some(c"cam1"),
            pbr,
            lib
        ));

        let rendering = drawing.view().field(c"rendering");
        assert_eq!(rendering.text(c"technique"), c"pbr");
        assert_eq!(rendering.property(c"techniques.camera").as_text(), c"pbr");
        assert_eq!(rendering.property(c"techniques.overview").as_text(), c"pbr");
        // Elevations are orthographic, so PBR defaults fall back to standard.
        assert_eq!(
            rendering.property(c"techniques.elevation").as_text(),
            c"standard"
        );

        // Saved camera had shadowed preset keys cleared while keeping sliceX.
        let cam = drawing.view().property(c"renderViews.cam1");
        assert!(!cam.has(c"technique"));
        assert!(!cam.has(c"exposure"));
        assert!(cam.flag(c"sliceX"));

        // Effective render settings for cam1 now reflect the new PBR preset.
        let effective = effective_render_settings(
            lib,
            drawing.view(),
            drawing.view().field(c"cameras").at(0),
            PlanRef::empty(),
            PlanRef::empty(),
        );
        assert_eq!(effective.view().text(c"technique"), c"pbr");
        assert_eq!(effective.view().text(c"toneMapping"), c"agx");
    }

    #[test]
    fn property_mark_rejects_stale_document_and_selection_across_dialogs() {
        with_test_editor(|| {
            let mut drawing = json::Owned::from_bytes(
                br#"{"openings":[{"id":"win1","kind":"window","style":"double-hung"}]}"#,
            )
            .unwrap();
            let editor = app();
            let doc = Document {
                plan: drawing.as_mut_ptr(),
                instance: 7,
                revision: 3,
                ..editor.doc.get()
            };
            let _doc_guard = TemporaryCell::new(&editor.doc, doc);
            let win_ptr = drawing.view().field(c"openings").at(0).as_ptr().cast_mut();
            let _sel_guard = TemporaryCell::new(&editor.sel, win_ptr);
            let _cnt_guard = TemporaryCell::new(&editor.others_count, 0);

            let mark = unsafe { PropertyMark::capture() }.expect("mark captured");
            let captured = unsafe { CapturedSelection::capture(drawing.view(), PlanRef::empty()) };
            assert_eq!(captured.summary.windows, 1);
            assert!(unsafe { mark.current() });

            // Replacing the document instance invalidates the mark.
            editor.doc.set(Document {
                instance: doc.instance + 1,
                ..doc
            });
            assert!(!unsafe { mark.current() });

            // Advancing the revision invalidates the mark.
            editor.doc.set(Document {
                revision: doc.revision + 1,
                ..doc
            });
            assert!(!unsafe { mark.current() });

            // Restoring doc and mutating content without advancing revision also invalidates it.
            editor.doc.set(doc);
            assert!(unsafe { mark.current() });
            drawing
                .edit()
                .field(c"openings")
                .at(0)
                .set_text(c"hardware", c"brass");
            assert!(!unsafe { mark.current() });
        });
    }
}
