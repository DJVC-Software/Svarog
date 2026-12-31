//! Le jour et la tranche horaire d'une publication, à Paris (SV-436),
//! comme Diffusion dit ses heures (`buffer/paris.rs`). Trois heures par
//! tranche : assez fin pour dire « vers 19 h », assez large pour que
//! chaque case de la grille ait des posts.

use crate::buffer::paris;

/// Les jours, du lundi au dimanche.
pub(crate) const DAYS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];
/// Les tranches horaires.
pub(crate) const BANDS: [&str; 8] = [
    "0–3 h",
    "3–6 h",
    "6–9 h",
    "9–12 h",
    "12–15 h",
    "15–18 h",
    "18–21 h",
    "21–24 h",
];

/// Le jour, depuis lundi, et la tranche de l'instant `at`, à Paris.
pub(crate) fn place(at: i64) -> (usize, usize) {
    let civil = paris::to_paris(at);
    // Jours depuis l'époque (Howard Hinnant), dont le premier est un jeudi.
    let year = civil.year - i64::from(civil.month <= 2);
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let month = (civil.month + 9) % 12;
    let doy = (153 * month + 2) / 5 + civil.day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let weekday = usize::try_from((days + 3).rem_euclid(7)).unwrap_or_default();
    let band = usize::try_from(civil.hour.clamp(0, 23) / 3).unwrap_or_default();
    (weekday, band)
}

/// L'heure ronde au milieu de la tranche `band` : « vers 19 h ».
pub(crate) fn around(band: usize) -> usize {
    band * 3 + 1
}
