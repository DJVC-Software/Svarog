//! L'identité du média qu'un clip joue : ce que le fichier en dit, et ce que
//! l'index de l'appelant en dit.
//!
//! Un clip du montage porte un [`MediaId`], jamais un chemin
//! (`svarog_timeline::Clip`), et l'index qui donne un sens à cet identifiant
//! **ne traverse pas l'OTIO** (SV-117, obstacle 1). Un fichier OTIO nomme donc
//! deux choses distinctes, et ce module tranche entre elles :
//!
//! - `target_url`, **où** le média était : du texte venu d'ailleurs, que
//!   `url.rs` juge et que [`PathGuard`] borne avant que le port ne le voie ;
//! - `metadata.svarog.media`, **quelle** identité le montage lui donnait :
//!   présent dans nos fichiers seulement, et préservé verbatim par la
//!   bibliothèque de référence (obstacle 5).
//!
//! **L'URL gouverne, l'identité écrite est celle de dernier recours.** Le port
//! est seul à savoir ce que l'index de l'appelant porte : lui seul peut dire
//! que le fichier d'un chemin est, par son empreinte, le média que cet index
//! connaît déjà. Prendre l'identité écrite d'abord ferait jouer au clip une
//! entrée dont rien n'a vérifié que c'est bien ce fichier-là. Et quand le port
//! résout **autrement** que ce que la métadonnée nomme, le clip joue ce qui
//! est là et le rapport nomme l'identité perdue : c'est le cas d'une source
//! remplacée depuis l'export.
//!
//! **Quand le port ne résout rien, le clip garde l'identité écrite** — un
//! média que l'index porte peut-être encore, et que le chargement d'un projet
//! sait retrouver (`io/relink.rs`). Sans identité écrite, le clip n'a pas de
//! média : un fichier étranger dont la source est introuvable ne donne rien à
//! jouer, et l'inventer donnerait un montage qui ne sort pas.
//!
//! **L'import n'écrit pas dans l'index.** Il n'en a pas un, il ne tient pas le
//! générateur d'identifiants du projet, et il n'est pas atomique : la moitié
//! d'un fichier peut être lue et le reste refusé. C'est le port qui écrit, ou
//! qui refuse d'écrire ([`Unresolved::IndexClosed`]), et un refus d'écrire est
//! traité comme un média absent — même entrée de rapport, sans raison.
//!
//! **Aucune URL n'est résolue deux fois**, et chaque place perd son média :
//! trois clips sur une même source demandent un seul appel au port et donnent
//! trois entrées de rapport, parce qu'une entrée pour trois clips ne dirait pas
//! lesquels sont muets.
//!
//! **Les bornes de l'appelant se jugent avant la descente, en un passage**
//! ([`bounded`]), et ce module ne les revoit plus ensuite.
//!
//! Mesuré (obstacle 3) : `to_otio(fixtures::multitrack())` écrit **trois**
//! `MissingReference.1` — ses trois clips-média — et **deux**
//! `GeneratorReference.1` — ses deux calques texte —, sans un seul `target_url`.
//! Son aller-retour ne demande donc **rien** au port, et ses clips reviennent
//! par la seule identité écrite.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};
use svarog_timeline::MediaId;

use super::dropped::Dropped;
use super::url;
use crate::error::Error;
use crate::port::{MediaResolver, PathGuard};

/// Le champ par lequel les trois schémas de référence nomment où un média
/// était.
const URL: &str = "target_url";

/// Ce qu'un clip dit du média qu'il joue : où il était, et quelle identité il
/// avait.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wanted<'a> {
    /// `target_url` de la référence, quand elle en nomme un.
    pub(super) url: Option<&'a str>,
    /// `metadata.svarog.media`, quand le fichier vient de ce logiciel.
    pub(super) named: Option<MediaId>,
}

/// Les médias d'un import : où le fichier a été lu, le port, et ce que chaque
/// URL a déjà donné.
pub(super) struct Medias<'a> {
    /// Le répertoire du fichier OTIO, contre lequel une URL relative se lit.
    otio_dir: &'a Path,
    /// Le port de résolution, emprunté le temps de l'import.
    resolver: &'a mut dyn MediaResolver,
    /// Ce que chaque URL déjà vue a donné, échec compris : le port n'est
    /// appelé qu'une fois par URL.
    seen: BTreeMap<String, Option<MediaId>>,
}

impl<'a> Medias<'a> {
    /// Les médias d'un fichier lu dans `otio_dir`, résolus par `resolver`.
    ///
    /// Les bornes de l'appelant ont déjà été opposées au texte entier
    /// ([`bounded`]) : aucun chemin qui arrive ici n'est hors d'elles.
    pub(super) fn new(otio_dir: &'a Path, resolver: &'a mut dyn MediaResolver) -> Self {
        Self {
            otio_dir,
            resolver,
            seen: BTreeMap::new(),
        }
    }

