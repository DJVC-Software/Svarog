//! Le compilateur : une timeline devient le [`FilterGraph`] que ffmpeg
//! exécute (docs/INGENIERIE.md § 2.5). Du code pur, fixé à la lettre par
//! un instantané (`snapshots/`) : une timeline donnée produit un graphe
//! donné, à l'octet près.
//!
//! La timeline se lit par [`Timeline::segments`] — les intervalles sur
//! lesquels l'ensemble des clips actifs ne change pas — et chaque
//! segment devient une branche par sortie du graphe.
//!
//! Côté image (SV-072, `video.rs`), chaque piste vidéo : un clip
//! (`clip.rs`), ouvert comme entrée, taillé à l'intervalle et ramené à
//! la résolution et à la cadence de la timeline, joué à la vitesse qu'il
//! porte (SV-073, `speed.rs`) ; ou un trou (`gap.rs`), du noir de la
//! même durée. Les branches s'enchaînent par `concat` (`concat.rs`), qui
//! écrit la sortie vidéo — ou l'étiquette que lit ce qui se pose
//! par-dessus, les calques texte puis le filtre `subtitles`.
//!
//! Un fondu (SV-075, `transitions.rs` et `fade.rs`) ne découpe pas les
//! segments : il découpe la suite des branches. Les pièces se groupent
//! en **suites** qu'aucun fondu ne sépare, chacune passe par son
//! `concat`, et les suites se replient par `xfade` sur l'image et
//! `acrossfade` sur le son. Où le mélange tombe — `[C − D/2, C + D/2)`
//! autour de la coupe — est une règle du domaine
//! ([`Transition::footprint`](svarog_timeline::Transition::footprint)),
//! que le compilateur **lit** puis cale sur la trame de sortie
//! (`transitions/grid.rs`, SV-284) : sans cela, les pièces que les
//! poignées élargissent ne valent aucun compte entier de trames et
//! échappent à l'épinglage de `pin.rs`. Ce que l'emprise calée coûte,
//! `ceil(D/2)` trames de source de plus de chaque côté, se juge avant
//! tout nœud.
//!
//! Côté son (SV-074, `audio.rs`), chaque piste qui sonne — la piste
//! vidéo par l'audio de ses clips, les pistes audio par le leur — rend
//! la même suite de segments, et les pistes s'ajoutent par `amix`. La
//! branche audio d'un clip reprend l'entrée que sa branche vidéo a
//! ouverte, et c'est pourquoi la passe vidéo rend la liste de ce qu'elle
//! a ouvert : une entrée est un fichier, pas un flux, et ffmpeg en prend
//! l'image et le son. Sans son nulle part, la sortie
//! audio reste le silence de la durée de la timeline (`silence.rs`).
//!
//! Chaque instant s'écrit comme ffmpeg le lit (`time.rs`) : des secondes
//! décimales à la microseconde, une cadence en fraction.
//!
//! Ce qui se pose sur l'image montée vient après `concat`, dans cet
//! ordre : les calques texte des pistes `Text` (SV-076, `text.rs`), un
//! `drawtext` par calque, puis les sous-titres incrustés (SV-077,
//! `subtitles.rs`). Le dernier de cette chaîne écrit la sortie vidéo du
//! graphe ; sans rien à poser, c'est `concat`. Pour les sous-titres, le
//! compilateur reçoit le chemin du script ASS, pas le `.srt` de la
//! demande — le convertir ([`srt_to_ass`](crate::srt_to_ass)) et l'écrire
//! sur le disque appartient à l'adaptateur (SV-079) ; pour les calques,
//! il reçoit les polices déjà résolues ([`Assets`]) : ici tout reste du
//! code pur.
//!
//! Rendre **une trame** (SV-082, `single.rs`) est un cas de la fenêtre,
//! et non une fenêtre d'une trame : la fenêtre s'ancre au **début du
//! segment** qui tient l'instant, et l'index de la trame s'y compte.
//! `single.rs` dit pourquoi — l'ancre d'une branche décide de l'identité
//! de ses trames, et la déplacer en change une sur trois.
//!
//! Rendre une **fenêtre** plutôt que le tout (SV-081, `window.rs`) ne
//! change rien à cette mécanique : les segments sont retaillés à
//! l'intervalle et le reste suit, parce qu'une branche n'écrit que des
//! temps de source et des durées. Seuls trois instants se décalent — la
//! durée de la sortie audio, les instants de visibilité des calques et
//! l'`offset` d'un `xfade`, qui n'est pas une branche mais une jointure
//! —, et `window.rs` dit lesquels et pourquoi.
//!
//! Les pistes vidéo se posent l'une sur l'autre, du fond vers le haut
//! (SV-401, `compose.rs`) : une piste supérieure se monte sur un fond
//! transparent, puis `overlay` la pose sur ce qui est dessous.
//!
//! Tout ce que ce cas ne couvre pas — une transition que la borne de la fenêtre traverse (`transitions.rs`),
//! une piste de sous-titres —
//! est refusé avant de construire quoi que ce soit
//! ([`Error::Unsupported`]) : un rendu est entier ou refusé. Une piste
//! `Subtitle` en fait partie : elle ne porte rien que le compilateur
//! puisse lire, les sous-titres arrivant avec la demande.

