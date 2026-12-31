//! La souris menée sur la fenêtre attachée au vrai `svarog-mcp`, et ce qui
//! dit qu'une écriture a reçu sa réponse (SV-242).
//!
//! Le projet est celui de `montage.rs`, à 24 i/s et 40 pixels par seconde,
//! la tête de lecture en zéro : sur V1, plan1 sur [0, 120) pixels depuis le
//! bord gauche du temps, plan2 sur [120, 240), plan3 sur [240, 360), des
//! fondus en 3 s et 6 s ; sur Voix, la voix sur [40, 440). Un pixel vaut
//! 1/40 s et une trame 1/24 s : 12 pixels depuis 6 s font 63/10 s, 151,2
//! trames, que le geste pose sur 151/24.
//!
//! La phase de la fenêtre ne se lit pas d'ici. Une écriture se sait
//! répondue à la sonnette : le client la tire une fois par réponse, et
//! seule l'écriture du relâchement est en vol ; les réponses d'avant sont
//! vidées au relâchement.

use std::error::Error as StdError;
use std::time::Duration;

use egui::{Pos2, Rect, vec2};
use egui_kittest::kittest::Queryable;

use super::shown::Shown;
use super::{Bounded, PATIENCE, Site};

/// Le repère de la règle posé sur l'instant zéro.
const ZERO: &str = "00:00:00.000";

/// La fenêtre sur le projet de `site`, son serveur journalisant chaque
/// requête qu'il reçoit (`scroll.rs`).
pub fn counted(site: &Site, runtime: &Bounded) -> Result<Shown, Box<dyn StdError>> {
    let mut command = site.server();
    command.env("RUST_LOG", "debug");
    Shown::attach(site, command, runtime)
}

/// Les requêtes de chacun des `tools` que le serveur de la fenêtre de
/// `site` a reçues.
pub fn received(site: &Site, tools: &[&str]) -> Result<Vec<usize>, Box<dyn StdError>> {
    let journal = site.dir.join(Shown::JOURNAL);
    let read = |tool: &&str| super::scroll::received(&journal, tool);
    tools.iter().map(read).collect()
}

/// Le rectangle du nœud `label`.
pub fn rect(shown: &Shown, label: &str) -> Result<Rect, String> {
    let node = shown.harness.query_by_label(label);
    Ok(node.ok_or_else(|| format!("« {label} » absent"))?.rect())
}

/// L'étendue horizontale du nœud `label` depuis le bord gauche du temps.
pub fn span(shown: &Shown, label: &str) -> Result<(f32, f32), String> {
    let (origin, rect) = (rect(shown, ZERO)?.left(), rect(shown, label)?);
    Ok((rect.left() - origin, rect.right() - origin))
}

/// Le point `x` pixels après le bord gauche du temps, au milieu de la
/// rangée de la piste `lane`.
pub fn on(shown: &Shown, lane: &str, x: f32) -> Result<Pos2, String> {
    let row = rect(shown, lane)?;
    Ok(Pos2::new(rect(shown, ZERO)?.left() + x, row.center().y))
}

/// Le nombre de nœuds qui portent `label`.
pub fn count(shown: &Shown, label: &str) -> usize {
    shown.harness.query_all_by_label(label).count()
}

/// Un appui en `from`, puis le pointeur mené à chacun des écarts de `path`
/// depuis lui, une image chacun, sans relâcher ; puis une image de plus :
/// un geste qu'egui décide sur une image ne se dessine qu'à la suivante.
pub fn press(shown: &mut Shown, from: Pos2, path: &[f32]) {
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    for dx in path {
        shown.harness.hover_at(from + vec2(*dx, 0.0));
    }
    shown.harness.step();
    shown.harness.step();
}

/// Le relâchement en `at`, les réponses d'avant vidées : l'image du
/// relâchement envoie l'écriture, s'il y en a une.
pub fn release(shown: &mut Shown, at: Pos2) {
    while shown.rings.try_recv().is_ok() {}
    shown.harness.drop_at(at);
    shown.harness.step();
}

/// La réponse de l'écriture partie au relâchement, puis l'image qui la lit.
pub fn answered(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    shown
        .rings
        .recv_timeout(PATIENCE)
        .map_err(|_| "écriture jamais répondue")?;
    shown.harness.step();
    Ok(())
}

/// Vrai si aucune réponse n'arrive en 500 ms : un appel parti l'aurait eue
/// bien avant, une écriture entière tenant en quelques dizaines de
/// millisecondes sur ce projet.
pub fn quiet(shown: &Shown) -> bool {
    shown
        .rings
        .recv_timeout(Duration::from_millis(500))
        .is_err()
}
