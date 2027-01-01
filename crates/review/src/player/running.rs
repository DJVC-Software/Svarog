//! Ce qui tient une lecture (SV-454, SV-469) : l'état que ses fils
//! partagent, le haut-parleur, et le mix que la fenêtre lui passe.
//!
//! **La fenêtre passe la scène à chaque image** ([`Tape::mix`]) : une
//! scène changée — un volume, un fondu, un clip déplacé, coupé ou retiré,
//! relus du serveur — se refait en voix et se pose aussitôt pour le fil
//! du mix (`slot.rs`). Rien ne se rend, rien ne s'arrête. Les sources
//! s'ouvrent une fois, et restent ouvertes le temps de la lecture.
//!
//! **La tige suit la réponse du serveur** : une tige rendue neuve se
//! décode sur son fil (`stem.rs`) ; le mix la prend, et les clips qu'elle
//! porte, une fois décodée. Jusque-là, l'ancienne sonne.
//!
//! **Le gain du master suit le mix** (SV-475, `leveler.rs`) : mesuré sur
//! son fil quand ce qui se mixe change, posé au mix suivant.
//!
//! **Les deux derniers mix posés restent tenus ici** : le fil du mix ne
//! libère donc pas celui qu'il lâche.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use svarog_platform::process::Tree;
use svarog_timeline::{FrameRate, Timecode};

use super::gate::{Gate, OPEN};
use super::leveler::Leveler;
use super::mix::Mix;
use super::pcm::Pcm;
use super::slot::{Clock, Slot};
use super::stem::{Stems, load};
use crate::domain::{Fallback, RATE, Reel, Scene, samples, voices};
use crate::window::Tape;

/// Ce qui tient une lecture.
pub(super) struct Running {
    pub(super) gate: Arc<Gate>,
    /// Le haut-parleur et ce qu'il a lancé, arrêtés ensemble à la fin.
    pub(super) speaker: Tree,
    pub(super) slot: Arc<Slot>,
    pub(super) clock: Arc<Clock>,
    /// Les rangs du chemin par échantillon écrit : la vitesse (SV-481).
    pub(super) speed: i64,
    /// La cadence de l'image, dont l'horizon compte les trames.
    pub(super) rate: FrameRate,
    pub(super) board: Mutex<Board>,
    /// Le fil de l'image, attendu à la fin : ses décodeurs tiennent les
    /// morceaux ouverts tant qu'il vit (SV-520).
    pub(super) picture: Option<JoinHandle<()>>,
}

/// Ce dont le mix se refait.
pub(super) struct Board {
    stems: Stems,
    scene: Option<Scene>,
    reel: Reel,
    /// Les sources ouvertes, par fichier.
    opened: HashMap<String, Arc<Pcm>>,
    /// La tige décodée : le fichier du serveur, le sien, et ses clips.
    stem: Option<(String, PathBuf, Arc<Pcm>, Vec<Fallback>)>,
    /// La tige en décodage : le fichier du serveur, ses clips, et ce qui
    /// la rendra.
    loading: Option<(String, Vec<Fallback>, Receiver<io::Result<PathBuf>>)>,
    /// Les deux derniers mix posés.
    kept: [Option<Arc<Mix>>; 2],
    /// Le mix est à refaire, la scène fût-elle la même.
    stale: bool,
    /// Le gain du master, et sa mesure.
    leveler: Leveler,
}

impl Board {
    /// Rien encore à mixer de `reel`, sa tige décodée par `stems`.
    pub(super) fn new(stems: Stems, reel: &Reel) -> Self {
        Self {
            stems,
            scene: None,
            reel: reel.clone(),
            opened: HashMap::new(),
            stem: None,
            loading: None,
            kept: [None, None],
            stale: true,
            leveler: Leveler::default(),
        }
    }

