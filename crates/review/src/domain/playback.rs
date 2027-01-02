//! La lecture du montage (SV-366) : Espace la demande depuis la tête de
//! lecture, le serveur rend ce qui manque du montage (`preview` op
//! `play`), et la fenêtre lit les morceaux de l'image qu'il donne, bout à
//! bout sous le son d'un seul tenant (SV-454).
//!
//! **La lecture part au premier morceau prêt** : dès que le son et le
//! morceau sous la tête de lecture sont finis, pas quand tout l'est. Les
//! suivants se rendent pendant qu'elle avance, et le suivi continue
//! jusqu'à ce que tout soit prêt : chaque réponse met à jour le montage
//! lu ([`Reel`]), que la fenêtre passe à son lecteur.
//!
//! **Hors du bureau, comme l'export** (`export.rs`) : la lecture tient son
//! propre appel en vol, un à la fois, et rien de ce qu'elle demande
//! n'écrit dans le projet. Un geste n'attend pas qu'un rendu finisse.
//!
//! **Le rendu se suit à son rythme** (`flight.rs`) : tant que le serveur
//! dit qu'il rend, l'op se redemande peu après sa réponse.
//!
//! **Le modèle ne lit rien lui-même** : il dit le fichier à lire et
//! l'instant d'où le lire ; ce sont la fenêtre et son lecteur qui décodent
//! l'image et le son, et qui disent quand la lecture finit
//! ([`Review::stop`]).

mod flight;
mod inside;
mod served;

pub use self::served::Served;

use std::time::Duration;

use svarog_timeline::Timecode;

use super::{Review, Said};

/// Un morceau de l'image du montage, tel que `preview` op `play` le dit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Son fichier, sur le poste du serveur.
    pub file: String,
    /// L'instant du montage où il commence.
    pub start: Timecode,
    /// L'instant où il finit, où le suivant commence.
    pub end: Timecode,
    /// Son rendu est fini.
    pub ready: bool,
}

/// Le son d'un média, décodé pour le mix en direct (SV-469).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// L'identifiant du média, tel que la scène l'écrit.
    pub media: String,
    /// Son fichier WAV 48 kHz stéréo, sur le poste du serveur, une fois
    /// décodé.
    pub file: Option<String>,
}

/// Un clip que la fenêtre ne mixe pas, que le serveur rend dans la tige ;
/// ou un calque qu'elle ne dessine pas, qu'il rend dans l'image (SV-470).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fallback {
    /// L'identifiant du clip ou du calque, tel que la scène l'écrit.
    pub clip: String,
    /// Pourquoi : `effects`, `speed`, `reverse`, `ducking` ou `transition`.
    pub reason: String,
}

/// Le son rendu des clips que la fenêtre ne mixe pas (SV-469).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stem {
    /// Son fichier, sur le poste du serveur.
    pub file: String,
    /// Son rendu est fini.
    pub ready: bool,
    /// Les clips qu'il porte.
    pub clips: Vec<Fallback>,
}

/// Le montage à lire, tel que `preview` op `play` le dit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reel {
    /// Les morceaux de l'image, bout à bout dans l'ordre du montage.
    pub pieces: Vec<Piece>,
    /// Les sources du mix en direct.
    pub sources: Vec<Source>,
    /// La tige ; `None` quand tout se mixe en direct.
    pub stem: Option<Stem>,
    /// Les calques que le serveur garde dans l'image, la fenêtre dessinant
    /// les autres (SV-470) : chacun avec sa raison, `typewriter`. `None`
    /// quand l'image les porte tous : un serveur d'avant ce ticket.
    pub texts: Option<Vec<Fallback>>,
    /// Les rangs des répliques que les morceaux incrustent (SV-479) ; vide
    /// quand la fenêtre les dessine toutes.
    pub captions: Vec<usize>,
    /// Sa durée : celle du montage.
    pub duration: Timecode,
    /// Sa largeur, en pixels : celle du cadre du projet.
    pub width: u32,
    /// Sa hauteur, en pixels.
    pub height: u32,
}

impl Reel {
    /// Le rang du morceau qui montre l'instant `at`.
    #[must_use]
    pub fn piece_at(&self, at: Timecode) -> Option<usize> {
        self.pieces
            .iter()
            .position(|piece| piece.start <= at && at < piece.end)
    }

