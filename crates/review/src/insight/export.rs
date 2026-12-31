//! Les exports CSV des réseaux (SV-440) : `YouTube` Studio, `TikTok` et
//! `Instagram` disent de chaque post ce que Buffer ne dit pas (`watch.rs`).
//! Un export se lit ici sans disque ni réseau : ses octets entrent, ses
//! lignes reliées aux posts connus et celles sans post en sortent.
//!
//! La courbe de rétention d'un post (SV-464), que l'utilisateur donne
//! pour ce post, se lit de même (`curve.rs`).
//!
//! Les formats et leurs libellés sont décrits dans
//! `docs/analyse/exports-reseaux.md`.

mod columns;
mod curve;
mod lines;
mod matching;
mod reading;
mod table;
mod tells;

use thiserror::Error;

use super::watch::Watch;
use columns::Column;
pub(crate) use curve::curve;
use lines::{Header, Line, header, lines};
use matching::Found;
pub(crate) use matching::Known;

/// Pourquoi un fichier n'a rien donné.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum Refusal {
    #[error("le fichier est vide")]
    Empty,
    #[error("aucune colonne ne dit de quel post il s'agit (lien, identifiant, ou date et titre)")]
    NoPost,
    #[error("aucune colonne de statistiques détaillées (durée vue, pourcentage vu…)")]
    NoSignal,
}

/// Une ligne qu'aucun post connu n'a reprise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stray {
    /// Son numéro dans le fichier, depuis 1.
    pub line: usize,
    /// Ce qui la nomme : son titre, sinon son lien, sinon son identifiant.
    pub name: String,
    pub date: String,
    /// Vrai si plusieurs posts lui allaient : le doute ne relie pas.
    pub several: bool,
}

/// Ce qu'un export a donné.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Imported {
    /// Le réseau reconnu, tel que Buffer le nomme.
    pub network: Option<&'static str>,
    /// Les lignes de posts lues.
    pub rows: usize,
    /// Les statistiques de chaque post relié, par sa clé.
    pub matched: Vec<(String, Watch)>,
    pub strays: Vec<Stray>,
    /// Les libellés des colonnes ignorées.
    pub ignored: Vec<String>,
}

/// Ce que l'export `bytes` dit des posts `known`.
///
/// # Errors
///
/// Un [`Refusal`] si le fichier est vide, ne dit de quel post il s'agit,
/// ou ne porte aucune statistique détaillée.
pub(crate) fn import(bytes: &[u8], known: &[Known<'_>]) -> Result<Imported, Refusal> {
    let rows = table::rows(&table::decode(bytes));
    let header = header(&rows).ok_or(Refusal::Empty)?;
    judge(&header)?;
    let lines = lines(&rows, &header);
    let addresses: Vec<&str> = lines.iter().map(|line| line.link.as_str()).collect();
    let network = tells::network(&header.labels, &addresses);
    let mut imported = Imported {
        network,
        rows: lines.len(),
        ignored: header.ignored.clone(),
        ..Imported::default()
    };
    for line in lines {
        match matching::find(&line, known, network) {
            Found::Post(key) => imported.matched.push((key.to_owned(), line.watch)),
            found => imported.strays.push(stray(line, found == Found::Several)),
        }
    }
    Ok(imported)
}

/// Rien si les colonnes de `header` disent de quel post il s'agit et en
/// donnent au moins une statistique détaillée.
fn judge(header: &Header) -> Result<(), Refusal> {
    let has = |test: fn(&Column) -> bool| header.columns.iter().any(|(_, c)| test(c));
    let named = has(|c| matches!(c, Column::Id | Column::Link))
        || (has(|c| *c == Column::Published) && has(|c| *c == Column::Title));
    if !named {
        return Err(Refusal::NoPost);
    }
    let signal = |c: &Column| {
        !matches!(
            c,
            Column::Id | Column::Link | Column::Title | Column::Published
        )
    };
    if !has(signal) {
        return Err(Refusal::NoSignal);
    }
    Ok(())
}

/// La ligne sans post, telle que l'écran la liste.
fn stray(line: Line, several: bool) -> Stray {
    let name = [line.title, line.link, line.id]
        .into_iter()
        .find(|name| !name.is_empty())
        .unwrap_or_default();
    Stray {
        line: line.number,
        name,
        date: line.date,
        several,
    }
}
