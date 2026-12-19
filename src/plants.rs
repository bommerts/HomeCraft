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

const WATER_CHOICES: [&CStr; 4] = [c"any", c"low", c"medium", c"high"];
const PLANT_FEET: [f64; 11] = [0., 1., 2., 4., 6., 10., 15., 20., 30., 50., 80.];
const PLANT_METRES: [f64; 11] = [0., 0.3, 0.6, 1., 2., 3., 5., 8., 10., 15., 25.];

fn plant_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Criterion {
    group: &'static CStr,
    key: CString,
    label: [u16; 256],
}

fn criteria_for(lib: PlanRef<'_>) -> Vec<Criterion> {
    let mut criteria = Vec::new();
    let mut add = |group: &'static CStr, key: &CStr, title: &CStr| {
        if criteria.len() == 64 {
            return;
        }
        let prefix = match group.to_bytes() {
            b"types" => c"Type  /  ",
            b"sun" => c"Sun  /  ",
            b"bloom" => c"Bloom  /  ",
            b"leaves" => c"Leaves  /  ",
            b"traits" => c"Trait  /  ",
            b"flower" => c"Flower  /  ",
            _ => c"",
        };
        let mut label = [0u16; 256];
        write_wide(&mut label, &joined_text(256, &[prefix, title]));
        criteria.push(Criterion {
            group,
            key: key.to_owned(),
            label,
        });
    };
    for kind in lib.field(c"plantTypes").children() {
        if let Some(key) = kind.key() {
            add(c"types", key, kind.as_text());
        }
    }
    add(c"", c"evergreen", c"Evergreen only");
    for sun in [c"full", c"part", c"shade"] {
        add(c"sun", sun, light_name(sun));
    }
    for name in [c"Winter", c"Spring", c"Summer", c"Fall"] {
        add(c"bloom", name, name);
    }
    for color in [
        c"White", c"Pink", c"Red", c"Purple", c"Blue", c"Yellow", c"Orange",
    ] {
        add(c"flower", color, color);
    }
    for leaf in [
        c"Green",
        c"Dark green",
        c"Light green",
        c"Blue-green",
        c"Red/purple",
    ] {
        add(c"leaves", leaf, leaf);
    }
    for name in lib.field(c"plantTraits").children() {
        add(c"traits", name.as_text(), name.as_text());
    }
    criteria
}

struct PlantEntry {
    model: json::Owned,
    hint: CString,
    image: i32,
    stamp: u64,
}

impl PlantEntry {
    fn species(&self) -> PlanRef<'_> {
        self.model.view().field(c"plant")
    }

    /// # Safety
    /// The scene and catalog are initialized on the editor thread. The
    /// reference DC is valid during bitmap creation.
    unsafe fn icon(&self, dc: &ClientDc, side: i32) -> Option<OwnedBitmap> {
        // SAFETY: all drawing uses a private memory DC and a live model.
        let surface = unsafe { MemorySurface::compatible(dc.raw(), side, side) }?;
        let mut rect = tagRECT {
            right: side,
            bottom: side,
            ..Default::default()
        };
        unsafe {
            FillRect(surface.dc(), &mut rect, GetStockObject(0));
            plant_icon(
                surface.dc(),
                rect,
                self.model.as_ptr().cast_mut(),
                self.species().as_ptr().cast_mut(),
            );
        }
        Some(surface.finish())
    }
}

struct PlantChooser {
    layout: DialogLayout,
    criteria: Vec<Criterion>,
    entries: Vec<PlantEntry>,
    selected: Option<usize>,
    matches: usize,
    metric: bool,
    image: bool,
    filter: json::Owned,
    preview: CatalogPreview,
}

