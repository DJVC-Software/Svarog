//! Les écritures d'un titre depuis la fenêtre (SV-351) : `Titre` pose un
//! calque à la tête de lecture, l'inspecteur en change le texte, le début
//! ou la durée, `Retirer` le retire, chaque fois par un seul
//! `text_layer_edit` ; le geste à la souris le déplace et le rogne
//! (`grip/layer.rs`).
//!
//! **Un calque se cherche par son identifiant**, dans toute la scène : le
//! serveur nomme clips, calques et marqueurs d'un seul compteur, et deux
//! éléments de familles différentes ne portent jamais le même (`item.rs`).
//!
//! **La garde, pour un intervalle seulement.** Un `update` d'intervalle
//! l'écrit entier, en absolu, calculé sur la place que la scène montre :
//! comme un `move`, il est gardé sur elle (`guard.rs`), et un calque que
//! l'agent a déplacé depuis la lecture n'est pas reposé là où la fenêtre
//! l'avait vu. Un texte ne dépend pas de la place, un retrait non plus :
//! leur garde est vide, et un calque que l'agent a retiré entre-temps se
//! fait refuser par le serveur, refus montré mot pour mot.
//!
//! **Ce que la fenêtre n'anticipe pas.** Le domaine ne juge pas le verrou
//! d'une piste de titres (`Timeline::add_layer`, `replace_layer`,
//! `Track::remove_layer`) : un titre s'y écrit, et la fenêtre, qui
//! n'anticipe que les règles du serveur (`party.rs`), le laisse partir. Ni
//! un texte vide, que le domaine admet aussi (Écarts de SV-351).
//!
//! **Sur la grille.** Un titre posé commence à la tête de lecture et dure
//! trois secondes, l'une et l'autre sur la trame la plus proche : trois
//! secondes à 30000/1001 i/s font 89,91 trames, que le serveur refuserait
//! hors trame (`off_frame`). Un début ou une durée tapés dans l'inspecteur
//! y passent de même, comme tout instant qu'un geste propose (`snap.rs`),
//! et l'autre champ aussi : un projet écrit avant SV-266, que le serveur
//! ouvre, peut porter un calque hors trame, et le serveur juge ses deux
//! bornes dès que son intervalle bouge (`Timeline::replace_layer`). Un
//! champ validé tel qu'il montrait la scène ne part pas : sa trame la plus
//! proche déplacerait sinon un calque hors trame que rien n'a changé.

use svarog_timeline::{Ratio, TextMotion, TextPreset, TimeRange, Timecode, TrackKind};

use super::dress::Dress;
use super::{Edit, Op, Placed, clock};
use crate::domain::scene::{Block, ItemId, Scene, TrackId};
use crate::domain::snap::nearest_frame;

/// Le texte d'un titre neuf : le nom du bouton qui le pose.
const CONTENT: &str = "Titre";

/// La durée d'un titre neuf, en secondes, avant d'être posée sur une trame.
const SECONDS: i64 = 3;

/// Le champ de temps d'un calque que l'inspecteur change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeField {
    /// Son début ; sa durée reste.
    Start,
    /// Sa durée ; son début reste.
    Duration,
}

/// Une opération de `text_layer_edit`, prête à partir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerOp {
    /// `create` : un calque de `content` sur la piste `track`, visible sur
    /// `span`, à la police `family` ; le reste de son style est celui de
    /// tout titre de la fenêtre (`client/write/request.rs`).
    Create {
        /// La piste de titres.
        track: TrackId,
        /// L'intervalle où il est visible, ses deux bornes sur une trame.
        span: TimeRange,
        /// Son texte.
        content: String,
        /// La famille de police que la fenêtre dessine.
        family: String,
        /// Le modèle de style posé avec lui, depuis le panneau « Texte »
        /// (SV-426) ; aucun pour `Titre`.
        preset: Option<TextPreset>,
    },
    /// `update` : un champ du calque `layer` changé.
    Update {
        /// Le calque changé.
        layer: ItemId,
        /// Ce qui change.
        change: LayerChange,
    },
    /// `delete` : le calque `layer` retiré.
    Delete {
        /// Le calque retiré.
        layer: ItemId,
    },
}

/// Ce qu'un `update` change d'un calque : un champ par écriture, celui que
/// l'inspecteur a validé ou que le geste a tiré.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerChange {
    /// Son texte, tel qu'il a été tapé.
    Content(String),
    /// L'intervalle où il est visible, entier.
    Range(TimeRange),
    /// Son habillage, depuis la carte « Style du texte » (SV-423, `dress.rs`).
    Dress(Dress),
    /// Sa position et son corps, que le geste du moniteur a laissés
    /// (SV-426, `letter.rs`).
    Frame {
        /// Où son ancre tombe, en fractions de l'image.
        position: (Ratio, Ratio),
        /// Son corps, en pixels de l'image rendue.
        size: u16,
    },
    /// L'entrée et la sortie animées, écrites ensemble (SV-427).
    Motion(TextMotion),
    /// Un préréglage écrit par un fournisseur, posé entier (SV-473).
    Styling(Box<super::styling::Styling>),
}

