//! Le panneau d'export (SV-352), contre le bouchon : les préréglages que le
//! schéma de `render_start` publie, l'export lancé, suivi jusqu'à sa fin, et
//! son dossier montré ; l'image que le suivi demande à egui ; l'arrêt ; un
//! fichier refusé avant tout appel, et un refus du serveur dit tel qu'il
//! l'écrit.
//!
//! Le panneau s'ouvre sur l'écran étroit du harnais. Le suivi part à son
//! rythme sur l'horloge d'egui : les images s'y enchaînent sans attendre de
//! réponse, chacune un soixante-quatrième de seconde.

use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::following::{FRAME_TIME, repaint_delay};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::{PATIENCE, outcome};
use crate::client::tests::exporting::{RENDER, cancelled, done, exporting, page};
use crate::client::tests::stub::Reply;
use crate::window::Reveal;

/// Les images au plus qu'une épreuve joue : dix secondes de l'horloge
/// d'egui.
const FRAMES: usize = 640;

/// Le gestionnaire de fichiers de l'épreuve : il note chaque dossier qu'on
/// lui demande de montrer, et n'ouvre rien.
#[derive(Debug, Default)]
pub(super) struct Folders(Mutex<Vec<PathBuf>>);

impl Folders {
    /// Chaque dossier demandé, dans l'ordre.
    fn shown(&self) -> Vec<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Reveal for Folders {
    fn reveal(&self, folder: &Path) -> io::Result<()> {
        let mut shown = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        shown.push(folder.to_path_buf());
        Ok(())
    }
}

/// Le fichier d'export de l'épreuve, absolu sur les trois OS.
pub(super) fn file() -> PathBuf {
    env::temp_dir().join("Rendus").join("export.mp4")
}

/// Les arguments de chaque appel de `tool` que le bouchon a reçu.
pub(super) fn calls(shown: &Shown, tool: &str) -> Vec<Value> {
    let record = shown.stub.record();
    let named = |(_, params): &&(String, Value)| params["name"] == tool;
    let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
    record
        .requests
        .iter()
        .filter(named)
        .map(arguments)
        .collect()
}

/// Un clic sur `label`, puis l'image qui le lit.
pub(super) fn click(shown: &mut Shown, label: &str) {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
}

/// `Exporter` cliqué sur la scène lue, et les images qu'il faut au
/// panneau pour paraître : egui mesure une fenêtre flottante sur une image
/// où elle ne se montre pas.
pub(super) fn unfolded(shown: &mut Shown) -> TestResult {
    shown.until_shown("Voix")?;
    click(shown, "Exporter");
    ticked(shown, |shown| shown.shows("Lancer"))
}

/// Le panneau ouvert sur la scène lue, `file` tapé dans `Fichier`.
pub(super) fn opened(shown: &mut Shown, file: &str) -> TestResult {
    unfolded(shown)?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .type_text(file);
    shown.harness.step();
    Ok(())
}

/// Une image après l'autre, sans attendre de réponse plus d'un instant,
/// jusqu'à ce que `done` soit vrai de la fenêtre.
pub(super) fn ticked(shown: &mut Shown, done: impl Fn(&Shown) -> bool) -> TestResult {
    for _ in 0..FRAMES {
        shown.harness.step();
        if done(shown) {
            return Ok(());
        }
        // Le bouchon retient chaque réponse 20 ms : l'image suivante
        // attend la sienne, et part sans elle au-delà.
        let _ = shown.rings.recv_timeout(Duration::from_millis(5));
    }
    Err(format!("jamais vu : {:?}", shown.harness.root()).into())
}

/// Le critère des préréglages : le panneau offre ceux que le schéma de
/// `render_start` publie, et aucun autre.
///
/// La mutation qu'elle tue, dans `domain.rs` : les préréglages de
/// `tools/list` jamais gardés.
#[test]
fn the_panel_offers_the_presets_the_schema_of_render_start_publishes() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, exporting)?;
    unfolded(&mut shown)?;
    for preset in ["brouillon", "maître"] {
        assert!(shown.shows(preset), "{preset} : {:?}", shown.harness.root());
    }
    assert!(!shown.shows("youtube_1080p"));
    Ok(())
}

/// Le critère de l'export : `Lancer` envoie `render_start` du préréglage
/// choisi vers le fichier tapé ; le suivi le dit fini, avec sa durée ; et
/// `Ouvrir le dossier` montre le dossier du fichier.
///
/// Les mutations qu'elle tue, dans `window/export.rs` : le préréglage
/// choisi jamais envoyé, le premier partant à sa place ; le fichier
/// montré à la place de son dossier.
#[test]
fn lancer_exports_the_chosen_preset_to_the_typed_file_and_shows_it_done() -> TestResult {
    fn finishing(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let tracked = seen
            .iter()
            .filter(|(_, params)| params["name"] == "render_status")
            .count();
        match params["name"].as_str() {
            Some("render_status") if tracked >= 2 => page(&done()),
            _ => exporting(method, params),
        }
    }
    let mut shown = Shown::seeing(finishing)?;
    let file = file();
    opened(&mut shown, file.to_str().ok_or("chemin hors UTF-8")?)?;
    click(&mut shown, "maître");
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| shown.shows("fini"))?;
    let order = json!({ "output": file.to_str(), "preset": "maître" });
    assert_eq!(calls(&shown, "render_start"), [order]);
    assert_eq!(calls(&shown, "render_status").len(), 3);
    for label in [file.to_str().ok_or("chemin")?, "00:00:10.500"] {
        assert!(shown.shows(label), "{label} : {:?}", shown.harness.root());
    }
    click(&mut shown, "Ouvrir le dossier");
    let folder = file.parent().ok_or("dossier")?;
    assert_eq!(shown.folders.shown(), [folder]);
    // SV-367 : `Publier` rend le fichier exporté, une fois, pour Comptes.
    click(&mut shown, "Publier");
    let window = shown.harness.state_mut().as_mut().ok_or("fenêtre")?;
    assert_eq!(window.take_published(), Some(crate::Handoff::File(file)));
    assert_eq!(window.take_published(), None);
    Ok(())
}

