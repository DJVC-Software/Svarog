//! Les lignes d'un export (SV-440) : ce qui dit de quel post il s'agit,
//! et ses statistiques détaillées.

use super::columns::{Column, column};
use super::reading::{dates, fold, number};
use crate::insight::watch::Watch;

/// Les lignes parcourues pour trouver celle des libellés : certains
/// exports mettent un titre ou une période au-dessus.
const HEADER_SEARCH: usize = 10;

/// Les colonnes d'un export : leur rang et ce qu'elles portent, et les
/// libellés qu'aucune ne nomme.
pub(super) struct Header {
    /// Le rang de la ligne des libellés.
    pub row: usize,
    pub columns: Vec<(usize, Column)>,
    pub ignored: Vec<String>,
    pub labels: Vec<String>,
}

/// Une ligne de l'export.
#[derive(Debug, Default)]
pub(super) struct Line {
    /// Son numéro dans le fichier, depuis 1, tel qu'un tableur le montre.
    pub number: usize,
    pub id: String,
    pub link: String,
    pub title: String,
    /// La date telle que l'export l'écrit, et les instants qu'elle peut
    /// dire.
    pub date: String,
    pub at: Vec<i64>,
    pub watch: Watch,
}

/// La ligne des libellés : parmi les premières, celle qui en nomme le plus.
pub(super) fn header(rows: &[Vec<String>]) -> Option<Header> {
    let (row, cells) =
        rows.iter()
            .take(HEADER_SEARCH)
            .enumerate()
            .max_by_key(|(rank, cells)| {
                let known = cells.iter().filter(|cell| column(cell).is_some()).count();
                (known, std::cmp::Reverse(*rank))
            })?;
    let mut columns = Vec::new();
    let mut ignored = Vec::new();
    for (rank, cell) in cells.iter().enumerate() {
        match column(cell) {
            Some(found) if !columns.iter().any(|(_, kept)| *kept == found) => {
                columns.push((rank, found));
            }
            _ if !cell.trim().is_empty() => ignored.push(cell.trim().to_owned()),
            _ => {}
        }
    }
    Some(Header {
        row,
        columns,
        ignored,
        labels: cells.clone(),
    })
}

/// Les lignes sous `header`, hors lignes de total.
pub(super) fn lines(rows: &[Vec<String>], header: &Header) -> Vec<Line> {
    rows.iter()
        .enumerate()
        .skip(header.row + 1)
        .map(|(rank, cells)| line(rank + 1, cells, header))
        .filter(|line| !total(line))
        .collect()
}

/// La ligne numéro `numbered` du fichier.
fn line(numbered: usize, cells: &[String], header: &Header) -> Line {
    let mut line = Line {
        number: numbered,
        ..Line::default()
    };
    for (rank, kind) in &header.columns {
        let cell = cells.get(*rank).map_or("", |cell| cell.trim());
        let value = number(cell);
        let watch = &mut line.watch;
        match kind {
            Column::Id => cell.clone_into(&mut line.id),
            Column::Link => cell.clone_into(&mut line.link),
            Column::Title => cell.clone_into(&mut line.title),
            Column::Published => {
                cell.clone_into(&mut line.date);
                line.at = dates(cell);
            }
            Column::Seconds => watch.seconds = value,
            Column::Percent => watch.percent = value,
            Column::Chose => watch.chose = value,
            Column::Skip => watch.skip = value,
            Column::Hold => watch.hold = value,
            Column::Completion => watch.completion = value,
            Column::Rewatch => watch.rewatch = value,
            Column::Followers => watch.followers = value,
            Column::Source(name) => {
                if let Some(value) = value {
                    watch.sources.push(((*name).to_owned(), value));
                }
            }
        }
    }
    line
}

/// Vrai pour la ligne des totaux que `YouTube` Studio met en tête : elle ne
/// dit aucun post.
fn total(line: &Line) -> bool {
    let said = |text: &str| matches!(fold(text).trim(), "total" | "totaux");
    said(&line.id) || (line.id.is_empty() && line.link.is_empty() && said(&line.title))
}
