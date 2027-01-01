//! L'exemple `scene-three` devant un vrai Chromium : la démonstration, le
//! même rendu d'une génération à l'autre, une page de l'utilisateur privée
//! de réseau, et l'annulation qui arrête le navigateur.
//!
//! **Ces épreuves exigent un Chromium qui démarre**, cherché comme le
//! lanceur le cherche. Sans lui, ou quand son bac à sable ne démarre pas,
//! elles le disent sur la sortie d'erreur et rendent `Ok(())` ; sous
//! `SVAROG_REQUIRE_CHROMIUM`, leur saut est un échec.
//! Sous Windows, que l'exemple ne prend pas en charge, elles sont sautées.

use std::error::Error as StdError;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::{Map, Value, json};
use svarog_media::generated::Asked;

use super::super::super::{Demand, generate};
use super::super::blender::{error_of, python_path};
use super::super::running::{ended, python};
use super::super::{TestResult, scratch};
use super::{SANDBOX_REFUSED, example, page_spec, ran, request};

/// Vrai si le lanceur trouve un Chromium qui démarre ; sinon faux, ou
/// l'échec qu'exige `SVAROG_REQUIRE_CHROMIUM`.
///
/// Un Chromium trouvé peut ne pas démarrer : sur l'Ubuntu de la CI
/// publique, `AppArmor` refuse à celui du runner les espaces de noms de son
/// bac à sable (SV-524). Le lanceur le dit alors en clair, sans couper le
/// bac à sable de lui-même ; l'épreuve se saute en le disant, ou se joue
/// sans bac à sable si le poste pose `SVAROG_CHROMIUM_NO_SANDBOX=1`.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
pub(super) fn chromium(test: &str) -> Result<bool, Box<dyn StdError>> {
    if cfg!(windows) {
        eprintln!("{test} : sautée, l'exemple ne tourne pas sous Windows");
        return Ok(false);
    }
    let (dir, _) = example()?;
    let found = python()
        && Command::new("python3")
            .args(["-B", "-c", "import browser, os; browser.find(os.environ)"])
            .current_dir(dir)
            .output()
            .is_ok_and(|output| output.status.success());
    if found && !sandbox_refused()? {
        return Ok(true);
    }
    let why = if found {
        "le bac à sable de Chromium ne démarre pas sur ce poste"
    } else {
        "Chromium absent"
    };
    if std::env::var_os("SVAROG_REQUIRE_CHROMIUM").is_some() {
        return Err(format!("{test} : {why}, et SVAROG_REQUIRE_CHROMIUM est posée").into());
    }
    eprintln!("{test} : sautée, {why}");
    Ok(false)
}

/// Vrai si le lanceur, devant le Chromium du poste et sur une image, dit
/// que son bac à sable ne démarre pas.
fn sandbox_refused() -> Result<bool, Box<dyn StdError>> {
    let root = scratch("three-bac")?;
    let (dir, _) = example()?;
    let mut command = Command::new(python_path()?);
    command.args(["-B", "main.py"]).current_dir(dir);
    let output = ran(command, &request(&json!({}), &root, 1, "30/1")?)?;
    fs::remove_dir_all(root)?;
    Ok(error_of(&output).is_some_and(|reason| reason.starts_with(SANDBOX_REFUSED)))
}

/// Une génération de `duration` secondes en 320 × 180 sous `root`.
fn demand(root: &Path, values: &Value, duration: &str) -> Result<Demand, Box<dyn StdError>> {
    let (dir, manifest) = example()?;
    let asked = Asked {
        values: values.as_object().cloned().unwrap_or_else(Map::new),
        duration: Some(duration.into()),
    };
    let mut recipe = page_spec(&manifest)?.recipe("scene-three", &asked)?;
    (recipe.width, recipe.height) = (320, 180);
    let output = root.join("images");
    fs::create_dir_all(&output)?;
    Ok(Demand {
        command: manifest.command.clone(),
        dir,
        journal: root.join("journal.log"),
        recipe,
        output,
        limit: Duration::from_secs(300),
    })
}

/// Les images rendues, par nom.
pub(super) fn images(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn StdError>> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    found.sort();
    Ok(found)
}

/// Le pixel RGBA en (`x`, `y`) de `png` ; opaque s'il n'a pas d'alpha.
pub(super) fn pixel(png: &Path, x: usize, y: usize) -> Result<[u8; 4], Box<dyn StdError>> {
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(fs::File::open(png)?)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("taille")?];
    let info = reader.next_frame(&mut pixels)?;
    let channels = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        other => return Err(format!("{}: couleurs {other:?}", png.display()).into()),
    };
    let at = (y * info.width as usize + x) * channels;
    let alpha = if channels == 4 { pixels[at + 3] } else { 255 };
    Ok([pixels[at], pixels[at + 1], pixels[at + 2], alpha])
}

/// LE CRITÈRE : la démonstration se rend fond transparent, une image par
/// image du média, et son objet tourne.
#[tokio::test]
async fn the_demo_renders_transparent_frames_that_move() -> TestResult {
    if !chromium("the_demo_renders_transparent_frames_that_move")? {
        return Ok(());
    }
    let root = scratch("three-demo")?;
    let demand = demand(&root, &json!({"transparent": true}), "0.2")?;
    let output = demand.output.clone();
    generate(demand, |_| {}).await?;
    let rendered = images(&output)?;
    assert_eq!(rendered.len(), 6, "0,2 s à 30 i/s");
    assert_eq!(pixel(&rendered[0], 2, 2)?[3], 0, "le fond est transparent");
    assert_eq!(pixel(&rendered[0], 160, 70)?[3], 255, "l'objet est opaque");
    assert_ne!(
        fs::read(&rendered[0])?,
        fs::read(&rendered[5])?,
        "l'objet tourne"
    );
    fs::remove_dir_all(root)?;
    Ok(())
}

