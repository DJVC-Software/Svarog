//! L'export sur la fenêtre jointe au serveur partagé (SV-352) : le fichier
//! qu'il écrit dure, au dire de `ffprobe`, ce que dure la timeline que
//! l'agent relit, à une trame près, et pendant qu'il s'écrit, le journal du
//! serveur compte deux suivis par seconde au plus ; un export annulé
//! n'écrit aucun fichier, et la fenêtre le dit ; un fichier déjà là n'est
//! jamais écrit. Chaque attendu vient de la session de l'agent, du disque,
//! du journal ou de `ffprobe`, jamais de la fenêtre.
//!
//! Le projet est celui de `montage.rs`, ouvert par l'agent : onze secondes
//! à 24 i/s, sa voix finissant après ses plans.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use egui_kittest::kittest::Queryable;
use svarog_media::FfmpegBinaries;
use svarog_platform::config::{Config, Sources};
use svarog_timeline::Timecode;

use super::session::Session;
use super::shared::{Shared, open, pages};
use super::shown::{Shown, listing};
use super::{Bounded, Outcome, Site, TestResult, montage};

/// Ce qu'un rendu entier du projet de test peut durer sous la charge de la
/// barrière : sous les deux minutes au bout desquelles son profil tue une
/// épreuve.
const RENDER: Duration = Duration::from_secs(90);

/// Le serveur partagé du projet de test, ouvert par l'agent, et la fenêtre
/// jointe, son projet lu.
fn joined(site: &Site, runtime: &Bounded) -> Outcome<(Shared, Session, Shown)> {
    let shared = Shared::start(site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, site)?;
    let mut shown = shared.window(runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    Ok((shared, agent, shown))
}

/// `Exporter` cliqué, puis les images qu'il faut au panneau pour se poser :
/// egui mesure une fenêtre flottante sur ses premières images, et sa
/// grille y prend la hauteur des lignes de l'image d'avant. Un clic visé
/// sur un bouton qui bouge encore tomberait à côté — une souris, elle,
/// survole avant de cliquer.
pub fn unfold(shown: &mut Shown) -> TestResult {
    shown.harness.get_by_label("Exporter").click();
    shown.until(|shown| shown.shows("Lancer"))?;
    let mut before = shown.harness.get_by_label("Lancer").rect();
    for _ in 0..64 {
        shown.harness.step();
        let now = shown.harness.get_by_label("Lancer").rect();
        if now == before {
            return Ok(());
        }
        before = now;
    }
    Err("le panneau d'export ne se pose pas".into())
}

/// `Exporter` ouvert, le préréglage de libellé `preset` coché, `file` tapé
/// dans `Fichier`, puis `Lancer`.
fn launch(shown: &mut Shown, preset: &str, file: &Path) -> TestResult {
    unfold(shown)?;
    shown.harness.get_by_label(preset).click();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    let written = file.to_str().ok_or("chemin hors UTF-8")?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .type_text(written);
    shown.harness.step();
    shown.harness.get_by_label("Lancer").click();
    shown.harness.step();
    Ok(())
}

/// La durée et la trame de la timeline que l'agent relit.
fn timeline(agent: &mut Session) -> Outcome<(Timecode, Timecode)> {
    let (timeline, _) = pages(agent)?;
    let summary = timeline.first().ok_or("aucune page")?;
    let duration: Timecode = serde_json::from_value(summary["duration"].clone())?;
    let rate = summary["frame_rate"].as_str().ok_or("cadence")?;
    let (num, den) = rate.split_once('/').ok_or("cadence")?;
    Ok((duration, Timecode::new(den.parse()?, num.parse()?)?))
}

/// La durée de `file` que `ffprobe` lit, celui que le serveur trouverait.
fn probed(runtime: &Bounded, file: &Path) -> Outcome<Timecode> {
    let env: BTreeMap<String, String> = std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into(),
                value.to_string_lossy().into(),
            )
        })
        .collect();
    let config = Config::load(&Sources { env, file: None })?;
    let binaries = runtime
        .runtime()?
        .block_on(FfmpegBinaries::discover(&config))?;
    let output = Command::new(binaries.ffprobe())
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(Timecode::from_decimal(
        String::from_utf8(output.stdout)?.trim(),
    )?)
}

