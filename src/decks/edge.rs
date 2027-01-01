//! A continuous porch side can include several railing walls. Measurements
//! are along the room perimeter, including the opening for the steps.
use super::*;
use crate::design_preview::{caption, key, panel, split, warning, Plot};
use std::cell::RefCell;

pub(super) const MAX_POSTS: usize = 128;
const CLEARANCE: f64 = 2.25;
const AUTO: &CStr = c"auto";
const CUSTOM: &CStr = c"custom";
const EVEN: &CStr = c"even";
const ENDS: &CStr = c"ends";

#[derive(Clone)]
struct Member {
    index: i32,
    a: V,
    b: V,
    reverse: bool,
    step: bool,
    slot: bool,
    open: bool,
    beam: bool,
    spacing: f64,
    posts: bool,
    locked: bool,
}

#[derive(Clone)]
struct Run {
    members: Vec<Member>,
    a: V,
    b: V,
    axis: V,
    out: V,
    len: f64,
    base: f64,
    top: f64,
    grade: f64,
    beam_height: f64,
    thickness: f64,
    initial: Layout,
}

#[derive(Clone, PartialEq)]
struct Layout {
    steps: bool,
    width: f64,
    reverse: bool,
    offset: f64,
    beam: bool,
    layout: &'static CStr,
    posts: Vec<f64>,
    selected: usize,
}

impl Layout {
    fn span(&self) -> f64 {
        self.width + 2. * CLEARANCE
    }
    fn start(&self, len: f64) -> f64 {
        if self.reverse {
            len - self.span() - self.offset
        } else {
            self.offset
        }
    }
    fn open(&self, len: f64) -> (f64, f64) {
        let start = self.start(len);
        (start, start + self.span())
    }
    fn position(&self) -> f64 {
        self.posts.get(self.selected).copied().unwrap_or(0.)
    }
    fn distribute(&mut self, count: usize, len: f64) {
        let ends = self.layout == ENDS && count >= 2;
        self.posts = (0..count)
            .map(|j| {
                if ends {
                    len * j as f64 / (count - 1) as f64
                } else {
                    len * (j + 1) as f64 / (count + 1) as f64
                }
            })
            .collect();
    }
    fn add_post(&mut self, len: f64) {
        if self.posts.len() >= MAX_POSTS {
            return;
        }
        let mut cuts = self.posts.clone();
        cuts.extend([0., len]);
        if self.steps {
            let (a, b) = self.open(len);
            cuts.extend([a, b]);
        }
        cuts.sort_by(f64::total_cmp);
        let (a, b) = self.open(len);
        let pos = cuts
            .windows(2)
            .filter(|p| !self.steps || p[1] <= a || p[0] >= b)
            .max_by(|x, y| (x[1] - x[0]).total_cmp(&(y[1] - y[0])))
            .map_or(0., |x| (x[0] + x[1]) * 0.5);
        self.selected = self.posts.len();
        self.posts.push(pos);
        self.layout = CUSTOM;
    }

    fn write(&self, mut row: PlanEdit<'_>) {
        row.set_flag(c"steps", self.steps);
        row.set_number(c"width", self.width);
        row.set_text(c"end", if self.reverse { c"b" } else { c"a" });
        row.set_number(c"offset", self.offset);
        row.set_flag(c"beam", self.beam);
        row.set_text(c"layout", self.layout);
        row.set_number(c"count", self.posts.len() as f64);
        row.set_number(c"pick", (self.selected + 1) as f64);
        row.set_number(c"pos", self.position());
    }
}

