//! Material Generator: original wood, masonry and tile surfaces that are drawn
//! from a few saved settings. The finished image is an ordinary plan texture.
//! The settings stay with the material, so it can be opened here again.
use crate::materials::{
    commit_material_catalog, start_finish, store_definition, FinishRevision, PendingFinish,
};
use crate::textures::TextureImage;
use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::rc::Rc;

mod patterns;
use patterns::{Body, Kind, Layout, Recipe, Surface};

/// The texture name of a draft whose picture has not been stored yet.
pub(crate) const DRAFT_TEXTURE: &CStr = c"generated";
const SETTINGS: &CStr = c"generator";
const RELIEF_SIDE: i32 = 512;
const LISTED: usize = 512;

struct Param {
    key: &'static CStr,
    /// The generators with this setting: w, m or t.
    kinds: &'static str,
    page: &'static str,
    label: &'static str,
    kind: i32,
    initial: f64,
    low: f64,
    high: f64,
}

const fn param(
    key: &'static CStr,
    kinds: &'static str,
    page: &'static str,
    label: &'static str,
    kind: i32,
    [initial, low, high]: [f64; 3],
) -> Param {
    Param {
        key,
        kinds,
        page,
        label,
        kind,
        initial,
        low,
        high,
    }
}

const PERCENT: [f64; 3] = [0., 0., 100.];
static PARAMS: [Param; 24] = [
    param(c"length", "wmt", "Size", "Unit length", POSITIVE, [12., 0.5, 240.]),
    param(c"width", "wmt", "Size", "Unit width", POSITIVE, [4., 0.25, 96.]),
    param(c"offset", "wmt", "Size", "Row offset (%)", REAL_VALUE, [50., 0., 100.]),
    param(c"joint", "wmt", "Size", "Joint width", DISTANCE, [0.125, 0., 4.]),
    param(c"depth", "mt", "Size", "Joint depth (%)", INTEGER, [60., 0., 100.]),
    param(c"bevel", "wmt", "Size", "Edge bevel", DISTANCE, [0., 0., 2.]),
    param(c"scale", "w", "Grain", "Grain scale (%)", INTEGER, [100., 25., 400.]),
    param(c"grain", "w", "Grain", "Grain strength (%)", INTEGER, PERCENT),
    param(c"direction", "w", "Grain", "Grain direction", CHOICE, [0.; 3]),
    param(c"knots", "w", "Grain", "Knots (%)", INTEGER, PERCENT),
    param(c"pores", "w", "Grain", "Open pores (%)", INTEGER, PERCENT),
    param(c"body", "t", "Surface", "Tile body", CHOICE, [0.; 3]),
    param(c"vein", "t", "Surface", "Veins or chips in body (%)", INTEGER, PERCENT),
    param(c"scale", "mt", "Surface", "Detail scale (%)", INTEGER, [100., 25., 400.]),
    param(c"rough", "m", "Surface", "Surface texture (%)", INTEGER, [50., 0., 100.]),
    param(c"chips", "t", "Surface", "Chipped edges (%)", INTEGER, PERCENT),
    param(c"wear", "wmt", "Surface", "Wear (%)", INTEGER, PERCENT),
    param(c"bloom", "m", "Surface", "Efflorescence (%)", INTEGER, PERCENT),
    param(c"moss", "m", "Surface", "Moss (%)", INTEGER, PERCENT),
    param(c"gloss", "wmt", "Surface", "Gloss (%)", INTEGER, [20., 0., 100.]),
    param(c"relief", "wmt", "Surface", "Relief", REAL_VALUE, [0.5, 0., 10.]),
    param(c"variation", "wmt", "General", "Color variation (%)", INTEGER, [40., 0., 100.]),
    param(c"seed", "wmt", "General", "Pattern number", INTEGER, [1., 1., 999_999.]),
    param(c"resolution", "wmt", "Output", "Image size", CHOICE, [0.; 3]),
];

static COLORS: [(&CStr, &str); 3] = [
    (c"color", "Main color"),
    (c"accent", "Second color"),
    (c"jointColor", "Joint color"),
];

const SIZES: &CStr = c"256=256 pixels|512=512 pixels|1024=1024 pixels|2048=2048 pixels";
const BODIES: &CStr = c"plain=Plain glaze|marble=Marble|terrazzo=Terrazzo|stone=Stone";
const DIRECTIONS: &CStr = c"along=Along the board|across=Across the board";

struct Preset {
    id: &'static str,
    label: &'static str,
    values: &'static str,
}

const fn preset(id: &'static str, label: &'static str, values: &'static str) -> Preset {
    Preset { id, label, values }
}

struct Family {
    id: &'static CStr,
    label: &'static CStr,
    hint: &'static CStr,
    mark: char,
    kind: Kind,
    layouts: &'static CStr,
    /// Values shared by every preset of the family.
    base: &'static str,
    presets: &'static [Preset],
}

