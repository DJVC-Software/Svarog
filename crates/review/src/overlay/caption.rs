//! Les sous-titres que la fenêtre dessine elle-même pendant la lecture
//! (SV-479), karaoké compris.
//!
//! **Les morceaux de la lecture n'en portent aucun** (`subtitles: None`
//! depuis SV-449) : la fenêtre pose sur l'image décodée ceux de la langue
//! lue, à chaque image, depuis le texte qu'elle tient. Une réplique
//! corrigée, ajoutée, décalée ou retirée se voit à l'image qui suit la
//! relecture, sans rien rendre.
//!
//! **Le plan est celui du rendu** ([`caption_plan`]) : la coupure, les
//! groupes, la place de chaque ligne et du mot dit, son échelle et ses
//! instants. La fenêtre n'y refait que ce que libass compose : le
//! façonnage d'une ligne et son centrage sur son point (`caption/place.rs`),
//! sa peinture (`caption/paint.rs`). L'écart à libass est mesuré
//! (`tests/captions.rs`).
//!
//! **Ce que la fenêtre ne sait pas dessiner** — un glyphe que la police n'a
//! pas, que libass prendrait d'une autre — retombe sur le rendu du serveur
//! pour cette réplique : le plan le dit (`Beat::drawable`), par la même
//! règle des deux côtés, et la réponse de la lecture nomme les répliques
//! qu'il incruste.

mod beat;
mod paint;
mod place;
mod style;

use std::sync::Arc;

use svarog_render::{CaptionPlan, caption_plan};
use svarog_timeline::Timecode;

use super::{Drawn, Overlay};
use crate::domain::Subtitles;

pub(crate) use self::style::ass_style;

/// Les sous-titres d'une image : ceux de la langue lue, l'instant, et les
/// rangs des répliques que le serveur incruste lui-même.
pub(crate) struct Captioned<'a> {
    pub(crate) subtitles: &'a Subtitles,
    pub(crate) at: Timecode,
    pub(crate) served: &'a [usize],
}

/// Le plan gardé, et ce qui l'a fait : le texte, le style et le cadre.
#[derive(Debug, Default)]
pub(super) struct Kept {
    key: String,
    plan: Option<Arc<CaptionPlan>>,
}

impl Overlay {
    /// Le plan des sous-titres `subtitles` dans un cadre de `frame`
    /// pixels ; `None` hors incrustation, ou si le style ne se lit pas.
    pub(crate) fn caption_plan(
        &mut self,
        subtitles: &Subtitles,
        frame: (u32, u32),
    ) -> Option<Arc<CaptionPlan>> {
        let style = ass_style(subtitles.style()?)?;
        let srt = subtitles.srt();
        let key = serde_json::to_string(&(srt, &style, frame)).unwrap_or_default();
        if self.captions.key != key {
            // Sans polices, rien ne se mesure : chaque réplique est alors
            // laissée au serveur, le plan les disant toutes indessinables.
            let face = self
                .fonts
                .as_deref()
                .map(|fonts| fonts.caption_face(&style.font, srt))
                .unwrap_or_default();
            let plan = caption_plan(srt, &style, frame, &face).ok().map(Arc::new);
            self.captions = Kept { key, plan };
        }
        self.captions.plan.clone()
    }

    /// Les sous-titres de `captioned` dans un cadre de `frame` pixels, du
    /// dessous au dessus.
    pub(crate) fn captions(&mut self, captioned: &Captioned<'_>, frame: (u32, u32)) -> Vec<Drawn> {
        let Some(plan) = self.caption_plan(captioned.subtitles, frame) else {
            return Vec::new();
        };
        let millis = millis(captioned.at);
        let shown = plan.beats.iter().filter(|beat| {
            let (start, end) = (beat.start * 10, beat.end * 10);
            let served = beat.cues.clone().any(|cue| captioned.served.contains(&cue));
            beat.drawable && !served && (start..end).contains(&millis)
        });
        let mut drawn = Vec::new();
        for beat in shown {
            drawn.extend(self.beat(&plan, beat, millis - beat.start * 10));
        }
        drawn
    }
}

/// L'instant `at` en millisecondes, tronqué comme le filtre `subtitles`
/// le lit de l'horodatage d'une trame.
fn millis(at: Timecode) -> u64 {
    let thousandths = i128::from(at.num()) * 1000 / i128::from(at.den().get());
    u64::try_from(thousandths).unwrap_or(0)
}
