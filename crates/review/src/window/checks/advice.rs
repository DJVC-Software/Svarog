//! La section « Avant de publier » de l'onglet Contrôle (SV-439), sous
//! les alertes du mix : le réseau visé, le mot-clé et la légende, puis
//! les conseils que « Contrôler » a fait vérifier sur le montage.
//!
//! **Des conseils, pas des alertes** : la pastille d'Exporter ne les
//! compte pas. Chacun dit ce qu'il a trouvé et d'où il vient — le
//! consensus de 2026, ou un constat mesuré sur les posts de l'utilisateur
//! (`measured.rs`), qui passe devant —, jamais une règle officielle. Un
//! clic mène la tête de lecture à l'endroit concerné et choisit ses clips
//! ou ses calques. Le créneau prévu se règle ici (`slot.rs`, SV-480), et
//! le clic du levier du créneau le règle aussi.

use egui::text::LayoutJob;
use egui::{Button, ComboBox, FontId, Grid, RichText, TextEdit, TextFormat, Ui};

use super::super::Ask;
use super::super::style::{DETAIL, HEADING, MUTED, TOLD};
use super::forecast::{self, Picked};
use super::measured::weighed;
use super::{Checks, slot};
use crate::domain::{Aim, Checked, Desk, Origin, Slot, Tip, Verdict};
use crate::look::ACCENT;

/// Le titre de la section.
pub(in crate::window) const BEFORE: &str = "Avant de publier";
/// Les réseaux visés : préréglage d'export et nom.
const NETWORKS: [(&str, &str); 4] = [
    ("tiktok", "TikTok"),
    ("reels", "Reels"),
    ("shorts", "Shorts"),
    ("square_1080", "Carré"),
];
/// Ce que le survol d'un conseil explique.
const TIP_HINT: &str = "Un conseil, pas une règle officielle des plateformes. Clic : la tête de \
                        lecture à l'endroit concerné";
/// Le libellé du créneau prévu.
pub(in crate::window) const SLOT: &str = "Créneau prévu";
/// Ce qui se lit avant un contrôle pour ce réseau.
const UNASKED: &str = "« Contrôler » vérifie aussi ces conseils sur le montage.";

/// Ce que l'auteur règle avant le contrôle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::window) struct Aiming {
    /// Le préréglage du réseau visé ; `None` tant qu'aucun n'est choisi,
    /// celui de l'export l'est alors.
    network: Option<String>,
    keyword: String,
    caption: String,
    /// Le créneau prévu.
    slot: Option<Slot>,
}

impl Aiming {
    /// Ce que le contrôle vise, le préréglage d'export `exported` pris
    /// quand aucun réseau n'est choisi et qu'il en vise un.
    pub(in crate::window) fn aim(&self, exported: Option<&str>) -> Aim {
        let known = |preset: &str| NETWORKS.iter().any(|(own, _)| *own == preset);
        let network = self
            .network
            .clone()
            .or_else(|| exported.filter(|preset| known(preset)).map(str::to_owned))
            .unwrap_or_else(|| NETWORKS[0].0.to_owned());
        Aim {
            network,
            keyword: self.keyword.clone(),
            caption: self.caption.clone(),
            slot: self.slot,
        }
    }
}

/// La section ; le clic d'un conseil, ou le contrôle refait, si `free`,
/// pour le créneau qu'un levier vient de prévoir.
pub(super) fn show(ui: &mut Ui, desk: &Desk, checks: &mut Checks, free: bool) -> Option<Ask> {
    ui.label(RichText::new(BEFORE).size(HEADING).strong());
    let aim = checks.aiming.aim(checks.exported.as_deref());
    form(ui, &mut checks.aiming, &aim.network);
    let checked = desk
        .checked()
        .filter(|checked| checked.network.as_deref() == Some(&aim.network));
    let Some(checked) = checked else {
        ui.label(RichText::new(UNASKED).color(MUTED));
        return None;
    };
    let clicked = tips(ui, desk, checks, checked);
    let named = NETWORKS
        .iter()
        .find(|(preset, _)| *preset == aim.network)
        .map_or(aim.network.as_str(), |(_, name)| name);
    let foreseen = (checked.forecast.as_ref()).and_then(|told| forecast::show(ui, named, told));
    let foreseen = match foreseen {
        Some(Picked::Spot(at, items)) => Some(Ask::Spot(at, items)),
        Some(Picked::Slot(slot)) => {
            checks.aiming.slot = Some(slot);
            let aim = checks.aiming.aim(checks.exported.as_deref());
            free.then(|| Ask::Check(checks.limits.thresholds(), Some(aim)))
        }
        None => None,
    };
    clicked.or(foreseen)
}

