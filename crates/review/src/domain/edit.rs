//! Ce qu'un geste propose au serveur : une opération de `timeline_edit`,
//! la garde qui dit sur quel état elle a été calculée, et l'aperçu qui la
//! montre en attendant (SV-242).
//!
//! Pur : ni egui, ni serveur. Le geste à la souris (`grip.rs`) rend un
//! [`Edit`] au relâchement, la coupe à la tête de lecture en rend un sans
//! glissé ([`Edit::split`], [`Edit::split_all`]) ; l'adaptateur le porte en
//! un seul échange, et c'est le serveur qui juge.
//!
//! **Un geste, une opération.** `move`, `trim` en mode `plain`, `split`,
//! `split_all`, `set_transition` en `cross_fade`, et `insert` d'un média
//! porté de la liste sur une piste (SV-350, `grip/carry.rs`) : rien de ce
//! qu'aucune opération ne porte en un appel, ni ripple d'un clip déplacé,
//! ni réordonnancement. Couper toutes les pistes est un seul `split_all`,
//! que le serveur tient pour un pas d'historique (SV-274) : quatre `split`
//! demanderaient quatre annulations pour un geste fait une fois.
//!
//! **La garde.** Chaque [`Edit`] nomme les clips qu'il touche tels que la
//! scène les place : le clip pris et les membres de son groupe de liens,
//! ou les deux clips d'une coupe. La scène est une copie : un geste
//! calculé sur une copie périmée écrirait ce que l'humain n'a pas demandé.
//! L'échange d'écriture relit ces clips avant d'écrire, et n'écrit rien
//! s'ils ont bougé (`guard.rs`). Les membres en sont parce que le serveur
//! leur propage le même geste.
//!
//! **Un rognage dit aussi au serveur ce qu'il a lu** ([`Seen`], SV-344) :
//! son écart est relatif, et la relecture de la garde puis l'écriture
//! prennent deux fois le verrou du projet ; une écriture de l'agent tombée
//! entre les deux ferait écrire l'écart sur une borne que la fenêtre n'a
//! pas vue. Le serveur compare `seen` sous le verrou de l'écriture, et
//! refuse en `stale_clip` sans rien écrire. Sa garde ne relit plus alors
//! que ce que `seen` ne dit pas : la piste de chaque clip (`guard.rs`).
//!
//! **Ce que le geste prend dans la scène** (`party.rs`), et la seule
//! règle du serveur qu'il anticipe : une piste verrouillée, la sienne ou
//! celle d'un membre, et aucun geste ne part ; la coupe de toutes les
//! pistes prend ainsi chaque clip qu'elle traverse. Le reste — un rognage
//! qui ne laisserait rien, une coupe sur une borne, un voisin qui bloque —
//! part tel que le geste le demande, et le serveur juge. Ce que le geste
//! propose est seulement posé sur la grille des trames que le serveur
//! publie (`snap.rs`).
//!
//! **Un titre est une écriture comme un geste** (SV-351, `title.rs`) :
//! `text_layer_edit` le pose, change un champ ou le retire, chaque fois
//! en un seul appel, que `timeline_undo` défait.
//!
//! **Un clip retiré, sa vitesse, une piste ajoutée, retirée, tue ou
//! verrouillée** (SV-364, `clip.rs`, `track.rs`) : chacun un seul
//! `timeline_edit`, nommant clip ou piste par son identifiant.
//!
//! **Une réplique corrigée aussi** (SV-354, `subtitles/correction.rs`) :
//! les sous-titres de sa langue réécrits par un seul `subtitles_set`, que
//! l'historique ne compte pas, l'attache des sous-titres n'en étant pas
//! une commande.

// Un instant tapé dans l'inspecteur se lit de même pour un calque et pour
// une réplique (`subtitles/correction.rs`).
mod added;
mod batch;
mod clip;
pub(in crate::domain) mod clock;
mod copy;
mod cutout;
mod dress;
mod fades;
mod glide;
mod guard;
mod hush;
mod kinds;
mod letter;
mod links;
mod look;
mod looks;
mod mix;
mod motion;
mod nesting;
mod nudge;
mod op;
mod party;
mod playback;
mod recipe;
mod seen;
mod shape;
mod span;
mod speed;
mod steady;
mod styling;
mod subject;
#[cfg(test)]
pub(super) mod tests;
mod title;
mod track;

use svarog_timeline::{TimeRange, Timecode};

use super::grip::Stage;
use super::scene::{Block, ItemId, Lane, Scene, TrackId};
use super::snap::Magnet;

pub use copy::Copied;
pub use dress::Dress;
pub use guard::Watch;
pub use hush::MOST_CUTS;
pub use kinds::{Gap, Glide, TrackSetting};
pub use looks::Looks;
pub use mix::{TARGETS, loud_volume};
pub use nesting::nested;
pub use op::Op;
pub(super) use party::{Cut, Party, lane};
pub use playback::FREEZE_HOLD;
pub use recipe::Tune;
pub use seen::{Seen, Times};
pub use span::Toward;
pub use speed::shown as shown_speed;
pub use speed::{read_seconds, shown_seconds};
pub use styling::{Cast, Plate, Stroke, Styling};
pub use subject::{Followed, PunchIn, Tracking};
pub use title::{LayerChange, LayerOp, TimeField};
pub(super) use title::{layer, update};
pub use track::{ADDABLE, kind_name};

/// Un clip ou un calque tel que la scène le place, ou tel qu'un aperçu le
/// place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// Sa piste.
    pub track: TrackId,
    /// Son identifiant.
    pub clip: ItemId,
    /// L'intervalle qu'il occupe sur sa piste.
    pub span: TimeRange,
}

