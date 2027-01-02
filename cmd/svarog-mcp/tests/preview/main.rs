//! Les critères de SV-149 contre le vrai serveur : le binaire lancé, ses
//! outils appelés par `tools/call`, son aperçu construit au premier appel
//! sur le ffmpeg du poste. Aucun moteur d'épreuve. Ici, la timeline ;
//! l'image d'un média seul dans `medium.rs`, le plafond dans `ceiling.rs`,
//! la latence dans `latency.rs`. Qu'un appel d'une autre session aboutisse
//! pendant qu'une image se rend se joue en HTTP, à deux sessions
//! (`tests/http/preview.rs`).
//!
//! **Ce qui se compare.** L'image que l'outil rend est un WebP avec perte :
//! elle ne se compare pas au pixel près à la trame qu'elle encode. Mais
//! l'encodage est déterministe — la même trame, le même ffmpeg, le même
//! plafond donnent les mêmes octets —, si bien que l'épreuve refait le
//! chemin hors du serveur : la trame que le port rend pour le même instant
//! (`FramePreview` pour la timeline relue du fichier de projet,
//! `FrameSource` pour un média), encodée par le même encodeur sous le même
//! plafond, doit être l'image reçue, octet pour octet, et sa qualité celle
//! que la réponse dit. Le témoin est la trame suivante, encodée de même :
//! elle doit différer, sans quoi l'égalité ne prouverait rien.
//!
//! **Ce qui se lit hors du code.** Dimensions et format se lisent par
//! ffprobe sur les octets reçus, et l'objet de réponse doit dire la même
//! chose ; le plafond est recopié de l'ADR 0007, les largeurs du ticket.

// Un poste sans ffmpeg se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use svarog_timeline::Timecode;

use self::agent::{Agent, Outcome};
use self::client::TestResult;
use self::machine::{CEILING, fixture, machine};

mod agent;
mod block;
mod ceiling;
// Ce banc est un répertoire : sans ce chemin, `client` se chercherait à
// côté de `main.rs` au lieu du client que les bancs du binaire partagent.
#[path = "../client/mod.rs"]
mod client;
mod latency;
mod machine;
mod medium;
mod play;
mod play_apart;
mod play_captions;
mod play_live;
mod play_pieces;
mod play_text;
mod still;

/// La fixture 1080p de `just fixtures` : dix secondes, 25 i/s.
const FIXTURE: &str = "testsrc-1080p-10s.mp4";

