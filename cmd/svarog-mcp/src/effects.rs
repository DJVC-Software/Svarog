//! Les effets des extensions actives (SV-510), et leurs transitions
//! (SV-552), lus au démarrage dans le
//! dossier `extensions/` des données de Svarog, sous la confiance que
//! Réglages a donnée (`extensions.json`, ADR 0019) : la fenêtre et le
//! serveur résolvent les mêmes répertoires.
//!
//! **Le serveur lit, il ne lance rien.** Un effet est une chaîne de filtres
//! jugée (`svarog_render::EffectDef`) : aucun programme d'extension ne
//! tourne pour lui, et l'ADR 0019 reste vrai — le serveur ne lance jamais
//! d'extension. Une extension activée ou modifiée ensuite compte au
//! prochain démarrage du serveur ; la fenêtre en relance un à chaque
//! projet qu'elle ouvre.

use std::fs;
use std::path::Path;

use svarog_render::EffectBook;
use svarog_review::{Trust, scan};
use svarog_timeline::EffectToken;

/// Le dossier des extensions, dans le répertoire de données.
const DIR: &str = "extensions";
/// Le fichier de la confiance, dans le répertoire de données.
const TRUST: &str = "extensions.json";

/// Le livre des effets et des transitions (SV-552) des extensions actives
/// du répertoire `data` ; vide sans dossier, sans confiance, ou sans
/// extension qui en apporte.
pub fn book(data: &Path) -> EffectBook {
    // Absent ou illisible, le fichier ne fait confiance à rien
    // (`Trust::read`) : aucune extension n'est active.
    let trust = Trust::read(&fs::read(data.join(TRUST)).unwrap_or_default());
    let mut book = EffectBook::new();
    let (mut count, mut passages) = (0, 0);
    for found in scan(&data.join(DIR)) {
        let Ok(manifest) = &found.manifest else {
            continue;
        };
        let Ok(name) = EffectToken::new(&manifest.name) else {
            continue;
        };
        if !trust.active(&found) {
            continue;
        }
        count += manifest.effects.len();
        book.add(&name, manifest.effects.iter().cloned());
        passages += manifest.transitions.len();
        book.add_transitions(&name, manifest.transitions.iter().cloned());
    }
    tracing::info!(
        effects = count,
        transitions = passages,
        "effets et transitions des extensions actives"
    );
    book
}

#[cfg(test)]
mod tests;