/// LE CRITÈRE : une recette rend les mêmes octets d'une génération à
/// l'autre ; le temps de rendu ne change rien à l'image.
#[tokio::test]
async fn the_same_recipe_renders_the_same_bytes() -> TestResult {
    if !chromium("the_same_recipe_renders_the_same_bytes")? {
        return Ok(());
    }
    let mut rendered = Vec::new();
    for run in ["three-pareil-1", "three-pareil-2"] {
        let root = scratch(run)?;
        let demand = demand(&root, &json!({"shape": "tore", "rotation": 200}), "0.1")?;
        let output = demand.output.clone();
        generate(demand, |_| {}).await?;
        let frames: Vec<Vec<u8>> = images(&output)?
            .iter()
            .map(fs::read)
            .collect::<Result<_, _>>()?;
        rendered.push(frames);
        fs::remove_dir_all(root)?;
    }
    assert_eq!(rendered[0].len(), 3);
    assert!(rendered[0] == rendered[1], "deux générations, mêmes images");
    Ok(())
}

/// Une page qui essaie de joindre `port` sur la boucle locale du poste
/// par fetch et par WebSocket, et lit un fichier de son dossier ; elle se
/// peint en vert si le fichier est venu et que rien n'est sorti, en rouge
/// sinon.
pub(super) fn reaching_page(port: u16) -> String {
    format!(
        r#"<!doctype html><html><head><style>body {{ margin: 0 }}</style></head><body>
<canvas id="c" width="320" height="180"></canvas>
<script>
const outside = async () => {{
  const tries = [
    fetch("http://127.0.0.1:{port}/").then(() => "fetch", () => null),
    new Promise((done) => {{
      const socket = new WebSocket("ws://127.0.0.1:{port}/");
      socket.onopen = () => done("websocket");
      socket.onerror = () => done(null);
    }}),
  ];
  return (await Promise.all(tries)).filter(Boolean);
}};
let verdict = "red";
window.svarogReady = (async () => {{
  const own = await fetch("data.json").then((r) => r.json());
  const escaped = await outside();
  verdict = own.ok && escaped.length === 0 ? "green" : "red";
}})();
window.svarogFrame = () => {{
  const pen = document.getElementById("c").getContext("2d");
  pen.fillStyle = verdict;
  pen.fillRect(0, 0, 320, 180);
}};
</script></body></html>"#
    )
}

/// LE CRITÈRE : la page lit son dossier, mais n'atteint rien hors de lui,
/// pas même un service qui écoute sur la boucle locale du poste.
#[tokio::test]
async fn a_user_page_reads_its_folder_and_reaches_nothing_else() -> TestResult {
    if !chromium("a_user_page_reads_its_folder_and_reaches_nothing_else")? {
        return Ok(());
    }
    let root = scratch("three-reseau")?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let site = root.join("site");
    fs::create_dir_all(&site)?;
    fs::write(site.join("data.json"), r#"{"ok": true}"#)?;
    fs::write(
        site.join("page.html"),
        reaching_page(listener.local_addr()?.port()),
    )?;
    let values = json!({"page": site.join("page.html"), "transparent": false});
    let demand = demand(&root, &values, "0.1")?;
    let output = demand.output.clone();
    generate(demand, |_| {}).await?;
    assert!(
        listener.accept().is_err(),
        "aucune connexion n'est arrivée au poste"
    );
    let painted = pixel(&images(&output)?[0], 10, 10)?;
    assert_eq!(painted, [0, 128, 0, 255], "la page s'est peinte en vert");
    fs::remove_dir_all(root)?;
    Ok(())
}

/// LE CRITÈRE : lâcher la génération tue le lanceur, et le navigateur avec.
#[tokio::test]
async fn a_cancelled_generation_leaves_no_browser_behind() -> TestResult {
    if !chromium("a_cancelled_generation_leaves_no_browser_behind")? {
        return Ok(());
    }
    let root = scratch("three-annule")?;
    let demand = demand(&root, &json!({}), "60")?;
    let (journal, output) = (demand.journal.clone(), demand.output.clone());
    let task = tokio::spawn(generate(demand, |_| {}));
    let mut pid = None;
    for _ in 0..600 {
        // Finie avant l'annulation, la génération a échoué : son erreur
        // dit pourquoi, plutôt qu'une minute d'attente pour rien.
        if task.is_finished() {
            return Err(format!("la génération a fini d'elle-même : {:?}", task.await?).into());
        }
        // Le navigateur est lancé et rend : sa première image est écrite.
        let rendering = output.join("00001.png").is_file();
        let journal = fs::read_to_string(&journal).unwrap_or_default();
        pid = journal
            .split("(pid ")
            .nth(1)
            .and_then(|rest| rest.split(')').next())
            .map(str::to_owned);
        if pid.is_some() && rendering {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let pid = pid.ok_or("le navigateur n'a jamais été lancé")?;
    task.abort();
    assert!(task.await.is_err_and(|error| error.is_cancelled()));
    assert!(
        ended(&pid).await,
        "le navigateur {pid} survit à son lanceur"
    );
    fs::remove_dir_all(root)?;
    Ok(())
}
