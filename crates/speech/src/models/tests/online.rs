//! Le magasin contre un serveur factice (`wiremock`) qui sert le faux
//! modèle : ce qui arrive dans le dossier, et quand une seule requête
//! part. Les tests tournent sous `#[tokio::test]` pour parler au serveur
//! et appellent le magasin depuis la tâche, le cas le plus hostile pour
//! un client bloquant. Le mode hors ligne est dans `tests.rs` : un
//! magasin sans endpoint ne connaît aucun serveur, un `expect(0)` n'y
//! prouverait rien.

use std::path::PathBuf;
use std::time::Duration;

use wiremock::matchers::{method, path};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

use crate::error::Error;
use crate::models::download::Endpoint;
use crate::models::{Locks, ModelStore};
use crate::port::ModelSize;

use super::{
    FAKE_SHA256, OTHER_SHA256, TestResult, catalog, cleanup, entries, fake_model, temp_dir,
};

/// Le magasin en ligne sur `server`, sous des bornes courtes ; les
/// redirections ne peuvent mener qu'à l'hôte local.
fn online_store(server: &MockServer, dir: PathBuf) -> ModelStore {
    ModelStore {
        dir,
        catalog,
        endpoint: Some(Endpoint {
            base_url: format!("{}/models/", server.uri()),
            domains: &["127.0.0.1"],
            connect_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(5),
        }),
        locks: Locks::default(),
    }
}

fn model_mock(file: &str) -> MockBuilder {
    Mock::given(method("GET")).and(path(format!("/models/{file}")))
}

fn fake_reply() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_bytes(fake_model())
}

#[tokio::test]
async fn a_correct_sum_downloads_the_model_to_its_path_and_marks_it() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-tiny.bin")
        .respond_with(fake_reply())
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("download");
    let store = online_store(&server, dir.clone());
    let path = store.ensure(ModelSize::Tiny)?;
    assert_eq!(path, dir.join("fake-tiny.bin"));
    assert_eq!(std::fs::read(&path)?, fake_model());
    assert_eq!(
        std::fs::read_to_string(dir.join("fake-tiny.bin.sha256"))?,
        format!("{FAKE_SHA256}  fake-tiny.bin\n")
    );
    assert_eq!(
        entries(&dir),
        vec![
            "fake-tiny.bin".to_owned(),
            "fake-tiny.bin.sha256".to_owned()
        ]
    );
    cleanup(&dir);
    Ok(())
}

#[tokio::test]
async fn a_wrong_sum_is_a_mismatch_and_leaves_neither_file_nor_temporary() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-base.bin")
        .respond_with(fake_reply())
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("mismatch");
    let store = online_store(&server, dir.clone());
    assert_eq!(
        store.ensure(ModelSize::Base),
        Err(Error::ChecksumMismatch {
            size: ModelSize::Base,
            expected: OTHER_SHA256.to_owned(),
            found: FAKE_SHA256.to_owned(),
        })
    );
    assert!(entries(&dir).is_empty(), "{:?}", entries(&dir));
    cleanup(&dir);
    Ok(())
}

#[tokio::test]
async fn a_second_ensure_makes_no_request() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-tiny.bin")
        .respond_with(fake_reply())
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("twice");
    let store = online_store(&server, dir.clone());
    let first = store.ensure(ModelSize::Tiny)?;
    let second = store.ensure(ModelSize::Tiny)?;
    assert_eq!(first, second);
    cleanup(&dir);
    // `expect(1)` : le serveur vérifie à sa chute qu'il n'a vu qu'une
    // requête.
    Ok(())
}

#[tokio::test]
async fn a_redirect_to_a_foreign_host_is_refused_before_any_connection() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-tiny.bin")
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", "http://models.example.invalid/fake-tiny.bin"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("foreign");
    let store = online_store(&server, dir.clone());
    assert_eq!(
        store.ensure(ModelSize::Tiny),
        Err(Error::RedirectRefused {
            host: "models.example.invalid".to_owned()
        })
    );
    assert!(!dir.exists(), "{}", dir.display());
    Ok(())
}

#[tokio::test]
async fn a_redirect_that_changes_scheme_is_refused_even_on_an_allowed_host() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-tiny.bin")
        .respond_with(
            ResponseTemplate::new(302).insert_header("location", "https://127.0.0.1/fake-tiny.bin"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("scheme");
    let store = online_store(&server, dir.clone());
    assert_eq!(
        store.ensure(ModelSize::Tiny),
        Err(Error::RedirectRefused {
            host: "127.0.0.1".to_owned()
        })
    );
    Ok(())
}

#[tokio::test]
async fn a_redirect_within_the_allowed_domains_is_followed() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-tiny.bin")
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", format!("{}/cdn/fake-tiny.bin", server.uri())),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/cdn/fake-tiny.bin"))
        .respond_with(fake_reply())
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("cdn");
    let store = online_store(&server, dir.clone());
    let path = store.ensure(ModelSize::Tiny)?;
    assert_eq!(std::fs::read(&path)?, fake_model());
    cleanup(&dir);
    Ok(())
}

#[tokio::test]
async fn a_status_other_than_200_is_a_failed_download_and_leaves_nothing() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-tiny.bin")
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("not-found");
    let store = online_store(&server, dir.clone());
    let refused = store.ensure(ModelSize::Tiny);
    assert_eq!(
        refused,
        Err(Error::ModelDownloadFailed {
            size: ModelSize::Tiny,
            detail: "HTTP 404".to_owned(),
        })
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("télécharger le modèle Tiny : HTTP 404".to_owned())
    );
    assert!(!dir.exists(), "{}", dir.display());
    Ok(())
}

#[tokio::test]
async fn an_announced_size_other_than_the_table_is_refused_before_reading() -> TestResult {
    let server = MockServer::start().await;
    model_mock("fake-large.bin")
        .respond_with(fake_reply())
        .expect(1)
        .mount(&server)
        .await;
    let dir = temp_dir("announced");
    let store = online_store(&server, dir.clone());
    assert_eq!(
        store.ensure(ModelSize::Large),
        Err(Error::ModelDownloadFailed {
            size: ModelSize::Large,
            detail: "3328 octets annoncés, 10 attendus".to_owned(),
        })
    );
    assert!(!dir.exists(), "{}", dir.display());
    Ok(())
}

#[tokio::test]
async fn an_unreachable_host_is_a_failed_download_that_names_no_redirect() -> TestResult {
    // Le port 1 de l'hôte local ne répond pas.
    let dir = temp_dir("unreachable");
    let store = ModelStore {
        dir: dir.clone(),
        catalog,
        endpoint: Some(Endpoint {
            base_url: "http://127.0.0.1:1/models/".to_owned(),
            domains: &["127.0.0.1"],
            connect_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(5),
        }),
        locks: Locks::default(),
    };
    let failed = store.ensure(ModelSize::Tiny);
    assert!(
        matches!(&failed, Err(Error::ModelDownloadFailed { size: ModelSize::Tiny, detail })
            if detail.contains("127.0.0.1:1")),
        "{failed:?}"
    );
    assert!(!dir.exists(), "{}", dir.display());
    Ok(())
}
