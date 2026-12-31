//! La vitesse d'un clip en curseur avec unité (SV-482) : le curseur en pour
//! cent, de 1 % à 1 000 %, un point par pour cent, le double-clic à 100 % ;
//! le champ dans la forme exacte de toujours, `0,5`, `2`, `1/3` fois.

use egui::Ui;
use svarog_timeline::Ratio;

use super::super::gauge::{Gauge, Gauged};
use super::{Clip, SPEED, field_id};
use crate::domain::{Edit, shown_speed};

/// La vitesse `speed` en pour cent, arrondie : ce que le curseur compte.
fn percent(speed: Ratio) -> i32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "une vitesse montrée au pour cent"
    )]
    let times = speed.num() as f64 / f64::from(speed.den().get());
    #[expect(clippy::cast_possible_truncation, reason = "borné et arrondi")]
    let percent = (times * 100.0).round().clamp(0.0, 100_000.0) as i32;
    percent
}

/// La ligne de la vitesse ; l'écriture que son curseur lâché ou son champ
/// validé demande.
pub(super) fn row(ui: &mut Ui, clip: &Clip<'_>, typed: &mut String, open: bool) -> Option<Edit> {
    let id = &clip.block.id;
    let gauge = Gauge {
        label: SPEED,
        id: field_id(id, SPEED),
        unit: "×",
        range: (1, 1_000),
        neutral: 100,
        steps: (1.0, 5.0),
        open,
    };
    let value = clip.block.speed.map_or(100, percent);
    let face = |shown: i32| format!("{shown} %");
    match gauge.row(ui, (value, &face), typed)? {
        Gauged::Entered => Edit::speed(clip.scene, id, typed),
        Gauged::Dragged(percent) => {
            let speed = Ratio::new(i64::from(percent), 100).ok()?;
            Edit::speed(clip.scene, id, &shown_speed(speed))
        }
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::Ratio;

    use super::percent;

    #[test]
    fn a_speed_counts_in_whole_percent() -> Result<(), svarog_timeline::Error> {
        assert_eq!(percent(Ratio::new(1, 2)?), 50);
        assert_eq!(percent(Ratio::new(1, 3)?), 33);
        assert_eq!(percent(Ratio::new(2, 1)?), 200);
        Ok(())
    }
}