impl Edit {
    /// `Titre` : un calque de trois secondes à la tête de lecture
    /// `playhead`, sur la première piste de titres de `scene`, à la police
    /// `family` ; `None` sans piste de titres, ou si l'intervalle ne
    /// s'écrit pas.
    ///
    /// Sans garde : l'instant est celui que l'humain a posé, et un calque
    /// déjà là se fait refuser par le serveur, en `layer_overlap`.
    #[must_use]
    pub fn title(scene: &Scene, playhead: Timecode, family: &str) -> Option<Self> {
        let mut lanes = scene.lanes().iter();
        let titles = lanes.find(|lane| lane.kind == TrackKind::Text)?;
        let rate = scene.frame_rate();
        let start = nearest_frame(playhead, rate).ok()?;
        let length = nearest_frame(Timecode::new(SECONDS, 1).ok()?, rate).ok()?;
        let create = LayerOp::Create {
            track: titles.track_id.clone(),
            span: TimeRange::new(start, length).ok()?,
            content: CONTENT.to_owned(),
            family: family.to_owned(),
            preset: None,
        };
        Some(Self {
            op: Op::Layer(create),
            guard: Vec::new(),
        })
    }

    /// Le texte du calque `id` remplacé par `content` ; `None` si la scène
    /// ne porte pas ce calque, ou si `content` est déjà son texte.
    #[must_use]
    pub fn retext(scene: &Scene, id: &ItemId, content: &str) -> Option<Self> {
        let (_, block) = layer(scene, id)?;
        let change = LayerChange::Content(content.to_owned());
        (block.label != content).then(|| update(id, change, Vec::new()))
    }

    /// Le début ou la durée du calque `id`, selon `field`, lus de `typed`,
    /// l'autre champ tel que la scène le place, l'un et l'autre posés sur
    /// la trame la plus proche ; `None` si la scène ne porte pas ce calque,
    /// si `typed` ne s'écrit pas `HH:MM:SS.mmm` (`clock.rs`) ou dit ce que
    /// le champ montrait, si l'intervalle serait vide, ou s'il ne change
    /// pas.
    #[must_use]
    pub fn retime(scene: &Scene, id: &ItemId, field: TimeField, typed: &str) -> Option<Self> {
        let (placed, _) = layer(scene, id)?;
        let span = placed.span;
        let (shown, kept) = match field {
            TimeField::Start => (span.start(), span.duration()),
            TimeField::Duration => (span.duration(), span.start()),
        };
        let typed = clock::read(typed)?;
        if clock::read(&shown.to_string()) == Some(typed) {
            return None;
        }
        let rate = scene.frame_rate();
        let (at, kept) = (
            nearest_frame(typed, rate).ok()?,
            nearest_frame(kept, rate).ok()?,
        );
        let (start, duration) = match field {
            TimeField::Start => (at, kept),
            TimeField::Duration => (kept, at),
        };
        let moved = TimeRange::new(start, duration).ok()?;
        let change = LayerChange::Range(moved);
        (moved != span).then(|| update(id, change, vec![placed]))
    }

    /// `Retirer` : le calque `id` retiré ; `None` si la scène ne le porte
    /// pas.
    #[must_use]
    pub fn remove(scene: &Scene, id: &ItemId) -> Option<Self> {
        layer(scene, id)?;
        Some(Self {
            op: Op::Layer(LayerOp::Delete { layer: id.clone() }),
            guard: Vec::new(),
        })
    }
}

/// L'`update` de `change` sur le calque `id`, gardé par `guard`.
pub(in crate::domain) fn update(id: &ItemId, change: LayerChange, guard: Vec<Placed>) -> Edit {
    let update = LayerOp::Update {
        layer: id.clone(),
        change,
    };
    Edit {
        op: Op::Layer(update),
        guard,
    }
}

/// Le calque `id` de `scene`, tel qu'elle le place, et son pavé.
pub(in crate::domain) fn layer<'s>(scene: &'s Scene, id: &ItemId) -> Option<(Placed, &'s Block)> {
    scene.lanes().iter().find_map(|lane| {
        let block = lane.layers.items().iter().find(|block| block.id == *id)?;
        let placed = Placed {
            track: lane.track_id.clone(),
            clip: block.id.clone(),
            span: block.span,
        };
        Some((placed, block))
    })
}
