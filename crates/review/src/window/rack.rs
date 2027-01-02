//! Les commandes d'une piste, sous son nom dans la colonne de gauche
//! (SV-364) : la taire, la mettre en solo si elle sonne (SV-413), la
//! verrouiller, la retirer ; son volume et son panoramique, réglés comme
//! sur une console (`fader.rs`) ; et, dans le coin
//! au-dessus des noms, `+ Piste`, qui en ajoute une. Chacune propose un
//! seul `timeline_edit` (`domain/edit/track.rs`). Une piste audio a de
//! plus sa bascule guide (SV-485, `guide.rs`), à gauche du panoramique.
//!
//! **Des icônes tracées, pas des glyphes.** La police du système ne
//! garantit aucun symbole de haut-parleur ni de cadenas : chaque icône est
//! dessinée au pinceau d'egui (`glyph.rs`), et son nœud porte un libellé,
//! que le survol montre aussi, et l'état de la bascule.
//!
//! **Une bascule allumée prend l'accent** : la piste muette ou verrouillée
//! se lit d'un coup d'œil dans la colonne, sans phrase.
//!
//! **Une piste ajoutée se montre.** Elle se pose à sa rangée — une vidéo
//! en haut, un son en bas (SV-442) —, que la bande des pistes ne montre
//! pas toujours : la bande défile jusqu'à elle dès que la scène relue la
//! porte ([`Sight::reveal`]). Un ajout refusé, relu
//! sans piste de plus, n'y fait rien défiler.
//!
//! **Comme les boutons de la barre, elles attendent** qu'aucun appel ne
//! soit en vol ni aucun geste tenu : grisées jusque-là. `Retirer la piste`
//! l'est aussi sur une piste verrouillée, que le domaine ne retire pas.

mod balance;
mod fader;
mod glyph;
mod guide;
mod volume;

use egui::{Rect, Response, Sense, Ui, UiBuilder, WidgetInfo, WidgetType, pos2, vec2};

use super::style::MUTED;
use super::timeline::{PAD, ROW, Sight};
use svarog_timeline::TrackKind;

use crate::domain::{ADDABLE, Edit, Lane, Scene, TrackSetting, kind_name};
use crate::look::ACCENT;
use glyph::Glyph;

/// La largeur d'une commande, en points.
const SIDE: f32 = 20.0;
/// Le libellé de la bascule qui tait la piste.
pub(super) const MUTE: &str = "Muette";
/// Le libellé de la bascule du solo.
pub(super) const SOLO: &str = "Solo";
/// Le libellé de la bascule qui la verrouille.
pub(super) const LOCK: &str = "Verrouillée";
/// Le libellé de la commande qui la retire.
pub(super) const REMOVE: &str = "Retirer la piste";
/// Le bouton qui ouvre le choix d'une piste neuve.
pub(super) const ADD: &str = "+ Piste";
pub(super) use balance::WIDTH as PAN_WIDTH;
pub(super) use balance::{PAN, knob as pan_knob};
pub(super) use fader::{Face, Fader, Grip};
#[cfg(test)]
pub(super) use guide::GUIDE;
pub(super) use guide::{TINT as GUIDE_TINT, WIDTH as GUIDE_WIDTH};
pub(super) use guide::{mark as guide_mark, toggle as guide};
pub(super) use volume::WIDTH as VOLUME_WIDTH;
pub(super) use volume::knob as volume_knob;
pub(super) use volume::{read_decibels, typed_decibels};

/// Une commande de la colonne : son dessin, son libellé, et l'état de sa
/// bascule, `None` pour une commande qui ne bascule pas.
struct Control {
    glyph: Glyph,
    label: &'static str,
    on: Option<bool>,
    enabled: bool,
}

/// Les commandes de la piste `lane` de `scene`, alignées à gauche de
/// `rect`, actives si `free` ; et l'écriture qu'un clic demande.
pub(super) fn show(
    ui: &Ui,
    rect: Rect,
    (scene, lane): (&Scene, &Lane),
    free: bool,
) -> Option<Edit> {
    let track = &lane.track_id;
    let solo = sounds(lane).then_some((Glyph::Solo(lane.solo), SOLO, Some(lane.solo), free));
    let controls = [
        Some((Glyph::Speaker(lane.muted), MUTE, Some(lane.muted), free)),
        solo,
        Some((Glyph::Padlock(lane.locked), LOCK, Some(lane.locked), free)),
        Some((Glyph::Cross, REMOVE, None, free && !lane.locked)),
    ];
    let mut asked = None;
    let mut left = rect.left() + PAD;
    for (glyph, label, on, enabled) in controls.into_iter().flatten() {
        let place = Rect::from_min_size(pos2(left, rect.top()), vec2(SIDE, rect.height()));
        left += SIDE;
        let control = Control {
            glyph,
            label,
            on,
            enabled,
        };
        if !show_control(ui, place, &control).clicked() {
            continue;
        }
        let setting = match glyph {
            Glyph::Speaker(_) => TrackSetting::Muted(!lane.muted),
            Glyph::Solo(_) => TrackSetting::Solo(!lane.solo),
            Glyph::Padlock(_) => TrackSetting::Locked(!lane.locked),
            // La bascule guide a sa place à elle (`guide.rs`).
            Glyph::Guide(_) => continue,
            Glyph::Cross => {
                asked = Edit::remove_track(scene, track);
                continue;
            }
        };
        asked = Edit::set_track(scene, track, setting);
    }
    asked
}

