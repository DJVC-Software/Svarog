//! Les opérations qu'une écriture de la fenêtre porte, une par appel ; hors
//! de `edit.rs` (300 lignes au plus), ses petites énumérations dans `kinds.rs`.

use svarog_timeline::{
    ClipSound, ColorGrade, Edge, ExtensionEffect, Key, Mask, Motion, Ratio, SpeedRamp,
    Stabilization, TimeRange, Timecode, TrackKind, Transform, TransitionKind, VideoEffects,
};

use super::Seen;
use super::kinds::{Gap, Glide, TrackSetting};
use super::title::LayerOp;
use crate::domain::scene::{Ducking, ItemId, TrackId};
use crate::domain::subtitles::Rewrite;

/// Une opération prête à partir : de `timeline_edit`, de l'historique, de
/// `text_layer_edit`, ou de `subtitles_set`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// `move` : le clip commence en `at` sur la piste `track`, la sienne ou
    /// une autre ; le serveur décale ses membres du même écart, chacun sur
    /// sa piste.
    Move {
        /// Le clip déplacé.
        clip: ItemId,
        /// La piste d'arrivée.
        track: TrackId,
        /// Son début après le déplacement : un instant absolu.
        at: Timecode,
    },
    /// `trim` en mode `plain` : la borne `edge` du clip, et la même borne
    /// de chacun de ses membres, se déplace de `delta`, si le clip et son
    /// groupe sont tels que la scène les a lus (`seen`).
    Trim {
        /// Le clip rogné.
        clip: ItemId,
        /// La borne déplacée.
        edge: Edge,
        /// De combien, vers la fin si positif : un écart relatif.
        delta: Timecode,
        /// Ce que la scène a lu du clip et de son groupe, que le serveur
        /// compare sous le verrou de l'écriture.
        seen: Seen,
    },
    /// `slip` ou `slide` (SV-468) : le contenu du clip glissé sous ses
    /// bords, ou le clip qui coulisse entre ses voisins, de `delta`.
    Glide {
        /// Le clip glissé.
        clip: ItemId,
        /// Ce qui bouge.
        glide: Glide,
        /// De combien, vers la fin si positif : un écart relatif.
        delta: Timecode,
        /// Ce que la scène a lu du clip et de son groupe.
        seen: Seen,
    },
    /// `split` : le clip que `at` traverse sur la piste `track`, et ses
    /// membres, se coupent en `at`.
    Split {
        /// La piste du clip coupé.
        track: TrackId,
        /// L'instant de la coupe.
        at: Timecode,
    },
    /// `split_all` sans `track_ids` : chaque piste non verrouillée que
    /// `at` traverse se coupe en `at`, en un seul pas d'historique.
    SplitAll {
        /// L'instant de la coupe, sur une trame.
        at: Timecode,
    },
    /// `insert` : le média `media` posé sur la piste `track` en `at`, lu
    /// sur `source`, ce qui suit sur cette piste reculant d'autant.
    Insert {
        /// La piste qui le reçoit.
        track: TrackId,
        /// Son début : un instant absolu.
        at: Timecode,
        /// L'identifiant du média, tel que `media_list` l'écrit.
        media: String,
        /// La part du média que le clip joue.
        source: TimeRange,
    },
    /// `overwrite` : le média `media` posé sur la piste `track` en `at`, lu
    /// sur `source`, ce qu'il recouvre rogné ou retiré (SV-399, coller).
    Overwrite {
        /// La piste qui le reçoit.
        track: TrackId,
        /// Son début : un instant absolu.
        at: Timecode,
        /// L'identifiant du média, tel que `media_list` l'écrit.
        media: String,
        /// La part du média que le clip joue.
        source: TimeRange,
    },
    /// `link` : des clips de pistes différentes liés en un groupe (SV-399).
    Link {
        /// Les clips liés, deux au moins.
        clips: Vec<ItemId>,
    },
    /// `unlink` : un clip qui quitte son groupe de liens (SV-399).
    Unlink {
        /// Le clip délié.
        clip: ItemId,
    },
    /// `set_transition` : une transition de forme `kind` et de `duration`
    /// sur la coupe `at` de la piste `track`.
    Fade {
        /// La piste de la coupe.
        track: TrackId,
        /// L'instant de la coupe.
        at: Timecode,
        /// La durée du mélange.
        duration: Timecode,
        /// Sa forme : un fondu, ou une forme de la bibliothèque (SV-444).
        kind: TransitionKind,
    },
    /// `remove_transition` : le fondu de la coupe `at` de la piste `track`
    /// retiré (SV-400).
    Unfade {
        /// La piste de la coupe.
        track: TrackId,
        /// L'instant de la coupe.
        at: Timecode,
    },
    /// `set_marker` : un marqueur en `at`, toutes pistes confondues, sous
    /// le libellé et la couleur que la fenêtre pose (SV-398).
    Marker {
        /// L'instant marqué.
        at: Timecode,
    },
    /// `timeline_undo` : la dernière opération de l'historique défaite,
    /// qu'elle vienne de l'agent ou de la fenêtre (SV-349).
    Undo,
    /// `timeline_redo` : la dernière opération défaite refaite.
    Redo,
    /// `master_set` : la cible de sonie et le plafond du projet (SV-475).
    Master(svarog_timeline::Master),
    /// `text_layer_edit` : un calque posé, changé ou retiré (SV-351).
    Layer(LayerOp),
    /// `subtitles_set` : les sous-titres d'une langue réécrits, une
    /// réplique corrigée (SV-354).
    Subtitles(Rewrite),
    /// `ripple_delete_clips` ou `lift_clips`, selon que leurs trous se
    /// referment ou restent (SV-364), d'un clip ou d'une sélection (SV-399).
    Scrap {
        /// Les clips retirés, dans l'ordre de leur choix.
        clips: Vec<ItemId>,
        /// Ce que devient sa place.
        gap: Gap,
    },
    /// `set_clip` : la vitesse d'un clip, sa position et sa source restant.
    Speed {
        /// Le clip changé.
        clip: ItemId,
        /// Sa vitesse nouvelle.
        speed: Ratio,
    },
    /// `set_clip` : le volume ou l'un des fondus d'un clip (SV-391), un seul
    /// réglage par appel.
    Sound {
        /// Le clip réglé.
        clip: ItemId,
        /// Le réglage.
        sound: ClipSound,
    },
    /// `set_clip` : la transformation de l'image d'un clip (SV-396),
    /// entière, en un pas.
    Transform {
        /// Le clip réglé.
        clip: ItemId,
        /// Sa transformation nouvelle.
        transform: Transform,
    },
    /// `set_clip` : la couleur de l'image d'un clip corrigée (SV-397),
    /// entière, en un pas.
    Color {
        /// Le clip réglé.
        clip: ItemId,
        /// Sa correction nouvelle.
        color: ColorGrade,
    },
    /// `set_clip` : les mouvements de caméra d'un clip (SV-431), entiers,
    /// en un pas.
    Motion {
        /// Le clip réglé.
        clip: ItemId,
        /// Ses mouvements nouveaux.
        motion: Motion,
    },
    /// `set_clip` : les effets de l'image d'un clip (SV-446), entiers.
    Picture {
        /// Le clip réglé.
        clip: ItemId,
        /// Ses effets nouveaux, en boîte : une opération reste petite.
        effects: Box<VideoEffects>,
    },
    /// `set_clip` : le clip, et la liste de ses effets d'extension (SV-510).
    Added(ItemId, Vec<ExtensionEffect>),
    /// `set_clip` : la stabilisation d'un clip (SV-522) ; `None` arrête son analyse.
    Steady(ItemId, Option<Stabilization>),
    /// `set_clip` : l'incrustation d'un clip (SV-447), ou son retrait.
    Key {
        /// Le clip réglé.
        clip: ItemId,
        /// Son incrustation nouvelle, ou aucune.
        key: Option<Key>,
    },
    /// `set_clip` : le masque d'un clip (SV-447), entier, ou son retrait.
    Mask {
        /// Le clip réglé.
        clip: ItemId,
        /// Son masque nouveau, ou aucun, en boîte comme les effets.
        mask: Option<Box<Mask>>,
    },
    /// `set_clip` : le sujet du clip suivi d'après un fichier (SV-502).
    Follow {
        /// Le clip suivi.
        clip: ItemId,
        /// Ce que le suivi demande, en boîte comme les effets.
        tracking: Box<super::Tracking>,
    },
    /// `add_track` : une piste vide, après les autres.
    AddTrack {
        /// Sa nature.
        kind: TrackKind,
        /// Son nom.
        name: String,
    },
    /// `remove_track` : une piste et tout ce qu'elle porte.
    RemoveTrack {
        /// La piste retirée.
        track: TrackId,
    },
    /// `set_track` : une piste tue ou rendue au rendu, verrouillée ou
    /// ouverte, un seul réglage par appel.
    SetTrack {
        /// La piste réglée.
        track: TrackId,
        /// Le réglage.
        setting: TrackSetting,
    },
    /// `set_track` : la piste baisse sous une autre, ou plus (SV-414).
    Duck {
        /// La piste réglée.
        track: TrackId,
        /// Sous quelle piste, et de combien ; `None` le retire.
        duck: Option<Ducking>,
    },
    /// `media_analyze` op `loudness` sur la source du clip, puis `set_clip`
    /// du volume qui l'amène à `target` (SV-414) : un seul pas d'écriture.
    Normalize {
        /// Le clip réglé.
        clip: ItemId,
        /// Son média.
        media: String,
        /// Sa source, en temps du média : ce qui s'entend du clip.
        source: TimeRange,
        /// La sonie visée, en LUFS : −14, −16 ou −23.
        target: i32,
    },
    /// `set_clip` : un clip lu à l'envers, ou remis à l'endroit (SV-428).
    Reverse {
        /// Le clip réglé.
        clip: ItemId,
        /// À l'envers ou non.
        reverse: bool,
    },
    /// `set_clip` : un clip rejoué en rampe de vitesse (SV-428).
    Ramp {
        /// Le clip rejoué.
        clip: ItemId,
        /// Le préréglage.
        ramp: SpeedRamp,
    },
    /// `insert { freeze }` : la trame du média `media` qui commence en
    /// `start`, figée `hold` en `at` sur la piste `track`, ce qui suit
    /// reculant sur toutes les pistes (SV-428).
    Freeze {
        /// La piste qui la reçoit.
        track: TrackId,
        /// Son début : un instant absolu.
        at: Timecode,
        /// L'identifiant du média, tel que `media_list` l'écrit.
        media: String,
        /// L'instant du média figé.
        start: Timecode,
        /// Combien de temps il est tenu.
        hold: Timecode,
    },
    /// `extract` : `range` ôté de chaque piste libre, le trou refermé (SV-429).
    Extract {
        /// L'intervalle retiré, sur des trames.
        range: TimeRange,
    },
    /// `batch` : des opérations de `timeline_edit` jouées dans l'ordre, tout
    /// ou rien, en un seul pas d'historique (SV-403) — le geste fait sur
    /// une sélection de plusieurs clips (SV-404).
    Batch(Vec<Op>),
    /// `media_import {recipe}` : une recette posée, réglée ou arrêtée (SV-513).
    Recipe(super::recipe::Tune),
}
