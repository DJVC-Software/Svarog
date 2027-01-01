//! Les fichiers d'entrée d'une recette, gardés relatifs au dossier du
//! projet quand ils sont dessous (SV-518).
//!
//! **Un projet déplacé garde ses clés.** La clé de cache hache la
//! recette, chemins compris (`recipe.rs`) : un CSV rangé à côté du projet
//! et écrit en absolu changerait la clé du média dès que le dossier du
//! projet change de nom, et tout se régénérerait. Écrit relatif, il suit
//! le projet, comme les chemins des médias que le fichier de projet
//! écrit relatifs (ADR 0005, « Les chemins »).
//!
//! **La recette garde la forme écrite, le générateur reçoit l'absolue.**
//! La clé hache le texte relatif et lit le fichier résolu ; le générateur,
//! lancé depuis le dossier de son extension, reçoit le chemin résolu.
//! Comme pour les médias, le relatif s'écrit avec `/` quel que soit l'OS,
//! et seulement pour un fichier sous le dossier : un `..` dépendrait de
//! ce que le disque a entre les deux, et la forme reste alors absolue.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::param::ParamKind;
use super::recipe::Recipe;
use super::spec::GeneratorSpec;

impl Recipe {
    /// Cette recette, chaque fichier d'entrée sous `dir`, le dossier du
    /// projet, écrit relatif à lui.
    #[must_use]
    pub fn anchored(&self, spec: &GeneratorSpec, dir: &Path) -> Self {
        self.with_files(spec, |text| {
            let relative = Path::new(text).strip_prefix(dir).ok()?;
            let parts: Option<Vec<&str>> = relative
                .components()
                .map(|part| match part {
                    Component::Normal(name) => name.to_str(),
                    _ => None,
                })
                .collect();
            parts
                .filter(|parts| !parts.is_empty())
                .map(|parts| parts.join("/"))
        })
    }

    /// Cette recette, chaque fichier d'entrée relatif résolu contre `dir`,
    /// le dossier du projet : ce que le générateur reçoit.
    #[must_use]
    pub fn resolved(&self, spec: &GeneratorSpec, dir: &Path) -> Self {
        self.with_files(spec, |text| {
            let path = Path::new(text);
            (!path.is_absolute()).then(|| resolve(text, dir).to_string_lossy().into_owned())
        })
    }

    /// Cette recette, la valeur de chaque paramètre `file` récrite par
    /// `rewrite` quand il rend une autre forme.
    fn with_files(&self, spec: &GeneratorSpec, rewrite: impl Fn(&str) -> Option<String>) -> Self {
        let mut recipe = self.clone();
        for param in &spec.params {
            if !matches!(param.kind, ParamKind::File { .. }) {
                continue;
            }
            let value = recipe.values.get_mut(&param.name);
            if let Some(value) = value
                && let Some(written) = value.as_str().and_then(&rewrite)
            {
                *value = Value::String(written);
            }
        }
        recipe
    }
}

/// Le fichier que `text`, valeur d'un paramètre `file`, désigne pour un
/// projet rangé dans `dir`.
///
/// Le relatif est rejoint nom par nom, pas collé tel quel : écrit avec
/// `/` pour se relire partout, il rendrait sous Windows un chemin aux
/// deux séparateurs, `C:\projet\donnees/prix.csv`, autre texte que celui
/// que l'utilisateur a choisi et que le générateur reçoit (SV-524).
pub(super) fn resolve(text: &str, dir: &Path) -> PathBuf {
    let path = Path::new(text);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    let mut resolved = dir.to_path_buf();
    resolved.extend(path.components());
    resolved
}

/// Vrai si le chemin relatif `path` reste sous le dossier où on le
/// résout : rien que des noms, ni racine, ni lecteur, ni `..`.
pub(super) fn stays_inside(path: &Path) -> bool {
    path.components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
        && path.components().next().is_some()
}