impl Run {
    fn at(&self, x: f64, y: f64) -> V {
        add(self.a, add(mul(self.axis, x), mul(self.out, y)))
    }
    fn step_index(&self) -> Option<i32> {
        self.members.iter().find(|m| m.step).map(|m| m.index)
    }
    fn depth(&self) -> f64 {
        11. * (((self.top - self.grade) / 7.75 - 1e-9)
            .ceil()
            .clamp(1., 512.)
            - 1.)
    }
    fn stairs_fit(&self) -> bool {
        self.top - self.grade > 3. && self.len >= 18. + 2. * CLEARANCE
    }
    fn issue(&self, l: &Layout) -> Option<&'static [u16]> {
        let (left, right) = l.open(self.len);
        if l.steps
            && (!self.stairs_fit()
                || left < -0.001
                || right > self.len + 0.001
                || left > 0.001 && left < 1.
                || right < self.len - 0.001 && self.len - right < 1.)
        {
            return Some(wide_str!("Keep the stair opening inside this edge. Leave at least one inch of rail or set the offset to zero."));
        }
        for (i, &p) in l.posts.iter().enumerate() {
            if p < 0. || p > self.len + 0.001 {
                return Some(wide_str!(
                    "A post lies outside this edge. Change its offset from A."
                ));
            }
            if l.steps && p > left + 0.01 && p < right - 0.01 {
                return Some(wide_str!("A post blocks the stair opening. Move it on the Posts page or move the opening."));
            }
            if l.posts[..i].iter().any(|&q| (p - q).abs() < 5.5 - 0.001) {
                return Some(wide_str!("Posts overlap. Change their count or offsets."));
            }
        }
        None
    }

    fn collect(
        lib: PlanRef<'_>,
        drawing: PlanRef<'_>,
        graph: FaceView<'_>,
        room: i32,
    ) -> Vec<Self> {
        let Some(r) = graph.room(room) else {
            return Vec::new();
        };
        let tag = drawing.field(c"roomTags").resolve_child(r.tag);
        let Some(kind) = room_platform_kind(lib, drawing, tag) else {
            return Vec::new();
        };
        let floor = drawing.field(c"levels").find_id(tag.text(c"levelId"));
        let base = floor.num(c"elevation");
        let top = base + deck_elevation(tag, kind);
        let grade = finished_grade(drawing);
        let faces = DeckFaces {
            plan: drawing,
            graph,
        };
        let walls = drawing.field(c"walls");
        let mut sides: Vec<Vec<Member>> = Vec::new();
        let aligned = |a: &Member, b: &Member| {
            dist(a.b, b.a) < 0.1 && dot(unit(sub(a.b, a.a)), unit(sub(b.b, b.a))) > 0.9999999
        };
        for &k in graph.boundary_edges(room) {
            let Some((s, a, b)) = graph.directed(k) else {
                continue;
            };
            let e = faces.side(s);
            let w = e.wall;
            if !w.is(c"kind", c"deck-railing") || w.field(c"deckRail").is(c"edge", c"gate") {
                continue;
            }
            let Some(index) = walls.child_index(s.wall) else {
                continue;
            };
            let bay = bay_context(lib, faces, e, base);
            let cfg = w.field(c"deckRail");
            let part = Member {
                index,
                a,
                b,
                reverse: dot(sub(b, a), w.direction()) < 0.,
                step: bay.steps,
                slot: cfg.flag(c"stairSlot"),
                open: cfg.is(c"edge", c"open"),
                beam: bay.beam,
                spacing: bay.spacing,
                posts: bay.overhead,
                locked: group_locked(lib, drawing, c"walls", w)
                    || (dist(a, b) - length(w.direction())).abs() > 0.1
                    || [c"openings", c"wallRegions"].iter().any(|&group| {
                        drawing
                            .field(group)
                            .children()
                            .any(|o| o.is(c"wallId", w.id()))
                    }),
            };
            if let Some(last) = sides
                .last_mut()
                .filter(|rows| aligned(rows.last().unwrap(), &part))
            {
                last.push(part);
            } else {
                sides.push(vec![part]);
            }
        }
        if sides.len() > 1 && aligned(sides.last().unwrap().last().unwrap(), &sides[0][0]) {
            let mut tail = sides.pop().unwrap();
            tail.append(&mut sides[0]);
            sides[0] = tail;
        }
        let mut runs = Vec::new();
        for members in sides {
            let a = members[0].a;
            let b = members.last().unwrap().b;
            let axis = unit(sub(b, a));
            let len = dist(a, b);
            if len < 5.5 || members.iter().filter(|m| m.step).count() > 1 {
                continue;
            }
            let slot = members
                .iter()
                .find(|m| m.step)
                .or_else(|| members.iter().find(|m| m.slot));
            let width = slot
                .map_or(60_f64.min(len - 2. * CLEARANCE), |m| {
                    dist(m.a, m.b) - 2. * CLEARANCE
                })
                .max(18.);
            let offset = slot.map_or(((len - width) * 0.5 - CLEARANCE).max(0.), |m| dist(a, m.a));
            let mut posts = Vec::new();
            for m in &members {
                if !m.posts {
                    continue;
                }
                let wall = walls.at(m.index);
                let array = wall.field(c"deckRail").field(c"postOffsets");
                if array.kind() == ARRAY {
                    posts.extend(
                        array.children().take(MAX_POSTS).map(|x| {
                            dot(sub(wall.along(x.scalar_number()), a), axis).clamp(0., len)
                        }),
                    );
                } else {
                    let draft = deck_rails(lib, drawing, wall, Some(graph));
                    posts.extend(
                        draft
                            .parts
                            .iter()
                            .filter(|part| part.type_ == DK_COLUMN)
                            .map(|part| {
                                dot(sub(mul(add(part.q[0], part.q[2]), 0.5), a), axis)
                                    .clamp(0., len)
                            }),
                    );
                }
            }
            posts.sort_by(f64::total_cmp);
            posts.dedup_by(|x, y| (*x - *y).abs() < 0.01);
            let first = walls.at(members[0].index);
            let layout = if members
                .iter()
                .all(|m| !walls.at(m.index).field(c"deckRail").has(c"postOffsets"))
            {
                AUTO
            } else {
                match first.field(c"deckRail").text(c"postLayout").to_bytes() {
                    b"even" => EVEN,
                    b"ends" => ENDS,
                    _ => CUSTOM,
                }
            };
            let initial = Layout {
                steps: slot.is_some_and(|m| m.step) && top - grade > 3.,
                width,
                reverse: false,
                offset,
                beam: members.iter().any(|m| m.beam),
                layout,
                posts,
                selected: 0,
            };
            runs.push(Self {
                members,
                a,
                b,
                axis,
                out: mul(perp(axis), -1.),
                len,
                base,
                top,
                grade,
                beam_height: base + floor.num(c"height"),
                thickness: first.num(c"thickness"),
                initial,
            });
        }
        runs
    }
}

