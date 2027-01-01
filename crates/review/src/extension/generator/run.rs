//! Une génération, selon le contrat de `docs/extensions/generateurs.md` :
//! la commande de l'extension lancée sans shell depuis son dossier, la
//! demande en une ligne JSON sur son entrée, sa progression lue sur sa
//! sortie, ce qu'elle produit dans un dossier vide.
//!
//! **Arrêter, c'est lâcher.** Le processus meurt avec le futur de
//! [`generate`] (`kill_on_drop`, `start.rs`) quand l'appelant abandonne
//! la génération — une nouvelle valeur, une annulation, le projet fermé.
//! Aucun signal à envoyer, aucun processus orphelin à chercher ensuite.
//! À la borne de durée, [`generate`] l'arrête lui-même et attend sa fin
//! avant de rendre la main : ce qui suit peut effacer son dossier.
//!
//! **La sortie standard ne porte que des lignes JSON** : `{"progress":
//! 0.4}`, `{"error": "…"}`. Ce qui n'en est pas une est ignoré, plutôt
//! que de faire échouer une génération sur un `print` oublié ; la sortie
//! d'erreur va au journal de l'extension, que personne ne lit en direct.

use std::fs;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::time::Duration;

use serde_json::{Value, json};
use svarog_media::generated::Recipe;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout};

use crate::extension::start::{Process, Start};

/// Le plus long message d'erreur gardé d'un générateur.
const REASON_MAX: usize = 2_000;
/// La version du contrat que la demande annonce.
const CONTRACT: u32 = 1;
/// Le plus longtemps qu'un générateur arrêté met à lâcher sa sortie.
const DRAIN: Duration = Duration::from_secs(10);

/// Une génération à mener.
#[derive(Clone, Debug)]
pub struct Demand {
    /// La commande de l'extension, telle que le manifeste l'écrit.
    pub command: Vec<String>,
    /// Le dossier de l'extension, son répertoire courant.
    pub dir: PathBuf,
    /// Le fichier où sa sortie d'erreur s'écrit.
    pub journal: PathBuf,
    /// Ce qu'il faut générer.
    pub recipe: Recipe,
    /// Le dossier, vide, où la génération écrit.
    pub output: PathBuf,
    /// Le plus longtemps qu'elle dure.
    pub limit: Duration,
}

/// Pourquoi une génération n'a rien donné.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// La commande ne se lance pas.
    #[error("le générateur ne se lance pas : {0}")]
    Launch(String),
    /// Elle s'est arrêtée en échec ; ce qu'elle en a dit.
    #[error("{0}")]
    Failed(String),
    /// Elle a dépassé sa borne, et a été arrêtée.
    #[error("le générateur a dépassé {} s, il a été arrêté", .0.as_secs())]
    TimedOut(Duration),
    /// Elle a réussi sans rien écrire.
    #[error("le générateur n'a rien écrit dans son dossier de sortie")]
    Empty,
}

/// Mène `demand` jusqu'au bout, en disant chaque progression, de 0 à 1, à
/// `progress`.
///
/// # Errors
///
/// [`RunError`] : la commande ne se lance pas, échoue, dépasse sa borne,
/// ou n'écrit rien.
pub async fn generate(demand: Demand, progress: impl Fn(f32) + Send) -> Result<(), RunError> {
    let limit = demand.limit;
    let output = demand.output.clone();
    let (mut child, mut lines) = launched(demand).await?;
    let Ok(reason) = tokio::time::timeout(limit, said(&mut lines, &progress)).await else {
        stop(&mut child, lines).await;
        return Err(RunError::TimedOut(limit));
    };
    let status = wait(&mut child).await?;
    if !status.success() {
        return Err(RunError::Failed(reason.unwrap_or_else(|| {
            format!("le générateur s'est arrêté en échec ({status}) ; voir son journal")
        })));
    }
    let written = fs::read_dir(&output).is_ok_and(|mut entries| entries.next().is_some());
    if written {
        Ok(())
    } else {
        Err(RunError::Empty)
    }
}