impl PlantChooser {
    fn read(lib: PlanRef<'_>, drawing: PlanRef<'_>, selected: *mut Json, cmd: i32) -> Self {
        let units = plan_units(drawing);
        let mut filter = PLANT_SEARCH
            .with_borrow(|slot| slot.as_ref().and_then(|f| f.view().duplicate()))
            .unwrap_or_else(json::Owned::empty_object);
        let zone = drawing.num(c"plantZone");
        if filter.view().num(c"zoneFrom") == 0. && zone != 0. {
            filter.edit().set_number(c"zoneFrom", zone);
            filter.edit().set_number(c"zoneTo", zone);
        }
        let mut current = None;
        let mut entries = Vec::new();
        for item in lib.field(c"items").children() {
            let sp = item.field(c"plant");
            if sp.is_null() {
                continue;
            }
            let Some(model) = item.duplicate() else {
                continue;
            };
            if item.as_ptr().cast_mut() == selected {
                current = Some(entries.len());
            }
            entries.push(PlantEntry {
                model,
                image: -1,
                stamp: item.stamp(0),
                hint: PlantText::new(lib, sp, units).hint(sp),
            });
        }
        Self {
            layout: DialogLayout::default(),
            criteria: criteria_for(lib),
            entries,
            selected: current,
            matches: 0,
            metric: units >= MM,
            image: cmd == PLANT_IMAGE || drawing.is(c"plantRender", c"image"),
            filter,
            preview: CatalogPreview::default(),
        }
    }

    fn load_filters(&self, window: DialogWindow<'_>, checks: ReportList<'_>) -> Option<()> {
        let f = self.filter.view();
        let mut value = [0; 256];
        write_wide(&mut value, f.text(c"query"));
        window.child_text(10, &value);
        let water = WATER_CHOICES
            .iter()
            .position(|&name| f.is(c"water", name))
            .unwrap_or(0);
        window.combo(
            11,
            [
                wide_str!("Any").as_slice(),
                wide_str!("Low"),
                wide_str!("Medium"),
                wide_str!("High"),
            ],
            water as i32,
        )?;
        let zones: Vec<_> = (0..=13)
            .map(|i| {
                if i == 0 {
                    plant_wide("Any")
                } else {
                    plant_wide(&i.to_string())
                }
            })
            .collect();
        for (id, key) in [(12, c"zoneFrom"), (13, c"zoneTo")] {
            window.combo(
                id,
                zones.iter().map(Vec::as_slice),
                clamp(f.num(key), 0., 13.) as i32,
            )?;
        }
        let heights: Vec<_> = (0..PLANT_FEET.len())
            .map(|i| {
                if i == 0 {
                    plant_wide("Any")
                } else if self.metric {
                    plant_wide(&format!("{} m", PLANT_METRES[i]))
                } else {
                    plant_wide(&format!("{}'", PLANT_FEET[i]))
                }
            })
            .collect();
        for (id, key) in [(14, c"heightLow"), (15, c"heightHigh")] {
            window.combo(id, heights.iter().map(Vec::as_slice), f.num(key) as i32)?;
        }
        window.combo(
            25,
            [wide_str!("3D plant").as_slice(), wide_str!("Plant image")],
            i32::from(self.image),
        )?;
        window.check(18, f.flag(c"scientific"));
        for (index, criterion) in self.criteria.iter().enumerate() {
            let group = if criterion.group.is_empty() {
                f
            } else {
                f.field(criterion.group)
            };
            checks.check_row(index as i32, group.flag(&criterion.key));
        }
        Some(())
    }

