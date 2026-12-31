//! L'épreuve manuelle contre le vrai service `ElevenLabs` (SV-148) :
//! ignorée par défaut, jamais jouée par la barrière ni par la CI.
//!
//! **Elle coûte 8 caractères à chaque passe** — « Bonjour. », point compris
//! —, pris sur le forfait du compte dont la clé est posée. Le projet est
//! écrit dans un dossier neuf à chaque passe : une phrase rangée par une
//! passe précédente ne la rend pas gratuite. La seconde demande de la même
//! phrase, elle, ne coûte rien : elle est reprise de `voix/` sans joindre
//! le service, et c'est ce que l'épreuve vérifie.
//!
//! Elle lit deux variables dans l'environnement de celui qui la lance :
//! `ELEVENLABS_API_KEY`, que le binaire lit aussi, et `ELEVENLABS_VOICE_ID`,
//! l'identifiant d'une voix du compte, que seule cette épreuve lit. Sans
//! l'une ou l'autre, elle échoue en nommant celle qui manque, sans rien
//! lancer. La commande qui la joue est dans `docs/mcp/claude-code.md`.
//!
//! **Ce qu'elle juge** : le vrai câblage (`SVAROG_TTS=elevenlabs`), le
//! fichier rendu rangé tel que le service le rend, en MP3, puis importé ;
//! le coût que le service annonce ; la reprise sans frais. Et la clé : elle
//! est cherchée dans tout ce que le serveur écrit, réponses et journal en
//! `debug`, avant que rien n'en soit montré.

// Les deux réponses se montrent sur stderr, pour qui lance l'épreuve à la
// main : la durée rendue et le coût annoncé sont ce qu'il vient relever.
#![allow(clippy::print_stderr)]

mod peer;

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::peer::Peer;

type TestResult = Result<(), Box<dyn StdError>>;

/// La variable de la clé, celle que le câblage lit.
const KEY: &str = "ELEVENLABS_API_KEY";

/// La variable de la voix, que seule cette épreuve lit.
const VOICE: &str = "ELEVENLABS_VOICE_ID";

/// La phrase : huit caractères, point compris.
const PHRASE: &str = "Bonjour.";

#[test]
#[ignore = "joint le vrai service ElevenLabs et coûte 8 caractères : docs/mcp/claude-code.md"]
fn bonjour_is_said_by_elevenlabs_then_reused_without_paying_twice() -> TestResult {
    let key = required(KEY)?;
    let voice = required(VOICE)?;
    let dir = test_dir()?;
    let env = [("SVAROG_TTS", "elevenlabs"), (KEY, key.as_str())];
    let mut peer = Peer::spawn(&dir, &env)?;
    peer.open_session()?;
    let project = json!({
        "path": dir.join("bonjour.svarog").to_string_lossy(),
        "name": "Bonjour",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let opened = peer.tool("project_new", &project)?;
    let said = json!({ "text": PHRASE, "voice_id": voice });
    let first = peer.tool("speech_synthesize", &said)?;
    let again = peer.tool("speech_synthesize", &said)?;
    let whole = peer.finish()?;
    // Avant toute assertion qui montrerait une réponse : une clé sortie ne
    // doit pas l'être une seconde fois par le message d'échec.
    assert!(!whole.contains(&key), "la clé est sortie du serveur");
    success(&opened)?;
    let (first, again) = (success(&first)?, success(&again)?);
    eprintln!("première : {first}\nseconde  : {again}");

    paid_once(first)?;
    assert_eq!(again["reused"], json!(true), "{again}");
    assert_eq!(again["cost"], Value::Null, "{again}");
    assert_eq!(again["media_id"], first["media_id"], "{again}");
    assert_eq!(again["path"], first["path"], "{again}");
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// La première réponse : le service joint, sa facture annoncée, le fichier
/// rangé dans `voix/` sous l'extension de ce qu'il a rendu, et une durée.
fn paid_once(first: &Value) -> TestResult {
    assert_eq!(first["reused"], json!(false), "{first}");
    assert_eq!(
        first["cost"],
        json!({ "units": 8, "unit": "characters" }),
        "{first}"
    );
    let path = first["path"].as_str().ok_or("path absent")?;
    let stem = path
        .strip_prefix("voix/")
        .and_then(|name| name.strip_suffix(".mp3"))
        .ok_or_else(|| format!("voix/<nom>.mp3 attendu : {path}"))?;
    assert!(
        stem.len() == 32 && stem.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{path}"
    );
    assert_ne!(first["duration_display"], json!("00:00:00.000"), "{first}");
    assert!(first["media_id"].is_string(), "{first}");
    Ok(())
}

/// La variable `name`, posée et non vide ; sinon une erreur qui la nomme,
/// sans jamais montrer de valeur.
fn required(name: &str) -> Result<String, Box<dyn StdError>> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{name} absente : cette épreuve joint le vrai service").into())
}

/// Le contenu structuré d'un appel qui a abouti.
fn success(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] == json!(true) {
        return Err(format!("refus : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Un dossier neuf sous la cible : la seule racine du serveur.
fn test_dir() -> Result<PathBuf, Box<dyn StdError>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("sv148-elevenlabs-{}", std::process::id()));
    // Le reste d'une passe interrompue sous le même numéro : rien à en
    // garder, et son absence n'est pas une erreur.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