/// Le volume de `lane` dans `place` (SV-378), pour une piste qui porte du
/// son ; et l'écriture que le geste fini demande.
pub(super) fn volume(
    ui: &Ui,
    place: Rect,
    (scene, lane): (&Scene, &Lane),
    free: bool,
) -> Option<Edit> {
    let held = (lane.track_id.0.as_str(), lane.volume);
    let asked = volume::show(ui, place, held, Grip::wheeled(free && !lane.locked))?;
    Edit::set_track(scene, &lane.track_id, TrackSetting::Volume(asked))
}

/// Le panoramique de `lane` dans `place` (SV-413), pour une piste qui
/// porte du son ; et l'écriture que le geste fini demande.
pub(super) fn pan(
    ui: &Ui,
    place: Rect,
    (scene, lane): (&Scene, &Lane),
    free: bool,
) -> Option<Edit> {
    let id = ui.id().with((PAN, &lane.track_id.0));
    let asked = balance::knob(
        ui,
        (place, id),
        lane.pan,
        Grip::wheeled(free && !lane.locked),
    )?;
    Edit::set_track(scene, &lane.track_id, TrackSetting::Pan(asked))
}

/// Vrai si la piste `lane` porte du son, et donc un volume.
pub(super) const fn sounds(lane: &Lane) -> bool {
    matches!(lane.kind, TrackKind::Video | TrackKind::Audio)
}

/// La commande `control` dans `place` : son icône, son nœud, son survol.
fn show_control(ui: &Ui, place: Rect, control: &Control) -> Response {
    let sense = if control.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(place, ui.id().with(control.label), sense);
    let (label, on, enabled) = (control.label, control.on, control.enabled);
    response.widget_info(|| match on {
        Some(on) => WidgetInfo::selected(WidgetType::Checkbox, enabled, on, label),
        None => WidgetInfo::labeled(WidgetType::Button, enabled, label),
    });
    let color = if !enabled {
        ui.visuals()
            .widgets
            .noninteractive
            .fg_stroke
            .color
            .gamma_multiply(0.5)
    } else if on == Some(true) {
        ACCENT
    } else if response.hovered() {
        ui.visuals().strong_text_color()
    } else {
        MUTED
    };
    if response.hovered() && enabled {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(place.shrink(1.0), 3.0, fill);
    }
    control.glyph.paint(ui.painter(), place.center(), color);
    response.on_hover_text(label)
}

impl Sight {
    /// La bande des pistes menée jusqu'à la rangée de la piste ajoutée si
    /// `scene` en porte plus qu'au moment de l'ajout demandé — en haut pour
    /// une vidéo, en bas pour un son (SV-442) —, la position que la mise
    /// en page borne ensuite à la dernière ; l'ajout oublié si une
    /// écriture peut partir sans que la scène en porte une de plus, sa
    /// réponse relue.
    ///
    /// La piste ajoutée est la dernière du serveur, qui pose toute piste
    /// neuve au-dessus des autres (`Timeline::add_track`).
    pub(super) fn reveal(&mut self, scene: &Scene, free: bool) {
        let Some(before) = self.added else {
            return;
        };
        let lanes = scene.lanes();
        if let Some(added) = lanes.get(before..).and_then(<[Lane]>::last) {
            let rows = scene.rows();
            let above = rows
                .iter()
                .take_while(|lane| lane.track_id != added.track_id);
            // Une piste n'est plus haute que `ROW` que si toutes tiennent
            // (SV-467) : rien ne défile alors, et `top` revient à zéro.
            self.top = above.fold(0.0, |top, _| top + ROW);
            self.added = None;
        } else if free {
            self.added = None;
        }
    }
}

/// `+ Piste` dans `corner`, actif si `free`, et le choix de sa nature ;
/// l'ajout que le choix demande, nommé d'après `scene`.
pub(super) fn add(ui: &mut Ui, corner: Rect, scene: &Scene, free: bool) -> Option<Edit> {
    let builder = UiBuilder::new().max_rect(corner.shrink(PAD));
    ui.scope_builder(builder, |ui| {
        ui.add_enabled_ui(free, |ui| {
            ui.menu_button(ADD, |ui| {
                let mut picked = None;
                for kind in ADDABLE {
                    if ui.button(kind_name(kind)).clicked() {
                        picked = Edit::add_track(scene, kind);
                        ui.close();
                    }
                }
                picked
            })
            .inner
            .flatten()
        })
        .inner
    })
    .inner
}