/// Le réseau, le mot-clé et la légende.
fn form(ui: &mut Ui, aiming: &mut Aiming, network: &str) {
    let named = NETWORKS
        .iter()
        .find(|(preset, _)| *preset == network)
        .map_or(network, |(_, name)| name);
    ComboBox::from_label("Réseau")
        .selected_text(named)
        .show_ui(ui, |ui| {
            for (preset, name) in NETWORKS {
                let chosen = aiming.network.as_deref() == Some(preset) || network == preset;
                if ui.selectable_label(chosen, name).clicked() {
                    aiming.network = Some(preset.to_owned());
                }
            }
        });
    Grid::new("conseils-avant-de-publier")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for (name, hint, text) in [
                ("Mot-clé", "le sujet, en un mot", &mut aiming.keyword),
                ("Légende", "le texte du post", &mut aiming.caption),
            ] {
                let label = ui.label(name);
                let field = TextEdit::singleline(text)
                    .hint_text(hint)
                    .desired_width(ui.available_width());
                ui.add(field).labelled_by(label.id);
                ui.end_row();
            }
        });
    // Sous la grille : les deux listes et leurs libellés n'élargissent
    // pas la colonne des champs, ni le panneau.
    ui.label(SLOT);
    slot::show(ui, &mut aiming.slot);
}

/// Les conseils, chacun jugé par les constats mesurés s'il y en a.
fn tips(ui: &mut Ui, desk: &Desk, checks: &Checks, checked: &Checked) -> Option<Ask> {
    let network = checked.network.as_deref().unwrap_or_default();
    let length = desk.scene().extent().end;
    let mut asked = None;
    for tip in &checked.tips {
        let tip = weighed(tip, &checks.lessons, network, length);
        if row(ui, &tip) {
            asked = Some(Ask::Spot(tip.at, tip.items.clone()));
        }
    }
    asked
}

/// La ligne d'un conseil, trois lignes de texte ; vrai si elle est
/// cliquée.
fn row(ui: &mut Ui, tip: &Tip) -> bool {
    let (verdict, color) = verdict(tip.verdict);
    let origin = match tip.origin {
        Origin::Consensus => "consensus 2026",
        Origin::Measured => "mesuré sur tes posts",
    };
    let mut job = LayoutJob::default();
    let strong = TextFormat::simple(FontId::proportional(12.5), ui.visuals().text_color());
    job.append(title(&tip.code), 0.0, strong);
    job.append(
        &format!("\n{verdict}"),
        0.0,
        TextFormat::simple(FontId::proportional(DETAIL), color),
    );
    let detail = TextFormat::simple(FontId::proportional(DETAIL), MUTED);
    job.append(&format!(" · {origin}\n{}", tip.note), 0.0, detail);
    job.wrap.max_width = ui.available_width() - 8.0;
    let button = Button::selectable(false, job).min_size(egui::vec2(ui.available_width(), 24.0));
    ui.add(button).on_hover_text(TIP_HINT).clicked()
}

/// Le verdict en clair, et sa teinte : le libellé dit tout, la teinte
/// ne fait que le souligner.
const fn verdict(verdict: Verdict) -> (&'static str, egui::Color32) {
    match verdict {
        Verdict::Good => ("OK", ACCENT),
        Verdict::Review => ("À revoir", TOLD),
        Verdict::Unknown => ("Non vérifié", MUTED),
    }
}

/// Le titre d'un conseil, par son code ; le code même pour un conseil
/// qu'un serveur plus récent ajouterait.
fn title(code: &str) -> &str {
    match code {
        "opening" => "Ouverture",
        "silent_text" => "Lisible sans le son",
        "keyword" => "Mot-clé du sujet",
        "duration" => "Durée",
        "loop" => "Boucle (facultatif)",
        "safe_zone" => "Zones de l'interface",
        "watermark" => "Filigrane",
        "originality" => "Originalité",
        "ai_label" => "Déclaration IA",
        other => other,
    }
}
