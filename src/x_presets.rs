//! Working tools for the Style Palette / Tool and Schedule rows of the
//! public inventory.
//!
//! A row name selects a small fixed recipe. The recipe edits the ordinary
//! HomeCraft fields of the selected cabinets, openings, rooms, walls or
//! stairs, so the result can be changed later in the normal dialogs, saved,
//! and undone in one step. Rows that describe a complete cabinet can also be
//! used with nothing selected, which places one in the middle of the view.
//!
//! The looks are original HomeCraft choices inspired by the row names. They
//! are not copies of the named products. Known approximations:
//!
//! - Clothes, shoes, dishes, trays, feet and other contents are plain boxes
//!   and cylinders beside the cabinet. Using a tool again updates them, but
//!   they do not follow a cabinet that is moved or resized later.
//! - Open web floor trusses and steel joists use the closest stock I-joist.
//! - A three panel folding door uses the native four panel folding door.
//! - Building coverage uses the living area setting of a room.
//! - Area and footing totals are text. Use the tool again to refresh them.
//! - The electrical panel schedule has blank lines for circuits, because
//!   devices do not store a circuit number.
//! - A door closer is not modeled, and a removed handle is painted clear.
use crate::inventory::Row;
use crate::*;
use std::ffi::{CStr, CString};

type Name = &'static CStr;
type Finish = (Name, Name);

/// Something shown inside or around a cabinet. Heights are in inches above
/// the bottom of the cabinet.
#[derive(Clone, Copy, Debug)]
enum Fit {
    Rod(f64),
    /// Garments below a rod, with their length.
    Hang(f64, f64),
    Shelf(f64),
    Folded(f64),
    Shoes(f64),
    Dishes(f64),
    /// Evenly spaced upright dividers.
    Trays(i32),
    Feet,
    /// Curved top corners, stepped from flat blocks.
    Arch,
    Plinth,
}

#[derive(Clone, Copy, Debug)]
struct Cab {
    /// Cabinet families that can change. Empty allows all of them.
    families: &'static str,
    /// Catalog types to change to. The one of the same family is used.
    turn: &'static [Name],
    patch: &'static str,
    place: Option<Name>,
    fits: &'static [Fit],
    reset: bool,
}

fn cab(patch: &'static str) -> Cab {
    Cab {
        families: "",
        turn: &[],
        patch,
        place: None,
        fits: &[],
        reset: false,
    }
}

impl Cab {
    fn only(self, families: &'static str) -> Self {
        Self { families, ..self }
    }
    fn turn(self, turn: &'static [Name]) -> Self {
        Self { turn, ..self }
    }
    fn place(self, item: Name) -> Self {
        Self {
            place: Some(item),
            ..self
        }
    }
    fn fits(self, fits: &'static [Fit]) -> Self {
        Self { fits, ..self }
    }
}

#[derive(Clone, Copy, Debug)]
struct Look {
    door: Name,
    drawer: Name,
    hardware: Name,
    construction: Name,
    overlay: Name,
    edge: Name,
    backsplash: Name,
    crown: bool,
    light_rail: bool,
    base: bool,
    /// Box, door, hardware, countertop and backsplash.
    finish: [Name; 5],
    place: Name,
}

fn look(
    [door, drawer, hardware]: [Name; 3],
    [construction, overlay]: [Name; 2],
    [edge, backsplash]: [Name; 2],
    [crown, light_rail, base]: [bool; 3],
    finish: [Name; 5],
) -> Look {
    Look {
        door,
        drawer,
        hardware,
        construction,
        overlay,
        edge,
        backsplash,
        crown,
        light_rail,
        base,
        finish,
        place: c"cab-base",
    }
}

