//! Les deux outils par le protocole : une session réelle, un répertoire de
//! travail à soi, et le disque comme témoin.
//!
//! Le critère du ticket est un aller-retour, et « identique » y veut dire
//! **octet pour octet** : le SRT d'entrée est un fichier corrigé à la main
//! — marque d'ordre d'octets, fins de ligne Windows, blanc après le
//! numéro, heures sur un chiffre, pas de ligne vide finale — que le
//! domaine sait relire mais ne sait pas réécrire tel quel. Attacher le
//! résultat de `from_srt(...).to_srt()` ferait tomber
//! `set_then_get_returns_the_stored_bytes`, et lui seul.
//!
//! Aucun média n'est importé, donc aucun processus n'est lancé : ces tests
//! ne demandent ni ffmpeg ni les fixtures de `just fixtures`.

use std::error::Error as StdError;
use std::path::Path;

use serde_json::{Value, json};

use crate::testing::{self, Session, TestResult, Workspace};

use super::{GET, SET};

mod positions;
mod reading;
mod refusals;
mod size;

/// Le `.srt` du projet écrit en `path`, pour la langue `language`.
///
/// Le chemin est dérivé ici comme le service le dérive : c'est un chemin
/// qu'aucune réponse ne rend, et qu'un test qui veut toucher le fichier
/// doit donc reconstruire — ce qui est la preuve, à chaque usage, qu'il ne
/// sort pas du serveur.
fn srt_path(path: &Path, language: &str) -> std::path::PathBuf {
    let mut sibling = path.as_os_str().to_os_string();
    sibling.push(".d");
    std::path::PathBuf::from(sibling)
        .join("subtitles")
        .join(format!("{language}.srt"))
}

/// Un SRT corrigé à la main, que `Transcript::to_srt` n'écrirait pas ainsi.
///
/// Les répliques sont en **serbe cyrillique**, deux octets par lettre. Le
/// cas fondateur du produit est « une vidéo française entre, une vidéo
/// serbe sort » : un corpus entièrement ASCII ferait traverser la chaîne
/// outil → JSON → disque → JSON → outil sans qu'aucune lettre multi-octet
/// n'y passe, et c'est justement ce que l'aller-retour prétend garder.
const HAND_WRITTEN: &str = concat!(
    "\u{feff}1 \r\n0:00:01,500 --> 0:00:02,750\r\nПрва линија,\r\nдруга линија.\r\n",
    "\r\n\r\n2\r\n0:00:03,000 --> 0:00:04,000\r\nКрај."
);

/// Un second SRT, pour distinguer deux pistes.
const OTHER: &str = "1\n00:00:00,000 --> 00:00:01,000\nДруго.\n\n";

