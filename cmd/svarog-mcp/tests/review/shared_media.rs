//! Les médias depuis la fenêtre jointe au serveur partagé (SV-350) : un
//! fichier déposé sur elle entre au projet, un fichier hors des racines du
//! serveur y est refusé mot pour mot sous son nom, un média de la liste
//! porté sur V1 s'y insère d'une seule écriture, qu'« Annuler » défait, et
//! porté sur la piste de titres n'écrit rien. Chaque attendu vient de la
//! session de l'agent, jamais de la fenêtre.
//!
//! Le projet est celui de `montage.rs` : sur V1, plan1 de 0 à 3 s, plan2
//! de 3 à 6 s, plan3 de 6 à 9 s ; à 40 pixels par seconde depuis le repère
//! de l'instant zéro de la règle, 4 s tombent à 160 pixels. Le serveur a
//! pour seule racine celle du site (`shared.rs`) : le dossier du site, qui
//! la contient, est dehors.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use egui::{DroppedFile, Pos2, Rect};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::patience::{answered, busy, patiently, rendered};
use super::session::Session;
use super::shared::{Shared, open, pages};
use super::shared_title::{button, ruler_zero};
use super::shown::Shown;
use super::{Bounded, Outcome, Site, TestResult, montage};

/// Un fichier déposé sur la fenêtre, tel qu'eframe le remet : son chemin.
#[derive(Debug)]
struct File(PathBuf);

impl DroppedFile for File {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("jamais lu".to_owned())
    }
}

