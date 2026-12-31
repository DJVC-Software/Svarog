//! L'attache, de `tools/list` à la scène lue : la phase qui suit chaque
//! réponse, et le bureau qui prend en place celles d'un projet attaché.

use super::{Call, Delivery, Desk, Draft, Phase, Review};

impl Review {
    /// Passe à la phase qui suit `delivery`, ou la rend telle quelle si
    /// elle ne répond pas à l'appel en vol ; la phase ne change pas alors.
    ///
    /// La réponse refusée revient en boîte : une lecture porte toute sa
    /// scène, et l'erreur, chemin rare, n'a pas à alourdir chaque `Result`
    /// de son poids (`clippy::result_large_err`).
    pub(super) fn advance(&mut self, delivery: Delivery) -> Result<(), Box<Delivery>> {
        // La scène tenue ne se recopie pas : la réponse d'un appel du
        // bureau, écriture ou relecture, le change en place, et seule la
        // perte en sort.
        if !matches!(delivery, Delivery::Lost)
            && let Phase::Attached(desk) = &mut self.phase
        {
            // Une relecture qui ne nomme rien ne défait pas le titre : sur
            // le serveur partagé, seule la lecture qui ouvre le projet le
            // nomme, et les suivantes le lisent sans l'ouvrir.
            let shown = desk.generation;
            if let Some(name) = desk.answer(delivery)? {
                self.name = Some(name);
            }
            if desk.generation != shown {
                self.playback.touched();
            }
            return Ok(());
        }
        self.phase = match (&self.phase, delivery) {
            (_, Delivery::Lost) => Phase::Lost,
            (Phase::Detached, Delivery::Ready) => Phase::Attaching(Call::ListTools),
            (Phase::Detached, Delivery::Denied(refusal)) => Phase::Denied(refusal),
            // Les noms ne décident de rien : la création ou la lecture part
            // de toute façon, et un serveur qui ne sert pas ses outils
            // l'arrête par sa réponse, `Refused` ou `Unexpected`. Les
            // préréglages restent pour le panneau d'export (SV-352).
            (Phase::Attaching(Call::ListTools), Delivery::Listed(listing)) => {
                self.presets = listing.presets;
                Phase::Attaching(opening(self.draft.as_ref()))
            }
            (Phase::Attaching(call), answer) => {
                attaching(call, answer, &mut self.name, &mut self.draft)?
            }
            (_, unsolicited) => return Err(Box::new(unsolicited)),
        };
        Ok(())
    }
}

/// La phase qui suit `answer` à l'appel d'attache `call`, ou `answer` rendue
/// telle quelle s'il ne lui répond pas ; `name` reçoit le nom que la
/// lecture rend, et `draft` se vide une fois le projet neuf créé, ou son
/// fichier trouvé.
fn attaching(
    call: &Call,
    answer: Delivery,
    name: &mut Option<String>,
    draft: &mut Option<Draft>,
) -> Result<Phase, Box<Delivery>> {
    Ok(match (call, answer) {
        (Call::Create(_), Delivery::Created) => {
            *draft = None;
            Phase::Attaching(Call::Read)
        }
        // Recréé, le fichier trouvé serait remplacé sans un mot.
        (Call::Create(_), Delivery::Exists) => {
            *draft = None;
            Phase::Exists
        }
        (Call::Read | Call::Reread | Call::Fallback, Delivery::Read { name: read, scene }) => {
            *name = read;
            Phase::Attached(Desk::new(scene))
        }
        (_, Delivery::Refused(refusal)) => Phase::Refused(refusal),
        (_, Delivery::Unexpected) => Phase::Unexpected,
        (_, Delivery::Moved) => Phase::Moved,
        (_, unsolicited) => return Err(Box::new(unsolicited)),
    })
}

/// Le premier appel de l'attache qui suit `tools/list`, et celui qu'une
/// reprise refait : la création du projet neuf `draft` tant qu'il n'est pas
/// créé, la lecture sinon.
pub(super) fn opening(draft: Option<&Draft>) -> Call {
    draft.cloned().map_or(Call::Read, Call::Create)
}
