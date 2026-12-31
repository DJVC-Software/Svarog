//! Un instant du plan à une image (SV-479) : ses lignes et son mot dit,
//! l'ombre douce dessous, et ce que leurs gestes font à cet instant.
//!
//! **Les couches sont celles de libass** : l'ombre douce (couche 0, lignes
//! puis mot dit), puis les lignes, puis le mot dit seul par-dessus.
//!
//! **Les gestes se jouent comme libass les lit** : `\fad` monte l'opacité
//! sur l'entrée d'un groupe ; `\t` mène l'échelle, linéairement, de son
//! départ à la sienne. Une ligne qui entre d'un saut grandit autour de son
//! point, le milieu de son bas, que `\an2` ne déplace pas. Le mot dit se
//! repeint à son échelle de l'instant, en largeur et en hauteur à part,
//! sur les quelques images de son saut.

use std::path::PathBuf;
use std::sync::Arc;

use svarog_render::{Beat, BeatLine, CaptionPlan, ENTRANCE_MS, Moment, POP_FROM, Spot};
use svarog_timeline::Entrance;

use super::super::face::Face;
use super::super::{Drawn, Overlay, Sprite};
use super::paint::{self, Ink};
use super::place::{self, Metrics, Placed};

/// Une couche : l'ombre douce, ou le texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Coat {
    Shade,
    Face,
}

/// Ce qu'un instant peint : la police, ses mesures, le plan.
struct Pen<'a> {
    face: &'a Face,
    metrics: Metrics,
    plan: &'a CaptionPlan,
}

impl Overlay {
    /// L'instant `beat` de `plan`, `since` millisecondes après son début.
    pub(super) fn beat(&mut self, plan: &CaptionPlan, beat: &Beat, since: u64) -> Vec<Drawn> {
        let Some(face) = self.caption_face(plan) else {
            return Vec::new();
        };
        let pen = Pen {
            face: &face,
            metrics: place::metrics(&face, plan.ass_size),
            plan,
        };
        let (alpha, grow) = entrance(beat.entrance, since);
        let spot = beat.spot.as_ref().map(|spot| swung(spot, since));
        let coats = [plan.shade.map(|_| Coat::Shade), Some(Coat::Face)];
        let mut drawn = Vec::new();
        for coat in coats.into_iter().flatten() {
            let grown = Moment {
                alpha,
                scale: grow,
                ..Moment::STILL
            };
            for line in &beat.lines {
                drawn.extend(self.drawn(&pen, (coat, Text::Line(line)), grown));
            }
            if let Some(spot) = &spot {
                let faded = Moment {
                    alpha,
                    ..Moment::STILL
                };
                drawn.extend(self.drawn(&pen, (coat, Text::Spot(spot)), faded));
            }
        }
        drawn
    }

    /// `text` peint dans la couche `coat`, sous les gestes de `moment`,
    /// autour de son point.
    fn drawn(
        &mut self,
        pen: &Pen<'_>,
        (coat, text): (Coat, Text<'_>),
        moment: Moment,
    ) -> Option<Drawn> {
        let at = match text {
            Text::Line(line) => line.at,
            Text::Spot(spot) => spot.at,
        };
        let (key, sprite) = self.caption_sprite(pen, coat, text)?;
        Some(Drawn {
            key,
            sprite,
            moment,
            anchor: (f64::from(at.0), f64::from(at.1)),
        })
    }

    /// La police de `plan` : son fichier gras s'il est gras et que le poste
    /// en a un, comme fontconfig le choisit pour libass.
    fn caption_face(&mut self, plan: &CaptionPlan) -> Option<Arc<Face>> {
        let fonts = self.fonts.as_deref()?;
        let bold = plan.dress.bold.then(|| fonts.resolve_bold(&plan.font));
        let file: PathBuf = bold
            .flatten()
            .or_else(|| fonts.resolve(&plan.font))?
            .to_path_buf();
        self.face(&file)
    }

    /// L'image de `text` dans la couche `coat`, et sa clé, gardée d'une
    /// image à l'autre.
    fn caption_sprite(
        &mut self,
        pen: &Pen<'_>,
        coat: Coat,
        text: Text<'_>,
    ) -> Option<(String, Arc<Sprite>)> {
        let plan = pen.plan;
        let key = format!(
            "sous-titre {coat:?} {text:?} {:?} {:?} {} {}",
            plan.dress, plan.shade, plan.font, plan.ass_size
        );
        if let Some(kept) = self.sprites.get(&key) {
            return kept.clone().map(|sprite| (key, sprite));
        }
        let placed: Placed = match text {
            Text::Line(line) => place::line(pen.face, pen.metrics, line),
            Text::Spot(spot) => place::spot(pen.face, pen.metrics, spot),
        };
        let fill = match text {
            Text::Line(_) => plan.dress.fill,
            Text::Spot(spot) => spot.accent,
        };
        let sprite = match (coat, &plan.shade) {
            (Coat::Shade, Some(shade)) => paint::shade(&placed, shade),
            (Coat::Shade, None) => None,
            (Coat::Face, _) => paint::face(
                &placed,
                &Ink {
                    dress: &plan.dress,
                    fill,
                },
            ),
        }
        .map(Arc::new);
        self.sprites.insert(key.clone(), sprite.clone());
        sprite.map(|sprite| (key, sprite))
    }
}

/// Ce qui se peint : une ligne, ou le mot dit.
#[derive(Debug, Clone, Copy)]
enum Text<'a> {
    Line(&'a BeatLine),
    Spot(&'a Spot),
}

/// L'opacité et l'échelle des lignes d'un instant qui entre par
/// `entering`, `since` millisecondes après son début.
fn entrance(entering: Option<Entrance>, since: u64) -> (f64, f64) {
    let done = progress(since, ENTRANCE_MS);
    match entering {
        Some(Entrance::Fade) => (done, 1.0),
        Some(Entrance::Pop) => {
            let from = f64::from(POP_FROM) / 100.0;
            (1.0, from + (1.0 - from) * done)
        }
        Some(Entrance::Cut) | None => (1.0, 1.0),
    }
}

/// `spot` à son échelle de l'instant, `since` millisecondes après le début
/// de son saut.
fn swung(spot: &Spot, since: u64) -> Spot {
    let Some(((wide, tall), ms)) = spot.swing else {
        return spot.clone();
    };
    let done = progress(since, ms);
    #[expect(clippy::cast_possible_truncation, reason = "une échelle en pour cent")]
    let toward =
        |from: i32, to: i32| (f64::from(from) + f64::from(to - from) * done).round() as i32;
    Spot {
        scale: (toward(wide, spot.scale.0), toward(tall, spot.scale.1)),
        swing: None,
        ..spot.clone()
    }
}

/// La part écoulée d'un geste de `span` millisecondes, `since` après son
/// début, de 0 à 1.
fn progress(since: u64, span: u32) -> f64 {
    if span == 0 {
        return 1.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "quelques millisecondes")]
    let since = since as f64;
    (since / f64::from(span)).clamp(0.0, 1.0)
}
