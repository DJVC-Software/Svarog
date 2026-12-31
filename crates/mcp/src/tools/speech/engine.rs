//! Ce qui se joue hors de l'exécuteur : le tour de parole, le moteur, et
//! le rangement de ce qu'il rend.
//!
//! **L'ordre sous le tour porte la règle « jamais deux fois la même
//! phrase ».** Le fichier rangé se cherche *après* avoir pris le tour : un
//! second appel identique, arrivé pendant que le premier synthétisait,
//! attend son tour puis trouve le fichier du premier. Le chercher avant,
//! hors du tour, laisserait les deux voir le dossier vide et payer chacun.
//! Le tour est celui du processus : deux serveurs sur un même `voix/` —
//! deux projets d'un même dossier — peuvent encore payer chacun la même
//! phrase au même instant (écart consigné, SV-148).
//!
//! **Le moteur ne naît qu'après.** Une phrase rangée se reprend sans faire
//! tourner la fabrique : ni clé ni réseau ne sont demandés pour relire ce
//! qui est déjà payé.
//!
//! **Les racines se rejugent avant chaque écriture.** L'outil a jugé
//! `voix/` avant d'attendre le tour ; l'attente peut durer une autre
//! synthèse entière, et la synthèse des secondes. Un `voix/` remplacé par
//! un lien pendant ce temps enverrait l'écriture hors des racines : le
//! dossier est donc rejugé juste avant d'être préparé, et juste avant que
//! le rendu n'y soit rangé. Une phrase reprise n'écrit rien ici : l'outil
//! la juge au chemin exact avant de l'importer.
//!
//! **Une synthèse n'est ni interrompue ni suivie** — écart à l'ADR 0007
//! (« Annulation et opérations longues »), consigné dans SV-148. Le port
//! est synchrone et n'annonce aucun avancement ; un appel que le client
//! annule voit son futur abandonné, mais le fil de la réserve bloquante va
//! au bout : la phrase payée est rangée sous son nom, entière, et le
//! prochain appel la reprend sans la repayer.

use std::io;
use std::path::{Path, PathBuf};

use svarog_speech::{Cost, Error as SpeechError, LanguageTag, SynthRequest, Voice};

use crate::error::ToolError;
use crate::roots::Roots;
use crate::speech::SpeechEngine;

use super::outside;
use super::shelf::Shelf;

/// Ce qu'une phrase demandée a donné : le fichier rangé, ce que le moteur
/// a facturé, et s'il a été appelé.
pub(super) struct Said {
    /// Le fichier, rangé à côté du projet — ou trouvé là, pas encore jugé.
    pub(super) path: PathBuf,
    /// Ce que le moteur a facturé ; `None` pour une phrase reprise, ou un
    /// moteur qui ne facture pas.
    pub(super) cost: Option<Cost>,
    /// Vrai si la phrase était déjà rangée et le moteur pas appelé.
    pub(super) reused: bool,
}

/// La voix de `request` : celle que `shelf` porte déjà, ou celle que le
/// moteur rend, rangée.
///
/// # Errors
///
/// `path_outside_roots` si `voix/` ne tombe plus sous une racine quand il
/// faut y écrire ; `output_unwritable` si le dossier ne se prépare pas, ou
/// si le rendu ne s'y range pas ; le refus du câblage si le moteur ne naît
/// pas ; celui du moteur.
pub(super) fn said(
    engine: &SpeechEngine,
    shelf: &Shelf,
    roots: &Roots,
    request: SynthRequest,
) -> Result<Said, ToolError> {
    let _turn = engine.turn();
    if let Some(path) = shelf.existing() {
        return Ok(Said {
            path,
            cost: None,
            reused: true,
        });
    }
    admitted(roots, shelf)?;
    shelf
        .ready()
        .map_err(|source| unwritable(shelf.dir(), &source))?;
    let output = engine.synthesizer()?.synthesize(request)?;
    admitted(roots, shelf)?;
    let path = shelf
        .shelve(&output)
        .map_err(|source| unwritable(&output.path, &source))?;
    Ok(Said {
        path,
        cost: output.cost,
        reused: false,
    })
}

/// Les voix du moteur pour `language`.
///
/// # Errors
///
/// Le refus du câblage si le moteur ne naît pas ; celui du moteur.
pub(super) fn listed(
    engine: &SpeechEngine,
    language: &LanguageTag,
) -> Result<Vec<Voice>, ToolError> {
    Ok(engine.synthesizer()?.voices(language)?)
}

/// `voix/` rejugé contre les racines, au moment d'y écrire.
fn admitted(roots: &Roots, shelf: &Shelf) -> Result<(), ToolError> {
    if roots.admits(shelf.dir()) {
        return Ok(());
    }
    Err(outside(shelf.dir()))
}

/// Un dossier ou un rendu qui ne s'écrit pas : la variante du domaine pour
/// un fichier qu'un adaptateur pose, dont la table réécrit le message sans
/// le chemin — celui du cache est hors des racines.
///
/// Avant le moteur, rien n'est payé. Après, la synthèse l'est, son fichier
/// reste au cache, et le refus ne le dit pas : la phrase suivante ne le
/// trouvera pas sous `voix/`, et la repaiera. C'est le prix d'un disque
/// plein entre la préparation du dossier et le rangement.
fn unwritable(path: &Path, source: &io::Error) -> ToolError {
    ToolError::from(SpeechError::OutputUnwritable {
        path: path.to_path_buf(),
        detail: source.to_string(),
    })
}
