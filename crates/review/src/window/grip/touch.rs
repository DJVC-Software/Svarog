//! Ce que le pointeur a fait aux clips pendant une image : l'appui que
//! egui vient de décider glissé, le clic qui choisit, Maj ou Ctrl tenu
//! pour ajouter ou retirer de la sélection (SV-399), le clic droit et ce
//! que son menu demande (`menu.rs`) ; et ce qu'il a fait à une coupe
//! (SV-444, `cuts.rs`).

use crate::split::Pane;
use crate::split::board::{self, Ask};
use egui::{PointerButton, Response};
use svarog_timeline::{Timecode, TransitionKind};

use super::{Action, Press, joint, menu, press};
use crate::domain::{Block, ItemId, Lane, TrackId};
use crate::window::cuts::Joint;

/// Ce que le pointeur a fait à une coupe.
#[derive(Debug)]
pub(in crate::window) enum Cutting {
    /// Un clic sur la transition d'une coupe : elle est choisie.
    Chosen(TrackId, Timecode),
    /// Une entrée du menu : la forme posée, ou la transition retirée.
    Shaped(TrackId, Timecode, Option<TransitionKind>),
}

/// Ce que le pointeur a fait aux clips pendant l'image.
#[derive(Debug, Default)]
pub(in crate::window) struct Touch {
    /// L'appui que egui vient de décider glissé.
    pub(super) press: Option<Press>,
    /// Le clip qu'un clic vient de choisir, et vrai si Maj ou Ctrl était
    /// tenu : il s'ajoute alors à la sélection, ou en sort.
    pub(super) click: Option<(ItemId, bool)>,
    /// Le clip qu'un clic droit vient de viser.
    pub(super) pointed: Option<ItemId>,
    /// Ce que son menu demande.
    pub(super) menu: Option<Action>,
    /// Ce qu'une coupe a reçu.
    pub(super) cut: Option<Cutting>,
}

impl Touch {
    /// Ce que `response` dit du clip `block` de la piste `lane`, tel que
    /// la rangée l'a dessiné ; `nested` s'il est un bloc imbriqué (SV-525).
    pub(in crate::window) fn of(
        response: &Response,
        lane: &Lane,
        block: &Block,
        nested: bool,
    ) -> Self {
        let started = response.drag_started_by(PointerButton::Primary);
        let press = started.then(|| press(response, lane, block));
        let press = press.flatten();
        let adding = response.ctx.input(|input| {
            let held = input.modifiers;
            held.shift || held.command
        });
        // Un clic choisit sans rouvrir l'inspecteur masqué ; un double-clic
        // le rouvre (SV-467).
        if response.double_clicked() {
            board::ask(&response.ctx, Ask::Reveal(Pane::Inspector));
            // Un double-clic sur un bloc l'ouvre dans la timeline (SV-526).
            if let Some(media) = block.media.as_deref().filter(|_| nested) {
                crate::window::inside::open(&response.ctx, media);
            }
        }
        Self {
            press,
            click: response.clicked().then(|| (block.id.clone(), adding)),
            pointed: response.secondary_clicked().then(|| block.id.clone()),
            menu: menu::show(response, lane, (block, nested)),
            cut: None,
        }
    }

    /// Ce que `response` dit de la coupe `joint` : un clic choisit sa
    /// transition, ou sur une coupe nue le clip sous le pointeur ; son menu
    /// change sa forme.
    pub(in crate::window) fn of_cut(response: &Response, joint: &Joint) -> Self {
        let (track, at) = (&joint.track, joint.at);
        let shaped = joint::show(response, joint.kind.as_ref());
        let mut touch = Self {
            cut: shaped.map(|pick| {
                let kind = match pick {
                    joint::Pick::Shape(kind) => Some(kind),
                    joint::Pick::Remove => None,
                };
                Cutting::Shaped(track.clone(), at, kind)
            }),
            ..Self::default()
        };
        if !response.clicked() {
            return touch;
        }
        if joint.kind.is_some() {
            touch.cut = Some(Cutting::Chosen(track.clone(), at));
            return touch;
        }
        let x = response.interact_pointer_pos().map_or(joint.x, |at| at.x);
        let (outgoing, incoming) = &joint.clips;
        let clip = if x < joint.x { outgoing } else { incoming };
        let adding = response.ctx.input(|input| {
            let held = input.modifiers;
            held.shift || held.command
        });
        touch.click = Some((clip.clone(), adding));
        touch
    }

    /// `other` ajouté : un seul clip prend le pointeur par image, et le
    /// premier qui le dit est gardé.
    pub(in crate::window) fn merge(&mut self, other: Self) {
        self.press = self.press.take().or(other.press);
        self.click = self.click.take().or(other.click);
        self.pointed = self.pointed.take().or(other.pointed);
        self.menu = self.menu.take().or(other.menu);
        self.cut = self.cut.take().or(other.cut);
    }
}