#[derive(Clone, Copy)]
struct Piece {
    member: usize,
    lo: f64,
    hi: f64,
    new: bool,
    step: bool,
}

impl Run {
    // Preserve the stair wall and the two side walls when moving the opening.
    // A removed opening keeps its place as a normal, reusable railing bay.
    fn pieces(&self, l: &Layout) -> Vec<Piece> {
        let rows = &self.members;
        if !l.steps {
            return rows
                .iter()
                .enumerate()
                .map(|(i, m)| Piece {
                    member: i,
                    lo: dist(self.a, m.a),
                    hi: dist(self.a, m.b),
                    new: false,
                    step: false,
                })
                .collect();
        }
        let (left, right) = l.open(self.len);
        let mid = (left + right) * 0.5;
        let chosen = rows
            .iter()
            .position(|m| m.step)
            .or_else(|| rows.iter().position(|m| m.slot))
            .or_else(|| rows.iter().position(|m| dist(self.a, m.b) >= mid))
            .unwrap_or(0);
        let mut pieces = Vec::new();
        if left > 0.001 {
            if chosen == 0 {
                pieces.push(Piece {
                    member: 0,
                    lo: 0.,
                    hi: left,
                    new: true,
                    step: false,
                });
            } else {
                let scale = left / dist(self.a, rows[chosen].a);
                for (i, m) in rows[..chosen].iter().enumerate() {
                    pieces.push(Piece {
                        member: i,
                        lo: dist(self.a, m.a) * scale,
                        hi: dist(self.a, m.b) * scale,
                        new: false,
                        step: false,
                    });
                }
            }
        }
        pieces.push(Piece {
            member: chosen,
            lo: left.max(0.),
            hi: right.min(self.len),
            new: false,
            step: true,
        });
        if self.len - right > 0.001 {
            if chosen + 1 == rows.len() {
                pieces.push(Piece {
                    member: chosen,
                    lo: right,
                    hi: self.len,
                    new: true,
                    step: false,
                });
            } else {
                let scale = (self.len - right) / dist(self.b, rows[chosen].b);
                for (i, m) in rows.iter().enumerate().skip(chosen + 1) {
                    pieces.push(Piece {
                        member: i,
                        lo: self.len - dist(self.b, m.a) * scale,
                        hi: self.len - dist(self.b, m.b) * scale,
                        new: false,
                        step: false,
                    });
                }
            }
        }
        pieces
    }

    fn automatic(&self, l: &Layout) -> Vec<f64> {
        if l.steps == self.initial.steps
            && (!l.steps
                || (l.start(self.len) - self.initial.offset).abs() < 0.001
                    && (l.width - self.initial.width).abs() < 0.001)
            && self.initial.layout == AUTO
        {
            return self.initial.posts.clone();
        }
        let mut posts = Vec::new();
        for piece in self.pieces(l) {
            let m = &self.members[piece.member];
            if !m.posts {
                continue;
            }
            let n = (((piece.hi - piece.lo) / m.spacing - 1e-9).ceil() as i32).clamp(1, 2048);
            for j in 0..=n {
                let x = piece.lo + (piece.hi - piece.lo) * f64::from(j) / f64::from(n);
                if posts.last().is_none_or(|&q: &f64| (q - x).abs() > 0.01) {
                    posts.push(x);
                }
                if posts.len() > MAX_POSTS {
                    return posts;
                }
            }
        }
        posts
    }

