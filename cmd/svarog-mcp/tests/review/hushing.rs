//! « Couper les silences » depuis la fenêtre (SV-429), sur le vrai
//! `svarog-mcp` : une voix de test — un la coupé de deux pauses, 1,5 s
//! puis 2 s — générée par `lavfi` sous la racine, posée seule de 0 à 10 s
//! sur Voix, à 24 i/s. La fenêtre demande ses silences, montre les deux
//! coupes, et « Appliquer » les retire en un seul pas d'historique.
//!
//! Les attendus se comptent en trames depuis la voix : la pause [2, 3,5)
//! moins un dixième de chaque côté, [2,1, 3,4), est la coupe des trames 51
//! à 81 ; la pause [5, 7), [5,1, 6,9), celle des trames 123 à 165. Trente
//! et quarante-deux trames retirées : la voix passe de 240 trames à 168,
//! de 10 s à 7 s.

use std::error::Error as StdError;
use std::process::Command;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use super::author::Author;
use super::hand::{on, press, release};
use super::montage::{import, track, written};
use super::patience::answered;
use super::shown::Shown;
use super::written::{self as read, rows};
use super::{Bounded, Site, TestResult};

/// Un la à 440 Hz, muet sur [2, 3,5) et sur [5, 7).
const VOICE: &str = "aevalsrc=exprs='0.5*sin(2*PI*440*t)*(lt(t\\,2)+between(t\\,3.5\\,5)\
+gte(t\\,7))':s=48000:d=10";

/// La fenêtre capturée, en points : assez large pour l'inspecteur.
pub const SCREEN: [f32; 2] = [1600.0, 900.0];

/// Écrit sous `site` le projet de la voix, fermé ; `false` sans ffmpeg
/// hors de `SVAROG_REQUIRE_FFMPEG`.
pub fn spoken(site: &Site) -> Result<bool, Box<dyn StdError>> {
    let file = site.root.join("parole.wav");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", VOICE])
        .arg(&file)
        .status();
    match made {
        Ok(status) if status.success() => {}
        _ if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_none() => return Ok(false),
        other => return Err(format!("ffmpeg n'a pas écrit la voix : {other:?}").into()),
    }
    let mut author = Author::start(site, "parole.log")?;
    let project = json!({
        "path": written(&site.project())?,
        "name": "Silences",
        "frame_rate": "24/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    author.call("project_new", &project)?;
    let lane = track(&mut author, "audio", "Voix")?;
    let media = import(&mut author, site, "parole.wav")?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": "10/1" });
    let take = json!({ "op": "insert", "track_id": lane, "at": "0/1", "source": source });
    author.call("timeline_edit", &take)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()?;
    Ok(true)
}

/// La fenêtre large sur le projet de `site`, dans `builder`, la voix
/// choisie et ses silences demandés au serveur.
pub fn hushed(
    site: &Site,
    runtime: &Bounded,
    builder: egui_kittest::HarnessBuilder<Option<svarog_review::Window>>,
) -> Result<Shown, Box<dyn StdError>> {
    let mut shown = Shown::built(site, site.server(), runtime, builder)?;
    shown.until_shown("Voix")?;
    let voice = on(&shown, "Voix", 60.0)?;
    press(&mut shown, voice, &[]);
    release(&mut shown, voice);
    shown.harness.step();
    click(&mut shown, "Couper les silences")?;
    answered(&mut shown)?;
    shown.harness.run_steps(3);
    Ok(shown)
}

/// Un clic sur le bouton `label`, amené dans la vue de l'inspecteur.
pub fn click(shown: &mut Shown, label: &str) -> TestResult {
    for _ in 0..2 {
        button(shown, label)?.scroll_to_me();
        shown.harness.run_steps(10);
    }
    button(shown, label)?.click();
    shown.harness.run_steps(2);
    Ok(())
}

/// Le dernier bouton qui porte `label`.
fn button<'s>(shown: &'s Shown, label: &'s str) -> Result<egui_kittest::Node<'s>, String> {
    let node = shown
        .harness
        .query_all_by_label(label)
        .rfind(|node| node.accesskit_node().role() == Role::Button);
    node.ok_or_else(|| format!("« {label} » absent"))
}

/// Les cases des coupes proposées : leurs libellés.
pub fn proposed(shown: &Shown) -> Vec<String> {
    let nodes = shown.harness.query_all_by_role(Role::CheckBox);
    let labels = nodes.filter_map(|node| node.accesskit_node().label());
    labels.filter(|label| label.contains("silence")).collect()
}

/// La mutation qu'elle tue : des coupes calculées sans la marge, hors
/// trame, ou jouées du début vers la fin, chacune avançant les suivantes
/// sous l'intervalle qu'elles visaient.
#[test]
fn the_silences_cut_from_the_window_shorten_the_voice_by_their_length() -> TestResult {
    let site = Site::new("silences")?;
    if !spoken(&site)? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let builder = Harness::builder().with_size(vec2(SCREEN[0], SCREEN[1]));
    let mut shown = hushed(&site, &runtime, builder)?;
    assert_eq!(
        proposed(&shown),
        [
            "00:00:02.125 · 00:00:01.250 · silence",
            "00:00:05.125 · 00:00:01.750 · silence"
        ]
    );
    click(&mut shown, "Appliquer")?;
    answered(&mut shown)?;
    let written = read::read(&site)?;
    let cut = rows(&[
        ["Voix", "parole.wav", "0/1", "17/8"],
        ["Voix", "parole.wav", "17/8", "31/8"],
        ["Voix", "parole.wav", "31/8", "7/1"],
    ]);
    assert_eq!(written.clips, cut);
    Ok(())
}
