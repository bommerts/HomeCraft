use crate::*;
use std::ffi::{CStr, CString};
fn age(years: f64) -> f64 {
    return (if (fpclassify(2, 1, -1i32, -2i32, 0, years as f64) <= 0) {
        clamp(round(years), 0.0f64, 20.0f64)
    } else {
        5.0f64
    });
}

struct Growth {
    years: f64,
    start: V,
    mature: V,
}

impl Growth {
    fn read(species: PlanRef<'_>) -> Self {
        let initial = species.field(c"start");
        Self {
            years: species.num(c"years"),
            start: v(initial.num(c"spread"), initial.num(c"height")),
            mature: v(species.num(c"spread"), species.num(c"height")),
        }
    }

    fn at(&self, years: f64) -> V {
        let fraction = if years <= 0. {
            0.
        } else if self.years <= 0. {
            1.
        } else {
            (1. - exp(-2.5 * fmin(years / self.years, 1.))) / (1. - exp(-2.5))
        };
        add(self.start, mul(sub(self.mature, self.start), fraction))
    }
}

fn resize_plant(mut plant: PlanEdit<'_>, species: PlanRef<'_>, years: f64) {
    if plant.view().is_null() || species.is_null() {
        return;
    }
    let years = age(years);
    let prior = plant
        .ensure_object(c"props")
        .view()
        .field(c"age")
        .as_number(f64::NAN);
    let growth = Growth::read(species);
    let before = growth.at(if prior.is_finite() { prior } else { years });
    let after = growth.at(years);
    for (key, old, size) in [
        (c"width", before.x, after.x),
        (c"depth", before.x, after.x),
        (c"height", before.y, after.y),
    ] {
        let ratio = if prior.is_finite() {
            plant.view().number(key, old) / fmax(1e-6, old)
        } else {
            1.
        };
        plant.set_number(key, fmax(1., round(size * clamp(ratio, 0.2, 5.))));
    }
    plant.field(c"props").set_number(c"age", years);
}

/// # Safety
/// The object must be editable and distinct from the catalog species.
#[no_mangle]
pub unsafe extern "C" fn plant_grow(o: *mut Json, sp: *mut Json, years: f64) {
    resize_plant(
        unsafe { PlanEdit::from_raw(o) },
        unsafe { PlanRef::from_raw(sp) },
        years,
    )
}

#[derive(Clone, Copy)]
pub(crate) struct PlantDefaults {
    years: f64,
    image: bool,
}

impl PlantDefaults {
    pub(crate) fn read(plan: PlanRef<'_>) -> Self {
        Self {
            years: plan.number(c"plantGrowthYears", 5.),
            image: plan.is(c"plantRender", c"image"),
        }
    }

    pub(crate) fn apply(self, mut plant: PlanEdit<'_>, species: PlanRef<'_>) {
        if species.is_null() || plant.view().is_null() {
            return;
        }
        let mut props = plant.ensure_object(c"props");
        let prior = props.view().field(c"age");
        if prior.kind() == NUMBER {
            let years = prior.scalar_number();
            if years != age(years) {
                props.set_number(c"age", age(years));
            }
            return;
        }
        resize_plant(plant.reborrow(), species, self.years);
        plant.set_number(c"elevation", 0.);
        let mut props = plant.field(c"props");
        if self.image && !props.view().has(c"render") {
            props.set_text(c"render", c"image");
        }
    }
}

/// # Safety
/// The settings are readable and the object editable after they are
/// copied. Its catalog species must be separate and readable.
#[no_mangle]
pub unsafe extern "C" fn plant_initial(p: *mut Json, o: *mut Json, sp: *mut Json) {
    let defaults = PlantDefaults::read(unsafe { PlanRef::from_raw(p) });
    defaults.apply(unsafe { PlanEdit::from_raw(o) }, unsafe {
        PlanRef::from_raw(sp)
    });
}

pub(crate) fn repair_plants(lib: PlanRef<'_>, mut plan: PlanEdit<'_>) {
    let defaults = PlantDefaults::read(plan.view());
    let items = lib.field(c"items");
    let mut objects = plan.field(c"objects");
    for i in 0..objects.view().count() {
        let row = objects.at(i);
        let key = row.view().text(c"catalogId");
        if key.to_bytes().starts_with(b"plant-") {
            let species = items.field(key).field(c"plant");
            defaults.apply(row, species);
        }
    }
}

/// # Safety
/// The editable drawing and active scene library are separate live trees.
#[no_mangle]
pub unsafe extern "C" fn normalize_plants(p: *mut Json) {
    repair_plants(unsafe { PlanRef::from_raw(scene_library().data) }, unsafe {
        PlanEdit::from_raw(p)
    })
}

fn species_price(sp: PlanRef<'_>) -> f64 {
    match sp.text(c"type").to_bytes() {
        b"deciduous-tree" => 250.,
        b"evergreen-tree" => 220.,
        b"palm" => 400.,
        b"shrub" => 45.,
        b"perennial" => 15.,
        b"grass" => 20.,
        _ => 8.,
    }
}

#[no_mangle]
pub unsafe extern "C" fn plant_price(sp: *mut Json) -> f64 {
    species_price(unsafe { PlanRef::from_raw(sp) })
}

fn matches_traits(values: PlanRef<'_>, options: PlanRef<'_>, all: bool) -> bool {
    let mut requested = false;
    for name in options
        .children()
        .filter_map(|item| item.key())
        .filter(|k| options.flag(k))
    {
        requested = true;
        let found = name == values.as_text() || values.children().any(|v| name == v.as_text());
        if all != found {
            return found;
        }
    }
    all || !requested
}

fn zone_of(sp: PlanRef<'_>, index: i32) -> f64 {
    sp.field(c"zones").at(index).scalar_number()
}

pub(crate) fn matches_plant(sp: PlanRef<'_>, filter: PlanRef<'_>) -> bool {
    if sp.is_null() {
        return false;
    }
    let lo = filter.num(c"zoneFrom");
    let hi = filter.num(c"zoneTo");
    let h = sp.num(c"height");
    let max = filter.num(c"heightTo");
    let water = filter.text(c"water");
    if (lo != 0. && zone_of(sp, 0) > lo)
        || (hi != 0. && zone_of(sp, 1) < hi)
        || h < filter.num(c"heightFrom")
        || (max > 0. && h > max)
        || (filter.flag(c"evergreen") && !sp.flag(c"evergreen"))
        || (!water.is_empty() && water != c"any" && !sp.is(c"water", water))
    {
        return false;
    }
    let search = filter.text(c"query");
    if !search.is_empty() {
        let title = bounded_label(
            &[
                sp.text(c"name"),
                c" ",
                sp.text(c"botanical"),
                c" ",
                sp.text(c"description"),
            ],
            1535,
        );
        let mut value = [0; 1536];
        let mut query = [0; 1024];
        write_wide(&mut value, &title);
        write_wide(&mut query, search);
        let mut term = wide_content(&query);
        while term.first().copied().is_some_and(wide_space) {
            term = &term[1..];
        }
        while term.last().copied().is_some_and(wide_space) {
            term = &term[..term.len() - 1];
        }
        if !SearchLocale::Invariant.contains(&value, term) {
            return false;
        }
    }
    [
        (c"type", c"types"),
        (c"sun", c"sun"),
        (c"flowerColors", c"flower"),
        (c"leafColor", c"leaves"),
        (c"blooms", c"bloom"),
        (c"traits", c"traits"),
    ]
    .into_iter()
    .all(|(key, group)| matches_traits(sp.field(key), filter.field(group), group == c"traits"))
}

/// # Safety
/// Both input nodes must be null or remain readable during the search.
#[no_mangle]
pub unsafe extern "C" fn plant_matches(sp: *mut Json, filter: *mut Json) -> bool {
    unsafe { matches_plant(PlanRef::from_raw(sp), PlanRef::from_raw(filter)) }
}

thread_local! {
    static PLANT_SEARCH: std::cell::RefCell<Option<json::Owned>> = const {std::cell::RefCell::new(None)};
}

