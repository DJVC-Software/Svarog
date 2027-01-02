//! Les choix de la liste « Ajouter un effet » (SV-550) : un intertitre à
//! chaque paquet, ses effets dessous, et le choix que le clavier prend
//! amené dans la vue.

use egui::{Button, Id, Response, RichText, Ui, WidgetInfo, WidgetType};

use super::super::super::style::MUTED;
use crate::extension::Offer;

/// La taille de l'intertitre d'un paquet : celle du détail (guide, § 4).
const OWNER_SIZE: f32 = 11.0;

/// Les effets `offered`, un intertitre à chaque paquet ; l'effet cliqué.
///
/// Sous l'intertitre, un effet se dit par son seul titre : répéter
/// « · Studio son » sur neuf lignes allonge chacune et se lit mal.
pub(super) fn grouped<'a>(ui: &mut Ui, offered: &[&'a Offer]) -> Option<&'a Offer> {
    let mut chosen = None;
    let mut owner: Option<&str> = None;
    for offer in offered {
        if owner != Some(offer.owner.as_str()) {
            if owner.is_some() {
                ui.separator();
            }
            ui.label(RichText::new(&offer.owner).size(OWNER_SIZE).color(MUTED));
            owner = Some(&offer.owner);
        }
        if entry(ui, offer).clicked() {
            chosen = Some(*offer);
        }
    }
    chosen
}

/// Le choix de l'effet `offer`, à son titre.
fn entry(ui: &mut Ui, offer: &Offer) -> Response {
    let response = ui.add(Button::selectable(false, &offer.effect.title));
    // Le nom entier pour un lecteur d'écran, qui n'a pas vu l'intertitre :
    // deux paquets ont chacun leur « Écho ».
    let named = format!("{} · {}", offer.effect.title, offer.owner);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::SelectableLabel, true, &named));
    follow(ui, &response);
    response
}

/// Le choix `response` amené dans la vue s'il vient de prendre le focus.
///
/// `gained_focus` ne suffit pas : egui donne le focus des flèches à la fin
/// d'une image, et l'image suivante le croit déjà tenu. La liste retient
/// donc le dernier choix amené, et ne ramène rien tant qu'il garde le
/// focus : la molette reste libre de s'en éloigner.
fn follow(ui: &Ui, response: &Response) {
    if !response.has_focus() {
        return;
    }
    let key = Id::new("ajouter-effet-extension-suivi");
    let seen: Option<Id> = ui.data(|data| data.get_temp(key));
    if seen != Some(response.id) {
        response.scroll_to_me(None);
        ui.data_mut(|data| data.insert_temp(key, response.id));
    }
}