static FAMILIES: [Family; 3] = [
    Family {
        id: c"wood",
        label: c"Wood",
        hint: c"Planks, herringbone, chevron and parquet",
        mark: 'w',
        kind: Kind::Wood,
        layouts: c"random=Random planks|staggered=Staggered planks|herringbone=Herringbone|chevron=Chevron|parquet=Parquet squares",
        base: "layout=random;length=48;width=5;offset=50;joint=0.05;jointColor=#2a1d13;bevel=0.04;grain=55;pores=20;gloss=35;relief=0.3;variation=40",
        presets: &[
            preset("oak", "White oak planks", "color=#cda678;accent=#8d6439;pores=55"),
            preset("red-oak", "Red oak strip", "color=#c98d5f;accent=#8a4f2c;width=2.25;length=36;pores=60;grain=65"),
            preset("maple", "Maple", "color=#e2c193;accent=#bd925c;grain=30;pores=4;variation=28;width=3.25"),
            preset("walnut", "Walnut", "color=#7a5337;accent=#38231a;pores=30;grain=68;variation=55;gloss=42"),
            preset("cherry", "Cherry", "color=#ac6238;accent=#6f3119;pores=6;grain=42;variation=35"),
            preset("ash", "Gray ash", "color=#b7ab9b;accent=#766b5e;pores=50;grain=62;jointColor=#3a3631;gloss=18"),
            preset("hickory", "Hickory", "color=#c99a66;accent=#6b3f22;grain=66;pores=40;knots=35;variation=85"),
            preset("pine", "Knotty pine", "color=#dfb273;accent=#ad6c30;width=7.25;length=72;knots=70;pores=0;grain=52;gloss=22;bevel=0.12"),
            preset("reclaimed", "Reclaimed barn wood", "color=#94724f;accent=#46301f;width=6;length=60;knots=45;wear=75;variation=90;gloss=5;joint=0.09;relief=0.8;pores=45;grain=75"),
            preset("ebony", "Dark stained oak", "color=#4a3526;accent=#1e140e;pores=45;gloss=48;variation=35;jointColor=#0d0906"),
            preset("weathered", "Weathered decking", "color=#9b9184;accent=#5c5349;layout=staggered;length=96;width=5.5;joint=0.1875;jointColor=#1c1916;wear=55;grain=70;gloss=3;bevel=0.15;relief=0.9;knots=20"),
            preset("herringbone", "Oak herringbone", "layout=herringbone;length=18;width=3;color=#c69b69;accent=#835a32;pores=50"),
            preset("chevron", "Walnut chevron", "layout=chevron;length=24;width=4;color=#80573a;accent=#3c261b;pores=30;grain=62;variation=48"),
            preset("parquet", "Oak parquet", "layout=parquet;length=12;width=2;color=#c4935c;accent=#7c4f2a;pores=45;variation=52"),
        ],
    },
    Family {
        id: c"masonry",
        label: c"Masonry and Stone",
        hint: c"Brick bonds, block, ashlar, cobble, flagstone and ledge stone",
        mark: 'm',
        kind: Kind::Masonry,
        layouts: c"running=Running bond|stack=Stack bond|flemish=Flemish bond|english=English bond|ashlar=Ashlar|cobble=Cobblestone|flagstone=Flagstone|ledge=Ledge stone",
        base: "layout=running;length=7.625;width=2.25;offset=50;joint=0.375;jointColor=#b9b2a6;depth=55;rough=50;wear=15;gloss=5;relief=0.8;variation=50",
        presets: &[
            preset("red-brick", "Red brick", "color=#a14b35;accent=#6e2f25"),
            preset("old-brick", "Reclaimed brick", "color=#ab5e45;accent=#5d3630;wear=70;variation=90;bloom=30;rough=75;jointColor=#c3bbad"),
            preset("buff-brick", "Buff brick", "color=#cbb089;accent=#a07d52;variation=40;jointColor=#d2cabb"),
            preset("white-brick", "Painted white brick", "color=#e8e5de;accent=#cbc6bc;jointColor=#dedad1;variation=15;rough=60;gloss=15"),
            preset("flemish", "Flemish bond brick", "layout=flemish;color=#96452f;accent=#4b2a2a;variation=75"),
            preset("english", "English bond brick", "layout=english;color=#a9573b;accent=#713526;bloom=25"),
            preset("stack", "Stacked charcoal brick", "layout=stack;color=#4b4a4a;accent=#2e2d2e;jointColor=#6b6966;length=11.625;width=2.25;variation=30"),
            preset("block", "Concrete block", "color=#a5a29b;accent=#83807a;length=15.625;width=7.625;variation=15;rough=85;jointColor=#96938c;depth=35;wear=5"),
            preset("ashlar", "Limestone ashlar", "layout=ashlar;color=#cdc1a7;accent=#a18f70;length=17.5;width=11.5;joint=0.5;jointColor=#d5ccba;rough=45;variation=45"),
            preset("cobble", "Cobblestone", "layout=cobble;color=#8f8b84;accent=#5b5650;length=6.5;width=4.5;joint=0.6;jointColor=#6a6256;depth=80;relief=1.4;moss=18;variation=70"),
            preset("flagstone", "Bluestone flagstone", "layout=flagstone;color=#7d858a;accent=#665d55;length=20;width=17;joint=0.75;jointColor=#a59d8e;depth=30;rough=45;relief=0.6;variation=65"),
            preset("ledge", "Stacked ledge stone", "layout=ledge;color=#a2937e;accent=#5f564c;length=13;width=3.5;joint=0.1;jointColor=#2d2823;depth=95;rough=80;relief=1.6;variation=85"),
            preset("mossy", "Mossy garden stone", "layout=cobble;color=#8d897c;accent=#5f594d;length=11;width=8;joint=0.9;jointColor=#5a5140;depth=75;moss=42;relief=1.4;variation=55"),
        ],
    },
    Family {
        id: c"tile",
        label: c"Tile",
        hint: c"Ceramic, marble, terrazzo and mosaics",
        mark: 't',
        kind: Kind::Tile,
        layouts: c"grid=Grid|offset=Offset rows|herringbone=Herringbone|hexagon=Hexagon|basketweave=Basketweave|penny=Penny round|subway=Subway|checker=Checkerboard",
        base: "layout=grid;length=12;width=12;offset=33;joint=0.125;jointColor=#c9c5bc;depth=35;bevel=0.06;body=plain;vein=50;gloss=65;relief=0.4;variation=15",
        presets: &[
            preset("porcelain", "Warm porcelain", "color=#d8cfc0;accent=#b3a48d;body=stone;vein=35;gloss=40"),
            preset("subway", "White subway tile", "layout=subway;length=6;width=3;color=#f3f2ee;accent=#dcdad3;gloss=90;variation=8;jointColor=#bdbab3"),
            preset("green-glaze", "Handmade green glaze", "layout=subway;length=8;width=2.5;color=#4d7a68;accent=#24483e;gloss=88;variation=75;bevel=0.14;jointColor=#d8d2c4"),
            preset("wood-look", "Long stone look", "layout=offset;length=24;width=12;color=#a7a39b;accent=#7c776f;body=stone;vein=60;gloss=25;jointColor=#8d8980"),
            preset("marble", "White marble", "color=#efeeea;accent=#7f8388;body=marble;vein=65;gloss=88;joint=0.0625;jointColor=#d9d7d1;variation=8;bevel=0.02"),
            preset("terrazzo", "Terrazzo", "color=#e4ded2;accent=#9b5a45;body=terrazzo;vein=55;gloss=70;length=24;width=24;joint=0.0625;variation=4;jointColor=#c7c0b3;bevel=0.02"),
            preset("hexagon", "Cement hexagon", "layout=hexagon;width=8;color=#8ba0a6;accent=#4e6067;variation=60;gloss=22;jointColor=#d7d3ca"),
            preset("basketweave", "Marble basketweave", "layout=basketweave;length=4;width=2;color=#ecebe6;accent=#85898c;body=marble;vein=55;gloss=75;jointColor=#a9a6a0"),
            preset("penny", "Penny round", "layout=penny;width=0.8;joint=0.1;color=#e9e8e3;accent=#c2c6c5;gloss=85;variation=25;jointColor=#8a8782;bevel=0.05"),
            preset("herringbone", "Blue herringbone", "layout=herringbone;length=8;width=2;color=#54748f;accent=#2a4058;gloss=85;variation=65;jointColor=#dedbd3"),
            preset("checker", "Black and white checker", "layout=checker;color=#ecebe6;accent=#26282a;body=marble;vein=22;gloss=80;joint=0.0625;jointColor=#8d8b86"),
            preset("terracotta", "Aged terracotta", "color=#b9694a;accent=#8b4630;gloss=12;variation=70;chips=45;wear=45;joint=0.375;jointColor=#b7a68e;bevel=0.12;length=8;width=8;body=stone;vein=45"),
        ],
    },
];

