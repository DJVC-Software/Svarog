//! Ce que la fenêtre demande à un lecteur (SV-366) : lancer la lecture
//! d'un montage, en recevoir les images, lui dire les morceaux devenus
//! prêts, et savoir jusqu'où il a ouvert l'image (SV-454) ; dans quel
//! sens, à quelle vitesse et entre quelles bornes lire (SV-481).
//!
//! **Tout se compte en chemin parcouru** (SV-481) : l'horloge, l'horizon
//! et chaque image disent ce que la lecture a parcouru depuis son départ
//! ([`Route`](crate::domain::Route)), pas l'instant du montage, qui
//! recule en arrière et revient au début d'une boucle à chaque tour.
//!
//! Le trait appartient à la fenêtre, qui l'appelle ; le crate en livre un
//! sur ffmpeg ([`FfmpegPlayer`](crate::FfmpegPlayer)), et les épreuves le
//! remplacent par un lecteur qui fabrique ses images.

use std::fmt;
use std::io;
use std::sync::mpsc::Receiver;

use svarog_timeline::{FrameRate, Timecode};

use crate::domain::{Reel, Route, Scene, Shot, Shuttle};

/// Comment lire : la cadence de la scène, le sens et la vitesse, et la
/// boucle, de l'entrée à la sortie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Course {
    /// La cadence de la scène.
    pub rate: FrameRate,
    /// Le sens et la vitesse.
    pub shuttle: Shuttle,
    /// La boucle `[entrée, sortie)` ; `None`, la lecture va au bout.
    pub span: Option<(Timecode, Timecode)>,
}

impl Course {
    /// La lecture ordinaire à la cadence `rate` : en avant, à ×1, au bout.
    #[must_use]
    pub const fn forward(rate: FrameRate) -> Self {
        Self {
            rate,
            shuttle: Shuttle::FORWARD,
            span: None,
        }
    }

    /// Le chemin, en trames, d'une lecture de `reel` partie de `from`.
    #[must_use]
    pub fn frames(&self, reel: &Reel, from: Timecode) -> Option<Route> {
        let frame = |at: Timecode| at.frame_containing(self.rate).ok();
        let span = match self.span {
            Some((start, end)) => Some((frame(start)?, frame(end)?)),
            None => None,
        };
        let last = frame(reel.duration)?;
        let end = if Timecode::from_frames(last, self.rate).ok()? < reel.duration {
            last + 1
        } else {
            last
        };
        Some(Route::new(frame(from)?, self.shuttle.backward(), span, end))
    }
}

/// Une image décodée, et son rang sur le chemin de la lecture : le
/// nombre de trames parcourues depuis le départ quand elle se montre.
#[derive(Debug)]
pub struct Ranked {
    /// Son rang.
    pub step: i64,
    /// L'image.
    pub shot: Shot,
}

/// Ce qui lit un montage rendu : l'image décodée vers la fenêtre, le son
/// vers le haut-parleur.
pub trait Player: fmt::Debug {
    /// Lit `reel` depuis l'instant `from` du montage, comme `course` le
    /// dit ; la lecture s'arrête quand le [`Feed`] rendu tombe. Un morceau
    /// ou un son pas encore prêt s'attend : [`Tape::ready`] dira quand il
    /// l'est.
    ///
    /// # Errors
    ///
    /// Ce qui a empêché de lancer la lecture.
    fn play(&self, reel: &Reel, from: Timecode, course: Course) -> io::Result<Feed>;
}

/// Ce qui tient une lecture en vie, et ce qu'elle partage avec la
/// fenêtre pendant qu'elle avance. Lâché, il arrête tout ce que la
/// lecture a lancé.
pub trait Tape: Send {
    /// Le montage lu, à l'avancement de ses rendus près : ce qui était
    /// attendu et qui est prêt se lit. Rien à faire pour un lecteur qui
    /// n'attend rien.
    fn ready(&self, reel: &Reel) {
        let _ = reel;
    }

    /// Le chemin jusqu'où l'image est ouverte : la fin du dernier tronçon
    /// dont la première image est décodée, au-delà de laquelle la
    /// lecture attend, image et son ; `None`, sans borne.
    fn horizon(&self) -> Option<Timecode> {
        None
    }

    /// La scène à faire entendre, telle que la fenêtre la montre : un
    /// lecteur qui mixe le son lui-même la prend aussitôt (SV-469). Rien
    /// à faire pour un lecteur qui ne mixe rien.
    fn mix(&self, scene: &Scene) {
        let _ = scene;
    }

    /// Le chemin parcouru jusqu'à ce qui s'entend, que l'image suit
    /// (SV-469) ; `None` pour un lecteur sans son, que l'horloge de la
    /// fenêtre mène.
    fn clock(&self) -> Option<Timecode> {
        None
    }
}

/// Une lecture lancée : les images décodées, dans l'ordre, et ce qui la
/// tient en vie.
pub struct Feed {
    // Avant `tape`, qui se défait donc après : la file fermée, le fil de
    // l'image ne reste pas pris sur un envoi quand la fin l'attend
    // (`player/running.rs`).
    pub(crate) stills: Receiver<Ranked>,
    pub(crate) tape: Box<dyn Tape>,
}

impl Feed {
    /// Les images de `stills`, la lecture tenue par `tape`.
    pub(crate) fn new(stills: Receiver<Ranked>, tape: Box<dyn Tape>) -> Self {
        Self { stills, tape }
    }
}

// À la main : ni la file ni ce qui tient la lecture n'écrivent rien.
impl fmt::Debug for Feed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Feed").finish_non_exhaustive()
    }
}
