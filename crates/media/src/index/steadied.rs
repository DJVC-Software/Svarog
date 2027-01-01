//! Les analyses de stabilisation qu'un index donne à lire (SV-522).
//!
//! **Un mécanisme, comme la présentation** (`presented.rs`) : l'index ne
//! sait ni ce qu'est une analyse ni où elle se range. Celui qui rend — le
//! serveur — la cherche dans le cache du projet et la nomme ici ; le
//! compilateur du rendu la lit par l'index qu'il reçoit déjà, ce qui la
//! fait voir à l'export, à la lecture et à l'aperçu d'un même geste.
//!
//! **Une chaîne, pas un chemin** : le fichier part dans le texte du
//! graphe de filtres, qui est de l'UTF-8. Un chemin qui ne s'y écrit pas
//! est refusé par l'appelant, avant d'arriver ici.

use svarog_timeline::MediaId;

use super::MediaIndex;

impl MediaIndex {
    /// Le même index, qui sait que l'analyse du média `id` sous la force
    /// `shakiness` est écrite en `transforms`.
    #[must_use]
    pub fn with_steadied(mut self, (id, shakiness): (MediaId, i32), transforms: String) -> Self {
        self.steadied.insert((id, shakiness), transforms);
        self
    }

    /// Le fichier de l'analyse du média `id` sous la force `shakiness`,
    /// si l'index en connaît une.
    #[must_use]
    pub fn steadied(&self, id: MediaId, shakiness: i32) -> Option<&str> {
        self.steadied.get(&(id, shakiness)).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::IdGen;

    use super::*;

    #[test]
    fn an_analysis_is_read_under_its_media_and_its_strength_only()
    -> Result<(), Box<dyn std::error::Error>> {
        let id: MediaId = IdGen::new().fresh()?;
        let index = MediaIndex::default().with_steadied((id, 5), "a.trf".to_owned());
        assert_eq!(index.steadied(id, 5), Some("a.trf"));
        assert_eq!(index.steadied(id, 6), None);
        Ok(())
    }

    #[test]
    fn an_analysis_is_not_written_with_the_index() -> Result<(), Box<dyn std::error::Error>> {
        let id: MediaId = IdGen::new().fresh()?;
        let index = MediaIndex::default().with_steadied((id, 5), "a.trf".to_owned());
        let read: MediaIndex = serde_json::from_str(&serde_json::to_string(&index)?)?;
        assert_eq!(read.steadied(id, 5), None);
        Ok(())
    }
}
