//! Le `.mcp.json` de la racine du dépôt, éprouvé sur le binaire
//! d'aujourd'hui (SV-161).
//!
//! Le fichier est un exemple qu'on copie : rien dans le dépôt ne le lance,
//! et un transport faux, une commande mal écrite, un drapeau retiré par un
//! renommage ou une variable posée à vide s'y verraient chez le lecteur,
//! pas ici. Les trois tests le lancent donc vraiment.
//!
//! Ce qu'ils ne partagent pas avec `initialize.rs` et `roots.rs` : le
//! client d'épreuve de `client/mod.rs` lance le binaire avec des arguments
//! écrits dans le test et l'environnement du processus. Ici, tout vient
//! **du fichier** — transport, commande, arguments, environnement —, et la
//! racine relative qu'il écrit est rendue absolue pour que le répertoire de
//! travail ne puisse pas en tenir lieu.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Map, Value, json};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le serveur que le fichier publie, tel qu'un client MCP le lit.
fn published() -> Result<Map<String, Value>, Box<dyn StdError>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.mcp.json");
    let text = fs::read_to_string(&path)?;
    // Le JSON d'abord : un fichier que `serde_json` refuse est un fichier
    // qu'aucun client ne lira, et le test s'arrête là.
    let file: Value = serde_json::from_str(&text)?;
    file["mcpServers"]["svarog"]
        .as_object()
        .cloned()
        .ok_or_else(|| format!("{} : aucun serveur « svarog »", path.display()).into())
}

/// Les arguments du fichier, tels qu'on les passe à un processus.
fn args(server: &Map<String, Value>) -> Result<Vec<String>, Box<dyn StdError>> {
    server["args"]
        .as_array()
        .ok_or("« args » n'est pas une liste")?
        .iter()
        .map(|arg| {
            arg.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "un argument n'est pas une chaîne".into())
        })
        .collect()
}

/// Les variables du fichier, avec leur valeur telle qu'elle y est écrite.
fn env(server: &Map<String, Value>) -> BTreeMap<String, String> {
    server["env"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
        .collect()
}

/// La commande que le fichier nomme est le binaire que ce paquet produit.
///
/// La mutation qu'il tue : écrire `svarog` ou `svarog-mcp-server` dans
/// `command`. Le fichier resterait du JSON valide, `claude mcp add` le
/// prendrait, et le serveur ne se lancerait jamais chez le lecteur.
/// Vérifié : la mutation fait tomber ce test.
#[test]
fn the_command_it_names_is_the_binary_this_package_builds() -> TestResult {
    let built = Path::new(env!("CARGO_BIN_EXE_svarog-mcp"))
        .file_stem()
        .ok_or("binaire sans nom")?
        .to_string_lossy()
        .into_owned();
    assert_eq!(published()?["command"], json!(built));
    Ok(())
}

/// Le fichier ne pose aucune valeur d'environnement.
///
/// Une valeur utile y serait un chemin de poste dans un fichier versionné,
/// et une valeur vide n'est pas une variable absente. Mesuré sur
/// `SVAROG_FFMPEG_DIR=` : `ffmpeg_bin/locate.rs` met le répertoire déclaré
/// devant le `PATH`, et `""` y devient un chemin relatif résolu contre le
/// répertoire de travail du serveur — s'il porte `ffmpeg` **et** `ffprobe`,
/// il gagne sur le `PATH`, et le refus de `render_start` passe de
/// `not_found` à `launch`, qui dit moins la vérité. Les huit variables sont
/// documentées sans valeur dans `docs/mcp/claude-code.md` ; elles se posent
/// dans l'`env` après copie du fichier.
///
/// La mutation qu'il tue : remettre `"SVAROG_FFMPEG_DIR": ""` — ou toute
/// autre valeur — dans l'`env` du fichier. Vérifié : elle fait tomber ce
/// test.
#[test]
fn the_file_poses_no_environment_value() -> TestResult {
    let posed = env(&published()?);
    assert!(
        posed.is_empty(),
        "le fichier pose {posed:?} ; il ne doit poser aucune valeur"
    );
    Ok(())
}

/// Le fichier lance un serveur qui répond, et borné par ce qu'il déclare.
///
/// La racine `.` du fichier est remplacée par un répertoire de test
/// absolu, et le serveur est lancé **ailleurs** : si le répertoire de
/// travail était aussi la racine, une racine perdue en route ne se verrait
/// pas — c'est le répertoire courant que `Roots::declare` prend quand
/// aucune racine n'est déclarée.
///
/// Le transport est éprouvé avec : le fichier lance le serveur, ce qui
/// n'a de sens qu'en stdio — un serveur HTTP se lance à la main et ne
/// prend ni `command` ni `args` dans une entrée `http`. Un `"type": "sse"`
/// écrit par mégarde laisserait le reste du fichier juste et aucun client
/// ne joindrait le serveur.
///
/// Les mutations qu'il tue : `"type"` posé à `"sse"` ou `"http"` ; `--root`
/// écrit `--roots` (démarrage refusé, code 2) ; les deux arguments retirés
/// du fichier (le serveur se bornerait au répertoire de travail, et le
/// premier `project_new` serait refusé) ; `"SVAROG_TTS": ""` ajouté à
/// l'environnement du fichier — une variable vide n'est pas une variable
/// absente, et le chargement de la configuration refuse le démarrage.
/// Vérifié : chacune fait tomber ce test.
#[test]
fn the_configuration_it_publishes_starts_a_server_bounded_by_its_root() -> TestResult {
    let server = published()?;
    assert_eq!(
        server["type"],
        json!("stdio"),
        "le .mcp.json du dépôt lance son propre serveur, en stdio"
    );
    let racine = test_dir("racine")?;
    let ailleurs = test_dir("ailleurs")?;
    let refuse = ailleurs.join("dehors.svarog");
    let declared = rooted(&args(&server)?, &racine);
    let requests = requests(&racine.join("dedans.svarog"), &refuse);
    let output = session(&ailleurs, &declared, &env(&server), &requests)?;
    assert!(output.status.success(), "sortie {}", output.status);

    let replies = replies(&output)?;
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], json!("svarog"));
    assert_ne!(
        replies[1]["result"]["isError"],
        json!(true),
        "{}",
        replies[1]
    );
    assert_eq!(
        replies[2]["result"]["isError"],
        json!(true),
        "{}",
        replies[2]
    );
    assert_eq!(
        replies[2]["result"]["structuredContent"]["code"],
        json!("path_outside_roots"),
        "{}",
        replies[2]
    );
    assert!(!refuse.exists(), "{}", refuse.display());
    Ok(())
}

