//! L'export contre le bouchon (SV-352) : les préréglages lus du schéma de
//! `render_start`, ce que le client envoie pour lancer, suivre et arrêter
//! un rendu, et ce qu'il lit de leurs réponses. Les réponses du bouchon
//! servent aussi aux épreuves de la fenêtre (`window/tests/export.rs`).

use std::error::Error as StdError;
use std::path::Path;
use std::{env, fs, process};

use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::bench::{Bench, TestResult, like_main, outcome, path};
use super::stub::{Answers, Reply};
use crate::domain::{
    Call, Delivery, Exported, Launched, Listing, Order, Output, Refusal, RenderId, Report, Said,
    Sound,
};

/// Le rendu que le bouchon met en file.
pub(crate) const RENDER: &str = "7";

/// `tools/list`, `render_start` décrit comme `svarog-mcp` le publie : le
/// préréglage par un `$ref` à une définition dont chaque membre porte son
/// `const`. Deux noms que le serveur ne publie pas : un préréglage recopié
/// dans la fenêtre ne s'y trouverait pas.
pub(crate) fn tools() -> Reply {
    Reply::Result(json!({ "tools": [
        { "name": "project_open", "inputSchema": { "type": "object" } },
        { "name": "render_start", "inputSchema": {
            "$defs": { "Preset": { "oneOf": [
                { "const": "brouillon", "type": "string" },
                { "const": "maître", "type": "string" },
            ] } },
            "properties": {
                "output": { "type": "string" },
                "preset": { "$ref": "#/$defs/Preset" },
            },
            "type": "object",
        } },
    ] }))
}

/// L'objet du rendu du bouchon dans l'état `status`, `progress` et
/// `result` tels que `render_status` les écrit.
fn render(status: &str, progress: &Value, result: &Value) -> Value {
    json!({ "id": RENDER, "status": status, "progress": progress, "result": result,
            "error": null })
}

/// Le rendu en cours, mesuré à 42 %.
pub(crate) fn running() -> Value {
    let progress = json!({ "frame": 100, "fps": null, "out_time": "4/1",
                           "out_time_display": "00:00:04.000", "percent": 42, "speed": null });
    render("running", &progress, &Value::Null)
}

/// Le rendu fini, en 10,5 s.
pub(crate) fn done() -> Value {
    let result = json!({ "file_name": "export.mp4", "duration": "21/2",
                         "duration_display": "00:00:10.500", "elapsed": "3/1",
                         "elapsed_display": "00:00:03.000" });
    render("done", &Value::Null, &result)
}

/// Le rendu arrêté.
pub(crate) fn cancelled() -> Value {
    render("cancelled", &Value::Null, &Value::Null)
}

/// La page de `render_status` qui porte le seul `render`.
pub(crate) fn page(render: &Value) -> Reply {
    outcome(&json!({ "renders": [render], "next_cursor": null }), false)
}

/// Ce que `svarog-mcp` rend à l'export : `render_start` met le rendu en
/// file, `render_status` le dit en cours, `render_cancel` aussi ; le reste
/// comme `main`, et `tools/list` avec `render_start`.
pub(crate) fn exporting(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/list", _) => tools(),
        (_, Some("render_start")) => outcome(&json!({ "render_id": RENDER }), false),
        (_, Some("render_status")) => page(&running()),
        (_, Some("render_cancel")) => outcome(&running(), false),
        _ => like_main(method, params),
    }
}

/// L'export de `preset` vers `file`.
fn order_to(preset: &str, file: &Path) -> Result<Order, Box<dyn StdError>> {
    Ok(Order {
        preset: preset.to_owned(),
        output: Output::typed(file.to_str().ok_or("chemin hors UTF-8")?)?,
        letterbox: false,
        sound: Sound::default(),
        cover: None,
    })
}

/// L'export de `preset` vers un fichier qui n'est pas là : sous un
/// dossier absolu sur les trois OS, qu'aucune épreuve ne crée, puisque le
/// client regarde le disque avant de lancer.
pub(crate) fn order(preset: &str) -> Result<Order, Box<dyn StdError>> {
    order_to(preset, &env::temp_dir().join("Rendus").join("export.mp4"))
}

/// Les préréglages sont les `const` de la définition que `preset` nomme
/// par son `$ref`, dans leur ordre.
///
/// La mutation qu'il tue, dans `client/listing.rs` : le `$ref` jamais
/// suivi, aucun préréglage lu.
#[test]
fn the_presets_are_the_consts_of_the_definition_preset_names() -> TestResult {
    let mut bench = Bench::ready(exporting)?;
    let listed = bench.ask(Call::ListTools)?;
    let expected = Listing {
        tools: vec!["project_open".to_owned(), "render_start".to_owned()],
        presets: vec!["brouillon".to_owned(), "maître".to_owned()],
    };
    assert_eq!(listed, Delivery::Listed(expected));
    Ok(())
}

