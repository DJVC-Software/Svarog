//! Le binaire, lancé comme un client MCP le lance : `initialize`,
//! `notifications/initialized` puis `tools/list` sur stdin, réponses lues
//! sur stdout. C'est le critère de SV-138 sans l'inspector, qui est
//! interactif.
//!
//! Le temps du lancement (`spawn`) jusqu'à la réponse `initialize`, première
//! ligne de stdout, est écrit dans `perf/mcp-startup.log` du répertoire
//! cible, une ligne par lancement, et rapporté sur stderr (procédure et
//! mesures : `docs/perf/mcp.md`). Le budget (< 100 ms, docs/INGENIERIE.md
//! § 4.2) est mesuré ici, pas asserté : l'assertion, au p95 de dix
//! lancements sur les trois OS de la CI, est le critère de SV-186.
//!
//! Ce que `--root` borne est dans `roots.rs` ; le client d'épreuve est
//! commun aux deux (`client/mod.rs`). Le transport HTTP, `--http`, a son
//! banc à lui (`http/`).

mod client;

use std::error::Error as StdError;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::client::{Server, TestResult, initialize_request};

/// Une ligne par lancement : opération, profil, ms.
#[expect(
    clippy::print_stderr,
    reason = "la mesure se rapporte au lecteur du journal de test, sans abonné `tracing`"
)]
fn record_startup(elapsed: Duration) -> Result<(), Box<dyn StdError>> {
    // `CARGO_TARGET_TMPDIR` est `<cible>/tmp`, quel que soit `CARGO_TARGET_DIR` ;
    // le journal va dans `<cible>/perf`, à côté de ceux de `media`.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .parent()
        .ok_or("répertoire cible sans parent")?
        .join("perf");
    fs::create_dir_all(&dir)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("mcp-startup.log"))?;
    let profile = if cfg!(debug_assertions) {
        "dev"
    } else {
        "release"
    };
    writeln!(log, "initialize\t{profile}\t{} ms", elapsed.as_millis())?;
    eprintln!(
        "svarog-mcp : lancement -> réponse initialize en {} ms ({profile})",
        elapsed.as_millis()
    );
    Ok(())
}

/// Les outils que le binaire sert, par ordre alphabétique : ce que l'agent
/// voit en ouvrant une session. Écrits ici, jamais dérivés du routeur —
/// c'est le catalogue publié qui est le contrat, et un outil qui
/// disparaîtrait du câblage disparaîtrait aussi de ce qu'on en dériverait.
const PUBLISHED: [&str; 22] = [
    "audio_edit",
    "media_analyze",
    "media_import",
    "media_info",
    "media_list",
    "preview",
    "project_close",
    "project_new",
    "project_open",
    "project_save",
    "render_cancel",
    "render_start",
    "render_status",
    "speech_synthesize",
    "speech_voices",
    "subtitles_get",
    "subtitles_set",
    "text_layer_edit",
    "timeline_edit",
    "timeline_inspect",
    "timeline_redo",
    "timeline_undo",
];

/// Les numéraux français de un à vingt-deux : `docs/mcp/claude-code.md` écrit en
/// toutes lettres le compte des outils, et l'épreuve doit pouvoir le former.
const NUMERALS: [&str; 22] = [
    "un",
    "deux",
    "trois",
    "quatre",
    "cinq",
    "six",
    "sept",
    "huit",
    "neuf",
    "dix",
    "onze",
    "douze",
    "treize",
    "quatorze",
    "quinze",
    "seize",
    "dix-sept",
    "dix-huit",
    "dix-neuf",
    "vingt",
    "vingt et un",
    "vingt-deux",
];

