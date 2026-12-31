//! La vue timeline de SV-242 attachée au vrai serveur : ce qu'elle montre
//! du projet de test, jugé par des littéraux, puis par le serveur lui-même
//! relu en seconde session ; et un refus du serveur, montré mot pour mot.

use serde_json::json;

use super::author::{self, Author};
use super::drawing::{self, Drawing, Lane};
use super::shown::Shown;
use super::{Bounded, Site, TestResult, montage, oracle};

/// Une piste attendue, écrite à la main.
fn lane(name: &str, nature: usize, blocks: &[(&str, f64, f64)], fades: &[(f64, f64)]) -> Lane {
    Lane {
        name: name.to_owned(),
        locked: false,
        nature,
        blocks: blocks
            .iter()
            .map(|&(label, from, to)| (label.to_owned(), from, to))
            .collect(),
        fades: fades.to_vec(),
    }
}

/// Le projet de test, chaque élément à sa place : les trois plans bout à
/// bout sur V1 avec un fondu centré sur chaque coupe, le titre dessous de
/// 0 à 2 s, puis la voix de 1 s à 11 s — le son sous les titres
/// (SV-442) —, le marqueur à 1,5 s. À 40 pixels par
/// seconde depuis le repère de l'instant zéro ; les attendus sont écrits
/// depuis le montage de `montage.rs`, jamais lus dans une réponse.
///
/// Les mutations qu'il tue, jouées sur `crates/review` : le catalogue de
/// `media_list` ignoré, et chaque clip se nomme de l'identifiant de son
/// média (`domain/scene.rs`) ; l'audio peint de la teinte de la vidéo
/// (`window/timeline.rs`) ; le marqueur posé au bord gauche de la vue
/// (`window/marks.rs`) ; les calques jamais dessinés
/// (`window/timeline.rs`) ; chaque clip décalé d'une seconde
/// (`domain/scene/page.rs`).
#[test]
fn the_test_project_shows_each_element_at_its_place() -> TestResult {
    let site = Site::new("place")?;
    if !montage::write(&site, "the_test_project_shows_each_element_at_its_place")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let shots = [
        ("plan1.mp4", 0.0, 120.0),
        ("plan2.mp4", 120.0, 240.0),
        ("plan3.mp4", 240.0, 360.0),
    ];
    let expected = Drawing {
        lanes: vec![
            lane("V1", 0, &shots, &[(110.0, 130.0), (230.0, 250.0)]),
            lane("Titres", 1, &[("Titre", 0.0, 80.0)], &[]),
            lane("Voix", 2, &[("voix.wav", 40.0, 440.0)], &[]),
        ],
        markers: vec![("revue".to_owned(), 60.0)],
    };
    assert_eq!(drawing::of_window(&shown.harness)?, expected);
    Ok(())
}

/// Après lecture, ce que la vue montre est, champ pour champ, ce que
/// `timeline_inspect` et `media_list` rendent à une seconde session sur le
/// même projet : chaque piste par son nom, dans l'ordre, et sa nature par
/// sa teinte ; chaque clip par le nom de son média, de sa position à sa
/// fin ; chaque calque par son texte ; chaque fondu par son emprise ;
/// chaque marqueur par son libellé, à son instant. L'oracle est le serveur,
/// jamais la scène que la fenêtre garde.
///
/// Ce que la vue ne montre pas n'est pas comparé : les identifiants, la
/// source d'un clip, les comptes du résumé, la note d'un marqueur, le
/// style d'un calque.
///
/// Les mutations qu'elle tue sont celles de l'épreuve d'avant, jouées
/// aussi contre elle : catalogue ignoré, une teinte pour deux natures,
/// marqueur au bord, calques absents, clips décalés d'une seconde.
#[test]
fn what_the_view_shows_is_what_a_second_session_reads() -> TestResult {
    let site = Site::new("oracle")?;
    if !montage::write(&site, "what_the_view_shows_is_what_a_second_session_reads")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let drawn = drawing::of_window(&shown.harness)?;
    let read = oracle::read(&site)?;
    assert_eq!(read.lanes.len(), 3, "{read:?}");
    assert_eq!(drawn, read);
    Ok(())
}

/// Un refus du serveur se montre tel qu'une seconde session le lit : son
/// code, son message, et rien d'autre dans tout l'arbre que « Relire »,
/// qui le reprend (`reread.rs`). Le refus est celui que la fenêtre
/// rencontrera le plus en attache enfant : l'agent tient le projet.
///
/// Les mutations qu'elle tue, jouées dans `crates/review/src/window.rs` :
/// un libellé de plus sous le refus ; « Relire » retiré de sous le refus.
#[test]
fn a_refusal_shows_word_for_word_what_the_server_wrote() -> TestResult {
    let site = Site::new("refus")?;
    author::write_project(&site)?;
    let mut agent = Author::start(&site, "agent-tient.log")?;
    let path = site.project();
    agent.call("project_open", &json!({ "path": path.to_str() }))?;
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("locked")?;
    let written = oracle::refusal(&site)?;
    agent.call("project_close", &json!({}))?;
    agent.finish()?;
    assert_eq!(written.first().map(String::as_str), Some("locked"));
    let expected: Vec<String> = written.into_iter().chain(["Relire".to_owned()]).collect();
    assert_eq!(drawing::said(&shown.harness), expected);
    Ok(())
}
