//! Les préréglages de titre gardés (SV-473) : un style qu'un fournisseur a
//! écrit et que l'on a gardé, proposé ensuite dans le panneau « Textes »
//! de tout projet. Ils se gardent dans `prereglages.json`, à côté des
//! exemples des chaînes ; un préréglage relu passe de nouveau par les
//! limites du rendu, pour qu'un fichier corrigé à la main ne les
//! contourne pas.

use std::fs;
use std::io;
use std::path::PathBuf;

use super::style;
use crate::domain::Styling;

/// Le fichier des préréglages, dans le dossier de l'écriture.
const FILE: &str = "prereglages.json";

/// Les préréglages gardés sous un dossier.
#[derive(Clone, Debug)]
pub(crate) struct Presets {
    path: PathBuf,
}

impl Presets {
    /// Ceux du dossier `dir`.
    pub(crate) fn new(dir: &std::path::Path) -> Self {
        Self {
            path: dir.join(FILE),
        }
    }

    /// Les préréglages relus ; ceux qui sortent des limites sont laissés.
    pub(crate) fn read(&self) -> Vec<Styling> {
        let bytes = fs::read(&self.path).unwrap_or_default();
        let kept: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap_or_default();
        kept.iter()
            .filter_map(|value| serde_json::from_value::<Styling>(value.clone()).ok())
            .filter(|styling| style::recheck(styling).is_ok())
            .collect()
    }

    /// `styling` ajouté aux préréglages, ou remplaçant celui de son nom.
    pub(crate) fn keep(&self, styling: &Styling) -> io::Result<Vec<Styling>> {
        let mut kept = self.read();
        kept.retain(|other| other.name != styling.name);
        kept.push(styling.clone());
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let partial = self.path.with_extension("json.partial");
        fs::write(&partial, serde_json::to_vec_pretty(&kept)?)?;
        fs::rename(&partial, &self.path)?;
        Ok(kept)
    }
}