/// Le document d'entrée du serveur se dit mesuré : son compte d'outils est
/// donc celui du binaire, ou sa transcription enregistrée ne se reproduit
/// plus.
///
/// Rien ne le gardait, et l'écart a vécu tout SV-154 : deux outils de plus
/// au câblage, trois mentions de prose et une ligne de transcription restées
/// à douze, `just check` vert. Le texte est comparé espaces écrasés : une
/// mention de prose passe la ligne en son milieu.
///
/// Les trois mentions sont comptées, non cherchées : une seule reprise sur
/// les trois laisse le compte à un, et un outil de plus laisse le compte à
/// zéro. Chercher en plus les numéraux périmés accuserait « ces deux outils
/// seuls », qui ne compte pas le catalogue.
#[test]
fn the_entry_document_names_as_many_tools_as_the_binary_publishes() -> TestResult {
    let page = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/mcp/claude-code.md"),
    )?;
    let flat = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let named = *NUMERALS
        .get(PUBLISHED.len() - 1)
        .ok_or("la table des numéraux s'arrête à vingt-deux : l'étendre avec le catalogue")?;
    assert_eq!(
        flat.matches(&format!("{named} outils")).count(),
        3,
        "« {named} outils », attendu trois fois en prose"
    );
    let recorded = format!("tools/list {} outils", PUBLISHED.len());
    assert!(flat.contains(&recorded), "transcription : « {recorded} »");
    Ok(())
}

/// Les outils que le binaire sert vraiment, par leur nom : la bibliothèque
/// les publie sous instantané, mais rien d'autre ne dit qu'ils ont traversé
/// le câblage et le transport.
fn published_names(reply: &Value) -> Result<Vec<String>, Box<dyn StdError>> {
    let tools = reply["result"]["tools"]
        .as_array()
        .ok_or_else(|| format!("liste d'outils absente : {reply}"))?;
    Ok(tools
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect())
}

/// Le nom de ce test est cité par la procédure de mesure du démarrage
/// (`docs/perf/mcp.md`) : `cargo nextest` refuse un filtre qui ne désigne
/// rien, sans rien écrire dans le journal. Le renommer, c'est la mettre à
/// jour dans le même commit.
#[test]
fn initialize_names_svarog_and_tools_list_carries_every_published_tool() -> TestResult {
    let started = Instant::now();
    let mut server = Server::spawn_with(&[], &[])?;
    server.send(&initialize_request(1, "2025-06-18"))?;
    let reply = server.next_message()?;
    record_startup(started.elapsed())?;
    assert_eq!(reply["id"], 1, "{reply}");
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18", "{reply}");
    assert_eq!(reply["result"]["serverInfo"]["name"], "svarog", "{reply}");
    assert!(
        reply["result"]["capabilities"]["tools"].is_object(),
        "{reply}"
    );
    // La ressource du projet (SV-156) et l'abonnement que ses notifications
    // tiennent (SV-276), tels que le binaire les annonce à un client.
    assert_eq!(
        reply["result"]["capabilities"]["resources"],
        json!({ "subscribe": true }),
        "{reply}"
    );
    // La version et les op de chaque outil (SV-491), pour qu'un client qui
    // garde les schémas d'une session d'avant voie qu'une op est née.
    let instructions = reply["result"]["instructions"].as_str().unwrap_or_default();
    let version = reply["result"]["serverInfo"]["version"]
        .as_str()
        .unwrap_or_default();
    assert!(version.contains('+'), "{reply}");
    assert!(instructions.contains(version), "{reply}");
    assert!(instructions.contains("timeline_edit (insert"), "{reply}");

    server.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
    server.send(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }))?;
    let reply = server.next_message()?;
    assert_eq!(reply["id"], 2, "{reply}");
    assert_eq!(published_names(&reply)?, PUBLISHED, "{reply}");

    let status = server.close()?;
    assert!(status.success(), "sortie {status}");
    // stdout est le transport : après la dernière réponse, plus rien.
    let rest = server.drain()?;
    assert!(
        rest.is_empty(),
        "stdout après la dernière réponse : {rest:?}"
    );
    Ok(())
}
