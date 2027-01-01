//! Le lecteur sur ffmpeg (SV-366, SV-454, SV-469) : ce que la fenêtre
//! lit des morceaux que le serveur a rendus, et le son qu'elle mixe.
//!
//! **Deux fils, des processus, aucun shell**, chacun lancé par un
//! tableau d'arguments : le fil de l'image (`picture.rs`) décode les
//! morceaux l'un après l'autre, chacun par son `ffmpeg`, réduits à
//! [`WIDTH`] pixels de large au plus, en RVBA brut ; le fil du mix
//! (`live.rs`) mixe le son lui-même, depuis les sources que le serveur a
//! décodées et la tige qu'il a rendue, et l'écrit en PCM 16 bits stéréo à
//! 48 kHz au haut-parleur ([`Speaker`]), `ffplay` sans fenêtre
//! d'ordinaire.
//!
//! **Une crate audio n'est toujours pas prise** (SV-366, revu par
//! SV-469) : le mix se fait ici, et ce qu'il faut d'un haut-parleur est
//! de jouer un PCM déjà mixé avec un tampon court. `ffplay`, livré avec
//! ffmpeg sous Linux, macOS et Windows, le fait sur son entrée ; une
//! crate tirerait les en-têtes ALSA sur chaque poste et chaque runner
//! pour la même chose (le journal des tickets).
//!
//! **L'horloge est le son** (`slot.rs`) : l'image suit ce qui s'entend,
//! et la fenêtre tire les trames à cette heure. Le décodage de l'image
//! est tenu par une file de [`AHEAD`] places ; le mix, par son avance
//! bornée et par l'horizon de l'image (`gate.rs`), qu'il ne dépasse pas.
//!
//! **Le premier morceau s'ouvre ici** quand il est prêt, avant que les
//! fils partent, et le haut-parleur se lance : un programme absent se dit
//! au lancement, pas par une lecture qui attendrait sans fin.
//!
//! **Tout meurt avec la lecture** : le [`Feed`] rendu tient le
//! haut-parleur et l'état partagé ; quand il tombe, l'état se ferme, les
//! fils qui l'attendaient s'arrêtent, et chacun tue son décodeur.

mod decoder;
#[cfg(test)]
mod even;
#[cfg(test)]
pub(crate) mod fixture;
mod gate;
#[cfg(test)]
mod heard;
#[cfg(test)]
mod joints;
mod leveler;
mod live;
#[cfg(test)]
mod looped;
mod loudness;
#[cfg(test)]
mod mastered;
mod mix;
mod pcm;
mod picture;
mod running;
mod slot;
mod speaker;
mod stash;
mod stem;
mod stretch;
mod tread;

use std::io;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;

use svarog_timeline::Timecode;

pub use self::speaker::Speaker;

use self::gate::Gate;
use self::live::Live;
use self::picture::{CACHE, Picture, Plan};
use self::running::{Board, Running};
use self::slot::{Clock, Slot};
use self::stash::Stash;
use self::stem::Stems;
use crate::domain::{Reel, Route, samples};
use crate::window::{Course, Feed, Player};

/// La largeur au plus de l'image lue : celle d'un moniteur, que la fenêtre
/// agrandit ou réduit encore à sa place.
pub const WIDTH: u32 = 640;

/// Combien de trames le décodeur garde d'avance.
const AHEAD: usize = 8;

/// Le lecteur : le `ffmpeg` qui décode, le haut-parleur, et le dossier
/// où ses tiges se décodent.
#[derive(Debug, Clone)]
pub struct FfmpegPlayer {
    ffmpeg: PathBuf,
    speaker: Speaker,
    stems: Arc<Stash>,
}

impl FfmpegPlayer {
    /// Le lecteur qui décode par `ffmpeg` et joue le son par `speaker`,
    /// les tiges décodées dans un dossier à lui, sous le temporaire du
    /// poste (SV-504).
    #[must_use]
    pub fn new(ffmpeg: PathBuf, speaker: Speaker) -> Self {
        let stems = Arc::new(Stash::new(std::env::temp_dir().join("svarog-review-stems")));
        Self {
            ffmpeg,
            speaker,
            stems,
        }
    }
}

