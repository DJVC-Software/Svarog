//! Une commande : une opération de la timeline qui, appliquée, rend celle
//! qui l'annule.
//!
//! C'est ce que l'historique garde d'une opération : non l'opération, mais
//! son inverse, prêt à s'appliquer ; et appliquer un inverse rend l'inverse
//! de l'inverse, de quoi refaire. Une commande rend aussi ce que l'opération
//! rendait — un identifiant tiré, un clip retiré —, ce que l'éditeur
//! transmet ; un inverse ne rend rien, et [`Silent`] fait taire une
//! commande qui rendrait quelque chose pour en faire un inverse. Quand
//! l'inverse exact d'une opération ne se calcule pas simplement, l'inverse
//! est [`Restore`] : remettre les pistes touchées telles qu'elles étaient
//! (`timeline/snapshot.rs`), et refaire, c'est remettre l'état d'après,
//! gardé de la même façon.

use crate::error::Error;
use crate::ids::TrackId;
use crate::timeline::Timeline;
use crate::timeline::snapshot::Snapshot;

/// Ce qui annule une commande appliquée. Ne rend rien : ce que
/// l'opération rendait a été rendu à l'application.
// `Send` : le serveur MCP partage l'éditeur entre tâches tokio (`Arc<Mutex<Editor>>`).
pub(crate) type Inverse = Box<dyn Command<Output = ()> + Send>;

/// Ce qu'une commande appliquée rend : ce que l'opération rend, et son
/// inverse — `None` si elle n'a rien écrit, un retrait de ce qui n'y est
/// pas ou un écart nul, que l'historique ne garde pas.
pub(crate) type Applied<T> = (T, Option<Inverse>);

/// Une opération de la timeline que l'historique sait défaire.
pub(crate) trait Command {
    /// Ce que l'opération rend.
    type Output;

    /// Applique l'opération à `timeline` et rend ce qu'elle rend, avec la
    /// commande qui l'annule.
    ///
    /// # Errors
    ///
    /// Ce que l'opération refuse ; rien n'est écrit sur refus, et il n'y a
    /// donc rien à annuler.
    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Self::Output>, Error>;

    /// L'état qu'un pas d'annexe vient de remettre hors de la timeline
    /// (`history/annex.rs`) ; `None` pour toute autre commande.
    fn annexed(&self) -> Option<&str> {
        None
    }
}

/// Une commande dont ce qui est rendu ne compte pas : l'inverse d'une
/// opération qui rendait quelque chose.
pub(crate) struct Silent<C>(pub(crate) C);

impl<C: Command> Command for Silent<C> {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let (_, inverse) = self.0.apply(timeline)?;
        Ok(((), inverse))
    }
}

/// `command` en inverse, boxée et tue.
pub(crate) fn silent<C: Command + Send + 'static>(command: C) -> Inverse {
    Box::new(Silent(command))
}

/// Remettre des pistes et les liens tels qu'ils étaient : l'inverse des
/// opérations dont l'inverse exact ne se calcule pas simplement. Son
/// inverse est le même instantané de l'état d'avant la remise.
pub(crate) struct Restore(pub(crate) Snapshot);

impl Command for Restore {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let before = timeline.restore(&self.0)?;
        Ok(((), Some(Box::new(Self(before)))))
    }
}

/// Joue `operation` après une prise de vue de la piste `track` : l'inverse
/// remet la piste et les liens tels qu'ils étaient. La prise de vue est
/// perdue sur refus, qui n'a rien écrit.
pub(crate) fn restore_track<T>(
    timeline: &mut Timeline,
    track: TrackId,
    operation: impl FnOnce(&mut Timeline) -> Result<T, Error>,
) -> Result<Applied<T>, Error> {
    let before = timeline.snapshot([track]);
    let output = operation(timeline)?;
    Ok((output, Some(Box::new(Restore(before)))))
}

/// Joue `operation` après une prise de vue de la pile entière : l'inverse
/// la remet telle qu'elle était, liens compris.
pub(crate) fn restore_all<T>(
    timeline: &mut Timeline,
    operation: impl FnOnce(&mut Timeline) -> Result<T, Error>,
) -> Result<Applied<T>, Error> {
    let before = timeline.snapshot_all();
    let output = operation(timeline)?;
    Ok((output, Some(Box::new(Restore(before)))))
}

#[cfg(test)]
mod send_tests {
    use crate::editor::Editor;

    // L'éditeur doit pouvoir traverser une frontière de tâche tokio.
    fn assert_send<T: Send>() {}

    #[test]
    fn the_editor_is_send() {
        assert_send::<Editor>();
    }
}