    fn read_controls(&mut self, window: DialogWindow<'_>, checks: ReportList<'_>) -> Option<()> {
        let query = window
            .read_child(10, &mut [0; 256])
            .and_then(|s| CString::new(String::from_utf16_lossy(s)).ok())?;
        let mut f = self.filter.edit();
        f.set_text(c"query", &query);
        let water = window.combo_index(11).unwrap_or(0) as usize;
        f.set_text(
            c"water",
            WATER_CHOICES.get(water).copied().unwrap_or(c"any"),
        );
        for (id, key) in [(12, c"zoneFrom"), (13, c"zoneTo")] {
            f.set_number(key, f64::from(window.combo_index(id).unwrap_or(-1)));
        }
        f.set_flag(c"scientific", window.checked(18));
        for (index, criterion) in self.criteria.iter().enumerate() {
            let mut group = if criterion.group.is_empty() {
                f.reborrow()
            } else {
                f.ensure_object(criterion.group)
            };
            if checks.row_checked(index as i32) {
                group.set_flag(&criterion.key, true);
            } else {
                group.unset(&criterion.key);
            }
        }
        for (id, index, key) in [
            (14, c"heightLow", c"heightFrom"),
            (15, c"heightHigh", c"heightTo"),
        ] {
            let k = window.combo_index(id).unwrap_or(0) as usize;
            let inches = if self.metric {
                PLANT_METRES.get(k)? / 0.0254
            } else {
                PLANT_FEET.get(k)? * 12.
            };
            f.set_number(index, k as f64);
            f.set_number(key, inches);
        }
        self.image = window.combo_index(25) == Some(1);
        if !checks.live() {
            return None;
        }
        // Search settings also survive Cancel. Never borrow the shared
        // preference while sending messages that can open another chooser.
        PLANT_SEARCH.set(self.filter.view().duplicate());
        Some(())
    }

