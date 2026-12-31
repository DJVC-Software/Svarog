//! Le critère de SV-441 : un épisode type monté par le binaire, à
//! l'ancienne puis à la nouvelle, et ce que chaque montage a coûté en
//! appels et en octets échangés.
//!
//! L'ancien montage est celui du script des épisodes 3D d'avant SV-430
//! (`episode/old.rs`) ; le nouveau prend les raccourcis de SV-430 et
//! SV-441 (`episode/new.rs`). Les deux doivent laisser la même timeline,
//! relue avant la fermeture — mêmes pistes, autant de clips et de calques
//! sur chacune, même durée —, sans quoi le nouveau coûterait moins en
//! montant moins.
//!
//! Les chiffres s'impriment sur stderr (`--no-capture` pour les voir) ;
//! l'épreuve affirme la cible du ticket, six appels au plus, et que le
//! nouveau montage échange moins d'octets que l'ancien. Elle mesure aussi
//! ce que pèsent `timeline_inspect` et `media_list` sur le projet monté,
//! hors du coût des montages : l'agent du nouveau montage n'en a plus
//! besoin.
//!
//! L'épisode entier de SV-434, monté et exporté par la recette
//! `docs/mcp/episode.md`, est l'épreuve de `whole.rs`, dans ce banc pour
//! en partager l'agent et les médias.
//!
//! Sans ffmpeg, elle saute en le disant, sauf sous
//! `SVAROG_REQUIRE_FFMPEG`, où son saut est un échec.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use self::agent::{Agent, Cost};
use self::client::TestResult;

// Ce banc est un répertoire : sans ce chemin, `client` se chercherait à
// côté de `main.rs` au lieu du client que les bancs du binaire partagent.
mod agent;
#[path = "../client/mod.rs"]
mod client;
mod episode;
mod media;
mod whole;

/// La cible du ticket.
const MOST_CALLS: usize = 6;

/// Un dossier neuf pour l'épreuve `name`, sous la cible de Cargo.
fn test_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    // Un reste d'une exécution interrompue sous le même numéro : rien à en
    // garder, et son absence n'est pas une erreur.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn an_episode_mounts_in_six_calls_and_fewer_bytes_than_before() -> TestResult {
    let Some(binaries) = media::ffmpeg("montage")? else {
        return Ok(());
    };
    let dir = test_dir("sv441")?;
    let files = media::make(&binaries, &dir)?;
    let old = mounted(&dir, "ancien", |agent| {
        episode::old::mount(agent, &dir, &files)
    })?;
    let new = mounted(&dir, "nouveau", |agent| {
        episode::new::mount(agent, &dir, &files)
    })?;
    print(&old, &new);
    assert_eq!(new.shape, old.shape, "les deux montages diffèrent");
    let count = |name: &str| new.shape[name].as_array().map(Vec::len);
    assert_eq!(
        (count("clips"), count("layers")),
        (Some(7), Some(4)),
        "{}",
        new.shape
    );
    assert!(new.cost.calls <= MOST_CALLS, "{:?}", new.cost);
    let total = |cost: Cost| cost.sent + cost.received;
    assert!(
        total(new.cost) < total(old.cost),
        "{:?} contre {:?}",
        new.cost,
        old.cost
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Les chiffres des deux montages, sur stderr.
fn print(old: &Mounted, new: &Mounted) {
    eprintln!("montage   appels  envoyés   reçus    total");
    for (name, cost) in [("ancien", old.cost), ("nouveau", new.cost)] {
        let total = cost.sent + cost.received;
        eprintln!(
            "{name:8} {:7} {:8} {:7} {total:8}",
            cost.calls, cost.sent, cost.received
        );
    }
    let reads = &new.reads;
    eprintln!(
        "lectures du projet monté : timeline_inspect {} octets, media_list {} octets",
        reads.inspect, reads.media_list
    );
}

/// Un montage fait : ce qu'il a coûté, ce que sa timeline porte, et ce
/// que pèsent les deux lectures du projet monté.
struct Mounted {
    cost: Cost,
    shape: Value,
    reads: Reads,
}

/// Ce que pèsent `timeline_inspect` et `media_list` sur le projet monté.
struct Reads {
    inspect: usize,
    media_list: usize,
}

/// `mount` joué sur une session neuve, puis le projet `name` rouvert dans
/// une autre et relu.
fn mounted(
    dir: &Path,
    name: &str,
    mount: impl FnOnce(&mut Agent) -> Result<(), Box<dyn StdError>>,
) -> Result<Mounted, Box<dyn StdError>> {
    let mut agent = Agent::start(dir)?;
    mount(&mut agent)?;
    let cost = agent.cost;
    agent.end()?;
    let mut reader = Agent::start(dir)?;
    let path = dir.join(format!("{name}.svarog"));
    reader.call("project_open", &json!({ "path": path.to_string_lossy() }))?;
    let before = reader.cost.received;
    let page = reader.call("timeline_inspect", &json!({ "limit": 100 }))?;
    let inspect = reader.cost.received - before;
    reader.call("media_list", &json!({}))?;
    let media_list = reader.cost.received - before - inspect;
    reader.end()?;
    let reads = Reads {
        inspect,
        media_list,
    };
    Ok(Mounted {
        cost,
        shape: shape(&page)?,
        reads,
    })
}

/// Ce que la timeline porte, sans les identifiants de clips et de calques :
/// la durée ; par piste son nom, sa nature, ses comptes et son ducking ;
/// par clip sa place et son son ; par calque sa plage et son texte.
///
/// Les temps sont lus dans leur forme affichée : un projet garde la
/// fraction telle qu'écrite, `50/25` d'un côté et `2/1` de l'autre pour un
/// même instant. À 25 i/s, la milliseconde distingue toutes les trames.
fn shape(page: &Value) -> Result<Value, Box<dyn StdError>> {
    let listed = |name: &str| page[name].as_array().ok_or(format!("{name} absents"));
    let pick = |items: &[Value], fields: &[&str]| -> Vec<Value> {
        items
            .iter()
            .map(|item| {
                fields
                    .iter()
                    .map(|field| item.pointer(field).cloned())
                    .collect()
            })
            .collect()
    };
    let tracks = [
        "/name",
        "/kind",
        "/clip_count",
        "/layer_count",
        "/duck/depth",
    ];
    let clips = [
        "/position_display",
        "/duration_display",
        "/volume",
        "/fade_out_display",
    ];
    let layers = [
        "/range/start_display",
        "/range/duration_display",
        "/content",
    ];
    Ok(json!({
        "duration": page["duration_display"],
        "tracks": pick(listed("tracks")?, &tracks),
        "clips": pick(listed("clips")?, &clips),
        "layers": pick(listed("layers")?, &layers),
    }))
}
