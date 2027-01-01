//! Un geste fait pendant une relecture de suivi (SV-531).
//!
//! Elle part d'elle-même, sans que personne l'ait demandée ; pendant une
//! génération, elle revient chaque seconde, et sous charge son vol dure
//! presque autant. Éteindre les contrôles pendant son vol les ferait
//! clignoter, et perdrait le clic qui y tombe. Un geste part donc derrière
//! elle : le client joue ses appels un par un, dans l'ordre (`client/
//! task.rs`), et sa réponse arrive avant celle du geste. Le geste est
//! calculé sur la scène que le propriétaire voit, comme s'il était parti
//! juste avant la relecture ; ce que l'agent a écrit entre-temps, la garde
//! de l'écriture le juge, comme toujours. La scène que la relecture rend
//! prend la place de la dernière ; ce qu'elle dirait d'autre se tait,
//! comme le départ du geste l'aurait tu s'il était parti après elle. Une
//! seule relecture cède ainsi, et jamais un appel du propriétaire :
//! [`Desk::busy`] ne compte qu'eux.

use super::Desk;
use crate::domain::Delivery;

impl Desk {
    /// La réponse de la relecture de suivi qui a cédé la place, et le nom
    /// qu'elle a rendu : sa scène seule, l'appel en vol restant celui du
    /// propriétaire (voir plus haut).
    pub(super) fn answer_yielded(
        &mut self,
        delivery: Delivery,
    ) -> Result<Option<String>, Box<Delivery>> {
        let named = match delivery {
            Delivery::Read { name, scene } => {
                self.read(scene);
                name
            }
            Delivery::Refused(_) | Delivery::Unexpected | Delivery::Moved => None,
            unsolicited => return Err(Box::new(unsolicited)),
        };
        self.yielded = false;
        Ok(named)
    }
}
