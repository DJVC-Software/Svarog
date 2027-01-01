//! Le fil de l'image (SV-366, SV-454, SV-481) : le chemin de la lecture
//! décodé lot par lot (`batch.rs`), chaque trame datée sur la grille par
//! son morceau et rangée sur le chemin.
//!
//! **Chaque trame se date par son morceau**, pas par un compte depuis le
//! départ : la `n`-ième trame montrée d'un tronçon est l'unité que le
//! chemin y lit. Une trame de trop ou de moins dans un morceau ne décale
//! pas ceux qui suivent, ni l'image par rapport au son.
//!
//! **Le lot suivant s'ouvre avant la fin du courant** : dès la première
//! trame d'un lot, le décodeur du suivant est lancé s'il est prêt — le
//! morceau suivant, le début de la boucle au tour suivant, la fenêtre
//! d'avant en arrière. Il décode sa première trame et attend qu'on la
//! lise ; la jointure ne coûte pas le lancement d'un `ffmpeg`, et la
//! boucle repart de son entrée à la trame près.
//!
//! **Un morceau pas prêt s'attend** : le fil dort sur l'état partagé
//! (`gate.rs`) jusqu'à ce que la fenêtre le dise prêt. L'horizon, lui,
//! n'avance qu'à la première trame décodée d'un tronçon : la fenêtre et
//! le son s'arrêtent à la fin du dernier ouvert.

mod batch;

use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;

use svarog_timeline::Timecode;

use self::batch::{Batch, Cursor, Turn};
pub(super) use self::batch::{CACHE, Plan};
use super::decoder::Decoder;
use super::gate::{Gate, OPEN};
use crate::domain::Shot;
use crate::window::Ranked;

/// Le fil de l'image d'une lecture.
#[derive(Debug)]
pub(super) struct Picture {
    pub(super) ffmpeg: PathBuf,
    pub(super) gate: Arc<Gate>,
    pub(super) plan: Plan,
    /// La largeur et la hauteur des trames décodées.
    pub(super) size: (u32, u32),
}

/// La file des images est fermée : la fenêtre ne lit plus.
struct Closed;

/// Un décodeur de lot, lancé.
pub(super) struct Opened {
    batch: Batch,
    decoder: Decoder,
}

