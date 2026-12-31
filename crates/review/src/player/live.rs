//! Le fil du mix (SV-469) : le son du montage mixé ici, bloc par bloc,
//! et écrit au haut-parleur juste assez tôt pour qu'il ne manque jamais.
//!
//! **Juste assez tôt** : le fil n'a jamais plus de [`LEAD`] d'avance sur
//! ce qui s'entend. Un changement de la timeline — un volume, un fondu,
//! un clip déplacé — est dans le mix au bloc suivant, et s'entend donc
//! au plus `LEAD` plus un bloc plus tard, plus le tampon de sortie du
//! haut-parleur. Un bloc est de [`BLOCK`] échantillons.
//!
//! **Le son suit l'image ouverte** : il n'est mixé que jusqu'à l'horizon
//! de l'image (`gate.rs`). Quand la lecture attend un morceau, le
//! haut-parleur finit ce qu'il a reçu et se tait ; le mix repart avec
//! l'image, là où il s'était arrêté, l'horloge réancrée.
//!
//! **Le son suit le chemin de la lecture** (SV-481, `tread.rs`) : en
//! avant, en arrière, accéléré, en boucle. L'horloge compte toujours les
//! échantillons écrits ; le chemin parcouru en est la vitesse fois, et le
//! tour d'une boucle se passe dans un bloc, sans trou.
//!
//! **Rien ne s'alloue dans la boucle** : les tampons sont pris avant
//! elle — ceux du bloc, de l'étirement et des octets écrits —, et le mix
//! se lit par l'échange de `slot.rs`. Chaque tour n'appelle que des
//! lectures atomiques, des verrous brefs (`Gate::peek`, `Slot::refresh`,
//! qui copie un compte de références), des lectures par position
//! (`pcm.rs`), du calcul sur des tranches, une écriture au tube et un
//! sommeil : aucune ne prend de mémoire (`tread/tests.rs` le garde par la forme).

use std::io::Write;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use svarog_timeline::{FrameRate, Timecode};

use super::gate::{Gate, OPEN, State};
use super::mix::Mix;
use super::pcm::FRAME_BYTES;
use super::slot::{Clock, Slot};
use super::speaker::PATIENCE;
use super::tread::Tread;
use crate::domain::{RATE, Route, Shuttle, samples};

/// L'avance du mix sur ce qui s'entend : 50 ms.
pub(super) const LEAD: u64 = 2_400;

/// Les échantillons d'un bloc : 10 ms.
pub(super) const BLOCK: usize = 480;

/// Le silence que le haut-parleur lit avant de se dire prêt : un paquet
/// du démultiplexeur PCM de ffmpeg, qu'il lui faut pour sonder son entrée.
pub(super) const PRIMING: usize = 1_024;

/// Le fil du mix d'une lecture.
pub(super) struct Live {
    pub(super) gate: Arc<Gate>,
    pub(super) slot: Arc<Slot>,
    pub(super) clock: Arc<Clock>,
    /// Le chemin, en échantillons de la timeline.
    pub(super) route: Route,
    pub(super) shuttle: Shuttle,
    /// La cadence de l'image, dont l'horizon compte les trames.
    pub(super) rate: FrameRate,
}

/// Où en est la boucle du mix : l'ancre de l'horloge, le mix tenu et sa
/// version, le son le long du chemin, les octets écrits.
struct Pace {
    anchor: (Instant, u64),
    seen: u64,
    held: Arc<Mix>,
    tread: Tread,
    out: Vec<u8>,
}

impl Live {
    /// Le son mixé écrit à `speaker`, prêt quand `ready` le dit ; jusqu'à
    /// la fin du montage, un haut-parleur fermé ou la lecture finie.
    pub(super) fn run(self, mut speaker: impl Write, ready: &Receiver<()>) {
        let Some(anchor) = self.start(&mut speaker, ready) else {
            return;
        };
        let mut pace = Pace {
            anchor,
            seen: 0,
            held: Arc::new(Mix::default()),
            tread: Tread::new(self.route, self.shuttle, BLOCK),
            out: vec![0; BLOCK * FRAME_BYTES],
        };
        while self.turn(&mut pace, &mut speaker) {}
    }

