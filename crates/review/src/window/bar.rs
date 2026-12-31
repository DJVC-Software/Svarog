//! La barre du projet, en haut de l'écran (SV-349) : le nom du projet,
//! puis son cadre, sa cadence et sa durée, ce que le dernier appel laisse
//! à dire, et à droite `Exporter` (SV-352), `Titre`, `Annuler`, `Rétablir`
//! et `Relire`. Après les données du projet, `?` ouvre l'aide des
//! raccourcis (SV-398, `help.rs`) : à gauche de ce qui est dit, il laisse
//! ce qui est dit juste devant les boutons.
//!
//! **`Titre` pose un calque à la tête de lecture** (SV-351), sur la
//! première piste de titres : inactif sans piste de titres, la fenêtre
//! n'en créant pas (`domain/edit/title.rs`).
//!
//! **`Annuler` et `Rétablir` sont deux icônes** (SV-410, `history.rs`),
//! et `Exporter`, l'action que l'écran attend, est au bord droit.
//!
//! **`Annuler` et `Rétablir` suivent l'historique du serveur**, pas celui
//! de la fenêtre : actifs quand le rang lu dit qu'il y a de quoi défaire
//! ou refaire, que l'opération vienne de l'agent ou de la fenêtre. En
//! attache enfant, l'historique naît vide à chaque échange, et ils restent
//! inactifs (`domain/scene/facts.rs`). Comme « Relire », ils attendent
//! qu'aucun appel ne soit en vol ni aucun geste tenu : la scène relue
//! remplacerait celle sur laquelle un geste se calcule.
//!
//! **Une pastille sur `Exporter` compte les alertes** du dernier contrôle
//! du mix (SV-450, `checks.rs`) : un rappel avant d'exporter, jamais un
//! verrou.
//!
//! **Ce qui est dit se dit ici**, juste avant les boutons : un refus tel
//! que le serveur ou sa porte l'écrit, son code puis son message, ou le
//! constat d'un état qui ne vient pas de lui ; puis « non relu » et ce qui
//! a empêché la relecture d'une écriture (`domain/desk.rs`). D'un dépôt de
//! fichiers, chaque fichier qui n'est pas entré se nomme avant son refus
//! (SV-350).
//!
//! **Le nom et les données du projet n'y sont qu'une fois une scène lue.**
//! Avant, la fenêtre n'a pas de projet à nommer, et un refus d'attache se
//! montre seul, tel que le serveur l'écrit, avec « Relire ».

mod history;

use egui::{
    Align, Align2, Button, CornerRadius, FontId, Id, Layout, Rect, RichText, Sense, Ui, WidgetInfo,
    WidgetType, vec2,
};
use svarog_timeline::{FrameRate, TrackKind};

use super::style::{self, MUTED, TOLD};
use super::{Ask, help, stills};
use crate::domain::{Desk, Edit, Facts, Phase, Refusal, Said};

/// Le bouton qui relit le projet.
const REREAD: &str = "Relire";
/// Le bouton qui défait la dernière opération.
const UNDO: &str = "Annuler";
/// Le bouton qui refait la dernière opération défaite.
const REDO: &str = "Rétablir";
/// Le bouton qui pose un titre à la tête de lecture.
const TITLE: &str = "Titre";
/// Le bouton qui ouvre ou referme le panneau d'export (SV-352).
const EXPORT: &str = "Exporter";

/// La barre de `phase`, sous le nom `title`, `holding` vrai si un geste
/// est tenu ; et ce qu'un de ses boutons demande.
pub(super) fn show(ui: &mut Ui, title: &str, phase: &Phase, holding: bool) -> Option<Ask> {
    ui.horizontal(|ui| {
        if let Phase::Attached(desk) = phase {
            ui.label(RichText::new(title).size(15.0).strong());
            facts(ui, desk.scene().facts());
            help::button(ui);
        }
        if let Some(label) = phase.label() {
            ui.label(RichText::new(label).color(MUTED));
        }
        told(ui, phase);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            buttons(ui, phase, holding)
        })
        .inner
    })
    .inner
}