#[no_mangle]
pub extern "C" fn reset_plant_search() {
    PLANT_SEARCH.take();
}

fn criteria() -> *mut Json {
    PLANT_SEARCH.with_borrow_mut(|slot| {
        slot.get_or_insert_with(json::Owned::empty_object)
            .as_mut_ptr()
    })
}

fn plant_measure(inches: f64, unit: i32) -> String {
    if unit >= MM {
        let mut metric = format!("{:.1} m", round(inches * 0.254) / 10.);
        metric.truncate(63);
        metric
    } else {
        let size = measurement_text(round(inches / 6.) * 6., FEET, 8, -1);
        size.strip_suffix(" 0\"").unwrap_or(&size).to_owned()
    }
}

/// # Safety
/// The output is null or writable for the 64-byte plant label.
#[no_mangle]
pub unsafe extern "C" fn format_plant_size(out: *mut i8, inches: f64, u: i32) {
    if !out.is_null() {
        // SAFETY: the formatted text uses at most 63 ASCII bytes.
        unsafe { write_label(out, &plant_measure(inches, u)) }
    }
}

fn light_name(s: &CStr) -> &'static CStr {
    match s.to_bytes() {
        b"full" => c"Full sun",
        b"part" => c"Part shade",
        _ => c"Shade",
    }
}

fn plant_list<'a>(limit: usize, names: impl Iterator<Item = &'a CStr>) -> CString {
    let mut bytes = Vec::new();
    let room = limit.saturating_sub(1);
    for name in names {
        if bytes.len() == room {
            break;
        }
        if !bytes.is_empty() {
            bytes.extend(b", ".iter().take(room - bytes.len()));
        }
        bytes.extend(name.to_bytes().iter().take(room - bytes.len()));
    }
    CString::new(bytes).unwrap_or_default()
}

/// Text shared by the chooser and the plant inspector. All labels are
/// independent of the catalog and use the original display limits.
struct PlantText {
    kind: CString,
    zones: CString,
    sun: CString,
    height: String,
    spread: String,
    bloom: CString,
    years: String,
}

impl PlantText {
    fn new(lib: PlanRef<'_>, sp: PlanRef<'_>, units: i32) -> Self {
        let kind = lib.field(c"plantTypes").text(sp.text(c"type"));
        let zones = format!("{:.0} to {:.0}", zone_of(sp, 0), zone_of(sp, 1));
        let bloom = sp.field(c"bloom");
        Self {
            kind: joined_text(
                128,
                &[
                    kind,
                    if sp.flag(c"evergreen") {
                        c", evergreen"
                    } else {
                        c""
                    },
                ],
            ),
            zones: CString::new(zones).unwrap_or_default(),
            sun: plant_list(
                96,
                sp.field(c"sun").children().map(|a| light_name(a.as_text())),
            ),
            height: plant_measure(sp.num(c"height"), units),
            spread: plant_measure(sp.num(c"spread"), units),
            bloom: joined_text(
                192,
                &[
                    bloom.text(c"season"),
                    if !bloom.is_null() { c", " } else { c"" },
                    bloom.text(c"color"),
                ],
            ),
            years: format!("{:.0}", sp.num(c"years")),
        }
    }

    fn hint(&self, sp: PlanRef<'_>) -> CString {
        let sizes = CString::new(format!(
            " tall, {} wide in {} years.",
            self.spread, self.years
        ))
        .unwrap_or_default();
        let extra = if sp.has(c"bloom") {
            joined_text(192, &[c"   ", &self.bloom])
        } else {
            CString::default()
        };
        joined_text(
            1536,
            &[
                sp.text(c"name"),
                c" (",
                sp.text(c"botanical"),
                c")\r\n",
                &self.kind,
                c", zones ",
                &self.zones,
                c". ",
                &self.sun,
                c". ",
                sp.text(c"water"),
                c" water.\r\n",
                &CString::new(self.height.as_str()).unwrap_or_default(),
                &sizes,
                &extra,
                c"\r\n",
                sp.text(c"description"),
            ],
        )
    }
}

unsafe fn add_column(h: *mut c_void, list: *mut c_void, index: i32, title: *mut u16, width: i32) {
    let mut r: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: width,
        bottom: 0,
    };
    MapDialogRect(h, &raw mut r);
    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
        mask: (4 | 2) as u32,
        cx: r.right,
        pszText: title,
        ..Default::default()
    };
    (SendMessageW(list, (4096 + 97) as u32, index as u64, &raw mut col as i64) as i32);
}

unsafe fn add_option(h: *mut c_void, ctrl: i32, label: *mut u16) {
    SendDlgItemMessageW(h, ctrl, 323u32, 0u64, label as i64);
}

unsafe fn combo_selection(h: *mut c_void, ctrl: i32) -> i32 {
    return SendDlgItemMessageW(h, ctrl, 327u32, 0u64, 0i64) as i32;
}

