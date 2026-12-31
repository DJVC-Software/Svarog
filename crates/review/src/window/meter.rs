//! Les vumètres (SV-413) : une barre par piste qui sonne, dans son
//! en-tête, et le vumètre général gauche/droite à côté du moniteur, comme
//! les logiciels de montage les montrent.
//!
//! **Ils ne bougent que pendant la lecture** : à l'arrêt, le lit vide. Les
//! niveaux sont lus dans la forme d'onde (`level.rs`, une approximation
//! qui le dit). L'énergie se dessine pleine, la crête en trait fin, et la
//! plus haute crête des dernières [`HOLD`] secondes reste marquée.
//!
//! **Trois zones, comme partout** : vert sous −12 dBFS, jaune jusqu'à
//! −1 dBFS, rouge au-delà, où la saturation guette ; le haut du lit est
//! teinté de rouge pour que la zone se lise même vide. La couleur n'est
//! pas seule : la hauteur dit le niveau, et le nœud le porte en texte.
//!
//! **Les barres tombent en douceur** ([`FALL`] dB par seconde) : un seau de
//! pics à l'autre sauterait d'une image à l'autre et ne se lirait pas.

mod level;

use egui::{Align2, FontId, Id, Painter, Rect, Ui, WidgetInfo, WidgetType, pos2, vec2};

pub(super) use level::{Level, mixed, sounding};

use super::style::{METER_BED, METER_CLIP, METER_HOT, METER_SAFE, MUTED};

/// Le pied de l'échelle, en dBFS.
const FLOOR: f32 = -48.0;
/// Le seuil du jaune, en dBFS.
const HOT: f32 = -12.0;
/// Le seuil du rouge, en dBFS.
const CLIP: f32 = -1.0;
/// La chute d'une barre, en dB par seconde.
const FALL: f32 = 24.0;
/// Combien de secondes la plus haute crête reste marquée.
const HOLD: f64 = 1.5;
/// Les graduations du vumètre général, en dBFS.
const TICKS: [i32; 5] = [0, -6, -12, -24, -48];
/// La largeur du vumètre général, graduations comprises.
pub(super) const MASTER_WIDTH: f32 = 44.0;

/// Ce qu'une barre montre, en dBFS : son énergie, sa crête, et la plus
/// haute crête récente.
#[derive(Debug, Clone, Copy)]
struct Shown {
    rms: f32,
    peak: f32,
    held: f32,
    held_at: f64,
    at: f64,
}

/// Le vumètre de la piste `name` dans `rect`, au niveau `level` — `None`
/// à l'arrêt ou sans son.
pub(super) fn track(ui: &Ui, rect: Rect, (id, name): (Id, &str), level: Option<Level>) {
    let shown = settled(ui, id, level);
    bar(ui.painter(), rect, shown);
    announce(ui, (id, rect), &format!("Vumètre {name}"), shown);
}

/// Le vumètre général dans `rect` : les graduations à gauche, la barre du
/// canal gauche puis celle du droit, et sous elles « G » et « D ».
pub(super) fn master(ui: &Ui, rect: Rect, sides: Option<[Level; 2]>) {
    let painter = ui.painter_at(rect);
    let font = FontId::proportional(9.0);
    let body = Rect::from_min_max(rect.min + vec2(18.0, 4.0), rect.max - vec2(2.0, 16.0));
    for tick in TICKS {
        #[expect(clippy::cast_precision_loss, reason = "une graduation de 0 à -48")]
        let y = height(body, tick as f32);
        let text = if tick == 0 {
            "0".to_owned()
        } else {
            format!("−{}", tick.unsigned_abs())
        };
        painter.text(
            pos2(body.left() - 3.0, y),
            Align2::RIGHT_CENTER,
            text,
            font.clone(),
            MUTED,
        );
    }
    let width = (body.width() - 3.0) / 2.0;
    for (rank, side) in ["G", "D"].into_iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "deux canaux")]
        let left = body.left() + rank as f32 * (width + 3.0);
        let column = Rect::from_min_size(pos2(left, body.top()), vec2(width, body.height()));
        let id = Id::new(("vumètre général", side));
        let shown = settled(ui, id, sides.map(|sides| sides[rank]));
        bar(&painter, column, shown);
        let below = pos2(column.center().x, rect.bottom() - 7.0);
        painter.text(below, Align2::CENTER_CENTER, side, font.clone(), MUTED);
        announce(ui, (id, column), &format!("Vumètre général {side}"), shown);
    }
}

