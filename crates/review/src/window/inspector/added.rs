//! La carte « Effets d'extension » de l'inspecteur d'un clip (SV-510) :
//! les effets que les extensions actives apportent, ajoutés à la liste,
//! réglés, éteints, réordonnés ou retirés, chaque geste écrit par un seul
//! `timeline_edit { op: "set_clip", extension_effects }`, la liste
//! entière dans son ordre — celui où le rendu les applique.
//!
//! **Un effet dont l'extension manque reste dans la liste** : il se dit
//! en `TOLD`, « Extension absente », et le rendu l'ignore. On peut encore
//! le retirer ou le déplacer ; il revient tel quel quand l'extension est
//! réactivée.
//!
//! **Une piste son ne se voit offrir que des effets de son** ; un clip
//! vidéo reçoit les deux natures, son image et son son.

mod param;

use egui::{Button, Checkbox, ComboBox, RichText, Ui};
use svarog_render::EffectKind;
use svarog_timeline::{EffectToken, EffectValue, ExtensionEffect, TrackKind};

use super::super::style::TOLD;
use super::clip::Clip;
use super::column;
use super::fold::fold;
use crate::domain::Edit;
use crate::extension::Offer;

/// Le titre de la carte.
pub(super) const TITLE: &str = "Effets d'extension";
/// Le libellé du choix qui ajoute un effet.
pub(super) const ADD: &str = "Ajouter un effet";
/// Ce que le choix montre avant qu'un effet soit pris.
const CHOOSE: &str = "Choisir…";
/// Ce qu'un effet dit quand son extension manque.
pub(super) const MISSING: &str = "Extension absente : ignoré au rendu";
/// Le bouton qui retire un effet de la liste.
pub(super) const REMOVE: &str = "Retirer";
/// Le bouton qui monte un effet d'un rang.
pub(super) const UP: &str = "↑";
/// Le bouton qui le descend d'un rang.
pub(super) const DOWN: &str = "↓";

/// Ce qu'un geste sur la carte demande.
enum Gesture {
    /// L'effet de ce rang allumé ou éteint.
    Toggle(usize),
    /// L'effet de ce rang échangé avec celui d'au-dessus.
    Up(usize),
    /// L'effet de ce rang retiré.
    Remove(usize),
    /// Le paramètre nommé de l'effet de ce rang à cette valeur.
    Set(usize, EffectToken, EffectValue),
    /// Un effet ajouté en fin de liste, à ses valeurs par défaut.
    Add(ExtensionEffect),
}

/// La carte du clip `clip` ; rien s'il n'a aucun effet d'extension et
/// qu'aucune extension active n'en offre. L'écriture qu'un geste demande.
pub(super) fn card(ui: &mut Ui, clip: &Clip<'_>) -> Option<Edit> {
    let applied = &clip.block.extension_effects;
    let offered = offered(clip);
    if applied.is_empty() && offered.is_empty() {
        return None;
    }
    let open = clip.free && !clip.lane.locked;
    let gesture = fold(ui, TITLE, |ui| {
        let mut asked = None;
        for (rank, effect) in applied.iter().enumerate() {
            let entry = entry(ui, clip, (rank, effect), open);
            asked = asked.or(entry);
        }
        asked.or_else(|| add(ui, &offered, open))
    })?;
    let effects = after(applied.clone(), gesture);
    Edit::extension_effects(clip.scene, &clip.block.id, effects)
}

/// Les effets qu'un clip de cette piste peut recevoir.
fn offered<'a>(clip: &Clip<'a>) -> Vec<&'a Offer> {
    let video = clip.lane.kind == TrackKind::Video;
    clip.offers
        .all()
        .iter()
        .filter(|offer| video || offer.effect.kind == EffectKind::Audio)
        .collect()
}