    fn apply(&self, model: &mut PlanEdit<'_>, l: &Layout, removed: &mut Vec<i32>) -> Option<()> {
        let opening = l.steps != self.initial.steps
            || l.steps
                && ((l.start(self.len) - self.initial.offset).abs() > 0.001
                    || (l.width - self.initial.width).abs() > 0.001);
        let beam = l.beam != self.initial.beam;
        let posts = l.layout != self.initial.layout || l.posts != self.initial.posts;
        if !opening && !beam && !posts {
            return Some(());
        }
        if self.issue(l).is_some() || self.members.iter().any(|m| m.locked) {
            return None;
        }
        let pieces = self.pieces(l);
        let ordinary = self
            .members
            .iter()
            .find(|m| !m.step)
            .map_or(self.top - self.grade <= 30., |m| m.open);
        let mut used = vec![false; self.members.len()];
        let mut claimed = vec![false; l.posts.len()];
        for piece in pieces {
            let m = &self.members[piece.member];
            let k = if piece.new {
                let k = copy_entity(model, c"walls", m.index)?;
                let rows = model.view().field(c"walls");
                let old = rows.at(m.index).id().to_owned();
                let id = rows.at(k).id().to_owned();
                copy_paint(model.field(c"materials"), &old, &id);
                k
            } else {
                used[piece.member] = true;
                m.index
            };
            let mut wall = model.field(c"walls").into_at(k);
            if opening {
                let (lo, hi) = if m.reverse {
                    (piece.hi, piece.lo)
                } else {
                    (piece.lo, piece.hi)
                };
                if (hi - lo).abs() < 0.99 {
                    return None;
                }
                wall.set_point(c"a", self.at(lo, 0.));
                wall.set_point(c"b", self.at(hi, 0.));
            }
            let mut cfg = wall.ensure_object(c"deckRail");
            if opening {
                if piece.step {
                    if !m.step {
                        cfg.set_flag(c"priorOpen", m.open);
                    }
                    cfg.set_text(c"edge", c"steps");
                    cfg.set_flag(c"stairSlot", true);
                } else if m.step || piece.new {
                    let open = cfg
                        .view()
                        .option(c"priorOpen", if m.step { ordinary } else { m.open });
                    cfg.set_text(c"edge", if open { c"open" } else { c"railing" });
                    cfg.unset(c"priorOpen");
                    if piece.new {
                        cfg.unset(c"stairSlot");
                    } else {
                        cfg.set_flag(c"stairSlot", true);
                    }
                }
            }
            if beam || posts || piece.new {
                cfg.set_flag(c"beam", if beam { l.beam } else { m.beam });
            }
            if l.layout != AUTO && (posts || opening) {
                let mut here = Vec::new();
                for (i, &pos) in l.posts.iter().enumerate() {
                    if !claimed[i] && pos >= piece.lo - 0.001 && pos <= piece.hi + 0.001 {
                        here.push(if m.reverse {
                            piece.hi - pos
                        } else {
                            pos - piece.lo
                        });
                        claimed[i] = true;
                    }
                }
                cfg.set_flag(c"postToBeam", true);
                cfg.set_text(c"postLayout", l.layout);
                cfg.set_numbers(c"postOffsets", &here);
            } else if l.layout == AUTO && self.initial.layout != AUTO {
                cfg.unset(c"postLayout");
                cfg.unset(c"postOffsets");
            }
        }
        for (i, m) in self.members.iter().enumerate() {
            if !used[i] {
                removed.push(m.index);
            }
        }
        Some(())
    }

    fn update(&self, previous: &Layout, row: PlanRef<'_>) -> Layout {
        let mut l = previous.clone();
        l.steps = row.flag(c"steps");
        l.width = row.num(c"width");
        l.beam = row.flag(c"beam");
        l.reverse = row.is(c"end", c"b");
        l.offset = if previous.reverse != l.reverse {
            (self.len - l.span() - previous.offset).max(0.)
        } else {
            row.num(c"offset")
        };
        let count = (row.num(c"count") as usize).min(MAX_POSTS);
        let chosen = (row.num(c"pick") as usize).saturating_sub(1);
        let movement = (row.num(c"pos") - previous.position()).abs() > 0.001;
        l.layout = match row.text(c"layout").to_bytes() {
            b"even" => EVEN,
            b"ends" => ENDS,
            b"auto" => AUTO,
            _ => CUSTOM,
        };
        if row.flag(c"add") {
            l.add_post(self.len);
        } else if row.flag(c"remove") && l.selected < l.posts.len() {
            l.posts.remove(l.selected);
            l.layout = CUSTOM;
        } else if count != previous.posts.len() {
            if l.layout != ENDS {
                l.layout = EVEN;
            }
            l.distribute(count, self.len);
        } else if l.layout != previous.layout && (l.layout == EVEN || l.layout == ENDS) {
            l.distribute(count, self.len);
        } else if chosen != previous.selected {
            l.selected = chosen;
        } else if movement && l.selected < l.posts.len() {
            l.posts[l.selected] = row.num(c"pos");
            l.layout = CUSTOM;
        }
        if l.layout == AUTO {
            l.posts = self.automatic(&l);
        }
        l.selected = l.selected.min(l.posts.len().saturating_sub(1));
        l
    }
}

struct Page {
    run: Run,
    name: CString,
    title: Vec<u16>,
    posts: Vec<u16>,
    layout: RefCell<Layout>,
}