    /// L'identité du média que le clip lu à `at` joue, ou `None` s'il n'y en a
    /// aucune.
    pub(super) fn identity(
        &mut self,
        wanted: Wanted<'_>,
        at: &str,
        dropped: &mut Vec<Dropped>,
    ) -> Option<MediaId> {
        // Aucune URL : le fichier ne dit pas où le média était — nos
        // `MissingReference.1`. Le port n'a rien à résoudre, et ne doit pas être
        // appelé pour autant.
        let resolved = wanted.url.and_then(|url| self.resolve(url, at, dropped));
        let Some(found) = resolved else {
            // Rien de résolu : le clip garde l'identité que le fichier nommait.
            return wanted.named;
        };
        // L'URL désigne un autre média que celui que le montage jouait : le
        // clip joue ce qui est là, et l'identité d'origine est perdue.
        if let Some(named) = wanted.named.filter(|named| *named != found) {
            dropped.push(Dropped::identity(at, named));
        }
        Some(found)
    }

    /// L'identité que le port donne à `url`, mémoïsée, et l'entrée de rapport
    /// que chaque place non résolue mérite.
    fn resolve(&mut self, url: &str, at: &str, dropped: &mut Vec<Dropped>) -> Option<MediaId> {
        let found = match self.seen.get(url) {
            Some(&known) => known,
            None => self.look_and_remember(url),
        };
        if found.is_none() {
            dropped.push(Dropped::media(at, url));
        }
        found
    }

    /// Ce que le port répond d'une `url` jamais vue, retenu pour les places
    /// suivantes — l'échec compris, sans quoi trois clips sur une source
    /// absente feraient trois sondes.
    fn look_and_remember(&mut self, url: &str) -> Option<MediaId> {
        let found = self.first_look(url);
        self.seen.insert(url.to_owned(), found);
        found
    }

    /// Ce que le port répond de `url`, la première fois qu'elle est vue.
    fn first_look(&mut self, url: &str) -> Option<MediaId> {
        // Une machine distante, un chemin qui remonte d'un répertoire, des
        // octets hors UTF-8 : aucun fichier local, et le port n'est pas appelé —
        // c'est ce qui rend l'import jouable sans réseau.
        let path = url::local(url, self.otio_dir)?;
        // Le refus du port est perdu exprès : absent, illisible, autre contenu
        // ou index fermé donnent la même entrée de rapport, sans quoi un texte
        // OTIO deviendrait un oracle d'existence (`crate::Unresolved`).
        self.resolver.resolve(&path).ok()
    }
}

/// Refuse tout `target_url` de `document` dont le chemin local sort de ce que
/// l'appelant autorise, **en un passage et avant toute descente**.
///
/// La forme frontière de la règle qu'`io/load.rs` applique à l'index d'un
/// projet, et elle est ici pour deux raisons. Un chemin hors borne ne doit pas
/// même dire s'il existe : le port ne le voit jamais. Et le refus ne doit pas
/// tomber au milieu d'une descente qui a déjà fait résoudre les URL
/// précédentes : `from_otio` n'est pas atomique sur l'index de l'appelant
/// (SV-334), et ce qui est derrière le port a pu y écrire.
///
/// Le passage voit **tout** `target_url` du texte, y compris celui d'un objet
/// que la lecture ne portera pas : le fichier le nomme, et l'appelant a dit que
/// ce chemin n'est pas le sien. `io/load.rs` juge de même l'index entier.
///
/// # Errors
///
/// [`Error::MediaOutsideBounds`] au premier chemin que `bounds` refuse.
pub(super) fn bounded(
    document: &Value,
    otio_dir: &Path,
    bounds: &dyn PathGuard,
) -> Result<(), Error> {
    match document {
        Value::Object(fields) => named(fields, otio_dir, bounds),
        Value::Array(items) => items
            .iter()
            .try_for_each(|item| bounded(item, otio_dir, bounds)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => Ok(()),
    }
}

/// L'URL que cet objet nomme, puis celles de tout ce qu'il contient.
fn named(
    fields: &Map<String, Value>,
    otio_dir: &Path,
    bounds: &dyn PathGuard,
) -> Result<(), Error> {
    if let Some(url) = fields.get(URL).and_then(Value::as_str)
        && let Some(path) = url::local(url, otio_dir)
        && !bounds.allows(&path)
    {
        return Err(Error::MediaOutsideBounds);
    }
    for child in fields.values() {
        bounded(child, otio_dir, bounds)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
