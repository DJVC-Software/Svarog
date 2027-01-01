//! Les pistes séparées (SV-484) : chaque piste demandée rendue seule, sur
//! l'intervalle du rendu, en WAV flottant 32 bits.
//!
//! **Le graphe du rendu, une piste gardée** (`compile/shot.rs`,
//! `Mixing::Only`) : volume, panoramique, fondus et ducking sont ceux du
//! mélange, et le flottant ne rogne rien au-delà de la pleine échelle —
//! les pistes, additionnées, redonnent le mélange avant le master. Aucun
//! master ici : c'est au mélange final qu'il revient.
//!
//! Elles s'écrivent avant le fichier, sur le fil de la file, comme les
//! passes du master : l'annulation s'entend entre deux pistes, et un
//! rendu qui n'aboutit pas les efface avec sa sortie (`follow.rs`).

use std::ffi::OsString;
use std::fs;

use crate::compile::{Assets, Mixing, Shot, compile_shot};
use crate::domain::{Error, GraphOutput, Stem};
use crate::port::Cancel;

use super::command::inputs;
use super::master::{Bench, start};

impl Bench<'_> {
    /// Écrit les pistes séparées de la tâche, dans leur ordre ; celles
    /// déjà écrites s'effacent si l'une échoue.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] entre deux pistes ; ce que la compilation
    /// refuse ; [`Error::Ffmpeg`] et [`Error::Spawn`] d'une passe.
    pub(super) fn stems(&self, cancel: &dyn Cancel) -> Result<(), Error> {
        let stems = &self.job.mixdown.stems;
        for (rank, stem) in stems.iter().enumerate() {
            let written = if cancel.is_cancelled() {
                Err(Error::Cancelled)
            } else {
                self.stem(stem, rank)
            };
            if let Err(error) = written {
                for done in &stems[..=rank] {
                    // Absent, il n'y a rien à effacer.
                    let _ = fs::remove_file(&done.path);
                }
                return Err(error);
            }
        }
        Ok(())
    }

    /// La piste `stem`, la `rank`-ième, rendue seule dans son fichier.
    fn stem(&self, stem: &Stem, rank: usize) -> Result<(), Error> {
        let assets = Assets {
            media: &self.job.media_index,
            fonts: self.fonts,
            effects: self.effects,
        };
        let shot = Shot {
            range: self.job.range,
            burn_in: None,
            mixing: Mixing::Only(stem.track),
            audition: false,
            clear: false,
        };
        let graph = compile_shot(&self.job.timeline, assets, shot)?.keeping(GraphOutput::Audio);
        let mut args = start();
        args.extend(inputs(&graph));
        args.extend(self.filtered(&graph, &format!("stem-{rank}.txt"))?);
        args.extend(["-c:a", "pcm_f32le", "-f", "wav"].map(OsString::from));
        args.push(stem.path.clone().into());
        tracing::debug!(track = ?stem.track, path = %stem.path.display(), "piste séparée");
        self.run(args)
    }
}