    fn ordered(&self, primary: &CStr) -> Vec<(usize, [u16; 128])> {
        let mut rows = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            if matches_plant(entry.species(), self.filter.view()) {
                let mut key = [0; 128];
                write_wide(&mut key, entry.species().text(primary));
                rows.push((i, key));
            }
        }
        crt_sort(&mut rows, |(i, a), (j, b)| {
            // SAFETY: each bounded sort key includes a terminator. Both
            // fixed arrays remain readable for the ordinal comparison.
            unsafe { CompareStringOrdinal(a.as_ptr().cast_mut(), -1, b.as_ptr().cast_mut(), -1, 1) }
                .cmp(&2)
                .then_with(|| {
                    self.entries[*i]
                        .model
                        .view()
                        .id()
                        .cmp(self.entries[*j].model.view().id())
                })
        });
        rows
    }

    /// # Safety
    /// Run on the editor thread with an initialized scene library.
    unsafe fn select(&mut self, window: DialogWindow<'_>, list: ReportList<'_>) {
        self.selected = list
            .selected()
            .and_then(|row| list.tag(row))
            .and_then(|tag| usize::try_from(tag).ok())
            .filter(|i| *i < self.entries.len());
        window.enable_child(1, self.selected.is_some());
        window.enable_child(23, self.selected.is_some());
        self.preview = CatalogPreview::default();
        if !window.is_live() {
            return;
        }
        if let Some(entry) = self.selected.and_then(|index| self.entries.get(index)) {
            let mut title = [0; 1536];
            write_wide(&mut title, &entry.hint);
            window.child_text(22, &title);
            if window.is_live() {
                // SAFETY: the chooser owns the snapshot until this dispatch returns.
                unsafe {
                    self.preview.load_object(entry.model.view());
                }
            }
        } else if self.matches == 0 {
            window.child_text(
                22,
                wide_str!("No plants match. Try clearing a search criterion."),
            );
        } else {
            window.child_text(22, wide_str!("Choose a plant."));
        }
        window.invalidate_child(21);
    }

    /// # Safety
    /// The controls and editor are live for the start of the callback.
    unsafe fn fill(
        &mut self,
        window: DialogWindow<'_>,
        checks: ReportList<'_>,
        list: ReportList<'_>,
    ) -> Option<()> {
        self.read_controls(window, checks)?;
        let redraw = list.refill()?;
        let scientific = self.filter.view().flag(c"scientific");
        let mut columns: [(&CStr, &[u16]); 2] = [
            (c"name", wide_str!("Common name")),
            (c"botanical", wide_str!("Scientific name")),
        ];
        if scientific {
            columns.swap(0, 1);
        }
        for (index, (_, title)) in columns.iter().enumerate() {
            list.set_column(index as i32, title);
        }
        let mut start = 0;
        let rows = self.ordered(columns[0].0);
        self.matches = rows.len();
        for (index, (key, name)) in rows.into_iter().enumerate() {
            let entry = self.entries.get(key)?;
            let row =
                list.insert_icon(i32::try_from(index).ok()?, &name, entry.image, key as i64)?;
            if Some(key) == self.selected {
                start = row;
            }
            let mut title = [0; 180];
            let sp = entry.species();
            write_wide(&mut title, sp.text(columns[1].0));
            list.set_cell(row, 1, &title);
            let zones = format!("{:.0} - {:.0}", zone_of(sp, 0), zone_of(sp, 1));
            list.set_cell(row, 2, &plant_wide(&zones));
        }
        if self.matches > 0 {
            list.select(start);
        }
        window.child_text(
            19,
            &plant_wide(&format!(
                "{} of {} plants match",
                self.matches,
                self.entries.len()
            )),
        );
        std::mem::drop(redraw);
        if !list.live() {
            return None;
        }
        // SAFETY: no row in the chooser borrows the scene library.
        unsafe {
            self.select(window, list);
        }
        Some(())
    }

    /// # Safety
    /// Use the unshared report in resource 216 on the editor thread.
    unsafe fn load_icons(&mut self, window: DialogWindow<'_>, list: ReportList<'_>) {
        if !list.live() {
            return;
        }
        // SAFETY: sample the dialog DPI while its registration is active.
        let side = unsafe { MulDiv(40, GetDpiForWindow(window.handle) as i32, 96) }.clamp(28, 96);
        let Some(mut images) = ReportImages::masked(side, 98) else {
            return;
        };
        // SAFETY: a private compatible DC is used for every draw. Release
        // the client DC before notifying the report control.
        if let Some(dc) = unsafe { ClientDc::acquire(window.handle) } {
            for entry in &mut self.entries {
                if let Some(bitmap) = unsafe { entry.icon(&dc, side) } {
                    entry.image = images.add(bitmap, 0xffffff);
                }
            }
        }
        // SAFETY: this empty control does not share or subclass its image list.
        if !unsafe { list.take_images(images) } {
            for entry in &mut self.entries {
                entry.image = -1;
            }
        }
    }

    /// # Safety
    /// Initialize only from WM_INITDIALOG of the registered chooser.
    unsafe fn init(
        &mut self,
        window: DialogWindow<'_>,
        checks: ReportList<'_>,
        list: ReportList<'_>,
    ) -> Option<()> {
        if self.image {
            window.title(wide_str!("Create Plant Image"));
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

        if !window.is_live() {
            return None;
        }
        // SAFETY: all layout descriptors have static lifetime.
        self.layout = unsafe { dialog_layout(window.handle, &anchors) };
        checks.configure_checks(false);
        if !checks.fixed_columns([wide_str!("Search criteria")], [155], &[]) {
            return None;
        }
        for (i, c) in self.criteria.iter().enumerate() {
            if checks.insert([&c.label], i as i64)? != i as i32 {
                return None;
            }
        }
        window.edit_limit(10, 255);
        // SAFETY: the resource declares control 10 as a Unicode edit.
        unsafe {
            window.edit_cue(10, wide_str!("Name or description"));
        }
        list.configure_grid(false);
        if !list.fixed_columns(
            [
                wide_str!("Common name"),
                wide_str!("Scientific name"),
                wide_str!("Zones"),
            ],
            [180, 174, 46],
            &[],
        ) {
            return None;
        }
        // SAFETY: both controls belong to resource 216 and creation has succeeded.
        unsafe {
            self.load_icons(window, list);
        }
        self.load_filters(window, checks)?;
        unsafe { self.fill(window, checks, list) }
    }

    /// # Safety
    /// Only the modal dispatcher calls this with system-provided notifications
    /// from the controls in resource 216. Recursive updates are ignored.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !window.is_live() {
            return 0;
        }
        if matches!(msg, 5 | 36) {
            // SAFETY: the static layout is valid across nested resize notifications.
            return i64::from(unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) });
        }
        if msg == 43 && wp == 21 {
            return i64::from(unsafe { self.preview.draw_control(window, 21, lp) });
        }
        if !matches!(msg, 272 | 273 | 78) {
            return 0;
        }
        let Some((checks, list)) =
            (unsafe { ReportList::attach(window, 16).zip(ReportList::attach(window, 20)) })
        else {
            if msg == 272 {
                window.end(false);
            }
            return 0;
        };
        if msg == 272 {
            if unsafe { self.init(window, checks, list) }.is_none() {
                window.end(false);
            }
        } else if msg == 78 {
            let source = match wp {
                16 => checks,
                20 => list,
                _ => return 0,
            };
            // SAFETY: the sender and code are checked before reading the
            // specific WM_NOTIFY payload, which stays live during this call.
            match unsafe { source.event(wp, lp) } {
                Some(ReportEvent::Changed) => {
                    let Some((_, selected, checked)) = (unsafe { source.state_change(lp) }) else {
                        return 0;
                    };
                    if wp == 16 && checked.is_some() {
                        unsafe {
                            self.fill(window, checks, list);
                        }
                    } else if wp == 20 && selected {
                        unsafe {
                            self.select(window, list);
                        }
                    }
                    return 0;
                }
                Some(ReportEvent::Click {
                    row, twice: true, ..
                }) if wp == 20 && self.selected.is_some() && list.selected() == Some(row) => {
                    window.end(true)
                }
                _ => return 0,
            }
        } else {
            match (wp as u16, (wp >> 16) as u16) {
                (2, _) => window.end(false),
                (1, _) if self.selected.is_some() => window.end(true),
                (25, 1) => self.image = window.combo_index(25) == Some(1),
                (23, _) => {
                    if let Some(copy) = self
                        .selected
                        .and_then(|i| self.entries.get(i)?.model.view().duplicate())
                    {
                        // SAFETY: the information dialog owns a separate snapshot.
                        unsafe {
                            show_species(window.handle, copy);
                        }
                    }
                }
                (17, _) => {
                    let scientific = self.filter.view().flag(c"scientific");
                    self.filter = json::Owned::empty_object();
                    self.filter.edit().set_flag(c"scientific", scientific);
                    if self.load_filters(window, checks).is_some() {
                        unsafe {
                            self.fill(window, checks, list);
                        }
                        window.focus_edit(10, false);
                    }
                }
                (10, 768) | (11..=15, 1) | (18, _) => unsafe {
                    self.fill(window, checks, list);
                },
                _ => return 0,
            }
        }
        1
    }
}