fn family(settings: PlanRef<'_>) -> Option<&'static Family> {
    let kind = settings.text(c"kind");
    FAMILIES.iter().find(|f| f.id == kind)
}

fn encoded(text: &str) -> CString {
    CString::new(text).unwrap_or_default()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The text of a preset's setting. Its own value wins over the family's.
fn preset_text(family: &Family, item: &Preset, key: &CStr) -> Option<&'static str> {
    let key = key.to_str().ok()?;
    [item.values, family.base].into_iter().find_map(|values| {
        values
            .split(';')
            .find_map(|part| part.split_once('=').filter(|(name, _)| *name == key))
            .map(|(_, value)| value)
    })
}

impl Family {
    fn preset(&self, id: &CStr) -> Option<&'static Preset> {
        self.presets.iter().find(|p| p.id.as_bytes() == id.to_bytes())
    }

    fn params(&self) -> impl Iterator<Item = &'static Param> {
        let mark = self.mark;
        PARAMS.iter().filter(move |p| p.kinds.contains(mark))
    }

    fn options(&self, key: &CStr) -> &'static CStr {
        match key.to_bytes() {
            b"layout" => self.layouts,
            b"body" => BODIES,
            b"direction" => DIRECTIONS,
            b"resolution" => SIZES,
            _ => c"",
        }
    }

    /// Every look setting of a preset. The pattern number and the image
    /// size are choices of their own.
    fn write_preset(&self, item: &Preset, mut out: PlanEdit<'_>) {
        for p in self.params() {
            if matches!(p.key.to_bytes(), b"seed" | b"resolution") {
                continue;
            }
            let text = preset_text(self, item, p.key);
            if p.kind == CHOICE {
                let first = first_option(self.options(p.key));
                out.set_text(p.key, &text.map_or(first, encoded));
            } else {
                let value = text.and_then(|t| t.parse().ok()).unwrap_or(p.initial);
                out.set_number(p.key, value);
            }
        }
        for key in [c"layout", c"color", c"accent", c"jointColor"] {
            out.set_text(key, &encoded(preset_text(self, item, key).unwrap_or("#808080")));
        }
        out.set_text(c"preset", &encoded(item.id));
    }

    fn new_settings(&self) -> json::Owned {
        let mut settings = json::Owned::empty_object();
        let mut out = settings.edit();
        out.set_text(c"kind", self.id);
        out.set_number(c"seed", 1.);
        out.set_text(c"resolution", c"1024");
        self.write_preset(&self.presets[0], out);
        settings
    }
}

fn first_option(options: &CStr) -> CString {
    let text = options.to_bytes();
    let end = text.iter().position(|&c| c == b'=').unwrap_or(text.len());
    CString::new(&text[..end]).unwrap_or_default()
}

fn option_exists(options: &CStr, id: &CStr) -> bool {
    !id.is_empty()
        && options.to_bytes().split(|&c| c == b'|').any(|part| {
            part.split(|&c| c == b'=').next() == Some(id.to_bytes())
        })
}

/// Rebuild stored settings from known names only, with every number in its
/// range. A damaged or oversized plan cannot add anything else.
fn clean(settings: PlanRef<'_>) -> Option<json::Owned> {
    let family = family(settings)?;
    let base = family.new_settings();
    let mut result = json::Owned::empty_object();
    let mut out = result.edit();
    out.set_text(c"kind", family.id);
    let preset = settings.text(c"preset");
    out.set_text(
        c"preset",
        family
            .preset(preset)
            .map_or(c"custom".to_owned(), |p| encoded(p.id))
            .as_c_str(),
    );
    let text = |key: &CStr, valid: bool| {
        let source = if valid { settings } else { base.view() };
        source.text(key).to_owned()
    };
    out.set_text(
        c"layout",
        &text(c"layout", option_exists(family.layouts, settings.text(c"layout"))),
    );
    for (key, _) in &COLORS {
        let color = settings.text(key).to_bytes();
        let valid = color.len() <= 7 && parse_color(color, false).is_some();
        out.set_text(key, &text(key, valid));
    }
    for p in family.params() {
        if p.kind == CHOICE {
            let known = option_exists(family.options(p.key), settings.text(p.key));
            out.set_text(p.key, &text(p.key, known));
            continue;
        }
        let value = settings.number(p.key, f64::NAN);
        let value = if value.is_finite() {
            value
        } else {
            base.view().num(p.key)
        };
        let value = if p.kind == INTEGER { value.round() } else { value };
        out.set_number(p.key, value.clamp(p.low, p.high));
    }
    Some(result)
}