/// Le cadre, la cadence et la durée du projet.
fn facts(ui: &mut Ui, facts: &Facts) {
    let size = format!("{} × {}", facts.resolution.width, facts.resolution.height);
    for value in [size, rate(facts.frame_rate), facts.duration.to_string()] {
        ui.separator();
        ui.label(RichText::new(value).color(MUTED));
    }
}

/// `rate` en images par seconde, à la virgule ; un flottant d'affichage
/// seulement, la cadence restant rationnelle partout ailleurs.
pub(super) fn rate(rate: FrameRate) -> String {
    let (num, den) = (rate.num().get(), rate.den().get());
    if den == 1 {
        return format!("{num} i/s");
    }
    let shown = format!("{:.3}", f64::from(num) / f64::from(den));
    let shown = shown.trim_end_matches('0').trim_end_matches('.');
    format!("{} i/s", shown.replace('.', ","))
}

/// Les boutons, de droite à gauche : « Exporter » sur une scène montrée,
/// puis « Relire », « Titre », et les icônes « Rétablir » et « Annuler ».
/// « Exporter » n'ouvre qu'un panneau : il ne dépend d'aucun appel en vol.
fn buttons(ui: &mut Ui, phase: &Phase, holding: bool) -> Option<Ask> {
    match phase {
        Phase::Refused(_) | Phase::Moved | Phase::Exists => reread(ui, true).then_some(Ask::Reread),
        Phase::Attached(desk) => {
            let free = !desk.busy() && !holding;
            let button = ui.add(style::primary(EXPORT));
            if let Some(checked) = desk.checked() {
                badge(ui, button.rect, checked.count);
            }
            let export = button.clicked().then_some(Ask::Exporter);
            ui.separator();
            let asked = reread(ui, free).then_some(Ask::Reread);
            let titled = title(ui, desk, free);
            ui.separator();
            let walked = walk(ui, desk, free);
            asked.or(walked).or(titled).or(export)
        }
        Phase::Detached
        | Phase::Attaching(_)
        | Phase::Unexpected
        | Phase::Lost
        | Phase::Denied(_) => None,
    }
}

