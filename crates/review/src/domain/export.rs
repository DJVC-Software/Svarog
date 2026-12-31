//! L'export (SV-352) : le rendu de la timeline vers un fichier, que le
//! propriétaire lance, suit et arrête depuis la fenêtre, par
//! `render_start`, `render_status` et `render_cancel`.
//!
//! **Hors du bureau, comme le moniteur** (`monitor.rs`). Le bureau tient un
//! seul appel en vol, lecture ou écriture ; un rendu dure des minutes, et
//! rien de ce qui le lance, le suit ou l'arrête n'écrit dans le projet ni
//! ne change la scène. L'export tient donc son propre appel en vol, un à la
//! fois : un geste n'attend pas la fin d'un rendu pour être proposé. Le
//! client fait partir les appels dans l'ordre où ils viennent
//! (`client.rs`) : un suivi ne retient un geste que le temps de son
//! aller-retour, et l'agent, sur le serveur partagé, pas davantage —
//! `render_status` ne prend pas le verrou du projet. L'export est à la
//! fenêtre, non au bureau : une scène relue ne le change pas, et il ne se
//! lance que sur une scène montrée.
//!
//! **Le suivi est borné** (`flight.rs`) : un `render_status` part au plus
//! tôt une demi-seconde après la réponse du précédent, comptée sur
//! l'horloge que la fenêtre donne à chaque image, comme le suivi du
//! serveur partagé (`follow.rs`) ; deux par seconde au plus, quelle que
//! soit la cadence des images.
//!
//! **L'arrêt n'attend pas le suivi.** Demandé pendant un appel en vol — le
//! lancement ou un suivi —, il se montre aussitôt et part à sa réponse. Un
//! rendu déjà lancé ne s'arrête qu'entre deux blocs, et `render_cancel` le
//! rend encore `running` : le suivi continue jusqu'à son état final,
//! `cancelled`, ou `done` s'il a fini avant.
//!
//! **Le fichier est celui que la fenêtre a demandé** : un rendu fini ne dit
//! que le nom du sien (`crates/mcp/src/tools/render/report.rs`) ; le chemin
//! entier se garde ici, jugé avant le lancement (`output.rs`).

mod flight;
mod output;

use std::time::Duration;

use svarog_timeline::{TextPreset, Timecode};

pub use output::{Output, OutputError};

use super::{Refusal, Review, Said, TrackId};

/// L'export demandé : le préréglage, tel que le schéma de `render_start`
/// le nomme, et le fichier à écrire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// L'un des préréglages que `tools/list` a publiés.
    pub preset: String,
    /// Le fichier à écrire.
    pub output: Output,
    /// Un projet d'un autre cadre que le préréglage part en bandes au lieu
    /// d'être refusé (SV-445).
    pub letterbox: bool,
    /// Ce que l'export tait et écrit à part (SV-484).
    pub sound: Sound,
    /// L'image de couverture écrite à côté (SV-488), si elle est cochée.
    pub cover: Option<CoverOrder>,
}

/// La couverture demandée (SV-488) : l'image de `at`, `title` posé dessus
/// sous `preset` ; un titre vide donne l'image seule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverOrder {
    /// L'instant de l'image.
    pub at: Timecode,
    /// Le titre posé dessus.
    pub title: String,
    /// Le modèle du titre.
    pub preset: TextPreset,
}

/// Ce que l'export tait du mélange, et s'il écrit les pistes séparées
/// (SV-484) ; rien par défaut.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sound {
    /// Les pistes que l'export tait, sans toucher à leur muet.
    pub mute: Vec<TrackId>,
    /// Un WAV par piste entendue, à côté du fichier.
    pub stems: bool,
}

/// Ce que `render_start` dit du rendu qu'il met en file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Launched {
    /// Les avertissements des réseaux, tels que le serveur les écrit
    /// (SV-445).
    pub warnings: Vec<String>,
    /// Les pistes séparées que le rendu écrit, leurs fichiers (SV-484).
    pub stems: Vec<String>,
    /// La couverture écrite, son fichier (SV-488).
    pub cover: Option<String>,
}

/// Le nom d'un rendu dans la file du serveur, tel que `render_start` le
/// rend : la forme décimale d'un entier, qui ne se lit pas ici.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderId(pub String);

