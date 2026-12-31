//! La création d'un projet neuf d'un seul tenant (`client/create.rs`,
//! SV-355) : `project_new` portant le projet choisi sur l'accueil, la
//! sauvegarde, puis la fermeture, et le verrou rendu quoi qu'il arrive.

use std::{env, fs, process};

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome, path};
use super::stub::{Answers, Reply};
use crate::domain::{Cadence, Call, Delivery, Draft, Format, ProjectPath, Refusal};

/// Le projet neuf du critère : 9:16, à 30 images par seconde.
fn draft() -> Draft {
    Draft {
        name: "Essai".to_owned(),
        format: Format::Portrait,
        cadence: Cadence::Fps30,
    }
}

/// Le refus `unwritable`, tel que le serveur l'écrit.
fn unwritable() -> Value {
    json!({ "code": "unwritable", "message": "écriture impossible" })
}

/// Un serveur qui crée et sauvegarde sans rien dire, comme `svarog-mcp`.
fn creates(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("project_new" | "timeline_edit" | "project_save") => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// Le critère, côté fil : le chemin de l'attache, le nom, la cadence en
/// `"num/den"` et le cadre en hauteur, les pistes où monter, puis la
/// sauvegarde et la fermeture.
///
/// La mutation qu'il tue : la largeur et la hauteur croisées, un projet
/// 9:16 créé en 16:9.
#[test]
fn a_creation_sends_the_draft_to_project_new_then_saves_and_closes() -> TestResult {
    let mut bench = Bench::ready(creates)?;
    assert_eq!(bench.ask(Call::Create(draft()))?, Delivery::Created);
    assert_eq!(
        bench.asked(),
        [
            "project_new",
            "timeline_edit",
            "timeline_edit",
            "timeline_edit",
            "timeline_edit",
            "project_save",
            "project_close"
        ]
    );
    let kinds: Vec<Value> = bench
        .arguments("timeline_edit")
        .iter()
        .map(|track| track["kind"].clone())
        .collect();
    assert_eq!(kinds, ["video", "text", "audio", "audio"]);
    let expected = json!({
        "path": path()?.as_str(),
        "name": "Essai",
        "frame_rate": "30/1",
        "resolution": { "width": 1080, "height": 1920 },
    });
    assert_eq!(bench.arguments("project_new"), [expected]);
    Ok(())
}

/// Refusée, la création n'a rien ouvert : rien n'est fermé, et le refus
/// se dit tel que le serveur l'écrit.
///
/// La mutation qu'il tue : la fermeture envoyée après le refus, que le
/// serveur refuserait par `no_project` à la place du refus de la création.
#[test]
fn a_refused_creation_closes_nothing_and_is_said_as_written() -> TestResult {
    fn refuses(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_new") => outcome(&unwritable(), true),
            _ => creates(method, params),
        }
    }
    let mut bench = Bench::ready(refuses)?;
    let refused = Delivery::Refused(Refusal {
        code: "unwritable".to_owned(),
        message: "écriture impossible".to_owned(),
    });
    assert_eq!(bench.ask(Call::Create(draft()))?, refused);
    assert_eq!(bench.asked(), ["project_new"]);
    Ok(())
}

/// Illisible, la réponse de `project_new` ne dit pas si le projet est
/// ouvert : il se ferme comme s'il l'était, et rien n'est sauvegardé.
///
/// La mutation qu'il tue : la création illisible rendue sans fermer, le
/// verrou peut-être gardé par le serveur de la fenêtre.
#[test]
fn a_creation_whose_answer_does_not_read_saves_nothing_and_is_closed() -> TestResult {
    fn unreadable(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_new") => Reply::Result(json!({ "isError": false })),
            _ => creates(method, params),
        }
    }
    let mut bench = Bench::ready(unreadable)?;
    assert_eq!(bench.ask(Call::Create(draft()))?, Delivery::Unexpected);
    assert_eq!(bench.asked(), ["project_new", "project_close"]);
    Ok(())
}

/// Un fichier écrit au chemin du projet neuf depuis le jugement du
/// binaire n'est pas remplacé : vu une fois le verrou pris, il fait
/// refermer le projet sans sauvegarde.
///
/// La mutation qu'il tue : le fichier regardé avant `project_new`, quand
/// l'agent peut encore l'écrire.
#[test]
fn a_file_found_under_the_lock_is_closed_without_being_saved() -> TestResult {
    let file = env::temp_dir().join(format!("svarog-review-existant-{}.svarog", process::id()));
    fs::write(&file, "{}")?;
    let mut bench = Bench::owning(ProjectPath::new(file.clone())?, creates)?;
    let delivered = bench.ask(Call::Create(draft()));
    fs::remove_file(&file)?;
    assert_eq!(delivered?, Delivery::Exists);
    assert_eq!(bench.asked(), ["project_new", "project_close"]);
    Ok(())
}

/// Une sauvegarde refusée n'a pas écrit le fichier : le projet est fermé,
/// puis le refus se dit.
///
/// La mutation qu'elle tue : une sauvegarde refusée qui rend le serveur
/// pour perdu, sans fermer le projet dont il tient le verrou.
#[test]
fn a_refused_save_closes_the_project_and_is_said_as_written() -> TestResult {
    fn refuses(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_save") => outcome(&unwritable(), true),
            _ => creates(method, params),
        }
    }
    let mut bench = Bench::ready(refuses)?;
    let refused = Delivery::Refused(Refusal {
        code: "unwritable".to_owned(),
        message: "écriture impossible".to_owned(),
    });
    assert_eq!(bench.ask(Call::Create(draft()))?, refused);
    assert_eq!(
        bench.asked(),
        [
            "project_new",
            "timeline_edit",
            "timeline_edit",
            "timeline_edit",
            "timeline_edit",
            "project_save",
            "project_close"
        ]
    );
    Ok(())
}

/// Le serveur de l'agent ne crée rien pour la fenêtre : le projet neuf
/// s'ouvrirait pour toutes ses sessions, à la place du sien.
///
/// La mutation qu'il tue : la création tenue pour faite sur le serveur
/// partagé, la fenêtre lisant ensuite le projet de l'agent comme le sien.
#[test]
fn the_shared_server_is_asked_to_create_nothing() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(creates), None)?;
    assert_eq!(bench.ask(Call::Create(draft()))?, Delivery::Unexpected);
    assert!(bench.asked().is_empty(), "{:?}", bench.asked());
    Ok(())
}
