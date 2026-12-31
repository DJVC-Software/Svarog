//! Ce que l'historique fait d'un lot (SV-403) : le garder à part le temps
//! qu'il se joue, puis le poser comme un pas, ou le défaire entier.
//!
//! Un lot est joué par les méthodes de l'éditeur, chacune poussant son pas
//! comme d'habitude, mais dans un historique **provisoire**, échangé contre
//! le vrai le temps du lot (`editor/batch.rs`). Rien de ce qui s'y passe
//! ne touche alors au vrai : ni sa profondeur bornée, qui chasserait de
//! vieux pas pour un lot qui sera peut-être refusé, ni ce qui pouvait se
//! refaire, qu'une écriture fermerait, ni sa révision.
//!
//! À la fin, l'historique provisoire est **replié** en un pas du vrai :
//! ses inverses, joués de la dernière opération à la première, sont un
//! [`Group`](crate::editor::group::Group) comme ceux d'une sélection, et
//! l'étiquette du pas est celle du lot. Ou il est **défait** : ses
//! inverses sont joués à rebours, et il est jeté.

use std::num::NonZeroUsize;

use crate::editor::command::Inverse;
use crate::editor::group::{backwards, roll_back};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::timeline::Timeline;

use super::{History, Step};

impl History {
    /// L'historique où un lot se joue : sans borne, puisqu'il ne garde que
    /// le temps du lot ce qui sera replié en un seul pas.
    pub(crate) fn provisional() -> Self {
        Self::new(NonZeroUsize::MAX)
    }

    /// Pose ce que `batch` a écrit comme un seul pas, sous l'étiquette
    /// `kind` ; ce qui pouvait se refaire ne le peut plus. Un lot qui n'a
    /// rien écrit ne pose rien, et ne ferme rien.
    ///
    /// Ce qu'un retour en arrière a défait **dans** le lot n'est pas
    /// gardé : son effet est déjà dans ce que le lot a fait ensuite.
    pub(crate) fn fold(&mut self, batch: Self, kind: EditKind) {
        if let Some(inverse) = backwards(batch.inverses()) {
            self.undone.clear();
            self.push_done(Step { kind, inverse });
            self.advance();
        }
    }

    /// Défait sur `timeline` tout ce que `self`, l'historique d'un lot, a
    /// gardé, de la dernière opération à la première.
    ///
    /// # Errors
    ///
    /// Ce qu'un inverse refuse, ce qui ne se produit pas : chacun rejoue
    /// l'état que son opération a quitté, et les suivantes l'y ont rendu.
    pub(crate) fn roll_back(self, timeline: &mut Timeline) -> Result<(), Error> {
        roll_back(timeline, &self.inverses())
    }

    /// Les inverses gardés, de la première opération à la dernière.
    fn inverses(self) -> Vec<Inverse> {
        self.done.into_iter().map(|step| step.inverse).collect()
    }
}
