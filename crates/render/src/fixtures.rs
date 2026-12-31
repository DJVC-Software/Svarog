//! Un exemplaire de chaque variante d'[`Error`] : ce sur quoi la table des
//! codes du serveur MCP (ADR 0007) se prouve exhaustive.
//!
//! Derrière la feature `fixtures`, ou en test du crate : du code de test
//! dans la bibliothèque, compilé sur demande seulement, sur le patron de
//! `svarog_timeline::fixtures` (SV-139). Une variante nouvelle prend son
//! exemplaire ici, dans la liste de sa famille.
//!
//! Une entrée de `samples!` nomme une variante et l'écrit une fois : le
//! `match` de [`variant_name`] et la liste d'[`errors`] sortent de la même
//! liste. Une variante nouvelle n'a donc ni entrée, ni bras, et ce `match`
//! sans joker arrête la compilation sur elle : l'exemplaire n'est pas
//! réclamé par un décompte que l'on peut oublier de bouger — comme celui
//! des tables sœurs (`media`, `project`, `timeline`), écrit en littéral —
//! mais par le compilateur.
//!
//! [`Error`] n'enveloppe aucun sous-enum d'erreur — elle ne porte rien qui
//! ait un destructeur (voir `domain/error.rs`) : ses enums auxiliaires
//! ([`GraphOutput`], [`RenderFile`], [`Unsupported`], [`SrtDefect`]) sont
//! des champs, et c'est la variante qui porte le code, pas la valeur du
//! champ — un exemplaire par variante couvre donc ce qu'une table mappe.
//! Un exemplaire n'en fixe qu'une valeur sur quinze ; ce que les onze
//! autres s'écrivent est fixé par les tests du module qui les rend, en
//! listes écrites à la main qu'aucun `match` sans joker ne tient
//! complètes. C'est `details` (SV-152) qui publiera ces valeurs, et c'est
//! là qu'il faudra les fermer (consigné au backlog, SV-260).
//!
//! Aucun exemplaire ne nomme un chemin de poste : [`Error`] n'en porte
//! pas, le fichier en cause est nommé par [`RenderFile`] et son chemin va
//! au journal (docs/INGENIERIE.md § 7).

use std::io;
use std::process::ExitStatus;

use svarog_timeline::{Error as TimelineError, IdGen, Operation, Ratio, TimeRange, Timecode};

use crate::domain::{
    Container, Error, GraphOutput, Handle, RenderFile, SrtDefect, Unsupported, VideoCodec,
};

/// Les exemplaires, et le `match` sans joker qui les tient complets.
///
/// Une entrée nomme une variante et l'écrit une fois : [`variant_name`] en
/// tire son bras, [`errors`] son exemplaire. Les deux ne peuvent donc pas
/// diverger — une variante sans entrée n'a pas de bras, et le `match` ne
/// compile pas.
macro_rules! samples {
    ( $( $variant:ident $( { $( $field:ident : $value:expr ),+ $(,)? } )? ),+ $(,)? ) => {
        /// Le nom de la variante d'un refus : ce qu'un test nomme quand
        /// deux exemplaires se retrouvent sous le même code.
        #[must_use]
        pub fn variant_name(error: &Error) -> &'static str {
            match error {
                $( Error::$variant { .. } => stringify!($variant), )+
            }
        }

        /// Un exemplaire de chaque variante d'[`Error`], par famille : ce
        /// que la tâche refuse, ce que le graphe refuse, ce que le
        /// compilateur ne sait pas traduire, ce qu'un fichier de
        /// sous-titres a de mal formé, et ce que l'adaptateur ffmpeg
        /// rapporte.
        ///
        /// # Errors
        ///
        /// Celle du domaine du temps : les exemplaires qui nomment un
        /// intervalle, une durée, une vitesse ou un identifiant les tirent
        /// par les écritures du domaine au lieu de les contourner.
        pub fn errors() -> Result<Vec<Error>, TimelineError> {
            Ok(vec![
                $( Error::$variant $( { $( $field: $value ),+ } )? ),+
            ])
        }
    };
}

