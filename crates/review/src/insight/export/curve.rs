//! La courbe de rétention d'un post (SV-464) : un fichier temps → part
//! restée, que l'utilisateur donne pour un post. Aucun réseau ne l'exporte
//! en fichier depuis son interface (`docs/analyse/exports-reseaux.md`) ;
//! deux API qui la donnent (`YouTube` Analytics, la Business API de
//! `TikTok`) s'enregistrent en CSV avec les noms de leurs champs, que la
//! lecture reconnaît.
//!
//! La lecture est celle des exports (encodage, séparateur, nombres,
//! libellés repliés) ; la courbe rendue a un point par seconde, depuis 0,
//! interpolé entre ceux du fichier.

use thiserror::Error;

use super::columns::folded;
use super::reading::number;
use super::table;

/// Les libellés repliés d'une colonne de temps en secondes.
const SECONDS: [&str; 14] = [
    "seconde",
    "secondes",
    "second",
    "seconds",
    "temps",
    "time",
    "instant",
    "moment",
    "timestamp",
    "position",
    "video position",
    "position dans la video",
    "elapsed time",
    "temps ecoule",
];
/// Les libellés repliés d'une colonne de temps en part de la durée :
/// `elapsedVideoTimeRatio` de l'API `YouTube` Analytics.
const RATIOS: [&str; 3] = [
    "elapsedvideotimeratio",
    "elapsed video time ratio",
    "part de la duree",
];
/// Les libellés repliés d'une colonne de part restée.
const HELD: [&str; 16] = [
    "audiencewatchratio",
    "audience watch ratio",
    "restants",
    "restant",
    "spectateurs restants",
    "part restante",
    "encore la",
    "retention",
    "retention d audience",
    "audience retention",
    "absolute audience retention",
    "percentage",
    "pourcentage",
    "remaining",
    "viewers remaining",
    "still watching",
];
/// Les lignes parcourues pour trouver celle des libellés.
const HEADER_SEARCH: usize = 10;
/// La courbe la plus courte qui se lit.
const SHORTEST: f64 = 5.0;
/// Au-delà, une part est écrite en pourcentage, pas en fraction : même un
/// revisionnage ne fait pas une fois et demie les spectateurs du début.
const FRACTION: f64 = 1.5;

/// Pourquoi un fichier n'a pas donné de courbe.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum CurveRefusal {
    #[error("le fichier est vide")]
    Empty,
    #[error(
        "aucune ligne ne nomme le temps et la part restée : écris par exemple « seconde » et « restants (%) » en tête des deux colonnes"
    )]
    NoColumns,
    #[error(
        "la courbe est en part de la durée, et la durée de cette vidéo n'est pas connue : donne le temps en secondes"
    )]
    NoLength,
    #[error("la courbe couvre moins de 5 secondes")]
    TooShort,
}

/// Comment une colonne de temps compte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clock {
    Seconds,
    /// En part de la durée, de 0 à 1 ; en pourcentage si l'en-tête porte %.
    Ratio,
    Percent,
}

/// Les colonnes de la courbe : le rang de la ligne des libellés, celui du
/// temps et comment il compte, celui de la part restée.
struct Columns {
    row: usize,
    time: (usize, Clock),
    held: usize,
}

/// La courbe que porte `bytes`, un point par seconde depuis 0 ; `length`
/// est la durée de la vidéo, en secondes, quand elle est connue.
///
/// # Errors
///
/// Un [`CurveRefusal`] si le fichier est vide, ne nomme pas ses colonnes,
/// compte en part d'une durée inconnue, ou couvre moins de 5 s.
pub(crate) fn curve(bytes: &[u8], length: Option<f64>) -> Result<Vec<f64>, CurveRefusal> {
    let rows = table::rows(&table::decode(bytes));
    if rows.is_empty() {
        return Err(CurveRefusal::Empty);
    }
    let columns = columns(&rows).ok_or(CurveRefusal::NoColumns)?;
    let raw: Vec<(f64, f64)> = (rows.iter().skip(columns.row + 1))
        .filter_map(|cells| {
            let time = number(cells.get(columns.time.0)?)?;
            let held = number(cells.get(columns.held)?)?;
            Some((time, held))
        })
        .collect();
    let points = scaled(&raw, columns.time.1, length)?;
    let last = points.last().map_or(0.0, |(time, _)| *time);
    if points.len() < 2 || last < SHORTEST {
        return Err(CurveRefusal::TooShort);
    }
    Ok(resampled(&points, last))
}

/// La ligne des libellés : la première qui nomme un temps et une part.
fn columns(rows: &[Vec<String>]) -> Option<Columns> {
    rows.iter()
        .take(HEADER_SEARCH)
        .enumerate()
        .find_map(|(row, cells)| {
            let time = cells.iter().enumerate().find_map(|(rank, cell)| {
                let label = folded(cell);
                let clock = if RATIOS.contains(&label.as_str()) {
                    Clock::Ratio
                } else if SECONDS.contains(&label.as_str()) && cell.contains('%') {
                    Clock::Percent
                } else if SECONDS.contains(&label.as_str()) {
                    Clock::Seconds
                } else {
                    return None;
                };
                Some((rank, clock))
            })?;
            let held = (cells.iter()).position(|cell| HELD.contains(&folded(cell).as_str()))?;
            Some(Columns { row, time, held })
        })
}

/// Les points de `raw` en secondes et en fraction, dans l'ordre du temps.
fn scaled(
    raw: &[(f64, f64)],
    clock: Clock,
    length: Option<f64>,
) -> Result<Vec<(f64, f64)>, CurveRefusal> {
    let top = raw.iter().map(|(_, held)| *held).fold(0.0, f64::max);
    let held = if top > FRACTION { 0.01 } else { 1.0 };
    let longest = raw.iter().map(|(time, _)| *time).fold(0.0, f64::max);
    let time = match clock {
        Clock::Seconds => 1.0,
        Clock::Ratio if longest > FRACTION => length.ok_or(CurveRefusal::NoLength)? / 100.0,
        Clock::Percent => length.ok_or(CurveRefusal::NoLength)? / 100.0,
        Clock::Ratio => length.ok_or(CurveRefusal::NoLength)?,
    };
    let mut points: Vec<(f64, f64)> = (raw.iter())
        .map(|(at, share)| (at * time, share * held))
        .filter(|(at, share)| *at >= 0.0 && *share >= 0.0)
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points.dedup_by(|a, b| a.0.total_cmp(&b.0).is_eq());
    Ok(points)
}

/// Un point par seconde de 0 à `last`, interpolé entre ceux de `points` ;
/// avant le premier, sa valeur.
fn resampled(points: &[(f64, f64)], last: f64) -> Vec<f64> {
    let mut seconds = Vec::new();
    let mut second = 0.0;
    while second <= last {
        let after = points.iter().position(|(time, _)| *time >= second);
        let share = match after {
            Some(0) => points.first().map_or(0.0, |(_, share)| *share),
            None => points.last().map_or(0.0, |(_, share)| *share),
            Some(rank) => {
                let ((t0, s0), (t1, s1)) = (points[rank - 1], points[rank]);
                s0 + (s1 - s0) * (second - t0) / (t1 - t0)
            }
        };
        seconds.push(share);
        second += 1.0;
    }
    seconds
}
