//! Ce que `subtitle_language` fait entrer dans la tâche de rendu, et ce
//! qu'il ne fait pas.
//!
//! Le chaînon mesuré ici est celui de l'agent au moteur : `subtitles_set`
//! attache, `render_start` nomme la langue, et le moteur d'épreuve inscrit
//! ce que la demande portait (`engine.rs`). Que ffmpeg incruste ensuite le
//! texte dans l'image est mesuré au pixel ailleurs, sur un vrai binaire
//! (`crates/render/tests/`) : ici, la seule question est de savoir si le
//! fichier attaché et son mode atteignent la file.
//!
//! **Le fichier n'est pas écrit par le rendu.** Il l'a été par l'attache,
//! dans le répertoire frère du projet, et `render_start` ne fait que le
//! nommer — c'est ce que garde `render_start_writes_nothing`, qui est le
//! test de la forme retenue autant que du paramètre.

use std::fs;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use serde_json::json;
use svarog_render::{AssStyle, SubtitleMode, Subtitles};

use crate::testing::{Session, TestResult, Workspace};

use super::{Outcome, START, Script, bench, finished, scripted, start, success, until};

mod refusals;

/// Un `SubRip` minimal, que le domaine sait relire.
const SRT: &str = "1\n00:00:00,000 --> 00:00:01,000\nZdravo.\n\n";

/// Attache `SRT` sous `language`, livré à côté de la sortie.
async fn attach(session: &mut Session, language: &str) -> Result<(), Box<dyn std::error::Error>> {
    set(
        session,
        json!({ "language": language, "mode": "sidecar", "srt": SRT }),
    )
    .await
}

/// Appelle `subtitles_set` avec ces paramètres-là, et exige qu'il aboutisse.
async fn set(
    session: &mut Session,
    params: serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let attached = session.call("subtitles_set", params).await?;
    success(&attached)?;
    Ok(())
}

/// Lance un rendu vers `output` en nommant `language`, et rend son
/// identifiant.
async fn start_subtitled(
    session: &mut Session,
    workspace: &Workspace,
    output: &str,
    language: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let path = workspace.path().join(output);
    let started = session
        .call(
            START,
            json!({
                "output": path.to_string_lossy(),
                "preset": "youtube_1080p",
                "subtitle_language": language,
            }),
        )
        .await?;
    success(&started)?["render_id"]
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("render_id absent : {started}").into())
}

/// Le répertoire des `.srt` d'un projet, tel que le service le dérive.
fn sibling(project: &Path) -> std::path::PathBuf {
    project.with_added_extension("d").join("subtitles")
}

/// Une entrée du répertoire frère : son nom, sa taille, sa date.
type Entry = (String, u64, SystemTime);

/// Ce que le répertoire porte : chaque entrée, sa taille et sa date, triées.
///
/// La date autant que la taille : réécrire le même texte par-dessus ne
/// changerait pas la seconde, et c'est justement l'écriture d'après coup
/// qu'on veut voir.
fn listing(dir: &Path) -> Result<Vec<Entry>, Box<dyn std::error::Error>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let data = entry.metadata()?;
        entries.push((
            entry.file_name().to_string_lossy().into_owned(),
            data.len(),
            data.modified()?,
        ));
    }
    entries.sort();
    Ok(entries)
}

/// Le style d'épreuve, des deux côtés de la correspondance.
fn style() -> Result<AssStyle, Box<dyn std::error::Error>> {
    Ok(AssStyle {
        positions: Vec::new(),
        font: "DejaVu Sans".to_owned(),
        size: NonZeroU32::new(48).ok_or("taille nulle")?,
        margin: 40,
        preset: None,
        karaoke: None,
    })
}

/// La piste attachée atteint la file, avec son fichier dérivé et son mode
/// entier — les trois champs du style compris.
///
/// La mutation : laisser `subtitles: None` dans `StartParams::output`,
/// c'est-à-dire ne pas brancher `job()`. Aucun autre test ne le voit, et
/// l'outil rendrait un `render_id` parfaitement normal pour un rendu muet.
/// Une seconde, plus discrète : replier `BurnIn` sur `Sidecar` dans la
/// correspondance, ou perdre le nom de police en la recopiant.
#[tokio::test]
async fn render_start_carries_the_attached_file_and_its_mode() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    // Écrite autrement qu'elle ne sera demandée : la piste est la même,
    // et c'est la grammaire du domaine qui les rapproche.
    set(
        &mut session,
        json!({
            "language": "SR-latn",
            "mode": "burn_in",
            "style": { "font": "DejaVu Sans", "size": 48, "margin": 40 },
            "srt": SRT,
        }),
    )
    .await?;

    script.release(1);
    let id = start_subtitled(&mut session, &workspace, "sous-titré.mp4", "sr-Latn").await?;
    until(&mut session, &id, "done").await?;
    session.end().await?;

    let projet = workspace.path().join("projet.svarog");
    assert_eq!(
        script.received(0)?.subtitles,
        Some(Subtitles {
            source: sibling(&projet).join("sr-Latn.srt"),
            mode: SubtitleMode::BurnIn { style: style()? },
        })
    );
    Ok(())
}

/// Sans `subtitle_language`, le rendu n'en porte aucun — même quand le
/// projet n'en attache qu'un seul.
///
/// La mutation : prendre l'unique piste d'office. C'est le piège que
/// l'arbitrage écarte — un rendu long dont le résultat dépendrait d'un
/// `subtitles_set` fait entre-temps —, et ce test est le seul à le voir.
#[tokio::test]
async fn render_start_without_a_language_renders_without_subtitles() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    attach(&mut session, "sr-Latn").await?;

    script.release(1);
    let id = start(&mut session, &workspace, "muet.mp4").await?;
    until(&mut session, &id, "done").await?;
    session.end().await?;

    assert_eq!(
        script.received(0)?.subtitles,
        None,
        "une piste attachée n'est pas une piste demandée"
    );
    Ok(())
}

/// `render_start` ne touche pas au répertoire frère : le `.srt` y est déjà,
/// posé par l'attache.
///
/// La mutation : matérialiser le fichier au moment du rendu — la
/// conception qui garderait le texte en session n'aurait pas le choix. La
/// date de l'entrée changerait, et ce test tomberait ; c'est la forme
/// retenue qu'il garde, pas seulement le paramètre.
#[tokio::test]
async fn render_start_writes_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    attach(&mut session, "sr-Latn").await?;
    let dir = sibling(&workspace.path().join("projet.svarog"));
    let before = listing(&dir)?;
    assert_eq!(before.len(), 1, "l'attache a posé un fichier, et un seul");

    script.release(1);
    let id = start_subtitled(&mut session, &workspace, "inchangé.mp4", "sr-Latn").await?;
    until(&mut session, &id, "done").await?;
    session.end().await?;

    assert_eq!(
        listing(&dir)?,
        before,
        "le rendu n'écrit pas les sous-titres"
    );
    Ok(())
}