impl Picture {
    /// Le décodeur du premier lot, s'il est prêt.
    ///
    /// # Errors
    ///
    /// `NotFound` si son `ffmpeg` ne part pas : absent, le cas ordinaire,
    /// que le moniteur nomme.
    pub(super) fn first(&self) -> io::Result<Option<Opened>> {
        let turn = self
            .gate
            .peek(|state| self.plan.at(state, Cursor::default()));
        match turn {
            Some(Turn::Ready(batch)) if batch.from < batch.to => self
                .open(batch)
                .map(Some)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound)),
            _ => Ok(None),
        }
    }

    /// Le décodeur de `batch` : depuis sa plus basse trame, une sur
    /// `speed`, autant qu'il en montre.
    fn open(&self, batch: Batch) -> Option<Opened> {
        let plan = &self.plan;
        let lowest = if plan.backward {
            batch.to - 1
        } else {
            batch.from
        };
        let skip = plan.unit_of(&batch, lowest) - batch.start;
        let skip = Timecode::from_frames(skip, plan.rate).ok()?;
        let filter = if plan.speed > 1 {
            format!(
                "framestep={},scale={}:{}",
                plan.speed, self.size.0, self.size.1
            )
        } else {
            format!("scale={}:{}", self.size.0, self.size.1)
        };
        let frames = (batch.to - batch.from).to_string();
        let args = [
            "-an",
            "-vf",
            &filter,
            "-frames:v",
            &frames,
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
        ];
        let decoder = Decoder::spawn(&self.ffmpeg, (&batch.piece.file, skip), &args).ok()?;
        Some(Opened { batch, decoder })
    }

    /// Les lots décodés l'un après l'autre dans `sender`, depuis `opened`
    /// s'il est déjà lancé ; jusqu'au bout du chemin, une file fermée ou
    /// la lecture finie.
    pub(super) fn run(self, mut opened: Option<Opened>, sender: &SyncSender<Ranked>) {
        let mut cursor = Cursor::default();
        loop {
            let Some(Turn::Ready(batch)) = self.gate.wait(|state| self.plan.at(state, cursor))
            else {
                return;
            };
            cursor = self.plan.next(&batch);
            if batch.from >= batch.to {
                self.opens(&batch);
                continue;
            }
            let current = match opened.take() {
                Some(current) if current.batch == batch => Some(current),
                _ => self.open(batch),
            };
            let Some(current) = current else {
                return;
            };
            let read = if self.plan.backward {
                self.backward(current, sender)
            } else {
                self.forward(current, sender)
            };
            let Ok(next) = read else {
                return;
            };
            opened = next;
        }
    }

    /// Les trames de `current` posées dans `sender` à mesure ; le décodeur
    /// du lot suivant, lancé à la première s'il est prêt.
    fn forward(
        &self,
        mut current: Opened,
        sender: &SyncSender<Ranked>,
    ) -> Result<Option<Opened>, Closed> {
        let mut next = None;
        for shown in current.batch.from..current.batch.to {
            let Some(rgba) = self.frame(&mut current.decoder)? else {
                return Ok(next);
            };
            if shown == current.batch.from {
                next = self.follow(&current.batch);
            }
            sender
                .send(self.ranked(&current.batch, shown, rgba)?)
                .map_err(|_| Closed)?;
        }
        Ok(next)
    }

    /// Les trames de `current` décodées entières, le décodeur du lot
    /// suivant lancé, puis posées dans `sender` de la plus haute à la
    /// plus basse.
    fn backward(
        &self,
        mut current: Opened,
        sender: &SyncSender<Ranked>,
    ) -> Result<Option<Opened>, Closed> {
        let batch = current.batch.clone();
        let mut kept = Vec::new();
        let mut next = None;
        while kept.len() < usize::try_from(batch.to - batch.from).unwrap_or(0) {
            let Some(rgba) = self.frame(&mut current.decoder)? else {
                break;
            };
            if kept.is_empty() {
                next = self.follow(&batch);
            }
            kept.push(rgba);
        }
        drop(current);
        let lowest = batch.to - 1;
        for (rank, rgba) in kept.into_iter().enumerate().rev() {
            let shown = lowest - i64::try_from(rank).map_err(|_| Closed)?;
            sender
                .send(self.ranked(&batch, shown, rgba)?)
                .map_err(|_| Closed)?;
        }
        Ok(next)
    }

    /// À la première trame de `batch` : l'horizon porté à la fin de son
    /// tronçon s'il l'ouvre, et le décodeur du lot suivant lancé s'il
    /// est prêt.
    fn follow(&self, batch: &Batch) -> Option<Opened> {
        if batch.from == 0 {
            self.opens(batch);
        }
        let after = self.plan.next(batch);
        match self.gate.peek(|state| self.plan.at(state, after)) {
            Some(Turn::Ready(next)) if next.from < next.to => self.open(next),
            _ => None,
        }
    }

    /// L'horizon porté à la fin du tronçon de `batch`, ouvert jusqu'au
    /// bout si le chemin s'arrête là.
    fn opens(&self, batch: &Batch) {
        let past = batch.step + batch.count;
        let reach = if self.plan.route.unit(past).is_some() {
            past
        } else {
            OPEN
        };
        self.gate
            .change(|state| state.horizon = state.horizon.max(reach));
    }

    /// La trame suivante de `decoder` ; `None` à sa fin, [`Closed`] la
    /// lecture finie : en arrière, une fenêtre entière se décode avant le
    /// premier envoi, et la fin qui attend ce fil (`running.rs`) ne doit
    /// pas attendre la fenêtre.
    fn frame(&self, decoder: &mut Decoder) -> Result<Option<Vec<u8>>, Closed> {
        if self.gate.peek(|state| state.closed) {
            return Err(Closed);
        }
        let (width, height) = self.size;
        let length =
            usize::try_from(u64::from(width) * u64::from(height) * 4).map_err(|_| Closed)?;
        let mut rgba = vec![0; length];
        let read = decoder
            .out()
            .is_some_and(|out| out.read_exact(&mut rgba).is_ok());
        Ok(read.then_some(rgba))
    }

    /// La `shown`-ième trame montrée de `batch`, faite de `rgba`, datée
    /// par son unité et rangée sur le chemin.
    fn ranked(&self, batch: &Batch, shown: i64, rgba: Vec<u8>) -> Result<Ranked, Closed> {
        let unit = self.plan.unit_of(batch, shown);
        let at = Timecode::from_frames(unit, self.plan.rate).map_err(|_| Closed)?;
        let (width, height) = self.size;
        let shot = Shot {
            at,
            width,
            height,
            rgba,
        };
        Ok(Ranked {
            step: self.plan.step_of(batch, shown),
            shot,
        })
    }
}
