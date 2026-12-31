//! Ce qui empêche de lancer un rendu, ou de le mener à son terme
//! (docs/INGENIERIE.md § 2.4). Chaque variante nomme ce qu'elle refuse.
//!
//! Aucune variante ne porte de `String` ni de `Vec` — ni le
//! `svarog_timeline::Error`, qui en porte : les presets (`presets.rs`)
//! construisent leur encodage dans un `const`, et un `Result<_, Error>`
//! ne s'y déconstruit que si `Error` n'a rien à détruire. C'est pourquoi
//! ce que l'adaptateur ffmpeg (SV-079) rapporte d'un échec se réduit à
//! des valeurs sans destructeur — un [`RenderFile`], un
//! [`io::ErrorKind`], un [`ExitStatus`] — et que le chemin, le message du
//! système et les dernières lignes de stderr vont au journal.
//!
//! Corollaire, et promesse publique du crate depuis SV-080 : aucune
//! variante ne porte rien qui ne soit `Clone`. La file mémorise l'issue
//! d'un rendu et la rend à chaque `status`, quand l'attente d'une
//! [`RenderHandle`](crate::RenderHandle) ne se fait qu'une fois.

use std::io;
use std::process::ExitStatus;

use svarog_timeline::{LayerId, MediaId, Operation, Ratio, TimeRange, Timecode};

use super::encoding::{Container, VideoCodec};
use super::handle::Handle;
use super::outputs::{GraphOutput, RenderFile};
use super::srt::SrtDefect;
use super::unsupported::Unsupported;

