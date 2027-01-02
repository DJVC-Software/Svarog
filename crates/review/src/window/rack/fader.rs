//! Un réglage glissé de la colonne des pistes et de l'inspecteur (SV-413) :
//! le volume et le panoramique d'une piste ou d'un clip, comme les faders
//! d'une console (guide de design § 9).
//!
//! **Un seul appel par geste.** Tant que le glissé dure, la valeur suit le
//! pointeur dans la mémoire d'egui, sans rien écrire ; le relâchement la
//! demande. Échap annule le glissé en cours : la valeur reprend celle de la
//! scène, et le relâchement ne demande rien. Le double-clic demande la
//! valeur neutre.
//!
//! **Dans la colonne des pistes, la molette règle aussi**, un pas par
//! cran ; la molette n'ayant pas de relâchement, la valeur part quand elle
//! s'est tue [`QUIET`] secondes. La molette sur le réglage ne fait pas
//! défiler la bande des pistes : le réglage la prend (`input.rs` la lit
//! après lui).
//!
//! **Dans l'inspecteur, jamais** ([`Grip::Held`], SV-544) : la molette y
//! fait défiler les cartes, et le défilement amène un réglage sous le
//! pointeur. S'il la prenait, il mangerait la suite du défilement et
//! réglerait le clip sans qu'on l'ait voulu.
//!
//! **Un réglage qui n'est plus tenu montre la valeur de la scène.** Un
//! glissé dont la fenêtre n'a pas vu le relâchement (le réglage replié ou
//! sorti de la vue sous le bouton) ne laisse rien de gardé.

use egui::{Align2, Color32, FontId, Id, Key, Rect, Response, Sense, Stroke, Ui, Vec2, WidgetInfo};

use super::super::style::MUTED;
use crate::look::ACCENT;

/// Ce que la molette attend, muette, avant d'envoyer sa valeur.
const QUIET: f64 = 0.4;

/// Un réglage : ce qu'il règle et comment le geste le change.
pub(in crate::window) struct Fader<'a> {
    pub(in crate::window) id: Id,
    /// Son libellé, que le survol montre et que le nœud porte.
    pub(in crate::window) label: &'a str,
    /// Ses bornes, comprises.
    pub(in crate::window) range: (i32, i32),
    /// Sa valeur neutre, que le double-clic demande.
    pub(in crate::window) neutral: i32,
    /// Combien d'unités un point glissé ajoute, et un cran de molette.
    pub(in crate::window) steps: (f32, f32),
    /// Ce qu'il prend du pointeur.
    pub(in crate::window) grip: Grip,
}

/// Ce qu'un réglage prend du pointeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Grip {
    /// Rien : il se lit seulement.
    Off,
    /// Le glissé et le double-clic, pas la molette : l'inspecteur, qui
    /// défile sous elle (SV-544).
    Held,
    /// Le glissé, le double-clic et la molette : la colonne des pistes.
    Wheeled,
}

impl Grip {
    /// [`Grip::Held`] si `enabled`, sinon [`Grip::Off`].
    pub(in crate::window) const fn held(enabled: bool) -> Self {
        if enabled { Self::Held } else { Self::Off }
    }

    /// [`Grip::Wheeled`] si `enabled`, sinon [`Grip::Off`].
    pub(in crate::window) const fn wheeled(enabled: bool) -> Self {
        if enabled { Self::Wheeled } else { Self::Off }
    }
}

/// Ce que le réglage montre d'une valeur : son texte, la place de son
/// curseur, de 0 à 1, et celle d'où part le remplissage jusqu'à lui — le
/// bord gauche pour un volume, le milieu pour un panoramique.
pub(in crate::window) struct Face {
    pub(in crate::window) text: String,
    pub(in crate::window) at: f32,
    pub(in crate::window) from: f32,
}

/// Le geste en cours : la valeur montrée, l'instant du dernier cran de
/// molette, et vrai si Échap l'a annulé.
#[derive(Debug, Clone, Copy)]
struct Hold {
    value: f32,
    wheeled: Option<f64>,
    cancelled: bool,
}