/// LE CRITÈRE du fichier et celui du suivi : l'export du projet de test, du
/// panneau, écrit un fichier dont `ffprobe` lit la durée de la timeline à
/// une trame près ; le journal du serveur compte les `render_status` de la
/// fenêtre pendant l'export, deux par seconde au plus ; fini, le panneau
/// montre le fichier, et `Ouvrir le dossier` en montre le dossier.
///
/// La mutation qu'elle tue : le suivi reparti à chaque image dès sa réponse
/// (`crates/review/src/domain/export/flight.rs`), qui fait compter au
/// journal des dizaines de suivis par seconde.
#[test]
fn the_export_writes_a_file_ffprobe_reads_at_the_timeline_duration() -> TestResult {
    let site = Site::new("partage-export")?;
    if !montage::write(&site, "the_export_writes_a_file")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    let file = site.root.join("export.mp4");
    let launched = Instant::now();
    launch(&mut shown, "YouTube · 1080p", &file)?;
    shown.until_within(RENDER, |shown| shown.shows("fini"))?;
    let elapsed = launched.elapsed();
    let tracked = shared.received(&["render_status"]);
    let bound = usize::try_from(elapsed.as_millis() / 500)? + 2;
    assert!(tracked[0] <= bound, "{tracked:?} suivis en {elapsed:?}");
    let (duration, frame) = timeline(&mut agent)?;
    let read = probed(&runtime, &file)?;
    let gap = read.max(duration).checked_sub(read.min(duration))?;
    assert!(
        gap <= frame,
        "ffprobe lit {read} s, la timeline dure {duration} s"
    );
    assert!(shown.shows(file.to_str().ok_or("chemin")?));
    shown.harness.get_by_label("Ouvrir le dossier").click();
    shown.harness.step();
    assert_eq!(shown.folders.shown(), [site.root.as_path()]);
    Ok(())
}

/// LE CRITÈRE de l'arrêt : un export arrêté par l'`Annuler` du panneau
/// pendant qu'il s'écrit ne laisse aucun fichier, et la fenêtre dit
/// « annulé ». En 2160p, pour que le rendu dure bien plus que l'arrêt.
///
/// La mutation qu'elle tue : l'`Annuler` du panneau jamais remis au modèle
/// (`crates/review/src/window.rs`) ; le rendu finit, son fichier reste, et
/// la fenêtre dit « fini ».
#[test]
fn a_cancelled_export_writes_no_file_and_the_window_says_annule() -> TestResult {
    let site = Site::new("partage-export-annule")?;
    if !montage::write(&site, "a_cancelled_export_writes_no_file")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, _agent, mut shown) = joined(&site, &runtime)?;
    let file = site.root.join("annule.mp4");
    let before = listing(&site.root)?;
    launch(&mut shown, "YouTube · 4K", &file)?;
    // Mesuré, le rendu écrit son fichier : l'arrêt doit l'effacer.
    let measured = |shown: &Shown| shown.harness.query_by_label_contains(" %").is_some();
    shown.until_within(RENDER, measured)?;
    halt_button(&shown)
        .ok_or("« Annuler » absent du panneau")?
        .click();
    shown.until_within(RENDER, |shown| shown.shows("annulé"))?;
    assert_eq!(shared.received(&["render_cancel"]), [1]);
    assert!(!file.exists(), "{} écrit", file.display());
    assert_eq!(listing(&site.root)?, before);
    Ok(())
}

/// Un fichier déjà là n'est jamais demandé au serveur : le projet que
/// l'agent tient, tapé pour sortie, reste octet pour octet ce qu'il était,
/// aucun `render_start` n'arrive au serveur, et la fenêtre dit « fichier
/// existant ».
///
/// La mutation qu'elle tue : le chemin jamais regardé
/// (`crates/review/src/client/tenure.rs`) ; `render_start` part, et ffmpeg
/// écrit la vidéo par-dessus le projet.
#[test]
fn an_export_never_writes_over_a_file_already_there() -> TestResult {
    let site = Site::new("partage-export-existant")?;
    if !montage::write(&site, "an_export_never_writes_over_a_file")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, _agent, mut shown) = joined(&site, &runtime)?;
    let project = site.project();
    let before = fs::read(&project)?;
    launch(&mut shown, "YouTube · 1080p", &project)?;
    let over = |shown: &Shown| shown.shows("échec") || shown.shows("fini");
    shown.until_within(RENDER, over)?;
    assert!(
        shown.shows("fichier existant"),
        "{:?}",
        shown.harness.root()
    );
    assert_eq!(shared.received(&["render_start"]), [0]);
    assert_eq!(fs::read(&project)?, before);
    Ok(())
}

/// L'`Annuler` du panneau, sous celui de la barre qui défait ; `None` tant
/// que le panneau n'en montre pas.
fn halt_button(shown: &Shown) -> Option<egui_kittest::Node<'_>> {
    let nodes: Vec<_> = shown.harness.query_all_by_label("Annuler").collect();
    if nodes.len() < 2 {
        return None;
    }
    let top = |node: &egui_kittest::Node<'_>| node.rect().top();
    nodes.into_iter().max_by(|a, b| top(a).total_cmp(&top(b)))
}