    /// La lecture peut-elle partir de `at` : le son — ses sources et sa
    /// tige — et le morceau qui le montre sont-ils finis ?
    #[must_use]
    pub fn readable(&self, at: Timecode) -> bool {
        let shown = self.piece_at(at).and_then(|index| self.pieces.get(index));
        self.heard() && shown.is_some_and(|piece| piece.ready)
    }

    /// Tout est-il rendu ?
    #[must_use]
    pub fn complete(&self) -> bool {
        self.heard() && self.pieces.iter().all(|piece| piece.ready)
    }

    /// Le son est-il prêt : chaque source décodée, la tige rendue ?
    fn heard(&self) -> bool {
        let decoded = self.sources.iter().all(|source| source.file.is_some());
        decoded && self.stem.as_ref().is_none_or(|stem| stem.ready)
    }

    /// `other` montre-t-il la même image, à l'avancement près : les
    /// mêmes fichiers, aux mêmes instants ? Le son n'y entre pas : il se
    /// mixe pendant la lecture, sans la relancer (SV-469).
    #[must_use]
    pub fn same_take(&self, other: &Self) -> bool {
        let bounds = |reel: &Self| -> Vec<(String, Timecode, Timecode)> {
            let pieces = reel.pieces.iter();
            pieces
                .map(|piece| (piece.file.clone(), piece.start, piece.end))
                .collect()
        };
        bounds(self) == bounds(other)
    }
}

/// Ce que `preview` op `play` répond : le montage, et la part de ses
/// fichiers déjà rendus tant que tout ne l'est pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Played {
    /// Le montage et l'avancement de chacun de ses fichiers.
    pub reel: Reel,
    /// La part rendue, en pour cent ; `None` quand tout l'est.
    pub percent: Option<u8>,
}

/// Où en est la lecture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    /// Rien ne se lit.
    Stopped,
    /// Le montage se rend avant d'être lu ; son avancement, une fois
    /// mesuré.
    Preparing(Option<u8>),
    /// Le montage se lit, depuis cet instant.
    Rolling {
        /// Ce qu'il y a à lire, et ce qui se rend encore.
        reel: Reel,
        /// L'instant du montage où la lecture part.
        from: Timecode,
    },
    /// Ce qui a empêché la lecture : le refus du serveur, tel qu'il
    /// l'écrit, ou une réponse qui ne se lit pas.
    Failed(Said),
}

/// La lecture de la fenêtre : où elle en est, et l'appel en vol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playback {
    reading: Reading,
    /// L'instant d'où lire, retenu pendant le rendu.
    from: Timecode,
    /// Un appel de lecture attend sa réponse.
    flying: bool,
    /// Une réponse arrivée, que la prochaine image date.
    landed: bool,
    /// L'instant de la dernière réponse, sur l'horloge de la fenêtre.
    answered_at: Option<Duration>,
    /// La scène a changé depuis la dernière demande : la lecture se
    /// redemande, pour les sources et la tige du montage neuf (SV-469).
    touched: bool,
    /// Les répliques que la fenêtre ne dessine pas (SV-479).
    served: Option<Served>,
    /// Le bloc ouvert dans la fenêtre, que la lecture et le moniteur
    /// montrent à la place du projet (SV-551).
    block: Option<String>,
}

impl Playback {
    /// Rien ne se lit.
    pub(super) const fn new() -> Self {
        Self {
            reading: Reading::Stopped,
            from: Timecode::ZERO,
            flying: false,
            landed: false,
            answered_at: None,
            touched: false,
            served: None,
            block: None,
        }
    }

    /// Où en est la lecture.
    #[must_use]
    pub const fn reading(&self) -> &Reading {
        &self.reading
    }

    /// L'instant d'où la lecture demandée partira, ou est partie.
    #[must_use]
    pub const fn from(&self) -> Timecode {
        self.from
    }

    /// Vrai tant qu'une lecture est demandée : le montage se rend ou se
    /// lit. Espace l'arrête alors.
    #[must_use]
    pub const fn on(&self) -> bool {
        matches!(
            self.reading,
            Reading::Preparing(_) | Reading::Rolling { .. }
        )
    }
}

impl Review {
    /// La lecture de la fenêtre.
    #[must_use]
    pub const fn playback(&self) -> &Playback {
        &self.playback
    }
}