/// Called whenever a material is stored or loaded.
pub(crate) fn sanitize(mut material: PlanEdit<'_>) {
    let settings = material.view().field(SETTINGS);
    if settings.is_null() {
        return;
    }
    match clean(settings) {
        Some(next) if !next.view().same_value(settings) => {
            material.replace(SETTINGS, next)
        }
        Some(_) => {}
        None => material.unset(SETTINGS),
    }
}

pub(crate) fn is_generated(material: PlanRef<'_>) -> bool {
    family(material.field(SETTINGS)).is_some()
}

fn rgb(settings: PlanRef<'_>, key: &CStr) -> patterns::Rgb {
    let c = parse_color(settings.text(key).to_bytes(), true).unwrap_or(0x808080);
    [16, 8, 0].map(|shift| ((c >> shift) & 255) as f32 / 255.)
}

/// Read clean settings into plain numbers for the painting threads.
fn recipe(settings: PlanRef<'_>) -> Option<Recipe> {
    let family = family(settings)?;
    let settings = clean(settings)?;
    let s = settings.view();
    let number = |key: &CStr| s.num(key) as f32;
    let part = |key: &CStr| number(key) / 100.;
    let layout = match s.text(c"layout").to_bytes() {
        b"random" => Layout::Random,
        b"staggered" => Layout::Staggered,
        b"herringbone" => Layout::Herringbone,
        b"chevron" => Layout::Chevron,
        b"parquet" => Layout::Parquet,
        b"running" => Layout::Running,
        b"stack" => Layout::Stack,
        b"flemish" => Layout::Flemish,
        b"english" => Layout::English,
        b"ashlar" => Layout::Ashlar,
        b"cobble" => Layout::Cobble,
        b"flagstone" => Layout::Flagstone,
        b"ledge" => Layout::Ledge,
        b"offset" => Layout::Offset,
        b"hexagon" => Layout::Hexagon,
        b"basketweave" => Layout::Basketweave,
        b"penny" => Layout::Penny,
        b"subway" => Layout::Subway,
        b"checker" => Layout::Checker,
        _ => Layout::Grid,
    };
    let (mut length, mut width) = (number(c"length"), number(c"width"));
    // A unit is never thinner than its length allows, so a repeat always
    // holds a bounded number of units.
    width = width.max(length / 60.);
    if matches!(
        layout,
        Layout::Herringbone | Layout::Chevron | Layout::Parquet | Layout::Basketweave
    ) {
        length = length.max(width);
    }
    length = length.max(width / 24.);
    let small = length.min(width);
    Some(Recipe {
        kind: family.kind,
        layout,
        body: match s.text(c"body").to_bytes() {
            b"marble" => Body::Marble,
            b"terrazzo" => Body::Terrazzo,
            b"stone" => Body::Stone,
            _ => Body::Plain,
        },
        length,
        width,
        offset: part(c"offset"),
        joint: number(c"joint").min(small),
        bevel: number(c"bevel").min(small * 0.4),
        depth: if family.kind == Kind::Wood {
            1.
        } else {
            part(c"depth")
        },
        color: rgb(s, c"color"),
        accent: rgb(s, c"accent"),
        joint_color: rgb(s, c"jointColor"),
        variation: part(c"variation"),
        wear: part(c"wear"),
        rough: part(c"rough"),
        scale: part(c"scale").max(0.25),
        grain: part(c"grain"),
        across: s.is(c"direction", c"across"),
        knots: part(c"knots"),
        pores: part(c"pores"),
        bloom: part(c"bloom"),
        moss: part(c"moss"),
        vein: part(c"vein"),
        chips: part(c"chips"),
        seed: number(c"seed") as u32,
    })
}

/// Which fields the chosen layout and body use.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Unused {
    offset: bool,
    length: bool,
    joint_depth: bool,
    vein: bool,
}

impl Unused {
    pub(crate) fn read(material: PlanRef<'_>) -> Self {
        let s = material.field(SETTINGS);
        if s.is_null() {
            return Self::default();
        }
        let layout = s.text(c"layout").to_bytes();
        Self {
            offset: !matches!(layout, b"staggered" | b"running" | b"offset"),
            length: matches!(layout, b"hexagon" | b"penny"),
            joint_depth: s.num(c"joint") <= 0.,
            vein: s.is(c"body", c"plain"),
        }
    }

    pub(crate) fn covers(self, key: &CStr) -> bool {
        match key.to_bytes() {
            b"generator.offset" => self.offset,
            b"generator.length" => self.length,
            b"generator.depth" | b"generator.jointColor" => self.joint_depth,
            b"generator.vein" => self.vein,
            _ => false,
        }
    }
}

struct Painted {
    width: i32,
    height: i32,
    colors: Vec<u32>,
    relief: Vec<u8>,
}

fn paint(surface: &Surface, side: i32, limit: i32) -> Painted {
    let (width, height) = surface.pixels(side, limit);
    let n = width as usize * height as usize;
    let (mut colors, mut relief) = (vec![0; n], vec![0; n]);
    surface.paint(width as usize, &mut colors, &mut relief);
    Painted {
        width,
        height,
        colors,
        relief,
    }
}

