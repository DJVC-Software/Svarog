//! La passe image d'une piste : une branche par pièce, les suites
//! recollées ; puis ce qui se pose par-dessus le montage de toutes les
//! pistes (`compose.rs`, SV-401).
//!
//! Une pièce devient une branche — un clip taillé (`clip.rs`) ou du
//! noir (`gap.rs`). Les branches d'une même **suite** s'enchaînent par
//! `concat` (`concat.rs`), et les suites se replient par `xfade`
//! (`fade.rs`), un par fondu, de gauche à droite. Sans fondu il n'y a
//! qu'une suite : le `concat=n=K` d'avant SV-075, suivi du nœud qui
//! repose la suite sur la grille (SV-283, `concat.rs`) et qui écrit la
//! sortie. « À l'octet près » ne vaut donc plus pour le **graphe** ;
//! pour le **rendu** d'un montage sans pièce d'une trame, si — mesuré,
//! aucune trame déplacée.
//!
//! Les pistes supérieures puis la chaîne des calques et du filtre
//! `subtitles` se posent ensuite. Le dernier nœud de cette chaîne écrit
//! la sortie vidéo du graphe, ce que [`Builder::stage`] décide en
//! comptant ce qui reste à poser — et il est appelé **après** toutes les
//! branches d'une piste, pour que la numérotation des étiquettes ne
//! bouge pas.
//!
//! La passe rend aussi l'entrée que chaque branche a ouverte, dans
//! l'ordre des pièces : `audio.rs` y reprend le son des mêmes clips
//! plutôt que d'ouvrir le fichier une seconde fois.

use std::path::Path;

use svarog_timeline::{Timecode, Track};

use crate::domain::Error;
use crate::graph::{InputIndex, VideoLabel};

use super::fade::Run;
use super::text::Shown;
use super::transitions::{Fade, Plan};
use super::{Builder, fade, track};

/// Ce qui se pose sur l'image montée, dans l'ordre où cela se dessine :
/// les calques texte des pistes `Text`, puis le script de sous-titres à
/// incruster s'il y en a un.
pub(super) struct Overlays<'a> {
    /// Les calques que la fenêtre montre, du bas de la pile vers le
    /// haut, chacun avec ses instants de sortie (`text/stack.rs`).
    pub(super) layers: Vec<Shown<'a>>,
    /// Le script ASS à incruster par-dessus tout, s'il y en a un.
    pub(super) burn_in: Option<&'a Path>,
    /// Le début de la fenêtre rendue sur la timeline : le script, écrit à
    /// ses instants à elle, se lit sur l'image recalée de lui (SV-479).
    pub(super) origin: Timecode,
}

impl Overlays<'_> {
    /// Combien de nœuds suivront le montage sur l'image.
    pub(super) fn passes(&self) -> usize {
        self.layers.len() + usize::from(self.burn_in.is_some())
    }
}

