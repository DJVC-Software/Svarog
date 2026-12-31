//! Ce qui se joue hors de l'exécuteur : un port synchrone qui tient son
//! fil le temps d'un service distant — la synthèse vocale (SV-148) — ou
//! d'un processus — l'aperçu (SV-149). Tenu sur un fil de l'exécuteur, il
//! ferait attendre tous les outils que ce fil sert.

use rmcp::model::ErrorData;

use crate::error::ToolFailure;

/// `work` sur la réserve bloquante de tokio, son échec rendu tel quel :
/// un refus, ou une défaillance que `work` a déjà nommée.
///
/// # Errors
///
/// L'échec de `work` ; [`ToolFailure::Broken`] si le fil s'arrête sans
/// rendre — une panique, ou un exécuteur qui s'éteint —, ce qu'aucun appel
/// différent ne corrigerait (ADR 0007, `-32603`).
pub(crate) async fn off_the_executor<T, E, F>(work: F) -> Result<T, ToolFailure>
where
    T: Send + 'static,
    E: Into<ToolFailure> + Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => done.map_err(Into::into),
        Err(stopped) => {
            // Une panique s'est déjà dite sur stderr par le crochet de
            // panique, et `rmcp` journalise l'erreur qu'on rend : la
            // redire ici la compterait deux fois.
            let _ = stopped;
            Err(ToolFailure::Broken(ErrorData::internal_error(
                "le fil de l'outil s'est arrêté sans rendre",
                None,
            )))
        }
    }
}
