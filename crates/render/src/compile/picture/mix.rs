//! Un effet qui ne relit pas son réglage à chaque trame, animé quand même
//! (SV-446) : rendu à sa force la plus haute, puis mêlé à l'image
//! d'origine dans la part que la courbe donne à chaque trame.
//!
//! ```text
//! [v5]split[v6][v7];[v7]gblur=sigma=20.00[v8];
//! [v6][v8]blend=all_expr=A+(B-A)*(if(lt(T,…),…))/100[v9]
//! ```
//!
//! `blend` calcule son expression à chaque pixel, `T` l'instant de la
//! trame : c'est le prix d'un effet animé, qu'un effet fixe ne paie pas.

use svarog_timeline::{Amount, Timecode};

use crate::graph::{FilterNode, VideoLabel};

use super::super::Builder;
use super::super::curve::{clock, curve};
use super::Fixed;

impl Builder<'_> {
    /// `[label]` mêlé à lui-même passé par `effect` à la force `top`,
    /// dans la part `amount / top` à chaque instant du clip.
    pub(super) fn mixed(
        &mut self,
        label: VideoLabel,
        (effect, top): (Fixed<'_>, i32),
        (amount, origin): (&Amount, Timecode),
    ) -> VideoLabel {
        let [kept, treated] = [(); 2].map(|()| self.labels.video());
        self.graph.nodes.push(FilterNode::new(
            "split",
            Vec::<(String, String)>::new(),
            [label.into()],
            [kept.into(), treated.into()],
        ));
        let full = self.fixed(treated, effect, top);
        let share = curve(amount, &clock("T", origin));
        let out = self.labels.video();
        self.graph.nodes.push(FilterNode::new(
            "blend",
            [("all_expr", format!("A+(B-A)*({share})/{top}"))],
            [kept.into(), full.into()],
            [out.into()],
        ));
        out
    }
}