use std::path::Path;

use svarog_media::MediaIndex;
use svarog_timeline::{TimeRange, Timeline, TimelineSettings};

use crate::domain::{Error, overflow};
use crate::effect_book::EffectBook;
use crate::fonts::FontIndex;
use crate::graph::{AudioLabel, FilterGraph, FilterNode, Labels, VideoLabel};

pub use self::shot::{Mixing, Shot, compile_shot};
pub(crate) use self::subtitles::caption_fonts;
pub use self::text::{Moment, Pass, Rounded, TextPlan, moment, text_plan};

use self::compose::Ground;

mod added;
mod audio;
mod blend;
mod camera;
mod capture;
mod clip;
mod compose;
mod concat;
mod curve;
mod duck;
mod effects;
mod fade;
mod gap;
mod grade;
mod image;
mod level;
mod motion;
mod pan;
mod picture;
mod pin;
mod sense;
mod shot;
mod silence;
// L'adaptateur d'aperçu (`ffmpeg/frame.rs`) y lit la fenêtre d'une trame.
pub(crate) mod single;
mod speed;
mod steady;
// L'adaptateur d'aperçu (`ffmpeg/frame/graph.rs`) y prend le nœud qui
// incruste les sous-titres, celui du rendu (SV-455).
pub(crate) mod subtitles;
// `pub(crate)` pour les seuls tests : l'adaptateur d'aperçu
// (`ffmpeg/frame.rs`) y prend l'index de médias écrit en JSON, la seule
// entrée du dépôt qui n'ait aucun fichier à sonder.
#[cfg(test)]
pub(crate) mod tests;
mod text;
mod time;
mod track;
mod transitions;
mod video;
mod window;

/// Où sont les fichiers que le graphe nommera : les médias des clips et
/// les polices des calques texte ; et ce que font les effets d'extension.
///
/// Deux résolutions de même nature — un nom du domaine vers un fichier du
/// poste — tenues ensemble pour que [`compile()`] reste pur : il lit ces
/// tables, il ne cherche rien, et le graphe d'une timeline donnée est le
/// même d'un poste à l'autre. Ce qu'une table ignore devient un refus
/// nommé ([`Error::UnknownMedia`], [`Error::FontNotFound`]), jamais un
/// graphe qui échouerait au lancement.
#[derive(Debug, Clone, Copy)]
pub struct Assets<'a> {
    /// Où sont les fichiers des médias que les clips nomment.
    pub media: &'a MediaIndex,
    /// Où sont les fichiers des polices que les styles nomment
    /// ([`FontIndex::detect`] les lit du poste).
    pub fonts: &'a FontIndex,
    /// Ce que font les effets d'extension que les clips nomment (SV-510) ;
    /// [`EffectBook::none`] sans extension.
    pub effects: &'a EffectBook,
}