impl Page {
    fn new(run: Run, i: usize) -> Self {
        Self {
            layout: RefCell::new(run.initial.clone()),
            run,
            name: key(format!("edge{i}")),
            title: caption(&format!("Edge {}", i + 1)),
            posts: caption(&format!("Posts {}", i + 1)),
        }
    }
    fn field(&self, f: &str) -> CString {
        key(format!("{}.{f}", self.name.to_string_lossy()))
    }
    fn fields(&self, fields: &mut InspectorFields) {
        let edge = &self.title;
        let post = &self.posts;
        fields.add(
            edge,
            &self.field("steps"),
            wide_str!("Stairs and landing"),
            CHECK_BOX,
        );
        fields
            .add(
                edge,
                &self.field("width"),
                wide_str!("Clear stair width"),
                POSITIVE,
            )
            .range(60., 18., 1200.);
        fields
            .add(
                edge,
                &self.field("end"),
                wide_str!("Measure opening from"),
                CHOICE,
            )
            .options(c"a=End A|b=End B");
        fields
            .add(
                edge,
                &self.field("offset"),
                wide_str!("Opening offset"),
                DISTANCE,
            )
            .range(0., 0., 100000.);
        fields.add(
            edge,
            &self.field("beam"),
            wide_str!("Continuous overhead beam"),
            CHECK_BOX,
        );
        fields.add(
            edge,
            &self.field("length"),
            wide_str!("Full edge length"),
            READ_FIELD,
        );
        fields.add(
            edge,
            &self.field("summary"),
            wide_str!("Post layout"),
            READ_FIELD,
        );
        fields.add(post,&self.field("layout"),wide_str!("Spacing on full edge"),CHOICE)
            .options(c"auto=Use railing spacing|even=Equal spaces between ends|ends=Equal, including both ends|custom=Individual positions");
        fields
            .add(post, &self.field("count"), wide_str!("Post count"), INTEGER)
            .range(0., 0., MAX_POSTS as f64);
        fields
            .add(
                post,
                &self.field("pick"),
                wide_str!("Edit post number"),
                INTEGER,
            )
            .range(1., 1., MAX_POSTS as f64);
        fields
            .add(
                post,
                &self.field("pos"),
                wide_str!("Post center from A"),
                DISTANCE,
            )
            .range(0., 0., 100000.);
        fields
            .add(
                post,
                &self.field("add"),
                wide_str!("Largest free space"),
                ACTION_FIELD,
            )
            .options(c"Add post");
        fields
            .add(
                post,
                &self.field("remove"),
                wide_str!("Selected post"),
                ACTION_FIELD,
            )
            .options(c"Remove post");
    }

    fn write(&self, mut row: PlanEdit<'_>, units: LengthFormat) {
        let l = self.layout.borrow();
        l.write(row.reborrow());
        row.set_text(c"length", &key(units.text(self.run.len).into_owned()));
        row.set_text(
            c"summary",
            &key(format!(
                "{} posts. See {}",
                l.posts.len(),
                String::from_utf16_lossy(&self.posts[..self.posts.len() - 1])
            )),
        );
    }

    fn update(
        &self,
        ui: &InspectorUpdate,
        initial: PlanRef<'_>,
        draft: &mut json::Owned,
        units: LengthFormat,
    ) {
        let run = &self.run;
        let layout = run.update(&self.layout.borrow(), draft.view().field(&self.name));
        let posts = layout.posts.len();
        let steps = layout.steps;
        self.layout.replace(layout);
        self.write(draft.edit().field(&self.name), units);
        for k in ["end", "offset", "layout", "count", "pick", "pos", "summary"] {
            ui.sync(initial, draft.view(), &self.field(k));
        }
        let unlocked = !run.members.iter().any(|m| m.locked);
        for k in [
            "steps", "width", "end", "offset", "beam", "layout", "count", "pick", "pos", "add",
            "remove",
        ] {
            let available = match k {
                "steps" => run.stairs_fit(),
                "width" | "offset" | "end" => steps,
                "pick" | "pos" | "remove" => posts > 0,
                "add" => posts < MAX_POSTS,
                _ => true,
            };
            ui.enable_input(&self.field(k), available && unlocked);
        }
    }
}

struct Edit {
    source: json::Owned,
    initial: json::Owned,
    pages: Vec<Page>,
    active: Cell<usize>,
    outline: Vec<V>,
    tag: i32,
    new: bool,
}

fn capture(source: PlanRef<'_>) -> json::Owned {
    let mut data = json::Owned::empty_object();
    for group in [
        c"walls",
        c"roomTags",
        c"levels",
        c"settings",
        c"foundation",
        c"openings",
        c"materials",
        c"objectLayers",
        c"layerLocks",
        c"wallRegions",
        c"roomTypeEdits",
        c"layers",
        c"layerSets",
        c"activeLayerSet",
        c"roomTypes",
        c"wallTypes",
    ] {
        data.edit().copy_field(source, group);
    }
    data
}