unsafe fn set_option(h: *mut c_void, ctrl: i32, n: i32) {
    SendDlgItemMessageW(h, ctrl, 334u32, n as u64, 0i64);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Criterion {
    pub group: *mut i8,
    pub value: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PlantRow {
    pub item: *mut Json,
    pub image: i32,
    pub sort: [u16; 128],
}
impl Default for PlantRow {
    fn default() -> Self {
        Self {
            item: null_mut(),
            image: 0,
            sort: [0; 128],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PlantChooser {
    pub layout: DialogLayout,
    pub check: [Criterion; 64],
    pub n: i32,
    pub count0: i32,
    pub matches: i32,
    pub all: *mut PlantRow,
    pub rows: *mut PlantRow,
    pub selected: *mut Json,
    pub busy: bool,
    pub image: bool,
    pub preview: SpecPreview,
}
const WATER_CHOICES: [*mut i8; 4] = [
    c"any".as_ptr().cast_mut(),
    c"low".as_ptr().cast_mut(),
    c"medium".as_ptr().cast_mut(),
    c"high".as_ptr().cast_mut(),
];
unsafe fn add_filter(
    h: *mut c_void,
    d: *mut PlantChooser,
    group: *mut i8,
    key: *mut i8,
    label: *mut i8,
) {
    if ((*d).n >= ((size_of::<[Criterion; 64]>() / size_of::<Criterion>()) as i32)) {
        return;
    }
    let mut buf: [i8; 256] = [0; 256];
    let mut title: [u16; 256] = [0; 256];
    let name: *mut i8 = if strcmp(group, c"types".as_ptr().cast_mut()) == 0 {
        c"Type".as_ptr().cast_mut()
    } else {
        (if strcmp(group, c"sun".as_ptr().cast_mut()) == 0 {
            c"Sun".as_ptr().cast_mut()
        } else {
            (if strcmp(group, c"bloom".as_ptr().cast_mut()) == 0 {
                c"Bloom".as_ptr().cast_mut()
            } else {
                (if strcmp(group, c"leaves".as_ptr().cast_mut()) == 0 {
                    c"Leaves".as_ptr().cast_mut()
                } else {
                    (if strcmp(group, c"traits".as_ptr().cast_mut()) == 0 {
                        c"Trait".as_ptr().cast_mut()
                    } else {
                        (if strcmp(group, c"flower".as_ptr().cast_mut()) == 0 {
                            c"Flower".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    })
                })
            })
        })
    };
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        name,
        if (*name as i32) != 0 {
            c"  /  ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        if !label.is_null() { label } else { key },
    );
    write_wide(&mut title, fixed_cstr(&buf));
    let mut entry: tagLVITEMW = tagLVITEMW {
        mask: 1u32,
        iItem: (*d).n,
        pszText: &raw mut title as *mut u16,
        ..Default::default()
    };
    if (SendMessageW(
        GetDlgItem(h, 16),
        (4096 + 77) as u32,
        0u64,
        &raw mut entry as i64,
    ) as i32)
        >= 0
    {
        (*d).check[{
            let old = (*d).n;
            (*d).n += 1;
            old
        } as usize] = Criterion {
            group: group,
            value: key,
        };
    }
}

unsafe fn make_filters(h: *mut c_void, d: *mut PlantChooser) {
    let list: *mut c_void = GetDlgItem(h, 16);
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        (((4 | 32) | 65536) | 16384) as i64,
    ) as u32);
    add_column(h, list, 0, wide_ptr!("Search criteria"), 155);
    let types: *mut Json = get(scene_library().data, c"plantTypes".as_ptr().cast_mut());
    let traits: *mut Json = get(scene_library().data, c"plantTraits".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(types) {
            add_filter(
                h,
                d,
                c"types".as_ptr().cast_mut(),
                (*at(types, i)).key,
                str(at(types, i)),
            );
            i += 1;
        }
    }
    add_filter(
        h,
        d,
        c"".as_ptr().cast_mut(),
        c"evergreen".as_ptr().cast_mut(),
        c"Evergreen only".as_ptr().cast_mut(),
    );
    let mut suns: [*mut i8; 3] = [
        c"full".as_ptr().cast_mut(),
        c"part".as_ptr().cast_mut(),
        c"shade".as_ptr().cast_mut(),
    ];
    let mut times0: [*mut i8; 4] = [
        c"Winter".as_ptr().cast_mut(),
        c"Spring".as_ptr().cast_mut(),
        c"Summer".as_ptr().cast_mut(),
        c"Fall".as_ptr().cast_mut(),
    ];
    let mut colors: [*mut i8; 7] = [
        c"White".as_ptr().cast_mut(),
        c"Pink".as_ptr().cast_mut(),
        c"Red".as_ptr().cast_mut(),
        c"Purple".as_ptr().cast_mut(),
        c"Blue".as_ptr().cast_mut(),
        c"Yellow".as_ptr().cast_mut(),
        c"Orange".as_ptr().cast_mut(),
    ];
    let mut leaves: [*mut i8; 5] = [
        c"Green".as_ptr().cast_mut(),
        c"Dark green".as_ptr().cast_mut(),
        c"Light green".as_ptr().cast_mut(),
        c"Blue-green".as_ptr().cast_mut(),
        c"Red/purple".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"sun".as_ptr().cast_mut(),
                suns[i as usize],
                light_name(CStr::from_ptr(suns[i as usize]))
                    .as_ptr()
                    .cast_mut(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"bloom".as_ptr().cast_mut(),
                times0[i as usize],
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"flower".as_ptr().cast_mut(),
                colors[i as usize],
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            add_filter(
                h,
                d,
                c"leaves".as_ptr().cast_mut(),
                leaves[i as usize],
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(traits) {
            add_filter(
                h,
                d,
                c"traits".as_ptr().cast_mut(),
                str(at(traits, i)),
                null_mut::<i8>(),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let mut title: [u16; 32] = [0; 32];
                wide_source(&mut title, WATER_CHOICES[i as usize]);
                title[0] = towupper(title[0]);
                add_option(h, 11, &raw mut title as *mut u16);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i <= 13 {
            {
                let mut label: [u16; 24] = [0; 24];
                swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 24]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    i,
                );
                {
                    let mut j: i32 = 12;
                    while j <= 13 {
                        add_option(
                            h,
                            j,
                            if i != 0 {
                                (&raw mut label as *mut u16)
                            } else {
                                wide_ptr!("Any")
                            },
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut ft: [i32; 11] = [0, 1, 2, 4, 6, 10, 15, 20, 30, 50, 80];
    let mut m: [f64; 11] = [
        0.0f64, 0.3f64, 0.6f64, 1.0f64, 2.0f64, 3.0f64, 5.0f64, 8.0f64, 10.0f64, 15.0f64, 25.0f64,
    ];
    let metric: bool = units(plan()) >= MM;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 11]>() / size_of::<i32>()) as i32)) {
            {
                let mut label: [u16; 32] = [0; 32];
                if metric {
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%g m"),
                        m[i as usize],
                    );
                } else {
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d'"),
                        ft[i as usize],
                    );
                }
                {
                    let mut j: i32 = 14;
                    while j <= 15 {
                        add_option(
                            h,
                            j,
                            if i != 0 {
                                (&raw mut label as *mut u16)
                            } else {
                                wide_ptr!("Any")
                            },
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    add_option(h, 25, wide_ptr!("3D plant"));
    add_option(h, 25, wide_ptr!("Plant image"));
    SendDlgItemMessageW(h, 10, 197u32, 255u64, 0i64);
    SendDlgItemMessageW(
        h,
        10,
        (5376 + 1) as u32,
        0u64,
        wide_ptr!("Name or description") as i64,
    );
}

unsafe fn load_filters(h: *mut c_void, d: *mut PlantChooser) {
    (*d).busy = true;
    let f: *mut Json = criteria();
    let mut value: [u16; 256] = [0; 256];
    write_wide(&mut value, PlanRef::from_raw(f).text(c"query"));
    SetDlgItemTextW(h, 10, &raw mut value as *mut u16);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            if (is(f, c"water".as_ptr().cast_mut(), WATER_CHOICES[i as usize]) as i32) != 0
                || i == 0
            {
                set_option(h, 11, i);
            }
            i += 1;
        }
    }
    set_option(
        h,
        12,
        clamp(num(f, c"zoneFrom".as_ptr().cast_mut()), 0.0f64, 13.0f64) as i32,
    );
    set_option(
        h,
        13,
        clamp(num(f, c"zoneTo".as_ptr().cast_mut()), 0.0f64, 13.0f64) as i32,
    );
    set_option(h, 14, num(f, c"heightLow".as_ptr().cast_mut()) as i32);
    set_option(h, 15, num(f, c"heightHigh".as_ptr().cast_mut()) as i32);
    set_option(h, 25, if ((*d).image as i32) != 0 { 1 } else { 0 });
    CheckDlgButton(
        h,
        18,
        (if (flag(f, c"scientific".as_ptr().cast_mut()) as i32) != 0 {
            1
        } else {
            0
        }) as u32,
    );
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let c: Criterion = (*d).check[i as usize];
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if (flag(
                        if (*c.group as i32) != 0 {
                            get(f, c.group)
                        } else {
                            f
                        },
                        c.value,
                    ) as i32)
                        != 0
                    {
                        2
                    } else {
                        1
                    }) << 12) as u32);
                    SendMessageW(
                        GetDlgItem(h, 16),
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    (*d).busy = false;
}

unsafe fn read_filters(h: *mut c_void, d: *mut PlantChooser) {
    let f: *mut Json = criteria();
    let mut query: [u16; 256] = [0; 256];
    let mut buf: [i8; 1024] = [0; 1024];
    GetDlgItemTextW(
        h,
        10,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    WideCharToMultiByte(
        65001u32,
        0u32,
        &raw mut query as *mut u16,
        -1i32,
        &raw mut buf as *mut i8,
        (size_of::<[i8; 1024]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    );
    setstr(f, c"query".as_ptr().cast_mut(), &raw mut buf as *mut i8);
    let w: i32 = combo_selection(h, 11);
    setstr(
        f,
        c"water".as_ptr().cast_mut(),
        WATER_CHOICES[(if (w > 0 && w < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32))
        {
            w
        } else {
            0
        }) as usize],
    );
    setnum(
        f,
        c"zoneFrom".as_ptr().cast_mut(),
        combo_selection(h, 12) as f64,
    );
    setnum(
        f,
        c"zoneTo".as_ptr().cast_mut(),
        combo_selection(h, 13) as f64,
    );
    setbool(
        f,
        c"scientific".as_ptr().cast_mut(),
        IsDlgButtonChecked(h, 18) == 1u32,
    );
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let c: Criterion = (*d).check[i as usize];
                let group: *mut Json = if (*c.group as i32) != 0 {
                    ensure(f, c.group, OBJECT)
                } else {
                    f
                };
                if ((SendMessageW(GetDlgItem(h, 16), (4096 + 44) as u32, i as u64, 61440i64)
                    as u32)
                    >> 12)
                    - 1u32
                    != 0
                {
                    setbool(group, c.value, true);
                } else {
                    unset(group, c.value);
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 14;
        while j <= 15 {
            {
                let k: i32 = combo_selection(h, j);
                let mut title: [u16; 32] = [0; 32];
                if k > 0 {
                    SendDlgItemMessageW(
                        h,
                        j,
                        328u32,
                        k as u64,
                        (&raw mut title as *mut u16) as i64,
                    );
                }
                let value: f64 = _wtof(&raw mut title as *mut u16);
                setnum(
                    f,
                    if j == 14 {
                        c"heightLow".as_ptr().cast_mut()
                    } else {
                        c"heightHigh".as_ptr().cast_mut()
                    },
                    (if k > 0 { k } else { 0 }) as f64,
                );
                setnum(
                    f,
                    if j == 14 {
                        c"heightFrom".as_ptr().cast_mut()
                    } else {
                        c"heightTo".as_ptr().cast_mut()
                    },
                    if units(plan()) >= MM {
                        (value / 0.0254f64)
                    } else {
                        (value * 12.0f64)
                    },
                );
            }
            j += 1;
        }
    }
    (*d).image = combo_selection(h, 25) == 1;
}

unsafe fn load_plant_icons(h: *mut c_void, d: *mut PlantChooser) {
    let list: *mut c_void = GetDlgItem(h, 20);
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        ((32 | 65536) | 16384) as i64,
    ) as u32);
    add_column(h, list, 0, wide_ptr!("Common name"), 180);
    add_column(h, list, 1, wide_ptr!("Scientific name"), 174);
    add_column(h, list, 2, wide_ptr!("Zones"), 46);
    let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
    (*d).all = (resize(
        null_mut::<c_void>(),
        ((count(items) as usize) * size_of::<PlantRow>()),
    ) as *mut PlantRow);
    (*d).rows = (resize(
        null_mut::<c_void>(),
        ((count(items) as usize) * size_of::<PlantRow>()),
    ) as *mut PlantRow);
    let sz: i32 = clamp(
        MulDiv(40, GetDpiForWindow(h) as i32, 96) as f64,
        28.0f64,
        96.0f64,
    ) as i32;
    let images: *mut c_void = ImageList_Create(sz, sz, (24 | 1) as u32, 98, 4);
    if !images.is_null() {
        (SendMessageW(list, (4096 + 3) as u32, 1u64, images as i64) as *mut c_void);
    }
    let dc: *mut c_void = GetDC(h);
    let mem: *mut c_void = if !dc.is_null() {
        CreateCompatibleDC(dc)
    } else {
        null_mut::<c_void>()
    };
    let bmp: *mut c_void = if !mem.is_null() {
        CreateCompatibleBitmap(dc, sz, sz)
    } else {
        null_mut::<c_void>()
    };
    let old: *mut c_void = if !bmp.is_null() {
        SelectObject(mem, bmp)
    } else {
        null_mut::<c_void>()
    };
    let mut rect: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: sz,
        bottom: sz,
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let item: *mut Json = at(items, i);
                let sp: *mut Json = get(item, c"plant".as_ptr().cast_mut());
                if sp.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut image: i32 = -1i32;
                if !images.is_null() && !old.is_null() {
                    FillRect(mem, &raw mut rect, GetStockObject(0));
                    plant_icon(mem, rect, item, sp);
                    SelectObject(mem, old);
                    image = ImageList_AddMasked(
                        images,
                        bmp,
                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                            | ((255u8 as u32) << 16)),
                    );
                    SelectObject(mem, bmp);
                }
                (*(*d).all.offset({
                    let old = (*d).count0;
                    (*d).count0 += 1;
                    old
                } as isize)) = PlantRow {
                    item: item,
                    image: image,
                    ..Default::default()
                };
            }
            i += 1;
        }
    }
    if !old.is_null() {
        SelectObject(mem, old);
    }
    if !bmp.is_null() {
        DeleteObject(bmp);
    }
    if !mem.is_null() {
        DeleteDC(mem);
    }
    if !dc.is_null() {
        ReleaseDC(h, dc);
    }
}

unsafe fn select_plant(h: *mut c_void, d: *mut PlantChooser) {
    let i: i32 = (SendMessageW(
        GetDlgItem(h, 20),
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    (*d).selected = (if i >= 0 && i < (*d).matches {
        (*(*d).rows.offset(i as isize)).item
    } else {
        null_mut::<Json>()
    });
    EnableWindow(
        GetDlgItem(h, 1),
        (((*d).selected != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 23),
        (((*d).selected != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    preview_dispose(&raw mut (*d).preview);
    if !(*d).selected.is_null() {
        let mut title = [0u16; 1536];
        let sp = PlanRef::from_raw((*d).selected).field(c"plant");
        let hint = PlantText::new(
            PlanRef::from_raw(scene_library().data),
            sp,
            plan_units(PlanRef::from_raw(plan())),
        )
        .hint(sp);
        write_wide(&mut title, &hint);
        SetDlgItemTextW(h, 22, &raw mut title as *mut u16);
        preview_asset(&raw mut (*d).preview, (*d).selected, LIB_OBJECT);
    } else {
        SetDlgItemTextW(
            h,
            22,
            if (*d).matches != 0 {
                wide_ptr!("Choose a plant.")
            } else {
                wide_ptr!("No plants match. Try clearing a search criterion.")
            },
        );
    }
    InvalidateRect(GetDlgItem(h, 21), null_mut::<tagRECT>(), 0);
}

unsafe fn fill_plants(h: *mut c_void, d: *mut PlantChooser) {
    (*d).busy = true;
    read_filters(h, d);
    let f: *mut Json = criteria();
    let list: *mut c_void = GetDlgItem(h, 20);
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let scientific: bool = flag(f, c"scientific".as_ptr().cast_mut());
    (*d).matches = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*d).count0 {
            {
                let sp: *mut Json = get(
                    (*(*d).all.offset(i as isize)).item,
                    c"plant".as_ptr().cast_mut(),
                );
                if !matches_plant(PlanRef::from_raw(sp), PlanRef::from_raw(f)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let p: *mut PlantRow = (*d).rows.offset({
                    let old = (*d).matches;
                    (*d).matches += 1;
                    old
                } as isize);
                (*p) = *(*d).all.offset(i as isize);
                wide(
                    &raw mut (*p).sort as *mut u16,
                    ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
                    text(
                        sp,
                        if (scientific as i32) != 0 {
                            c"botanical".as_ptr().cast_mut()
                        } else {
                            c"name".as_ptr().cast_mut()
                        },
                    ),
                );
            }
            i += 1;
        }
    }
    if (*d).matches > 1 {
        // SAFETY: each match contains a terminated sort label and a live catalog item.
        let rows = std::slice::from_raw_parts_mut((*d).rows, (*d).matches as usize);
        crt_sort(rows, |a, b| {
            CompareStringOrdinal(
                a.sort.as_ptr().cast_mut(),
                -1,
                b.sort.as_ptr().cast_mut(),
                -1,
                1,
            )
            .cmp(&2)
            .then_with(|| {
                PlanRef::from_raw(a.item)
                    .id()
                    .cmp(PlanRef::from_raw(b.item).id())
            })
        });
    }
    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
        mask: 4u32,
        pszText: if (scientific as i32) != 0 {
            wide_ptr!("Scientific name")
        } else {
            wide_ptr!("Common name")
        },
        ..Default::default()
    };
    (SendMessageW(list, (4096 + 96) as u32, 0u64, &raw mut col as i64) as i32);
    col.pszText = if (scientific as i32) != 0 {
        wide_ptr!("Common name")
    } else {
        wide_ptr!("Scientific name")
    };
    (SendMessageW(list, (4096 + 96) as u32, 1u64, &raw mut col as i64) as i32);
    let mut start: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*d).matches {
            {
                let row: *mut PlantRow = (*d).rows.offset(i as isize);
                let sp: *mut Json = get((*row).item, c"plant".as_ptr().cast_mut());
                if (*d).selected == (*row).item {
                    start = i;
                }
                let mut item: tagLVITEMW = tagLVITEMW {
                    mask: (1 | 2) as u32,
                    iItem: i,
                    pszText: &raw mut (*row).sort as *mut u16,
                    iImage: (*row).image,
                    ..Default::default()
                };
                (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32);
                let mut title: [u16; 180] = [0; 180];
                wide_source(
                    &mut title,
                    text(
                        sp,
                        if (scientific as i32) != 0 {
                            c"name".as_ptr().cast_mut()
                        } else {
                            c"botanical".as_ptr().cast_mut()
                        },
                    ),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut title as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut title as *mut u16,
                    (((size_of::<[u16; 180]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.0f - %.0f"),
                    zone_of(PlanRef::from_raw(sp), 0),
                    zone_of(PlanRef::from_raw(sp), 1),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 2;
                    _macro_lvi.pszText = &raw mut title as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    if (*d).matches != 0 {
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                start as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            start as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    let mut label: [u16; 80] = [0; 80];
    swprintf(
        &raw mut label as *mut u16,
        (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d of %d plants match"),
        (*d).matches,
        (*d).count0,
    );
    SetDlgItemTextW(h, 19, &raw mut label as *mut u16);
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    select_plant(h, d);
    (*d).busy = false;
}

unsafe extern "C" fn plant_chooser(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut PlantChooser = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut PlantChooser);
    if msg == 272u32 {
        d = lp as *mut PlantChooser;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).busy = true;
        if (*d).image {
            SetWindowTextW(h, wide_ptr!("Create Plant Image"));
        }
        static anchors: [DialogAnchor; 11] = [
            DialogAnchor {
                id: 16,
                flags: GROW_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 19,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 20,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 21,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 22,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 23,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 24,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 25,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        (*d).layout = dialog_layout(h, &anchors);
        make_filters(h, d);
        load_plant_icons(h, d);
        load_filters(h, d);
        fill_plants(h, d);
        return 1i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 43u32 && wp == 21u64 {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        if (*d).preview.plan.is_null()
            || !preview_paint(&raw mut (*d).preview, (*di).hDC, (*di).rcItem)
        {
            FillRect((*di).hDC, &raw mut (*di).rcItem, GetSysColorBrush(5));
        }
        return 1i64;
    }
    if (*d).busy {
        return 0i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).code == (-101i32 as u32) {
            let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
            let delta: u32 = (*lv).uNewState ^ (*lv).uOldState;
            if (*n).idFrom == 16u64 && (delta & 61440u32) != 0 {
                fill_plants(h, d);
            }
            if (*n).idFrom == 20u64 && (delta & 2u32) != 0 {
                select_plant(h, d);
            }
        }
        if (*n).idFrom == 20u64
            && (*n).code == (-3i32 as u32)
            && (*(lp as *mut tagNMITEMACTIVATE)).iItem >= 0
            && !(*d).selected.is_null()
        {
            EndDialog(h, 1i64);
            return 1i64;
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if cmd == 2 || (cmd == 1 && !(*d).selected.is_null()) {
        EndDialog(h, cmd as i64);
    } else if cmd == 25 && event == 1 {
        (*d).image = combo_selection(h, 25) == 1;
    } else if cmd == 23 && !(*d).selected.is_null() {
        if let Some(copy) = PlanRef::from_raw((*d).selected).duplicate() {
            show_species(h, copy);
        }
    } else if cmd == 17 {
        let scientific: bool = flag(criteria(), c"scientific".as_ptr().cast_mut());
        reset_plant_search();
        setbool(criteria(), c"scientific".as_ptr().cast_mut(), scientific);
        load_filters(h, d);
        fill_plants(h, d);
        SetFocus(GetDlgItem(h, 10));
    } else if (cmd == 10 && event == 768) || (cmd >= 11 && cmd <= 15 && event == 1) || cmd == 18 {
        fill_plants(h, d);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn choose_plant(cmd: i32) {
    let p: *mut Json = plan();
    let f: *mut Json = criteria();
    let hardiness: f64 = num(p, c"plantZone".as_ptr().cast_mut());
    if num(f, c"zoneFrom".as_ptr().cast_mut()) == 0.0 && hardiness != 0.0 {
        setnum(f, c"zoneFrom".as_ptr().cast_mut(), hardiness);
        setnum(f, c"zoneTo".as_ptr().cast_mut(), hardiness);
    }
    let mut d: PlantChooser = PlantChooser {
        selected: app().item.get(),
        image: cmd == PLANT_IMAGE
            || (is(
                p,
                c"plantRender".as_ptr().cast_mut(),
                c"image".as_ptr().cast_mut(),
            ) as i32)
                != 0,
        ..zeroed()
    };
    let result: i64 = native_dialog(
        app().instance.get(),
        (216u16 as u64) as *mut u16,
        app().main.get(),
        plant_chooser,
        &raw mut d as i64,
    );
    preview_dispose(&raw mut d.preview);
    free(d.all as *mut c_void);
    free(d.rows as *mut c_void);
    if result != 1i64 || d.selected.is_null() {
        return;
    }
    let site: *mut Json = site_floor(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if at(levels, i) == site && i != app().level.get() {
                change_floor(i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    app().item.set(d.selected);
    let opts: *mut Json = node(OBJECT);
    setstr(
        opts,
        c"render".as_ptr().cast_mut(),
        if (d.image as i32) != 0 {
            c"image".as_ptr().cast_mut()
        } else {
            c"3d".as_ptr().cast_mut()
        },
    );
    start_variant(PLACE, cmd, opts);
}

unsafe fn hardiness_dialog() {
    let zones: *mut Json = get(scene_library().data, c"plantZones".as_ptr().cast_mut());
    let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    let current: i32 = clamp(
        num(plan(), c"plantZone".as_ptr().cast_mut()),
        0.0f64,
        13.0f64,
    ) as i32;
    list_row(rows, c"Not set".as_ptr().cast_mut(), c"Clear the site's hardiness zone. The Plant Chooser uses this zone as its starting filter.".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(zones) {
            {
                let z: *mut Json = at(zones, i);
                let lo: f64 = num(z, c"minF".as_ptr().cast_mut());
                let hi: f64 = num(z, c"maxF".as_ptr().cast_mut());
                let mut compatible: i32 = 0;
                {
                    let mut j: i32 = 0;
                    while j < count(items) {
                        {
                            let sp: *mut Json = get(at(items, j), c"plant".as_ptr().cast_mut());
                            if (!sp.is_null()
                                && zone_of(PlanRef::from_raw(sp), 0) <= ((i + 1) as f64)
                                && zone_of(PlanRef::from_raw(sp), 1) >= ((i + 1) as f64))
                            {
                                compatible += 1;
                            }
                        }
                        j += 1;
                    }
                }
                let mut label: [i8; 192] = [0; 192];
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 192]>(),
                    c"Zone %d     %.0f to %.0f F    (%.1f to %.1f C)     %d plants"
                        .as_ptr()
                        .cast_mut(),
                    i + 1,
                    lo,
                    hi,
                    (lo - 32.0f64) / 1.8f64,
                    (hi - 32.0f64) / 1.8f64,
                    compatible,
                );
                list_row(rows,   &raw mut label  as *mut i8 , c"Average annual extreme minimum temperature. Set this site's zone to filter plants that tolerate its winter lows.".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    let k: i32 = ChoicePrompt::read(
        wide_str!("Plant Hardiness Zones"),
        PlanRef::from_raw(rows),
        current,
        wide_str!("Set site zone"),
    )
    .show(null_mut::<c_void>());
    drop(rows);
    if k < 0 || k > 13 {
        return;
    }
    setnum(criteria(), c"zoneFrom".as_ptr().cast_mut(), k as f64);
    setnum(criteria(), c"zoneTo".as_ptr().cast_mut(), k as f64);
    if k == current {
        return;
    }
    if k != 0 {
        setnum(plan(), c"plantZone".as_ptr().cast_mut(), k as f64);
    } else {
        unset(plan(), c"plantZone".as_ptr().cast_mut());
    }
    changed(true);
}

const SEASONS: [&CStr; 5] = [c"growing", c"spring", c"summer", c"fall", c"winter"];

struct PlantExample {
    name: [u16; 160],
    sizes: Growth,
}

struct GrowDialog {
    examples: Vec<PlantExample>,
    plants: i32,
    years: i32,
    season: usize,
    units: i32,
    objects_stamp: u64,
}

impl GrowDialog {
    fn read(plan: PlanRef<'_>, library: PlanRef<'_>) -> Self {
        let objects = plan.field(c"objects");
        let items = library.field(c"items");
        let mut samples = Vec::with_capacity(6);
        let mut plants = 0;
        for obj in objects.children() {
            let sp = items.field(obj.text(c"catalogId")).field(c"plant");
            if !sp.is_null() {
                plants += 1;
                if samples.len() < 6 && !samples.iter().any(|&prior| sp.same_node(prior)) {
                    samples.push(sp);
                }
            }
        }
        if samples.is_empty() {
            for name in [c"plant-red-oak", c"plant-boxwood"] {
                let sp = items.field(name).field(c"plant");
                if !sp.is_null() {
                    samples.push(sp);
                }
            }
        }
        let examples = samples
            .into_iter()
            .map(|sp| {
                let mut name = [0; 160];
                write_wide(&mut name, sp.text(c"name"));
                PlantExample {
                    name,
                    sizes: Growth::read(sp),
                }
            })
            .collect();
        Self {
            examples,
            plants,
            units: plan_units(plan),
            years: age(plan.number(c"plantGrowthYears", 5.)) as i32,
            season: SEASONS
                .iter()
                .position(|&key| plan.is(c"plantSeason", key))
                .unwrap_or(0),
            objects_stamp: objects.stamp(0),
        }
    }

    fn apply(&self, mut drawing: PlanEdit<'_>, lib: PlanRef<'_>) -> bool {
        let Some(&season) = SEASONS.get(self.season) else {
            return false;
        };
        if self.objects_stamp != drawing.view().field(c"objects").stamp(0) {
            return false;
        }
        drawing.set_number(c"plantGrowthYears", f64::from(self.years));
        if self.season == 0 {
            drawing.unset(c"plantSeason");
        } else {
            drawing.set_text(c"plantSeason", season);
        }
        let items = lib.field(c"items");
        let mut objects = drawing.field(c"objects");
        for i in 0..objects.view().count() {
            let row = objects.at(i);
            let species = items.field(row.view().text(c"catalogId")).field(c"plant");
            resize_plant(row, species, f64::from(self.years));
        }
        true
    }

    fn update(
        &mut self,
        window: DialogWindow<'_>,
        slider: DialogSlider<'_>,
        list: ReportList<'_>,
        years: i32,
        input: bool,
    ) {
        self.years = years.clamp(0, 20);
        slider.set(self.years);
        if !input {
            window.set_integer(11, self.years as u32);
        }
        for (index, sample) in self.examples.iter().enumerate() {
            let size = sample.sizes.at(f64::from(self.years));
            for (column, inches) in [(1, size.y), (2, size.x)] {
                let label = plant_measure(inches, self.units);
                let text: Vec<_> = label.encode_utf16().chain([0]).collect();
                list.set_cell(index as i32, column, &text);
            }
        }
    }

    fn init(
        &mut self,
        window: DialogWindow<'_>,
        slider: DialogSlider<'_>,
        list: ReportList<'_>,
    ) -> Option<()> {
        list.configure();
        if !list.fixed_columns(
            [
                wide_str!("Species"),
                wide_str!("Height"),
                wide_str!("Spread"),
            ],
            [178, 73, 73],
            &[],
        ) {
            return None;
        }
        slider.range(0, 20, 5);
        window.edit_limit(11, 2);
        window.combo(
            12,
            [
                wide_str!("Growing season, all in leaf and flower").as_slice(),
                wide_str!("Spring"),
                wide_str!("Summer"),
                wide_str!("Fall"),
                wide_str!("Winter"),
            ],
            self.season as i32,
        )?;
        let caption = match self.plants {
            0 => "OK".to_owned(),
            1 => "Grow 1 plant".to_owned(),
            count => format!("Grow {count} plants"),
        };
        window.child_text(1, &caption.encode_utf16().chain([0]).collect::<Vec<_>>());
        for (i, example) in self.examples.iter().enumerate() {
            if list.insert([&example.name], i as i64)? != i as i32 {
                return None;
            }
        }
        self.update(window, slider, list, self.years, false);
        Some(())
    }

    /// # Safety
    /// Resource 217 provides a standard Unicode report and trackbar. The
    /// form owns all example data and ignores recursive control updates.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !matches!(msg, 272 | 273 | 276) {
            return 0;
        }
        let controls =
            unsafe { DialogSlider::attach(window, 10).zip(ReportList::attach(window, 13)) };
        let Some((slider, list)) = controls else {
            window.end(false);
            return 1;
        };
        if msg == 272 {
            if self.init(window, slider, list).is_none() {
                window.end(false);
            }
        } else if msg == 276 {
            let Some(position) = slider.position_from(lp) else {
                return 0;
            };
            self.update(window, slider, list, position, false);
        } else {
            match (wp as u16, (wp >> 16) as u16) {
                (11, event @ (768 | 512)) => {
                    let years = window.integer(11).map(|n| n as i32);
                    if years.is_some() || event == 512 {
                        let value = years.unwrap_or(self.years);
                        self.update(window, slider, list, value, event == 768 && value <= 20);
                    }
                }
                (12, 1) => {
                    if let Some(index) = window
                        .combo_index(12)
                        .filter(|i| (*i as usize) < SEASONS.len())
                    {
                        self.season = index as usize;
                    }
                }
                (command @ (1 | 2), _) => window.end(command == 1),
                _ => return 0,
            }
        }
        1
    }
}

/// # Safety
/// Called on the editor thread with a live main window and separate
/// drawing and catalog trees. The host may replace them during the dialog.
unsafe fn grow_dialog() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    // SAFETY: snapshots own their measurements. No tree borrow crosses the modal call.
    let state = unsafe {
        GrowDialog::read(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let (answer, state) = unsafe { run_form(app().main.get(), 217, state, GrowDialog::message) };
    if answer == 1 && mark.current() {
        // SAFETY: reacquire both roots after checking the drawing, revision
        // and floor. No callbacks can occur until this edit has ended.
        if unsafe {
            state.apply(
                PlanEdit::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
            )
        } {
            unsafe {
                changed(true);
            }
        }
    }
}

struct PlantCard(json::Owned);

/// # Safety
/// The inspector lends this DC and rectangle for the duration of the
/// paint. A lookup holds the image data through nested window messages.
unsafe extern "C" fn plant_card(
    dc: *mut c_void,
    mut r: tagRECT,
    _draft: *mut Json,
    ctx: *mut c_void,
) {
    let Some(card) = InspectorContext::<PlantCard>::lookup(ctx) else {
        return;
    };
    let Some(_state) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    let item = card.0.view();
    let species = item.field(c"plant");
    let mut body = [0u16; 1024];
    write_wide(&mut body, species.text(c"description"));
    let mut top = r;
    top.bottom = top.top + (r.bottom - r.top) / 2;
    // SAFETY: stock brushes remain owned by the system. The icon only
    // reads the pinned snapshot. DrawTextW borrows a bounded local label.
    unsafe {
        FillRect(dc, &mut r, GetStockObject(0));
        plant_icon(
            dc,
            top,
            item.as_ptr().cast_mut(),
            species.as_ptr().cast_mut(),
        );
        r.top = top.bottom + 6;
        InflateRect(&mut r, -8, -4);
        SetTextColor(dc, 43 | (42 << 8) | (38 << 16));
        SetBkMode(dc, 1);
        DrawTextW(
            dc,
            body.as_mut_ptr(),
            wide_content(&body).len() as i32,
            &mut r,
            16 | 2048 | 8192,
        );
    }
}

fn plant_fields(lib: PlanRef<'_>, sp: PlanRef<'_>, units: i32, editable: bool) -> InspectorFields {
    let PlantText {
        kind,
        zones,
        sun,
        height,
        spread,
        bloom,
        years,
    } = PlantText::new(lib, sp, units);
    let mature = CString::new(format!("{height} x {spread} in {years} years")).unwrap_or_default();
    let traits = plant_list(384, sp.field(c"traits").children().map(|a| a.as_text()));
    let low = lib
        .field(c"plantZones")
        .at((zone_of(sp, 0) as i32).saturating_sub(1))
        .num(c"minF");
    let (value, scale) = if units >= MM {
        (round((low - 32.) / 1.8), "C")
    } else {
        (low, "F")
    };
    let hardy = CString::new(format!(
        "USDA zones {}, winter lows to {value:.0} {scale}.",
        zones.to_string_lossy()
    ))
    .unwrap_or_default();
    let suns = sp.field(c"sun");
    let lighting = if suns.count() > 1 {
        sun.as_c_str()
    } else {
        match suns.at(0).as_text().to_bytes() {
            b"full" => c"At least 6 hours of direct sun daily.",
            b"part" => c"Morning sun and afternoon shade.",
            _ => c"Grows in full shade.",
        }
    };
    let mut fields = InspectorFields::default();
    if editable {
        fields
            .add(
                wide_str!("Plant"),
                c"props.age",
                wide_str!("Years after planting"),
                INTEGER,
            )
            .range(5., 0., 20.);
        fields
            .add(wide_str!("Plant"), c"width", wide_str!("Width"), POSITIVE)
            .range(1., 1., 12000.);
        fields
            .add(wide_str!("Plant"), c"depth", wide_str!("Depth"), POSITIVE)
            .range(1., 1., 12000.);
        fields
            .add(wide_str!("Plant"), c"height", wide_str!("Height"), POSITIVE)
            .range(1., 1., 12000.);
        fields.add(
            wide_str!("Plant"),
            c"rotation",
            wide_str!("Rotation (degrees)"),
            DEGREES,
        );
        fields
            .add(
                wide_str!("Plant"),
                c"props.followTerrain",
                wide_str!("Sits on terrain"),
                CHECK_BOX,
            )
            .initial(1.);
        fields.add(
            wide_str!("Plant"),
            c"elevation",
            wide_str!("Height above ground"),
            DISTANCE,
        );
        fields.add(wide_str!("Plant"), c"x", wide_str!("X position"), DISTANCE);
        fields.add(wide_str!("Plant"), c"y", wide_str!("Y position"), DISTANCE);
    }
    fields
        .add(
            wide_str!("Plant information"),
            c"_common",
            wide_str!("Common name"),
            READ_FIELD,
        )
        .options(sp.text(c"name"));
    fields
        .add(
            wide_str!("Plant information"),
            c"_botanical",
            wide_str!("Botanical name"),
            READ_FIELD,
        )
        .options(sp.text(c"botanical"));
    fields
        .add(
            wide_str!("Plant information"),
            c"_type",
            wide_str!("Type"),
            READ_FIELD,
        )
        .options(&kind);
    fields
        .add(
            wide_str!("Plant information"),
            c"_size",
            wide_str!("Mature height x spread"),
            READ_FIELD,
        )
        .options(&mature);
    fields
        .add(
            wide_str!("Plant information"),
            c"_zones",
            wide_str!("Hardiness zones"),
            READ_FIELD,
        )
        .options(&zones);
    fields
        .add(
            wide_str!("Plant information"),
            c"_sun",
            wide_str!("Sun"),
            READ_FIELD,
        )
        .options(&sun);
    fields
        .add(
            wide_str!("Plant information"),
            c"_water",
            wide_str!("Water"),
            READ_FIELD,
        )
        .options(sp.text(c"water"));
    fields
        .add(
            wide_str!("Plant information"),
            c"_traits",
            wide_str!("Traits"),
            READ_FIELD,
        )
        .options(&traits);
    fields
        .add(
            wide_str!("Plant information"),
            c"_growth",
            wide_str!("Growth rate"),
            READ_FIELD,
        )
        .options(sp.text(c"growth"));
    fields
        .add(
            wide_str!("Plant description"),
            c"_description",
            wide_str!("Description"),
            READ_FIELD,
        )
        .options(sp.text(c"description"));
    fields
        .add(
            wide_str!("Plant description"),
            c"_lighting",
            wide_str!("Lighting"),
            READ_FIELD,
        )
        .options(lighting);
    fields
        .add(
            wide_str!("Plant description"),
            c"_hardiness",
            wide_str!("Hardiness"),
            READ_FIELD,
        )
        .options(&hardy);
    fields
        .add(
            wide_str!("Plant description"),
            c"_leaf",
            wide_str!("Leaf color"),
            READ_FIELD,
        )
        .options(sp.text(c"leafColor"));
    fields
        .add(
            wide_str!("Plant description"),
            c"_fall",
            wide_str!("Fall color"),
            READ_FIELD,
        )
        .options(sp.text(c"fall"));
    fields
        .add(
            wide_str!("Plant description"),
            c"_bloom",
            wide_str!("Bloom"),
            READ_FIELD,
        )
        .options(&bloom);
    fields
        .add(
            wide_str!("Image and symbol"),
            c"props.render",
            wide_str!("Object type"),
            CHOICE,
        )
        .options(c"3d=3D plant|image=Plant image");
    if editable {
        fields
            .add(
                wide_str!("Image and symbol"),
                c"props.facesCamera",
                wide_str!("Image faces camera"),
                CHECK_BOX,
            )
            .initial(1.);
        fields.add(
            wide_str!("Image and symbol"),
            c"props.reverse",
            wide_str!("Reverse image"),
            CHECK_BOX,
        );
        fields.add(wide_str!("Image and symbol"),c"props.symbol",wide_str!("Plan symbol"),CHOICE).options(c"auto=By plant type|deciduous=Deciduous tree|conifer=Conifer|palm=Palm|shrub=Shrub|perennial=Perennial|grass=Ornamental grass|groundcover=Groundcover|circle=Circle");
        fields
            .add(
                wide_str!("Image and symbol"),
                c"fillMode",
                wide_str!("Symbol fill"),
                CHOICE,
            )
            .options(c"default=Default|none=Transparent|color=Custom color");
        fields.add(
            wide_str!("Image and symbol"),
            c"fillColor",
            wide_str!("Custom fill color"),
            HEX_COLOR,
        );
        fields.add(
            wide_str!("Image and symbol"),
            c"props.label",
            wide_str!("Show label"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Image and symbol"),
            c"props.labelText",
            wide_str!("Custom label"),
            LABEL,
        );
        fields
            .add(
                wide_str!("Components"),
                c"props.schedule",
                wide_str!("Include in schedule"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Components"),
                c"props.inList",
                wide_str!("Include in materials list"),
                CHECK_BOX,
            )
            .initial(1.);
        fields
            .add(
                wide_str!("Components"),
                c"props.price",
                wide_str!("Price each"),
                REAL_VALUE,
            )
            .range(species_price(sp), 0., 100000.);
        fields.add(
            wide_str!("Components"),
            c"props.supplier",
            wide_str!("Supplier"),
            LABEL,
        );
        fields.add(
            wide_str!("Components"),
            c"props.code",
            wide_str!("Code"),
            LABEL,
        );
        fields.add(
            wide_str!("Components"),
            c"props.comments",
            wide_str!("Comments"),
            LABEL,
        );
    }
    fields
}

fn configure_fill(mut draft: PlanEdit<'_>) {
    let fill = draft
        .ensure_object(c"props")
        .view()
        .text(c"fill")
        .to_owned();
    let color = fill.to_bytes().starts_with(b"#");
    draft.set_text(
        c"fillMode",
        if fill.as_c_str() == c"none" {
            c"none"
        } else if color {
            c"color"
        } else {
            c"default"
        },
    );
    draft.set_text(c"fillColor", if color { &fill } else { c"#7aa35c" });
}

fn apply_plant_edit(mut row: PlanEdit<'_>, mut draft: json::Owned, species: PlanRef<'_>) {
    let years = draft.view().field(c"props").num(c"age");
    if years != row.view().field(c"props").num(c"age") {
        if let Some(mut projection) = row.view().duplicate() {
            resize_plant(projection.edit(), species, years);
            for key in [c"width", c"depth", c"height"] {
                if row.view().num(key) == draft.view().num(key) {
                    draft.edit().set_number(key, projection.view().num(key));
                }
            }
        }
    }
    let key = if draft.view().is(c"fillMode", c"color") {
        c"fillColor"
    } else {
        c"fillMode"
    };
    let fill = draft.view().text(key).to_owned();
    let mut edit = draft.edit();
    edit.ensure_object(c"props").set_text(c"fill", &fill);
    edit.unset(c"fillMode");
    edit.unset(c"fillColor");
    row.merge(draft);
}

/// # Safety
/// The chooser owns this window. The catalog and drawing are live for
/// setup only. The diagram uses a separate snapshot for the modal call.
unsafe fn show_species(owner: *mut c_void, copy: json::Owned) {
    let sp = copy.view().field(c"plant");
    if sp.is_null() {
        return;
    }
    let mut fields = unsafe {
        plant_fields(
            PlanRef::from_raw(scene_library().data),
            sp,
            plan_units(PlanRef::from_raw(plan())),
            false,
        )
    };
    let Some(context) = InspectorContext::register(std::rc::Rc::new(PlantCard(copy))) else {
        return;
    };
    let mut draft = json::Owned::empty_object();
    configure_fill(draft.edit());
    // SAFETY: the ticket, fields and private target outlive the modal call.
    unsafe {
        fields.edit_using(
            wide_str!("Plant Information"),
            &mut draft,
            Inspector {
                owner,
                diagram: Some(plant_card),
                context: context.token(),
                ..Default::default()
            },
        );
    }
}

/// # Safety
/// Called on the editor thread with the active drawing and catalog.
/// The candidate is matched by address only and may be stale.
#[no_mangle]
pub unsafe extern "C" fn plant_specification(o: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    // SAFETY: read the active trees synchronously, then release all views
    // before opening the inspector. It may replace a drawing or a row.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(target) = DrawingRow::capture(drawing, c"objects", o) else {
        return false;
    };
    let item = drawing.field(c"objects").resolve_child(o);
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(species) = catalog_definition(lib, item).field(c"plant").duplicate() else {
        return false;
    };
    let Some(mut draft) = item.duplicate() else {
        return false;
    };
    configure_fill(draft.edit());
    let mut fields = plant_fields(lib, species.view(), plan_units(drawing), true);
    // SAFETY: only the inspector can modify this detached draft.
    if unsafe { fields.edit(wide_str!("Plant Specification"), &mut draft) } {
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        if let Some(index) = target.locate(drawing.view()) {
            apply_plant_edit(
                drawing.field(c"objects").into_at(index),
                draft,
                species.view(),
            );
            // SAFETY: no live borrow spans editor notifications.
            unsafe {
                changed(true);
            }
        }
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn plant_schedule(
    p: *mut Json,
    level: *mut i8,
    estimate0: bool,
) -> *mut Json {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
    let rows: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                    || !option(
                        props,
                        if (estimate0 as i32) != 0 {
                            c"inList".as_ptr().cast_mut()
                        } else {
                            c"schedule".as_ptr().cast_mut()
                        },
                        true,
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let item: *mut Json = get(items, text(o, c"catalogId".as_ptr().cast_mut()));
                let sp: *mut Json = get(item, c"plant".as_ptr().cast_mut());
                if sp.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let price: f64 = number(
                    props,
                    c"price".as_ptr().cast_mut(),
                    species_price(PlanRef::from_raw(sp)),
                );
                let mut key: [i8; 160] = [0; 160];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 160]>(),
                    c"%s".as_ptr().cast_mut(),
                    id(item),
                );
                let mut r: *mut Json = get(rows, &raw mut key as *mut i8);
                if !r.is_null() && price != num(r, c"price".as_ptr().cast_mut()) {
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 160]>(),
                        c"%s/%.17g".as_ptr().cast_mut(),
                        id(item),
                        price,
                    );
                    r = get(rows, &raw mut key as *mut i8);
                }
                if r.is_null() {
                    if count(rows) >= 10000 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    r = put(rows, &raw mut key as *mut i8, node(OBJECT));
                    setstr(r, c"id".as_ptr().cast_mut(), id(item));
                    setnum(r, c"price".as_ptr().cast_mut(), price);
                }
                setnum(
                    r,
                    c"qty".as_ptr().cast_mut(),
                    num(r, c"qty".as_ptr().cast_mut()) + 1.0f64,
                );
                setnum(
                    r,
                    c"height".as_ptr().cast_mut(),
                    fmax(
                        num(r, c"height".as_ptr().cast_mut()),
                        num(o, c"height".as_ptr().cast_mut()),
                    ),
                );
                setnum(
                    r,
                    c"spread".as_ptr().cast_mut(),
                    fmax(
                        num(r, c"spread".as_ptr().cast_mut()),
                        fmax(
                            num(o, c"width".as_ptr().cast_mut()),
                            num(o, c"depth".as_ptr().cast_mut()),
                        ),
                    ),
                );
            }
            i += 1;
        }
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn plant_command(cmd: i32) -> bool {
    if cmd == PLANT_GROW {
        grow_dialog();
    } else if cmd == PLANT_DEFAULTS {
        plan_defaults(wide_ptr!("Plants"));
    } else if cmd == PLANT_CHOOSE || cmd == PLANT_IMAGE {
        choose_plant(cmd);
    } else if cmd == PLANT_LIBRARY {
        panel_reveal(P_BROWSER, c"core/Exteriors/Plants".as_ptr().cast_mut());
    } else if cmd == PLANT_SCHEDULE {
        open_schedule_key(c"plants".as_ptr().cast_mut());
    } else if cmd == PLANT_ZONES {
        hardiness_dialog();
    } else {
        return false;
    }
    return true;
}

#[test]
fn growth_examples_keep_their_own_sizes_and_reject_changed_plant_rows() {
    let mut drawing =
        json::Owned::from_bytes(br#"{"objects":[{"catalogId":"p"},{"catalogId":"p"}]}"#).unwrap();
    let mut library = json::Owned::from_bytes(
        br#"{"items":{"p":{"plant":{"name":"Oak","height":96,"spread":48,"years":20}}}}"#,
    )
    .unwrap();
    let mut form = GrowDialog::read(drawing.view(), library.view());
    library.edit().unset(c"items");
    assert_eq!(form.plants, 2);
    assert_eq!(form.examples.len(), 1);
    assert_eq!(form.examples[0].sizes.at(20.).y, 96.);
    form.years = 16;
    drawing.edit().field(c"objects").at(1).set_number(c"x", 7.);
    assert!(!form.apply(drawing.edit(), library.view()));
    assert!(!drawing.view().has(c"plantGrowthYears"));
}

#[test]
fn plant_labels_keep_the_native_length_and_units() {
    assert_eq!(plant_measure(96., FEET), "8'");
    assert_eq!(plant_measure(63., FEET), "5' 6\"");
    assert_eq!(plant_measure(36., MM), "0.9 m");
    assert_eq!(plant_measure(f64::MAX, MM).len(), 63);
    assert_eq!(
        plant_list(6, [c"red", c"green"].into_iter()).as_c_str(),
        c"red, "
    );
    assert_eq!(
        plant_list(1, [c"red", c"green"].into_iter()).as_c_str(),
        c""
    );
}
