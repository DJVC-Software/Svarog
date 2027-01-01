//! Un groupe de commandes : plusieurs opérations jouées en un seul pas
//! d'historique (SV-274).
//!
//! Un geste de l'humain — retirer une sélection de clips — est plusieurs
//! opérations de la timeline. Poussées une à une, elles feraient autant de
//! pas : autant de retours pour défaire ce que l'humain a fait une fois, et
//! un geste de dix commandes chasserait dix pas d'une profondeur bornée. Le
//! groupe est **une** commande : il joue les siennes dans l'ordre, et rend
//! un inverse qui joue les leurs dans l'ordre inverse. L'historique le garde
//! comme n'importe quelle commande, sous l'étiquette de l'opération qui l'a
//! formé : un pas, un nom.
//!
//! Le groupe garde l'inverse de chacune. Il vaut quand ces inverses sont
//! petits, l'instantané d'une piste par clip retiré ; une coupe de
//! plusieurs pistes, dont chaque coupe se défait par l'instantané de la
//! pile entière, en prend un seul pour tout le geste (`gestures.rs`).
//!
//! **Toutes ou aucune.** Chaque commande juge sur l'état que les
//! précédentes ont laissé, et peut donc refuser après qu'elles ont écrit.
//! Le groupe joue alors, de la dernière écrite à la première, les inverses
//! qu'elles lui ont rendus, et rend le refus : rien n'est écrit, et rien
//! n'est gardé. Seul le générateur d'identifiants garde la trace d'un tel
//! refus : ce qu'une commande défaite a tiré ne ressert pas, comme partout.
//!
//! **L'inverse est un groupe.** Les inverses joués à rebours rendent
//! chacun le sien ; rangés à rebours à leur tour, ils refont le geste dans
//! son ordre. Un inverse rend toujours le sien (`history.rs`), et le
//! groupe de ses inverses aussi, tant qu'il en porte un : un groupe dont
//! aucune commande n'a écrit ne rend pas d'inverse, et ne pose pas de pas.

use crate::editor::command::{Applied, Command, Inverse, silent};
use crate::error::Error;
use crate::timeline::Timeline;

/// Des commandes jouées dans l'ordre, en une seule.
pub(crate) struct Group<C>(pub(crate) Vec<C>);

impl<C: Command> Command for Group<C> {
    /// Ce que chaque commande a rendu, dans l'ordre où elle a été jouée.
    type Output = Vec<C::Output>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Vec<C::Output>>, Error> {
        let mut outputs = Vec::with_capacity(self.0.len());
        let mut inverses = Vec::with_capacity(self.0.len());
        for command in &self.0 {
            match command.apply(timeline) {
                Ok((output, inverse)) => {
                    outputs.push(output);
                    inverses.extend(inverse);
                }
                Err(refusal) => {
                    roll_back(timeline, &inverses)?;
                    return Err(refusal);
                }
            }
        }
        Ok((outputs, backwards(inverses)))
    }
}

/// Un inverse boxé est une commande : ce qui fait d'un groupe d'inverses
/// l'inverse d'un groupe.
impl<C: Command + ?Sized> Command for Box<C> {
    type Output = C::Output;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<C::Output>, Error> {
        (**self).apply(timeline)
    }

    fn annexed(&self) -> Option<&str> {
        (**self).annexed()
    }
}

/// Joue `inverses` de la dernière à la première, ce que leurs commandes
/// avaient écrit étant défait dans l'ordre inverse de l'écriture.
///
/// # Errors
///
/// Ce qu'un inverse refuse, ce qui ne se produit pas : chacun rejoue l'état
/// que sa commande a quitté, et les suivantes l'y ont rendu.
pub(super) fn roll_back(timeline: &mut Timeline, inverses: &[Inverse]) -> Result<(), Error> {
    for inverse in inverses.iter().rev() {
        inverse.apply(timeline)?;
    }
    Ok(())
}

/// L'inverse d'un groupe qui a écrit : ses `inverses`, rangés pour se jouer
/// de la dernière commande écrite à la première ; `None` s'il n'a rien écrit.
pub(super) fn backwards(mut inverses: Vec<Inverse>) -> Option<Inverse> {
    if inverses.is_empty() {
        return None;
    }
    inverses.reverse();
    Some(silent(Group(inverses)))
}

#[cfg(test)]
mod tests;