#[derive(Clone, Copy, Debug)]
enum OpeningStep {
    Keep,
    /// Raise the top of the opening.
    Head(f64),
    /// Set the width of both side units.
    Sides(f64),
    /// Remove the interior or the exterior part of the sill trim.
    Sill {
        interior: bool,
    },
    Open {
        plan: bool,
        open: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct Opening {
    door: &'static str,
    window: &'static str,
    paint: &'static [Finish],
    step: OpeningStep,
}

fn both(patch: &'static str) -> Opening {
    split(patch, patch)
}

/// An empty text leaves that kind of opening alone.
fn split(door: &'static str, window: &'static str) -> Opening {
    Opening {
        door,
        window,
        paint: &[],
        step: OpeningStep::Keep,
    }
}

impl Opening {
    fn paint(self, paint: &'static [Finish]) -> Self {
        Self { paint, ..self }
    }
    fn step(self, step: OpeningStep) -> Self {
        Self { step, ..self }
    }
}

#[derive(Clone, Copy, Debug)]
struct Trim {
    kind: Name,
    profile: Name,
    /// Zero uses the normal size of the profile.
    height: f64,
    offset: f64,
}

fn trim(kind: Name, profile: Name) -> Trim {
    Trim {
        kind,
        profile,
        height: 0.,
        offset: if kind == c"chair" { 36. } else { 0. },
    }
}

#[derive(Clone, Debug)]
struct RoomWork {
    kind: Name,
    patch: &'static str,
    /// Replace the moldings of each listed kind.
    trims: Vec<Trim>,
    no_trim: bool,
    floor: Name,
    ceiling: Name,
    walls: Name,
}

fn room(kind: Name, patch: &'static str) -> RoomWork {
    RoomWork {
        kind,
        patch,
        trims: Vec::new(),
        no_trim: false,
        floor: c"",
        ceiling: c"",
        walls: c"",
    }
}

/// A finished room: floor, wall paint and moldings.
fn finished(kind: Name, floor: Name, walls: Name, trims: &[Finish]) -> RoomWork {
    RoomWork {
        floor,
        walls,
        ceiling: c"paint-ceiling",
        trims: trims.iter().map(|&(k, p)| trim(k, p)).collect(),
        ..room(kind, "{}")
    }
}

#[derive(Clone, Copy, Debug)]
enum Label {
    Hide,
    /// Same as Hide, for objects only.
    HideObject,
    Truncate,
    ClearText,
    ClearScope,
}

#[derive(Clone, Copy, Debug)]
struct Member {
    item: Name,
    at: (f64, f64),
    patch: &'static str,
}

fn member(item: Name, x: f64, y: f64, patch: &'static str) -> Member {
    Member {
        item,
        at: (x, y),
        patch,
    }
}

#[derive(Clone, Debug)]
enum Work {
    Cabinet(Cab),
    Look(Look),
    /// Replace an object by a catalog item, or place that item.
    Swap(Name, &'static str),
    Opening(Opening),
    Room(RoomWork),
    /// Wall height above the floor's wall plate, and a cap at the plate.
    Parapet {
        rise: f64,
        cap: bool,
    },
    Stair(&'static str, &'static [Finish]),
    Framing(&'static str),
    Labels(Label),
    PlateHeight,
    BlockSchedules,
    ColumnBase,
    Group(Vec<Member>),
    Schedule(Name, &'static str),
    AreaTotals,
    FootingVolume,
}

/* Recipes */

const SHELL: &str = r#"{"width":36,"depth":24,"height":84,"props":{"panel":0.75,"doorStyle":"open","crown":false}}"#;
const FRIDGE: &[Name] = &[c"cab-fridge"];

fn closet(name: &str) -> Option<Cab> {
    use Fit::*;
    let full = |patch: &'static str, fits: &'static [Fit]| {
        cab(patch)
            .only("tall")
            .turn(FRIDGE)
            .place(c"cab-fridge")
            .fits(fits)
    };
    let open = |patch: &'static str, fits: &'static [Fit]| {
        cab(patch)
            .only("wall")
            .turn(&[c"cab-wall-open"])
            .place(c"cab-wall-open")
            .fits(fits)
    };
    Some(match name {
        "Painter-Corner Shelf With Hanging and folded clothes(Wall)" => {
            cab(r#"{"height":42,"elevation":42,"props":{"doorStyle":"open"}}"#)
                .only("wall")
                .turn(&[c"cab-wall-corner"])
                .place(c"cab-wall-corner")
                .fits(&[Rod(36.), Folded(1.)])
        }
        "Painter-Rabs Closet Shelf Painter(Wall Cabinet)" => {
            open(r#"{"height":15,"depth":14,"elevation":69}"#, &[])
        }
        "Painter-Shelf With Folded Clothes(Wall)" => {
            open(r#"{"height":18,"depth":14,"elevation":66}"#, &[Folded(1.)])
        }
        "Painter-Clothing Shelf(Full)" => full(
            SHELL,
            &[
                Shelf(14.),
                Folded(14.75),
                Shelf(28.),
                Folded(28.75),
                Shelf(42.),
                Folded(42.75),
                Shelf(56.),
            ],
        ),
        "Painter-Combination Shoe and Hanging(Full)" => full(
            SHELL,
            &[
                Shoes(0.5),
                Shelf(8.),
                Shoes(8.75),
                Shelf(16.),
                Rod(62.),
                Hang(62., 38.),
            ],
        ),
        "Painter-Double Rod Built In Closet(Full)" => full(
            SHELL,
            &[
                Rod(63.),
                Hang(63., 28.),
                Shelf(33.),
                Rod(30.),
                Hang(30., 28.),
            ],
        ),
        "Painter-End Display Shelf" => cab(r#"{"width":12,"props":{"countertop":false}}"#)
            .only("base")
            .turn(&[c"cab-shelf-end"])
            .place(c"cab-shelf-end"),
        "Painter-Floating Clothing Rod(Full)" => cab(r#"{"width":48,"depth":14,"elevation":66}"#)
            .only("shelf")
            .turn(&[c"cab-shelf"])
            .place(c"cab-shelf")
            .fits(&[Rod(-3.), Hang(-3., 40.)]),
        "Painter-Hanging Double Rod(Full)" => full(
            r#"{"width":48,"depth":24,"height":84,"props":{"panel":0.75,"doorStyle":"open","crown":false}}"#,
            &[Rod(63.), Rod(31.)],
        ),
        "Painter-Shoe Shelf 1(Full)" => full(
            r#"{"width":24,"depth":14,"height":84,"props":{"panel":0.75,"doorStyle":"open"}}"#,
            &[Shoes(0.5), Shelf(14.), Shoes(14.75), Shelf(28.), Shelf(42.), Shelf(56.)],
        ),
        "Painter-Shoe Shelf 2(Full)" => full(
            r#"{"width":30,"depth":14,"height":84,"props":{"panel":0.75,"doorStyle":"open"}}"#,
            &[
                Shoes(0.5),
                Shelf(11.),
                Shoes(11.75),
                Shelf(22.),
                Shoes(22.75),
                Shelf(33.),
                Shelf(44.),
                Shelf(55.),
            ],
        ),
        "Painter-Shoe Shelf 3(Full)" => full(
            r#"{"width":36,"depth":14,"height":84,"props":{"panel":0.75,"doorStyle":"open"}}"#,
            &[
                Shoes(0.5),
                Shelf(9.),
                Shoes(9.75),
                Shelf(18.),
                Shoes(18.75),
                Shelf(27.),
                Shoes(27.75),
                Shelf(36.),
                Shelf(45.),
                Shelf(54.),
            ],
        ),
        "Painter-Shoe Shelf 4(Full)" => full(
            r#"{"width":42,"depth":14,"height":90,"props":{"panel":0.75,"doorStyle":"open"}}"#,
            &[
                Shoes(0.5),
                Shelf(8.),
                Shoes(8.75),
                Shelf(16.),
                Shoes(16.75),
                Shelf(24.),
                Shoes(24.75),
                Shelf(32.),
                Shoes(32.75),
                Shelf(40.),
                Shelf(48.),
                Shelf(56.),
            ],
        ),
        "Painter-Shoe Shelf 5(Full)" => full(
            r#"{"width":42,"depth":14,"height":96,"props":{"panel":0.75,"doorStyle":"open","crown":true}}"#,
            &[
                Shoes(0.5),
                Shelf(8.),
                Shoes(8.75),
                Shelf(16.),
                Shoes(16.75),
                Shelf(24.),
                Shoes(24.75),
                Shelf(32.),
                Shoes(32.75),
                Shelf(40.),
                Shoes(40.75),
                Shelf(48.),
                Shoes(48.75),
                Shelf(56.),
            ],
        ),
        "Painter-Shoe Shelf With Drawers" => {
            cab(r#"{"width":30,"depth":16,"props":{"face":[{"type":"opening"},{"type":"drawer","h":8,"n":1},{"type":"drawer","h":8,"n":1}]}}"#)
                .only("tall")
                .place(c"cab-pantry")
                .fits(&[Shoes(22.), Shoes(36.), Shoes(50.)])
        }
        "Painter-Single Rod Built-In Closet(Full)" => {
            full(SHELL, &[Rod(63.), Hang(63., 46.)])
        }
        "Painter-Vanity" => {
            cab(r#"{"width":36,"depth":18,"height":29.5,"props":{"vanitySink":"none","faucet":false,"toeKick":false,"backsplash":"none","face":[{"type":"drawer","h":5,"n":2},{"type":"opening"}]}}"#)
                .only("vanity")
                .place(c"cab-vanity")
        }
        r#"Rabs 15" Shelf Painter(Shelf System)"# => {
            open(r#"{"width":15,"depth":12,"height":30}"#, &[])
        }
        r#"Rabs 30" Shelf Painter(Shelf System)"# => {
            open(r#"{"width":30,"depth":12,"height":30}"#, &[])
        }
        r#"Rabs 45" 15/30 Split Shelf Painter"# => {
            open(r#"{"width":45,"depth":12,"height":30}"#, &[Fit::Trays(1)])
        }
        "Rabs Bookshelf Quick Tools" => cab(
            r#"{"depth":12,"props":{"doorStyle":"open","face":[{"type":"opening"}],"toeKick":true,"baseMolding":true}}"#,
        )
        .only("base wall tall")
        .place(c"cab-pantry"),
        _ => return None,
    })
}

fn kitchen(name: &str) -> Option<Cab> {
    use Fit::*;
    const BASE: Option<Name> = Some(c"cab-base");
    const FLOOR: &str = "base vanity island tall";
    const TOPS: &str = "base vanity island";
    let base = |patch: &'static str| Cab {
        place: BASE,
        ..cab(patch).only(TOPS)
    };
    let tall = |patch: &'static str| cab(patch).only("tall").place(c"cab-pantry");
    let upper = |patch: &'static str| cab(patch).only("wall").place(c"cab-wall");
    Some(match name {
        "Countertop Overhang-0 (Removes Lower Molding)" => {
            cab(r#"{"props":{"overhang":0,"overhangSides":null,"baseMolding":false}}"#).only(TOPS)
        }
        "Countertop Overhang-1" => {
            cab(r#"{"props":{"overhang":1,"overhangSides":null}}"#).only(TOPS)
        }
        "Countertop Overhang-2" => {
            cab(r#"{"props":{"overhang":2,"overhangSides":null}}"#).only(TOPS)
        }
        "Countertop Overhang-3" => {
            cab(r#"{"props":{"overhang":3,"overhangSides":null}}"#).only(TOPS)
        }
        "Recessed Cab Doors" => {
            cab(r#"{"props":{"construction":"framed","overlay":"inset","stile":2,"reveal":0.0625}}"#)
        }
        "038-Custom Cabinet Generator(For Windows)" => base(
            r#"{"width":36,"props":{"face":[{"type":"drawer","h":6,"n":2},{"type":"double-door"}],"sides":{"left":"paneled","right":"paneled"}}}"#,
        ),
        "Angled Cabinet Generator(Cabinet)" => cab("{}")
            .only("base")
            .turn(&[c"cab-end-base"])
            .place(c"cab-end-base"),
        "185-Angle Cabinet Painter" => cab("{}")
            .only("base wall")
            .turn(&[c"cab-wall-corner", c"cab-end-base"])
            .place(c"cab-wall-corner"),
        "135-Rabs Revert To Default Cab" => Cab {
            reset: true,
            ..cab("{}")
        },
        "137-Rabs Garbage Pullout" => base(
            r#"{"width":18,"label":"TRASH","props":{"face":[{"type":"drawer"}]}}"#,
        )
        .only("base"),
        "2-Drawer Garbage Pullout" => base(
            r#"{"width":18,"label":"TRASH","props":{"face":[{"type":"drawer","h":6},{"type":"drawer"}]}}"#,
        )
        .only("base"),
        "138-Rabs 2 Drawer Painter" => {
            base(r#"{"props":{"face":[{"type":"drawer"},{"type":"drawer"}]}}"#)
        }
        "139-Rabs 3 Drawer Painter" => base(
            r#"{"props":{"face":[{"type":"drawer","h":6.5},{"type":"drawer"},{"type":"drawer"}]}}"#,
        ),
        "140-Rabs 4 Drawer Painter" => base(
            r#"{"props":{"face":[{"type":"drawer","h":6},{"type":"drawer"},{"type":"drawer"},{"type":"drawer"}]}}"#,
        ),
        "142-Rabs Full Height Double Door" => {
            base(r#"{"props":{"face":[{"type":"double-door"}]}}"#).only("base vanity wall tall")
        }
        "202-Full Height Single Door-Quick Tool" => {
            base(r#"{"props":{"face":[{"type":"door-left"}]}}"#).only("base vanity wall tall")
        }
        "143-Rabs Corner Cabinet with Double Door" => {
            cab(r#"{"width":42,"depth":24,"props":{"cornerType":"blind","doors":2}}"#)
                .only("base")
                .turn(&[c"cab-corner-base"])
                .place(c"cab-corner-base")
        }
        "201-Rabs Blind Corner Painter" => {
            cab(r#"{"width":45,"depth":24,"props":{"cornerType":"blind","doors":1}}"#)
                .only("base")
                .turn(&[c"cab-corner-base"])
                .place(c"cab-corner-base")
        }
        "205-Susan Painter" => {
            cab(r#"{"width":36,"depth":36,"props":{"cornerType":"lazy-susan"}}"#)
                .only("base")
                .turn(&[c"cab-corner-base"])
                .place(c"cab-corner-base")
        }
        "144-Rabs Flush Filler to Floor" => cab(r#"{"width":3,"props":{"toeKick":false}}"#)
            .only("base tall")
            .turn(&[c"cab-filler-base", c"cab-filler-tall"])
            .place(c"cab-filler-base"),
        "145-Rabs Flush Filler Quick Tool" => cab(r#"{"width":3}"#)
            .only("base wall tall")
            .turn(&[c"cab-filler-base", c"cab-filler-wall", c"cab-filler-tall"])
            .place(c"cab-filler-wall"),
        "147-Rabs Add Backsplash" => {
            cab(r#"{"props":{"countertop":true,"backsplash":"full"}}"#).only("base vanity")
        }
        "148-Rabs Backsplash Delete" => cab(r#"{"props":{"backsplash":"none"}}"#).only(TOPS),
        "149-Rabs Add Eased Edge" => cab(r#"{"props":{"counterEdge":"eased"}}"#).only(TOPS),
        "150-Rabs Flush Toe Quick Tool" => {
            cab(r#"{"props":{"toeKick":true,"toeDepth":0}}"#).only(FLOOR)
        }
        "184-Toekick Delete" => cab(r#"{"props":{"toeKick":false}}"#).only(FLOOR),
        "189-Closed Toe Quick Tool(Style Palette)" => {
            cab(r#"{"props":{"toeKick":false,"baseMolding":true}}"#).only(FLOOR)
        }
        "188-Side Toe Kick Quick Tool(Style Palette)" => {
            cab(r#"{"props":{"toeKick":true,"toeDepth":3,"flatSides":false}}"#).only(FLOOR)
        }
        "194-Add Toekick Quick Tool" => {
            cab(r#"{"props":{"toeKick":true,"toeHeight":4,"toeDepth":3,"baseMolding":false}}"#)
                .only(FLOOR)
        }
        "197 - Add Cabinet Foot Quick Tool" => {
            base(r#"{"props":{"toeKick":true,"toeHeight":4,"toeDepth":3}}"#).fits(&[Feet])
        }
        "151-Rabs 12 inch Back Overhang" => {
            cab(r#"{"props":{"overhangSides":{"back":12}}}"#).only(TOPS)
        }
        "152-Rabs 12 inch Front Overhang" => {
            cab(r#"{"props":{"overhangSides":{"front":12}}}"#).only(TOPS)
        }
        "153-Rabs 12 inch Island Overhang" => {
            cab(r#"{"props":{"overhang":12,"overhangSides":null}}"#)
                .only("island base")
                .place(c"cab-island")
        }
        "191-Default Counter Overhang Quick Tool" => {
            cab(r#"{"props":{"overhang":null,"overhangSides":null}}"#).only(TOPS)
        }
        "154-Rabs Island Support Painter" => cab(r#"{"props":{"seating":12}}"#)
            .only("island")
            .place(c"cab-island"),
        "167-Rabs Microwave Painter ( Full-Wall-Base)" => cab(
            r#"{"label":"MW","props":{"face":[{"type":"drawer","h":10},{"type":"appliance","h":17},{"type":"door"}]}}"#,
        )
        .only("base tall wall")
        .place(c"cab-pantry"),
        "169-Rabs Glass Door Tool" => {
            cab(r#"{"props":{"doorStyle":"glass"}}"#).only("wall tall base")
        }
        "170-Rabs Oven with Hood Painter" => return None,
        "175-Rabs Cabs Add Molding" => {
            cab(r#"{"props":{"crown":true,"lightRail":true,"baseMolding":true}}"#)
        }
        "176-Rabs Cabs Delete Molding" => {
            cab(r#"{"props":{"crown":false,"lightRail":false,"baseMolding":false}}"#)
        }
        "179-Light Rail Painter" => cab(r#"{"props":{"lightRail":true}}"#).only("wall"),
        "Cab Crown for 8' Ceiling" => {
            upper(r#"{"height":36,"elevation":54,"props":{"crown":true}}"#)
        }
        "180-Rabs Bookshelf Quick Tools" => cab(
            r#"{"props":{"doorStyle":"open","face":[{"type":"opening"}],"hardware":"none"}}"#,
        )
        .only("base wall tall")
        .place(c"cab-base"),
        "187-Appliance Garage Quick Tool (Style Palette)" => upper(
            r#"{"width":24,"depth":14,"height":18,"elevation":36,"label":"APPL. GARAGE","props":{"lightRail":false,"face":[{"type":"door","style":"slab"}]}}"#,
        ),
        "190-Replace Material Quick Tool" => {
            cab(r#"{"props":{"mat":{"box":"cabinet-oak","door":"cabinet-oak"}}}"#)
        }
        "198 - Framed Overlay Door Painter" => {
            cab(r#"{"props":{"construction":"framed","overlay":"traditional","overlap":0.5}}"#)
        }
        "199 - Frameless Inset" => {
            cab(r#"{"props":{"construction":"frameless","overlay":"inset","reveal":0.125}}"#)
        }
        "203-Rabs Panel Front Dishwasher" => base(
            r#"{"width":24,"label":"DW","props":{"face":[{"type":"false-drawer","h":6},{"type":"blank"}]}}"#,
        )
        .only("base"),
        r#"208 - 42" High Cabinet For Peninsula Or Island Bar Top"# => {
            cab(r#"{"height":40.5,"props":{"overhangSides":{"back":12},"backsplash":"none"}}"#)
                .only("base island")
                .place(c"cab-base")
        }
        "38-Rabs Panel Front" => cab(
            r#"{"props":{"hardware":"none","face":[{"type":"blank"}],"sides":{"left":"paneled","right":"paneled"}}}"#,
        )
        .only("base wall tall vanity"),
        "Divider Trays Painter - Adjustable By Rescaling Tray material In X Value" => {
            base(r#"{"props":{"doorStyle":"open","drawers":0,"face":[{"type":"opening"}]}}"#)
                .fits(&[Trays(5)])
        }
        "Rabs Tray Divider (Pallet Painter)" => {
            base(r#"{"width":12,"props":{"doorStyle":"open","drawers":0,"face":[{"type":"opening"}]}}"#)
                .fits(&[Trays(3)])
        }
        "Extended Stile Painter" => {
            cab(r#"{"props":{"construction":"framed","overlay":"inset","stile":3}}"#)
        }
        "Rabs Glass Upper With Dishes-1" => {
            upper(r#"{"height":30,"props":{"doorStyle":"glass"}}"#)
                .turn(&[c"cab-wall-glass"])
                .place(c"cab-wall-glass")
                .fits(&[Dishes(0.75), Dishes(16.)])
        }
        "Rabs Glass Upper With Dishes-2" => {
            upper(r#"{"height":42,"props":{"doorStyle":"glass"}}"#)
                .turn(&[c"cab-wall-glass"])
                .place(c"cab-wall-glass")
                .fits(&[Dishes(0.75), Dishes(15.), Dishes(29.)])
        }
        "Rabs Open Laminated Shelves-Quick Tool" => {
            upper(r#"{"props":{"mat":{"box":"counter-laminate"}}}"#)
                .turn(&[c"cab-wall-open"])
                .place(c"cab-wall-open")
        }
        "Walkthrough Pantry Door Cabinet" => tall(
            r#"{"width":36,"height":84,"label":"PANTRY DOOR","props":{"toeKick":false,"drawers":0,"face":[{"type":"double-door"}]}}"#,
        ),
        "Z-Z-Z-Rabs Arched Cabinet Converting tool" => {
            cab(r#"{"props":{"doorStyle":"open","face":[{"type":"opening"}]}}"#)
                .only("wall tall base")
                .place(c"cab-wall")
                .fits(&[Arch])
        }
        "Curve Symbol Generator From Cabinet" => cab(r#"{"width":12,"depth":24}"#)
            .only("base")
            .turn(&[c"cab-shelf-end"])
            .place(c"cab-shelf-end"),
        "RABS 3.5 3-PANEL WALL" => tall(
            r#"{"width":96,"depth":1.5,"height":96,"label":"PANELS","props":{"toeKick":false,"construction":"framed","overlay":"inset","stile":3.5,"doorStyle":"shaker","hardware":"none","face":[{"type":"blank","n":3}]}}"#,
        ),
        r#"RABS 3.5" 4-PANEL WALL"# => tall(
            r#"{"width":96,"depth":1.5,"height":96,"label":"PANELS","props":{"toeKick":false,"construction":"framed","overlay":"inset","stile":3.5,"doorStyle":"shaker","hardware":"none","face":[{"type":"blank","n":4}]}}"#,
        ),
        r#"RABS 5.5" PANEL WALL"# => tall(
            r#"{"width":96,"depth":1.5,"height":96,"label":"PANELS","props":{"toeKick":false,"construction":"framed","overlay":"inset","stile":4,"doorStyle":"raised","hardware":"none","face":[{"type":"blank","n":3,"h":36},{"type":"blank","n":3}]}}"#,
        ),
        "RABS SLATTED PANEL 1" => tall(
            r#"{"width":48,"depth":1.5,"height":96,"label":"SLATS","props":{"toeKick":false,"doorStyle":"slab","hardware":"none","mat":{"box":"cabinet-oak","door":"cabinet-oak"},"face":[{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"}]}}"#,
        ),
        "RABS SLATTED PANEL 2" => tall(
            r#"{"width":24,"depth":1.5,"height":96,"label":"SLATS","props":{"toeKick":false,"doorStyle":"slab","hardware":"none","mat":{"box":"cabinet-walnut","door":"cabinet-walnut"},"face":[{"type":"blank","n":6}]}}"#,
        ),
        "RABS V-PANEL" => tall(
            r#"{"width":36,"depth":0.75,"height":96,"label":"V-PANEL","props":{"toeKick":false,"doorStyle":"slab","construction":"frameless","hardware":"none","face":[{"type":"blank","n":6}]}}"#,
        ),
        "Over Toilet Cabinet" => {
            upper(r#"{"width":24,"depth":8,"height":30,"elevation":48,"props":{"crown":true}}"#)
        }
        "Depth to 21" => cab(r#"{"depth":21}"#).only(TOPS),
        _ => return None,
    })
}

fn vanity(name: &str) -> Option<Cab> {
    let one = |patch: &'static str| cab(patch).only("vanity").place(c"cab-vanity");
    Some(match name {
        "2 Drawer Floating Vanity Painter" => one(
            r#"{"height":18,"elevation":14.5,"props":{"doorStyle":"slab","drawerStyle":"slab","toeKick":false,"hardware":"none","vanitySink":"integrated","face":[{"type":"drawer"},{"type":"drawer"}],"mat":{"box":"cabinet-walnut","door":"cabinet-walnut","countertop":"counter-solid-white"}}}"#,
        ),
        "Double Shaker Vanity" => one(
            r#"{"width":60,"props":{"doorStyle":"shaker","drawerStyle":"shaker","hardware":"knob","mat":{"box":"cabinet-white","door":"cabinet-white","countertop":"counter-marble","hardware":"metal-chrome"}}}"#,
        )
        .turn(&[c"cab-vanity-double"])
        .place(c"cab-vanity-double"),
        "Garza Vanity" => one(
            r#"{"width":48,"props":{"doorStyle":"slab","drawerStyle":"slab","hardware":"bar","vanitySink":"vessel","face":[{"type":"drawer","h":8},{"type":"double-door"}],"mat":{"box":"cabinet-espresso","door":"cabinet-espresso","countertop":"counter-concrete","hardware":"metal-black"}}}"#,
        ),
        "Scott Bell Oak Painter Vanity" => one(
            r#"{"props":{"doorStyle":"shaker","drawerStyle":"slab","mat":{"box":"cabinet-oak","door":"cabinet-oak","hardware":"metal-brass"}}}"#,
        ),
        "Scott Bell Oak Vanity" => one(
            r#"{"width":48,"props":{"doorStyle":"shaker","drawerStyle":"slab","counterEdge":"eased","face":[{"type":"false-drawer","h":7},{"type":"double-door","h":15},{"type":"drawer"}],"mat":{"box":"cabinet-oak","door":"cabinet-oak","countertop":"counter-quartz-white","hardware":"metal-brass"}}}"#,
        ),
        "Shaker and Slab Inset Vanity" => one(
            r#"{"props":{"construction":"framed","overlay":"inset","doorStyle":"shaker","drawerStyle":"slab","hardware":"knob","mat":{"box":"cabinet-sage","door":"cabinet-sage","countertop":"counter-quartz-calacatta"}}}"#,
        ),
        "Shaker with slab on overlay vanity" => one(
            r#"{"props":{"construction":"framed","overlay":"full","doorStyle":"shaker","drawerStyle":"slab","hardware":"bar","mat":{"box":"cabinet-navy","door":"cabinet-navy","countertop":"counter-quartz-white"}}}"#,
        ),
        _ => return None,
    })
}

fn kitchen_look(name: &str) -> Option<Look> {
    const SLAB: [Name; 3] = [c"slab", c"slab", c"bar"];
    const PLAIN: [Name; 3] = [c"slab", c"slab", c"none"];
    const SHAKER: [Name; 3] = [c"shaker", c"shaker", c"bar"];
    const KNOB: [Name; 3] = [c"shaker", c"shaker", c"knob"];
    const CUP: [Name; 3] = [c"shaker", c"slab", c"cup"];
    const RAISED: [Name; 3] = [c"raised", c"raised", c"knob"];
    const FLAT: [Name; 2] = [c"frameless", c"full"];
    const FULL: [Name; 2] = [c"framed", c"full"];
    const INSET: [Name; 2] = [c"framed", c"inset"];
    const OLD: [Name; 2] = [c"framed", c"traditional"];
    const NONE: [bool; 3] = [false; 3];
    const CROWN: [bool; 3] = [true, false, false];
    const ALL: [bool; 3] = [true; 3];
    let on = |place, look: Look| Look { place, ..look };
    Some(match name {
        "E38" => look(
            SLAB,
            FLAT,
            [c"square", c"full"],
            NONE,
            [
                c"cabinet-gray",
                c"cabinet-walnut",
                c"metal-black",
                c"counter-quartz-gray",
                c"tile-gray-24",
            ],
        ),
        "Ashford Kitchen (Style Palette)" => look(
            RAISED,
            OLD,
            [c"bevel", c"4in"],
            ALL,
            [
                c"cabinet-cream",
                c"cabinet-cream",
                c"metal-bronze",
                c"counter-granite-brown",
                c"tile-travertine",
            ],
        ),
        "Astoria Kitchen (Style Palette)" => look(
            SHAKER,
            INSET,
            [c"eased", c"full"],
            CROWN,
            [
                c"cabinet-black",
                c"cabinet-black",
                c"metal-brass",
                c"counter-marble",
                c"tile-mosaic-marble",
            ],
        ),
        "Bar(Style Palette)" => look(
            CUP,
            INSET,
            [c"bullnose", c"none"],
            [false, false, true],
            [
                c"cabinet-espresso",
                c"cabinet-espresso",
                c"metal-brass",
                c"counter-granite-black",
                c"tile-subway-black",
            ],
        ),
        "Belvedere Kitchen (Style Palette)" => look(
            RAISED,
            FULL,
            [c"bullnose", c"full"],
            ALL,
            [
                c"cabinet-cherry",
                c"cabinet-cherry",
                c"metal-bronze",
                c"counter-granite-black",
                c"tile-beige-18",
            ],
        ),
        "Brighton Belle Kitchen (Style Palette)" => look(
            CUP,
            INSET,
            [c"eased", c"full"],
            ALL,
            [
                c"cabinet-white",
                c"cabinet-blue-gray",
                c"metal-nickel-polished",
                c"counter-butcher-block",
                c"tile-subway-white",
            ],
        ),
        "Cee Bee Kitchen(Style Palette)" => look(
            KNOB,
            FULL,
            [c"square", c"4in"],
            NONE,
            [
                c"cabinet-maple",
                c"cabinet-maple",
                c"metal-brushed",
                c"counter-laminate",
                c"tile-white-12",
            ],
        ),
        "Dark Modern Kitchen" => look(
            SLAB,
            FLAT,
            [c"square", c"full"],
            NONE,
            [
                c"cabinet-black",
                c"cabinet-espresso",
                c"metal-black",
                c"counter-concrete",
                c"tile-slate",
            ],
        ),
        "El Toyonal Cabinet Pallet" => look(
            PLAIN,
            FLAT,
            [c"square", c"full"],
            NONE,
            [
                c"cabinet-oak",
                c"cabinet-oak",
                c"metal-black",
                c"counter-soapstone",
                c"tile-terracotta",
            ],
        ),
        "Forest Glen Kitchen (Style Palette)" => look(
            CUP,
            FULL,
            [c"eased", c"full"],
            CROWN,
            [
                c"cabinet-green",
                c"cabinet-green",
                c"metal-brass",
                c"counter-butcher-block",
                c"tile-zellige-white",
            ],
        ),
        "Gator Bath" => on(
            c"cab-vanity",
            look(
                KNOB,
                FULL,
                [c"eased", c"4in"],
                NONE,
                [
                    c"cabinet-green",
                    c"cabinet-green",
                    c"metal-chrome",
                    c"counter-solid-white",
                    c"tile-zellige-green",
                ],
            ),
        ),
        "Hampton Court (Style Palette)" => look(
            RAISED,
            INSET,
            [c"bullnose", c"full"],
            ALL,
            [
                c"cabinet-white",
                c"cabinet-white",
                c"metal-nickel-polished",
                c"counter-quartz-calacatta",
                c"tile-marble",
            ],
        ),
        "Kensington Kitchen (Style Palette)" => look(
            SHAKER,
            INSET,
            [c"bevel", c"full"],
            ALL,
            [
                c"cabinet-white",
                c"cabinet-navy",
                c"metal-brass",
                c"counter-marble",
                c"tile-subway-white",
            ],
        ),
        "Kensington Kitchen Double Oven (Style Palette)" => on(
            c"cab-oven",
            look(
                SHAKER,
                INSET,
                [c"bevel", c"full"],
                CROWN,
                [
                    c"cabinet-white",
                    c"cabinet-navy",
                    c"metal-brass",
                    c"counter-marble",
                    c"tile-subway-white",
                ],
            ),
        ),
        "Kensington Kitchen Panel Fridge (Style Palette)" => on(
            c"cab-fridge",
            look(
                SHAKER,
                INSET,
                [c"bevel", c"full"],
                CROWN,
                [
                    c"cabinet-navy",
                    c"cabinet-navy",
                    c"metal-brass",
                    c"counter-marble",
                    c"tile-subway-white",
                ],
            ),
        ),
        "Malibu Kitchen (Style Palette)" => look(
            PLAIN,
            FLAT,
            [c"eased", c"full"],
            NONE,
            [
                c"cabinet-white",
                c"cabinet-white",
                c"metal-stainless",
                c"counter-solid-white",
                c"tile-hex-white",
            ],
        ),
        "Meadowbrook Kitchen (Style Palette)" => look(
            KNOB,
            INSET,
            [c"eased", c"full"],
            ALL,
            [
                c"cabinet-sage",
                c"cabinet-sage",
                c"metal-bronze",
                c"counter-soapstone",
                c"tile-subway-white",
            ],
        ),
        "Pinehurst Kitchen (Style Palette)" => look(
            RAISED,
            OLD,
            [c"eased", c"4in"],
            CROWN,
            [
                c"cabinet-maple",
                c"cabinet-maple",
                c"metal-bronze",
                c"counter-granite-brown",
                c"tile-slate",
            ],
        ),
        "Rabs 50s Oakland Vibe 1" => look(
            [c"slab", c"slab", c"knob"],
            OLD,
            [c"bullnose", c"4in"],
            NONE,
            [
                c"cabinet-white",
                c"cabinet-sage",
                c"metal-chrome",
                c"counter-laminate",
                c"tile-checker",
            ],
        ),
        "Rabs 50s Oakland Vibe 3" => look(
            [c"slab", c"slab", c"cup"],
            OLD,
            [c"bullnose", c"full"],
            NONE,
            [
                c"cabinet-cream",
                c"cabinet-blue-gray",
                c"metal-chrome",
                c"counter-laminate",
                c"tile-penny-white",
            ],
        ),
        "Rabs Coastal-1" => look(
            KNOB,
            FULL,
            [c"eased", c"full"],
            CROWN,
            [
                c"cabinet-white",
                c"cabinet-blue-gray",
                c"metal-brushed",
                c"counter-quartz-white",
                c"tile-zellige-white",
            ],
        ),
        "Rabs Summerhill Cabinet Style Pallet" => look(
            CUP,
            FULL,
            [c"eased", c"4in"],
            CROWN,
            [
                c"cabinet-cream",
                c"cabinet-cream",
                c"metal-brass",
                c"counter-butcher-block",
                c"tile-subway-white",
            ],
        ),
        "Rabs Thousand Cab Style" => look(
            SHAKER,
            FULL,
            [c"square", c"4in"],
            NONE,
            [
                c"cabinet-gray",
                c"cabinet-gray",
                c"metal-stainless",
                c"counter-quartz-white",
                c"tile-subway-gray",
            ],
        ),
        "Riverstone Kitchen(Style Palette)" => look(
            SHAKER,
            FULL,
            [c"bevel", c"full"],
            CROWN,
            [
                c"cabinet-blue-gray",
                c"cabinet-gray",
                c"metal-black",
                c"counter-granite-black",
                c"tile-travertine",
            ],
        ),
        "SB LIGHT OAK WITH DARK COUNTERS" => look(
            [c"shaker", c"slab", c"bar"],
            FULL,
            [c"eased", c"full"],
            NONE,
            [
                c"cabinet-oak",
                c"cabinet-oak",
                c"metal-black",
                c"counter-granite-black",
                c"tile-zellige-white",
            ],
        ),
        "Snyder" => look(
            SHAKER,
            FULL,
            [c"eased", c"full"],
            CROWN,
            [
                c"cabinet-espresso",
                c"cabinet-espresso",
                c"metal-brushed",
                c"counter-quartz-white",
                c"tile-subway-gray",
            ],
        ),
        "Stylized Bamboo Lower" => look(
            PLAIN,
            FLAT,
            [c"square", c"none"],
            NONE,
            [
                c"cabinet-maple",
                c"wood-ash",
                c"metal-black",
                c"counter-quartz-gray",
                c"tile-white-12",
            ],
        ),
        "The Savoy Bath(Style Palette)" => on(
            c"cab-vanity-double",
            look(
                RAISED,
                INSET,
                [c"bullnose", c"4in"],
                [false, false, true],
                [
                    c"cabinet-black",
                    c"cabinet-black",
                    c"metal-gold",
                    c"counter-marble",
                    c"tile-mosaic-marble",
                ],
            ),
        ),
        "Vanguard Kitchen (Style Palette)" => look(
            SLAB,
            FLAT,
            [c"square", c"full"],
            NONE,
            [
                c"cabinet-white",
                c"cabinet-gray",
                c"metal-gunmetal",
                c"counter-stainless",
                c"tile-hex-black",
            ],
        ),
        "Wine Base Cabinet (Style Palette)" => look(
            [c"glass", c"slab", c"bar"],
            FULL,
            [c"eased", c"none"],
            NONE,
            [
                c"cabinet-walnut",
                c"cabinet-walnut",
                c"metal-black",
                c"counter-granite-black",
                c"tile-subway-black",
            ],
        ),
        "The Laura Modern Kitchen" => look(
            PLAIN,
            FLAT,
            [c"eased", c"full"],
            NONE,
            [
                c"cabinet-sage",
                c"cabinet-oak",
                c"metal-black",
                c"counter-quartz-calacatta",
                c"tile-marble",
            ],
        ),
        _ => return None,
    })
}

fn opening(name: &str, folder: &str) -> Option<Opening> {
    use OpeningStep::*;
    let style = |door, window| split(door, window);
    // The takeoff folders use bare sizes as names.
    if folder.ends_with("/Door Width and Window Height") {
        return Some(match name {
            r#"2-0 or 24""# => split(r#"{"width":24}"#, r#"{"height":24}"#),
            r#"2-4 or 28""# => split(r#"{"width":28}"#, r#"{"height":28}"#),
            r#"2-6 or 30""# => split(r#"{"width":30}"#, r#"{"height":30}"#),
            r#"2-8 or 32""# => split(r#"{"width":32}"#, r#"{"height":32}"#),
            r#"3-0 0r 36""# => split(r#"{"width":36}"#, r#"{"height":36}"#),
            r#"3-6 or 42""# => split(r#"{"width":42}"#, r#"{"height":42}"#),
            r#"4-0 or 48""# => split(r#"{"width":48}"#, r#"{"height":48}"#),
            r#"5-0 or 60""# => split(r#"{"width":60}"#, r#"{"height":60}"#),
            r#"6-0 or 72""# => split(r#"{"width":72}"#, r#"{"height":72}"#),
            r#"8-0 or 96""# => split(r#"{"width":96}"#, r#"{"height":96}"#),
            _ => return None,
        });
    }
    if folder.ends_with("/Window Size Tools") {
        // Feet and inches of width, then of height: 3040 is 3'-0" by 4'-0".
        return Some(match name {
            r#"18" side components"# => split("", "{}").step(Sides(18.)),
            "2016" => split("", r#"{"width":24,"height":18}"#),
            "2020" => split("", r#"{"width":24,"height":24}"#),
            "3020" => split("", r#"{"width":36,"height":24}"#),
            "3030" => split("", r#"{"width":36,"height":36}"#),
            "3040" => split("", r#"{"width":36,"height":48}"#),
            "3050" => split("", r#"{"width":36,"height":60}"#),
            "4030" => split("", r#"{"width":48,"height":36}"#),
            "4040" => split("", r#"{"width":48,"height":48}"#),
            "4050" => split("", r#"{"width":48,"height":60}"#),
            "4060" => split("", r#"{"width":48,"height":72}"#),
            _ => return None,
        });
    }
    Some(match name {
        "036-Jamb and casing delete" => both(
            r#"{"frameWidth":0.5,"sillTrim":"none","casing":{"style":"none","interior":false,"exterior":false}}"#,
        ),
        "Exterior Lintel Tool" => {
            both(r#"{"lintel":{"exterior":true,"width":5.5,"extend":4}}"#)
        }
        "Arch Painter" => both(r#"{"arch":{"type":"elliptical","rise":null}}"#),
        "2x2 Lites" => both(r#"{"lites":"colonial","liteCols":2,"liteRows":2}"#),
        "350-Add 16 Door Height And Window Head Height Painter" => both("{}").step(Head(16.)),
        "Rabs Zero Frame-Door Only Quick Tool" => split(r#"{"frameWidth":0.5}"#, ""),
        "Show Closed In 3d" => both("{}").step(Open {
            plan: false,
            open: false,
        }),
        "Show Open In 3d" => both("{}").step(Open {
            plan: false,
            open: true,
        }),
        "Close Door" => split("{}", "").step(Open {
            plan: true,
            open: false,
        }),
        "Open Door" => split("{}", "").step(Open {
            plan: true,
            open: true,
        }),
        "Rabs Shoji Door Panel Painter" => both(
            r#"{"style":"door-fixed","glass":"frosted","lites":"colonial","liteCols":2,"liteRows":5,"muntinWidth":0.75}"#,
        )
        .paint(&[(c"leaf", c"wood-ash"), (c"frame", c"wood-ash"), (c"glass", c"glass-frosted")]),
        "Rabs Shoji Shower Door Painter" => both(
            r#"{"style":"door-sliding-2","glass":"frosted","lites":"colonial","liteCols":2,"liteRows":6,"muntinWidth":0.75}"#,
        )
        .paint(&[
            (c"leaf", c"window-frame-black"),
            (c"frame", c"window-frame-black"),
            (c"glass", c"glass-frosted"),
        ]),
        "Exterior Door" => split(r#"{"location":"exterior"}"#, "")
            .paint(&[(c"leaf", c"paint-red"), (c"frame", c"paint-burgundy")]),
        "Interior Door Style" => split(r#"{"location":"interior"}"#, "")
            .paint(&[(c"leaf", c"paint-blue"), (c"frame", c"paint-sky")]),
        "Interior Pocket Door" => {
            split(r#"{"style":"door-pocket","location":"interior"}"#, "")
                .paint(&[(c"leaf", c"paint-green"), (c"frame", c"paint-mint")])
        }
        "Remove Door Handle" => split("{}", "").paint(&[(c"hardware", c"glass-clear")]),
        "Separate Trim French Door" => split(
            r#"{"style":"door-double","lites":"colonial","liteCols":2,"liteRows":5}"#,
            "",
        )
        .paint(&[(c"frame", c"trim-gray"), (c"casing", c"trim-white"), (c"leaf", c"door-white")]),
        "Separate Trim Sliding Door" => split(r#"{"style":"door-sliding-2"}"#, "").paint(&[
            (c"frame", c"trim-black"),
            (c"casing", c"trim-white"),
            (c"leaf", c"window-frame-white"),
        ]),
        "Twinmotion Color Coding" => both("{}").paint(&[
            (c"leaf", c"paint-blue"),
            (c"frame", c"paint-red"),
            (c"casing", c"paint-yellow"),
            (c"glass", c"paint-aqua"),
            (c"hardware", c"paint-plum"),
        ]),
        "CC-Window Materials" => split("", "{}").paint(&[
            (c"leaf", c"paint-teal"),
            (c"frame", c"paint-teal"),
            (c"casing", c"paint-butter"),
            (c"glass", c"paint-powder-blue"),
        ]),
        "Double Door" => split(r#"{"style":"door-double"}"#, ""),
        "Open Pocket Door to 96" => split(
            r#"{"style":"door-pocket","height":96}"#,
            "",
        )
        .step(Open {
            plan: true,
            open: true,
        }),
        "Rabs Doorway Quick Tool" => split(r#"{"style":"cased-opening"}"#, ""),
        "Rabs Hinged Door Quick Tool" => {
            split(r#"{"style":"hinged","doorPanels":"single"}"#, "")
        }
        "Rabs Mirror Door Quick Tool" => split(r#"{"style":"door-bypass"}"#, "")
            .paint(&[(c"leaf", c"mirror")]),
        "Rabs Slider Door Quick Tool" => split(r#"{"style":"door-sliding-2"}"#, ""),
        "Exterior Door With Door Closer" => split(
            r#"{"style":"door-entry","location":"exterior","hardware":"stainless"}"#,
            "",
        ),
        "Lucinda Window" => split(
            "",
            r#"{"style":"window-casement-double","lites":"prairie","muntinWidth":0.625,"sillTrim":"stool-apron","casing":{"style":"craftsman","width":4.5,"interior":true}}"#,
        )
        .paint(&[(c"frame", c"window-frame-black"), (c"leaf", c"window-frame-black")]),
        "028-Single Hung Painter" => style("", r#"{"style":"window-single-hung"}"#),
        "029-Double Casement - Double Door Painter" => style(
            r#"{"style":"door-double"}"#,
            r#"{"style":"window-casement-double"}"#,
        ),
        "030-Triple Casement Painter" => style("", r#"{"style":"window-casement-triple"}"#),
        "031-Fixed Glass Window and Door Painter" => style(
            r#"{"style":"door-fixed","lites":"none"}"#,
            r#"{"style":"window-fixed"}"#,
        ),
        "032-Single Awning Painter" => style("", r#"{"style":"window-awning"}"#),
        "033-Left Sliding Window and Door Painter" => style(
            r#"{"style":"door-sliding-2","hingeAtB":false}"#,
            r#"{"style":"window-sliding-2","hingeAtB":false}"#,
        ),
        "040-Right Sliding Window and Door Painter" => style(
            r#"{"style":"door-sliding-2","hingeAtB":true}"#,
            r#"{"style":"window-sliding-2","hingeAtB":true}"#,
        ),
        "034-Single Casement - Single Door Painter" => style(
            r#"{"style":"door-full-lite","doorPanels":"single"}"#,
            r#"{"style":"window-casement"}"#,
        ),
        "035-Panel Creator From Window" => {
            style("", r#"{"style":"window-fixed","lites":"none","sillTrim":"none"}"#)
                .paint(&[(c"glass", c"trim-white"), (c"leaf", c"trim-white")])
        }
        "041-3-Panel Exterior Nana Bi-Fold" => style(
            r#"{"style":"door-bifold-4","location":"exterior","doorPanels":"double"}"#,
            "",
        )
        .paint(&[(c"leaf", c"window-frame-black"), (c"frame", c"window-frame-black")]),
        "042-Double Hung Painter" => style("", r#"{"style":"double-hung"}"#),
        "Add Pulled Blinds" => {
            split("", r#"{"treatments":{"blinds":"mini-blinds","lowered":50}}"#)
        }
        // Imported openings go back to the defaults of this plan.
        "260909-Pro Plan Transfer Tool" => both(
            r#"{"frameWidth":null,"sashWidth":null,"sillTrim":null,"casing":null,"lintel":null,"hardware":null,"labelText":null}"#,
        ),
        "Delete Exterior Casing" => both(r#"{"casing":{"exterior":false}}"#),
        "Delete Interior Casing" => both(r#"{"casing":{"interior":false}}"#),
        "Delete Exterior Sill" => split("", "{}").step(Sill { interior: false }),
        "Delete Interior Sill" => split("", "{}").step(Sill { interior: true }),
        "Remove Sill" => split("", r#"{"sillTrim":"none"}"#),
        "Pass-Through Jambless Window Style Pallet" => split(
            "",
            r#"{"style":"opening-pass-through","frameWidth":0.5,"sillTrim":"none","casing":{"style":"none","interior":false,"exterior":false}}"#,
        ),
        "Sash and Panel Color Change Tool (Style Palette)" => {
            both("{}").paint(&[(c"leaf", c"window-frame-black")])
        }
        _ => return None,
    })
}

/// Color coding changes the type, the name and the fill in the plan. The
/// finishes only change by the usual rules for a new room type.
fn coded_room(name: &str) -> Option<RoomWork> {
    let (kind, patch) = match name {
        "CC-Bathroom Room" => (c"bath", r##"{"name":"Bathroom","fill":"#A7D8E8"}"##),
        "CC-Bed 2 Room" => (c"bedroom", r##"{"name":"Bedroom 2","fill":"#C9B6E4"}"##),
        "CC-Bed 3 Room" => (c"bedroom", r##"{"name":"Bedroom 3","fill":"#B7C4EC"}"##),
        "CC-Closet Room" => (c"closet", r##"{"name":"Closet","fill":"#D8CBB8"}"##),
        "CC-Craft Room" => (c"bonus", r##"{"name":"Craft Room","fill":"#F4B8C8"}"##),
        "CC-Dining Room" => (c"dining", r##"{"name":"Dining Room","fill":"#F2C38B"}"##),
        "CC-Entry Room" => (c"entry", r##"{"name":"Entry","fill":"#E6D690"}"##),
        "CC-Fireplace Chute" => (
            c"mechanical",
            r##"{"name":"Fireplace Chute","fill":"#D98C73","livingArea":false}"##,
        ),
        "CC-Garage Room" => (c"garage", r##"{"name":"Garage","fill":"#BFC3C7"}"##),
        "CC-Hall Room" => (c"hall", r##"{"name":"Hall","fill":"#EFE7C8"}"##),
        "CC-Kitchen Room" => (c"kitchen", r##"{"name":"Kitchen","fill":"#F6E27A"}"##),
        "CC-Laundry Room" => (c"laundry", r##"{"name":"Laundry","fill":"#9FD5C4"}"##),
        "CC-Liv. Rm Room" => (c"living", r##"{"name":"Living Room","fill":"#B9DDA0"}"##),
        "CC-Office" => (c"office", r##"{"name":"Office","fill":"#8FB7D9"}"##),
        "CC-Pantry Room" => (c"pantry", r##"{"name":"Pantry","fill":"#E3C9A0"}"##),
        "CC-Primary Bathroom" => (
            c"primary-bath",
            r##"{"name":"Primary Bathroom","fill":"#7FC4DB"}"##,
        ),
        "CC-Primary Bedroom" => (
            c"primary-bedroom",
            r##"{"name":"Primary Bedroom","fill":"#AE97D6"}"##,
        ),
        "CC-Shower Room" => (c"bath", r##"{"name":"Shower","fill":"#6FB2CE"}"##),
        "CC-Storage" => (c"storage", r##"{"name":"Storage","fill":"#CFCABF"}"##),
        "CC-Workshop" => (c"unfinished", r##"{"name":"Workshop","fill":"#C98F5E"}"##),
        _ => return None,
    };
    Some(room(kind, patch))
}

fn overview_room(name: &str, folder: &str) -> Option<RoomWork> {
    const BASE: Finish = (c"base", c"base-colonial");
    const TILE: Finish = (c"base", c"base-square");
    const CROWN: Finish = (c"crown", c"crown-classic");
    if !folder.starts_with("Models/Overview Tools/") {
        return None;
    }
    Some(match name {
        "Overview-Bathroom" => finished(c"bath", c"tile-hex-white", c"paint-aqua", &[TILE]),
        "Overview-Bedroom 2" => RoomWork {
            patch: r#"{"name":"Bedroom 2"}"#,
            ..finished(c"bedroom", c"carpet-beige", c"paint-powder-blue", &[BASE])
        },
        "Overview-Closet" => finished(c"closet", c"carpet-beige", c"paint-white", &[TILE]),
        "Overview-Din Rm" => finished(
            c"dining",
            c"floor-herringbone",
            c"paint-sage",
            &[BASE, (c"chair", c"chair-rail"), CROWN],
        ),
        "Entry" => finished(c"entry", c"tile-slate", c"paint-greige", &[BASE]),
        "Overview-Entry" => finished(
            c"foyer",
            c"tile-checker",
            c"paint-alabaster",
            &[BASE, CROWN],
        ),
        "Overview-Garage" => finished(c"garage", c"concrete", c"paint-white", &[]),
        "Overview-Hall" => finished(c"hall", c"floor-white-oak", c"paint-linen", &[BASE]),
        "Overview-Kitchen" => finished(
            c"kitchen",
            c"floor-white-oak",
            c"paint-alabaster",
            &[TILE, CROWN],
        ),
        "Overview-Laundry" => finished(c"laundry", c"tile-gray-24", c"paint-light-gray", &[TILE]),
        "Living Room-Overview" => {
            finished(c"living", c"floor-oak", c"paint-greige", &[BASE, CROWN])
        }
        "Overview-Master Bedroom" => finished(
            c"primary-bedroom",
            c"carpet-berber",
            c"paint-blue-gray",
            &[BASE, CROWN],
        ),
        "Overview-Patio" => RoomWork {
            no_trim: true,
            ceiling: c"",
            ..finished(c"patio", c"pavers-tan", c"", &[])
        },
        "Overview-Study" => finished(
            c"study",
            c"floor-walnut",
            c"paint-forest",
            &[(c"base", c"base-craftsman"), (c"crown", c"bed-mold")],
        ),
        _ => return None,
    })
}

fn room_tool(name: &str) -> Option<RoomWork> {
    let trims = |list: &[Trim]| RoomWork {
        trims: list.to_vec(),
        ..room(c"", "{}")
    };
    Some(match name {
        "Rabs Wainscot Room Style Pallet" => RoomWork {
            patch: r#"{"wallCoverings":[{"name":"Wainscot","material":"trim-white","bottom":0,"height":36,"thickness":0.5}]}"#,
            ..trims(&[
                trim(c"base", c"base-square"),
                trim(c"chair", c"wainscot-cap"),
            ])
        },
        // No height means up to the ceiling.
        "Wall Covering" => room(
            c"",
            r#"{"wallCoverings":[{"name":"Wall Covering","material":"wood-white-oak","bottom":0,"thickness":0.375}]}"#,
        ),
        "Add Crown" => trims(&[trim(c"crown", c"crown-classic")]),
        "Rabs Add Molding" => trims(&[
            trim(c"base", c"base-craftsman"),
            trim(c"crown", c"crown-small"),
        ]),
        "Rabs Molding Delete" => RoomWork {
            no_trim: true,
            ..room(c"", "{}")
        },
        "Rabs Low Ceiling Crown" => trims(&[Trim {
            height: 1.75,
            ..trim(c"crown", c"bed-mold")
        }]),
        "No Work-Room Style Pallet" => room(
            c"",
            r##"{"fill":"#D0D0D0","labelSpec":{"text":"NO WORK"}}"##,
        ),
        "Conditioned Painter" => room(c"", r#"{"conditioned":true}"#),
        "Unconditioned Painter" => room(c"", r#"{"conditioned":false,"livingArea":false}"#),
        "Is Coverage Painter" => room(c"", r#"{"livingArea":true}"#),
        "Remove Coverage Painter" => room(c"", r#"{"livingArea":false}"#),
        "Package Initializer Painter" => room(c"", r#"{"conditioned":null,"livingArea":null}"#),
        "004-Rabs Shower Room" => RoomWork {
            floor: c"tile-penny-white",
            no_trim: true,
            ..room(
                c"bath",
                r#"{"name":"Shower","structure":{"floorOffset":-1.5},"wallCoverings":[{"name":"Shower Tile","material":"tile-subway-white","bottom":0,"height":84,"thickness":0.5}]}"#,
            )
        },
        "Rabs Pool Builder" => RoomWork {
            floor: c"water",
            no_trim: true,
            ..room(
                c"court",
                r##"{"name":"Pool","fill":"#BFE6F2","conditioned":false,"livingArea":false,"structure":{"floorOffset":-48},"ceiling":{"type":"none"}}"##,
            )
        },
        _ => return None,
    })
}

fn other_work(name: &str) -> Option<Work> {
    use Work::*;
    Some(match name {
        "Parapet 1 Counterflashed and Deck Integrated Painter" => Parapet {
            rise: 42.,
            cap: true,
        },
        "Parapet Painter" => Parapet {
            rise: 36.,
            cap: false,
        },
        "Parapet Roof" => Parapet {
            rise: 24.,
            cap: true,
        },
        "Rabs Schedule Blocker" => BlockSchedules,
        "Column Base" => ColumnBase,
        "Hot Tub Painter(See Notes)" => Swap(c"furn-hot-tub", r#"{"props":{"cover":false}}"#),
        "Rabs Floor Truss Painter" => {
            Framing(r#"{"floorSize":"I-16","floorSpacing":24,"floorBear":"butt"}"#)
        }
        "Steel I Floor Framing" => {
            Framing(r#"{"floorSize":"I-11.875","floorSpacing":16,"floorBear":"butt"}"#)
        }
        "Rabs Stair Tread Tool" => Stair(
            r#"{"treadThickness":1.5,"nosing":1.25,"openRisers":false}"#,
            &[(c"tread", c"wood-white-oak"), (c"riser", c"trim-white")],
        ),
        "Show Plate Height" => PlateHeight,
        "Clear Scoping Tool" => Labels(Label::ClearScope),
        "Rabs Hide Label" => Labels(Label::Hide),
        "181-Rabs Supress Label" => Labels(Label::HideObject),
        "Truncate Label" => Labels(Label::Truncate),
        "Clear All Macros" => Labels(Label::ClearText),
        "Painter-Closet Rod With Hanging Clothes(Wall)" => Swap(
            c"furn-closet-shelf-rod",
            r#"{"width":48,"depth":14,"elevation":66}"#,
        ),
        r#"24" Narrow Fridge (Style Palette)"# => Swap(
            c"fx-fridge-top-30",
            r#"{"width":24,"depth":27,"height":66}"#,
        ),
        "171-Fridge Painter" => Swap(
            c"fx-fridge-french-36",
            r#"{"width":36,"depth":33,"height":70}"#,
        ),
        "Rabs Wine Fridge With Overhead Venting(Style Palette)" => Group(vec![
            member(c"fx-wine-cooler-24", 0., 0., "{}"),
            member(
                c"cab-wall",
                0.,
                0.,
                r#"{"width":24,"depth":24,"height":12,"elevation":34.5,"label":"VENT","props":{"hardware":"none","face":[{"type":"blank"},{"type":"blank"},{"type":"blank"},{"type":"blank"}]}}"#,
            ),
        ]),
        "178-Rabs Wine Fridge Quick Tool" => Swap(
            c"fx-wine-cooler-24",
            r#"{"width":24,"depth":24,"height":34.5}"#,
        ),
        "Chelton Dresser" => Swap(c"furn-dresser", r#"{"width":66,"depth":20,"height":36}"#),
        "170-Rabs Oven with Hood Painter" => Group(vec![
            member(c"fx-range-gas-36", 0., 0., "{}"),
            member(c"fx-hood-wall-36", 0., 0., "{}"),
        ]),
        "Commercial Bathroom Stall" => Group(vec![
            member(c"fx-toilet-elongated", 0., 0., "{}"),
            member(c"cab-partition", -18.5, 0., STALL_SIDE),
            member(c"cab-partition", 18.5, 0., STALL_SIDE),
            member(
                c"cab-partition",
                -12.,
                58.,
                r#"{"width":12,"depth":1,"height":58,"elevation":12,"props":{"toeKick":false,"mat":{"box":"cabinet-gray"}}}"#,
            ),
            member(
                c"cab-partition",
                6.5,
                58.,
                r#"{"width":23,"depth":1,"height":58,"elevation":12,"props":{"toeKick":false,"mat":{"box":"cabinet-gray"}}}"#,
            ),
        ]),
        "Z-Z-Z-Rabs TV Hutch 1" => Group(vec![
            member(
                c"cab-base",
                0.,
                0.,
                r#"{"width":72,"depth":18,"height":24,"props":{"backsplash":"none","face":[{"type":"drawer","n":3}]}}"#,
            ),
            member(c"cab-pantry", -48., 0., HUTCH_SIDE),
            member(c"cab-pantry", 48., 0., HUTCH_SIDE),
            member(
                c"cab-wall",
                0.,
                0.,
                r#"{"width":72,"depth":18,"height":14,"elevation":70,"props":{"crown":true}}"#,
            ),
            member(c"furn-tv-65", 0., 0., r#"{"elevation":31}"#),
        ]),
        "Rabs Laundry Shelves" => Group(vec![
            member(
                c"cab-shelf",
                0.,
                0.,
                r#"{"width":60,"depth":14,"height":1.5,"elevation":54}"#,
            ),
            member(
                c"cab-shelf",
                0.,
                0.,
                r#"{"width":60,"depth":14,"height":1.5,"elevation":68}"#,
            ),
            member(
                c"cab-shelf",
                0.,
                0.,
                r#"{"width":60,"depth":14,"height":1.5,"elevation":82}"#,
            ),
        ]),
        "Living Area Totals" => AreaTotals,
        "Footing Volume" => FootingVolume,
        "Electrical Panel" => Schedule(
            c"electrical-schedule",
            r#"{"title":"Electrical Panel","columns":["symbol","description","total"],"minRows":20}"#,
        ),
        "Wall Schedule To Edit Walls" => Schedule(
            c"wall-schedule",
            r#"{"title":"Wall Schedule To Edit Walls","columns":["no","type","kind","thickness","height","length","location","floor"],"totals":["length"],"sortBy":"type"}"#,
        ),
        _ => return None,
    })
}

const STALL_SIDE: &str = r#"{"width":1,"depth":58,"height":58,"elevation":12,"props":{"toeKick":false,"mat":{"box":"cabinet-gray"}}}"#;
const HUTCH_SIDE: &str = r#"{"width":24,"depth":18,"height":84,"props":{"crown":true,"doorStyle":"shaker","face":[{"type":"opening","h":50},{"type":"door"}]}}"#;

/// The fixed recipe of one inventory row.
fn work(row: Row) -> Option<Work> {
    let (name, folder) = (row.name.trim(), row.folder.trim());
    if !matches!(row.kind, "Style Palette / Tool" | "Schedule") {
        return None;
    }
    if name == "Twinmotion Color Coding 1" {
        // The second color set is for casework.
        return Some(Work::Cabinet(cab(
            r#"{"props":{"mat":{"box":"paint-coral","door":"paint-blue","countertop":"paint-yellow","backsplash":"paint-mint","hardware":"paint-plum"}}}"#,
        )));
    }
    other_work(name)
        .or_else(|| closet(name).map(Work::Cabinet))
        .or_else(|| kitchen(name).map(Work::Cabinet))
        .or_else(|| vanity(name).map(Work::Cabinet))
        .or_else(|| kitchen_look(name).map(Work::Look))
        .or_else(|| opening(name, folder).map(Work::Opening))
        .or_else(|| coded_room(name).map(Work::Room))
        .or_else(|| overview_room(name, folder).map(Work::Room))
        .or_else(|| room_tool(name).map(Work::Room))
}

/* Edits */

/// Only for the fixed texts above, which the tests parse.
fn parsed(text: &str) -> json::Owned {
    json::Owned::from_bytes(text.as_bytes()).unwrap_or_else(json::Owned::empty_object)
}

/// Copy a patch into a row. A null removes the field, and lists are replaced.
fn merge(mut target: PlanEdit<'_>, patch: PlanRef<'_>) {
    for value in patch.children() {
        let Some(key) = value.key() else {
            continue;
        };
        match value.kind() {
            NIL => target.unset(key),
            OBJECT => merge(target.ensure_object(key), value),
            _ => target.copy_value(key, value),
        }
    }
}

fn paint(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    owner: &CStr,
    slot: &CStr,
    material: &CStr,
) {
    if !owner.is_empty() && !material.is_empty() {
        apply_surface_choice(drawing.reborrow(), library, catalog, owner, slot, material);
    }
}

fn unpaint(mut drawing: PlanEdit<'_>, owner: &CStr, slot: &CStr) {
    if let Some(key) = paint_key(owner, slot) {
        drawing.field(c"materials").unset(&key);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Done,
    /// The tool is for another kind of item.
    Other,
    /// The wall has no room for the new size.
    NoRoom,
}

fn listed(list: &str, name: &CStr) -> bool {
    list.split(' ')
        .any(|word| word.as_bytes() == name.to_bytes())
}

fn custom_front(kind: &CStr) -> bool {
    listed(
        "base drawer sink wall wall-glass pantry linen vanity vanity-double island oven",
        kind,
    )
}

/// Keep the back of an object in place after a change of its depth.
fn keep_back(row: &mut PlanEdit<'_>, depth: f64) {
    let grown = row.view().num(c"depth") - depth;
    if grown.abs() > 1e-9 {
        let angle = row.view().num(c"rotation");
        let at = row.view().xy();
        row.set_xy(add(at, mul(v(-angle.sin(), angle.cos()), grown * 0.5)));
    }
}

/// Change a cabinet's type like the cabinet dialog does. Its size stays,
/// unless the new type does not come in that width.
fn turn_cabinet(mut row: PlanEdit<'_>, library: PlanRef<'_>, next: PlanRef<'_>) {
    let old = cabinet_spec(library, row.view());
    if old.same_node(next) {
        return;
    }
    let mut props = row.ensure_object(c"props");
    for d in old.field(c"defaultProps").children() {
        let Some(key) = d.key() else { continue };
        if props.view().field(key).stamp(0) == d.stamp(0) {
            props.unset(key);
        }
    }
    if !next.is(c"type", old.text(c"type")) {
        props.unset(c"face");
    }
    for d in next.field(c"defaultProps").children() {
        let Some(key) = d.key() else { continue };
        if !props.view().has(key) {
            props.copy_value(key, d);
        }
    }
    row.set_text(c"catalogId", next.id());
    let widths = next.field(c"widths");
    let width = row.view().num(c"width");
    let corner = [old, next]
        .iter()
        .any(|s| listed("corner wall-corner", s.text(c"type")));
    if corner
        || widths.count() == 0
        || width < widths.at(0).scalar_number()
        || width > widths.at(widths.count() - 1).scalar_number()
    {
        row.set_number(c"width", next.num(c"width"));
    }
    if corner {
        row.set_number(c"depth", next.num(c"depth"));
    }
}

fn apply_cabinet(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    index: i32,
    work: &Cab,
) -> Outcome {
    let patch = parsed(work.patch);
    let types = library.field(c"cabinets").field(c"types");
    let row = drawing.view().field(c"objects").at(index);
    let spec = cabinet_spec(library, row);
    let family = spec.text(c"family");
    let suited = if work.families.is_empty() {
        has_fronts(spec) || work.reset
    } else {
        listed(work.families, family)
    };
    if spec.is_null() || !suited {
        return Outcome::Other;
    }
    if spec.is(c"type", c"filler") && work.turn.is_empty() && !work.reset {
        return Outcome::Other;
    }
    let mut next = spec;
    if !work.turn.is_empty() {
        let found = work
            .turn
            .iter()
            .map(|name| types.field(name))
            .find(|t| t.is(c"family", family));
        let Some(found) = found else {
            return Outcome::Other;
        };
        next = found;
    }
    if patch.view().property(c"props.face").count() != 0 && !custom_front(next.text(c"type")) {
        next = types.field(match family.to_bytes() {
            b"base" => c"cab-base",
            b"wall" => c"cab-wall",
            b"tall" => c"cab-pantry",
            _ => return Outcome::Other,
        });
    }
    if next.is_null() {
        return Outcome::Other;
    }
    let id = row.id().to_owned();
    let depth = row.num(c"depth");
    let old_finishes: Vec<CString> = if work.reset {
        [
            c"box",
            c"door",
            c"hardware",
            c"countertop",
            c"backsplash",
            c"sink",
            c"faucet",
            c"glass",
            c"appliance",
            c"cooktop",
        ]
        .map(CStr::to_owned)
        .to_vec()
    } else {
        patch
            .view()
            .property(c"props.mat")
            .children()
            .filter_map(|m| m.key().map(CStr::to_owned))
            .collect()
    };
    let mut row = drawing.field(c"objects").into_at(index);
    turn_cabinet(row.reborrow(), library, next);
    if work.reset {
        row.unset(c"label");
        row.replace_object(c"props");
        merge(row.ensure_object(c"props"), next.field(c"defaultProps"));
    }
    merge(row.reborrow(), patch.view());
    keep_back(&mut row, depth);
    // Paint on a part would hide the new finish of that part.
    for slot in old_finishes {
        unpaint(drawing.reborrow(), &id, &slot);
    }
    Outcome::Done
}

fn apply_look(mut drawing: PlanEdit<'_>, library: PlanRef<'_>, index: i32, look: &Look) -> Outcome {
    let row = drawing.view().field(c"objects").at(index);
    let spec = cabinet_spec(library, row);
    if spec.is_null() {
        return Outcome::Other;
    }
    let id = row.id().to_owned();
    let family = spec.text(c"family");
    let kind = spec.text(c"type");
    let counter = listed("base vanity island", family);
    let fronts = has_fronts(spec);
    let mut row = drawing.field(c"objects").into_at(index);
    let mut props = row.ensure_object(c"props");
    if fronts {
        // Open and glass units stay what they are.
        if !listed("wall-open shelf-end wall-glass", kind) {
            props.set_text(c"doorStyle", look.door);
            props.set_text(c"drawerStyle", look.drawer);
        }
        props.set_text(c"hardware", look.hardware);
        props.set_text(c"construction", look.construction);
        props.set_text(c"overlay", look.overlay);
        if counter {
            props.set_text(c"counterEdge", look.edge);
            props.set_text(c"backsplash", look.backsplash);
        } else {
            props.set_flag(c"crown", look.crown);
        }
        if family == c"wall" {
            props.set_flag(c"lightRail", look.light_rail);
        } else {
            props.set_flag(c"baseMolding", look.base);
        }
    }
    let used = if !fronts {
        1
    } else if counter {
        5
    } else {
        3
    };
    let slots = [c"box", c"door", c"hardware", c"countertop", c"backsplash"];
    let mut finishes = props.ensure_object(c"mat");
    for (slot, finish) in slots.iter().zip(look.finish).take(used) {
        finishes.set_text(slot, finish);
    }
    for slot in &slots[..used] {
        unpaint(drawing.reborrow(), &id, slot);
    }
    Outcome::Done
}

fn apply_swap(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    index: i32,
    item: &CStr,
    patch: &str,
) -> Outcome {
    let next = library.field(c"items").field(item);
    let row = drawing.view().field(c"objects").at(index);
    let old = library.field(c"items").field(row.text(c"catalogId"));
    if next.is_null() || row.is_null() || old.has(c"electrical") || old.has(c"plant") {
        return Outcome::Other;
    }
    let depth = row.num(c"depth");
    let mut row = drawing.field(c"objects").into_at(index);
    if !row.view().is(c"catalogId", item) {
        row.set_text(c"catalogId", item);
        for key in [c"width", c"depth", c"height", c"elevation"] {
            row.set_number(key, next.num(key));
        }
        row.unset(c"props");
        row.unset(c"label");
        row.unset(c"host");
        row.copy_value(c"props", next.field(c"defaultProps"));
    }
    merge(row.reborrow(), parsed(patch).view());
    keep_back(&mut row, depth);
    Outcome::Done
}

/// Fit a changed opening in its wall without making it smaller.
fn refit(drawing: PlanRef<'_>, draft: &mut json::Owned) -> bool {
    let wall = drawing
        .field(c"walls")
        .find_id(draft.view().text(c"wallId"));
    if wall.is_null() {
        return false;
    }
    let sizes = [c"width", c"height", c"sill"];
    let want = sizes.map(|key| draft.view().num(key));
    let center = draft.view().num(c"offset");
    let (lo, hi) = wall_stretch_at(drawing, wall, center);
    if !fit_wall_opening(wall, draft.edit(), lo, hi) {
        return false;
    }
    let kept = sizes
        .iter()
        .zip(want)
        .all(|(key, value)| (draft.view().num(key) - value).abs() < 0.001);
    let center = draft.view().num(c"offset");
    kept && position_opening_draft(drawing, wall, draft.edit(), center)
}

/// Set both side units of a joined window. A wide single window becomes
/// a joined window with two side units.
fn set_sides(draft: &mut json::Owned, side: f64) -> Outcome {
    let total = draft.view().num(c"width");
    if !draft.view().has(c"mulled") {
        // The gaps between units are two inches each.
        let middle = total - 2. * side - 4.;
        if middle < 6. {
            return Outcome::NoRoom;
        }
        let mut parts = json::Owned::empty_array();
        for (x, width) in [(0., side), (side + 2., middle), (side + middle + 4., side)] {
            let Some(mut copy) = draft.view().duplicate() else {
                return Outcome::Other;
            };
            let mut part = copy.edit();
            for key in [c"id", c"wallId", c"offset", c"levelId"] {
                part.unset(key);
            }
            part.set_number(c"width", width);
            part.set_number(c"x", x);
            parts.edit().append_owned(copy);
        }
        let mut unit = draft.edit();
        unit.replace_object(c"mulled");
        unit.field(c"mulled").replace(c"components", parts);
        return Outcome::Done;
    }
    let mut unit = draft.edit().into_field(c"mulled");
    let mut parts = unit.field(c"components");
    let n = parts.view().count();
    let gaps = 2. * f64::from(n - 1);
    let inner: f64 = (1..n - 1).map(|i| parts.view().at(i).num(c"width")).sum();
    let room = total - 2. * side - gaps;
    if n < 3 || inner <= 0. || room < 6. * f64::from(n - 2) {
        return Outcome::NoRoom;
    }
    let mut x = 0.;
    for i in 0..n {
        let mut part = parts.at(i);
        let width = if i == 0 || i == n - 1 {
            side
        } else {
            part.view().num(c"width") * room / inner
        };
        part.set_number(c"width", width);
        part.set_number(c"x", x);
        x += width + 2.;
    }
    Outcome::Done
}

/// Remove one side of the sill trim and keep the other.
fn remove_sill(mut row: PlanEdit<'_>, trim: &CStr, interior: bool) {
    let keep = if interior {
        c"exterior"
    } else {
        c"stool-apron"
    };
    let next = if trim == c"both" || trim == c"auto" || trim.is_empty() || trim == keep {
        keep
    } else {
        c"none"
    };
    row.set_text(c"sillTrim", next);
}

fn apply_opening(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    work: &Opening,
) -> Outcome {
    let view = drawing.view();
    let row = view.field(c"openings").at(index);
    let was_window = row.is(c"kind", c"window");
    let text = if was_window { work.window } else { work.door };
    let Some(mut draft) = row.duplicate().filter(|_| !text.is_empty()) else {
        return Outcome::Other;
    };
    let patch = parsed(text);
    let p = patch.view();
    let id = row.id().to_owned();
    let parts = row.property(c"mulled.components").count();
    let sized = |p: PlanRef<'_>| {
        [c"style", c"width", c"height", c"sill"]
            .iter()
            .any(|k| p.has(k))
    };
    let mut moved = sized(p);
    if parts != 0 && moved {
        return Outcome::Other;
    }
    if parts == 0 {
        merge(draft.edit(), p);
        if p.has(c"style") {
            let kind = library
                .field(c"styles")
                .find_id(p.text(c"style"))
                .text(c"kind");
            if kind.is_empty() {
                return Outcome::Other;
            }
            let mut edit = draft.edit();
            edit.set_text(c"kind", kind);
            // A window that becomes a door reaches the floor and keeps its top.
            if was_window && kind != c"window" {
                let top = edit.view().num(c"sill") + edit.view().num(c"height");
                edit.set_number(c"height", top);
                edit.set_number(c"sill", 0.);
            }
        }
    } else {
        for i in 0..parts {
            merge(
                draft
                    .edit()
                    .into_field(c"mulled")
                    .into_field(c"components")
                    .into_at(i),
                p,
            );
        }
    }
    match work.step {
        OpeningStep::Keep => {}
        OpeningStep::Head(rise) => {
            if parts != 0 {
                return Outcome::Other;
            }
            let height = draft.view().num(c"height") + rise;
            draft.edit().set_number(c"height", height);
            moved = true;
        }
        OpeningStep::Sides(side) => {
            let result = set_sides(&mut draft, side);
            if result != Outcome::Done {
                return result;
            }
        }
        OpeningStep::Sill { interior } => {
            let rules = OpeningRules::new(library, view);
            if parts == 0 {
                let trim = rules
                    .details(draft.view())
                    .view()
                    .text(c"sillTrim")
                    .to_owned();
                remove_sill(draft.edit(), &trim, interior);
            } else {
                for i in 0..parts {
                    let list = draft.view().property(c"mulled.components");
                    let trim = rules
                        .details(list.at(i))
                        .view()
                        .text(c"sillTrim")
                        .to_owned();
                    let part = draft
                        .edit()
                        .into_field(c"mulled")
                        .into_field(c"components")
                        .into_at(i);
                    remove_sill(part, &trim, interior);
                }
            }
        }
        OpeningStep::Open { plan, open } => {
            let rules = OpeningRules::new(library, view);
            if !rules.operable(draft.view(), true) {
                return Outcome::Other;
            }
            let mut edit = draft.edit();
            edit.set_flag(c"showOpen3d", open);
            if plan {
                edit.set_flag(c"showOpen2d", open);
            }
            for i in 0..parts.max(1) {
                if !open {
                    break;
                }
                let part = if parts == 0 {
                    draft.view()
                } else {
                    draft.view().property(c"mulled.components").at(i)
                };
                let details = rules.details(part);
                let d = details.view();
                if d.num(c"openAngle") != 0. || d.num(c"openPct") != 0. {
                    continue;
                }
                let small = listed("bifold awning hopper bay box bow", d.text(c"family"));
                let mut part = if parts == 0 {
                    draft.edit()
                } else {
                    draft
                        .edit()
                        .into_field(c"mulled")
                        .into_field(c"components")
                        .into_at(i)
                };
                // Swinging leaves use the angle, and sliding leaves the part.
                part.set_number(c"openAngle", if small { 30. } else { 90. });
                part.set_number(c"openPct", 50.);
            }
        }
    }
    if moved && !refit(view, &mut draft) {
        return Outcome::NoRoom;
    }
    drawing.field(c"openings").at(index).replace_contents(draft);
    for &(slot, material) in work.paint {
        if parts == 0 {
            paint(drawing.reborrow(), library, catalog, &id, slot, material);
        } else {
            for i in 0..parts {
                let slot = c_text(&format!("c{i}:{}", slot.to_string_lossy()));
                paint(drawing.reborrow(), library, catalog, &id, &slot, material);
            }
        }
    }
    Outcome::Done
}

fn c_text(text: &str) -> CString {
    CString::new(text).unwrap_or_default()
}

/// One painted wall face that belongs to a room.
type WallSide = (CString, CString);

fn apply_room(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    sides: &[WallSide],
    work: &RoomWork,
) -> Outcome {
    let tag = drawing.view().field(c"roomTags").at(index);
    if tag.is_null() {
        return Outcome::Other;
    }
    let id = tag.id().to_owned();
    if !work.trims.is_empty() || work.no_trim {
        let mut list = json::Owned::empty_array();
        if !work.no_trim {
            let old = room_trim(library, drawing.view(), tag);
            for item in old.view().children() {
                let replaced = work.trims.iter().any(|t| item.is(c"type", t.kind));
                if let Some(copy) = item.duplicate().filter(|_| !replaced) {
                    list.edit().append_owned(copy);
                }
            }
        }
        let profiles = library.field(c"trim").field(c"profiles");
        for t in &work.trims {
            let profile = profiles.find_id(t.profile);
            if profile.is_null() {
                continue;
            }
            let mut item = json::Owned::empty_object();
            let mut edit = item.edit();
            edit.set_text(c"profile", t.profile);
            edit.set_text(c"type", t.kind);
            let height = if t.height > 0. {
                t.height
            } else {
                profile.num(c"size")
            };
            edit.set_number(c"height", height);
            edit.set_number(c"vOffset", t.offset);
            list.edit().append_owned(item);
        }
        let mut row = drawing.field(c"roomTags").into_at(index);
        row.replace(c"moldingList", list);
        row.unset(c"moldings");
    }
    merge(
        drawing.field(c"roomTags").into_at(index),
        parsed(work.patch).view(),
    );
    for (slot, material) in [(c"floor", work.floor), (c"ceiling", work.ceiling)] {
        paint(drawing.reborrow(), library, catalog, &id, slot, material);
    }
    for (wall, slot) in sides {
        paint(drawing.reborrow(), library, catalog, wall, slot, work.walls);
    }
    Outcome::Done
}

/// Raise a wall past the wall plate of its floor. A roof no longer trims it.
/// The cap divides the wall at the plate, like flashing over a flat roof.
fn apply_parapet(mut drawing: PlanEdit<'_>, index: i32, rise: f64, cap: bool) -> Outcome {
    let wall = drawing.view().field(c"walls").at(index);
    if wall.is_null()
        || listed(
            "railing deck-railing divider foundation",
            wall.text(c"kind"),
        )
    {
        return Outcome::Other;
    }
    let level = drawing
        .view()
        .field(c"levels")
        .find_id(wall.text(c"levelId"));
    let plate = level.num(c"height");
    if plate <= 0. {
        return Outcome::Other;
    }
    let kind = wall.text(c"typeId").to_owned();
    let id = wall.id().to_owned();
    let mut row = drawing.field(c"walls").into_at(index);
    row.set_number(c"height", plate + rise);
    row.set_number(c"heightB", plate + rise);
    if cap {
        let mut pony = row.ensure_object(c"pony");
        pony.set_number(c"height", plate);
        pony.set_text(c"lowerTypeId", &kind);
        pony.set_flag(c"cap", true);
        if let Some(key) = paint_key(&id, c"cap") {
            set_surface(drawing.reborrow(), &key, Some(c"metal-galvanized"));
        }
    }
    Outcome::Done
}

fn apply_stair(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    index: i32,
    patch: &str,
    finishes: &[Finish],
) -> Outcome {
    let row = drawing.view().field(c"stairs").at(index);
    if row.is_null() || listed("ramp landing", row.text(c"type")) {
        return Outcome::Other;
    }
    let id = row.id().to_owned();
    merge(
        drawing.field(c"stairs").into_at(index),
        parsed(patch).view(),
    );
    for &(slot, material) in finishes {
        paint(drawing.reborrow(), library, catalog, &id, slot, material);
    }
    Outcome::Done
}

const NO_WORK: &CStr = c"NO WORK";
const NO_WORK_FILL: &CStr = c"#D0D0D0";
const LABEL_LIMIT: usize = 12;

/// Up to the limit in characters, without a space at the end.
fn shortened(text: &CStr) -> Option<CString> {
    let text = text.to_string_lossy();
    if text.chars().count() <= LABEL_LIMIT {
        return None;
    }
    let short: String = text.chars().take(LABEL_LIMIT).collect();
    Some(c_text(short.trim_end()))
}

fn apply_label(mut drawing: PlanEdit<'_>, group: &CStr, index: i32, label: Label) -> Outcome {
    let field = match group.to_bytes() {
        b"objects" => c"label",
        b"openings" => c"labelText",
        b"roomTags" => c"",
        _ => return Outcome::Other,
    };
    let is_room = field.is_empty();
    if group != c"objects" && matches!(label, Label::HideObject)
        || !is_room && matches!(label, Label::ClearScope)
    {
        return Outcome::Other;
    }
    let mut row = drawing.field(group).into_at(index);
    match label {
        Label::Hide | Label::HideObject => {
            if is_room {
                row.ensure_object(c"labelOptions").set_flag(c"show", false);
            } else {
                // A blank label replaces the automatic one.
                row.set_text(field, c" ");
            }
        }
        Label::Truncate => {
            if is_room {
                let mut options = row.ensure_object(c"labelOptions");
                options.set_flag(c"dims", false);
                options.set_flag(c"area", false);
            } else if let Some(short) = shortened(row.view().text(field)) {
                row.set_text(field, &short);
            }
        }
        Label::ClearText => {
            if is_room {
                row.field(c"labelSpec").unset(c"text");
            } else {
                row.unset(field);
            }
        }
        Label::ClearScope => {
            if row.view().is(c"fill", NO_WORK_FILL) {
                row.unset(c"fill");
            }
            let mut spec = row.field(c"labelSpec");
            if spec.view().is(c"text", NO_WORK) {
                spec.unset(c"text");
            }
        }
    }
    Outcome::Done
}

/// The name shown for a room, as used by the schedules.
fn room_name(library: PlanRef<'_>, tag: PlanRef<'_>) -> CString {
    if !tag.text(c"name").is_empty() {
        return tag.text(c"name").to_owned();
    }
    let kind = library.field(c"rooms").find_id(tag.text(c"type"));
    for key in [c"name", c"label"] {
        if !kind.text(key).is_empty() {
            return kind.text(key).to_owned();
        }
    }
    c"Room".to_owned()
}

/// Leave rooms out of the schedules on the plan. The room filter of a
/// schedule lists the rooms to keep. It has no effect on schedules without
/// a room column.
fn block_schedules(mut drawing: PlanEdit<'_>, library: PlanRef<'_>, rooms: &[i32]) -> Outcome {
    let view = drawing.view();
    let name = |tag| room_name(library, tag);
    let tags = view.field(c"roomTags");
    let blocked: Vec<CString> = rooms.iter().map(|&i| name(tags.at(i))).collect();
    let mut all: Vec<CString> = tags.children().map(name).collect();
    all.sort();
    all.dedup();
    let count = view.field(c"planSchedules").count();
    if count == 0 || blocked.is_empty() {
        return Outcome::Other;
    }
    for i in 0..count {
        let mut item = drawing.field(c"planSchedules").into_at(i);
        let mut spec = item.ensure_object(c"spec");
        let old: Vec<CString> = spec
            .view()
            .field(c"rooms")
            .children()
            .map(|r| r.as_text().to_owned())
            .collect();
        let mut keep = if old.is_empty() { all.clone() } else { old };
        keep.retain(|name| !blocked.contains(name));
        if keep.is_empty() {
            // An empty filter would show every room again.
            keep.push(c"(none)".to_owned());
        }
        spec.set_strings(c"rooms", keep.iter().map(CString::as_c_str));
    }
    Outcome::Done
}

/* Contents of cabinets */

struct Part {
    round: bool,
    /// From the middle of the back of the owner, and up from its bottom.
    x: f64,
    y: f64,
    z: f64,
    size: [f64; 3],
    finish: Name,
}

/// The most parts that one cabinet may own.
const PART_LIMIT: usize = 96;

fn parts(fits: &[Fit], w: f64, d: f64, h: f64) -> Vec<Part> {
    const CLOTHES: [Name; 5] = [
        c"fabric-navy",
        c"fabric-white",
        c"fabric-gray",
        c"fabric-beige",
        c"fabric-charcoal",
    ];
    const SHOES: [Name; 3] = [c"leather-brown", c"leather-black", c"leather-tan"];
    let inner = (w - 2.).max(1.);
    let mid = d * 0.5;
    let mut out = Vec::new();
    let mut put = |x, y, z, size, finish| {
        out.push(Part {
            round: false,
            x,
            y,
            z,
            size,
            finish,
        })
    };
    // Equal steps across the inside, by the least width of one step.
    let row = |step: f64, most: i32| {
        let n = ((inner / step).floor() as i32).clamp(1, most);
        let dx = inner / f64::from(n);
        (0..n).map(move |i| (i as usize, (f64::from(i) + 0.5) * dx - inner * 0.5))
    };
    let mut plates = Vec::new();
    for &fit in fits {
        match fit {
            Fit::Rod(z) => put(0., mid, z, [inner, 1.25, 1.25], c"metal-chrome"),
            Fit::Hang(z, drop) => {
                for (i, x) in row(3., 16) {
                    // Every third garment is shorter.
                    let long = if i % 3 == 2 { drop * 0.8 } else { drop };
                    let deep = (d - 3.).clamp(1., 20.);
                    put(x, mid, z - long, [1.5, deep, long], CLOTHES[i % 5]);
                }
            }
            Fit::Shelf(z) => put(
                0.,
                mid,
                z,
                [inner, (d - 1.).max(1.), 0.75],
                c"cabinet-white",
            ),
            Fit::Folded(z) => {
                for (i, x) in row(11., 5) {
                    let deep = (d - 2.).clamp(1., 12.);
                    put(x, mid, z, [9f64.min(inner), deep, 6.], CLOTHES[i % 5]);
                }
            }
            Fit::Shoes(z) => {
                for (i, x) in row(9., 5) {
                    for side in [-2., 2.] {
                        let deep = (d - 2.).clamp(1., 11.);
                        put(x + side, mid, z, [3.5, deep, 4.], SHOES[i % 3]);
                    }
                }
            }
            Fit::Dishes(z) => {
                for (i, x) in row(10., 4) {
                    let wide = (d - 3.).min(inner).clamp(1., 9.);
                    let high = if i % 2 == 0 { 3. } else { 5. };
                    plates.push((x, z, wide, high));
                }
            }
            Fit::Trays(n) => {
                let dx = inner / f64::from(n + 1);
                for i in 1..=n {
                    let x = f64::from(i) * dx - inner * 0.5;
                    let size = [0.5, (d - 2.).max(1.), (h - 7.).max(1.)];
                    put(x, mid, 5., size, c"plywood");
                }
            }
            Fit::Feet => {
                for x in [-w * 0.5 + 1.5, w * 0.5 - 1.5] {
                    put(x, d - 1.5, 0., [2.5, 2.5, 4.], c"wood-oak");
                }
            }
            Fit::Arch => {
                // The opening is a half ellipse under the top of the face.
                let rise = (w * 0.3).min(h * 0.4);
                for i in 0..8 {
                    let a = f64::from(i) / 8.;
                    let edge = 1. - (a + 1. / 16.);
                    let drop = rise * (1. - (1. - edge * edge).max(0.).sqrt());
                    let step = w / 16.;
                    let x = w * 0.5 - step * (f64::from(i) + 0.5);
                    if drop >= 0.1 {
                        for side in [-x, x] {
                            put(side, d - 0.375, h - drop, [step, 0.75, drop], c"trim-white");
                        }
                    }
                }
            }
            Fit::Plinth => {
                put(0., mid, 0., [w + 4., d + 4., 6.], c"concrete");
                put(0., mid, 6., [w + 2., d + 2., 2.], c"concrete");
            }
        }
    }
    out.extend(plates.into_iter().map(|(x, z, wide, high)| Part {
        round: true,
        x,
        y: mid,
        z,
        size: [wide, wide, high],
        finish: c"ceramic-white",
    }));
    out.retain(|p| p.z + p.size[2] <= h + 0.01 && p.size.iter().all(|&s| s > 0.));
    out.truncate(PART_LIMIT);
    out
}

const OWNER: &CStr = c"fitOwner";

/// Write the parts of one object. Parts from an earlier use are replaced in
/// place, so repeated use does not grow the plan. Returns whether any part
/// was removed.
fn write_parts(mut drawing: PlanEdit<'_>, owner: &CStr, list: &[Part]) -> bool {
    let objects = drawing.view().field(c"objects");
    let host = objects.find_id(owner);
    if owner.is_empty() || host.is_null() {
        return false;
    }
    let old: Vec<i32> = (0..objects.count())
        .filter(|&i| objects.at(i).field(c"props").is(OWNER, owner))
        .collect();
    let angle = host.num(c"rotation");
    let (along, out) = (v(angle.cos(), angle.sin()), v(-angle.sin(), angle.cos()));
    let back = sub(host.xy(), mul(out, host.num(c"depth") * 0.5));
    let base = host.num(c"elevation");
    let level = host.text(c"levelId").to_owned();
    let finish = |mut drawing: PlanEdit<'_>, id: &CStr, name: Option<&CStr>| {
        if let Some(key) = paint_key(id, c"body") {
            set_surface(drawing.reborrow(), &key, name);
        }
    };
    for (i, part) in list.iter().enumerate() {
        let slot = old.get(i).copied();
        let id: CString = match slot {
            Some(slot) => drawing.view().field(c"objects").at(slot).id().to_owned(),
            None => entity_name(b'o'),
        };
        let mut draft = json::Owned::empty_object();
        let mut row = draft.edit();
        row.set_text(c"id", &id);
        row.set_text(c"levelId", &level);
        row.set_text(
            c"catalogId",
            if part.round {
                c"shape-cylinder"
            } else {
                c"shape-box"
            },
        );
        row.set_xy(add(back, add(mul(along, part.x), mul(out, part.y))));
        row.set_number(c"rotation", angle);
        for (key, value) in [c"width", c"depth", c"height"].iter().zip(part.size) {
            row.set_number(key, value);
        }
        row.set_number(c"elevation", (base + part.z).max(0.));
        row.ensure_object(c"props").set_text(OWNER, owner);
        match slot {
            Some(slot) => {
                drawing.field(c"objects").at(slot).replace_contents(draft);
            }
            None => {
                drawing.field(c"objects").append_owned(draft);
            }
        }
        finish(drawing.reborrow(), &id, Some(part.finish));
    }
    let surplus = old.get(list.len()..).unwrap_or_default();
    for &slot in surplus.iter().rev() {
        let id = drawing.view().field(c"objects").at(slot).id().to_owned();
        finish(drawing.reborrow(), &id, None);
        drawing.field(c"objects").remove(slot);
    }
    !surplus.is_empty()
}

/* Notes with computed totals */

/// Write a text note. A note that starts with the same line on the same
/// floor (and at the same place, when one is needed) is updated.
fn write_note(
    mut drawing: PlanEdit<'_>,
    level: &CStr,
    at: V,
    fixed: bool,
    text: &str,
) -> Option<i32> {
    let title = text.lines().next().unwrap_or_default().as_bytes();
    let title = if fixed {
        title.split(|&b| b == b':').next().unwrap_or_default()
    } else {
        title
    };
    let notes = drawing.view().field(c"annotations");
    let old = (0..notes.count()).find(|&i| {
        let note = notes.at(i);
        note.is(c"kind", c"text")
            && note.is(c"levelId", level)
            && note.text(c"text").to_bytes().starts_with(title)
            && (!fixed || dist(note.point(c"at"), at) < 1.)
    });
    let index = old.unwrap_or(notes.count());
    let mut note = match old {
        Some(i) => drawing.field(c"annotations").into_at(i),
        None => {
            let mut note = drawing.into_new_entity(c"annotations", Some(level));
            note.set_text(c"kind", c"text");
            note.set_text(c"align", if fixed { c"center" } else { c"left" });
            note.set_number(c"size", 6.);
            note.set_point(c"at", at);
            note
        }
    };
    note.set_text(c"text", &c_text(text));
    (!note.view().is_null()).then_some(index)
}

fn area_report(library: PlanRef<'_>, drawing: PlanRef<'_>) -> String {
    let areas = room_areas(library, drawing);
    let metric = plan_units(drawing) >= MM;
    let size = |row: PlanRef<'_>, key| area_text(row.num(key), metric).into_owned();
    let mut out = String::from("LIVING AREA TOTALS");
    for floor in areas.view().field(c"floors").children() {
        if floor.num(c"standard") > 0. {
            out += &format!(
                "\n{}: {}",
                floor.text(c"name").to_string_lossy(),
                size(floor, c"living")
            );
        }
    }
    let total = areas.view();
    out += &format!("\nTotal living area: {}", size(total, c"living"));
    out += &format!("\nConditioned area: {}", size(total, c"conditioned"));
    for (key, name) in [(c"garage", "Garage"), (c"porch", "Porches")] {
        if total.num(key) > 0. {
            out += &format!("\n{name}: {}", size(total, key));
        }
    }
    out
}

/// Length and volume of all wall footings, by the length of each wall.
fn footing_totals(drawing: PlanRef<'_>) -> (usize, f64, f64) {
    let f = drawing.field(c"foundation");
    let mut total = (0, 0., 0.);
    for wall in drawing.field(c"walls").children() {
        if has_wall_footing(drawing, wall) {
            let run = length(wall.direction());
            let width = wall.number(c"footingWidth", f.number(c"footingWidth", 16.));
            let depth = wall.number(c"footingDepth", f.number(c"footingDepth", 8.));
            total.0 += 1;
            total.1 += run;
            total.2 += run * width * depth;
        }
    }
    total
}

fn footing_report(drawing: PlanRef<'_>) -> Option<String> {
    let (count, run, volume) = footing_totals(drawing);
    if count == 0 {
        return None;
    }
    let amount = if plan_units(drawing) >= MM {
        format!("{:.2} m\u{b3}", volume * 0.0254f64.powi(3))
    } else {
        format!("{:.2} cu yd", volume / 46656.)
    };
    Some(format!(
        "FOOTING VOLUME\nWall footings: {count}\nTotal length: {}\nConcrete: {amount}\nWaste, piers and corner overlap not included",
        plan_length_text(drawing, run)
    ))
}

/* Applying a recipe */

type Target = (&'static CStr, i32);

#[derive(Default, Debug)]
struct Report {
    applied: usize,
    unchanged: usize,
    locked: usize,
    other: usize,
    no_room: usize,
    /// Rows were removed, so pointers to later rows are no longer valid.
    removed: bool,
}

fn collection(work: &Work) -> Option<&'static CStr> {
    Some(match work {
        Work::Cabinet(_) | Work::Look(_) | Work::Swap(..) | Work::ColumnBase => c"objects",
        Work::Opening(_) => c"openings",
        Work::Room(_) | Work::PlateHeight | Work::BlockSchedules => c"roomTags",
        Work::Parapet { .. } => c"walls",
        Work::Stair(..) => c"stairs",
        _ => return None,
    })
}

fn apply(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    targets: &[Target],
    sides: &[Vec<WallSide>],
    work: &Work,
) -> Report {
    let mut report = Report::default();
    let mut contents: Vec<CString> = Vec::new();
    let mut rooms = Vec::new();
    let none = Vec::new();
    for (n, &(group, index)) in targets.iter().enumerate() {
        let list = drawing.view().field(group);
        let row = list.at(index);
        if index < 0 || row.is_null() || targets[..n].contains(&(group, index)) {
            continue;
        }
        if collection(work).is_some_and(|wanted| wanted != group) {
            report.other += 1;
            continue;
        }
        if group_locked(library, drawing.view(), group, row) {
            report.locked += 1;
            continue;
        }
        let id = row.id().to_owned();
        let before = row.stamp(0);
        let finishes = drawing.view().field(c"materials").stamp(0);
        let edit = drawing.reborrow();
        let outcome = match work {
            Work::Cabinet(cab) => apply_cabinet(edit, library, index, cab),
            Work::Look(look) => apply_look(edit, library, index, look),
            Work::Swap(item, patch) => apply_swap(edit, library, index, item, patch),
            Work::Opening(opening) => apply_opening(edit, library, catalog, index, opening),
            Work::Room(room) => {
                let sides = sides.get(n).unwrap_or(&none);
                apply_room(edit, library, catalog, index, sides, room)
            }
            Work::Parapet { rise, cap } => apply_parapet(edit, index, *rise, *cap),
            Work::Stair(patch, finishes) => {
                apply_stair(edit, library, catalog, index, patch, finishes)
            }
            Work::Labels(label) => apply_label(edit, group, index, *label),
            Work::PlateHeight => {
                plate_note(edit, index);
                rooms.push(index);
                Outcome::Done
            }
            Work::BlockSchedules => {
                rooms.push(index);
                Outcome::Done
            }
            Work::ColumnBase => Outcome::Done,
            _ => Outcome::Other,
        };
        match outcome {
            Outcome::Other => report.other += 1,
            Outcome::NoRoom => report.no_room += 1,
            Outcome::Done => {
                let same = drawing.view().field(group).at(index).stamp(0) == before
                    && drawing.view().field(c"materials").stamp(0) == finishes;
                if same {
                    report.unchanged += 1;
                } else {
                    report.applied += 1;
                }
                contents.push(id);
            }
        }
    }
    if matches!(work, Work::BlockSchedules) && !rooms.is_empty() {
        let before = drawing.view().field(c"planSchedules").stamp(0);
        block_schedules(drawing.reborrow(), library, &rooms);
        if drawing.view().field(c"planSchedules").stamp(0) != before {
            report.applied += 1;
        }
    }
    let fits: Option<&[Fit]> = match work {
        // Changing a cabinet's front or size also drops its old contents.
        Work::Cabinet(cab)
            if !cab.fits.is_empty()
                || cab.reset
                || !cab.turn.is_empty()
                || parsed(cab.patch).view().property(c"props.face").count() != 0 =>
        {
            Some(cab.fits)
        }
        Work::Swap(..) => Some(&[]),
        Work::ColumnBase => Some(&[Fit::Plinth]),
        _ => None,
    };
    if let Some(fits) = fits {
        for id in contents {
            let host = drawing.view().field(c"objects").find_id(&id);
            let size = [c"width", c"depth", c"height"].map(|key| host.num(key));
            // A shelf is thin, and holds things below it and above it.
            let high = if size[2] < 6. { 84. } else { size[2] };
            let list = parts(fits, size[0], size[1], high);
            report.removed |= write_parts(drawing.reborrow(), &id, &list);
        }
    }
    report
}

fn plate_note(drawing: PlanEdit<'_>, index: i32) {
    let view = drawing.view();
    let tag = view.field(c"roomTags").at(index);
    let level = tag.text(c"levelId").to_owned();
    let plate = view.field(c"levels").find_id(&level).num(c"height");
    let height = tag.field(c"ceiling").number(c"height", plate);
    // Leave space for the name of the room above the note.
    let at = add(tag.point(c"at"), v(0., 24.));
    let text = format!("PLATE HT: {}", plan_length_text(view, height));
    write_note(drawing, &level, at, true, &text);
}

fn add_member(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    level: i32,
    anchor: V,
    angle: f64,
    member: &Member,
) -> Option<i32> {
    let view = drawing.view();
    let item = library.field(c"items").field(member.item);
    let mut draft = catalog_object(
        view,
        view.field(c"levels").at(level),
        item,
        anchor,
        angle,
        false,
    )?;
    if group_locked(library, view, c"objects", draft.view()) {
        return None;
    }
    let mut row = draft.edit();
    merge(row.reborrow(), parsed(member.patch).view());
    let (along, out) = (v(angle.cos(), angle.sin()), v(-angle.sin(), angle.cos()));
    let y = member.at.1 + row.view().num(c"depth") * 0.5;
    row.set_xy(add(anchor, add(mul(along, member.at.0), mul(out, y))));
    add_object(drawing.reborrow(), draft)
}

/// The catalog item that a tool places when nothing is selected.
fn placed_item(work: &Work) -> Option<Name> {
    match work {
        Work::Cabinet(cab) => cab.place,
        Work::Look(look) => Some(look.place),
        Work::Swap(item, _) => Some(*item),
        Work::ColumnBase => Some(c"col-square-post"),
        _ => None,
    }
}

/* Editor commands */

unsafe fn tell(text: &str) {
    let mut wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the terminated text lives through the synchronous dialog.
    unsafe { notice(wide.as_mut_ptr()) };
}

/// Commit everything since the last change as one named undo step.
unsafe fn publish(row: Row) {
    let name = c_text(&format!("Apply {}", row.label()));
    app().action.set(fixed_text(&name));
    // SAFETY: callers hold no borrows of the plan or the selection.
    unsafe {
        changed(true);
        redraw();
    }
}

/// Show the plan with the selection tool. False if the drawing or the view
/// changed in the meantime.
unsafe fn plan_view() -> bool {
    let Some(mark) = DrawingMark::capture() else {
        return false;
    };
    unsafe {
        if app().view.get() != PLAN_VIEW {
            show_view(PLAN_VIEW);
        }
        if app().view.get() != PLAN_VIEW || !mark.current() {
            return false;
        }
        set_tool(SELECT_TOOL);
    }
    mark.current() && app().view.get() == PLAN_VIEW && workspace_active().is_null()
}

fn needed(work: &Work) -> &'static str {
    match work {
        Work::Cabinet(_) | Work::Look(_) => "Select one or more matching cabinets first.",
        Work::Swap(..) | Work::ColumnBase => "Select one or more objects first.",
        Work::Opening(o) if o.window.is_empty() => "Select one or more doors first.",
        Work::Opening(o) if o.door.is_empty() => "Select one or more windows first.",
        Work::Opening(_) => "Select one or more doors or windows first.",
        Work::Room(_) | Work::PlateHeight => "Select one or more rooms first.",
        Work::BlockSchedules => {
            "Place a schedule on the plan, then select the rooms to leave out of it."
        }
        Work::Parapet { .. } => "Select one or more walls first.",
        Work::Stair(..) => "Select one or more stairs first.",
        Work::Labels(_) => "Select objects, doors, windows or rooms first.",
        _ => "This tool cannot be used here.",
    }
}

/// The wall faces of a room, with the slot that paints each of them.
///
/// # Safety
/// The room graph and the tags in it belong to the live plan.
unsafe fn room_sides(faces: FaceView<'_>, tag: *mut Json) -> Vec<WallSide> {
    let Some(room) = (0..faces.rooms().len() as i32).find(|&i| {
        faces
            .room(i)
            .is_some_and(|r| !tag.is_null() && r.tag == tag)
    }) else {
        return Vec::new();
    };
    let mut out: Vec<WallSide> = Vec::new();
    for e in faces.edges() {
        for (side, left) in [(e.left, true), (e.right, false)] {
            let mut slot = [0i8; 128];
            // SAFETY: the edge names a wall of the live plan.
            let id = unsafe { PlanRef::from_raw(e.wall) }.id();
            if side == room
                && !id.is_empty()
                && unsafe { wall_finish_slot(faces, e.wall, left, room, &mut slot) }
            {
                let entry = (id.to_owned(), fixed_cstr(&slot).to_owned());
                if !out.contains(&entry) {
                    out.push(entry);
                }
            }
        }
    }
    out
}

/// Selected rows that can be edited. A room that was only picked, without a
/// saved tag, gets its tag here. The caller publishes the change.
///
/// # Safety
/// Runs on the editor thread, without other borrows of the plan.
unsafe fn selected_targets(rooms: bool) -> Vec<Target> {
    let mut out = Vec::new();
    let mut picked = Vec::new();
    unsafe {
        let drawing = PlanRef::from_raw(plan());
        let library = PlanRef::from_raw(scene_library().data);
        let faces = FaceView::from_raw(app().faces.as_ptr().cast_const());
        let temporary = PlanRef::from_raw(app().room_refs.get());
        let editor = app();
        for item in selected_items(drawing, &editor).unwrap_or_default() {
            if item.source == SelectionOrigin::Stored {
                if item.index >= 0 {
                    out.push((item.group, item.index));
                }
            } else if item.source == SelectionOrigin::TemporaryRoom
                && rooms
                && !group_locked(library, drawing, c"roomTags", item.row)
            {
                let identity = item.row.as_ptr().cast_mut();
                picked.push(faces.selection_index(temporary, identity, app().mouse.get()));
            }
        }
    }
    for index in picked.into_iter().filter(|&i| i >= 0) {
        unsafe {
            let tag = stored_room(index);
            let tags = PlanRef::from_raw(plan()).field(c"roomTags");
            if let Some(slot) = tags.child_index(tag) {
                out.push((c"roomTags", slot));
            }
        }
    }
    out
}

/// # Safety
/// Runs on the editor thread with a live plan and no borrows of it.
unsafe fn place(row: Row, work: &Work, members: &[Member], anchor: Option<(V, f64)>) {
    unsafe {
        if !plan_view() {
            return;
        }
        let level = app().level.get();
        let (at, angle) = anchor.unwrap_or((app().center.get(), 0.));
        let library = PlanRef::from_raw(scene_library().data);
        let catalog = library;
        let mut drawing = PlanEdit::from_raw(plan());
        let added: Vec<i32> = members
            .iter()
            .filter_map(|m| add_member(drawing.reborrow(), library, level, at, angle, m))
            .collect();
        if added.is_empty() {
            tell("Nothing was placed. Check that the layer for this item is not locked.");
            return;
        }
        if !matches!(work, Work::Group(_)) {
            let targets: Vec<Target> = added.iter().map(|&i| (c"objects", i)).collect();
            apply(drawing.reborrow(), library, catalog, &targets, &[], work);
        }
        let mut rows = Vec::new();
        for &i in &added {
            rows.push(drawing.field(c"objects").at(i).as_mut_ptr());
        }
        select_one(rows[0]);
        for &item in &rows[1..] {
            toggle_selection(item);
        }
        publish(row);
    }
}

/// # Safety
/// As for place.
unsafe fn place_schedule(row: Row, key: &CStr, spec: &str) {
    unsafe {
        if !plan_view() {
            return;
        }
        let level = PlanRef::from_raw(plan())
            .field(c"levels")
            .at(app().level.get())
            .id()
            .to_owned();
        let item = plan_schedule(
            plan(),
            level.as_ptr().cast_mut(),
            key.as_ptr().cast_mut(),
            false,
        );
        if item.is_null() {
            tell("Cannot place another schedule in this plan.");
            return;
        }
        PlanEdit::from_raw(item).replace(c"spec", parsed(spec));
        select_one(item);
        publish(row);
        if app().sel.get() == item {
            zoom_to_selection();
            redraw();
        }
    }
}

/// # Safety
/// As for place.
unsafe fn place_note(row: Row, text: &str) {
    unsafe {
        if !plan_view() {
            return;
        }
        let mut drawing = PlanEdit::from_raw(plan());
        let level = drawing
            .view()
            .field(c"levels")
            .at(app().level.get())
            .id()
            .to_owned();
        let note = write_note(drawing.reborrow(), &level, app().center.get(), false, text);
        let Some(index) = note else {
            return;
        };
        select_one(drawing.field(c"annotations").at(index).as_mut_ptr());
        publish(row);
    }
}

/// Use one row of the inventory. False when the row is not a palette or a
/// schedule, or the editor cannot be changed now.
///
/// # Safety
/// Runs on the editor thread while no view of the plan is in use.
pub(crate) unsafe fn activate(row: Row) -> bool {
    let Some(work) = self::work(row) else {
        return false;
    };
    if !on_editor_thread()
        || visiting_specs()
        || editor_busy()
        || preview_in_use()
        || plan().is_null()
    {
        return false;
    }
    unsafe {
        match &work {
            Work::Schedule(key, spec) => {
                place_schedule(row, key, spec);
                return true;
            }
            Work::AreaTotals => {
                let library = PlanRef::from_raw(scene_library().data);
                let text = area_report(library, PlanRef::from_raw(plan()));
                place_note(row, &text);
                return true;
            }
            Work::FootingVolume => {
                match footing_report(PlanRef::from_raw(plan())) {
                    Some(text) => place_note(row, &text),
                    None => tell("This plan has no wall footings. Build a foundation first."),
                }
                return true;
            }
            Work::Framing(patch) => {
                let mut drawing = PlanEdit::from_raw(plan());
                let before = drawing.view().stamp(0);
                let mut level = drawing.field(c"levels").into_at(app().level.get());
                merge(level.ensure_object(c"framing"), parsed(patch).view());
                if PlanRef::from_raw(plan()).stamp(0) == before {
                    tell("This floor already uses these framing settings.");
                } else {
                    publish(row);
                }
                return true;
            }
            _ => {}
        }
    }
    unsafe {
        if let Work::Group(members) = &work {
            // One selected object gives the position and the direction.
            let anchor = if selection_count() == 1 {
                let objects = PlanRef::from_raw(plan()).field(c"objects");
                let host = objects.resolve_child(app().sel.get());
                let angle = host.num(c"rotation");
                let half = host.num(c"depth") * 0.5;
                let back = sub(host.xy(), mul(v(-angle.sin(), angle.cos()), half));
                (!host.is_null()).then_some((back, angle))
            } else {
                None
            };
            place(row, &work, members, anchor);
            return true;
        }
        if selection_count() == 0 {
            match placed_item(&work) {
                Some(item) => place(row, &work, &[member(item, 0., 0., "{}")], None),
                None => tell(needed(&work)),
            }
            return true;
        }
    }
    let original = unsafe { PlanRef::from_raw(plan()) }.stamp(0);
    let wants_rooms = matches!(
        work,
        Work::Room(_) | Work::PlateHeight | Work::BlockSchedules | Work::Labels(_)
    );
    let targets = unsafe { selected_targets(wants_rooms) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut sides = Vec::new();
    if let Work::Room(room) = &work {
        for &(group, index) in &targets {
            let mut found = Vec::new();
            unsafe {
                let tag = PlanEdit::from_raw(plan())
                    .into_field(group)
                    .into_at(index)
                    .as_mut_ptr();
                let view = PlanRef::from_raw(plan());
                let row = view.field(group).at(index);
                if group == c"roomTags" && !group_locked(library, view, group, row) {
                    if !room.kind.is_empty() {
                        assign_room_type(tag, room.kind.as_ptr().cast_mut());
                    }
                    if !room.walls.is_empty() {
                        let faces = FaceView::from_raw(app().faces.as_ptr().cast_const());
                        found = room_sides(faces, tag);
                        let walls = PlanRef::from_raw(plan()).field(c"walls");
                        found.retain(|(id, _)| {
                            !group_locked(library, view, c"walls", walls.find_id(id))
                        });
                    }
                }
            }
            sides.push(found);
        }
    }
    let report = unsafe {
        // The library also supplies the catalog finishes.
        apply(
            PlanEdit::from_raw(plan()),
            library,
            library,
            &targets,
            &sides,
            &work,
        )
    };
    unsafe {
        if report.removed {
            select_one(null_mut());
        }
        if PlanRef::from_raw(plan()).stamp(0) != original {
            publish(row);
        }
        let mut problems = Vec::new();
        if report.locked != 0 {
            problems.push(format!("Skipped on a locked layer: {}.", report.locked));
        }
        if report.no_room != 0 {
            problems.push(format!("Not enough room in the wall: {}.", report.no_room));
        }
        if report.applied + report.unchanged == 0 && problems.is_empty() {
            problems.push(needed(&work).to_owned());
        }
        if !problems.is_empty() {
            tell(&problems.join(" "));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::rows;
    use std::collections::{HashMap, HashSet};

    fn load_library() -> json::Owned {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/native/library.json");
        let bytes = std::fs::read(path).expect("native/library.json should be readable");
        json::Owned::from_bytes(&bytes).expect("native/library.json should parse")
    }

    fn presets() -> impl Iterator<Item = (Row, Work)> {
        rows().filter_map(|row| Some((row, work(row)?)))
    }

    fn recipe(name: &str) -> Work {
        presets()
            .find(|(row, _)| row.name.trim() == name)
            .unwrap_or_else(|| panic!("no recipe for {name}"))
            .1
    }

    fn drawing() -> json::Owned {
        parsed(
            r#"{"settings":{},"levels":[{"id":"l1","name":"Floor 1","height":144,"elevation":0}],
            "walls":[{"id":"w1","levelId":"l1","kind":"exterior","a":{"x":0,"y":0},"b":{"x":600,"y":0},"thickness":6,"height":144}],
            "openings":[
              {"id":"win","wallId":"w1","kind":"window","style":"double-hung","offset":150,"width":72,"height":60,"sill":30},
              {"id":"door","wallId":"w1","kind":"door","style":"hinged","offset":420,"width":36,"height":80,"sill":0}],
            "objects":[],
            "stairs":[{"id":"s1","levelId":"l1","type":"straight"}],
            "roomTags":[{"id":"r1","levelId":"l1","name":"Kitchen","type":"kitchen","at":{"x":100,"y":100}},
              {"id":"r2","levelId":"l1","name":"Bath","type":"bath","at":{"x":300,"y":100}}]}"#,
        )
    }

    fn run(plan: &mut json::Owned, lib: PlanRef<'_>, targets: &[Target], work: &Work) -> Report {
        apply(plan.edit(), lib, lib, targets, &[], work)
    }

    fn add(plan: &mut json::Owned, lib: PlanRef<'_>, item: Name) -> i32 {
        add_member(
            plan.edit(),
            lib,
            0,
            v(50., 80.),
            0.5,
            &member(item, 0., 0., "{}"),
        )
        .unwrap_or_else(|| panic!("cannot place {item:?}"))
    }

    fn patches(work: &Work) -> Vec<&'static str> {
        match work {
            Work::Cabinet(cab) => vec![cab.patch],
            Work::Opening(o) => [o.door, o.window]
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect(),
            Work::Room(room) => vec![room.patch],
            Work::Group(list) => list.iter().map(|m| m.patch).collect(),
            Work::Swap(_, p) | Work::Stair(p, _) | Work::Framing(p) | Work::Schedule(_, p) => {
                vec![*p]
            }
            _ => Vec::new(),
        }
    }

    #[test]
    fn every_preset_row_has_its_own_recipe() {
        let assigned = rows()
            .filter(|r| r.destination() == crate::inventory::Destination::Preset)
            .count();
        assert_eq!(assigned, 273);
        assert_eq!(presets().count(), assigned);
        let mut seen: HashMap<String, &str> = HashMap::new();
        for (row, work) in presets() {
            // Two rows with one name are the same tool in two folders.
            if let Some(name) = seen.insert(format!("{work:?}"), row.name) {
                assert_eq!(name, row.name, "two tools do the same");
            }
        }
    }

    #[test]
    fn recipes_only_name_things_in_the_library() {
        let library = load_library();
        let lib = library.view();
        let known = |list: &CStr, id: &CStr| !lib.field(list).find_id(id).is_null();
        let finish = |id: &CStr| id.is_empty() || lib.field(c"materials").has(id);
        let profiles = lib.field(c"trim").field(c"profiles");
        for (row, work) in presets() {
            let name = row.name;
            for text in patches(&work) {
                let patch = json::Owned::from_bytes(text.as_bytes())
                    .unwrap_or_else(|| panic!("bad patch in {name}"));
                let p = patch.view();
                assert_eq!(p.kind(), OBJECT, "{name}");
                if p.has(c"style") {
                    assert!(known(c"styles", p.text(c"style")), "{name}");
                }
                for m in p.property(c"props.mat").children() {
                    assert!(finish(m.as_text()), "{name}");
                }
                for c in p.field(c"wallCoverings").children() {
                    assert!(finish(c.text(c"material")), "{name}");
                }
            }
            if let Some(item) = placed_item(&work) {
                assert!(lib.field(c"items").has(item), "{name}");
            }
            match &work {
                Work::Cabinet(cab) => {
                    let types = lib.field(c"cabinets").field(c"types");
                    assert!(cab.turn.iter().all(|t| types.has(t)), "{name}");
                }
                Work::Look(look) => assert!(look.finish.iter().all(|m| finish(m)), "{name}"),
                Work::Opening(o) => assert!(o.paint.iter().all(|p| finish(p.1)), "{name}"),
                Work::Stair(_, list) => assert!(list.iter().all(|p| finish(p.1)), "{name}"),
                Work::Group(list) => {
                    assert!(
                        list.iter().all(|m| lib.field(c"items").has(m.item)),
                        "{name}"
                    )
                }
                Work::Schedule(key, _) => assert!(known(c"schedules", key), "{name}"),
                Work::Room(room) => {
                    assert!(room.kind.is_empty() || known(c"rooms", room.kind), "{name}");
                    assert!(finish(room.floor) && finish(room.walls) && finish(room.ceiling));
                    for t in &room.trims {
                        assert!(!profiles.find_id(t.profile).is_null(), "{name}");
                    }
                }
                _ => {}
            }
        }
    }

    #[test]
    fn placed_tools_work_at_once_and_repeat_without_growth() {
        let library = load_library();
        let lib = library.view();
        for (row, work) in presets() {
            let Some(item) = placed_item(&work) else {
                continue;
            };
            let mut plan = drawing();
            let index = add(&mut plan, lib, item);
            let targets = [(c"objects", index)];
            let report = run(&mut plan, lib, &targets, &work);
            assert_eq!(report.applied + report.unchanged, 1, "{}", row.name);
            let first = plan.view().stamp(0);
            let count = plan.view().field(c"objects").count();
            assert!(count as usize <= PART_LIMIT + 1, "{}", row.name);
            run(&mut plan, lib, &targets, &work);
            assert_eq!(plan.view().stamp(0), first, "{} repeats", row.name);
            let mut ids = HashSet::new();
            for o in plan.view().field(c"objects").children() {
                assert!(ids.insert(o.id()), "{}", row.name);
                for key in [c"width", c"depth", c"height"] {
                    assert!(o.num(key) > 0., "{}", row.name);
                }
            }
        }
    }

    #[test]
    fn cabinet_depth_changes_keep_the_back_in_place() {
        let library = load_library();
        let lib = library.view();
        let mut plan = drawing();
        let index = add(&mut plan, lib, c"cab-base");
        let back = |plan: &json::Owned| {
            let o = plan.view().field(c"objects").at(index);
            let a = o.num(c"rotation");
            sub(o.xy(), mul(v(-a.sin(), a.cos()), o.num(c"depth") * 0.5))
        };
        let before = back(&plan);
        let report = run(
            &mut plan,
            lib,
            &[(c"objects", index)],
            &recipe("Depth to 21"),
        );
        assert_eq!(report.applied, 1);
        let row = plan.view().field(c"objects").at(index);
        assert_eq!(row.num(c"depth"), 21.);
        assert!(dist(before, back(&plan)) < 1e-6);
    }

    #[test]
    fn contents_are_replaced_and_removed_with_the_cabinet_front() {
        let library = load_library();
        let lib = library.view();
        let mut plan = drawing();
        let index = add(&mut plan, lib, c"cab-fridge");
        let targets = [(c"objects", index)];
        let count = |plan: &json::Owned| plan.view().field(c"objects").count();
        run(
            &mut plan,
            lib,
            &targets,
            &recipe("Painter-Single Rod Built-In Closet(Full)"),
        );
        let single = count(&plan);
        assert!(single > 2);
        let report = run(
            &mut plan,
            lib,
            &targets,
            &recipe("Painter-Hanging Double Rod(Full)"),
        );
        assert!(report.removed);
        assert_eq!(count(&plan), 3);
        let report = run(
            &mut plan,
            lib,
            &targets,
            &recipe("135-Rabs Revert To Default Cab"),
        );
        assert!(report.removed);
        assert_eq!(count(&plan), 1);
    }

    #[test]
    fn opening_tools_keep_the_place_and_repeat() {
        let library = load_library();
        let lib = library.view();
        for (row, work) in presets() {
            let Work::Opening(o) = &work else { continue };
            for (index, text) in [(0, o.window), (1, o.door)] {
                let mut plan = drawing();
                let report = run(&mut plan, lib, &[(c"openings", index)], &work);
                if text.is_empty() {
                    assert_eq!(report.other, 1, "{}", row.name);
                    continue;
                }
                assert_eq!(report.applied + report.unchanged, 1, "{}", row.name);
                let item = plan.view().field(c"openings").at(index);
                assert!(item.is(c"wallId", c"w1"));
                let offset = [150., 420.][index as usize];
                assert!((item.num(c"offset") - offset).abs() < 0.001, "{}", row.name);
                if matches!(o.step, OpeningStep::Head(_)) {
                    continue;
                }
                let first = plan.view().stamp(0);
                run(&mut plan, lib, &[(c"openings", index)], &work);
                assert_eq!(plan.view().stamp(0), first, "{}", row.name);
            }
        }
    }

    #[test]
    fn a_size_that_does_not_fit_changes_nothing() {
        let library = load_library();
        let lib = library.view();
        let mut plan = drawing();
        plan.edit()
            .field(c"walls")
            .into_at(0)
            .set_number(c"height", 96.);
        let before = plan.view().stamp(0);
        let work = recipe("350-Add 16 Door Height And Window Head Height Painter");
        let report = run(&mut plan, lib, &[(c"openings", 0)], &work);
        assert_eq!(report.no_room, 1);
        assert_eq!(plan.view().stamp(0), before);
    }

    #[test]
    fn side_units_get_the_named_width() {
        let library = load_library();
        let mut plan = drawing();
        let work = recipe(r#"18" side components"#);
        run(&mut plan, library.view(), &[(c"openings", 0)], &work);
        let unit = plan.view().field(c"openings").at(0);
        let parts = unit.property(c"mulled.components");
        assert_eq!(parts.count(), 3);
        assert_eq!(parts.at(0).num(c"width"), 18.);
        assert_eq!(parts.at(2).num(c"width"), 18.);
        let end = parts.at(2).num(c"x") + 18.;
        assert!((end - unit.num(c"width")).abs() < 1e-9);
    }

    #[test]
    fn room_moldings_replace_only_their_own_kind() {
        let library = load_library();
        let lib = library.view();
        let mut plan = drawing();
        let targets = [(c"roomTags", 0)];
        let list = |plan: &json::Owned| {
            let tag = plan.view().field(c"roomTags").at(0);
            let names: Vec<CString> = tag
                .field(c"moldingList")
                .children()
                .map(|m| m.text(c"profile").to_owned())
                .collect();
            names
        };
        run(
            &mut plan,
            lib,
            &targets,
            &recipe("Rabs Wainscot Room Style Pallet"),
        );
        run(&mut plan, lib, &targets, &recipe("Add Crown"));
        let names = list(&plan);
        for name in [c"base-square", c"wainscot-cap", c"crown-classic"] {
            assert_eq!(names.iter().filter(|n| n.as_c_str() == name).count(), 1);
        }
        run(&mut plan, lib, &targets, &recipe("Rabs Molding Delete"));
        assert!(list(&plan).is_empty());
        assert!(plan.view().field(c"roomTags").at(0).has(c"moldingList"));
    }

    #[test]
    fn locked_layers_and_other_items_are_left_alone() {
        let library = load_library();
        let lib = library.view();
        let mut plan = drawing();
        let index = add(&mut plan, lib, c"cab-base");
        plan.edit()
            .replace(c"layerLocks", parsed(r#"{"cabinets":true}"#));
        let before = plan.view().stamp(0);
        let targets = [(c"objects", index), (c"openings", 0)];
        let report = run(&mut plan, lib, &targets, &recipe("184-Toekick Delete"));
        assert_eq!((report.locked, report.other, report.applied), (1, 1, 0));
        assert_eq!(plan.view().stamp(0), before);
    }

    #[test]
    fn no_work_can_be_cleared_without_losing_other_labels() {
        let library = load_library();
        let lib = library.view();
        let mut plan = drawing();
        plan.edit()
            .field(c"roomTags")
            .into_at(1)
            .set_text(c"fill", c"#112233");
        run(
            &mut plan,
            lib,
            &[(c"roomTags", 0)],
            &recipe("No Work-Room Style Pallet"),
        );
        let targets = [(c"roomTags", 0), (c"roomTags", 1)];
        run(&mut plan, lib, &targets, &recipe("Clear Scoping Tool"));
        let tags = plan.view().field(c"roomTags");
        assert!(!tags.at(0).has(c"fill"));
        assert!(tags.at(0).property(c"labelSpec.text").is_null());
        assert!(tags.at(1).is(c"fill", c"#112233"));
    }

    #[test]
    fn blocked_rooms_leave_the_schedule_filter() {
        let library = load_library();
        let lib = library.view();
        let mut plan = drawing();
        plan.edit().replace(c"planSchedules", {
            let mut list = json::Owned::empty_array();
            list.edit().append_owned(parsed(r#"{"id":"p1"}"#));
            list
        });
        let work = recipe("Rabs Schedule Blocker");
        let rooms = |plan: &json::Owned| {
            let spec = plan.view().field(c"planSchedules").at(0).field(c"spec");
            let names: Vec<CString> = spec
                .field(c"rooms")
                .children()
                .map(|r| r.as_text().to_owned())
                .collect();
            names
        };
        run(&mut plan, lib, &[(c"roomTags", 1)], &work);
        assert_eq!(rooms(&plan), [c"Kitchen".to_owned()]);
        run(&mut plan, lib, &[(c"roomTags", 0)], &work);
        assert_eq!(rooms(&plan), [c"(none)".to_owned()]);
    }

    #[test]
    fn parapets_rise_above_the_plate_once() {
        let library = load_library();
        let mut plan = drawing();
        let work = recipe("Parapet Painter");
        for _ in 0..2 {
            run(&mut plan, library.view(), &[(c"walls", 0)], &work);
            let wall = plan.view().field(c"walls").at(0);
            assert_eq!(wall.num(c"height"), 180.);
            assert_eq!(wall.num(c"heightB"), 180.);
        }
    }

    #[test]
    fn footing_volume_uses_wall_and_plan_sizes() {
        let plan = parsed(
            r#"{"foundation":{"footingWidth":18,"footingDepth":12},"walls":[
              {"kind":"foundation","a":{"x":0,"y":0},"b":{"x":216,"y":0}},
              {"kind":"foundation","footingWidth":24,"a":{"x":0,"y":0},"b":{"x":0,"y":162}},
              {"kind":"foundation","footing":false,"a":{"x":0,"y":0},"b":{"x":0,"y":100}},
              {"kind":"exterior","a":{"x":0,"y":0},"b":{"x":100,"y":0}}]}"#,
        );
        assert_eq!(footing_totals(plan.view()), (2, 378., 93312.));
        assert!(footing_report(plan.view()).unwrap().contains("2.00 cu yd"));
        assert!(footing_report(drawing().view()).is_none());
    }

    #[test]
    fn a_note_is_updated_instead_of_repeated() {
        let mut plan = drawing();
        for text in ["TOTALS\n1", "TOTALS\n2"] {
            write_note(plan.edit(), c"l1", v(5., 5.), false, text);
        }
        let notes = plan.view().field(c"annotations");
        assert_eq!(notes.count(), 1);
        assert!(notes.at(0).is(c"text", c"TOTALS\n2"));
    }
}