/// # Safety
/// The main window, drawing and library are live on the editor thread.
/// Reacquire them after both the modal call and the floor change.
unsafe fn choose_plant(cmd: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    // SAFETY: the form keeps no borrowed catalog or drawing entries.
    let chooser = unsafe {
        PlantChooser::read(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            app().item.get(),
            cmd,
        )
    };
    let (answer, chooser) =
        unsafe { run_form(app().main.get(), 216, chooser, PlantChooser::message) };
    if answer != 1 || !mark.current() {
        return;
    }
    let Some(chosen) = chooser.selected.and_then(|i| chooser.entries.get(i)) else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let level = first_site_floor(drawing);
    let Some(index) = drawing
        .field(c"levels")
        .child_index(level.as_ptr().cast_mut())
    else {
        return;
    };
    let floor = level.id().to_owned();
    if index != app().level.get() {
        // SAFETY: the index belongs to the current drawing. This may pump messages.
        unsafe {
            change_floor(index);
        }
    }
    if !mark.on_floor(index).current() {
        return;
    }
    // SAFETY: compare the chosen id and contents with the current library,
    // never a pointer retained by a dialog or a previous selection.
    let site = first_site_floor(unsafe { PlanRef::from_raw(plan()) });
    if site.id() != floor.as_c_str() {
        return;
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let item = lib.field(c"items").field(chosen.model.view().id());
    if item.is_null() || item.stamp(0) != chosen.stamp {
        return;
    }
    let mut opts = json::Owned::empty_object();
    opts.edit()
        .set_text(c"render", if chooser.image { c"image" } else { c"3d" });
    app().item.set(item.as_ptr().cast_mut());
    // SAFETY: start_variant takes ownership of the detached options.
    unsafe {
        start_variant(PLACE, cmd, opts.into_raw());
    }
}

fn hardiness_options(lib: PlanRef<'_>, current: i32) -> ChoicePrompt {
    let mut entries=vec![ListChoice::new(c"Not set",c"Clear the site's hardiness zone. The Plant Chooser uses this zone as its starting filter.",0,true)];
    for (index, z) in lib.field(c"plantZones").children().enumerate() {
        let zone = index as i32 + 1;
        let lo = z.num(c"minF");
        let hi = z.num(c"maxF");
        let count = lib
            .field(c"items")
            .children()
            .filter(|item| {
                let sp = item.field(c"plant");
                !sp.is_null()
                    && zone_of(sp, 0) <= f64::from(zone)
                    && zone_of(sp, 1) >= f64::from(zone)
            })
            .count();
        let label = CString::new(format!(
            "Zone {zone}     {lo:.0} to {hi:.0} F    ({:.1} to {:.1} C)     {count} plants",
            (lo - 32.) / 1.8,
            (hi - 32.) / 1.8
        ))
        .unwrap_or_default();
        entries.push(ListChoice::new(&label,c"Average annual extreme minimum temperature. Set this site's zone to filter plants that tolerate its winter lows.",zone,true));
    }
    ChoicePrompt::new(
        wide_str!("Plant Hardiness Zones"),
        entries,
        current,
        wide_str!("Set site zone"),
    )
}

/// # Safety
/// Called on the editor thread with a live owner, drawing and library.
unsafe fn hardiness_dialog() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let original = unsafe { PlanRef::from_raw(plan()) }.num(c"plantZone");
    let current = clamp(original, 0., 13.) as i32;
    let options = hardiness_options(unsafe { PlanRef::from_raw(scene_library().data) }, current);
    let selected = unsafe { options.show(null_mut()) };
    if !(0..=13).contains(&selected) || !mark.current() {
        return;
    }
    // SAFETY: the drawing has been validated after the prompt.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    if drawing.view().num(c"plantZone") != original {
        return;
    }
    PLANT_SEARCH.with_borrow_mut(|slot| {
        let mut search = slot.get_or_insert_with(json::Owned::empty_object).edit();
        search.set_number(c"zoneFrom", selected as f64);
        search.set_number(c"zoneTo", selected as f64);
    });
    if selected == current {
        return;
    }
    if selected == 0 {
        drawing.unset(c"plantZone");
    } else {
        drawing.set_number(c"plantZone", f64::from(selected));
    }
    unsafe {
        changed(true);
    }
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

#[test]
fn plant_chooser_owns_filtered_results_and_breaks_ties_by_id() {
    reset_plant_search();
    let mut library=json::Owned::from_bytes(br#"{"items":{"b":{"id":"b","plant":{"name":"Oak","botanical":"Red"}},"a":{"id":"a","plant":{"name":"OAK","botanical":"White"}}}}"#).unwrap();
    let selected = library
        .view()
        .field(c"items")
        .field(c"b")
        .as_ptr()
        .cast_mut();
    let mut chooser = PlantChooser::read(library.view(), PlanRef::empty(), selected, PLANT_IMAGE);
    library.edit().unset(c"items");
    assert_eq!(chooser.selected, Some(0));
    assert!(chooser.image);
    assert_eq!(chooser.ordered(c"name")[0].0, 1);
    assert_eq!(chooser.ordered(c"botanical")[0].0, 0);
    chooser.filter.edit().set_text(c"query", c"white");
    let rows = chooser.ordered(c"botanical");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, 1);
    assert_eq!(wide_content(&rows[0].1), wide_content(wide_str!("White")));
}