/// Un répertoire à soi sous la cible, vide : la seule racine du serveur.
fn test_dir(name: &str) -> Outcome<PathBuf> {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sv149-{name}-{}", std::process::id()));
    // Un reste d'une exécution interrompue sous le même numéro : rien à en
    // garder, et son absence n'est pas une erreur.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// L'image d'un instant de la timeline, à chacune des trois tailles : les
/// dimensions que ffprobe lit des octets reçus sont celles du ticket sur
/// un cadre 1920 × 1080, l'objet de réponse dit les mêmes, le format est
/// celui que le bloc annonce, et l'image tient sous le plafond.
///
/// Mutation qui la fait tomber : `medium` rendu à la largeur de `small`
/// (`tools/preview/params.rs`).
#[test]
fn an_image_of_the_timeline_has_the_asked_size_and_the_announced_format_under_the_ceiling()
-> TestResult {
    let Some(machine) = machine("preview_sizes")? else {
        return Ok(());
    };
    let dir = test_dir("tailles")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    let (codec, mime) = machine.picture_format();
    for (size, width, height) in [
        ("small", 480, 270),
        ("medium", 960, 540),
        ("large", 1280, 720),
    ] {
        let image = agent.preview(&json!({ "op": "frame", "at": "2/1", "size": size }))?;
        let weight = image.bytes.len();
        assert!(weight <= CEILING, "{size} : {weight} octets");
        assert_eq!(image.mime, mime, "{size} : le type du bloc");
        assert_eq!(image.report["format"], codec, "{size} : le format dit");
        let probed = machine.probed(&image.bytes, &dir)?;
        assert_eq!(
            probed,
            format!("{codec},{width},{height}"),
            "{size} : ffprobe"
        );
        let said = (&image.report["width"], &image.report["height"]);
        assert_eq!(said, (&json!(width), &json!(height)), "{size} : la réponse");
        assert_eq!(image.report["at_display"], "00:00:02.000", "{size}");
        assert_eq!(image.report["media_id"], json!(null), "{size}");
    }
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// L'image d'un instant est la trame que le port rend pour le même
/// instant, sur la timeline que le serveur a sauvegardée : encodée de même
/// hors du serveur, octet pour octet, à la qualité que la réponse dit. La
/// trame suivante, encodée de même, en diffère.
///
/// Mutation qui la fait tomber : l'instant avancé d'une seconde avant le
/// rendu (`tools/preview/sight.rs`).
#[test]
fn the_image_of_an_instant_is_the_frame_the_port_renders_for_it() -> TestResult {
    let Some(machine) = machine("preview_port")? else {
        return Ok(());
    };
    let dir = test_dir("port")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    let image = agent.preview(&json!({ "op": "frame", "at": "2/1" }))?;
    assert_eq!(image.report["read"], "source", "la 1080p n'a pas de proxy");
    agent.done("project_save", &json!({}))?;
    agent.end()?;
    let project = dir.join("apercu.svarog");
    let ported = machine.timeline_image(&project, Timecode::new(2, 1)?, 480)?;
    assert!(
        image.bytes == ported.bytes,
        "l'image reçue n'est pas la trame du port"
    );
    assert_eq!(image.report["quality"], json!(ported.quality), "la qualité");
    let next = machine.timeline_image(&project, Timecode::new(51, 25)?, 480)?;
    assert!(
        next.bytes != ported.bytes,
        "deux trames voisines, une seule image"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Un instant hors de la timeline est refusé sous le code du rendu, à la
/// fin comme avant le début ; sa dernière trame, juste avant la fin, ne
/// l'est pas.
///
/// Mutation qui la fait tomber : le refus du rendu rangé sous un autre
/// code (`error/render.rs`).
#[test]
fn an_instant_outside_the_timeline_is_refused_and_its_last_frame_is_not() -> TestResult {
    let Some(_poste) = machine("preview_outside")? else {
        return Ok(());
    };
    let dir = test_dir("hors")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    for at in ["4/1", "00:01:00.000", "-1/25"] {
        let code = agent.refused("preview", &json!({ "op": "frame", "at": at }))?;
        assert_eq!(code, "range_outside_timeline", "à {at}");
    }
    let last = agent.preview(&json!({ "op": "frame", "at": "99/25" }))?;
    assert_eq!(last.report["at_display"], "00:00:03.960");
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Une image que le proxy d'une source 4K couvre se lit du proxy, et la
/// réponse le dit ; une image plus haute que lui se lit de la source. Le
/// proxy de 540 lignes que l'import écrit couvre `small` et `medium`
/// (270 et 540 lignes sur un cadre 1920 × 1080), pas `large` (720).
///
/// Mutation qui la fait tomber : `read` écrit `source` quelle que soit la
/// trame (`tools/preview/sight.rs`).
#[test]
fn an_image_read_from_a_proxy_says_so_and_a_larger_one_reads_the_source() -> TestResult {
    let Some(_poste) = machine("preview_proxy")? else {
        return Ok(());
    };
    let dir = test_dir("proxy")?;
    let media = fixture("testsrc-4k-5s.mp4", &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    for (size, read) in [("small", "proxy"), ("medium", "proxy"), ("large", "source")] {
        let image = agent.preview(&json!({ "op": "frame", "at": "2/1", "size": size }))?;
        assert_eq!(image.report["read"], read, "{size}");
    }
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