/// Règle violée par une tâche de rendu, ou ce qui l'a fait échouer.
///
/// Les règles de la tâche ([`RenderJob::new`](crate::RenderJob::new)), de
/// son encodage ([`Encoding::new`](crate::Encoding::new),
/// [`Crf::new`](crate::Crf::new)) et de sa progression
/// ([`Percent::new`](crate::Percent::new)) d'abord, puis celles du graphe
/// de filtres ([`FilterGraph::validate`](crate::FilterGraph::validate))
/// et de sa compilation ([`compile()`](crate::compile())) ;
/// [`Cancelled`](Self::Cancelled) est l'issue que le port promet
/// à qui demande l'arrêt ([`Cancel`](crate::Cancel)). Ce que l'adaptateur
/// ffmpeg (SV-079) reconnaît dans l'échec du processus — police
/// introuvable, codec absent, disque plein — arrive avec ses variantes
/// (SV-088).
#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    /// L'intervalle à rendre est pris dans la timeline : il commence à
    /// zéro ou après, et finit à sa durée ou avant. Une timeline vide n'a
    /// donc aucun intervalle à rendre.
    #[error("intervalle {range:?} hors de la timeline de {duration:?} s")]
    RangeOutsideTimeline {
        /// Intervalle refusé.
        range: TimeRange,
        /// Durée de la timeline ([`svarog_timeline::Timeline::duration`]).
        duration: Timecode,
    },
    /// Une borne de l'intervalle à rendre — son début ou sa fin — **ne**
    /// tombe **pas** sur une frontière de trame. La règle, ce qu'elle
    /// protège et ce qu'elle refuse au passage à cadence non entière sont
    /// écrites une fois, dans `domain/range.rs`.
    ///
    /// **Second producteur depuis SV-289**, au contrat plus étroit :
    /// `compile/single/pinning.rs` la prononce sur une **pièce**
    /// intérieure à une fenêtre d'aperçu, pour une demande qui portait un
    /// **instant** et aucun intervalle. `range` n'y est donc pas ce que
    /// l'appelant a demandé, et `previous` ne lui promet rien. Lui donner
    /// sa propre variante est l'affaire de **SV-290**.
    #[error(
        "intervalle {range:?} : {at:?} s ne tombe pas sur une trame de {unit:?} s ; \
         la trame précédente commence à {previous:?} s"
    )]
    RangeOffFrame {
        /// Intervalle refusé.
        range: TimeRange,
        /// La borne refusée : le début, ou la fin quand le début passe.
        at: Timecode,
        /// Durée d'une trame à la cadence de la timeline.
        unit: Timecode,
        /// Début de la trame qui contient `at` : une borne que l'appelant
        /// peut reprendre telle quelle, là où l'unité seule lui laisse le
        /// calcul à faire — **sauf sur le chemin d'aperçu**, où il n'a
        /// demandé aucun intervalle (voir ci-dessus).
        previous: Timecode,
    },
    /// Une sortie s'écrit quelque part : un chemin vide n'est pas un
    /// fichier.
    #[error("chemin de sortie vide")]
    EmptyOutputPath,
    /// L'index d'un rendu final est celui du **projet**, jamais un index
    /// présenté ailleurs
    /// ([`presented_by`](svarog_media::MediaIndex::presented_by)).
    ///
    /// Un tel index nomme les proxys de travail à la place des sources :
    /// c'est ce que l'aperçu se donne à lire (SV-287), et un rendu livré
    /// d'un proxy 540p ne se rattrape pas. L'aveu voyage avec l'index
    /// ([`is_presented`](svarog_media::MediaIndex::is_presented)), donc
    /// le refus vaut pour tout appelant et non pour le seul module qui
    /// n'en avait pas besoin.
    #[error("index de médias présenté ailleurs : un rendu final lit les sources")]
    PresentedMediaIndex,
    /// Le preset exige un autre cadre que celui du projet, et la sortie ne
    /// demande pas de bandes (SV-445, `fit.rs`) : l'image ne se déforme
    /// jamais, elle se recadre dans le projet ou se met en bandes.
    #[error(
        "projet en {} × {}, le préréglage exige {} × {} : recadrer le projet à ce cadre, \
         ou exporter avec des bandes",
        resolution.0,
        resolution.1,
        frame.0,
        frame.1
    )]
    FrameMismatch {
        /// Le cadre que le preset exige
        /// ([`OutputPreset::frame`](crate::OutputPreset::frame)).
        frame: (u32, u32),
        /// Le cadre du projet.
        resolution: (u32, u32),
    },
    /// Le facteur de qualité de `libx264` et `libx265` va de 0 à 51.
    #[error("CRF {value} : attendu au plus 51")]
    CrfOutOfRange {
        /// Valeur refusée.
        value: u8,
    },
    /// Le muxer de ffmpeg n'écrit pas ce codec dans ce conteneur
    /// (`ProRes` en MP4) : le rendu échouerait au lancement.
    #[error("codec {codec:?} en conteneur {container:?} : ffmpeg ne l'écrit pas")]
    IncompatibleContainer {
        /// Codec vidéo refusé.
        codec: VideoCodec,
        /// Conteneur qui ne le prend pas.
        container: Container,
    },
    /// Un avancement se dit de 0 à 100.
    #[error("avancement {value} % : attendu au plus 100")]
    PercentOutOfRange {
        /// Valeur refusée.
        value: u8,
    },
    /// Un graphe de filtres sans nœud n'a rien à rendre.
    #[error("graphe de filtres vide")]
    EmptyGraph,
    /// Chaque sortie d'un graphe de filtres est écrite par l'un de ses
    /// nœuds : `-map` ne saurait la prendre ailleurs.
    #[error("sortie {output} du graphe écrite par aucun nœud")]
    UnproducedOutput {
        /// Laquelle des deux.
        output: GraphOutput,
    },
    /// Le compilateur ne traduit pas encore ce trait de la timeline : le
    /// rendu est refusé avant tout lancement, jamais rendu à moitié.
    /// Provisoire, comme la liste d'[`Unsupported`] : chaque ticket du
    /// jalon en retire une entrée.
    #[error("le compilateur ne prend pas encore en charge {what}")]
    Unsupported {
        /// Ce qui manque.
        what: Unsupported,
    },
    /// Une timeline de durée nulle n'a rien à rendre : aucun segment,
    /// donc aucune branche à enchaîner.
    #[error("timeline vide : rien à rendre")]
    EmptyTimeline,
    /// Un rendu écrit une vidéo ; une timeline sans piste vidéo n'a rien
    /// à mettre sous la sortie vidéo du graphe.
    #[error("aucune piste vidéo dans la timeline")]
    NoVideoTrack,
    /// Un clip nomme un média que l'index ne connaît pas : aucun fichier
    /// à ouvrir pour lui.
    #[error("média {id:?} inconnu de l'index")]
    UnknownMedia {
        /// Identifiant que le clip porte.
        id: MediaId,
    },
    /// Aucune police du poste ne porte le nom du style d'un calque texte :
    /// `drawtext` dessine d'un fichier, et il n'y en a pas.
    #[error("calque {layer:?} : aucune police de ce nom sur ce poste")]
    FontNotFound {
        /// Calque dont le style nomme la police.
        layer: LayerId,
    },
    /// Un clip joue trop lentement ou trop vite pour le MVP : de `1/4` à
    /// `4`, bornes comprises. La borne basse est celle d'`atempo`, qui
    /// portera la vitesse de l'audio des clips et ne descend pas sous
    /// `0,5` par étage — deux étages composés atteignent `1/4` ; la borne
    /// haute est une décision du MVP, que `setpts` comme `atempo`
    /// dépasseraient.
    #[error("vitesse {speed:?} : attendue entre 1/4 et 4")]
    SpeedOutOfRange {
        /// Vitesse refusée, telle que le clip la porte.
        speed: Ratio,
    },
    /// Un fondu réclame `D/2` de source de plus de chaque côté de sa
    /// coupe ([`Transition::footprint`](svarog_timeline::Transition::footprint))
    /// et l'un des deux clips ne l'a pas : sa source commence trop tôt
    /// dans le média, ou finit trop tard.
    ///
    /// Un refus, non un [`Unsupported`] : ce n'est pas « pas encore »,
    /// c'est « pas avec ce matériau ». Et il est nécessaire — mesuré sur
    /// ffmpeg 9.0.1, la poignée de queue absente laisse `xfade` rendre la
    /// **bonne durée** en **perdant le fondu**, code de sortie 0 et aucun
    /// message : aucune sonde de durée ne le voit.
    ///
    /// Le **côté** est nommé : avancer le point d'entrée de l'entrant et
    /// reculer le point de sortie du sortant sont deux gestes différents,
    /// et le compilateur sait lequel manque au moment où il refuse.
    #[error("transition en {at:?} s : {missing:?} s de source manquante {side}")]
    TransitionWithoutHandle {
        /// Coupe qui porte le fondu.
        at: Timecode,
        /// Côté de la coupe dont la poignée manque.
        side: Handle,
        /// Ce qui manque au clip de ce côté-là, en temps de source.
        missing: Timecode,
    },
    /// Un fondu dont l'emprise
    /// ([`Transition::footprint`](svarog_timeline::Transition::footprint))
    /// sort de la **timeline entière** : sa durée excède ce que l'un des
    /// deux clips occupe.
    /// [`Track::set_transition`](svarog_timeline::Track::set_transition)
    /// le refuse déjà (`TransitionTooLong`), mais un fichier relu sans
    /// ses règles le porte — la relecture ne fait que **rapporter** les
    /// violations — et il arrive jusqu'ici.
    ///
    /// Distinct d'[`Unsupported::TransitionAcrossWindow`], qui ne se
    /// prononce plus que sur une **fenêtre** réellement demandée : sans
    /// cette séparation, un rendu entier renvoyait le monteur chercher la
    /// borne d'un intervalle qu'il n'avait pas donné.
    #[error("transition en {at:?} s : son emprise sort de la timeline")]
    TransitionOutsideTimeline {
        /// Coupe qui porte le fondu.
        at: Timecode,
    },
    /// Un fondu plus court qu'une trame de la timeline. Le compilateur
    /// quantifie chaque branche à la grille (`fps=`) et rien n'aligne les
    /// coupes ([`Timeline::add_clip`](svarog_timeline::Timeline::add_clip)
    /// accepte n'importe quel instant) : sous la trame, ce que le fondu
    /// montre dépend d'où la coupe tombe.
    ///
    /// Porte aussi le cas où l'emprise ne se calcule pas — une durée
    /// nulle ou négative. C'est un filet, non un chemin : la relecture
    /// d'un fichier la refuse déjà (`Track::unvalidated`), et rien
    /// d'atteignable n'arrive ici par là.
    #[error("transition en {at:?} s : durée sous la trame de {frame:?} s")]
    TransitionShorterThanAFrame {
        /// Coupe qui porte le fondu.
        at: Timecode,
        /// Durée d'une trame à la cadence de la timeline.
        frame: Timecode,
    },
    /// Un calcul sur le temps de la timeline a débordé pendant la
    /// compilation — la borne d'un segment, l'instant de source d'un
    /// clip, la conversion en microsecondes d'une option de durée. Porte
    /// le calcul, pas le `svarog_timeline::Error` : celui-ci a un
    /// destructeur (voir l'en-tête du fichier).
    #[error("compilation : {operation} : résultat hors de l'étendue de Timecode")]
    TimeOverflow {
        /// Calcul qui a débordé, avec ses opérandes.
        operation: Operation,
    },
    /// Un fichier de sous-titres ne se lit pas à cette ligne. La ligne
    /// est comptée à partir de 1, comme un éditeur de texte l'affiche :
    /// c'est là que la correction se fait.
    #[error("sous-titres : ligne {line} : {defect}")]
    Srt {
        /// Ligne du fichier, à partir de 1.
        line: usize,
        /// Ce qu'elle a de mal formé.
        defect: SrtDefect,
    },
    /// Le nom de police d'un style de sous-titre s'écrit dans un champ de
    /// la ligne `Style:` du script ASS, que libass relit par ses
    /// virgules. La variante ne porte pas le nom : `Error` n'a pas de
    /// destructeur (voir l'en-tête du fichier).
    #[error("style de sous-titre : virgule ou saut de ligne dans le nom de police")]
    SubtitleFontName,
    /// Le chemin du script de sous-titres à incruster s'écrit dans le
    /// texte du `filter_complex`, qui est de l'UTF-8 ; un chemin qui ne
    /// s'y écrit pas ne peut pas être passé au filtre. La variante ne
    /// porte pas le chemin, pour la même raison que ci-dessus.
    #[error("chemin du script de sous-titres : pas de l'UTF-8")]
    SubtitlePathNotUtf8,
    /// La largeur demandée pour un aperçu ne laisse aucune hauteur : sur
    /// un cadre assez plat, `largeur × H / W` retombe à zéro et il n'y a
    /// pas d'image à cette échelle. Les deux valeurs sont nommées pour
    /// que l'appelant sache de combien remonter
    /// ([`FrameScale::layout`](crate::FrameScale::layout)).
    #[error(
        "aperçu de {width} px de large : le cadre {} × {} n'a plus de hauteur",
        resolution.0,
        resolution.1
    )]
    FrameTooNarrow {
        /// Largeur demandée, en pixels du cadre du projet.
        width: u32,
        /// Le cadre du projet
        /// ([`TimelineSettings::resolution`](svarog_timeline::TimelineSettings::resolution)).
        resolution: (u32, u32),
    },
    /// Un fichier que le rendu lit ou écrit n'a pas répondu : le `.srt` de
    /// la demande introuvable, un dossier provisoire qui ne se crée pas.
    /// Le rendu est refusé avant ffmpeg quand c'est une lecture d'entrée,
    /// comme le reste des entrées.
    #[error("{file} : {kind}")]
    File {
        /// Fichier en cause ; son chemin est au journal.
        file: RenderFile,
        /// Ce que le système a répondu.
        kind: io::ErrorKind,
    },
    /// ffmpeg n'a pas démarré : un binaire déplacé depuis la vérification
    /// du démarrage, des droits refusés. La ligne de commande est au
    /// journal.
    #[error("lancer ffmpeg : {kind}")]
    Spawn {
        /// Ce que le système a répondu.
        kind: io::ErrorKind,
    },
    /// Le tampon qu'un aperçu a lu sur la sortie de ffmpeg n'a pas la
    /// longueur de la disposition demandée : une trame tronquée n'est pas
    /// une trame (`ffmpeg/frame.rs`).
    ///
    /// Les deux comptes sont portés plutôt que l'erreur de
    /// [`svarog_media`], qui a un destructeur (voir l'en-tête du
    /// fichier) ; ce sont ceux que
    /// [`Frame::new`](svarog_media::Frame::new) compare.
    #[error("trame d'aperçu : {expected} octets attendus, {found} reçus")]
    FrameSize {
        /// Ce que la disposition dicte
        /// ([`FrameLayout::byte_len`](svarog_media::FrameLayout::byte_len)).
        expected: usize,
        /// Ce que ffmpeg a écrit.
        found: usize,
    },
    /// Le suivi du processus s'est interrompu : le tuyau où ffmpeg écrit
    /// sa progression ne se lit plus, ou sa fin ne s'obtient pas. Le
    /// processus est arrêté et la sortie partielle effacée, comme à
    /// l'annulation.
    #[error("suivre ffmpeg : {kind}")]
    Follow {
        /// Ce que le système a répondu.
        kind: io::ErrorKind,
    },
    /// ffmpeg a terminé en échec ; ses cinquante dernières lignes de
    /// stderr sont au journal, et la sortie partielle est effacée. C'est
    /// SV-088 qui les traduira en variantes nommées — police
    /// introuvable, codec absent, disque plein.
    #[error("ffmpeg a échoué : {status}")]
    Ffmpeg {
        /// Code de sortie, ou le signal qui a arrêté le processus.
        status: ExitStatus,
    },
    /// Un fil de la file de rendu ([`RenderQueue`](crate::RenderQueue))
    /// ne s'est pas créé : le système a refusé. La file n'en garde aucun,
    /// plutôt qu'une concurrence moindre que celle qu'on lui a demandée.
    #[error("fil de rendu : {kind}")]
    Worker {
        /// Ce que le système a répondu.
        kind: io::ErrorKind,
    },
    /// L'appelant a demandé l'arrêt ([`crate::Cancel`]) : le processus est
    /// arrêté, la sortie partielle effacée.
    #[error("rendu annulé")]
    Cancelled,
}

#[cfg(test)]
mod tests;