/// Le critère de l'arrêt : `Annuler` du panneau envoie `render_cancel` du
/// rendu en cours, le suivi continue jusqu'à son état final, et le panneau
/// dit « annulé ».
///
/// La mutation qu'elle tue, dans `domain/export/flight.rs` : le suivi
/// arrêté dès l'arrêt demandé, le panneau restant sur « arrêt ».
#[test]
fn annuler_halts_the_render_and_the_panel_says_annule() -> TestResult {
    fn halting(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let halted = seen
            .iter()
            .any(|(_, params)| params["name"] == "render_cancel");
        match params["name"].as_str() {
            Some("render_status") if halted => page(&cancelled()),
            _ => exporting(method, params),
        }
    }
    let mut shown = Shown::seeing(halting)?;
    let file = file();
    opened(&mut shown, file.to_str().ok_or("chemin hors UTF-8")?)?;
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| shown.shows("42 %"))?;
    // Deux « Annuler » : celui de la barre défait, celui du panneau, sous
    // elle, arrête l'export.
    let nodes = shown.harness.query_all_by_label("Annuler");
    let lowest = nodes.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    lowest.ok_or("« Annuler » absent du panneau")?.click();
    ticked(&mut shown, |shown| shown.shows("annulé"))?;
    assert_eq!(
        calls(&shown, "render_cancel"),
        [json!({ "render_id": RENDER })]
    );
    assert!(calls(&shown, "timeline_undo").is_empty());
    Ok(())
}

/// L'instant où la fenêtre suivra l'export ; `None` sans suivi qui attende
/// son rythme, pendant un appel d'export en vol notamment.
fn due(shown: &Shown) -> Option<Duration> {
    let window = shown.harness.state().as_ref()?;
    window.review.track_due()
}

/// Un suivi que son rythme retient demande à egui l'image où il partira :
/// une fenêtre immobile ne dessine pas, et le rendu ne se suivrait sinon
/// qu'au prochain mouvement de souris. Le suivi part une demi-seconde
/// après l'image qui lit la réponse de `render_start`, trente-deux images
/// plus tard ; à l'image d'après, où rien n'arrive, la fenêtre demande les
/// trente et une qui restent, qu'egui avance d'une image pour ne pas les
/// dépasser. L'image qui lit la réponse suit le clic sur `Lancer`, et egui
/// y demande encore une image pour ce clic : elle ne dit rien du suivi.
///
/// La mutation qu'elle tue, dans `window/pace.rs` : aucune image demandée
/// pour le suivi, qui n'attend plus que les gestes du propriétaire.
#[test]
fn a_track_held_back_asks_egui_for_the_frame_it_will_leave_at() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, exporting)?;
    let file = file();
    opened(&mut shown, file.to_str().ok_or("chemin hors UTF-8")?)?;
    while shown.rings.try_recv().is_ok() {}
    click(&mut shown, "Lancer");
    shown.rings.recv_timeout(PATIENCE)?;
    shown.harness.step();
    assert!(shown.shows("en attente"), "{:?}", shown.harness.root());
    shown.harness.step();
    assert_eq!(repaint_delay(&shown), Some(FRAME_TIME * 30));
    let mut waited = 1;
    while due(&shown).is_some() && waited < FRAMES {
        shown.harness.step();
        waited += 1;
    }
    assert_eq!(waited, 32, "suivi ailleurs qu'à l'image demandée");
    Ok(())
}

/// Un fichier relatif est refusé sur le panneau, en constat court, et
/// aucun appel ne part.
///
/// La mutation qu'elle tue, dans `window/export.rs` : le refus du fichier
/// jamais dit.
#[test]
fn a_relative_file_is_refused_on_the_panel_before_any_call() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, exporting)?;
    opened(&mut shown, "export.mp4")?;
    click(&mut shown, "Lancer");
    assert!(shown.shows("chemin relatif : export.mp4"));
    assert!(calls(&shown, "render_start").is_empty());
    Ok(())
}

/// Un lancement refusé se dit tel que le serveur l'écrit, son code puis
/// son message, sous « échec ».
///
/// La mutation qu'elle tue, dans `window/export.rs` : le refus d'un export
/// jamais dit.
#[test]
fn a_refused_start_is_told_word_for_word() -> TestResult {
    fn outside(method: &str, params: &Value) -> Reply {
        let refusal = json!({ "code": "path_outside_roots",
                              "message": "chemin hors des racines du serveur", "details": null });
        match params["name"].as_str() {
            Some("render_start") => outcome(&refusal, true),
            _ => exporting(method, params),
        }
    }
    let mut shown = Shown::new(Mode::Serve, outside)?;
    let file = file();
    opened(&mut shown, file.to_str().ok_or("chemin hors UTF-8")?)?;
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| shown.shows("échec"))?;
    for label in ["path_outside_roots", "chemin hors des racines du serveur"] {
        assert!(shown.shows(label), "{label} : {:?}", shown.harness.root());
    }
    Ok(())
}
