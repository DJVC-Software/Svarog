//! La carte « Généré par `<extension>` » de l'inspecteur d'un clip (SV-513) :
//! la recette du média qu'il montre, réglée à la main — un réglage par
//! paramètre du générateur, groupés comme le manifeste le dit, puis la
//! durée —, et où en est sa génération (`made/state.rs`).
//!
//! **Rien ne part pendant le geste** (`control.rs`) : un réglage écrit au
//! relâchement, à Entrée ou quand son champ perd le clavier, un seul
//! `media_import {recipe}`. Le serveur régénère en arrière-plan, arrête la
//! génération d'avant s'il en tourne une, et garde le fichier servi
//! jusqu'à la fin : le clip ne change de fichier qu'une fois le nouveau
//! prêt, sans que la timeline se recharge.
//!
//! **Chaque réglage est un pas d'historique** : Ctrl+Z rend la recette
//! d'avant, et son fichier, déjà en cache, revient sans régénérer.
//!
//! **Une piste verrouillée n'arrête pas le réglage** : la recette est au
//! média, pas au clip, et le serveur ne la juge pas sur la piste.

mod param;
mod state;

use egui::{Id, RichText, Ui};
use svarog_media::generated::{GeneratorSpec, Param};

use super::clip::Clip;
use super::column;
use super::control::{self, Knob, Scale};
use super::fold::fold;
use crate::domain::{Edit, Generation};
use crate::picker::{Pick, Picker};

/// Le début du titre de la carte, avant le titre de l'extension.
pub(super) const TITLE: &str = "Généré par";
/// Le libellé de la durée de la recette.
pub(super) const DURATION: &str = "Durée (s)";
/// La plus longue recette, en dixièmes de seconde : dix minutes, comme le
/// serveur la borne.
const LONGEST: i32 = 6_000;

/// Ce que la carte garde d'une image à l'autre : le sélecteur d'un
/// paramètre fichier, et le média dont il attend le chemin.
#[derive(Debug, Default)]
pub(super) struct MadeSheet {
    picker: Picker<usize>,
    media: Option<String>,
}