/// En attache enfant, `render_start` part entre l'ouverture du projet et sa
/// fermeture, le préréglage et le fichier en arguments ; le suivi n'ouvre
/// rien.
///
/// La mutation qu'il tue, dans `client/tenure.rs` : l'export lancé sans
/// ouvrir le projet, que `render_start` refuserait par `no_project`.
#[test]
fn an_export_opens_the_project_around_render_start_and_tracking_opens_nothing() -> TestResult {
    let mut bench = Bench::ready(exporting)?;
    let order = order("maître")?;
    let started = bench.ask(Call::Export(order.clone()))?;
    let id = RenderId(RENDER.to_owned());
    assert_eq!(
        started,
        Delivery::Exported(Ok(Exported::Started(id.clone(), Launched::default())))
    );
    let arguments = json!({ "output": order.output.as_str(), "preset": "maître" });
    assert_eq!(bench.arguments("render_start"), [arguments]);
    let tracked = bench.ask(Call::Track(id))?;
    let report = Report::Running(Some(42));
    assert_eq!(tracked, Delivery::Exported(Ok(Exported::Reported(report))));
    let asked = [
        "project_open",
        "render_start",
        "project_close",
        "render_status",
    ];
    assert_eq!(bench.asked(), asked);
    Ok(())
}

/// Vers un chemin déjà occupé, rien ne part : ni l'ouverture du projet, ni
/// `render_start`, et l'export dit que le fichier existe.
///
/// La mutation qu'il tue, dans `client/tenure.rs` : le chemin jamais
/// regardé ; `render_start` part vers un fichier que le rendu écraserait,
/// et qu'il effacerait en échouant.
#[test]
fn an_export_to_a_file_already_there_sends_nothing() -> TestResult {
    let file = env::temp_dir().join(format!("svarog-review-export-{}.mp4", process::id()));
    fs::write(&file, "")?;
    let mut bench = Bench::ready(exporting)?;
    let delivered = order_to("maître", &file).and_then(|order| bench.ask(Call::Export(order)));
    fs::remove_file(&file)?;
    assert_eq!(delivered?, Delivery::Exported(Err(Said::Exists)));
    assert!(bench.asked().is_empty(), "{:?}", bench.asked());
    Ok(())
}

/// Sur le serveur partagé, `render_start` rend le projet que le processus
/// tient, sans rien ouvrir, même quand l'attache a nommé un projet.
///
/// La mutation qu'il tue, dans `client/tenure.rs` : le projet de l'attache
/// ouvert autour de `render_start`, qui serait refusé par `already_open`,
/// ou fermerait celui de l'agent.
#[test]
fn on_the_shared_server_render_start_opens_nothing() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(exporting), Some(path()?))?;
    bench.ask(Call::Export(order("brouillon")?))?;
    assert_eq!(bench.asked(), ["render_start"]);
    Ok(())
}

/// Un rendu fini se lit avec sa durée, un rendu échoué avec son refus, tel
/// que le serveur l'écrit ; un rendu qui n'est pas celui demandé ne se lit
/// pas.
///
/// La mutation qu'il tue, dans `client/export.rs` : le rendu lu sans
/// regarder qu'il est celui demandé.
#[test]
fn a_render_reads_its_duration_or_its_refusal_and_another_render_does_not_read() -> TestResult {
    fn ended(method: &str, params: &Value) -> Reply {
        let error = json!({ "code": "encode_failed", "message": "ffmpeg a échoué",
                            "details": null });
        let failed = json!({ "id": RENDER, "status": "failed", "progress": null,
                             "result": null, "error": error });
        match params["name"].as_str() {
            Some("render_status") => page(&done()),
            Some("render_cancel") => outcome(&failed, false),
            _ => exporting(method, params),
        }
    }
    let mut bench = Bench::ready(ended)?;
    let id = RenderId(RENDER.to_owned());
    let finished = bench.ask(Call::Track(id.clone()))?;
    let duration = Timecode::new(21, 2)?;
    let report = |report| Delivery::Exported(Ok(Exported::Reported(report)));
    assert_eq!(finished, report(Report::Done(duration)));
    let refusal = Refusal {
        code: "encode_failed".to_owned(),
        message: "ffmpeg a échoué".to_owned(),
    };
    assert_eq!(bench.ask(Call::Halt(id))?, report(Report::Failed(refusal)));
    let other = bench.ask(Call::Track(RenderId("1".to_owned())))?;
    assert_eq!(other, Delivery::Exported(Err(Said::Unexpected)));
    Ok(())
}