    /// Le premier mix attendu, le haut-parleur amorcé puis prêt : rend
    /// l'ancre de l'horloge ; `None` si la lecture finit avant.
    fn start(&self, speaker: &mut impl Write, ready: &Receiver<()>) -> Option<(Instant, u64)> {
        self.gate.wait(|_| self.slot.posed().then_some(()))?;
        speaker.write_all(&[0; PRIMING * 4]).ok()?;
        // Prêt, ou las d'attendre : dans les deux cas la lecture part.
        let _ = ready.recv_timeout(PATIENCE);
        // L'amorce se joue avant le premier échantillon du montage.
        let at = Instant::now() + span(PRIMING as u64);
        Some((at, self.clock.anchor(at)))
    }

    /// Un tour de la boucle : un bloc écrit, une attente de son heure, ou
    /// de l'image ; faux quand la lecture est finie.
    fn turn(&self, pace: &mut Pace, speaker: &mut impl Write) -> bool {
        let written = self.clock.written();
        let Some(allowed) = self.gate.peek(|state| self.allowed(state, &pace.tread)) else {
            return false;
        };
        if written >= allowed {
            return self.hold(pace, written);
        }
        let due = paced(pace.anchor, Instant::now()) + LEAD;
        if written >= due {
            thread::sleep(span(written - due + 1));
            return true;
        }
        self.slot.refresh(&mut pace.seen, &mut pace.held);
        let frames = BLOCK.min(usize::try_from(allowed - written).unwrap_or(BLOCK));
        let bytes = mixed(pace, written, frames);
        if speaker.write_all(&pace.out[..bytes]).is_err() {
            return false;
        }
        self.clock.wrote(frames as u64);
        true
    }

    /// Le mix arrêté à l'horizon de l'image, `written` échantillons
    /// écrits, jusqu'à ce qu'il avance : l'horloge réancrée là ; faux si
    /// la lecture finit avant.
    fn hold(&self, pace: &mut Pace, written: u64) -> bool {
        let moved = self.gate.wait(|state| {
            let allowed = self.allowed(state, &pace.tread);
            allowed
                .is_none_or(|allowed| allowed > written)
                .then_some(allowed)
        });
        let Some(Some(_)) = moved else {
            return false;
        };
        let now = Instant::now();
        pace.anchor = (now, self.clock.anchor(now));
        true
    }

    /// Les échantillons de la sortie qui peuvent être écrits depuis le
    /// départ, le son lu par `tread` : jusqu'à l'horizon de l'image,
    /// jusqu'au bout une fois le dernier tronçon ouvert ; `None` au bout
    /// du chemin, ou la lecture finie.
    fn allowed(&self, state: &State, tread: &Tread) -> Option<u64> {
        if state.closed {
            return None;
        }
        let total = tread.total();
        if total.is_some_and(|total| self.clock.written() >= total) {
            return None;
        }
        let bound = if state.horizon == OPEN {
            u64::MAX
        } else {
            let limit = Timecode::from_frames(state.horizon, self.rate).ok()?;
            tread.reach(samples(limit)?)
        };
        Some(total.map_or(bound, |total| bound.min(total)))
    }
}

/// Les `frames` échantillons qui suivent les `written` écrits, mixés le
/// long du chemin et écrits en 16 bits dans `pace.out` ; rend les octets.
fn mixed(pace: &mut Pace, written: u64, frames: usize) -> usize {
    let sum = pace.tread.block(&pace.held, written, frames);
    pace.held.finished(sum, &mut pace.out)
}

/// Les échantillons que l'horloge du poste a fait sonner depuis `anchor`,
/// l'instant d'une ancre et l'entendu qu'elle posait.
fn paced((at, frames): (Instant, u64), now: Instant) -> u64 {
    let elapsed = now.saturating_duration_since(at).as_micros();
    let advanced = elapsed * u128::from(RATE.unsigned_abs()) / 1_000_000;
    frames + u64::try_from(advanced).unwrap_or(u64::MAX)
}

/// La durée de `frames` échantillons.
fn span(frames: u64) -> Duration {
    Duration::from_micros(frames * 1_000_000 / RATE.unsigned_abs())
}
