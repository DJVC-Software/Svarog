//! Un index **présenté ailleurs** : le même, mais dont certaines entrées
//! nomment un autre fichier que celui qu'on a importé (SV-287).
//!
//! C'est un mécanisme, et il ne sait pas à quoi il sert. Il ne dit ni ce
//! qu'est un aperçu, ni ce qu'est un proxy : il prend une décision déjà
//! prise, par entrée, et rend un index. Le crate qui appelle est celui
//! qui juge — [`MediaEntry::proxy_view`](crate::MediaEntry::proxy_view)
//! lui dit ce qu'un proxy offre, la règle de ce qu'il en fait lui
//! appartient.
//!
//! **Et l'index rendu se dit tel qu'il est.** Un index présenté ne se
//! distingue d'un vrai par aucun champ qu'un lecteur regarderait — seul
//! `path` bouge, l'empreinte reste celle de la source. Il porte donc
//! [`MediaIndex::is_presented`], que `render` interroge avant d'ouvrir
//! un rendu final : tenir un rendu livré à l'écart des proxys cesse
//! d'être une affaire de visibilité de module et de prose, et vaut pour
//! tout appelant.

use std::path::PathBuf;

use svarog_timeline::MediaId;

use super::{MediaEntry, MediaIndex};

impl MediaIndex {
    /// Le même index, chaque entrée dont `present` rend un chemin
    /// **présentée à cet endroit-là**.
    ///
    /// L'index rendu est parfaitement valide et **ment sur l'emplacement
    /// du média** : son `path` n'est plus le fichier importé, et
    /// l'empreinte de l'entrée ne le décrit plus. Il ne se sauvegarde
    /// pas, il ne remplace pas l'index d'un projet, et il n'a qu'un
    /// usage — donner un autre fichier à lire à ce qui ne lit qu'un
    /// chemin. L'appelant le garde le temps d'une lecture et le jette.
    ///
    /// Rien n'est vérifié de ce que `present` rend : ni que le fichier
    /// existe, ni qu'il a le contenu du média. Donner *le* fichier d'un
    /// média reste [`MediaIndex::relink`], qui en exige l'empreinte.
    ///
    /// Par identifiant, jamais par chemin : deux entrées peuvent porter
    /// le même chemin — un import relancé, un relink en cours —, et une
    /// substitution qui se retrouverait par rapprochement de chemins
    /// n'aurait pas d'unicité à opposer.
    ///
    /// L'index rendu porte [`MediaIndex::is_presented`] **dès qu'une
    /// entrée a bougé**, et pas avant : présenter zéro média rend
    /// l'index vrai, qu'aucun rendu n'a de raison de refuser.
    #[must_use]
    pub fn presented_by(
        &self,
        mut present: impl FnMut(MediaId, &MediaEntry) -> Option<PathBuf>,
    ) -> Self {
        let mut presented = self.clone();
        let mut moved = false;
        for (id, entry) in &mut presented.entries {
            if let Some(elsewhere) = present(*id, entry) {
                entry.path = elsewhere;
                // Ce qui présente une suite d'images est un fichier, son
                // proxy : il s'ouvre comme tel, sans cadence (SV-433).
                entry.info.sequence = None;
                moved = true;
            }
        }
        presented.presented |= moved;
        presented
    }

    /// Cet index nomme-t-il un fichier autre que celui d'un média ?
    ///
    /// Un rendu **final** lit les sources et rien d'autre : ce qu'il
    /// livre ne se rattrape pas, et un proxy 540p livré comme un rendu
    /// est la faute que SV-287 avait à ne pas rendre possible. La
    /// question se pose donc au type, une fois, plutôt qu'à chaque
    /// appelant.
    #[must_use]
    pub const fn is_presented(&self) -> bool {
        self.presented
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::IdGen;

    use super::super::tests::one_entry;
    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// L'index d'épreuve, doublé : `clip.mp4` sous le premier
    /// identifiant, `autre.mp4` sous le second.
    fn two_entries() -> Result<(MediaIndex, MediaId, MediaId), Box<dyn StdError>> {
        let (mut index, first) = one_entry()?;
        let mut ids = IdGen::new();
        let _: MediaId = ids.fresh()?;
        let second: MediaId = ids.fresh()?;
        let mut other = index.entry(first).ok_or("première entrée absente")?.clone();
        other.path = PathBuf::from("autre.mp4");
        index.entries.insert(second, other);
        Ok((index, first, second))
    }

    /// Le chemin de l'entrée `id`.
    fn path(index: &MediaIndex, id: MediaId) -> Option<PathBuf> {
        index.entry(id).map(|entry| entry.path.clone())
    }

    #[test]
    fn an_entry_presented_elsewhere_carries_that_path_and_the_others_do_not_move() -> TestResult {
        let (index, first, second) = two_entries()?;
        let presented =
            index.presented_by(|id, _| (id == first).then(|| PathBuf::from("ailleurs.mp4")));
        assert_eq!(path(&presented, first), Some(PathBuf::from("ailleurs.mp4")));
        assert_eq!(path(&presented, second), Some(PathBuf::from("autre.mp4")));
        // L'index d'origine n'a pas bougé : c'est une copie qui ment, pas
        // celui du projet.
        assert_eq!(path(&index, first), Some(PathBuf::from("clip.mp4")));
        Ok(())
    }

    #[test]
    fn presenting_nothing_gives_the_same_index() -> TestResult {
        let (index, _, _) = two_entries()?;
        assert_eq!(index.presented_by(|_, _| None), index);
        assert!(!index.presented_by(|_, _| None).is_presented());
        Ok(())
    }

    /// UN INDEX PRÉSENTÉ LE DIT, et le redit après une seconde passe qui
    /// ne bouge rien.
    ///
    /// C'est ce sur quoi `render` refuse un rendu final ; sans la
    /// seconde clause, présenter puis repasser à vide effacerait
    /// l'aveu, et l'index redeviendrait indiscernable d'un vrai.
    /// Mutations qui la font tomber : `presented.presented = moved`, ou
    /// ne poser le drapeau qu'à la construction.
    #[test]
    fn an_index_that_presents_a_media_elsewhere_says_so() -> TestResult {
        let (index, first, _) = two_entries()?;
        assert!(!index.is_presented(), "l'index importé ne présente rien");
        let presented =
            index.presented_by(|id, _| (id == first).then(|| PathBuf::from("ailleurs.mp4")));
        assert!(presented.is_presented());
        assert!(presented.presented_by(|_, _| None).is_presented());
        Ok(())
    }
}
