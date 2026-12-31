//! La fenêtre qui perd son serveur : le processus de `svarog-mcp` tué
//! pendant qu'elle montre le projet qu'il a ouvert.

use std::error::Error as StdError;
use std::process::Command;

use egui::CursorIcon;
use egui_kittest::kittest::Queryable;

use super::shown::{Shown, listing};
use super::{Bounded, Site, TestResult, author};

/// Le constat de la fenêtre sans serveur.
const LOST: &str = "serveur perdu";

/// La commande qui tue `pid` sur-le-champ, sans lui laisser écrire ni
/// réponse ni fin de session : un serveur qui plante, pas un serveur qu'on
/// ferme.
#[cfg(windows)]
fn killer(pid: u32) -> Command {
    let mut command = Command::new("taskkill");
    command.args(["/F", "/PID", &pid.to_string()]);
    command
}

#[cfg(unix)]
fn killer(pid: u32) -> Command {
    let mut command = Command::new("kill");
    command.args(["-KILL", &pid.to_string()]);
    command
}

fn kill(pid: u32) -> Result<(), Box<dyn StdError>> {
    let output = killer(pid).output()?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(format!("tuer {pid} : {} {said}", output.status).into());
    }
    Ok(())
}

/// Couper le serveur fait passer la fenêtre à « serveur perdu », sous le
/// titre qu'elle avait, et elle répond encore : le pointeur posé sur le
/// constat y prend le curseur de texte, puis la fenêtre se repose. Le
/// projet reste libre, et rien ne s'est posé à côté : Claude l'ouvre.
///
/// Les mutations qu'il tue : la fin du service rmcp qui n'est plus
/// attendue (`client.rs`, la branche `running.waiting()`), et la fenêtre,
/// qui n'a aucun appel en vol, reste sur ses pistes — l'épreuve de la
/// fenêtre contre le bouchon passe encore, son attache ayant toujours un
/// appel qui échoue ; une fenêtre éteinte à la perte (`ui.disable()`), où
/// le pointeur ne prend plus rien ; une fenêtre qui se redessine à chaque
/// image pour guetter son serveur (`request_repaint` dans `Window::ui`),
/// et elle ne se repose jamais ; une fenêtre qui, son serveur perdu,
/// prendrait le fichier elle-même, et le `project_open` de Claude serait
/// refusé par `locked`.
#[test]
fn a_killed_server_leaves_the_window_on_its_constat_and_answering() -> TestResult {
    let site = Site::new("perte")?;
    author::write_project(&site)?;
    let before = listing(&site.root)?;
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    kill(shown.pid.ok_or("pid du serveur inconnu")?)?;
    let titles = shown.until_shown(LOST)?;
    assert_eq!(titles, Vec::<String>::new());
    let constat = shown.harness.query_by_label(LOST).ok_or(LOST)?;
    constat.hover();
    shown.harness.try_run().map_err(|error| error.to_string())?;
    let cursor = shown.harness.output().platform_output.cursor_icon;
    assert_eq!(cursor, CursorIcon::Text, "{:?}", shown.harness.root());
    assert!(shown.shows(LOST), "{:?}", shown.harness.root());
    assert_eq!(listing(&site.root)?, before);
    author::add_track(&site, "Musique")?;
    Ok(())
}