/// Draw the material straight from its settings, for a live preview or a
/// plan whose stored picture is missing.
pub(crate) fn texture(material: PlanRef<'_>, pixels: i32, tint: u32) -> Option<TextureImage> {
    let surface = Surface::new(recipe(material.field(SETTINGS))?);
    let (w, h) = if material.text(c"texture") == DRAFT_TEXTURE {
        surface.pixels(512, 1024)
    } else {
        surface.pixels(pixels, pixels)
    };
    let mut image = TextureImage::sized(w, h)?;
    let (colors, relief) = image.buffers();
    surface.paint(w as usize, colors, relief?);
    if tint & 0xffffff != 0xffffff {
        for color in colors {
            *color = (*color & 0xff000000) | rgb_times(*color, tint);
        }
    }
    Some(image)
}

/// The line pattern of the layout, for elevations and line drawings.
/// Returns the pattern type, unit size, row offset and turn in degrees.
pub(crate) fn line_pattern(material: PlanRef<'_>) -> Option<(&'static CStr, V, f64)> {
    let r = recipe(material.field(SETTINGS))?;
    let surface = Surface::new(r);
    let (l, w) = (f64::from(r.length + r.joint), f64::from(r.width + r.joint));
    let (kind, mut size, offset) = match r.layout {
        Layout::Random => (c"grid-offset", v(l, w), 0.37),
        Layout::Staggered | Layout::Offset | Layout::Running => {
            (c"grid-offset", v(l, w), f64::from(r.offset))
        }
        Layout::Flemish | Layout::English | Layout::Subway => (c"brick", v(l, w), 0.5),
        Layout::Herringbone | Layout::Chevron => (c"herringbone", v(l, w), 0.),
        Layout::Stack => (c"grid", v(l, w), 0.),
        Layout::Ashlar | Layout::Ledge => (c"grid-offset", v(l, w), 0.37),
        Layout::Cobble | Layout::Flagstone => (c"stone", v(l, l), 0.),
        Layout::Hexagon | Layout::Penny => (c"tile", v(w, w * 0.75f64.sqrt()), 0.),
        Layout::Parquet | Layout::Basketweave => {
            let block = (l / w).round().max(1.) * w;
            (c"tile", v(block, block), 0.)
        }
        Layout::Grid | Layout::Checker => (c"tile", v(l, w), 0.),
    };
    // Follow a repeat that was resized in Define Material.
    let tile = material.field(c"tile");
    if tile.count() == 2 {
        let scale = v(
            tile.at(0).scalar_number() / f64::from(surface.width),
            tile.at(1).scalar_number() / f64::from(surface.height),
        );
        if scale.x.is_finite() && scale.y.is_finite() && scale.x > 0. && scale.y > 0. {
            size = v(size.x * scale.x, size.y * scale.y);
        }
    }
    Some((kind, size, offset))
}

/// Bring the ordinary material fields in line with the generator settings.
fn follow_settings(mut work: PlanEdit<'_>) {
    let settings = work.view().field(SETTINGS);
    let Some(recipe) = recipe(settings) else {
        return;
    };
    let surface = Surface::new(recipe);
    let gloss = settings.num(c"gloss") / 100.;
    let relief = settings.num(c"relief");
    let color = settings.text(c"color").to_owned();
    work.set_text(c"texture", DRAFT_TEXTURE);
    work.unset(c"textureParams");
    work.set_text(c"color", &color);
    work.set_text(c"tint", c"#ffffff");
    work.set_number(c"roughness", ((0.96 - 0.9 * gloss) * 1000.).round() / 1000.);
    work.set_number(c"metalness", 0.);
    work.set_number(c"bump", relief);
    work.set_numbers(
        c"tile",
        &[f64::from(surface.width), f64::from(surface.height)],
    );
}

fn auto_name(name: &CStr) -> bool {
    name.is_empty()
        || name == c"Custom Material"
        || FAMILIES
            .iter()
            .flat_map(|f| f.presets)
            .any(|p| p.label.as_bytes() == name.to_bytes())
}

/// Load a newly chosen preset, or note that the settings left it.
fn follow_edits(mut work: PlanEdit<'_>, shuffle: bool) {
    let Some(family) = family(work.view().field(SETTINGS)) else {
        return;
    };
    if shuffle {
        let seed = work.view().field(SETTINGS).num(c"seed") as u32;
        let next = seed.wrapping_mul(7_919).wrapping_add(4_517) % 999_999 + 1;
        work.field(SETTINGS).set_number(c"seed", f64::from(next));
    }
    let chosen = work.view().field(SETTINGS).text(c"preset").to_owned();
    if let Some(item) = family.preset(&chosen) {
        if work.view().field(c"_edit").text(c"preset") != chosen.as_c_str() {
            family.write_preset(item, work.field(SETTINGS));
            if auto_name(work.view().text(c"name")) {
                work.set_text(c"name", &encoded(item.label));
            }
        } else {
            let mut plain = json::Owned::empty_object();
            family.write_preset(item, plain.edit());
            let now = work.view().field(SETTINGS);
            let changed = plain.view().children().any(|part| {
                part.key().is_some_and(|key| {
                    let value = now.field(key);
                    (value.scalar_number() - part.scalar_number()).abs() > 1e-6
                        || !value
                            .as_text()
                            .to_bytes()
                            .eq_ignore_ascii_case(part.as_text().to_bytes())
                })
            });
            if changed {
                work.field(SETTINGS).set_text(c"preset", c"custom");
            }
        }
    }
    let now = work.view().field(SETTINGS).text(c"preset").to_owned();
    work.field(c"_edit").set_text(c"preset", &now);
    follow_settings(work);
}

