//! Ce que la fenêtre demande d'elle-même, hors des réponses : un geste à
//! écrire, une relecture (SV-242, SV-240), la description d'un média
//! (SV-349), et le lancement ou l'arrêt d'un export (SV-352) ; l'import
//! des fichiers déposés sur elle est dans `import.rs` (SV-350).
//!
//! **Une relecture, et rien qui sonde.** Sur le serveur partagé, ce que
//! l'agent écrit pendant que la fenêtre montre le projet lui est notifié,
//! et elle le relit d'elle-même (`follow.rs`) ; en attache enfant, rien ne
//! le lui dit. Le rang d'historique que `timeline_inspect` publie (SV-269)
//! ne dit pas à coup sûr que rien n'a bougé : il reste en place au palier
//! de la profondeur de l'historique, et revient au même après un retour
//! suivi d'une écriture de même nature. Le guetter reviendrait à sonder le
//! serveur de l'agent, appel après appel, pour une réponse qui peut se
//! taire. La fenêtre relit aussi quand le propriétaire le demande : un
//! [`Call::Reread`], qui en attache enfant rouvre le projet et le referme,
//! et qui sur le serveur partagé lit ce que le processus tient sans jamais
//! rien ouvrir. L'agent qui ferme le projet pour en ouvrir un autre ne
//! trouve donc jamais sa place prise par la fenêtre.
//!
//! **Après un refus d'attache aussi.** En attache enfant, l'agent qui tient
//! le projet fait refuser la lecture de l'attache en `locked` ; une fois
//! qu'il l'a fermé, la relecture la reprend, au lieu d'une fenêtre à
//! relancer. Sur le serveur partagé, c'est `no_project` qu'elle reprend,
//! ou une lecture d'attache qui a vu bouger la timeline à chaque reprise.
//! Reprendre l'attache, c'est refaire sa lecture, [`Call::Read`] : sur le
//! serveur partagé, elle ouvre le projet donné si le processus n'en tient
//! aucun. Un projet neuf que sa création refusée n'a pas écrit (SV-355) se
//! crée de nouveau, [`Call::Create`] : sa lecture ne trouverait aucun
//! fichier. Un fichier que la création a trouvé à sa place ne se recrée
//! jamais : sa reprise le lit.

use super::desk::Flight;
use super::{Call, Edit, Order, Phase, Review, opening};

impl Review {
    /// Propose `edit` au serveur : rend l'écriture à envoyer, que la
    /// fenêtre tient désormais pour en vol.
    ///
    /// `None` sans scène à montrer, ou tant qu'un appel attend sa réponse :
    /// un geste calculé sur la scène qu'il va remplacer partirait sur un
    /// état qui n'est plus. L'écriture rendue et non envoyée laisserait la
    /// fenêtre l'attendre sans fin.
    #[must_use]
    pub fn propose(&mut self, edit: Edit) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let call = desk.start(Flight::Writing).then_some(Call::Write(edit));
        self.follow.sent(call)
    }

    /// Relit le projet : rend la lecture à envoyer, que la fenêtre tient
    /// désormais pour en vol.
    ///
    /// Sur une scène montrée sans appel en vol, la relecture, qui n'ouvre
    /// rien : la scène reste jusqu'à la réponse, qui la remplace, ou dit
    /// au-dessus d'elle ce qui l'a empêchée. Après un refus d'attache, une
    /// lecture d'attache qui a vu bouger la timeline, ou un fichier trouvé à
    /// la place du projet neuf, l'attache reprend à sa lecture, ou à la
    /// création du projet neuf qui ne l'est pas encore. `None` partout
    /// ailleurs : avant la première scène, l'attache a sa propre lecture ;
    /// un serveur perdu l'est pour de bon ; une réponse illisible n'a rien
    /// à reprendre ; une porte refusée n'a pas d'attache à reprendre.
    #[must_use]
    pub fn reread(&mut self) -> Option<Call> {
        let call = match &mut self.phase {
            Phase::Attached(desk) => desk.start(Flight::Reading).then_some(Call::Reread),
            Phase::Refused(_) | Phase::Moved | Phase::Exists => {
                let call = opening(self.draft.as_ref());
                self.phase = Phase::Attaching(call.clone());
                Some(call)
            }
            Phase::Detached
            | Phase::Attaching(_)
            | Phase::Unexpected
            | Phase::Lost
            | Phase::Denied(_) => None,
        };
        self.follow.sent(call)
    }

    /// Fait décrire le média `media` : rend `media_info` à envoyer, que la
    /// fenêtre tient désormais pour en vol (SV-349).
    ///
    /// `None` sans scène montrée, ou tant qu'un appel attend sa réponse :
    /// le propriétaire choisit de nouveau le média une fois l'appel rendu.
    #[must_use]
    pub fn describe(&mut self, media: &str) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let call = desk
            .start(Flight::Describing)
            .then(|| Call::Describe(media.to_owned()));
        self.follow.sent(call)
    }

    /// Lance l'export `order` (SV-352) : rend `render_start` à envoyer, que
    /// l'export tient désormais pour en vol, hors de l'appel du bureau
    /// (`export.rs`).
    ///
    /// `None` sans scène montrée, tant qu'un appel d'export vole, ou tant
    /// qu'un rendu lancé n'a pas d'issue.
    #[must_use]
    pub fn launch(&mut self, order: Order) -> Option<Call> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        self.export.launch(order)
    }

    /// Arrête l'export en cours : rend `render_cancel` à envoyer ; `None`
    /// s'il attend la réponse de l'appel d'export en vol, et part alors
    /// avec elle, sans scène montrée, ou s'il n'y a rien à arrêter.
    #[must_use]
    pub fn halt(&mut self) -> Option<Call> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        self.export.halt()
    }
}