/// Où en est un rendu, tel que `render_status` ou `render_cancel` le dit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// En attente d'un fil.
    Queued,
    /// En cours ; son avancement en pour cent, une fois mesuré.
    Running(Option<u8>),
    /// Fini : la durée rendue.
    Done(Timecode),
    /// Échoué : son refus, tel que le serveur l'écrit.
    Failed(Refusal),
    /// Arrêté sur demande.
    Cancelled,
}

/// La réponse d'un appel d'export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exported {
    /// `render_start` a mis ce rendu en file, et ce qu'il en dit.
    Started(RenderId, Launched),
    /// `render_status` ou `render_cancel` a dit où il en est.
    Reported(Report),
}

/// Ce que la fenêtre montre de l'export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rendering {
    /// Rien n'est lancé.
    Idle,
    /// `render_start` attend sa réponse.
    Starting,
    /// Le rendu attend un fil.
    Queued,
    /// Le rendu tourne ; son avancement en pour cent, une fois mesuré.
    Running(Option<u8>),
    /// L'arrêt est demandé, et le rendu n'a pas encore son état final.
    Halting,
    /// Fini : la durée rendue.
    Done(Timecode),
    /// Ce qui l'a arrêté : le refus du lancement ou celui du rendu, tels
    /// que le serveur les écrit, un fichier déjà là, ou une réponse qui ne
    /// se lit pas.
    Failed(Said),
    /// Arrêté sur demande : le serveur a effacé ce qu'il avait écrit.
    Cancelled,
}

impl Rendering {
    /// Le constat que le panneau d'export affiche ; `None` tant que rien
    /// n'est lancé.
    #[must_use]
    pub const fn label(&self) -> Option<&'static str> {
        match self {
            Self::Idle => None,
            Self::Starting => Some("lancement"),
            Self::Queued => Some("en attente"),
            Self::Running(_) => Some("en cours"),
            Self::Halting => Some("arrêt"),
            Self::Done(_) => Some("fini"),
            Self::Failed(_) => Some("échec"),
            Self::Cancelled => Some("annulé"),
        }
    }

    /// Vrai tant que le rendu n'a pas d'issue : lancé, en file, en cours
    /// ou en train de s'arrêter. Rien d'autre ne se lance alors.
    #[must_use]
    pub(crate) const fn ongoing(&self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Queued | Self::Running(_) | Self::Halting
        )
    }
}

/// L'export de la fenêtre : où il en est, le fichier demandé, et l'appel en
/// vol (`flight.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    rendering: Rendering,
    output: Option<Output>,
    /// Le rendu que la file du serveur tient, tant qu'il n'a pas d'issue.
    id: Option<RenderId>,
    /// Un appel d'export attend sa réponse.
    flying: bool,
    /// L'arrêt demandé pendant ce vol, qui part à sa réponse.
    halt: bool,
    /// Une réponse arrivée, que la prochaine image date.
    landed: bool,
    /// L'instant de la dernière réponse, sur l'horloge de la fenêtre.
    answered_at: Option<Duration>,
    /// Ce que le lancement a averti : une durée ou une taille au-delà de
    /// la limite du réseau.
    warnings: Vec<String>,
    /// Les pistes séparées que le dernier lancement écrit.
    stems: Vec<String>,
    /// La couverture que le dernier lancement a écrite.
    cover: Option<String>,
}

impl Export {
    /// Rien n'est lancé.
    pub(super) const fn new() -> Self {
        Self {
            rendering: Rendering::Idle,
            output: None,
            id: None,
            flying: false,
            halt: false,
            landed: false,
            answered_at: None,
            warnings: Vec::new(),
            stems: Vec::new(),
            cover: None,
        }
    }

    /// Où en est l'export.
    #[must_use]
    pub const fn rendering(&self) -> &Rendering {
        &self.rendering
    }

    /// Les avertissements du dernier lancement, vides sans réseau dépassé.
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Le fichier du dernier export lancé, `None` avant le premier.
    #[must_use]
    pub const fn output(&self) -> Option<&Output> {
        self.output.as_ref()
    }
}

impl Review {
    /// L'export de la fenêtre.
    #[must_use]
    pub const fn export(&self) -> &Export {
        &self.export
    }

    /// Les préréglages que `render_start` accepte, tels que son schéma les
    /// publie dans `tools/list` ; vide avant, ou si le serveur n'en publie
    /// aucun.
    #[must_use]
    pub fn presets(&self) -> &[String] {
        &self.presets
    }
}
