//! Les spans `tracing` des opérations du crate (docs/INGENIERIE.md § 4.1 :
//! chaque étape du pipeline est instrumentée), un par appel du service —
//! `import`, `relink`, `frame_at` — et des adaptateurs — `probe`,
//! `extract_frame`, `write_proxy`, `write_thumbnail`, `write_strip`,
//! `write_audio`, `waveform`, `scene_cuts`, `silences`. Les lignes des
//! processus (`launch.rs`) s'écrivent dedans : sous un journal texte, chaque
//! ligne porte `import{path=… media_id=…}:write_proxy{path=…}:` devant elle.
//! Un adaptateur ne porte pas le nom du service qui l'appelle :
//! `frame_at{…}:extract_frame{…}` se lit sans confondre les deux.
//!
//! Chaque span porte `path`, le fichier lu, et `duration_ms` ; `media_id`
//! n'est que sur les spans du service, seul à le connaître — une
//! [`crate::MediaEntry`] n'a pas d'identifiant, c'est l'index qui le tient.
//! Un adaptateur appelé par le service en hérite par emboîtement ; appelé
//! seul, il n'en a pas. `duration_ms` est déclaré vide à l'ouverture
//! ([`tracing::field::Empty`]) et enregistré à la fin par
//! [`tracing::Span::record`], puis un événement `debug` de clôture est émis
//! dans le span. Les deux, parce qu'ils ne servent pas le même lecteur : le
//! champ est ce qu'un abonné structuré — JSON hors terminal, `tracing-flame`
//! — attache à l'opération ; l'événement est ce qui montre la durée dans un
//! journal texte, dont le contexte de span n'apparaît que sur les
//! événements. L'événement ne recopie ni le champ ni l'erreur : celle-ci
//! remonte, et se journalise une fois, à la frontière (§ 2.4).
//!
//! Pas d'`#[instrument]` : il capture ses arguments en `Debug`, et une
//! [`crate::MediaEntry`] porte toute la sonde. Les champs sont nommés un
//! par un, par [`operation!`] — une macro pour les douze sites, parce que
//! `duration_ms` doit y être déclaré, sans quoi [`timed`] n'a rien à
//! enregistrer et la durée se perd sans bruit.

use std::time::Instant;

use tracing::Span;

use crate::domain::Error;

/// Le span d'une opération sur le fichier `path` : `path` en `Display`,
/// `duration_ms` vide jusqu'à [`timed`], puis les champs en plus —
/// `media_id = ?id`, ou `media_id = tracing::field::Empty` à enregistrer
/// plus tard. Au niveau `info` : ce qu'un journal par défaut montre devant
/// ses lignes.
macro_rules! operation {
    ($name:literal, $path:expr $(, $($field:tt)*)?) => {
        tracing::info_span!(
            $name,
            path = %$path.display(),
            duration_ms = tracing::field::Empty
            $(, $($field)*)?
        )
    };
}
pub(crate) use operation;

/// Exécute `work` dans `span`, y enregistre `duration_ms` à la fin, et clôt
/// par un événement `debug` qui dit si l'opération a abouti.
pub(crate) fn timed<T>(span: &Span, work: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    let _entered = span.enter();
    let started = Instant::now();
    let result = work();
    span.record("duration_ms", elapsed_ms(started));
    if result.is_ok() {
        tracing::debug!("opération terminée");
    } else {
        tracing::debug!("opération en échec");
    }
    result
}

/// Millisecondes écoulées depuis `started` ; `u64::MAX` au-delà de ce
/// qu'un `u64` compte, soit cinq cents millions d'années.
pub(crate) fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

// Ce que le span porte une fois un abonné posé — `path`, `media_id`,
// `duration_ms` enregistré, l'événement de clôture — se lit dans
// `tests/journal/`, sur un journal capturé ; sans abonné, un span est
// désactivé et n'a pas de champ à montrer.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_timed_operation_renders_its_result_unchanged() {
        let span = operation!("probe", Path::new("clip.mp4"));
        let result = timed(&span, || Ok::<_, Error>(7));
        assert_eq!(result.ok(), Some(7));
    }

    #[test]
    fn a_failed_operation_returns_its_error_unchanged() {
        let span = operation!("relink", Path::new("clip.mp4"), media_id = 3);
        let result: Result<(), Error> = timed(&span, || {
            Err(Error::NotFound {
                path: Path::new("clip.mp4").to_path_buf(),
            })
        });
        assert!(matches!(result, Err(Error::NotFound { .. })));
    }

    #[test]
    fn elapsed_milliseconds_are_counted_from_the_instant_given() {
        // Un poste tout juste démarré n'a pas une seconde et demie derrière lui.
        let Some(started) = Instant::now().checked_sub(std::time::Duration::from_millis(1_500))
        else {
            return;
        };
        let elapsed = elapsed_ms(started);
        assert!((1_500..10_000).contains(&elapsed), "{elapsed}");
    }
}