/// Deux secondes d'un sinus de 660 Hz, écrites en `path` par le ffmpeg de
/// `just fixtures` : un média que le projet de test ne porte pas.
fn tone(path: &Path) -> TestResult {
    let ffmpeg = std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", "sine=frequency=660:sample_rate=48000"])
        .args(["-t", "2", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(path)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!("ffmpeg {} :\n{stderr}", output.status).into())
}

/// Le serveur partagé du projet de test, ouvert par l'agent, et la fenêtre
/// jointe sur un écran large, qui le montre.
fn joined(site: &Site, runtime: &Bounded) -> Outcome<(Shared, Session, Shown)> {
    let shared = Shared::start(site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, site)?;
    let mut shown = shared.wide_window(runtime, site.project())?;
    shown.until_shown("Médias")?;
    Ok((shared, agent, shown))
}

/// Le fichier `path` déposé sur la fenêtre, à l'image suivante.
fn drop_file(shown: &mut Shown, path: PathBuf) {
    let file = Arc::new(File(path));
    shown.harness.input_mut().dropped_files.push(file);
    shown.harness.step();
}

/// Chaque média que l'agent relit par `media_list`.
fn catalogue(agent: &mut Session) -> Outcome<Vec<Value>> {
    let (_, media) = pages(agent)?;
    let rows = media.iter().filter_map(|page| page["media"].as_array());
    Ok(rows.flatten().cloned().collect())
}

/// Le nom de fichier de chaque média que l'agent relit.
fn listed(agent: &mut Session) -> Outcome<Vec<String>> {
    let names = catalogue(agent)?.into_iter();
    Ok(names
        .filter_map(|row| row["file_name"].as_str().map(str::to_owned))
        .collect())
}

/// Le clip que l'agent relit à la position `at`, sur toute piste.
fn clip_at(agent: &mut Session, at: &str) -> Outcome<Option<Value>> {
    let (timeline, _) = pages(agent)?;
    let mut clips = timeline.iter().filter_map(|page| page["clips"].as_array());
    let found = clips.find_map(|page| page.iter().find(|clip| clip["position"] == at));
    Ok(found.cloned())
}

/// Le plus à gauche des nœuds `label` : la ligne d'un média dans la liste,
/// ou le nom d'une piste dans la colonne de la timeline.
pub fn leftmost(shown: &Shown, label: &str) -> Outcome<Rect> {
    let nodes = shown.harness.query_all_by_label(label);
    let left = nodes.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    Ok(left.ok_or_else(|| format!("« {label} » absent"))?.rect())
}

/// Le média `label` porté de sa ligne dans la liste jusqu'à `x` pixels du
/// bord gauche du temps sur la piste `lane`, puis déposé là ; puis les
/// images où son écriture part et revient.
fn carry_onto(shown: &mut Shown, label: &str, lane: &str, x: f32) -> TestResult {
    let from = leftmost(shown, label)?.center();
    let row = leftmost(shown, lane)?.center().y;
    let to = Pos2::new(ruler_zero(shown)?.left() + x, row);
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.hover_at(to);
    shown.harness.step();
    shown.harness.step();
    shown.harness.drop_at(to);
    shown.harness.step();
    answered(shown)
}

/// LE CRITÈRE de l'import : `depot.wav`, écrit sous la racine du serveur
/// puis déposé sur la fenêtre, entre au projet, et l'agent le relit dans
/// sa liste des médias ; `dehors.wav`, hors de la racine, est refusé, et la
/// fenêtre dit son nom puis le refus que l'agent obtient du même
/// `media_import`, son code et son message, mot pour mot.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/import.rs` : le
/// chemin envoyé sous le champ `file`, que le serveur refuse.
#[test]
fn a_dropped_file_enters_the_list_the_agent_reads_and_one_outside_is_refused_as_written()
-> TestResult {
    let site = Site::new("partage-depot")?;
    if !montage::write(&site, "a_dropped_file_enters_the_list")? {
        return Ok(());
    }
    let (inside, outside) = (site.root.join("depot.wav"), site.dir.join("dehors.wav"));
    tone(&inside)?;
    fs::copy(&inside, &outside)?;
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    drop_file(&mut shown, inside);
    patiently(&mut shown, |shown| shown.shows("depot.wav") && !busy(shown))?;
    assert!(listed(&mut agent)?.contains(&"depot.wav".to_owned()));
    let path = outside.to_str().ok_or("chemin hors UTF-8")?;
    let refused = agent.call("media_import", &json!({ "path": path }))?;
    let refusal = &refused["structuredContent"];
    let code = refusal["code"].as_str().ok_or("code absent")?;
    let message = refusal["message"].as_str().ok_or("message absent")?;
    drop_file(&mut shown, outside);
    patiently(&mut shown, |shown| shown.shows(code) && !busy(shown))?;
    for said in ["dehors.wav", code, message] {
        assert!(shown.shows(said), "{said} : {:?}", shown.harness.root());
    }
    assert!(!listed(&mut agent)?.contains(&"dehors.wav".to_owned()));
    rendered(&shared, &mut shown)
}

/// LE CRITÈRE du dépôt sur une piste : plan2 porté de la liste sur V1 à
/// 160 pixels est relu par l'agent sur V1 en 4 s, lu de zéro sur la durée
/// que `media_list` lui donne de plan2 ; une seule écriture part, et
/// « Annuler » la défait : l'agent ne relit plus rien en 4 s, et plan2 de
/// nouveau de 3 s à 6 s.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/write/request.rs` :
/// l'instant de l'insertion écrit sous le champ `position`, que le serveur
/// refuse.
#[test]
fn plan2_carried_onto_v1_at_four_seconds_is_reread_there_by_the_agent_and_undone() -> TestResult {
    let site = Site::new("partage-pose")?;
    if !montage::write(&site, "plan2_carried_onto_v1")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    let media = catalogue(&mut agent)?;
    let plan2 = media.iter().find(|row| row["file_name"] == "plan2.mp4");
    let plan2 = plan2.ok_or("plan2.mp4 absent du catalogue")?.clone();
    let (summary, _) = pages(&mut agent)?;
    let v1 = summary.first().ok_or("aucune page")?["tracks"][0].clone();
    assert_eq!(v1["name"], "V1");
    carry_onto(&mut shown, "plan2.mp4", "V1", 160.0)?;
    let laid = clip_at(&mut agent, "4/1")?.ok_or("aucun clip relu en 4 s")?;
    let read = [&laid["track_id"], &laid["media_id"], &laid["duration"]];
    assert_eq!(read, [&v1["track_id"], &plan2["id"], &plan2["duration"]]);
    let source = [&laid["source"]["start"], &laid["source"]["duration"]];
    assert_eq!(source, [&json!("0/1"), &plan2["duration"]]);
    assert_eq!(shared.received(&["timeline_edit"]), [1]);
    button(&mut shown, "Annuler")?;
    assert_eq!(clip_at(&mut agent, "4/1")?, None);
    let back = clip_at(&mut agent, "3/1")?.ok_or("plan2 absent en 3 s")?;
    let back = [&back["media_id"], &back["duration"]];
    assert_eq!(back, [&plan2["id"], &json!("3/1")]);
    assert_eq!(shared.received(&["timeline_edit", "timeline_undo"]), [1, 1]);
    rendered(&shared, &mut shown)
}

/// Plan2 porté de la liste sur Titres, la piste de titres, à 160 pixels,
/// puis déposé : rien ne part, et l'agent ne relit aucun clip en 4 s, ni
/// aucun sur Titres.
///
/// La mutation qu'elle tue, dans `crates/review/src/domain/grip/carry.rs` :
/// la nature de la piste jamais lue ; l'insertion part, et le serveur
/// l'écrit sur Titres.
#[test]
fn plan2_carried_onto_the_title_track_writes_nothing_the_agent_reads() -> TestResult {
    let site = Site::new("partage-pose-titres")?;
    if !montage::write(&site, "plan2_carried_onto_the_title_track")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    carry_onto(&mut shown, "plan2.mp4", "Titres", 160.0)?;
    assert_eq!(shared.received(&["timeline_edit"]), [0]);
    assert_eq!(clip_at(&mut agent, "4/1")?, None);
    let (summary, _) = pages(&mut agent)?;
    let tracks = summary.first().ok_or("aucune page")?["tracks"].clone();
    let tracks = tracks.as_array().ok_or("pistes absentes")?;
    let titles = tracks.iter().find(|track| track["name"] == "Titres");
    assert_eq!(titles.ok_or("Titres absente")?["clip_count"], 0);
    rendered(&shared, &mut shown)
}