impl Edit {
    fn prepare(
        lib: PlanRef<'_>,
        source: json::Owned,
        tag: i32,
        selected: Option<i32>,
        new: bool,
        moved: Option<f64>,
    ) -> Option<Self> {
        let plan = source.view();
        let item = plan.field(c"roomTags").at(tag);
        let graph = DetectedFaces::new(plan, item.text(c"levelId"));
        let faces = FaceView::detected(&graph);
        let room = faces
            .rooms()
            .iter()
            .position(|r| item.same_node(plan.field(c"roomTags").resolve_child(r.tag)))?
            as i32;
        let outline = faces.corners(room).to_vec();
        let mut runs = Run::collect(lib, plan, faces, room);
        if runs.is_empty() {
            return None;
        }
        // Put the selected side or generated stairs first. The small plan
        // identifies this edge even on an irregular or rotated porch.
        runs.sort_by(|a, b| {
            let rank = |r: &Run| {
                if selected.is_some_and(|k| r.members.iter().any(|m| m.index == k)) {
                    2
                } else if r.initial.steps {
                    1
                } else {
                    0
                }
            };
            rank(b).cmp(&rank(a)).then_with(|| b.len.total_cmp(&a.len))
        });
        if let Some(k) = selected {
            if !runs[0].members.iter().any(|m| m.index == k)
                || runs[0].members.iter().any(|m| m.locked)
            {
                return None;
            }
        }
        if moved.is_some() {
            runs.truncate(1);
        }
        let mut initial = json::Owned::empty_object();
        let pages: Vec<_> = runs
            .into_iter()
            .enumerate()
            .map(|(i, r)| Page::new(r, i))
            .collect();
        for (i, page) in pages.iter().enumerate() {
            if i == 0 {
                if let Some(offset) = moved {
                    let mut layout = page.layout.borrow_mut();
                    layout.offset = offset;
                    if layout.layout == AUTO {
                        layout.posts = page.run.automatic(&layout);
                    }
                }
            }
            page.write(
                initial.edit().ensure_object(&page.name),
                LengthFormat::of(plan),
            );
        }
        Some(Self {
            source,
            initial,
            pages,
            active: Cell::new(0),
            outline,
            tag,
            new,
        })
    }

