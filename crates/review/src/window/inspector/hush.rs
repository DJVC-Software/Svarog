//! La carte « Silences » d'un clip son (SV-429) : le niveau choisi avant
//! le clic, puis « Couper les silences », qui demande au serveur les
//! silences de la voix ; ensuite la durée minimale, les coupes proposées,
//! chacune cochée par défaut et décochée pour la garder, et « Appliquer »,
//! qui les fait toutes en un seul lot (`domain/edit/hush.rs`).
//!
//! **Les mots parasites viennent des sous-titres lus** : une réplique
//! « euh » que la rangée des sous-titres a chargée, posée sur le clip, est
//! proposée comme un silence (`domain/hush/proposal.rs`).

use egui::{Button, Checkbox, RichText, Slider, Ui};
use svarog_timeline::{Timecode, TrackKind};

use super::super::Ask;
use super::super::hush::Picks;
use super::super::style::{self, MUTED, TOLD};
use super::clip::Clip;
use super::fold::fold;
use crate::domain::{Edit, Hush, Hushed, LEVELS, MOST_CUTS, Proposal, Reason, proposals};

/// Le titre de la carte.
const CARD: &str = "Silences";
/// Le libellé du bouton qui cherche les silences.
const FIND: &str = "Couper les silences";
/// Ce que son survol explique.
const FIND_HINT: &str = "Cherche les silences de la voix au niveau choisi, \
    et les « euh » des sous-titres lus, sans rien couper";
/// Le libellé du bouton qui coupe.
const APPLY: &str = "Appliquer";
/// Ce que son survol explique.
const APPLY_HINT: &str = "Retire les coupes cochées de toutes les pistes non verrouillées \
    et referme les trous, en une seule étape d'historique";

/// La carte du clip `clip`, sur une piste son seulement ; la demande ou
/// l'écriture qu'un de ses boutons fait partir.
pub(super) fn card(ui: &mut Ui, clip: &Clip<'_>) -> Option<Ask> {
    if clip.lane.kind != TrackKind::Audio {
        return None;
    }
    let block = clip.block;
    let open = clip.free && !clip.lane.locked;
    fold(ui, CARD, |ui| {
        let mut picks = Picks::of(ui.ctx(), &block.id);
        let asked = find(ui, clip, &mut picks, open);
        let hushed = clip.hushed.filter(|hushed| hushed.clip == block.id);
        let applied = hushed.and_then(|hushed| listed(ui, clip, hushed, &mut picks));
        picks.keep(ui.ctx());
        asked.or(applied)
    })
}

/// La ligne du niveau, puis « Couper les silences ».
fn find(ui: &mut Ui, clip: &Clip<'_>, picks: &mut Picks, open: bool) -> Option<Ask> {
    let block = clip.block;
    let hush = block.media.clone().zip(block.source);
    let clicked = ui
        .horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for level in LEVELS {
                let text = format!("{level} dB").replace('-', "\u{2212}");
                if ui
                    .add(Button::selectable(picks.level == level, text))
                    .clicked()
                {
                    picks.level = level;
                }
            }
            ui.add_enabled(open && hush.is_some(), Button::new(FIND))
                .on_hover_text(FIND_HINT)
                .clicked()
        })
        .inner;
    let (media, source) = hush.filter(|_| clicked)?;
    Some(Ask::Hush(Hush {
        clip: block.id.clone(),
        media,
        source,
        level: picks.level,
    }))
}

/// La durée minimale, les coupes de `hushed` et « Appliquer » ;
/// l'écriture qu'il demande.
fn listed(ui: &mut Ui, clip: &Clip<'_>, hushed: &Hushed, picks: &mut Picks) -> Option<Ask> {
    ui.add_space(8.0);
    let shortest = Slider::new(&mut picks.shortest, 3..=30)
        .text("durée minimale")
        .custom_formatter(|tenths, _| seconds(tenths / 10.0));
    ui.add(shortest);
    let found = proposals(clip.scene, hushed, clip.subtitles, picks.shortest());
    if found.is_empty() {
        ui.label(RichText::new("Aucune coupe au-delà du seuil").color(MUTED));
        return None;
    }
    for proposal in &found {
        tick(ui, proposal, picks);
    }
    apply(ui, clip, &found, picks)
}

/// La case d'une coupe : cochée, elle part ; décochée, elle reste.
fn tick(ui: &mut Ui, proposal: &Proposal, picks: &mut Picks) {
    let start = proposal.span.start();
    let mut cut = picks.cuts(proposal);
    let length = proposal.span.duration();
    let what = match &proposal.reason {
        Reason::Silence => "silence".to_owned(),
        Reason::Filler(word) => format!("« {word} »"),
    };
    let text = format!("{start} · {length} · {what}");
    if ui.add(Checkbox::new(&mut cut, text)).changed() {
        picks.kept.retain(|kept| *kept != start);
        if !cut {
            picks.kept.push(start);
        }
    }
}

/// Le total des coupes cochées, puis « Appliquer ».
fn apply(ui: &mut Ui, clip: &Clip<'_>, found: &[Proposal], picks: &Picks) -> Option<Ask> {
    let cuts: Vec<_> = found
        .iter()
        .filter(|proposal| picks.cuts(proposal))
        .map(|proposal| proposal.span)
        .collect();
    let removed = cuts
        .iter()
        .try_fold(Timecode::ZERO, |sum, cut| sum.checked_add(cut.duration()));
    let removed = removed.map_or_else(|_| "?".to_owned(), |removed| removed.to_string());
    let plural = if cuts.len() > 1 { "s" } else { "" };
    let total = format!("{} coupe{plural} · −{removed}", cuts.len());
    ui.label(RichText::new(total).color(MUTED));
    if cuts.len() > MOST_CUTS {
        ui.label(RichText::new(format!("{MOST_CUTS} coupes au plus par lot")).color(TOLD));
    }
    let ready = clip.free && !clip.lane.locked && !cuts.is_empty() && cuts.len() <= MOST_CUTS;
    let clicked = ui
        .add_enabled(ready, style::primary(APPLY))
        .on_hover_text(APPLY_HINT)
        .clicked();
    clicked
        .then(|| Edit::hush(clip.scene, &clip.block.id, &cuts))
        .flatten()
        .map(Ask::Write)
}

/// Des secondes au dixième, à la française : « 1,5 s ».
fn seconds(value: f64) -> String {
    format!("{value:.1} s").replace('.', ",")
}