/// La barre `shown` dans `rect`, sur son lit.
fn bar(painter: &Painter, rect: Rect, shown: Shown) {
    painter.rect_filled(rect, 2.0, METER_BED);
    let red = Rect::from_x_y_ranges(rect.x_range(), rect.top()..=height(rect, CLIP));
    painter.rect_filled(red, 2.0, METER_CLIP.gamma_multiply(0.25));
    let inner = rect.shrink(1.0);
    for (from, to, color) in [
        (FLOOR, HOT, METER_SAFE),
        (HOT, CLIP, METER_HOT),
        (CLIP, 6.0, METER_CLIP),
    ] {
        if shown.rms <= from {
            continue;
        }
        let top = height(inner, shown.rms.min(to));
        let part = Rect::from_x_y_ranges(inner.x_range(), top..=height(inner, from));
        painter.rect_filled(part, 0.0, color);
    }
    for (level, thick) in [(shown.peak, 1.0), (shown.held, 2.0)] {
        if level > FLOOR {
            let y = height(inner, level);
            painter.hline(inner.x_range(), y, (thick, zone(level)));
        }
    }
}

/// La hauteur de `db` dans `rect` : le pied à [`FLOOR`], le haut à 0 dBFS.
fn height(rect: Rect, db: f32) -> f32 {
    let part = ((db - FLOOR) / -FLOOR).clamp(0.0, 1.0);
    rect.bottom() - rect.height() * part
}

/// La teinte de la zone où tombe `db`.
const fn zone(db: f32) -> egui::Color32 {
    if db > CLIP {
        METER_CLIP
    } else if db > HOT {
        METER_HOT
    } else {
        METER_SAFE
    }
}

/// `level` en dBFS, au pied de l'échelle pour un silence.
fn decibels(level: f32) -> f32 {
    if level <= 0.0 {
        return FLOOR;
    }
    (20.0 * level.log10()).max(FLOOR)
}

/// Ce que la barre `id` montre à cette image, d'après la précédente : elle
/// monte d'un coup et tombe de [`FALL`] dB par seconde.
fn settled(ui: &Ui, id: Id, level: Option<Level>) -> Shown {
    let now = ui.input(|input| input.time);
    let (rms, peak) = level.map_or((FLOOR, FLOOR), |l| (decibels(l.rms), decibels(l.peak)));
    let before: Option<Shown> = ui.ctx().data(|data| data.get_temp(id));
    let shown = before.map_or(
        Shown {
            rms,
            peak,
            held: peak,
            held_at: now,
            at: now,
        },
        |before| fallen(before, (rms, peak), now),
    );
    ui.ctx().data_mut(|data| data.insert_temp(id, shown));
    if shown.rms > FLOOR || shown.held > FLOOR {
        ui.ctx().request_repaint();
    }
    shown
}

/// `before` tombé jusqu'à `now`, puis relevé à `(rms, peak)`.
fn fallen(before: Shown, (rms, peak): (f32, f32), now: f64) -> Shown {
    #[expect(clippy::cast_possible_truncation, reason = "une fraction de seconde")]
    let drop = ((now - before.at).max(0.0) as f32) * FALL;
    let (held, held_at) = if peak >= before.held || now - before.held_at > HOLD {
        (peak.max(before.held - drop), now)
    } else {
        (before.held, before.held_at)
    };
    Shown {
        rms: rms.max(before.rms - drop),
        peak: peak.max(before.peak - drop),
        held,
        held_at,
        at: now,
    }
}

/// Le nœud de la barre `id` dans `rect`, son niveau en texte ; aucun
/// tant qu'elle ne montre rien, pour que l'arbre d'une fenêtre à l'arrêt
/// reste celui d'avant les vumètres.
fn announce(ui: &Ui, (id, rect): (Id, Rect), label: &str, shown: Shown) {
    if shown.peak <= FLOOR && shown.held <= FLOOR {
        return;
    }
    let response = ui.interact(rect, id.with("nœud"), egui::Sense::hover());
    let value = format!("{:.0} dBFS", shown.peak.max(shown.held)).replace('-', "−");
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(WidgetType::Label, true, label);
        info.current_text_value = Some(value.clone());
        info
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_climbs_at_once_and_falls_slowly() {
        let before = Shown {
            rms: -6.0,
            peak: -3.0,
            held: -3.0,
            held_at: 0.0,
            at: 0.0,
        };
        let fell = fallen(before, (FLOOR, FLOOR), 0.25);
        assert!((fell.rms - (-12.0)).abs() < 1e-4, "{fell:?}");
        assert!(
            (fell.held - (-3.0)).abs() < 1e-4,
            "la crête tient : {fell:?}"
        );
        let rose = fallen(fell, (-2.0, -1.0), 0.3);
        assert!((rose.rms - (-2.0)).abs() < 1e-4);
    }

    #[test]
    fn each_zone_has_its_colour() {
        assert_eq!(zone(-20.0), METER_SAFE);
        assert_eq!(zone(-6.0), METER_HOT);
        assert_eq!(zone(-0.5), METER_CLIP);
    }
}
