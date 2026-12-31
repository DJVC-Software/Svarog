//! Un geste sur plusieurs clips, en un seul appel (SV-404).
//!
//! `timeline_edit` joue un lot tout ou rien en un pas d'historique
//! (`batch`, SV-403) : coller, dupliquer ou déplacer une sélection part
//! donc en un seul échange, qu'un seul Ctrl+Z défait. Un geste qui ne
//! porte qu'une opération part comme avant, seule : la réponse et
//! l'historique la nomment par son mot (`overwrite`, `insert`, `move`).

use super::{Edit, Op, Placed};

impl Edit {
    /// Les opérations `ops`, dans leur ordre, sous la garde `guard` : seule
    /// s'il n'y en a qu'une, en lot sinon.
    pub(in crate::domain) fn together(mut ops: Vec<Op>, guard: Vec<Placed>) -> Self {
        let op = match ops.pop() {
            Some(only) if ops.is_empty() => only,
            Some(last) => {
                ops.push(last);
                Op::Batch(ops)
            }
            None => Op::Batch(ops),
        };
        Self { op, guard }
    }
}
