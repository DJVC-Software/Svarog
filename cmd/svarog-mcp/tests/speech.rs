//! Le serveur démarre et sert quel que soit le moteur de synthèse que
//! l'environnement nomme, clé posée ou non (SV-148).
//!
//! C'est la décision du câblage, éprouvée sur le binaire : le moteur se
//! construit au premier outil de parole, jamais au démarrage. Les tests de
//! la bibliothèque le prouvent sur une fabrique qu'ils comptent ; aucun ne
//! traverse `main.rs`, si bien qu'un `main.rs` qui construirait le moteur
//! avant `initialize` — et refuserait de démarrer sans clé — ne ferait
//! tomber qu'ici.
//!
//! Puis les deux outils de parole, appelés sur le vrai câblage : chaque
//! moteur indisponible y est un refus nommé ; et une clé factice que le
//! câblage lit pour de bon ne sort ni dans une réponse ni dans le journal
//! (`peer/mod.rs`).
//!
//! Les clés sont **retirées** de l'environnement du serveur, pas
//! seulement non posées : celui qui lance la suite peut en avoir une, et
//! le test ne doit ni dépendre d'elle ni la transmettre.
//!
//! **Rien ne sort sur le réseau, même si le câblage régresse.** Chaque
//! serveur que les outils de parole appellent a pour mandataire un
//! mandataire mort de la boucle locale (`proxy/mod.rs`) : un moteur distant
//! qui se construirait à tort — la garde hors ligne retirée, par exemple —
//! joindrait ce mandataire, qui ne relaie rien, et l'épreuve le verrait.
//! Le seul cas qui construit un moteur distant le fait exprès, pour que la
//! clé soit lue et mise dans une requête, et c'est encore ce mandataire
//! qu'il joint.

mod peer;
mod proxy;

use std::error::Error as StdError;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

use crate::peer::Peer;
use crate::proxy::DeadProxy;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les variables où les adaptateurs distants attendent leur clé.
const KEYS: [&str; 2] = ["ELEVENLABS_API_KEY", "GOOGLE_TTS_API_KEY"];

/// Une clé factice qu'on reconnaît : l'épreuve la cherche dans tout ce que
/// le serveur écrit. Aucun service ne l'accepterait, et aucun n'est joint.
const RECOGNIZABLE: &str = "sk-svarog-epreuve-7f3a9c41";

/// Un cas : son nom, ce qu'il pose dans l'environnement, et le refus
/// attendu, code et détails réunis.
type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], Value);

/// `initialize`, la notification qui la clôt, puis `tools/list`.
fn handshake() -> [Value; 3] {
    [
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "svarog-mcp-test", "version": "0" }
            }
        }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    ]
}

/// Le binaire sous `env`, sans aucune clé, nourri de la poignée de main
/// puis stdin fermé : il sort, et tout ce qu'il a écrit est là.
fn session(dir: &Path, env: &[(&str, &str)]) -> Result<Output, Box<dyn StdError>> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"));
    command
        .args(["--root", &dir.to_string_lossy()])
        // Un cache à ce test : deux serveurs qui démarrent ensemble sur le
        // même cache s'y disputent l'index (`mcp_json.rs`).
        .env("SVAROG_CACHE_DIR", dir.join("cache"))
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    for key in KEYS {
        command.env_remove(key);
    }
    let mut child = command.spawn()?;
    let mut stdin = child.stdin.take().ok_or("stdin du serveur absent")?;
    for message in handshake() {
        writeln!(stdin, "{message}")?;
    }
    drop(stdin);
    Ok(child.wait_with_output()?)
}

/// Les réponses, identifiant par identifiant.
fn replies(output: &Output) -> Result<Vec<Value>, Box<dyn StdError>> {
    let replies = std::str::from_utf8(&output.stdout)?
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(replies
        .into_iter()
        .filter(|reply| reply["id"].is_number())
        .collect())
}

fn test_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sv148-{name}-{}", std::process::id()));
    // Le reste d'une passe précédente, s'il y en a : son absence n'est
    // pas une erreur.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Les quatre états où un moteur construit au démarrage refuserait de
/// servir : le défaut, que ce binaire ne livre pas ; chaque service
/// distant sans sa clé ; un service distant hors ligne.
#[test]
fn the_server_starts_without_any_key_whatever_engine_is_named() -> TestResult {
    let cases: [(&str, &[(&str, &str)]); 4] = [
        ("piper", &[("SVAROG_TTS", "piper")]),
        ("elevenlabs", &[("SVAROG_TTS", "elevenlabs")]),
        ("google", &[("SVAROG_TTS", "google-tts")]),
        (
            "hors-ligne",
            &[("SVAROG_TTS", "elevenlabs"), ("SVAROG_OFFLINE", "1")],
        ),
    ];
    for (name, env) in cases {
        let output = session(&test_dir(name)?, env)?;
        assert!(output.status.success(), "{name} : sortie {}", output.status);
        let replies = replies(&output)?;
        assert_eq!(replies.len(), 2, "{name} : {replies:?}");
        let [initialized, listed] = [&replies[0], &replies[1]];
        assert_eq!(
            initialized["result"]["serverInfo"]["name"],
            json!("svarog"),
            "{name} : {initialized}"
        );
        assert!(listed["result"]["tools"].is_array(), "{name} : {listed}");
    }
    Ok(())
}