/// Les arguments du fichier, sa racine relative rendue absolue.
fn rooted(args: &[String], racine: &Path) -> Vec<String> {
    args.iter()
        .map(|arg| {
            if arg == "." {
                racine.to_string_lossy().into_owned()
            } else {
                arg.clone()
            }
        })
        .collect()
}

/// La séquence envoyée : ouvrir la session, puis créer un projet sous la
/// racine déclarée, puis un hors d'elle.
fn requests(dedans: &Path, dehors: &Path) -> Vec<Value> {
    vec![
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "svarog-mcp-json", "version": "0" },
            },
        }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        new_project(2, dedans),
        new_project(3, dehors),
    ]
}

fn new_project(id: u64, path: &Path) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {
            "name": "project_new",
            "arguments": {
                "path": path.to_string_lossy(),
                "name": "Configuration",
                "frame_rate": "25/1",
                "resolution": { "width": 1920, "height": 1080 },
            },
        },
    })
}

/// Le binaire lancé dans `dir` — le répertoire de travail du client —
/// avec les arguments et les variables du fichier, nourri de `messages`,
/// puis stdin fermé : le serveur sort, et tout ce qu'il a écrit est là.
///
/// stderr est hérité : un journal qui remplirait un tube pendant que la
/// lecture attend stdout bloquerait le test.
fn session(
    dir: &Path,
    args: &[String],
    env: &BTreeMap<String, String>,
    messages: &[Value],
) -> Result<Output, Box<dyn StdError>> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"))
        .args(args)
        .current_dir(dir)
        // Avant les variables du fichier, jamais après : le cache du
        // service des médias naît au démarrage (SV-141), et le test ne
        // remplit pas celui du poste. Le fichier garde le dernier mot.
        //
        // Un cache **à ce test**, comme chaque serveur que lance
        // `client/mod.rs` a le sien (`own_cache`) : `DiskCache::new`
        // réécrit son index à chaque construction, et deux serveurs qui
        // démarrent en même temps sur le même répertoire s'y disputent un
        // renommage, que le perdant paie de son démarrage.
        .env("SVAROG_CACHE_DIR", dir.join("cache"))
        .envs(env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or("stdin du serveur absent")?;
    for message in messages {
        writeln!(stdin, "{message}")?;
    }
    drop(stdin);
    Ok(child.wait_with_output()?)
}

/// Les réponses, dans l'ordre des identifiants ; les notifications du
/// serveur n'en sont pas.
fn replies(output: &Output) -> Result<Vec<Value>, Box<dyn StdError>> {
    let mut replies = std::str::from_utf8(&output.stdout)?
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).map_err(Into::into))
        .collect::<Result<Vec<_>, Box<dyn StdError>>>()?;
    replies.retain(|reply| reply["id"].is_number());
    if replies.len() < 3 {
        return Err(format!("trois réponses attendues, reçu {replies:?}").into());
    }
    replies.sort_by_key(|reply| reply["id"].as_u64().unwrap_or_default());
    Ok(replies)
}

/// Un répertoire à soi sous la cible, vide.
fn test_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sv161-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