/// La pastille du contrôle du mix (SV-450) au coin haut droit de
/// `button` : le nombre d'alertes, sur la teinte des constats ; aucune
/// sans alerte. Elle ne prend pas le clic : l'export part comme avant.
fn badge(ui: &Ui, button: Rect, count: usize) {
    if count == 0 {
        return;
    }
    let center = button.right_top() + vec2(-2.0, 2.0);
    let shown = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };
    // Trois caractères au plus, « 99+ » : une largeur par longueur.
    let width = [16.0, 16.0, 20.0, 26.0][shown.len().min(3)];
    let place = Rect::from_center_size(center, vec2(width, 16.0));
    let painter = ui.painter();
    painter.rect_filled(place, CornerRadius::same(8), TOLD);
    let font = FontId::proportional(style::DETAIL);
    painter.text(
        place.center(),
        Align2::CENTER_CENTER,
        shown,
        font,
        style::BAR,
    );
    let label = format!(
        "{count} alerte{} du contrôle du mix",
        if count > 1 { "s" } else { "" }
    );
    let response = ui.interact(place, Id::new("pastille-exporter"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
    response.on_hover_text(label);
}

/// « Rétablir » puis « Annuler », chacun actif si l'historique de la scène
/// a de quoi le faire et que `free` le permet.
fn walk(ui: &mut Ui, desk: &Desk, free: bool) -> Option<Ask> {
    let history = &desk.scene().facts().history;
    let hint = |label: &str, keys: &str, op: Option<&String>| match op {
        Some(op) => format!("{label} {op} ({keys})"),
        None => format!("{label} ({keys})"),
    };
    let redo_hint = hint(REDO, "Ctrl+Maj+Z", history.redo.as_ref());
    let redo = history::arrow(ui, (REDO, redo_hint), false, free && history.redo.is_some());
    let undo_hint = hint(UNDO, "Ctrl+Z", history.undo.as_ref());
    let undo = history::arrow(ui, (UNDO, undo_hint), true, free && history.undo.is_some());
    if undo {
        Some(Ask::Write(Edit::undo()))
    } else {
        redo.then(|| Ask::Write(Edit::redo()))
    }
}

/// « Titre », actif si la scène porte une piste de titres, où
/// [`Edit::title`] pose le calque, et que `free` le permet.
fn title(ui: &mut Ui, desk: &Desk, free: bool) -> Option<Ask> {
    let lanes = desk.scene().lanes();
    let titled = lanes.iter().any(|lane| lane.kind == TrackKind::Text);
    let button = ui.add_enabled(free && titled, Button::new(TITLE));
    button.clicked().then_some(Ask::Title)
}

/// « Relire », actif si `enabled` ; vrai s'il vient d'être cliqué.
fn reread(ui: &mut Ui, enabled: bool) -> bool {
    ui.add_enabled(enabled, Button::new(REREAD)).clicked()
}

/// Ce que la phase laisse à dire : un refus d'attache ou de la porte, ou
/// ce que le dernier appel du bureau laisse à dire.
fn told(ui: &mut Ui, phase: &Phase) {
    match phase {
        Phase::Refused(refusal) | Phase::Denied(refusal) => refused(ui, refusal),
        Phase::Attached(desk) => {
            if let Some(said) = desk.said() {
                tell(ui, said);
            }
            if let Some(unread) = desk.unread() {
                ui.label(RichText::new(Desk::UNREAD).color(TOLD));
                tell(ui, unread);
            }
            if let Some(note) = desk.note() {
                stills::noted(ui, note);
            }
        }
        Phase::Detached
        | Phase::Attaching(_)
        | Phase::Unexpected
        | Phase::Moved
        | Phase::Exists
        | Phase::Lost => {}
    }
}

/// Ce qu'un appel laisse à dire, écriture, relecture ou export : un refus
/// tel que le serveur l'écrit, ou le constat de la fenêtre ; d'un dépôt,
/// le nom de chaque fichier qui n'est pas entré, puis ce qui en est dit
/// (SV-350).
pub(super) fn tell(ui: &mut Ui, said: &Said) {
    match said {
        Said::Refused(refusal) => refused(ui, refusal),
        Said::Unimported(files) => {
            for file in files {
                ui.label(RichText::new(&file.name).color(TOLD));
                tell(ui, &file.said);
            }
        }
        Said::Stale
        | Said::Exists
        | Said::Unexpected
        | Said::Unsent(_)
        | Said::Skipped
        | Said::Unsaved => {}
    }
    if let Some(label) = said.label() {
        ui.label(RichText::new(label).color(TOLD));
    }
}

/// Un refus, son code puis son message, sans un mot ajouté.
fn refused(ui: &mut Ui, refusal: &Refusal) {
    ui.label(RichText::new(&refusal.code).color(TOLD).strong());
    ui.label(RichText::new(&refusal.message).color(TOLD));
}

#[cfg(test)]
mod tests {
    use svarog_timeline::FrameRate;

    use super::rate;

    #[test]
    fn a_whole_rate_reads_in_frames_per_second_and_a_ntsc_rate_at_the_comma() {
        let whole = FrameRate::new(24, 1).ok();
        let ntsc = FrameRate::new(30_000, 1_001).ok();
        assert_eq!(whole.map(rate).as_deref(), Some("24 i/s"));
        assert_eq!(ntsc.map(rate).as_deref(), Some("29,97 i/s"));
    }
}