impl Builder<'_> {
    /// L'étiquette qu'écrit le nœud courant de la chaîne posée sur
    /// l'image : une neuve tant que `remaining` passes le suivront, la
    /// sortie vidéo du graphe à la dernière.
    pub(super) fn stage(&mut self, remaining: usize) -> VideoLabel {
        if remaining == 0 {
            self.graph.outputs.0
        } else {
            self.labels.video()
        }
    }

    /// Le montage de `track` : la branche de chaque pièce, les suites
    /// recollées dans l'ordre, écrites sur l'étiquette que rend
    /// [`Builder::stage`] pour `remaining` nœuds qui suivront. Rend cette
    /// étiquette et l'entrée que chaque pièce a ouverte, où `audio.rs`
    /// reprend le son des mêmes clips.
    ///
    /// Une pièce est un segment, ou la part d'un segment que la fenêtre
    /// garde (`window.rs`) : le clip lu à son début est le même dans les
    /// deux cas, une pièce ne sortant jamais de son segment.
    ///
    /// # Errors
    ///
    /// Ce que `clip.rs` refuse d'un clip et `fade.rs` d'un instant qui ne
    /// s'écrit pas.
    pub(super) fn montage(
        &mut self,
        track: &Track,
        plan: &Plan,
        remaining: usize,
    ) -> Result<(VideoLabel, Vec<Option<InputIndex>>), Error> {
        let fades = plan.fades(track.id());
        let mut sources = Vec::with_capacity(plan.pieces.len());
        let mut runs = Vec::new();
        for run in fade::runs(&plan.pieces, fades) {
            runs.push(self.branches(track, &run, &mut sources)?);
        }
        let image = self.stage(remaining);
        self.joined(runs, fades, image)?;
        Ok((image, sources))
    }

    /// Les branches d'une suite, une par pièce, et ce que chacune a
    /// ouvert.
    fn branches(
        &mut self,
        track: &Track,
        run: &Run,
        sources: &mut Vec<Option<InputIndex>>,
    ) -> Result<Vec<VideoLabel>, Error> {
        let mut branches = Vec::with_capacity(run.parts.len());
        for &part in &run.parts {
            let (branch, source) = match track::clip_at(track, part.range.start()) {
                Some(clip) => {
                    let opened = self.open(clip)?;
                    (self.clip(clip, part, opened)?, Some(opened))
                }
                None => (self.gap(part)?, None),
            };
            branches.push(branch);
            sources.push(source);
        }
        Ok(branches)
    }

    /// Enchaîne chaque suite par `concat`, puis replie les suites par
    /// `xfade` de gauche à droite. Le dernier nœud écrit `out`.
    ///
    /// Sans fondu il n'y a qu'une suite, et c'est elle qui écrit `out` :
    /// le repli par suites n'ajoute rien à une timeline qui n'en a pas.
    ///
    /// Le nœud de grille appartient à `concat.rs`, et non à cette
    /// fonction : posé ici, il serait après le repli des `xfade`, et
    /// compterait les trames que la suite avait empilées — mesuré sur le
    /// montage de
    /// `a_one_frame_piece_inside_a_faded_run_renders_every_frame`, **52**
    /// trames pour les 50 qu'il occupe.
    fn joined(
        &mut self,
        runs: Vec<Vec<VideoLabel>>,
        fades: &[Fade],
        out: VideoLabel,
    ) -> Result<(), Error> {
        let mut labels = Vec::with_capacity(runs.len());
        for branches in runs {
            let label = if fades.is_empty() {
                out
            } else {
                self.labels.video()
            };
            self.concat(branches, label);
            labels.push(label);
        }
        self.folded(labels, fades, out)
    }

    /// Replie `labels` par `xfade`, un par fondu ; le dernier écrit
    /// `out`.
    fn folded(
        &mut self,
        labels: Vec<VideoLabel>,
        fades: &[Fade],
        out: VideoLabel,
    ) -> Result<(), Error> {
        let mut runs = labels.into_iter();
        let Some(mut left) = runs.next() else {
            return Ok(());
        };
        for (rank, fade) in fades.iter().enumerate() {
            let Some(right) = runs.next() else {
                return Ok(());
            };
            let label = if rank + 1 == fades.len() {
                out
            } else {
                self.labels.video()
            };
            self.xfade(fade, (left, right), label)?;
            left = label;
        }
        Ok(())
    }

    /// Pose `overlays` sur l'image montée : un `drawtext` par calque, le
    /// filtre `subtitles` par-dessus tout. Le dernier nœud écrit la
    /// sortie vidéo du graphe ; sans rien à poser, c'est le montage
    /// lui-même, qui a déjà écrit `image`.
    ///
    /// # Errors
    ///
    /// Ce que `text.rs` refuse d'un calque et `subtitles.rs` d'un
    /// chemin.
    pub(super) fn overlaid(
        &mut self,
        mut image: VideoLabel,
        overlays: &Overlays<'_>,
    ) -> Result<(), Error> {
        let mut passes = overlays.passes();
        for shown in &overlays.layers {
            passes -= 1;
            let out = self.stage(passes);
            self.text_layer(shown, image, out)?;
            image = out;
        }
        if let Some(ass) = overlays.burn_in {
            self.burn_in(image, ass, overlays.origin)?;
        }
        Ok(())
    }
}
