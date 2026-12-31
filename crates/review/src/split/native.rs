//! Une fenêtre détachée : son viewport immédiat, titré « Svarog — … »,
//! ouvert à sa place gardée, et ce qu'elle dit d'elle à chaque image —
//! fermée, déplacée, ou Échap qui rattache tout.
//!
//! **Sa place d'ouverture ne bouge plus.** egui compare d'une image à
//! l'autre la description d'un viewport, et envoie au système chaque
//! différence : décrite à chaque image par la place que la fenêtre vient
//! de rendre, elle se verrait renvoyer, pendant qu'on la tire, la place
//! d'une image en retard. La place où elle s'ouvre est donc retenue dans
//! la mémoire d'egui, et oubliée quand elle se rattache.

use egui::{Context, Id, Key, Pos2, Ui, Vec2, ViewportBuilder, ViewportClass, ViewportInfo};

use super::board::{self, Ask};
use super::layout::{Layout, Placement, whole};
use super::pane::{PANELS, Pane};
use super::screens::Screens;

/// Ce qu'une fenêtre détachée a montré, et ce qu'elle dit d'elle.
#[derive(Debug)]
pub(crate) struct Shown<R> {
    /// Ce que son contenu a rendu.
    pub(crate) inner: R,
    /// Vrai si on vient de la fermer.
    pub(crate) closed: bool,
    /// Sa place et sa taille, si le système les donne.
    pub(crate) seen: Option<Placement>,
    /// Vrai si Échap y demande de tout rattacher : rien d'autre ne le
    /// prenait, ni champ, ni menu, ni bouton tenu.
    pub(crate) home: bool,
}

/// La fenêtre de `placement`, ouverte sur `screens`, et `content` dedans.
pub(crate) fn show<R: Default>(
    ctx: &Context,
    placement: &Placement,
    screens: &Screens,
    mut content: impl FnMut(&mut Ui) -> R,
) -> Shown<R> {
    let pane = placement.pane;
    let (at, size) = opening(ctx, placement, screens);
    if ctx.embed_viewports() {
        return embedded(ctx, (pane, at), size, content);
    }
    let mut builder = ViewportBuilder::default()
        .with_title(pane.title())
        .with_app_id("svarog")
        .with_inner_size(size)
        .with_min_inner_size(pane.least());
    if let Some(at) = at {
        builder = builder.with_position(at);
    }
    ctx.show_viewport_immediate(pane.viewport(), builder, |ui, class| {
        // Le système refuse parfois une seconde fenêtre : egui la dessine
        // alors dans la principale, sans case de fermeture ni clavier à
        // elle, et Échap y est celui de la principale.
        let native = !matches!(class, ViewportClass::EmbeddedWindow);
        let calm = native && calm(ui.ctx());
        let inner = content(ui);
        let (closed, seen) = if native {
            ui.input(|input| watch(pane, input.viewport()))
        } else {
            (false, None)
        };
        let home = calm && ui.input(|input| input.key_pressed(Key::Escape));
        Shown {
            inner,
            closed,
            seen,
            home,
        }
    })
}

/// La fenêtre de `pane` dessinée flottante dans la principale, là où il
/// n'y a qu'une fenêtre native (les épreuves) : en `at` s'il est donné,
/// sinon à droite de la barre des onglets, en cascade, et non sur elle,
/// où la placerait egui.
fn embedded<R: Default>(
    ctx: &Context,
    (pane, at): (Pane, Option<Pos2>),
    size: Vec2,
    content: impl FnOnce(&mut Ui) -> R,
) -> Shown<R> {
    let all = [
        Pane::Editing,
        Pane::Broadcast,
        Pane::Converter,
        Pane::Settings,
    ];
    let before = all
        .into_iter()
        .chain(PANELS)
        .take_while(|other| *other != pane);
    let step = before.fold(0.0, |step, _| step + 24.0);
    let at = at.unwrap_or_else(|| egui::pos2(96.0 + step, 48.0 + step));
    let inner = egui::Window::new(pane.title())
        .id(Id::new(pane.viewport()))
        .default_pos(at)
        .default_size(size)
        .collapsible(false)
        .show(ctx, content)
        .and_then(|shown| shown.inner)
        .unwrap_or_default();
    Shown {
        inner,
        closed: false,
        seen: None,
        home: false,
    }
}

/// Oublie la place d'ouverture des pièces que `layout` ne détache pas :
/// détachées de nouveau, elles s'ouvriront à leur place gardée.
pub(crate) fn forget_attached(ctx: &Context, layout: &Layout) {
    let tabs = [
        Pane::Editing,
        Pane::Broadcast,
        Pane::Converter,
        Pane::Settings,
    ];
    for pane in tabs.into_iter().chain(PANELS) {
        if !layout.holds(pane) {
            ctx.data_mut(|data| data.remove_temp::<(Option<Pos2>, Vec2)>(key(pane)));
        }
    }
}

fn key(pane: Pane) -> Id {
    Id::new(("svarog-ouverture", pane))
}

/// La place et la taille où la fenêtre de `placement` s'ouvre, retenues
/// à la première image.
fn opening(ctx: &Context, placement: &Placement, screens: &Screens) -> (Option<Pos2>, Vec2) {
    let key = key(placement.pane);
    if let Some(kept) = ctx.data(|data| data.get_temp(key)) {
        return kept;
    }
    let size = placement.extent();
    let opened = (screens.place(placement.corner(), size), size);
    ctx.data_mut(|data| data.insert_temp(key, opened));
    opened
}

/// Vrai si une touche n'est attendue par rien d'autre dans la fenêtre.
fn calm(ctx: &Context) -> bool {
    !ctx.egui_wants_keyboard_input()
        && !ctx.any_popup_open()
        && !ctx.input(|input| input.pointer.any_down())
}

/// Si la fenêtre de `pane` vient d'être fermée, et la place qu'elle a.
fn watch(pane: Pane, info: &ViewportInfo) -> (bool, Option<Placement>) {
    let at = info.outer_rect.map(|rect| whole(rect.min.to_vec2()));
    let size = info.inner_rect.map(|rect| whole(rect.size()));
    let seen = (at.is_some() || size.is_some()).then_some(Placement { pane, at, size });
    (info.close_requested(), seen)
}

/// Ce que la fenêtre de `pane` a dit d'elle, posé sur le tableau.
pub(crate) fn report<R>(ctx: &Context, pane: Pane, shown: &Shown<R>) {
    if shown.closed {
        board::ask(ctx, Ask::Closed(pane));
    } else if let Some(seen) = shown.seen {
        board::ask(ctx, Ask::Seen(seen));
    }
    if shown.home {
        board::ask(ctx, Ask::AttachAll);
    }
}