/// Le processus lancé, la demande écrite sur son entrée, et sa sortie.
async fn launched(demand: Demand) -> Result<(Child, Lines<BufReader<ChildStdout>>), RunError> {
    let request = request(&demand.recipe, &demand.output);
    let mut process = Process {
        command: demand.command,
        dir: demand.dir,
        journal: demand.journal,
    };
    let launch = |error: std::io::Error| RunError::Launch(error.to_string());
    let pipe = process.start().map_err(launch)?;
    let child = pipe
        .keep
        .downcast::<Child>()
        .map_err(|_| RunError::Launch("processus perdu".into()))?;
    let mut input = pipe.write;
    let line = format!("{request}\n");
    input.write_all(line.as_bytes()).await.map_err(launch)?;
    // Fermée, l'entrée dit au générateur que la demande est entière.
    drop(input);
    Ok((*child, BufReader::new(pipe.read).lines()))
}

/// La sortie lue jusqu'à sa fin : chaque progression dite, et la
/// dernière erreur annoncée.
async fn said(
    lines: &mut Lines<BufReader<ChildStdout>>,
    progress: &impl Fn(f32),
) -> Option<String> {
    let mut reason = None;
    while let Ok(Some(line)) = lines.next_line().await {
        // Une ligne qui n'est pas du JSON est ignorée (le contrat).
        if let Ok(said) = serde_json::from_str::<Value>(&line) {
            heard(&said, progress, &mut reason);
        }
    }
    reason
}

/// Le générateur arrêté à sa borne, et attendu jusqu'à sa vraie fin.
///
/// Lâché sans attente (`kill_on_drop`), il mourait après le retour de
/// [`generate`] : sous Windows, son dossier, son répertoire courant, ne
/// s'effaçait pas encore (erreur 32, SV-524). Sa sortie se lit ensuite
/// jusqu'au bout : elle ne se ferme que quand plus aucun processus
/// qu'il a lancé et qui en a hérité ne la tient, et une borne coupe
/// l'attente d'un descendant qui se serait détaché.
async fn stop(child: &mut Child, mut lines: Lines<BufReader<ChildStdout>>) {
    // Sorti entre la borne et l'arrêt, il n'y a rien à tuer : l'erreur le
    // dit, et l'attente qui suit vaut toujours.
    let _ = child.kill().await;
    let drained = async { while let Ok(Some(_)) = lines.next_line().await {} };
    // Passé la borne, l'échec reste celui de la durée : rien de plus à
    // en dire à l'appelant.
    let _ = tokio::time::timeout(DRAIN, drained).await;
}

/// Ce qu'une ligne de la sortie dit : une progression, ou une erreur.
fn heard(said: &Value, progress: &impl Fn(f32), reason: &mut Option<String>) {
    if let Some(fraction) = said.get("progress").and_then(Value::as_f64) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "une fraction entre 0 et 1 tient dans un f32"
        )]
        progress(fraction.clamp(0.0, 1.0) as f32);
    }
    if let Some(text) = said.get("error").and_then(Value::as_str) {
        *reason = Some(text.chars().take(REASON_MAX).collect());
    }
}

async fn wait(child: &mut Child) -> Result<ExitStatus, RunError> {
    child
        .wait()
        .await
        .map_err(|error| RunError::Launch(error.to_string()))
}

/// La demande, telle que le contrat l'écrit.
fn request(recipe: &Recipe, output: &std::path::Path) -> Value {
    let rate = recipe.frame_rate;
    let duration = recipe.duration;
    // Le nombre d'images, arrondi au-dessus : une durée de 1/3 s à 25 i/s
    // en demande 9, pas 8, pour que la dernière image ne manque pas.
    let numerator = i128::from(duration.num()) * i128::from(rate.num().get());
    let denominator = i128::from(duration.den().get()) * i128::from(rate.den().get());
    let frames = (numerator + denominator - 1) / denominator;
    json!({
        "svarog_generator": CONTRACT,
        "generator": recipe.generator,
        "values": recipe.values,
        "output_dir": output,
        "output": recipe.output,
        "duration": duration,
        "frame_rate": rate,
        "frames": frames,
        "width": recipe.width,
        "height": recipe.height,
    })
}