/// Paint at the chosen size and hold the compressed picture in the draft.
fn finish_picture(mut work: PlanEdit<'_>) -> bool {
    follow_settings(work.reborrow());
    sanitize(work.reborrow());
    let settings = work.view().field(SETTINGS);
    let Some(recipe) = recipe(settings) else {
        return false;
    };
    let side = settings
        .text(c"resolution")
        .to_str()
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1024);
    let image = paint(&Surface::new(recipe), side, 2048);
    let mut picture = json::Owned::empty_object();
    crate::materials::fresh_id(picture.edit(), c"tx");
    picture.edit().set_text(c"name", work.view().text(c"name"));
    picture.edit().set_flag(c"generated", true);
    if !crate::textures::jpeg_pixels(picture.edit(), &image.colors, image.width, image.height) {
        return false;
    }
    let Some(relief) = encode_relief(&image) else {
        return false;
    };
    picture.edit().set_text(c"reliefUrl", &relief);

    let mut sum = [0u64; 3];
    for c in &image.colors {
        for (total, shift) in sum.iter_mut().zip([16, 8, 0]) {
            *total += u64::from((c >> shift) & 255);
        }
    }
    let [r, g, b] = sum.map(|c| c / image.colors.len() as u64);
    let color = encoded(&format!("#{r:02x}{g:02x}{b:02x}"));
    work.set_text(c"color", &color);
    work.set_text(c"imageColor", &color);
    let key = bounded_label(&[c"asset:", picture.view().id()], 255);
    work.set_text(c"texture", &key);
    work.field(c"_edit").replace(c"photo", picture);
    true
}

/// Relief needs less detail than color. Average it down to a small image.
fn encode_relief(image: &Painted) -> Option<CString> {
    let by = (image.width.max(image.height) as usize).div_ceil(RELIEF_SIDE as usize);
    let (w, h) = (image.width as usize, image.height as usize);
    let (cols, rows) = ((w / by).max(1), (h / by).max(1));
    let mut gray = Vec::with_capacity(cols * rows);
    for j in 0..rows {
        for i in 0..cols {
            let (x0, x1) = (i * w / cols, ((i + 1) * w / cols).max(i * w / cols + 1));
            let (y0, y1) = (j * h / rows, ((j + 1) * h / rows).max(j * h / rows + 1));
            let sum: usize = (y0..y1)
                .flat_map(|y| image.relief[y * w + x0..y * w + x1].iter())
                .map(|&z| usize::from(z))
                .sum();
            let z = (sum / ((x1 - x0) * (y1 - y0))) as u32;
            gray.push(0xff000000 | z * 0x010101);
        }
    }
    let mut holder = json::Owned::empty_object();
    if !crate::textures::jpeg_pixels(holder.edit(), &gray, cols as i32, rows as i32) {
        return None;
    }
    Some(holder.view().text(c"dataUrl").to_owned())
}

/// What to do with the finished material besides keeping it in the plan.
struct Use {
    target: CString,
    catalog: bool,
}

struct Session {
    work: RefCell<json::Owned>,
    revision: FinishRevision,
}

fn summary(work: PlanRef<'_>) -> Vec<u16> {
    let settings = work.field(SETTINGS);
    let Some(recipe) = recipe(settings) else {
        return vec![0];
    };
    let surface = Surface::new(recipe);
    let side = settings
        .text(c"resolution")
        .to_str()
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1024);
    let (w, h) = surface.pixels(side, 2048);
    let metric = unsafe { PlanRef::from_raw(plan()) }
        .settings()
        .field(c"unitDisplay")
        .text(c"units")
        .to_bytes();
    let (scale, unit) = if matches!(metric, b"mm" | b"cm" | b"m") {
        (25.4, "mm")
    } else {
        (1., "in")
    };
    wide(&format!(
        "Repeats every {:.1} x {:.1} {unit}. Image {w} x {h}.",
        surface.width * scale,
        surface.height * scale
    ))
}

unsafe extern "C" fn generator_changed(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<Session>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    let Some(shuffle) = ui.edit(|changes| changes.view().flag(c"_shuffle")) else {
        return;
    };
    let text = {
        let Ok(mut work) = state.work.try_borrow_mut() else {
            return;
        };
        follow_edits(work.edit(), shuffle);
        summary(work.view())
    };
    ui.hint(&text);
}

fn generator_fields(family: &Family, targets: Option<json::Owned>) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let path = |key: &CStr| bounded_label(&[c"generator.", key], 127);
    let general = wide("General");
    let mut presets = String::from("custom=Custom");
    for p in family.presets {
        presets.push_str(&format!("|{}={}", p.id, p.label));
    }
    fields
        .add(&general, &path(c"preset"), wide_str!("Preset"), CHOICE)
        .options(&encoded(&presets));
    fields.add(&general, c"name", wide_str!("Name"), LABEL);
    fields
        .add(&general, &path(c"layout"), wide_str!("Layout"), CHOICE)
        .options(family.layouts);
    for (key, label) in &COLORS {
        fields.add(&general, &path(key), &wide(label), HEX_COLOR);
    }
    let mut add = |p: &Param, fields: &mut InspectorFields| {
        let label = match (family.mark, p.key.to_bytes()) {
            ('w', b"length") => "Board length",
            ('w', b"width") => "Board width",
            ('w', b"joint") => "Gap between boards",
            ('m', b"length") => "Brick or stone length",
            ('m', b"width") => "Brick or stone height",
            ('m', b"joint") => "Mortar joint width",
            ('t', b"length") => "Tile length",
            ('t', b"width") => "Tile width",
            ('t', b"joint") => "Grout width",
            ('t', b"gloss") => "Glaze (%)",
            _ => p.label,
        };
        let field = fields.add(&wide(p.page), &path(p.key), &wide(label), p.kind);
        if p.kind == CHOICE {
            field.options(family.options(p.key));
        } else {
            field.range(p.initial, p.low, p.high);
        }
    };
    let (first, rest): (Vec<_>, Vec<_>) = family.params().partition(|p| p.page == "General");
    for p in first {
        add(p, &mut fields);
    }
    fields
        .add(&general, c"_shuffle", wide_str!("New pattern"), ACTION_FIELD)
        .options(c"Shuffle");
    for p in rest {
        add(p, &mut fields);
    }
    if let Some(targets) = targets {
        let page = wide("Output");
        fields
            .add(&page, c"_edit.use", wide_str!("After OK"), CHOICE)
            .items(targets);
        fields.add(
            &page,
            c"_edit.catalog",
            wide_str!("Also save to User Catalog"),
            CHECK_BOX,
        );
    }
    fields
}