/// Le graphe de filtres de `timeline`, ses fichiers lus dans `assets`.
///
/// `range` dit la fenêtre à rendre plutôt que le tout (SV-081) ;
/// `burn_in` est le script ASS à incruster sur l'image montée, s'il y en
/// a un. Le graphe rendu passe [`FilterGraph::validate`] : ses deux
/// sorties sont écrites.
///
/// La fenêtre est revalidée ici, bien que
/// [`RenderJob::new`](crate::RenderJob::new) l'ait déjà fait : cette
/// fonction est publique, et une fenêtre hors timeline ne donnerait
/// aucune pièce, donc un `concat=n=0` que `validate()` laisse passer.
///
/// # Errors
///
/// Dans cet ordre : [`Error::EmptyTimeline`] sur une durée nulle ; ce
/// que la fenêtre refuse — [`Error::RangeOutsideTimeline`],
/// [`Error::RangeOffFrame`] ; ce que `track.rs` refuse des
/// pistes — [`Error::Unsupported`], [`Error::NoVideoTrack`] — puis ce
/// que `transitions.rs` refuse d'un fondu — [`Error::TransitionOutsideTimeline`]
/// pour une emprise qui sort de la timeline, [`Error::Unsupported`] pour
/// une emprise que la borne de la fenêtre traverse,
/// [`Error::TransitionShorterThanAFrame`],
/// [`Error::TransitionWithoutHandle`] ; ce que chaque clip refuse —
/// [`Error::UnknownMedia`] si l'index ne connaît pas son média,
/// [`Error::SpeedOutOfRange`] hors de `[1/4, 4]` ;
/// [`Error::FontNotFound`] si l'index des polices ne connaît pas celle
/// d'un calque ; [`Error::SubtitlePathNotUtf8`] si le chemin du script
/// ne s'écrit pas dans le texte du graphe ; [`Error::TimeOverflow`] si
/// un calcul sur le temps déborde.
///
/// C'est [`compile_shot`] sur tout ce qu'on entend, hors des pistes
/// guide : le cas de l'aperçu, et d'un rendu qui ne tait aucune piste.
pub fn compile(
    timeline: &Timeline,
    assets: Assets<'_>,
    range: Option<TimeRange>,
    burn_in: Option<&Path>,
) -> Result<FilterGraph, Error> {
    compile_shot(
        timeline,
        assets,
        Shot {
            range,
            burn_in,
            mixing: Mixing::Heard,
            audition: false,
            clear: false,
        },
    )
}

/// Le graphe en construction : ses étiquettes, les réglages de la
/// timeline que chaque branche rejoint, les tables où les fichiers se
/// lisent. Chaque sous-module y ajoute sa part.
struct Builder<'a> {
    graph: FilterGraph,
    labels: Labels,
    settings: TimelineSettings,
    assets: Assets<'a>,
    /// Ce qui est sous la piste vidéo en cours de montage
    /// (`compose.rs`).
    ground: Ground,
    /// Ce qui est sous la piste du fond : le noir, ou le transparent d'un
    /// rendu à alpha (`Shot::clear`).
    base: Ground,
}

impl<'a> Builder<'a> {
    /// Un graphe vide dont les deux sorties sont les premières
    /// étiquettes : `[v1]` et `[a1]`.
    fn new(settings: TimelineSettings, assets: Assets<'a>) -> Self {
        let mut labels = Labels::default();
        let outputs = (labels.video(), labels.audio());
        Self {
            graph: FilterGraph::new(outputs),
            labels,
            settings,
            assets,
            ground: Ground::Opaque,
            base: Ground::Opaque,
        }
    }

    /// Ajoute le filtre `name` lu de `input` et rend l'étiquette vidéo
    /// neuve qu'il écrit.
    fn video_node<K, V>(
        &mut self,
        name: &str,
        args: impl IntoIterator<Item = (K, V)>,
        input: VideoLabel,
    ) -> VideoLabel
    where
        K: Into<String>,
        V: Into<String>,
    {
        let out = self.labels.video();
        self.graph
            .nodes
            .push(FilterNode::new(name, args, [input.into()], [out.into()]));
        out
    }

    /// Ajoute le filtre `name` lu de `input` et rend l'étiquette audio
    /// neuve qu'il écrit.
    fn audio_node<K, V>(
        &mut self,
        name: &str,
        args: impl IntoIterator<Item = (K, V)>,
        input: AudioLabel,
    ) -> AudioLabel
    where
        K: Into<String>,
        V: Into<String>,
    {
        let out = self.labels.audio();
        self.graph
            .nodes
            .push(FilterNode::new(name, args, [input.into()], [out.into()]));
        out
    }
}