/// L'effet de rang `rank` : sa tête, puis ses réglages, ou ce qui manque.
fn entry(
    ui: &mut Ui,
    clip: &Clip<'_>,
    (rank, effect): (usize, &ExtensionEffect),
    open: bool,
) -> Option<Gesture> {
    let offer = clip.offers.find(effect);
    let title = offer.map_or_else(
        || format!("{}/{}", effect.extension, effect.effect),
        |offer| offer.effect.title.clone(),
    );
    if rank > 0 {
        ui.separator();
    }
    let head = head(ui, (rank, &title), effect.enabled, open);
    let Some(offer) = offer else {
        ui.label(RichText::new(MISSING).color(TOLD));
        return head;
    };
    let id = egui::Id::new(("effet-extension", &clip.block.id, rank));
    let set = param::rows(ui, (id, open), &offer.effect, effect);
    head.or(set.map(|(name, value)| Gesture::Set(rank, name, value)))
}

/// La tête d'un effet : la case qui l'allume, à son titre, puis monter et
/// retirer ; le geste qu'un clic demande.
fn head(ui: &mut Ui, (rank, title): (usize, &str), enabled: bool, open: bool) -> Option<Gesture> {
    ui.horizontal(|ui| {
        let mut on = enabled;
        let toggled = ui
            .add_enabled(open, Checkbox::new(&mut on, title))
            .changed();
        let up = ui
            .add_enabled(open && rank > 0, Button::new(UP))
            .on_hover_text("Appliquer avant l'effet du dessus")
            .clicked();
        let down = ui
            .add_enabled(open, Button::new(DOWN))
            .on_hover_text("Appliquer après l'effet du dessous")
            .clicked();
        let removed = ui.add_enabled(open, Button::new(REMOVE)).clicked();
        match (toggled, up, down, removed) {
            (true, ..) => Some(Gesture::Toggle(rank)),
            (_, true, ..) => Some(Gesture::Up(rank)),
            (_, _, true, _) => Some(Gesture::Up(rank + 1)),
            (.., true) => Some(Gesture::Remove(rank)),
            _ => None,
        }
    })
    .inner
}

/// Le choix qui ajoute un effet offert, sous la colonne des libellés ;
/// l'effet choisi.
fn add(ui: &mut Ui, offered: &[&Offer], open: bool) -> Option<Gesture> {
    ui.add_space(4.0);
    column::grid(ui, "ajouter-effet-extension", 2, |ui| {
        let named = column::label(ui, ADD);
        let mut chosen = None;
        ui.add_enabled_ui(open && !offered.is_empty(), |ui| {
            ComboBox::from_id_salt("ajouter-effet-extension")
                .selected_text(CHOOSE)
                .show_ui(ui, |ui| {
                    for offer in offered {
                        let text = format!("{} · {}", offer.effect.title, offer.owner);
                        if ui.selectable_label(false, text).clicked() {
                            chosen = Some(Gesture::Add(added(offer)));
                        }
                    }
                })
                .response
                .labelled_by(named.id);
        });
        ui.end_row();
        chosen
    })
}

/// L'effet `offer` posé à ses valeurs par défaut, allumé.
fn added(offer: &Offer) -> ExtensionEffect {
    ExtensionEffect {
        extension: offer.extension.clone(),
        effect: offer.effect.id.clone(),
        enabled: true,
        values: std::collections::BTreeMap::new(),
    }
}

/// La liste `effects` après `gesture`. Monter le premier, ou descendre
/// le dernier, la laisse telle quelle : aucune écriture ne part.
fn after(mut effects: Vec<ExtensionEffect>, gesture: Gesture) -> Vec<ExtensionEffect> {
    match gesture {
        Gesture::Toggle(rank) => {
            if let Some(effect) = effects.get_mut(rank) {
                effect.enabled = !effect.enabled;
            }
        }
        Gesture::Up(rank) if rank > 0 && rank < effects.len() => effects.swap(rank - 1, rank),
        Gesture::Remove(rank) if rank < effects.len() => {
            effects.remove(rank);
        }
        Gesture::Up(_) | Gesture::Remove(_) => {}
        Gesture::Set(rank, name, value) => {
            if let Some(effect) = effects.get_mut(rank) {
                effect.values.insert(name, value);
            }
        }
        Gesture::Add(effect) => effects.push(effect),
    }
    effects
}
