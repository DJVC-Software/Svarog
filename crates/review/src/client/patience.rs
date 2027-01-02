//! Ce que la fenêtre attend la réponse d'un appel du modèle avant de tenir
//! le serveur pour perdu (`client.rs`) : le délai de l'attache, sauf pour
//! une image, le lancement d'un export et l'import d'un dépôt, qui durent
//! ce que le serveur y fait.
//!
//! **Une image, le lancement d'un export ou d'une lecture** : le premier
//! rendu peut sonder les encodeurs matériels plusieurs secondes sur le
//! serveur (`preview`, SV-149 ; `render_start`, SV-352 ; `preview` op
//! `play`, SV-366) ; aucun n'écrit le projet.
//!
//! **Un import dure ce que le serveur s'accorde, fichier par fichier.**
//! Chaque `media_import` sonde le fichier, en tire une vignette et, au-delà
//! de 1080 lignes, un proxy qu'il encode en bloquant, aussi longtemps que
//! la source le demande (`crates/media/src/service.rs`). Le délai de
//! l'attache, fait pour une lecture, ne le couvre pas : quelques rushes 4K,
//! ou quelques dizaines de fichiers, le passeraient, et la fenêtre tiendrait
//! pour perdu, pour de bon, un serveur qui encode, l'enfant arrêté au
//! milieu de l'import, avant `project_save`. Chaque fichier qui part ajoute
//! donc au délai de l'attache, qui borne l'ouverture, la sauvegarde, la
//! relecture et la fermeture, ce que le serveur s'accorde pour un import :
//! au-delà, il a tué le processus en vol et refusé l'import, et un serveur
//! qui n'a toujours pas répondu ne répond plus.

use std::time::Duration;

use crate::domain::{Call, Dropped};

/// Ce qu'une image, le lancement d'un export ou d'une lecture attend au
/// moins avant que le serveur ne soit tenu pour perdu. Le premier appel qui bâtit le moteur de rendu sonde les
/// encodeurs matériels, jusqu'à cinq secondes par candidat : sur un poste
/// chargé, la sonde seule a dépassé dix secondes (Écarts de SV-149, dont
/// les bancs attendent une minute pour la même raison).
const FRAME: Duration = Duration::from_secs(60);

/// Ce que le contrôle du mix attend (SV-450) : la sonde du poste comme
/// pour une image, puis le rendu du son du montage et sa mesure, qui
/// croissent avec sa durée.
const MIX: Duration = Duration::from_secs(180);

/// Ce que `svarog-mcp` s'accorde pour un `media_import` : les délais des
/// processus qu'il y lance l'un après l'autre, la sonde, 30 s, le proxy,
/// 120 s, et la vignette, 60 s (`cmd/svarog-mcp/src/project.rs`).
const IMPORT: Duration = Duration::from_secs(30 + 120 + 60);

/// Ce que la fenêtre attend la réponse de `call`, l'attache accordant
/// `attach` à tout appel.
pub(super) fn of(call: &Call, attach: Duration) -> Duration {
    match call {
        Call::Frame(..)
        | Call::Glance(_)
        | Call::Hush(_)
        | Call::Export(_)
        | Call::Play(..)
        | Call::Still(..) => attach.max(FRAME),
        Call::Import(files) => attach.saturating_add(importing(files)),
        Call::Check(..) => attach.max(MIX),
        _ => attach,
    }
}

/// Ce que les imports de `files` ajoutent au délai de l'attache : [`IMPORT`]
/// par fichier qui part au serveur.
fn importing(files: &[Dropped]) -> Duration {
    let sent = files.iter().filter(|file| file.path.is_ok()).count();
    IMPORT.saturating_mul(u32::try_from(sent).unwrap_or(u32::MAX))
}