/// Un groupe du manifeste, ou aucun, et ses paramètres à leur rang.
type Group<'a> = (Option<&'a str>, Vec<(usize, &'a Param)>);

/// Ce qu'un geste sur la carte demande.
enum Gesture {
    /// La génération en cours arrêtée.
    Cancel,
    /// Le paramètre nommé à cette valeur.
    Set(String, serde_json::Value),
    /// Le sélecteur de fichiers, pour le paramètre de ce rang.
    Browse(usize),
    /// La durée, en dixièmes de seconde.
    Lengthen(i32),
}

/// La carte du clip `clip`, si son média est généré ; l'écriture qu'un
/// geste demande.
pub(super) fn card(ui: &mut Ui, clip: &Clip<'_>, sheet: &mut MadeSheet) -> Option<Edit> {
    let media = clip.block.media.as_deref()?;
    let medium = clip
        .scene
        .facts()
        .media
        .iter()
        .find(|medium| medium.id == media)?;
    let made = medium.generated.as_ref()?;
    let maker = clip.offers.maker(&made.extension, &made.generator);
    let browsed = browsed(clip, sheet, maker.map(|maker| &maker.spec));
    let owner = maker.map_or(made.extension.as_str(), |maker| maker.owner.as_str());
    let open = clip.free;
    let gesture = fold(ui, &format!("{TITLE} {owner}"), |ui| {
        let generator = maker.map_or(made.generator.as_str(), |maker| maker.spec.title.as_str());
        ui.label(RichText::new(generator).strong());
        let cancelled = state::show(ui, made, open).then_some(Gesture::Cancel);
        let tuned = maker.and_then(|maker| rows(ui, (media, open), &maker.spec, made));
        cancelled.or(tuned)
    });
    let edit = match gesture? {
        Gesture::Cancel => Edit::cancel_generation(clip.scene, media),
        Gesture::Set(name, value) => Edit::retune(clip.scene, media, (name, value)),
        Gesture::Lengthen(tenths) => {
            Edit::lengthen_recipe(clip.scene, media, u32::try_from(tenths).ok()?)
        }
        Gesture::Browse(rank) => {
            sheet.media = Some(media.to_owned());
            sheet.picker.ask(rank, Pick::Input, ui.ctx());
            None
        }
    };
    browsed.or(edit)
}

/// Le chemin que le sélecteur rend, s'il en rend un pour le média du clip.
fn browsed(clip: &Clip<'_>, sheet: &mut MadeSheet, spec: Option<&GeneratorSpec>) -> Option<Edit> {
    let (rank, path) = sheet.picker.take()?;
    let media = sheet.media.take()?;
    let param = spec?.params.get(rank)?;
    let path = serde_json::Value::from(path.display().to_string());
    Edit::retune(clip.scene, &media, (param.name.clone(), path))
}

/// Les réglages de la recette `made`, groupés, puis sa durée.
fn rows(
    ui: &mut Ui,
    (media, open): (&str, bool),
    spec: &GeneratorSpec,
    made: &Generation,
) -> Option<Gesture> {
    let mut asked = None;
    for (group, params) in groups(&spec.params) {
        if let Some(group) = group {
            ui.add_space(6.0);
            ui.label(RichText::new(group).strong());
        }
        let id = Id::new(("recette", media, group));
        let set = column::grid(ui, id, 2, |ui| {
            let mut asked = None;
            for (rank, param) in params {
                let now = made.values.get(&param.name).unwrap_or(&param.default);
                let row = param::row(ui, (Id::new(("paramètre", media)), open), param, now);
                asked = asked.or(row.map(|row| match row {
                    param::Asked::Value(value) => Gesture::Set(param.name.clone(), value),
                    param::Asked::Browse => Gesture::Browse(rank),
                }));
            }
            asked
        });
        asked = asked.or(set);
    }
    ui.add_space(6.0);
    let length = column::grid(ui, ("durée de la recette", media), 2, |ui| {
        duration(ui, (Id::new(("durée", media)), open), spec, made)
    });
    asked.or(length)
}

/// Les paramètres de `params` rangés par groupe, dans l'ordre où le
/// manifeste nomme chaque groupe ; ceux sans groupe d'abord. Chacun garde
/// son rang dans le manifeste.
fn groups(params: &[Param]) -> Vec<Group<'_>> {
    let mut groups: Vec<Group<'_>> = vec![(None, Vec::new())];
    for (rank, param) in params.iter().enumerate() {
        let group = param.group.as_deref();
        match groups.iter_mut().find(|(named, _)| *named == group) {
            Some((_, members)) => members.push((rank, param)),
            None => groups.push((group, vec![(rank, param)])),
        }
    }
    groups.retain(|(_, members)| !members.is_empty());
    groups
}

/// La durée de la recette, en dixièmes de seconde, double-clic à celle
/// du manifeste.
fn duration(
    ui: &mut Ui,
    (id, open): (Id, bool),
    spec: &GeneratorSpec,
    made: &Generation,
) -> Option<Gesture> {
    let tenths = |time: svarog_timeline::Timecode| {
        let den = i64::from(time.den().get());
        i32::try_from(time.num() * 10 / den).unwrap_or(LONGEST)
    };
    let face = |tenths: i32| format!("{},{}", tenths / 10, tenths % 10);
    let read = |text: &str| {
        let seconds = text.trim().replace(',', ".").parse::<f64>().ok()?;
        #[expect(clippy::cast_possible_truncation, reason = "bornée par le curseur")]
        let tenths = (seconds * 10.0).round().clamp(1.0, f64::from(LONGEST)) as i32;
        Some(tenths)
    };
    let scale = Scale {
        range: (1, LONGEST),
        neutral: tenths(spec.duration),
        unit: "s",
        face: &face,
        read: &read,
    };
    let knob = Knob {
        id,
        label: DURATION,
        open,
    };
    control::number(ui, knob, &scale, tenths(made.duration)).map(Gesture::Lengthen)
}

#[cfg(test)]
mod tests;