/// # Safety
/// Run on the editor thread with a live document. The draft must be private.
/// The result still has to be stored by the caller, after its own checks.
unsafe fn edit_draft(
    owner: *mut c_void,
    mut draft: json::Owned,
    targets: Option<json::Owned>,
) -> Option<(PendingFinish, Use)> {
    let revision = unsafe { FinishRevision::capture() }?;
    sanitize(draft.edit());
    let family = family(draft.view().field(SETTINGS))?;
    start_finish(
        unsafe { PlanRef::from_raw(scene_library().data) },
        draft.edit(),
    );
    let preset = draft.view().field(SETTINGS).text(c"preset").to_owned();
    draft.edit().field(c"_edit").set_text(c"preset", &preset);
    if let Some(first) = targets.as_ref().map(|rows| rows.view().at(0).id()) {
        draft.edit().field(c"_edit").set_text(c"use", first);
    }
    follow_settings(draft.edit());
    let mut fields = generator_fields(family, targets);
    let state = Rc::new(Session {
        work: RefCell::new(draft),
        revision,
    });
    let context = InspectorContext::register(state.clone())?;
    let target = state.work.borrow_mut().as_mut_ptr();
    let title = wide(&format!(
        "Material Generator: {}",
        family.label.to_string_lossy()
    ));
    // SAFETY: the session keeps the private draft allocated until this
    // synchronous call ends. The callback and the inspector take turns.
    let ok = unsafe {
        fields.inspect_live(
            &title,
            target,
            Inspector {
                owner,
                material: true,
                context: context.token(),
                on_edit: Some(generator_changed),
                ..Default::default()
            },
        )
    };
    std::mem::drop(context);
    let state = Rc::try_unwrap(state).ok()?;
    if !ok || !unsafe { state.revision.current() } {
        return None;
    }
    let mut work = state.work.into_inner();
    let edit = work.view().field(c"_edit");
    let choice = Use {
        target: edit.text(c"use").to_owned(),
        catalog: edit.flag(c"catalog"),
    };
    let painted = {
        let _cursor = WaitCursor::enter();
        follow_edits(work.edit(), false);
        finish_picture(work.edit())
    };
    if !painted {
        unsafe {
            notice(wide_ptr!(
                "Could not make this texture. Choose a smaller image size and try again."
            ))
        };
        return None;
    }
    Some((PendingFinish::new(work), choice))
}

pub(crate) enum Editor {
    Cancel,
    Generator,
    Properties,
}

/// # Safety
/// Run on the editor thread. A null owner stands for the main window.
pub(crate) unsafe fn choose_editor(owner: *mut c_void) -> Editor {
    let rows = vec![
        ListChoice::new(
            c"Material Generator",
            c"Change the layout, sizes, colors and wear, then redraw the texture.",
            0,
            true,
        ),
        ListChoice::new(
            c"Material properties",
            c"Edit the finished material: tint, offset, pattern lines and finish.",
            1,
            true,
        ),
    ];
    let prompt = ChoicePrompt::new(
        wide_str!("Edit Generated Material"),
        rows,
        0,
        wide_str!("Edit..."),
    );
    match unsafe { prompt.show(owner) } {
        0 => Editor::Generator,
        1 => Editor::Properties,
        _ => Editor::Cancel,
    }
}

/// # Safety
/// The same rules as review_finish. The caller stores the result.
pub(crate) unsafe fn edit_generated(
    owner: *mut c_void,
    draft: json::Owned,
) -> Option<PendingFinish> {
    unsafe { edit_draft(owner, draft, None) }.map(|(finish, _)| finish)
}

/// The finish slots of a selected object that take a whole material.
fn surface_slots(drawing: PlanRef<'_>, item: PlanRef<'_>) -> Vec<(&'static CStr, &'static str)> {
    let within = |group: &CStr| !drawing.field(group).resolve_child(item.as_ptr().cast_mut()).is_null();
    if within(c"walls") {
        if matches!(
            item.text(c"kind").to_bytes(),
            b"divider" | b"railing" | b"deck-railing"
        ) {
            return Vec::new();
        }
        return vec![
            (c"both", "Selected walls, both sides"),
            (c"left", "Selected walls, left side"),
            (c"right", "Selected walls, right side"),
        ];
    }
    if within(c"roomTags") {
        return vec![
            (c"floor", "Selected rooms, floor"),
            (c"ceiling", "Selected rooms, ceiling"),
        ];
    }
    for (group, slot, label) in [
        (c"roofPlanes", c"surface", "Selected roof planes"),
        (c"slabs", c"surface", "Selected slabs"),
        (c"paved", c"surface", "Selected paving"),
        (c"wallRegions", c"face", "Selected wall regions"),
        (c"countertops", c"countertop", "Selected countertops"),
        (c"backsplashes", c"backsplash", "Selected backsplashes"),
    ] {
        if within(group) {
            return vec![(slot, label)];
        }
    }
    Vec::new()
}

/// Copy the IDs of everything selected, so no address outlives a dialog.
unsafe fn selection() -> Vec<(CString, Vec<(&'static CStr, &'static str)>)> {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    (0..selection_count())
        .filter_map(|i| {
            let item = unsafe { PlanRef::from_raw(selected_at(i)) };
            let slots = surface_slots(drawing, item);
            (!slots.is_empty() && !item.id().is_empty()).then(|| (item.id().to_owned(), slots))
        })
        .collect()
}

