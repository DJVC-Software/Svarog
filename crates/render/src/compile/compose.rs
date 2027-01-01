//! Les pistes vidéo posées l'une sur l'autre (SV-401), puis ce qui se
//! pose par-dessus tout : les calques texte et les sous-titres incrustés.
//!
//! **L'ordre est celui du domaine** : [`Timeline::tracks`] rend les
//! pistes dans l'ordre d'empilement, la première au fond, et la piste
//! du dessus couvre celle du dessous — la convention de Premiere (V2 sur
//! V1), de Resolve et de `CapCut`.
//!
//! ```text
//! …[v9]concat…[v10]setpts…[v2];                 la piste du fond
//! color=c=black@0:…[v11];…[v20]setpts…[v21];   une piste supérieure
//! [v2][v21]overlay=eof_action=pass[v1]
//! ```
//!
//! **La piste du fond se monte comme avant SV-401** : trous noirs,
//! bandes noires d'un clip d'un autre format, fond noir d'un clip
//! transformé. Une piste supérieure se monte **sur un fond transparent**
//! ([`Ground::Clear`]) : un trou y est du noir d'alpha nul (`gap.rs`), un
//! clip neutre y est posé sans bandes (`image.rs`), un clip transformé y
//! garde la transparence de son recadrage, de ses coins tournés et de
//! son opacité. `overlay` la pose alors sur ce qui est dessous, et c'est
//! là que l'opacité d'un clip **mélange** les deux pistes. Un clip qui a
//! un mode de fusion s'y fond selon ce mode (SV-521, `blend.rs`).
//!
//! **Une piste supérieure qui ne montre rien n'est pas montée**
//! ([`track::shows`]) : vide, muette, clips désactivés, ou rien dans la
//! fenêtre rendue — ce dernier cas est celui de l'aperçu d'un instant où
//! le logo n'est pas. Un montage d'une seule piste vidéo utile garde
//! ainsi exactement son graphe d'avant, et l'aperçu n'en paie rien.
//!
//! **Les deux flux ont la même grille** : chaque branche d'une piste est
//! épinglée à son compte de trames (`pin.rs`) et chaque suite reposée
//! sur la grille (`concat.rs`), sur les mêmes pièces pour toutes les
//! pistes. `overlay` apparie donc les trames une à une ;
//! `eof_action=pass` ne sert que de filet — un dessus plus court
//! laisserait voir le dessous au lieu de figer sa dernière trame.
//!
//! [`Timeline::tracks`]: svarog_timeline::Timeline::tracks

use svarog_timeline::{Track, TrackId};

use crate::domain::Error;
use crate::graph::{FilterNode, InputIndex, VideoLabel};

use super::transitions::Plan;
use super::video::Overlays;
use super::{Builder, blend, track};

/// Ce qui est sous la piste en cours de montage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ground {
    /// Rien : c'est la piste du fond, et ce qui n'est pas son image est
    /// noir.
    Opaque,
    /// Les pistes du dessous : ce qui n'est pas son image est
    /// transparent.
    Clear,
}

impl Ground {
    /// Ce qui est sous la piste du fond : le transparent d'un rendu à
    /// alpha, le noir sinon.
    pub(super) const fn under(clear: bool) -> Self {
        if clear { Self::Clear } else { Self::Opaque }
    }

    /// La couleur de ce qui n'est pas l'image, telle que `color` et
    /// `pad` la lisent.
    pub(super) const fn black(self) -> &'static str {
        match self {
            Self::Opaque => "black",
            Self::Clear => "black@0",
        }
    }
}

/// Les entrées que la passe image a ouvertes : pour chaque piste vidéo
/// montée, celle de chaque pièce, dans l'ordre des pièces.
pub(super) struct Opened(Vec<(TrackId, Vec<Option<InputIndex>>)>);

impl Opened {
    /// Les entrées des pièces de `track` ; vide pour une piste que la
    /// passe image n'a pas montée — audio, ou vidéo qui ne montre rien.
    pub(super) fn of(&self, track: TrackId) -> &[Option<InputIndex>] {
        self.0
            .iter()
            .find(|(id, _)| *id == track)
            .map_or(&[], |(_, inputs)| inputs.as_slice())
    }
}

impl Builder<'_> {
    /// Écrit la sortie vidéo du graphe : `videos` montées du fond vers le
    /// haut et posées l'une sur l'autre, puis `overlays` par-dessus.
    ///
    /// # Errors
    ///
    /// [`Error::NoVideoTrack`] si `videos` est vide ; ce que `blend.rs`
    /// refuse d'un numéro de trame, ce que `video.rs`
    /// refuse d'une piste, `text.rs` d'un calque et `subtitles.rs` d'un
    /// chemin.
    pub(super) fn picture(
        &mut self,
        videos: &[&Track],
        plan: &Plan,
        overlays: &Overlays<'_>,
    ) -> Result<Opened, Error> {
        let (bottom, upper) = videos.split_first().ok_or(Error::NoVideoTrack)?;
        let shown: Vec<&Track> = upper
            .iter()
            .copied()
            .filter(|track| track::shows(track, &plan.pieces))
            .collect();
        let mut remaining = shown.len() + overlays.passes();
        self.ground = self.base;
        let (mut image, sources) = self.montage(bottom, plan, remaining)?;
        let mut opened = vec![(bottom.id(), sources)];
        self.ground = Ground::Clear;
        for track in shown {
            // Son `overlay` suit toujours une piste supérieure : son
            // montage écrit une étiquette neuve.
            let (layer, sources) = self.montage(track, plan, remaining)?;
            remaining -= 1;
            let out = self.stage(remaining);
            let modes = blend::blended(track, plan, self.settings.frame_rate())?;
            if modes.is_empty() {
                self.laid(image, layer, out);
            } else {
                self.fused((image, layer), &modes, out);
            }
            image = out;
            opened.push((track.id(), sources));
        }
        self.ground = self.base;
        self.overlaid(image, overlays)?;
        Ok(Opened(opened))
    }

    /// Écrit `out` : `layer` posé sur `below`, au coin du cadre.
    ///
    /// Dans un rendu à alpha, en `format=rgb` : le `yuv420` par défaut
    /// d'`overlay` jetterait l'alpha du fond, et le bloc imbriqué qu'il
    /// pré-rend cacherait tout ce qui est sous lui (SV-525).
    fn laid(&mut self, below: VideoLabel, layer: VideoLabel, out: VideoLabel) {
        let mut args = vec![("eof_action", "pass")];
        if self.base == Ground::Clear {
            args.push(("format", "rgb"));
        }
        self.graph.nodes.push(FilterNode::new(
            "overlay",
            args,
            [below.into(), layer.into()],
            [out.into()],
        ));
    }
}