impl Fader<'_> {
    /// Le réglage de `value` dans `place`, montré par `face` ; la valeur
    /// que le geste fini demande.
    pub(in crate::window) fn show(
        &self,
        ui: &Ui,
        place: Rect,
        (value, face): (i32, &dyn Fn(i32) -> Face),
    ) -> Option<i32> {
        let sense = if self.grip == Grip::Off {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let response = ui.interact(place, self.id, sense);
        let before: Option<Hold> = ui.ctx().data(|data| data.get_temp(self.id));
        let (kept, asked) = self.gesture(ui, &response, (value, before));
        ui.ctx().data_mut(|data| match kept {
            Some(gesture) => {
                data.insert_temp(self.id, gesture);
            }
            None => data.remove::<Hold>(self.id),
        });
        let shown = kept
            .filter(|gesture| !gesture.cancelled)
            .map_or(value, |gesture| self.whole(gesture.value));
        self.paint(ui, &response, (shown, kept.is_some(), face(shown)));
        asked
    }

    /// Le geste de cette image sur `response`, d'après celui qui était
    /// tenu : celui qui reste tenu, et la valeur demandée.
    fn gesture(
        &self,
        ui: &Ui,
        response: &Response,
        (value, before): (i32, Option<Hold>),
    ) -> (Option<Hold>, Option<i32>) {
        if response.double_clicked() {
            return (None, Some(self.neutral));
        }
        #[expect(clippy::cast_precision_loss, reason = "des valeurs de ±400 au plus")]
        let start = Hold {
            value: value as f32,
            wheeled: None,
            cancelled: false,
        };
        let mut hold = before;
        if response.dragged() {
            let mut moved = hold.unwrap_or(start);
            moved.value += response.drag_delta().x * self.steps.0;
            hold = Some(self.bounded(moved));
        }
        if let Some(going) = hold.as_mut() {
            going.cancelled |= ui.input(|input| input.key_pressed(Key::Escape));
        }
        if response.drag_stopped() {
            let asked = hold
                .filter(|hold| !hold.cancelled)
                .map(|hold| self.whole(hold.value));
            return (None, asked);
        }
        if !response.dragged() {
            hold = hold.filter(|hold| hold.wheeled.is_some());
        }
        if response.hovered() && self.grip == Grip::Wheeled {
            hold = self.wheel(ui, hold.unwrap_or(start)).or(hold);
        }
        self.settled(ui, hold)
    }

    /// `hold` avancé des crans de molette de cette image, et la molette
    /// prise à la bande ; `None` sans cran.
    fn wheel(&self, ui: &Ui, hold: Hold) -> Option<Hold> {
        let line = ui
            .ctx()
            .options(|options| options.input_options.line_scroll_speed);
        let (delta, now) = ui.input(|input| {
            let scroll = input.smooth_scroll_delta;
            (scroll.y + scroll.x, input.time)
        });
        if delta == 0.0 {
            return None;
        }
        ui.ctx()
            .input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
        // egui lisse un cran sur quelques images : la somme de leurs parts
        // fait un cran entier.
        let mut turned = hold;
        turned.value += delta / line.max(1.0) * self.steps.1;
        turned.wheeled = Some(now);
        Some(self.bounded(turned))
    }

    /// La valeur que la molette demande si elle s'est tue assez longtemps,
    /// et ce qui reste tenu ; sinon `hold` tel quel, l'image suivante
    /// demandée à temps.
    fn settled(&self, ui: &Ui, hold: Option<Hold>) -> (Option<Hold>, Option<i32>) {
        let Some(Hold {
            value,
            wheeled: Some(at),
            ..
        }) = hold
        else {
            return (hold, None);
        };
        let waited = ui.input(|input| input.time) - at;
        if waited >= QUIET {
            return (None, Some(self.whole(value)));
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(QUIET - waited));
        (hold, None)
    }

    /// `hold` ramené dans les bornes.
    #[expect(clippy::cast_precision_loss, reason = "des bornes de ±400 au plus")]
    fn bounded(&self, mut hold: Hold) -> Hold {
        hold.value = hold.value.clamp(self.range.0 as f32, self.range.1 as f32);
        hold
    }

    /// `value` arrondi à l'unité, dans les bornes.
    fn whole(&self, value: f32) -> i32 {
        // Borné aux bornes du réglage, de ±400 : la conversion ne perd rien.
        #[expect(clippy::cast_possible_truncation, reason = "borné et arrondi")]
        let whole = value.round() as i32;
        whole.clamp(self.range.0, self.range.1)
    }

    /// Le réglage : son fond, sa règle et son curseur, son texte ; à
    /// l'accent hors du neutre ou pendant le geste (guide § 9).
    fn paint(&self, ui: &Ui, response: &Response, (value, holding, face): (i32, bool, Face)) {
        let enabled = response.sense.senses_drag();
        response.widget_info(|| {
            let mut info = WidgetInfo::slider(enabled, f64::from(value), self.label);
            info.label = Some(self.label.to_owned());
            info.current_text_value = Some(face.text.clone());
            info
        });
        let rect = framed(ui, response, (enabled, holding));
        let lively = holding || value != self.neutral;
        let ink = match (enabled, lively) {
            (false, _) => MUTED.gamma_multiply(0.4),
            (true, true) => ACCENT,
            (true, false) => MUTED,
        };
        filled(ui, rect, (face.from, face.at), ink);
        let text = if lively {
            ui.visuals().strong_text_color()
        } else {
            ink
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            face.text,
            FontId::proportional(11.0),
            text,
        );
        let how = if self.grip == Grip::Wheeled {
            "glisser ou molette pour régler"
        } else {
            "glisser pour régler"
        };
        let _ = response.clone().on_hover_text(format!(
            "{} : {how}, double-clic pour la valeur neutre, Échap annule",
            self.label
        ));
    }
}

/// Le fond et le bord du réglage de `response`, le bord à l'accent
/// pendant le geste ; le dedans où il se dessine.
fn framed(ui: &Ui, response: &Response, (enabled, holding): (bool, bool)) -> Rect {
    let visuals = ui.style().interact(response);
    let rect = response.rect.shrink(1.0);
    let fill = if enabled {
        visuals.weak_bg_fill
    } else {
        ui.visuals().widgets.noninteractive.weak_bg_fill
    };
    let edge = if holding {
        ACCENT
    } else {
        visuals.bg_stroke.color
    };
    let stroke = Stroke::new(1.0, edge);
    ui.painter()
        .rect(rect, 4.0, fill, stroke, egui::StrokeKind::Inside);
    rect
}

/// Le remplissage de `rect` de `from` à `at` (0 à 1), teinté de `ink` : la
/// valeur se lit d'un coup d'œil, et aucun trait ne barre le texte.
fn filled(ui: &Ui, rect: Rect, (from, at): (f32, f32), ink: Color32) {
    let inner = rect.shrink(2.0);
    let x = |part: f32| inner.left() + inner.width() * part.clamp(0.0, 1.0);
    let (left, right) = (x(from).min(x(at)), x(from).max(x(at)));
    let part = Rect::from_x_y_ranges(left..=right, inner.y_range());
    ui.painter().rect_filled(part, 2.0, ink.gamma_multiply(0.3));
}
