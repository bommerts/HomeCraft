//! Text for automatic object labels. A label template is a live expression
//! that is read for one object in one kind of view.
use super::{
    evaluate::check,
    language::{read, Expr},
    objects::{FactsMark, Session, Thing, View, World},
};
use crate::*;
use std::{
    collections::hash_map::DefaultHasher,
    ffi::CStr,
    hash::{Hash, Hasher},
    rc::Rc,
};

/// Labels kept for the open plan between two changes.
const KEPT_LABELS: usize = 16_384;

/// A label expression that was read once.
pub(crate) struct Template {
    expr: Expr,
    stamp: u64,
}

impl Template {
    pub(crate) fn read(source: &str) -> Result<Self, String> {
        let expr = read(source)?;
        check(&expr)?;
        let mut hash = DefaultHasher::new();
        source.hash(&mut hash);
        Ok(Self {
            expr,
            stamp: hash.finish(),
        })
    }
}

/// One object that can have a label.
#[derive(Clone)]
pub(crate) struct Subject<'a> {
    pub(super) thing: Thing<'a>,
    group: &'static CStr,
}

impl<'a> Subject<'a> {
    pub(crate) fn row(&self) -> PlanRef<'a> {
        self.thing.row
    }
    pub(crate) fn group(&self) -> &'static CStr {
        self.group
    }
    /// The corners of a room, and none for other objects.
    pub(crate) fn ring(&self) -> &[V] {
        self.thing.ring()
    }
    pub(crate) fn ceiling(&self) -> f64 {
        self.thing.ceiling()
    }
    /// Changes when the object itself changes, even before the edit is done.
    fn stamp(&self, level: &CStr) -> u64 {
        let mut hash = DefaultHasher::new();
        (self.group, level).hash(&mut hash);
        for p in self.ring() {
            (p.x.to_bits(), p.y.to_bits()).hash(&mut hash);
        }
        self.thing.row.stamp(hash.finish())
    }
}

/// Reads labels for one view of one plan. Room and schedule facts are shared
/// by every label, while each label has limits of its own.
pub(crate) struct Labels<'a> {
    plan: PlanRef<'a>,
    lib: PlanRef<'a>,
    macros: PlanRef<'a>,
    view: View,
    session: Rc<Session>,
    /// Drafts in a dialog have macros or templates the plan does not have.
    kept: bool,
}

impl<'a> Labels<'a> {
    pub(crate) fn new(plan: PlanRef<'a>, view: View) -> Self {
        let labels = Self {
            plan,
            lib: super::catalog(),
            macros: plan.settings().field(c"textMacros"),
            view,
            session: Session::in_view(view),
            kept: false,
        };
        let kept = labels.world(c"").facts().active;
        Self { kept, ..labels }
    }

    fn world(&self, level: &'a CStr) -> World<'a> {
        World {
            plan: self.plan,
            lib: self.lib,
            macros: self.macros,
            level,
            note: PlanRef::empty(),
            bound: PlanRef::empty(),
            fixed: None,
            session: self.session.clone(),
        }
    }

    /// Whether labels made from this plan before are still right.
    pub(crate) fn moment(&self) -> FactsMark {
        self.world(c"").facts().mark()
    }

    pub(crate) fn library(&self) -> PlanRef<'a> {
        self.lib
    }

    pub(crate) fn subject(&self, group: &'static CStr, row: PlanRef<'a>) -> Subject<'a> {
        Subject {
            thing: self.world(c"").thing(group, row),
            group,
        }
    }

    pub(crate) fn rooms(&self, level: &'a CStr) -> Vec<Subject<'a>> {
        self.world(level)
            .all_rooms(level)
            .into_iter()
            .map(|thing| Subject {
                thing,
                group: c"roomTags",
            })
            .collect()
    }

    pub(crate) fn text(
        &self,
        template: &Template,
        subject: &Subject<'a>,
        level: &'a CStr,
    ) -> Rc<str> {
        let world = self.world(level);
        let key = (self.view, template.stamp, subject.stamp(level));
        if self.kept {
            if let Some(text) = world.facts().labels.borrow().get(&key) {
                return text.clone();
            }
        }
        // Ordinary macros inside the template find the object by its link.
        let mut note = json::Owned::empty_object();
        let mut edit = note.edit();
        edit.set_text(c"levelId", level);
        edit.replace_object(c"target");
        super::write_target(
            edit.field(c"target"),
            type_for_group(subject.group),
            subject.row().id(),
        );
        let text = World {
            plan: self.plan,
            lib: self.lib,
            macros: self.macros,
            level,
            note: note.view(),
            bound: PlanRef::empty(),
            fixed: Some(subject.thing.clone()),
            session: self.session.renewed(),
        }
        .label(&template.expr);
        let text: Rc<str> = text.trim().into();
        if self.kept {
            let mut labels = world.facts().labels.borrow_mut();
            if labels.len() >= KEPT_LABELS {
                labels.clear();
            }
            labels.insert(key, text.clone());
        }
        text
    }

    /// A short description such as "Wall: Interior 2x4".
    pub(crate) fn describe(&self, subject: &Subject<'a>, level: &'a CStr) -> String {
        super::titled(&self.world(level), &subject.thing)
    }
}