    fn issue(&self) -> Option<&'static [u16]> {
        self.pages.iter().find_map(|p| {
            let l = p.layout.borrow();
            if *l != p.run.initial {
                p.run.issue(&l)
            } else {
                None
            }
        })
    }

    fn proposed(mut self, lib: PlanRef<'_>) -> Option<json::Owned> {
        if self.issue().is_some() {
            return None;
        }
        let mut removed = Vec::new();
        let mut work = self.source.edit();
        for page in &self.pages {
            page.run
                .apply(&mut work, &page.layout.borrow(), &mut removed)?;
        }
        removed.sort_unstable();
        removed.dedup();
        for i in removed.iter().rev() {
            if !erase_row(lib, &mut work, c"walls", *i) {
                return None;
            }
        }
        // A junction that cannot be represented by the room detector must
        // never silently turn a porch into disconnected walls.
        let p = work.view();
        let tag = p.field(c"roomTags").at(self.tag);
        let graph = DetectedFaces::new(p, tag.text(c"levelId"));
        let faces = FaceView::detected(&graph);
        let room = faces
            .rooms()
            .iter()
            .position(|r| tag.same_node(p.field(c"roomTags").resolve_child(r.tag)))?;
        if (outline_area(faces.corners(room as i32)) - outline_area(&self.outline)).abs() > 0.5 {
            return None;
        }
        Some(self.source)
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT) {
        let i = self.active.get();
        let Some(page) = self.pages.get(i) else {
            return;
        };
        let l = page.layout.borrow();
        let side = &page.run;
        let units = LengthFormat::of(self.source.view());
        let (left, right) = l.open(side.len);
        let invalid = side.issue(&l);
        let msg = if side.members.iter().any(|m| m.locked) {
            "Read only. Check locked walls, openings or intersecting railings.".to_string()
        } else if let Some(msg) = invalid {
            String::from_utf16_lossy(&msg[..msg.len() - 1])
        } else if !side.stairs_fit() {
            "No stairs. This edge is too short or the porch is at grade.".into()
        } else if l.steps {
            format!(
                "Opening from A {}   /   B {}. Landing and rails move together.",
                units.text(left),
                units.text(side.len - right)
            )
        } else {
            "No stairs. The full edge remains available for posts.".into()
        };
        let title = format!(
            "Edge {}   /   {} posts   /   {}",
            i + 1,
            l.posts.len(),
            if l.beam { "Beam on" } else { "Beam off" }
        );
        let Some(bounds) = panel(dc, r, &title, &msg, invalid.is_some()) else {
            return;
        };
        let colors = ui_colors();
        let (plan, front) = split(bounds, 0.53);
        let axis = |x, y| side.at(x, y);
        let depth = side.depth();
        let thickness = side.thickness * 0.5;
        let (lo, hi) = (left + CLEARANCE, right - CLEARANCE);
        let pad = |x, y| axis(x, thickness + depth + y);
        let landing = [
            pad(lo - 6., 0.),
            pad(hi + 6., 0.),
            pad(hi + 6., 36.),
            pad(lo - 6., 36.),
        ];
        let selected = colors.accent;
        let stair = if invalid.is_some() {
            warning()
        } else {
            selected
        };
        let ext = if l.steps { &landing[..] } else { &[] };
        let Some(plot) = Plot::fit(plan, self.outline.iter().chain(ext).copied()) else {
            return;
        };
        plot.polygon(dc, &self.outline, colors.border, colors.chrome);
        plot.line(dc, side.a, side.b, selected, 3);
        if l.steps {
            plot.polygon(dc, &landing, stair, colors.raised);
            for j in 0..=(depth / 11.) as i32 {
                let y = thickness + 11. * j as f64;
                plot.line(dc, axis(lo, y), axis(hi, y), stair, 1);
            }
            for x in [lo, hi] {
                plot.line(dc, axis(x, thickness), pad(x, 0.), stair, 2);
            }
            plot.line(dc, axis(left, 0.), axis(right, 0.), colors.field, 3);
        }
        for &x in &l.posts {
            plot.dot(dc, axis(x, 0.), colors.text, 3);
        }
        plot.label(dc, axis(0., -12.), colors.text, "A");
        plot.label(dc, axis(side.len, -12.), colors.text, "B");
        let h = side.beam_height - side.top;
        let grade = side.top - side.grade;
        let Some(plot) = Plot::fit(front, [v(-12., -h - 5.), v(side.len + 12., grade + 10.)])
        else {
            return;
        };
        plot.line(dc, v(0., 0.), v(side.len, 0.), colors.text, 2);
        plot.line(dc, v(0., grade), v(side.len, grade), colors.border, 1);
        if l.beam {
            plot.line(dc, v(0., -h), v(side.len, -h), selected, 5);
        }
        for seg in side.pieces(&l) {
            if !seg.step && !side.members[seg.member].open {
                plot.line(dc, v(seg.lo, -36.), v(seg.hi, -36.), colors.muted, 2);
                let n = ((seg.hi - seg.lo) / 6.).ceil().clamp(1., 300.) as usize;
                for j in 0..=n {
                    let x = seg.lo + (seg.hi - seg.lo) * j as f64 / n as f64;
                    plot.line(dc, v(x, -36.), v(x, 0.), colors.border, 1);
                }
            }
        }
        if l.steps {
            let count = (depth / 11.) as i32 + 1;
            for j in 0..=count {
                let y = grade * j as f64 / count as f64;
                plot.line(dc, v(lo, y), v(hi, y), stair, 1);
            }
            plot.line(dc, v(lo - 6., grade), v(hi + 6., grade), stair, 4);
        }
        for (j, &x) in l.posts.iter().enumerate() {
            let ink = if l.steps && x > left + 0.01 && x < right - 0.01 {
                warning()
            } else if j == l.selected {
                selected
            } else {
                colors.text
            };
            plot.line(dc, v(x, 0.), v(x, -h), ink, 4);
            if j == l.selected || l.posts.len() <= 8 {
                let marker = v(x, -h * 0.64);
                let radius = (dc.text_height() * 2 / 3).max(7);
                plot.dot(dc, marker, ink, radius);
                plot.label(dc, marker, colors.field, &(j + 1).to_string());
            }
        }
        plot.label(dc, v(0., grade + 7.), colors.text, "A");
        plot.label(dc, v(side.len, grade + 7.), colors.text, "B");
    }
}

unsafe extern "C" fn diagram(dc: *mut c_void, r: tagRECT, _draft: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<Edit>::lookup(token) else {
        return;
    };
    if let Some(mut canvas) = unsafe { SavedDc::save(dc) } {
        state.paint(&mut canvas, r);
    }
}

unsafe extern "C" fn fields_changed(h: *mut c_void, changes: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<Edit>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, token) else {
        return;
    };
    let initial = state.initial.view();
    let Some(mut draft) = ui.draft(initial) else {
        return;
    };
    for (i, page) in state.pages.iter().enumerate() {
        if ui.on_page(&page.title) || ui.on_page(&page.posts) {
            state.active.set(i);
            page.update(
                &ui,
                initial,
                &mut draft,
                LengthFormat::of(state.source.view()),
            );
            break;
        }
    }
    let issue = state.issue();
    // Keep page navigation available to resolve e.g. a post in the opening.
    ui.allow_accept(issue.is_none());
    ui.hint(issue.unwrap_or(wide_str!("Use Edge for stairs and beam, Posts for count and position. A and B are marked in both views.")));
}

