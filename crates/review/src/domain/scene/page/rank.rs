//! Le rang d'historique que le résumé de `timeline_inspect` redonne à
//! chaque page (SV-269), et que la ressource du projet porte aussi, lu pour
//! deux choses : dire que deux pages d'une même lecture ont été lues sur
//! deux états ; et dire à la barre du projet ce qu'`Annuler` et `Rétablir`
//! feraient, par le nom de la prochaine opération de chaque côté (SV-349).
//!
//! **Pourquoi la fenêtre le lit.** Le curseur d'une page ne hache que
//! l'ordre de la suite, jamais le contenu des entrées
//! (`tools/timeline/cursor.rs` du serveur) : une borne de sortie rognée
//! sans ripple, un `slip`, posés par l'agent entre deux pages de la
//! fenêtre sur le serveur partagé, ne périment pas le curseur, et la
//! lecture assemblée mêlerait deux états sans que rien ne le dise. Le rang
//! bouge, lui, à chacune de ces écritures : deux pages qui n'en portent
//! pas le même font reprendre la lecture depuis la première
//! (`client/read.rs`).
//!
//! **Ce qu'il ne voit pas.** Le rang n'est pas une version : au palier de
//! la profondeur de l'historique, une écriture le laisse en place, seul le
//! nom de la prochaine annulation pouvant bouger ; et un retour suivi d'une
//! écriture de même nature rend le même rang et le même nom sur un autre
//! état. Les quatre champs sont comparés ensemble, ce qui voit au palier
//! une écriture d'une autre nature que la précédente, et rien de plus.
//!
//! Chaque champ absent se lit nul : une page sans rang ne se compare qu'à
//! une autre page sans rang, et un serveur qui n'en publierait aucun ne
//! ferait jamais reprendre une lecture.

use serde::Deserialize;

use crate::domain::scene::facts::History;

/// Le rang du résumé d'une page, tel que le serveur l'écrit.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub(in crate::domain::scene) struct Rank {
    #[serde(default)]
    history_position: Option<u64>,
    #[serde(default)]
    redo_position: Option<u64>,
    #[serde(default)]
    next_undo: Option<String>,
    #[serde(default)]
    next_redo: Option<String>,
}

impl Rank {
    /// Ce que l'historique peut défaire et refaire, à ce rang.
    pub(in crate::domain::scene) fn history(&self) -> History {
        History {
            undo: self.next_undo.clone(),
            redo: self.next_redo.clone(),
        }
    }
}