/// Ce qu'un geste propose : l'opération, et les clips qu'elle touche tels
/// que la scène les plaçait quand elle a été calculée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// L'opération.
    pub op: Op,
    /// La garde, à relire avant d'écrire.
    pub guard: Vec<Placed>,
}

/// Ce que l'aperçu montre pendant le geste, à la place de ce que la scène
/// porte.
///
/// La pièce tirée et les membres de son groupe, l'emprise d'un fondu, ou
/// le clip qu'un média déposé poserait, et rien d'autre : ce que le
/// serveur fera de plus — les fondus qu'un déplacement retire, un voisin
/// qui bloque, le clip qu'une insertion coupe et ce qu'elle recule — ne
/// paraît qu'à la relecture. Le simuler serait réécrire ses règles dans la
/// fenêtre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    /// Les clips, ou le calque, que l'opération déplacerait ou rognerait.
    Clips {
        /// Ceux qu'elle laisserait, là où elle les mettrait.
        placed: Vec<Placed>,
        /// Ceux dont elle ne laisserait rien, une borne tirée jusqu'à
        /// l'autre : ils ne se montrent pas, et le serveur juge.
        emptied: Vec<ItemId>,
    },
    /// Le fondu qu'elle poserait, à la place de celui que la coupe porte
    /// peut-être : une coupe n'en porte qu'un.
    Fade {
        /// Sa piste.
        track: TrackId,
        /// Sa coupe.
        at: Timecode,
        /// Son emprise, telle que
        /// [`Transition::footprint`](svarog_timeline::Transition::footprint)
        /// la calcule.
        footprint: TimeRange,
    },
    /// Le clip qu'un média déposé poserait (SV-350) : il n'existe pas
    /// encore, et se nomme par son média, non par un identifiant.
    Medium {
        /// Sa piste.
        track: TrackId,
        /// L'intervalle qu'il occuperait.
        span: TimeRange,
        /// Le nom du fichier de son média, sinon son identifiant.
        label: String,
    },
}

impl Edit {
    /// La coupe du clip `clip` à la tête de lecture `playhead`.
    ///
    /// `None` si la tête de lecture est hors du clip, ses bornes comprises
    /// — `split` nomme une piste et un instant, et couperait un autre clip
    /// de la piste, ou aucun —, ou si le clip ne se prend pas : absent de
    /// la scène, ou sa piste ou celle d'un membre verrouillée. Sur une
    /// borne du clip, la coupe part : une moitié serait vide, le serveur la
    /// refuse (`at_boundary`) sans rien couper, et son refus se montre tel
    /// qu'il l'écrit.
    #[must_use]
    pub fn split(scene: &Scene, clip: &ItemId, playhead: Timecode) -> Option<Self> {
        let party = Party::take(scene, clip)?;
        let span = party.piece.span;
        let touched = span.start() <= playhead && playhead <= span.end();
        touched.then(|| Self {
            op: Op::Split {
                track: party.piece.track.clone(),
                at: playhead,
            },
            guard: party.guard(),
        })
    }

    /// La coupe de toutes les pistes à la tête de lecture de `stage`,
    /// posée sur la trame la plus proche à la cadence de `scene` ; `None`
    /// si cette trame ne s'écrit pas en instant, ou si un clip qu'elle
    /// traverse sur une piste ouverte ne se prend pas.
    ///
    /// Sa garde est vide : l'instant est celui de la tête de lecture, que
    /// l'humain a posée, et non une valeur lue d'un clip de la scène. Une
    /// piste verrouillée, le serveur la laisse de lui-même, mais pas un
    /// membre qui y est posé : il propage la coupe d'un clip à chacun de
    /// ses membres sans juger leur verrou (Écarts de SV-274). Chaque clip
    /// traversé se prend donc comme celui de COMMAND+B (`party.rs`) : un
    /// membre sur une piste verrouillée, et rien ne part.
    #[must_use]
    pub fn split_all(scene: &Scene, stage: &Stage) -> Option<Self> {
        let magnet = Magnet::new(scene.frame_rate(), stage.view);
        let at = magnet.snap(stage.playhead, &[]).ok()?;
        let open = scene.lanes().iter().filter(|lane| !lane.locked);
        for block in open.filter_map(|lane| crossed(lane, at)) {
            Party::take(scene, &block.id)?;
        }
        Some(Self {
            op: Op::SplitAll { at },
            guard: Vec::new(),
        })
    }

    /// Le marqueur que M pose à la tête de lecture `playhead` (SV-398).
    ///
    /// Sa garde est vide, et aucun verrou ne l'arrête : un marqueur
    /// n'appartient à aucune piste.
    #[must_use]
    pub const fn marker(playhead: Timecode) -> Self {
        Self {
            op: Op::Marker { at: playhead },
            guard: Vec::new(),
        }
    }

    /// L'annulation de la dernière opération de l'historique.
    ///
    /// Sa garde est vide : elle ne nomme aucun clip, et le serveur défait
    /// ce que son historique porte, quoi que la scène montre.
    #[must_use]
    pub const fn undo() -> Self {
        Self {
            op: Op::Undo,
            guard: Vec::new(),
        }
    }

    /// Le rétablissement de la dernière opération défaite, gardé comme
    /// [`Edit::undo`].
    #[must_use]
    pub const fn redo() -> Self {
        Self {
            op: Op::Redo,
            guard: Vec::new(),
        }
    }
}

/// Le clip de `lane` que `at` traverse sans y commencer ni y finir : le
/// seul que le serveur y coupe, une piste où l'instant tombe sur une borne
/// n'ayant rien à couper.
fn crossed(lane: &Lane, at: Timecode) -> Option<&Block> {
    let inside = |block: &&Block| block.span.start() < at && at < block.span.end();
    lane.clips.items().iter().find(inside)
}