impl Player for FfmpegPlayer {
    fn play(&self, reel: &Reel, from: Timecode, course: Course) -> io::Result<Feed> {
        let gate = Arc::new(Gate::new(reel));
        let picture = self.picture(&gate, reel, (from, course))?;
        let first = picture.first()?;
        let launched = self.speaker.launch()?;
        let (slot, clock) = (Arc::new(Slot::default()), Arc::new(Clock::default()));
        let live = Live {
            gate: Arc::clone(&gate),
            slot: Arc::clone(&slot),
            clock: Arc::clone(&clock),
            route: heard(reel, from, course).ok_or_else(out_of_scale)?,
            shuttle: course.shuttle,
            rate: course.rate,
        };
        let stems = Stems {
            ffmpeg: self.ffmpeg.clone(),
            stash: Arc::clone(&self.stems),
        };
        let (sender, stills) = mpsc::sync_channel(AHEAD);
        let picture = thread::Builder::new()
            .name("lecture".to_owned())
            .spawn(move || picture.run(first, &sender))?;
        let running = Running {
            gate,
            speaker: launched.child,
            slot,
            clock,
            speed: i64::from(course.shuttle.speed()),
            rate: course.rate,
            board: Mutex::new(Board::new(stems, reel)),
            picture: Some(picture),
        };
        let (input, ready) = (launched.input, launched.ready);
        thread::Builder::new()
            .name("lecture-son".to_owned())
            .spawn(move || live.run(input, &ready))?;
        Ok(Feed::new(stills, Box::new(running)))
    }
}

impl FfmpegPlayer {
    /// Le fil de l'image de `reel`, lu depuis `from` comme `course` le dit.
    fn picture(
        &self,
        gate: &Arc<Gate>,
        reel: &Reel,
        (from, course): (Timecode, Course),
    ) -> io::Result<Picture> {
        let size = reduced(reel.width, reel.height);
        let frame = usize::try_from(u64::from(size.0) * u64::from(size.1) * 4).unwrap_or(1);
        let plan = Plan {
            route: course.frames(reel, from).ok_or_else(out_of_scale)?,
            speed: i64::from(course.shuttle.speed()),
            rate: course.rate,
            window: i64::try_from(CACHE / frame.max(1))
                .unwrap_or(1)
                .clamp(2, 48),
            backward: course.shuttle.backward(),
        };
        Ok(Picture {
            ffmpeg: self.ffmpeg.clone(),
            gate: Arc::clone(gate),
            plan,
            size,
        })
    }
}

/// Le chemin, en échantillons, du son de `reel` lu depuis `from` comme
/// `course` le dit.
fn heard(reel: &Reel, from: Timecode, course: Course) -> Option<Route> {
    let span = match course.span {
        Some((start, end)) => Some((samples(start)?, samples(end)?)),
        None => None,
    };
    let end = samples(reel.duration)?;
    Some(Route::new(
        samples(from)?,
        course.shuttle.backward(),
        span,
        end,
    ))
}

/// Un instant que l'échelle des trames ou des échantillons ne tient pas.
fn out_of_scale() -> io::Error {
    io::Error::other("instant hors d'échelle")
}

/// Les dimensions lues d'une image de `width` × `height` : [`WIDTH`] de
/// large au plus, la hauteur au même rapport, paire comme ffmpeg la veut
/// en 4:2:0 ; une image plus étroite n'est pas agrandie.
fn reduced(width: u32, height: u32) -> (u32, u32) {
    let narrowed = width.clamp(2, WIDTH) & !1;
    let scaled = u64::from(height) * u64::from(narrowed) / u64::from(width.max(1));
    let high = u32::try_from(scaled).unwrap_or(u32::MAX).max(2) & !1;
    (narrowed, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un cadre 1080p se lit en 640 × 360, et un cadre plus étroit que la
    /// largeur lue garde la sienne.
    #[test]
    fn a_picture_is_read_at_most_640_wide_at_its_ratio() {
        assert_eq!(reduced(1920, 1080), (640, 360));
        assert_eq!(reduced(1080, 1920), (640, 1136));
        assert_eq!(reduced(320, 240), (320, 240));
    }
}