/// Les trois moteurs indisponibles, et le refus que chacun doit rendre :
/// rien de posé ; `ElevenLabs` sans sa clé, celle de Google posée ;
/// `ElevenLabs` hors ligne, sa clé posée.
fn unavailable() -> [Case<'static>; 3] {
    [
        (
            "rien",
            &[],
            json!({
                "code": "no_synthesizer",
                "provider": "piper",
                "variable": "SVAROG_TTS",
                "accepted": ["elevenlabs", "google-tts"],
            }),
        ),
        (
            "sans-cle",
            &[
                ("SVAROG_TTS", "elevenlabs"),
                ("GOOGLE_TTS_API_KEY", RECOGNIZABLE),
            ],
            json!({
                "code": "missing_credential",
                "provider": "eleven_labs",
                "variable": "ELEVENLABS_API_KEY",
            }),
        ),
        (
            "hors-ligne-cle",
            &[
                ("SVAROG_TTS", "elevenlabs"),
                ("SVAROG_OFFLINE", "1"),
                ("ELEVENLABS_API_KEY", RECOGNIZABLE),
            ],
            json!({ "code": "offline", "provider": "eleven_labs", "variable": "SVAROG_OFFLINE" }),
        ),
    ]
}

/// Le vrai câblage, par les deux outils de parole : chaque moteur
/// indisponible est refusé sous son code, la variable en cause nommée, la
/// cause journalisée une fois — et la clé factice posée n'apparaît nulle
/// part, ni dans les réponses ni dans le journal en `debug`.
///
/// Aucun cas ne doit construire de client : hors ligne se juge avant la
/// clé, et la clé posée sans `SVAROG_OFFLINE` est celle d'un moteur que
/// `SVAROG_TTS` ne choisit pas. Le mandataire mort le vérifie : il ne doit
/// rien entendre.
#[test]
fn an_unavailable_engine_is_refused_by_name_and_no_key_leaves_the_server() -> TestResult {
    for (name, env, expected) in unavailable() {
        let proxy = DeadProxy::start()?;
        let (refusals, whole) = speak_to(&test_dir(name)?, env, &proxy)?;
        for refused in refusals {
            assert_eq!(refused, expected, "{name}");
        }
        assert!(!whole.contains(RECOGNIZABLE), "{name} : la clé est sortie");
        let logged = whole.matches("moteur de synthèse indisponible").count();
        assert_eq!(logged, 1, "{name} : {whole}");
        assert_eq!(proxy.heard(), Vec::<String>::new(), "{name} : réseau");
    }
    Ok(())
}

/// La clé lue pour de bon : `SVAROG_TTS=elevenlabs`, la clé factice posée,
/// en ligne. Le câblage la lit, bâtit le client, et les deux outils
/// joignent le service — par le mandataire mort, qui refuse le tunnel. La
/// clé ne sort ni dans une réponse ni dans le journal en `debug`, et le
/// mandataire n'en a rien reçu : `CONNECT` n'emporte que l'hôte.
#[test]
fn a_key_the_wiring_reads_never_leaves_the_server() -> TestResult {
    let proxy = DeadProxy::start()?;
    let env = [
        ("SVAROG_TTS", "elevenlabs"),
        ("ELEVENLABS_API_KEY", RECOGNIZABLE),
    ];
    let (refusals, whole) = speak_to(&test_dir("en-ligne-cle")?, &env, &proxy)?;
    let heard = proxy.heard();

    for refused in refusals {
        assert_eq!(
            refused,
            json!({ "code": "unreachable", "provider": "eleven_labs" })
        );
    }
    assert!(!whole.contains(RECOGNIZABLE), "la clé est sortie : {whole}");
    // L'oracle : le service a bien été visé, et par le mandataire seul —
    // sans quoi la clé n'aurait été ni lue ni mise dans une requête.
    assert!(!heard.is_empty(), "aucune requête n'est partie");
    for head in &heard {
        assert!(head.starts_with("CONNECT api.elevenlabs.io:443 "), "{head}");
        assert!(!head.contains(RECOGNIZABLE), "{head}");
    }
    Ok(())
}

/// Un projet ouvert sous `dir`, puis les deux outils de parole, sur un
/// serveur dont `proxy` est le seul mandataire : leurs refus, réduits au
/// code et aux détails, et tout ce que le serveur a écrit.
///
/// Les trois variables que `reqwest` lit pour un hôte `https` visent
/// `proxy`, et la liste d'exclusions est vidée : celui qui lance la suite
/// peut en avoir une, `NO_PROXY=*` compris.
fn speak_to(
    dir: &Path,
    env: &[(&str, &str)],
    proxy: &DeadProxy,
) -> Result<([Value; 2], String), Box<dyn StdError>> {
    let url = proxy.url();
    let mut env = env.to_vec();
    for variable in ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY"] {
        env.push((variable, url.as_str()));
    }
    env.push(("NO_PROXY", ""));
    let mut peer = Peer::spawn(dir, &env)?;
    peer.open_session()?;
    let project = json!({
        "path": dir.join("projet.svarog").to_string_lossy(),
        "name": "Voix",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let opened = peer.tool("project_new", &project)?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    let said = json!({ "text": "Dobar dan", "voice_id": "21m00Tcm4TlvDq8ikWAM" });
    let said = peer.tool("speech_synthesize", &said)?;
    let listed = peer.tool("speech_voices", &json!({ "language": "sr" }))?;
    let whole = peer.finish()?;
    Ok(([reduced(&said)?, reduced(&listed)?], whole))
}

/// Un refus réduit à ce que l'épreuve compare : son code et ses détails.
fn reduced(result: &Value) -> Result<Value, Box<dyn StdError>> {
    if result["isError"] != json!(true) {
        return Err(format!("refus attendu : {result}").into());
    }
    let refused = &result["structuredContent"];
    let mut fields = refused["details"].clone();
    let object = fields
        .as_object_mut()
        .ok_or_else(|| format!("détails absents : {refused}"))?;
    object.insert("code".to_owned(), refused["code"].clone());
    Ok(fields)
}