samples! {
    // Ce que la tâche refuse avant tout lancement : un intervalle hors de
    // la timeline, un intervalle qui ne commence pas sur une trame, une
    // sortie sans chemin, un index de médias présenté ailleurs, un
    // encodage que ffmpeg n'écrirait pas, un avancement hors bornes.
    RangeOutsideTimeline {
        range: TimeRange::new(Timecode::new(2, 1)?, Timecode::new(4, 1)?)?,
        duration: Timecode::new(5, 1)?,
    },
    RangeOffFrame {
        range: TimeRange::new(Timecode::new(101, 50)?, Timecode::new(2, 1)?)?,
        at: Timecode::new(101, 50)?,
        unit: Timecode::new(1, 25)?,
        previous: Timecode::new(2, 1)?,
    },
    EmptyOutputPath,
    PresentedMediaIndex,
    FrameMismatch {
        frame: (1080, 1920),
        resolution: (1920, 1080),
    },
    CrfOutOfRange { value: 60 },
    IncompatibleContainer {
        codec: VideoCodec::ProResProxy,
        container: Container::Mp4,
    },
    PercentOutOfRange { value: 120 },
    // Ce que le graphe de filtres refuse : aucun nœud, ou une sortie que
    // `-map` ne saurait prendre nulle part.
    EmptyGraph,
    UnproducedOutput { output: GraphOutput::Audio },
    // Ce que le compilateur refuse de traduire : un trait qu'il ne prend
    // pas encore, une timeline dont il n'y a rien à tirer, un média ou une
    // police qu'il ne trouve pas, une vitesse hors bornes, un fondu dont
    // le matériau ou la durée ne tiennent pas, un calcul débordé.
    Unsupported {
        what: Unsupported::TransitionAcrossWindow,
    },
    EmptyTimeline,
    NoVideoTrack,
    UnknownMedia { id: IdGen::new().fresh()? },
    FontNotFound { layer: IdGen::new().fresh()? },
    SpeedOutOfRange { speed: Ratio::new(9, 2)? },
    TransitionWithoutHandle {
        at: Timecode::new(2, 1)?,
        side: Handle::Tail,
        missing: Timecode::new(1, 4)?,
    },
    TransitionOutsideTimeline {
        at: Timecode::new(2, 1)?,
    },
    TransitionShorterThanAFrame {
        at: Timecode::new(2, 1)?,
        frame: Timecode::new(1, 25)?,
    },
    TimeOverflow {
        operation: Operation::Add(Timecode::new(i64::MAX, 1)?, Timecode::new(1, 1)?),
    },
    // Ce que les sous-titres de la demande refusent : une ligne du `.srt`
    // qui ne se lit pas, et deux valeurs que le script ASS ne saurait
    // porter.
    Srt { line: 12, defect: SrtDefect::Timing },
    SubtitleFontName,
    SubtitlePathNotUtf8,
    // Ce que la demande d'un aperçu refuse d'elle-même, avant tout
    // processus : une largeur qui ne laisse aucune hauteur au cadre.
    FrameTooNarrow {
        width: 10,
        resolution: (1920, 64),
    },
    // Ce que l'adaptateur ffmpeg rapporte : un fichier qui n'a pas
    // répondu, un processus qui ne se lance ou ne se suit plus, une trame
    // d'aperçu tronquée, un ffmpeg en échec, un fil de la file qui ne
    // s'est pas créé, et l'arrêt demandé.
    File {
        file: RenderFile::SubtitleSource,
        kind: io::ErrorKind::NotFound,
    },
    Spawn { kind: io::ErrorKind::PermissionDenied },
    FrameSize { expected: 8_294_400, found: 0 },
    Follow { kind: io::ErrorKind::BrokenPipe },
    Ffmpeg { status: failed_exit() },
    Worker { kind: io::ErrorKind::OutOfMemory },
    Cancelled,
}

/// Le code de sortie d'un ffmpeg qui a échoué : un [`ExitStatus`] ne se
/// fabrique pas, il se récolte — sauf par l'extension de la plateforme,
/// où le brut n'a pas la même forme des deux côtés.
pub(crate) fn failed_exit() -> ExitStatus {
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt;
        ExitStatus::from_raw(1)
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::ExitStatusExt;
        ExitStatus::from_raw(256)
    }
}
