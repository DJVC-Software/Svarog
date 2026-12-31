//! « Où on décroche dans le montage » (SV-464) : sur tous les posts dont
//! la courbe de rétention est importée et le projet lu, l'excès de départ
//! dans la seconde qui suit chaque genre de geste (coupe, titre, musique,
//! silence), chaque post face à ses propres secondes sans geste. Les mots
//! et le registre sont ceux des constats (SV-457) ; les phrases disent
//! « va avec ».

use std::fmt::Write as _;

use egui::{Label, RichText, Ui};

use super::super::view::{BAD, GOOD};
use super::interval::{badge, strip};
use super::named::{self, times};
use crate::insight::catalog::Catalog;
use crate::insight::curves::gesture;
use crate::insight::engine::drops::Excess;
use crate::insight::engine::{PROOF, Study, Word};
use crate::window::style;

/// Le titre de la carte.
pub(super) const TITLE: &str = "Où on décroche dans le montage";

/// La carte.
pub(super) fn card(ui: &mut Ui, study: &Study, catalog: &Catalog) {
    let drops = &study.drops;
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, TITLE);
        let said = "Chaque post se compare à lui-même : ses départs dans la seconde qui suit \
                    un geste, face à ses secondes sans geste, la pente de la courbe retirée.";
        ui.label(small(said));
        ui.add_space(6.0);
        if drops.posts < PROOF {
            let said = format!(
                "{} posts avec leur courbe et leur montage, il en faut {PROOF} : importe la courbe de \
                 rétention d'un post publié depuis Svarog dans sa fiche.",
                drops.posts
            );
            ui.label(RichText::new(said).color(style::MUTED));
            return;
        }
        for excess in &drops.kept {
            line(ui, excess, catalog);
        }
        let said = format!(
            "{} posts · {} écarts testés, {} retenus · va avec ne veut pas dire fait partir",
            drops.posts,
            drops.tested,
            drops.kept.len()
        );
        ui.label(small(&said));
    });
    ui.add_space(16.0);
}

/// Un excès retenu, sa barre, son mot et sa phrase.
fn line(ui: &mut Ui, excess: &Excess, catalog: &Catalog) {
    // Plus de départs est un mauvais signe.
    let ink = if excess.ratio.effect > 1.0 { BAD } else { GOOD };
    ui.horizontal(|ui| {
        strip(ui, &excess.ratio, ink);
        if let Some(word) = excess.word {
            ui.add_space(4.0);
            badge(ui, word, ink);
        }
        ui.add_space(6.0);
        let said = RichText::new(sentence(excess, catalog)).color(style::BRIGHT);
        ui.add(Label::new(said).truncate());
    });
}

/// « Après un silence — va avec ×1,8 de départs dans la seconde qui suit,
/// 24 posts · sur `TikTok` ».
pub(super) fn sentence(excess: &Excess, catalog: &Catalog) -> String {
    let mut said = format!(
        "Après {} — va avec {} de départs dans la seconde qui suit, {} posts",
        gesture(excess.kind),
        times(excess.ratio.effect),
        excess.posts
    );
    let scope = named::scope(catalog, &excess.scope);
    if !scope.is_empty() {
        let _ = write!(said, " · {scope}");
    }
    said
}

/// Les excès et les pistes, pour le rapport à l'agent.
pub(super) fn report(text: &mut String, study: &Study, catalog: &Catalog) {
    let drops = &study.drops;
    let _ = writeln!(text, "\n## {TITLE}\n");
    let _ = writeln!(
        text,
        "{} posts avec courbe et montage, {} écarts testés.",
        drops.posts, drops.tested
    );
    for excess in drops.kept.iter().chain(&drops.leads) {
        let word = excess.word.map_or("", Word::name);
        let _ = writeln!(text, "- {} ({word})", sentence(excess, catalog));
    }
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(style::DETAIL).color(style::MUTED)
}
