//! Les générateurs de médias qu'une extension fournit (SV-512, ADR 0021) :
//! la section `[[generator]]` du manifeste, jugée, et le lancement d'une
//! génération selon le contrat de `docs/extensions/generateurs.md`.
//!
//! **Une extension qui fournit des générateurs ne fournit rien d'autre.**
//! Sa commande se lance une fois par génération, reçoit une demande sur
//! son entrée et s'arrête ; des outils, un onglet ou un connecteur
//! demandent au contraire un processus qui reste lancé et parle MCP. Une
//! même commande ne peut pas être les deux : le manifeste le refuse en
//! clair plutôt que de lancer l'un pour l'autre.
//!
//! - `run.rs` mène une génération : la demande, la progression, la borne
//!   de durée, l'arrêt à l'annulation ;
//! - `host.rs` trouve, parmi les extensions activées dans Réglages, le
//!   générateur qu'une recette nomme.

use svarog_media::generated::{GeneratorSpec, WrittenGenerator};

use super::manifest::ManifestError;

mod host;
mod run;
#[cfg(test)]
mod tests;

pub use self::host::{Host, HostError, Offered};
pub use self::run::{Demand, RunError, generate};

/// Le plus de générateurs qu'une extension déclare.
const GENERATORS_MAX: usize = 32;

/// Les générateurs que `written` décrit, si `provides` les promet ; aucun
/// sinon.
///
/// # Errors
///
/// [`ManifestError::Generator`] : `generator` mêlé à autre chose, promis
/// sans section ou écrit sans être promis, deux générateurs du même
/// identifiant, ou la règle qu'un générateur enfreint.
pub(super) fn judged(
    provides: &[String],
    written: Vec<WrittenGenerator>,
) -> Result<Vec<GeneratorSpec>, ManifestError> {
    let refused = |reason: &str| Err(ManifestError::Generator(reason.to_owned()));
    let wanted = provides.iter().any(|name| name == "generator");
    match (wanted, written.is_empty()) {
        (false, true) => return Ok(Vec::new()),
        (false, false) => return refused("[[generator]] sans « generator » dans provides"),
        (true, true) => return refused("provides dit « generator » sans aucun [[generator]]"),
        (true, false) if provides.len() > 1 => {
            return refused(
                "« generator » ne se mêle à rien d'autre : sa commande se lance une fois par génération",
            );
        }
        (true, false) if written.len() > GENERATORS_MAX => {
            return refused("au plus 32 générateurs par extension");
        }
        (true, false) => {}
    }
    let mut specs: Vec<GeneratorSpec> = Vec::with_capacity(written.len());
    for one in written {
        let spec = one.judged().map_err(ManifestError::Generator)?;
        if specs.iter().any(|seen| seen.id == spec.id) {
            return refused(&format!("générateur « {} » déclaré deux fois", spec.id));
        }
        specs.push(spec);
    }
    Ok(specs)
}
