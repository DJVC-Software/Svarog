//! Les extensions contre le vrai `svarog-mcp` (SV-407, ADR 0019).
//!
//! **Le serveur servi en HTTP.** Une extension active fait lancer à la
//! fenêtre son serveur sur la boucle locale, derrière un jeton neuf. Une
//! session brute (`http/session.rs`) y tient le rôle d'une extension : sans
//! le jeton, la porte la refuse ; avec, elle pose un marqueur, la fenêtre
//! l'apprend sans clic, le relit, et sa relecture le sauvegarde.
//!
//! **Une extension en processus.** `svarog-mcp` lui-même parle MCP sur
//! stdio : lancé comme une extension, depuis son dossier, sans shell, la
//! fenêtre le connaît par ses outils.

use std::fs::{self, File};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::json;
use svarog_review::{
    Bench, Call, Delivery, Found, Manifest, ProjectPath, ServedServer, Session, Standing, Status,
    Wake, attach_served,
};

use super::session::Session as Raw;
use super::{Bell, Bounded, PATIENCE, Site, TestResult, montage, next};

/// LE CRITÈRE : avec une extension active, la fenêtre sert son projet en
/// HTTP local avec un jeton, et ce que l'extension y écrit revient à la
/// fenêtre, relu et sauvegardé.
///
/// Les mutations qu'il tue : un serveur servi sans jeton, que tout compte
/// du poste joindrait ; la fenêtre qui ne s'abonne pas, et n'apprend rien
/// de ce que l'extension écrit (`client/held.rs`) ; la relecture qui ne
/// sauvegarde pas, et le marqueur perdu à la fermeture.
#[test]
fn the_project_is_served_over_http_behind_a_token_and_follows_what_an_extension_writes()
-> TestResult {
    let site = Site::new("extension-servi")?;
    if !montage::write(&site, "the_project_is_served_over_http_behind_a_token")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let server = ServedServer {
        command: site.server(),
        journal: File::create(site.dir.join("servi.log"))?,
        project: ProjectPath::new(site.project())?,
        patience: PATIENCE,
    };
    let (bell, rings) = mpsc::channel();
    let attached = attach_served(runtime.runtime()?.handle(), server, Bell(bell))?;
    let mut link = attached.link;
    assert_eq!(next(&mut link, &rings)?, Delivery::Ready);
    link.send(Call::Read);
    assert!(matches!(next(&mut link, &rings)?, Delivery::Read { .. }));

    let url = attached.session.server.as_str();
    assert!(Raw::open(url, None).is_err(), "porte ouverte sans jeton");
    let token = attached.session.token.as_ref().ok_or("aucun jeton")?;
    let mut extension = Raw::open(url, Some(token.expose_secret()))?;
    let marker =
        json!({ "op": "set_marker", "at": "1/1", "label": "posé-par-extension", "color": "red" });
    extension.done("timeline_edit", &marker)?;

    assert_eq!(next(&mut link, &rings)?, Delivery::Changed);
    link.send(Call::Reread);
    let Delivery::Read { scene, .. } = next(&mut link, &rings)? else {
        return Err("relecture sans scène".into());
    };
    assert!(format!("{scene:?}").contains("posé-par-extension"));
    let written = fs::read_to_string(site.project())?;
    assert!(
        written.contains("posé-par-extension"),
        "marqueur non sauvegardé"
    );
    Ok(())
}

/// Personne à réveiller : l'épreuve relit le tableau en boucle.
struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

/// LE CRITÈRE : la fenêtre lance une extension active sans shell, depuis
/// son dossier, et la connaît par `tools/list` ; sa sortie d'erreur va
/// dans son journal.
///
/// La mutation qu'il tue : la commande lancée hors de son dossier, où
/// `--root .` ne nommerait pas le dossier de l'extension.
#[test]
fn an_active_extension_is_launched_from_its_folder_and_known_by_its_tools() -> TestResult {
    let site = Site::new("extension-processus")?;
    let dir = site.dir.join("extensions").join("serveur");
    let found = server_extension(&dir)?;
    let runtime = Bounded::new()?;
    let session = Session {
        server: String::new(),
        token: None,
        project: String::new(),
    };
    let journals = site.dir.join("journaux");
    let wake: Arc<dyn Wake> = Arc::new(Asleep);
    let bench = Bench::start(
        runtime.runtime()?.handle(),
        vec![found],
        &journals,
        (session, wake),
    );
    let standing = settled(&bench);
    assert_eq!(standing.status, Status::Ready, "{standing:?}");
    assert!(
        standing
            .tools
            .iter()
            .any(|tool| tool.name == "timeline_edit")
    );
    let journal = fs::read_to_string(journals.join("serveur.log"))?;
    let root = fs::canonicalize(&dir)?;
    // Comparé dans la forme où le journal l'écrit : la racine y est le
    // `Debug` d'un chemin, dans une chaîne JSON. Un `\` de Windows y
    // devient quatre, et le chemin brut ne s'y lit pas (SV-517).
    let declared = started_roots(&journal).ok_or_else(|| journal.clone())?;
    assert!(declared.contains(&format!("{root:?}")), "{declared}");
    Ok(())
}

/// Les racines que la ligne « serveur MCP démarré » de `journal` annonce.
fn started_roots(journal: &str) -> Option<String> {
    journal.lines().find_map(|line| {
        let event = serde_json::from_str::<serde_json::Value>(line).ok()?;
        let fields = &event["fields"];
        (fields["message"] == "serveur MCP démarré")
            .then(|| fields["roots"].as_str().map(str::to_owned))
            .flatten()
    })
}

/// `svarog-mcp`, posé comme l'extension `serveur` dans `dir`, avec pour
/// racine son répertoire courant.
fn server_extension(dir: &std::path::Path) -> Result<Found, Box<dyn std::error::Error>> {
    fs::create_dir_all(dir)?;
    let text = format!(
        "name = \"serveur\"\ntitle = \"Serveur\"\nversion = \"1\"\n\
         command = ['{}', '--root', '.']\n",
        env!("CARGO_BIN_EXE_svarog-mcp")
    );
    Ok(Found {
        folder: "serveur".into(),
        dir: dir.to_path_buf(),
        digest: "0".repeat(64),
        manifest: Ok(Manifest::parse(&text, "serveur")?),
    })
}

/// Le tableau de la première extension de `bench`, une fois sortie du
/// lancement, ou au bout de la patience.
fn settled(bench: &Bench) -> Standing {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let standing = bench.reports().remove(0).1;
        if standing.status != Status::Starting || Instant::now() > deadline {
            return standing;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