fn apply_to(
    mut drawing: PlanEdit<'_>,
    owners: &[(CString, Vec<(&'static CStr, &'static str)>)],
    slot: &CStr,
    name: &CStr,
) {
    for (owner, slots) in owners {
        if !slots.iter().any(|(s, _)| *s == slot) {
            continue;
        }
        let both = [c"left", c"right"];
        let single = [slot];
        let targets: &[&CStr] = if slot == c"both" { &both } else { &single };
        for slot in targets {
            // A wall face shared by several rooms can have a finish for
            // each room. The whole side was chosen, so replace them all.
            if matches!(slot.to_bytes(), b"left" | b"right") {
                let prefix = bounded_label(&[owner, c":", slot, c"@"], 767);
                drawing
                    .field(c"materials")
                    .retain_fields(|key| !key.to_bytes().starts_with(prefix.to_bytes()));
            }
            if let Some(key) = crate::materials::paint_key(owner, slot) {
                crate::materials::set_surface(drawing.reborrow(), &key, Some(name));
            }
        }
    }
}

fn use_choices(owners: &[(CString, Vec<(&'static CStr, &'static str)>)]) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    let mut seen: Vec<&CStr> = Vec::new();
    for (slot, label) in owners.iter().flat_map(|(_, slots)| slots) {
        if !seen.contains(slot) {
            seen.push(slot);
            rows.edit()
                .append_owned(named_choice(slot, &encoded(label)));
        }
    }
    rows.edit()
        .append_owned(named_choice(c"paint", c"Paint with this material"));
    rows.edit()
        .append_owned(named_choice(c"keep", c"Keep it in the plan only"));
    rows
}

fn new_material(library: PlanRef<'_>, family: &Family) -> json::Owned {
    let mut draft = draft_finish(library, PlanRef::empty(), true);
    let mut edit = draft.edit();
    edit.set_text(c"name", &encoded(family.presets[0].label));
    edit.set_text(c"category", family.label);
    edit.replace(SETTINGS, family.new_settings());
    draft
}

/// List the generators, then every generated material that can be reopened.
fn start_choices(
    sources: FinishSources<'_>,
    current: &CStr,
) -> (Vec<ListChoice>, Vec<CString>, i32) {
    let mut rows: Vec<_> = FAMILIES
        .iter()
        .enumerate()
        .map(|(i, f)| ListChoice::new(f.label, f.hint, i as i32, true))
        .collect();
    let mut keys: Vec<CString> = Vec::new();
    let mut start = 0;
    for (list, place) in [
        (sources.drawing, c"In this plan"),
        (sources.catalog, c"In the User Catalog"),
    ] {
        for item in list.field(c"customMaterials").children() {
            if keys.len() >= LISTED {
                break;
            }
            let Some(family) = family(item.field(SETTINGS)) else {
                continue;
            };
            if keys.iter().any(|key| key.as_c_str() == item.id()) {
                continue;
            }
            let index = (FAMILIES.len() + keys.len()) as i32;
            if item.id() == current {
                start = index;
            }
            let title = bounded_label(&[c"Edit: ", item.text(c"name")], 255);
            let hint = bounded_label(&[family.label, c". ", place], 255);
            rows.push(ListChoice::new(&title, &hint, index, true));
            keys.push(item.id().to_owned());
        }
    }
    (rows, keys, start)
}

pub(crate) unsafe fn show() {
    if !on_editor_thread() || visiting_specs() || plan().is_null() {
        return;
    }
    let _guard = EditorGuard::enter();
    let Some(revision) = (unsafe { FinishRevision::capture() }) else {
        return;
    };
    let current = unsafe { PlanRef::from_raw(paint_current()) }.id().to_owned();
    let (rows, keys, start) =
        unsafe { crate::materials::with_finish_sources(|s| start_choices(s, &current)) };
    let prompt = ChoicePrompt::new(
        wide_str!("Material Generator"),
        rows,
        start,
        wide_str!("Continue"),
    );
    let choice = unsafe { prompt.show(null_mut()) };
    let Ok(choice) = usize::try_from(choice) else {
        return;
    };
    if !unsafe { revision.current() } {
        return;
    }
    let owners = unsafe { selection() };
    let draft = unsafe {
        crate::materials::with_finish_sources(|sources| {
            if let Some(family) = FAMILIES.get(choice) {
                return Some((new_material(sources.library, family), None));
            }
            let item = sources.material(keys.get(choice - FAMILIES.len())?);
            if item.is_null() {
                return None;
            }
            // A catalog material keeps its key, so it joins the plan first.
            let source = item
                .id()
                .to_bytes()
                .starts_with(b"user:")
                .then(|| item.duplicate())
                .flatten();
            Some((draft_finish(sources.library, item, true), source))
        })
    };
    let Some((draft, source)) = draft else {
        return;
    };
    let result = unsafe { edit_draft(null_mut(), draft, Some(use_choices(&owners))) };
    let Some((pending, choice)) = result else {
        return;
    };
    let Some(draft) = (unsafe { pending.accept_in_plan() }) else {
        return;
    };
    let key = unsafe {
        store_definition(
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(app().catalog.get()),
            source,
            draft,
        )
    };
    let Some(key) = key else {
        unsafe { publish_edit(false) };
        return;
    };
    let mark = DrawingMark::capture();
    if !matches!(choice.target.to_bytes(), b"paint" | b"keep" | b"") {
        apply_to(
            unsafe { PlanEdit::from_raw(plan()) },
            &owners,
            &choice.target,
            &key,
        );
    }
    unsafe { publish_edit(true) };
    if !mark.is_some_and(DrawingMark::current) && !mark.is_some_and(DrawingMark::same_drawing) {
        return;
    }
    if choice.catalog && !unsafe { commit_material_catalog(&key, c"Generated") } {
        unsafe {
            notice(wide_ptr!(
                "The material is in the plan, but the User Catalog could not be saved. Check its location and 16 MiB limit."
            ))
        };
    }
    if choice.target.as_c_str() == c"paint" {
        unsafe { crate::painter::select_paint(Some(key.clone())) };
    }
    unsafe { refresh() };
}

#[cfg(test)]
mod tests;