    /// La tige que le montage lu demande : décodée si elle est neuve et
    /// rendue, oubliée s'il n'en a plus ; le décodage fini, pris.
    fn follow(&mut self) {
        self.stale |= self.leveler.poll();
        if let Some((file, clips, loaded)) = &self.loading
            && let Ok(result) = loaded.try_recv()
        {
            if let Ok(path) = result
                && let Ok(pcm) = Pcm::raw(&path)
            {
                self.stem = Some((file.clone(), path, Arc::new(pcm), clips.clone()));
                self.stale = true;
            }
            self.loading = None;
        }
        let Some(wanted) = &self.reel.stem else {
            self.stale |= self.stem.take().is_some();
            return;
        };
        let known = |held: Option<&String>| held == Some(&wanted.file);
        let decoding = self.loading.as_ref().map(|(file, ..)| file);
        if wanted.ready && !known(self.stem.as_ref().map(|(file, ..)| file)) && !known(decoding) {
            let keep = self.stem.as_ref().map(|(_, path, ..)| path.clone());
            let loaded = load(&self.stems, &wanted.file, keep);
            self.loading = Some((wanted.file.clone(), wanted.clips.clone(), loaded));
        }
    }

    /// Le mix de la scène : ses voix sur leurs sources ouvertes, et la
    /// tige décodée.
    fn build(&mut self) -> Mix {
        let Some(scene) = &self.scene else {
            return Mix::default();
        };
        let skipped = self.stem.as_ref().map_or(&[][..], |(.., clips)| clips);
        let mut mix = Mix {
            voices: Vec::new(),
            stem: self.stem.as_ref().map(|(_, _, pcm, _)| Arc::clone(pcm)),
            gain: self.leveler.gain,
        };
        for voice in voices(scene, &self.reel.sources, skipped) {
            let pcm = match self.opened.get(&voice.source) {
                Some(pcm) => Arc::clone(pcm),
                None => match Pcm::wav(Path::new(&voice.source)) {
                    Ok(pcm) => {
                        let pcm = Arc::new(pcm);
                        self.opened.insert(voice.source.clone(), Arc::clone(&pcm));
                        pcm
                    }
                    // Une source illisible se tait : le reste joue.
                    Err(_) => continue,
                },
            };
            mix.voices.push((voice, pcm));
        }
        mix
    }
}

impl Board {
    /// Le gain du master de `scene` remesuré sur `mix` si ce qui se mixe a
    /// changé.
    fn level(&mut self, scene: &Scene, mix: &Arc<Mix>) {
        let frames = samples(self.reel.duration).and_then(|end| usize::try_from(end).ok());
        let stem = self.stem.as_ref().map(|(file, ..)| file.clone());
        let target = scene.facts().master.lufs();
        let key = (scene.clone(), stem);
        self.leveler.want(key, mix, (frames.unwrap_or(0), target));
    }
}

impl Running {
    /// Le tableau, verrouillé : la fenêtre seule le prend.
    fn board(&self) -> std::sync::MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Tape for Running {
    fn ready(&self, reel: &Reel) {
        self.gate.change(|state| state.reel = reel.clone());
        let mut board = self.board();
        board.reel = reel.clone();
        board.stale = true;
    }

    fn horizon(&self) -> Option<Timecode> {
        let horizon = self.gate.peek(|state| state.horizon);
        (horizon != OPEN)
            .then(|| Timecode::from_frames(horizon, self.rate).ok())
            .flatten()
    }

    fn mix(&self, scene: &Scene) {
        let mut board = self.board();
        board.follow();
        if !board.stale && board.scene.as_ref() == Some(scene) {
            return;
        }
        board.scene = Some(scene.clone());
        board.stale = false;
        let mix = Arc::new(board.build());
        board.level(scene, &mix);
        board.kept.rotate_left(1);
        board.kept[1] = Some(Arc::clone(&mix));
        self.slot.publish(mix);
        // Le fil du mix attend peut-être son premier mix.
        self.gate.change(|_| {});
    }

    fn clock(&self) -> Option<Timecode> {
        let heard = self.clock.heard(Instant::now());
        let run = i64::try_from(heard).ok()?.checked_mul(self.speed)?;
        Timecode::new(run, RATE.unsigned_abs().try_into().ok()?).ok()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.gate.change(|state| state.closed = true);
        // Déjà sorti, il n'y a rien à tuer : l'erreur le dit, et sa sortie
        // est lue jusqu'au bout quand même (`speaker.rs`).
        let _ = self.speaker.kill();
        // Attendu, le fil a tué et attendu ses `ffmpeg` : sous Windows,
        // un morceau qu'un décodeur lit encore ne s'efface ni ne se
        // remplace (erreur 32). Il ne bloque pas : la file des images est
        // fermée avant (`Feed`), et il relit la fin entre deux trames. Un
        // fil qui a paniqué n'a plus rien à rendre.
        if let Some(picture) = self.picture.take() {
            let _ = picture.join();
        }
    }
}
