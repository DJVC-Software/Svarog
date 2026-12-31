//! Le marquage synthétique d'un média, lu à côté de lui (SV-474) : un
//! rendu 3D, une image générée ne se reconnaissent pas à leur nom, et le
//! contrôle `ai_label` ne voyait que les voix de `speech_synthesize`.
//!
//! **Deux places, une seule règle** : un fichier JSON qui porte
//! `"synthetic": true`, à côté du média (`N1.wav` → `N1.json`) ou à côté
//! de l'un de ses dossiers (`plans/p1/` → `plans/p1.json`, `plans/` →
//! `plans.json`), ce qui marque tout ce que le dossier contient : une
//! suite d'images Blender se marque par son dossier.
//!
//! **Sous les racines seulement** : la remontée s'arrête au premier
//! fichier qu'aucune racine ne contient, comme tout chemin que le serveur
//! lit (`tools/paths.rs`). Un fichier illisible, trop gros ou qui ne dit
//! pas `true` ne marque rien : c'est un conseil, pas un refus.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::roots::Roots;

/// Le plus gros fichier de marquage relu : un objet de quelques champs.
const MOST_BYTES: u64 = 64 * 1024;

/// Vrai si le média en `path` est marqué synthétique, par son propre
/// fichier ou par celui de l'un de ses dossiers, sous `roots`.
pub(super) fn synthetic(path: &Path, roots: &Roots) -> bool {
    let own = path.with_extension("json");
    let folders = path
        .ancestors()
        .skip(1)
        .filter(|folder| folder.file_name().is_some())
        .map(|folder| folder.with_added_extension("json"));
    std::iter::once(own)
        .chain(folders)
        .take_while(|marking| roots.admits(marking))
        .any(|marking| says_synthetic(&marking))
}

/// Vrai si le fichier `marking` est un objet JSON qui porte
/// `"synthetic": true`.
fn says_synthetic(marking: &Path) -> bool {
    let small = fs::metadata(marking).is_ok_and(|meta| meta.is_file() && meta.len() <= MOST_BYTES);
    if !small {
        return false;
    }
    fs::read_to_string(marking)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|value| value["synthetic"] == Value::Bool(true))
}

#[cfg(test)]
mod tests;
