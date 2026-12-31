//! Le pont synchrone des deux processus courts de l'adaptateur — la trame
//! d'aperçu (`frame.rs`) et l'image qui l'encode (`picture.rs`) — et la
//! durée que chacun journalise.
//!
//! [`FfmpegRenderer`](super::FfmpegRenderer) tient le `Handle` d'un
//! exécuteur **multi-fils** : `block_on` dessus depuis un fil de cet
//! exécuteur panique, et un exécuteur ne se démarre pas dans un autre. Le
//! lancement se fait donc sur un fil à lui, avec un exécuteur
//! `current_thread` construit pour lui — la recette de
//! `media/src/launch.rs`, qui ne sort pas de son crate. Il se construit en
//! microsecondes quand le processus coûte des dizaines de millisecondes.

use std::io;
use std::time::Duration;

use crate::domain::Error;

/// Bloque le fil appelant sur `future`, sur un fil à lui.
///
/// Voir l'en-tête : le `Handle` du moteur est celui d'un exécuteur
/// multi-fils, et un exécuteur ne se démarre pas dans un autre. Le span
/// de l'appelant est repris, pour que les lignes du processus le portent.
///
/// # Errors
///
/// [`Error::Spawn`] si l'exécuteur ne se construit pas ;
/// [`Error::Follow`] si le fil dédié a paniqué.
pub(super) fn block_on<T: Send>(future: impl Future<Output = T> + Send) -> Result<T, Error> {
    let span = tracing::Span::current();
    let work = move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|source| Error::Spawn {
                kind: source.kind(),
            })?;
        Ok(runtime.block_on(future))
    };
    std::thread::scope(|scope| match scope.spawn(|| span.in_scope(work)).join() {
        Ok(result) => result,
        // Le fil dédié a paniqué : il n'en reste rien à dire de plus que
        // l'interruption, la panique étant déjà sur stderr.
        Err(_) => Err(Error::Follow {
            kind: io::ErrorKind::Interrupted,
        }),
    })
}

/// Une durée en millisecondes pour le journal : un entier, jamais un
/// flottant (ADR 0003), saturé plutôt que tronqué.
pub(super) fn millis(elapsed: Duration) -> u64 {
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}
