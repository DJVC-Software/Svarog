//! Les meilleurs créneaux (SV-436) : la grille jour × tranche horaire de
//! la performance relative médiane, par réseau, avec le nombre de posts
//! de chaque case. Une case se lit seule : c'est le constat du facteur
//! « Créneau » qui dit si elle tient.

use super::clock::{BANDS, DAYS, place};
use super::sample::Sample;
use super::stats::median;

/// Une case de la grille.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Cell {
    /// La performance relative médiane de ses posts.
    pub relative: Option<f64>,
    pub posts: usize,
}

/// La grille d'un réseau, ou de tous quand `network` est vide.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Grid {
    pub network: Option<String>,
    /// Sept jours, du lundi au dimanche, de huit tranches.
    pub cells: [[Cell; BANDS.len()]; DAYS.len()],
}

/// La grille des posts de `samples` publiés sur `network`, ou sur tous.
pub(crate) fn grid(samples: &[Sample], network: Option<&str>) -> Grid {
    let mut values: Vec<Vec<Vec<f64>>> = vec![vec![Vec::new(); BANDS.len()]; DAYS.len()];
    let inside = samples
        .iter()
        .filter(|sample| network.is_none_or(|network| sample.network == network));
    for sample in inside {
        let Some(relative) = sample.relative else {
            continue;
        };
        let (day, band) = place(sample.at);
        if let Some(cell) = values.get_mut(day).and_then(|row| row.get_mut(band)) {
            cell.push(relative);
        }
    }
    let mut cells = [[Cell::default(); BANDS.len()]; DAYS.len()];
    for (row, found) in cells.iter_mut().zip(&values) {
        for (cell, found) in row.iter_mut().zip(found) {
            *cell = Cell {
                relative: median(found),
                posts: found.len(),
            };
        }
    }
    Grid {
        network: network.map(str::to_owned),
        cells,
    }
}
