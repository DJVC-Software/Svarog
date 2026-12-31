//! Le modèle dans le « Rapport pour l'agent » (SV-458) : ce qu'il a pesé,
//! ses effets démêlés retenus et ses pistes, puis les pénalités qu'il a
//! choisies, pour qu'une lecture plus fine sache ce qui a été rétréci.

use std::fmt::Write as _;

use super::named::times;
use super::report::{line, together};
use crate::insight::catalog::Catalog;
use crate::insight::engine::Study;
use crate::insight::engine::model::design::Class;
use crate::insight::engine::model::tier_name;

/// Les effets du rapport, au plus.
const EFFECTS: usize = 30;

/// La section du modèle.
pub(super) fn write(text: &mut String, study: &Study, catalog: &Catalog) {
    let model = &study.model;
    let _ = writeln!(
        text,
        "## Démêlé (modèle ridge, toutes choses égales par ailleurs)\n"
    );
    if model.posts == 0 {
        let _ = writeln!(
            text,
            "Pas de modèle : il faut au moins 20 posts comparables."
        );
        return;
    }
    let _ = writeln!(
        text,
        "{} posts, {} colonnes, {:.1} degrés de liberté effectifs ; un post s'écarte d'en \
         général {} de ce que ses facteurs annoncent ; part de l'écart prédite hors \
         échantillon : {:.0} %.\n",
        model.posts,
        model.columns,
        model.freedom,
        times(model.noise.exp()),
        100.0 * model.explained.max(0.0),
    );
    if model.effects.is_empty() {
        let _ = writeln!(text, "Aucun effet démêlé retenu.");
    }
    for group in together(&model.effects).iter().take(EFFECTS) {
        let _ = writeln!(text, "- {}", line(catalog, group));
    }
    let _ = writeln!(text, "\n### Pistes démêlées\n");
    if model.leads.is_empty() {
        let _ = writeln!(text, "Aucune.");
    }
    for group in together(&model.leads).iter().take(EFFECTS) {
        let _ = writeln!(text, "- {}", line(catalog, group));
    }
    penalties(text, study);
}

/// Les pénalités par famille et les `τ` de la mise en commun.
fn penalties(text: &mut String, study: &Study) {
    let model = &study.model;
    let families: Vec<String> = (model.penalties.iter())
        .map(|(class, lambda)| {
            let name = match class {
                Class::Main(factor) => factor.name(),
                Class::Period => "Mois",
                _ => "Autre",
            };
            format!("{name} {lambda}")
        })
        .collect();
    let pools: Vec<String> = (model.poolings.iter())
        .map(|pooling| {
            let how = if pooling.estimated {
                "estimé"
            } else {
                "a priori"
            };
            format!("{} τ = {:.2} ({how})", tier_name(pooling.tier), pooling.tau)
        })
        .collect();
    let _ = writeln!(
        text,
        "\nPénalités (plus forte = plus rétréci) : {}. Mise en commun : {}.",
        families.join(", "),
        pools.join(", ")
    );
}