unsafe fn review(edit: Edit) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let tool = tool_generation();
    let Some(mut draft) = edit.initial.view().duplicate() else {
        return;
    };
    let state = Rc::new(edit);
    let mut fields = InspectorFields::default();
    for page in &state.pages {
        page.fields(&mut fields);
    }
    let Some(token) = InspectorContext::register(state.clone()) else {
        return;
    };
    let options=Inspector{
        context:token.token(),diagram:Some(diagram),on_edit:Some(fields_changed),
        initial_page:wide_ptr!("Edge 1"),
        help:wide_ptr!("The upper plan and lower elevation show the complete highlighted edge. The opening is the stair width plus 2 1/4 inches per side for rail clearance. Choose A or B to change the reference end without moving the stairs. Equal spaces divides the entire edge, including the opening. To position a post, choose its number and enter its distance from A. Zero posts leaves the beam unchanged."),
        ..Default::default()
    };
    if !unsafe { fields.edit_using(wide_str!("Porch Edges and Stairs"), &mut draft, options) }
        || tool != tool_generation()
        || !unsafe { mark.current() }
        || state.issue().is_some()
    {
        return;
    }
    std::mem::drop(token);
    let Ok(state) = Rc::try_unwrap(state) else {
        return;
    };
    let new = state.new;
    let tag = state.tag;
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(mut proposal) = state.proposed(lib) else {
        unsafe {
            notice(wide_ptr!("The proposed walls would break the porch outline. Check the edge length, stair offset and nearby wall junctions. Nothing changed."))
        };
        return;
    };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let mut dirty = false;
    for group in [c"walls", c"roomTags", c"materials", c"objectLayers"] {
        let target = proposal.view().field(group);
        if target.is_null() || target.same_value(drawing.view().field(group)) {
            continue;
        }
        if target.kind() == ARRAY {
            let mut rows = json::Owned::empty_array();
            if proposal.edit().field(group).swap_contents(&mut rows) {
                apply_reviewed_rows(lib, &mut drawing, group, rows);
            }
        } else {
            drawing.copy_field(proposal.view(), group);
        }
        dirty = true;
    }
    if new {
        let selected = drawing.field(c"roomTags").at(tag).as_mut_ptr();
        unsafe { select_one(selected) };
    }
    if dirty {
        unsafe { changed(true) };
    }
}

pub(super) unsafe fn create(level: i32, outline: &[V], options: PlanRef<'_>) {
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut model = capture(unsafe { PlanRef::from_raw(plan()) });
    let result = build_platform(
        library,
        &mut model.edit(),
        level,
        c"porch",
        outline,
        options,
    )
    .and_then(|tag| Edit::prepare(library, model, tag, None, true, None));
    if let Some(edit) = result {
        unsafe { review(edit) };
    } else {
        unsafe {
            notice(wide_ptr!("No complete porch edge could be created. Check that the outline encloses a porch and has an exposed edge."))
        };
    }
}

pub(super) unsafe fn edit_selected(moved: Option<f64>) {
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let selected = app().sel.get();
    let wall = drawing
        .field(c"walls")
        .child_index(selected)
        .filter(|&k| drawing.field(c"walls").at(k).is(c"kind", c"deck-railing"));
    let tags = drawing.field(c"roomTags");
    let tag = tags.child_index(selected).or_else(|| {
        let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
        let k = if wall.is_some() {
            graph.rooms().iter().enumerate().find_map(|(i, r)| {
                (room_platform_kind(library, drawing, tags.resolve_child(r.tag)).is_some()
                    && graph.boundary(i as i32).any(|s| s.wall == selected))
                .then_some(i as i32)
            })?
        } else {
            graph.room_at(app().mouse.get())
        };
        tags.child_index(graph.room(k)?.tag)
    });
    let result = tag.and_then(|i| Edit::prepare(library, capture(drawing), i, wall, false, moved));
    if let Some(edit) = result {
        unsafe { review(edit) };
    } else {
        unsafe {
            notice(wide_ptr!("Select a porch, generated stairs or an unlocked porch railing. Gates, intersecting walls and multiple stairs on one edge must be edited separately."))
        };
    }
}

pub(super) unsafe fn travel(wall: i32) -> Option<(f64, f64)> {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let selected = drawing.field(c"walls").at(wall).as_ptr().cast_mut();
    for (i, _) in graph.rooms().iter().enumerate() {
        if !graph.boundary(i as i32).any(|s| s.wall == selected) {
            continue;
        }
        let runs = Run::collect(lib, drawing, graph, i as i32);
        if let Some(r) = runs.iter().find(|r| r.step_index() == Some(wall)) {
            if r.members.iter().any(|m| m.locked) {
                return None;
            }
            return Some((r.initial.offset, (r.len - r.initial.span()).max(0.)));
        }
    }
    None
}
