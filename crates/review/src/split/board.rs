//! Ce que les onglets et la fenêtre de montage s'échangent pendant une
//! image : la disposition, que les onglets tiennent et gardent, va à la
//! fenêtre de montage, qui dessine ses panneaux détachés ; ce qu'on y
//! demande (détacher, rattacher, une fenêtre fermée ou déplacée) revient
//! aux onglets, qui l'appliquent à la fin de l'image.
//!
//! **Par la mémoire d'egui**, comme l'aimant de la musique (SV-452) :
//! la fenêtre de montage est dessinée par un rappel que les onglets
//! appellent, et que l'accueil (`studio.rs`) appelle aussi ; aucun de ses
//! appelants n'a à porter la disposition. Sans onglets autour (les
//! épreuves de la fenêtre seule), il n'y a pas de tableau : rien n'est
//! détaché, et une demande se perd.

use egui::{Context, Id, Pos2};

use super::layout::{Layout, Placement};
use super::pane::Pane;
use super::screens::Screens;

/// Ce qu'une fenêtre demande à la disposition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    /// Détacher la pièce, ou la rattacher si elle l'est.
    Toggle(Pane),
    /// Détacher la pièce, sa fenêtre ouverte en ce point du bureau si on
    /// le sait : son en-tête tiré hors de la fenêtre, ou son bouton.
    Detach(Pane, Option<Pos2>),
    /// Tout rattacher.
    AttachAll,
    /// Masquer le panneau, ou le réafficher s'il l'est (SV-467).
    Mask(Pane),
    /// Réafficher le panneau s'il est masqué : un double-clic sur un clip
    /// rouvre l'inspecteur.
    Reveal(Pane),
    /// Sa fenêtre a été fermée : la rattacher.
    Closed(Pane),
    /// Sa fenêtre est là, à cette taille.
    Seen(Placement),
}

/// Le tableau d'une image.
#[derive(Clone, Debug, Default)]
pub(crate) struct Board {
    /// Ce qui est détaché au début de l'image.
    pub(crate) layout: Layout,
    /// Les écrans branchés.
    pub(crate) screens: Screens,
    asks: Vec<Ask>,
}

fn key() -> Id {
    Id::new("svarog-fenetres-detachees")
}

/// Pose le tableau de l'image : `layout` sur `screens`.
pub(crate) fn post(ctx: &Context, layout: Layout, screens: Screens) {
    let board = Board {
        layout,
        screens,
        asks: Vec::new(),
    };
    ctx.data_mut(|data| data.insert_temp(key(), board));
}

/// Le tableau de l'image, s'il y en a un.
pub(crate) fn read(ctx: &Context) -> Option<Board> {
    ctx.data(|data| data.get_temp::<Board>(key()))
}

/// Ajoute `ask` au tableau ; sans tableau, rien ne l'entend.
pub(crate) fn ask(ctx: &Context, ask: Ask) {
    ctx.data_mut(|data| {
        let posted = data.get_temp::<Board>(key());
        if let Some(mut board) = posted {
            board.asks.push(ask);
            data.insert_temp(key(), board);
        }
    });
}

/// Retire le tableau, et rend ce qu'on y a demandé.
pub(crate) fn collect(ctx: &Context) -> Vec<Ask> {
    ctx.data_mut(|data| data.remove_temp::<Board>(key()))
        .map(|board| board.asks)
        .unwrap_or_default()
}

/// Ce qu'une demande a fait à la disposition.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Applied {
    /// Une fenêtre détachée ou rattachée : à écrire aussitôt.
    pub(crate) changed: bool,
    /// Une fenêtre déplacée ou redimensionnée : à écrire quand elle ne
    /// bouge plus.
    pub(crate) moved: bool,
}

/// Applique `ask` à `layout`.
pub(crate) fn apply(layout: &mut Layout, ask: Ask) -> Applied {
    let changed = match ask {
        Ask::Toggle(pane) => {
            if !layout.attach(pane) {
                layout.detach(pane, None);
            }
            true
        }
        Ask::Detach(pane, at) => {
            layout.detach(pane, at);
            true
        }
        Ask::AttachAll => layout.attach_all(),
        Ask::Mask(pane) => layout.mask(pane),
        Ask::Reveal(pane) => layout.reveal(pane),
        Ask::Closed(pane) => layout.attach(pane),
        Ask::Seen(placement) => {
            return Applied {
                changed: false,
                moved: layout.see(placement),
            };
        }
    };
    Applied {
        changed,
        moved: false,
    }
}
