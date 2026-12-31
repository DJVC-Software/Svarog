//! Ce que la carte dit d'un suivi (SV-502) : les images clés que le
//! serveur a posées, la part du clip où le sujet sort de sa zone, et la
//! plus grande échelle ; ou le refus du suivi, dit en clair.
//!
//! **Un refus se dit en français, sous le bouton** : le code stable du
//! serveur (`no_tracked_subject`, SV-487) devient une phrase qui dit quoi
//! vérifier, en `TOLD` comme toute erreur, près du geste qui l'a causée.

use egui::{Label, RichText, Ui};
use svarog_timeline::{TimeRange, Timecode};

use super::super::super::style::{MUTED, TOLD};
use super::super::clip::Clip;
use super::super::column;
use crate::domain::{Followed, Said};

/// Le libellé des clés posées.
pub(in crate::window) const KEYS: &str = "Clés posées";
/// Le libellé de la part hors zone.
pub(in crate::window) const OUTSIDE: &str = "Hors zone";

/// Ce que le dernier suivi de `clip` a posé, ou son refus si `asked` dit
/// que la carte l'a demandé.
pub(super) fn show(ui: &mut Ui, clip: &Clip<'_>, asked: bool) {
    let id = &clip.block.id;
    if let Some(followed) = clip.followed.filter(|followed| followed.clip == *id) {
        ui.add_space(4.0);
        column::grid(ui, ("suivi-posé", id), 2, |ui| {
            posed(ui, followed, clip.block.span.duration());
        });
    }
    let Some(Said::Refused(refusal)) = clip.said.filter(|_| asked) else {
        return;
    };
    if let Some(text) = told(&refusal.code) {
        ui.add_space(4.0);
        ui.add(Label::new(RichText::new(text).color(TOLD)).wrap());
    }
}

/// Les lignes de ce que `followed` a posé sur un clip de `duration`.
fn posed(ui: &mut Ui, followed: &Followed, duration: Timecode) {
    let [x, y, scale] = followed.keys;
    column::field(ui, KEYS, &format!("X {x} · Y {y} · échelle {scale}"));
    column::label(ui, OUTSIDE);
    let part = share(&followed.outside, duration);
    let color = if followed.outside.is_empty() {
        MUTED
    } else {
        TOLD
    };
    let label = ui.label(RichText::new(format!("{} du clip", percent(part))).color(color));
    if !followed.outside.is_empty() {
        let spans: Vec<String> = followed.outside.iter().map(spanned).collect();
        label.on_hover_text(format!(
            "Garder le sujet dans sa zone montrerait un bord noir :\n{}",
            spans.join("\n")
        ));
    }
    ui.end_row();
    if let Some(scale) = followed.scale {
        column::field(ui, "Échelle", &format!("{scale} %"));
    }
}

/// La phrase d'un refus du suivi, `None` pour un refus qui n'en vient pas.
fn told(code: &str) -> Option<&'static str> {
    Some(match code {
        "no_tracked_subject" => {
            "Aucun sujet à suivre : le fichier de suivi ne le voit sur aucune image de ce \
             clip. Vérifie que c'est bien le suivi de ce média."
        }
        "invalid_track_file" => "Ce fichier n'est pas un fichier de suivi lisible.",
        "track_out_of_bounds" => "Le fichier de suivi place le sujet hors de l'image.",
        "path_outside_roots" => "Ce fichier est hors des dossiers que le serveur peut lire.",
        "unknown_subtitles" => "Le projet n'a pas de sous-titres dans cette langue.",
        _ => return None,
    })
}

/// La part de `duration` que couvrent `outside`, en pour cent.
fn share(outside: &[TimeRange], duration: Timecode) -> f64 {
    let whole = seconds(duration);
    if whole <= 0.0 {
        return 0.0;
    }
    let total = outside
        .iter()
        .fold(0.0, |total, span| total + seconds(span.duration()));
    (total / whole * 100.0).clamp(0.0, 100.0)
}

/// `time` en secondes, pour l'affichage.
#[expect(clippy::cast_precision_loss, reason = "une part montrée au dixième")]
fn seconds(time: Timecode) -> f64 {
    time.num() as f64 / f64::from(time.den().get())
}

/// `part` à la française, au dixième : « 2,4 % ».
fn percent(part: f64) -> String {
    format!("{part:.1} %").replace('.', ",")
}

/// Un intervalle hors zone, de son début à sa fin.
fn spanned(span: &TimeRange) -> String {
    format!("{} – {}", span.start(), span.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn the_part_outside_is_the_spans_over_the_clip_written_in_french() -> TestResult {
        let span = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(1, 2)?)?;
        assert_eq!(percent(share(&[span], Timecode::new(4, 1)?)), "12,5 %");
        assert_eq!(percent(share(&[], Timecode::new(4, 1)?)), "0,0 %");
        Ok(())
    }
}
