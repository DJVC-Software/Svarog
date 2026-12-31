//! Un média porté de la liste des médias jusqu'à une piste (SV-350) : du
//! premier glissé au dépôt, l'aperçu de ce que le dépôt écrirait, et au
//! dépôt l'insertion, `timeline_edit { op: "insert" }`, une seule.
//!
//! Pur : ni egui, ni serveur. L'adaptateur dit à chaque image au-dessus de
//! quelle piste est le pointeur, et à combien de pixels du bord gauche de
//! la vue ([`Carry::over`]) ; le port tient l'aperçu et, au dépôt, rend
//! l'opération, ou rien ([`Carry::release`]).
//!
//! **L'instant du dépôt** est celui sous le pointeur, sur la grille de
//! 1/640 s de la vue, aimanté comme tout instant qu'un geste pose
//! (`snap.rs`) : par les bords des clips de la piste visée et par la tête
//! de lecture, à six pixels ou moins, puis posé sur la trame la plus
//! proche. Un dépôt près d'une coupe la prend, au lieu de couper un clip à
//! une trame d'elle.
//!
//! **Le média est lu en entier depuis le début de sa source**, jusqu'à la
//! dernière trame qu'il contient entière : le domaine refuse une durée de
//! clip hors trame (`off_frame`), et une source qui déborde du média. Une
//! durée sur la grille, celle des médias du projet de test, est prise
//! telle quelle ; un média plus court qu'une trame ne propose rien.
//!
//! **Sans garde.** L'instant est celui que l'humain a choisi, et le média
//! ne change pas sous son identifiant, que le serveur tire de son contenu :
//! rien de ce que le dépôt écrit n'est une valeur lue d'un clip de la
//! scène. Ce que l'agent a posé entre-temps sur la piste, l'insertion le
//! coupe ou le recule comme le reste.
//!
//! **Ce que le port anticipe du serveur** : une piste verrouillée ne
//! reçoit rien, le serveur la refusant (`track_locked`), comme pour tout
//! geste (`edit/party.rs`).
//!
//! **Une piste de titres ou de sous-titres ne reçoit rien non plus** : la
//! nature d'une piste dit ce qu'on y pose, et ni l'une ni l'autre ne joue
//! un média (`check_kind`, `timeline/reposition/move_clip.rs` de
//! `svarog-timeline`). Le serveur ne le juge pas à l'insertion, et
//! l'écrirait. Entre une piste d'images et une piste de son, la fenêtre ne
//! sait pas ce que le média porte, `media_list` ne disant ni image ni son :
//! l'insertion part, et le serveur l'écrit (Écarts de SV-350).

use svarog_timeline::{TimeRange, Timecode, TrackKind};

use super::Stage;
use super::reach::Proposal;
use crate::domain::edit::{Edit, Op, Preview, lane};
use crate::domain::scene::{Lane, Scene, TrackId};
use crate::domain::snap::Magnet;

/// Où est le pointeur pendant le port : au-dessus de la piste `track`, à
/// `x` pixels du bord gauche de la vue.
#[derive(Debug, Clone, Copy)]
pub struct Spot<'a> {
    /// La piste dont la rangée passe sous le pointeur.
    pub track: &'a TrackId,
    /// L'écart du pointeur au bord gauche de la vue, en pixels entiers.
    pub x: i32,
}

/// Un média porté depuis la liste, et ce que son dépôt proposerait.
#[derive(Debug)]
pub struct Carry {
    /// L'identifiant du média, tel que `media_list` l'écrit.
    medium: String,
    proposal: Option<Proposal>,
}

impl Carry {
    /// Le média d'identifiant `medium`, pris dans la liste ; nulle part
    /// où le déposer encore.
    #[must_use]
    pub fn new(medium: &str) -> Self {
        Self {
            medium: medium.to_owned(),
            proposal: None,
        }
    }

    /// Le pointeur en `spot`, la vue montrant `stage` ; au-dessus d'aucune
    /// piste sans `spot`, et le dépôt n'y proposerait rien.
    pub fn over(&mut self, scene: &Scene, stage: &Stage, spot: Option<Spot<'_>>) {
        self.proposal = spot.and_then(|spot| self.propose(scene, stage, spot));
    }

    /// Ce que l'aperçu montre ; `None` quand le dépôt ne proposerait rien.
    #[must_use]
    pub fn preview(&self) -> Option<&Preview> {
        self.proposal.as_ref().map(|proposal| &proposal.preview)
    }

    /// Le dépôt : l'insertion que le dernier passage du pointeur propose ;
    /// `None` hors d'une piste qui la reçoit.
    #[must_use]
    pub fn release(self) -> Option<Edit> {
        self.proposal.map(|proposal| proposal.edit)
    }

    /// Ce que propose un dépôt en `spot` : l'insertion du média entier, et
    /// le clip qu'elle poserait ; `None` sur une piste qui ne le reçoit pas
    /// ou absente, pour un média que la scène ne porte pas ou plus court
    /// qu'une trame, ou un instant qui ne s'écrit pas.
    fn propose(&self, scene: &Scene, stage: &Stage, spot: Spot<'_>) -> Option<Proposal> {
        let media = &scene.facts().media;
        let medium = media.iter().find(|medium| medium.id == self.medium)?;
        let lane = lane(scene, spot.track).filter(|lane| receives(lane))?;
        let rate = scene.frame_rate();
        let raw = stage.view.time_at(spot.x)?;
        let magnet = Magnet::new(rate, stage.view);
        let at = magnet.snap(raw, &edges(lane, stage)).ok()?;
        let length = medium.placed(rate)?;
        let op = Op::Insert {
            track: lane.track_id.clone(),
            at,
            media: medium.id.clone(),
            source: TimeRange::new(Timecode::ZERO, length).ok()?,
        };
        let preview = Preview::Medium {
            track: lane.track_id.clone(),
            span: TimeRange::new(at, length).ok()?,
            label: medium.name.clone().unwrap_or_else(|| medium.id.clone()),
        };
        let edit = Edit {
            op,
            guard: Vec::new(),
        };
        Some(Proposal { edit, preview })
    }
}

/// Vrai si `lane` peut recevoir un média : ouverte, et d'images ou de son.
fn receives(lane: &Lane) -> bool {
    !lane.locked && matches!(lane.kind, TrackKind::Video | TrackKind::Audio)
}

/// Les bords des clips de `lane`, la tête de lecture et les temps forts
/// des musiques (SV-432) : les cibles de l'aimant.
fn edges(lane: &Lane, stage: &Stage) -> Vec<Timecode> {
    let clips = lane.clips.items().iter();
    let bounds = clips.flat_map(|block| [block.span.start(), block.span.end()]);
    let beats = stage.beats.iter().copied();
    bounds.chain([stage.playhead]).chain(beats).collect()
}
