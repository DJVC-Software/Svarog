//! Le critère de SV-145, par le binaire et un vrai ffmpeg : un calque que
//! `text_layer_edit` pose se voit dans le fichier que `render_start` écrit,
//! dans son intervalle seulement, centré dans l'image par les défauts
//! publiés, et plus du tout une fois retiré.
//!
//! Le ticket le demandait par `preview_frame` (SV-149), qui n'existe pas
//! encore : la trame se lit ici dans le fichier rendu, par ffmpeg. Tout le
//! reste passe par le chemin de l'agent — le binaire lancé, ses outils
//! appelés par `tools/call`, sa file de rendu construite au premier
//! `render_start` sur le ffmpeg du poste. Aucun moteur d'épreuve.
//!
//! **Des trames du même rendu, jamais une valeur de pixel attendue.** Le
//! fond est un aplat gris ; la trame à 1,5 s (dans l'intervalle du calque)
//! et celle à 0,5 s (avant lui) ne diffèrent que par ce que le calque a
//! dessiné. La zone du texte doit changer franchement, un coin loin d'elle
//! ne doit pas changer du tout, et la trame à 2,5 s (après lui) ne doit
//! plus différer de celle d'avant : le calque s'éteint à sa fin. Le bloc
//! des pixels changés, sur l'image entière, doit avoir son centre au
//! centre de l'image, là où les défauts publiés — ancre `center`, position
//! au centre — le posent ; une autre ancre le décale de la moitié du bloc.
//! Puis `delete`, un second rendu, et la zone du texte à 1,5 s ne se
//! distingue plus de 0,5 s, ni du fond du premier rendu — ce dernier
//! témoin écarte un second rendu vide ou noir, où les deux trames seraient
//! égales sans rien prouver.
//!
//! **L'épreuve dépend d'une police du poste**, l'une des trois familles de
//! `machine.rs`. Un poste qui n'en connaît aucune la fait échouer en le
//! disant, au lieu de la faire passer à vide. Sans ffmpeg, elle saute en
//! le disant sur stderr, sauf sous `SVAROG_REQUIRE_FFMPEG`, où son saut est
//! un échec (`crates/render/tests/common/mod.rs`).

// Un poste sans ffmpeg se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use self::client::TestResult;
use self::machine::{Machine, machine};
use self::pixels::{FAR, TEXT, changed, differing};
use self::session::Agent;

// Ce banc est un répertoire : sans ce chemin, `client` se chercherait à
// côté de `main.rs` au lieu du client que les bancs du binaire partagent.
#[path = "../client/mod.rs"]
mod client;
mod machine;
mod pixels;
mod session;

/// Un instant dans l'intervalle `[1 s, 2 s)` du calque.
const INSIDE: &str = "1.5";

/// Un instant avant l'intervalle du calque, sur le même clip.
const BEFORE: &str = "0.5";

/// Un instant après l'intervalle du calque, sur le même clip de 3 s.
const AFTER: &str = "2.5";

/// Au moins autant de pixels de la zone du texte changent quand le calque
/// est dessiné.
///
/// Relevé sur ce poste le 2026-09-30 (Arial, ffmpeg 9.0.1, libx264) :
/// 27 165. Le seuil en garde cinq fois moins, pour une autre police ou un
/// autre lissage ; un `drawtext` absent en donne zéro.
const DRAWN: usize = 5_000;

/// Le centre de l'image 1920 × 1080, écrit en littéral : c'est là que les
/// défauts publiés posent le centre du bloc de texte.
const CENTRE: (usize, usize) = (960, 540);

/// Écart toléré, sur chaque axe, entre le centre du bloc dessiné et
/// [`CENTRE`], en pixels.
///
/// Relevé sur ce poste le 2026-10-01 (Arial, ffmpeg 9.0.1, libx264) : le
/// bloc va des colonnes 630 à 1286 et des lignes 480 à 599, centré en
/// (958, 540). Une autre ancre décale ce centre de la moitié du bloc,
/// 60 pixels au moins pour ce mot à 160 px ; vingt laissent sa place à
/// une autre police, sans en laisser à une autre ancre.
const OFF_CENTRE: usize = 20;

/// Un répertoire à soi sous la cible, vide : la seule racine du serveur.
fn test_dir() -> Result<PathBuf, Box<dyn StdError>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sv145-{}", std::process::id()));
    // Un reste d'une exécution interrompue sous le même numéro : rien à en
    // garder, et son absence n'est pas une erreur.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn a_layer_posed_by_the_tool_is_drawn_in_its_interval_and_gone_once_deleted() -> TestResult {
    let Some(machine) = machine("text_layer")? else {
        return Ok(());
    };
    let dir = test_dir()?;
    machine.background(&dir.join("fond.mp4"))?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir)?;
    let layer = agent.title(machine.family)?;

    let with = dir.join("avec.mp4");
    agent.render(&with)?;
    let before = drawn_centred_in_its_interval_only(&machine, &with)?;

    agent.call(
        "text_layer_edit",
        &json!({ "op": "delete", "layer_id": layer }),
    )?;
    let without = dir.join("sans.mp4");
    agent.render(&without)?;
    let after = machine.frame(&without, INSIDE)?;
    let witness = machine.frame(&without, BEFORE)?;
    assert_eq!(differing(&after, &witness, TEXT), 0, "calque retiré");
    assert_eq!(differing(&after, &before, TEXT), 0, "fond du 1er rendu");
    agent.end()?;

    // Le dossier ne s'efface qu'après des mesures vérifiées : un échec le
    // laisse à inspecter, et un dossier qui reste n'invalide rien.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Le calque dans le rendu `video` : dessiné à 1,5 s, centré dans l'image,
/// absent avant comme après son intervalle. Rend la trame d'avant, témoin
/// du fond pour le second rendu.
fn drawn_centred_in_its_interval_only(
    machine: &Machine,
    video: &Path,
) -> Result<Vec<u8>, Box<dyn StdError>> {
    let inside = machine.frame(video, INSIDE)?;
    let before = machine.frame(video, BEFORE)?;
    let after = machine.frame(video, AFTER)?;
    let drawn = differing(&inside, &before, TEXT);
    assert!(drawn >= DRAWN, "le calque ne change que {drawn} pixels");
    assert_eq!(differing(&inside, &before, FAR), 0, "loin du texte");
    assert_eq!(
        differing(&after, &before, TEXT),
        0,
        "après la fin du calque"
    );

    let block = changed(&inside, &before).ok_or("aucun pixel changé")?;
    let (x, y) = block.centre();
    let off = (x.abs_diff(CENTRE.0), y.abs_diff(CENTRE.1));
    assert!(
        off.0 <= OFF_CENTRE && off.1 <= OFF_CENTRE,
        "bloc {block:?}, centré en ({x}, {y})"
    );
    Ok(before)
}