/// La réponse d'un outil qui a abouti.
fn success(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] == json!(true) {
        return Err(format!("refus inattendu : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Le refus qu'un résultat porte : `{ code, message, details }`.
fn refusal(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] != json!(true) {
        return Err(format!("résultat sans refus : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Une session sur un projet neuf, ouvert, écrit en `path`.
async fn bench(workspace: &Workspace, path: &Path) -> Result<Session, Box<dyn StdError>> {
    let mut session = Session::serve(testing::server(workspace.path())?);
    let opened = session
        .call(
            "project_new",
            json!({
                "path": path.to_string_lossy(),
                "name": "Sous-titres",
                "frame_rate": "25/1",
                "resolution": { "width": 1920, "height": 1080 },
            }),
        )
        .await?;
    success(&opened)?;
    Ok(session)
}

/// Attache `srt` sous `language`, en `sidecar`, et rend le résultat.
async fn set(session: &mut Session, language: &str, srt: &str) -> Result<Value, Box<dyn StdError>> {
    session
        .call(
            SET,
            json!({ "language": language, "mode": "sidecar", "srt": srt }),
        )
        .await
}

/// Le texte rendu par `subtitles_get` sous `language`.
async fn get(session: &mut Session, language: &str) -> Result<String, Box<dyn StdError>> {
    let read = session.call(GET, json!({ "language": language })).await?;
    success(&read)?["srt"]
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("srt absent : {read}").into())
}

/// La réponse **entière** de `subtitles_get` sous `language`.
///
/// `get` n'en lit qu'un champ sur quatre, et c'était toute la couverture de
/// la réponse de cet outil : `mode` et `style`, que `GET_DESCRIPTION`
/// promet, n'étaient éprouvés nulle part. Vider `piste()` dans
/// `report::read` laissait alors les quinze tests du domaine verts.
async fn get_body(session: &mut Session, language: &str) -> Result<Value, Box<dyn StdError>> {
    let read = session.call(GET, json!({ "language": language })).await?;
    Ok(success(&read)?.clone())
}

/// Le critère d'acceptation du ticket, dans sa lecture stricte : ce qui
/// sort est ce qui est entré, octet pour octet.
///
/// La mutation qui le fait tomber, et qu'aucun autre test ne voit :
/// attacher `Transcript::from_srt(...).to_srt()` au lieu du texte reçu. La
/// forme se normaliserait — la marque d'ordre d'octets tomberait, les fins
/// de ligne deviendraient des `\n`, les heures passeraient à deux chiffres
/// — et le texte rendu ne serait plus celui qu'on a donné.
#[tokio::test]
async fn set_then_get_returns_the_stored_bytes() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let attached = set(&mut session, "sr-Latn", HAND_WRITTEN).await?;
    assert_eq!(
        success(&attached)?,
        &json!({
            "language": "sr-Latn",
            "mode": "sidecar",
            "style": null,
            "languages": ["sr-Latn"],
        })
    );
    // La réponse **entière** de `subtitles_get`, et non son seul `srt` :
    // c'est la voie d'acceptation du ticket, et `GET_DESCRIPTION` promet
    // « avec le mode de la piste ».
    assert_eq!(
        get_body(&mut session, "sr-Latn").await?,
        json!({
            "language": "sr-Latn",
            "mode": "sidecar",
            "style": null,
            "srt": HAND_WRITTEN,
        })
    );
    session.end().await?;
    Ok(())
}

/// Le texte peut venir d'un fichier plutôt que de l'appel, et c'est le même
/// aller-retour.
#[tokio::test]
async fn a_srt_read_from_a_file_comes_back_the_same_way() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let source = workspace.path().join("source.srt");
    std::fs::write(&source, HAND_WRITTEN)?;
    let mut session = bench(&workspace, &path).await?;
    let attached = session
        .call(
            SET,
            json!({
                "language": "sr-Latn",
                "mode": "sidecar",
                "path": source.to_string_lossy(),
            }),
        )
        .await?;
    success(&attached)?;
    assert_eq!(get(&mut session, "sr-Latn").await?, HAND_WRITTEN);
    session.end().await?;
    Ok(())
}

/// La piste survit à `save`, `close` et `open` : l'index est dans le
/// fichier de projet, le texte dans le répertoire frère.
///
/// ***La mutation est exactement la conception concurrente*** : poser la
/// carte des pistes dans le serveur ou dans une session fait tomber ce
/// test, et lui seul.
#[tokio::test]
async fn a_project_saved_and_reopened_still_answers_get() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    success(&set(&mut session, "sr-Latn", HAND_WRITTEN).await?)?;
    success(&session.call("project_save", json!({})).await?)?;
    success(&session.call("project_close", json!({})).await?)?;
    success(
        &session
            .call("project_open", json!({ "path": path.to_string_lossy() }))
            .await?,
    )?;
    assert_eq!(get(&mut session, "sr-Latn").await?, HAND_WRITTEN);
    session.end().await?;
    Ok(())
}

/// La casse de l'étiquette est corrigée, pas refusée : deux écritures d'une
/// même langue désignent une seule piste.
///
/// La mutation : ranger la piste sous la chaîne brute de l'appel. Il y
/// aurait alors deux pistes, et `subtitles_get { "sr-Latn-RS" }` refuserait
/// ce que `subtitles_set { "SR-latn-rs" }` vient d'attacher.
#[tokio::test]
async fn a_tag_written_in_another_case_is_the_same_track() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let attached = set(&mut session, "SR-latn-rs", HAND_WRITTEN).await?;
    assert_eq!(
        success(&attached)?["language"],
        json!("sr-Latn-RS"),
        "la réponse porte la graphie conventionnelle"
    );
    assert_eq!(get(&mut session, "sr-Latn-RS").await?, HAND_WRITTEN);
    session.end().await?;
    Ok(())
}

/// Deux langues restent distinctes.
///
/// La mutation : une seule case au lieu d'une carte — la seconde attache
/// effacerait la première.
#[tokio::test]
async fn two_languages_are_kept_apart() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    success(&set(&mut session, "fr", HAND_WRITTEN).await?)?;
    let attached = set(&mut session, "sr-Latn", OTHER).await?;
    assert_eq!(
        success(&attached)?["languages"],
        json!(["fr", "sr-Latn"]),
        "les deux langues, triées"
    );
    assert_eq!(get(&mut session, "fr").await?, HAND_WRITTEN);
    assert_eq!(get(&mut session, "sr-Latn").await?, OTHER);
    session.end().await?;
    Ok(())
}

/// La même langue est remplacée, texte **et** mode, et la relecture rend la
/// piste neuve en entier.
///
/// Deux mutations meurent ici : une insertion qui n'écraserait pas, laissant
/// `fr` sur son premier texte ; et un `piste()` vidé dans `report::read`,
/// que rien ne voyait — `mode` et `style`, que `GET_DESCRIPTION` promet,
/// n'étaient lus par aucune assertion de `subtitles_get`.
#[tokio::test]
async fn the_same_language_is_replaced_text_and_mode() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    success(&set(&mut session, "fr", HAND_WRITTEN).await?)?;
    success(&set(&mut session, "sr-Latn", OTHER).await?)?;

    let replaced = session
        .call(
            SET,
            json!({
                "language": "fr",
                "mode": "burn_in",
                "style": { "font": "DejaVu Sans", "size": 48, "margin": 40 },
                "srt": OTHER,
            }),
        )
        .await?;
    assert_eq!(
        success(&replaced)?,
        &json!({
            "language": "fr",
            "mode": "burn_in",
            "style": { "font": "DejaVu Sans", "size": 48, "margin": 40, "preset": null, "karaoke": null,
                "positions": [] },
            "languages": ["fr", "sr-Latn"],
        }),
        "toujours deux pistes, la première remplacée"
    );
    // Relue par GET, la piste remplacée porte son mode et ses trois champs
    // de style : sans cette assertion, tout le `burn_in` de la réponse de
    // `subtitles_get` n'était éprouvé par rien.
    assert_eq!(
        get_body(&mut session, "fr").await?,
        json!({
            "language": "fr",
            "mode": "burn_in",
            "style": { "font": "DejaVu Sans", "size": 48, "margin": 40, "preset": null, "karaoke": null,
                "positions": [] },
            "srt": OTHER,
        })
    );
    session.end().await?;
    Ok(())
}
