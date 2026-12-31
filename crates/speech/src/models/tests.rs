//! Le magasin contre un dossier temporaire, sur une table de test : un
//! faux modèle de quelques Ko dont la somme vient d'un outil étranger. Ce
//! qui touche le réseau est dans `online.rs`, derrière `remote`.

use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use crate::error::Error;
use crate::port::ModelSize;

use super::catalog::Model;
use super::{Locks, ModelStore, Network};

#[cfg(feature = "remote")]
mod online;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le faux modèle : cette ligne 128 fois, 3 328 octets.
const FAKE_LINE: &[u8] = b"svarog whisper fake model\n";
const FAKE_BYTES: u64 = 3328;
/// Sa somme par `sha256sum` (coreutils 8.32), le 15 septembre 2026 — pas
/// par le sha2 que le code lit.
const FAKE_SHA256: &str = "c47fb8b0dcbcc4a73be7be53282d9d5dbd4edc18bfc53b46dac28ffdbb3ef7a2";
/// La somme, par le même outil, de la même ligne avec `MODEL` en
/// capitales : un autre contenu de la même taille.
const OTHER_SHA256: &str = "4d6905d68f93aee744b4ba5abd9772308bc944376f7f14fcd81f62ff3d2f1fb0";

fn fake_model() -> Vec<u8> {
    FAKE_LINE.repeat(128)
}

/// La table des tests : `Tiny` attend le faux modèle ; `Base` attend un
/// autre contenu de la même taille ; le reste attend dix octets.
fn catalog(size: ModelSize) -> Model {
    match size {
        ModelSize::Tiny => Model {
            file: "fake-tiny.bin",
            bytes: FAKE_BYTES,
            sha256: FAKE_SHA256,
        },
        ModelSize::Base => Model {
            file: "fake-base.bin",
            bytes: FAKE_BYTES,
            sha256: OTHER_SHA256,
        },
        ModelSize::Small | ModelSize::Medium | ModelSize::Large => Model {
            file: "fake-large.bin",
            bytes: 10,
            sha256: FAKE_SHA256,
        },
    }
}

// Un dossier par test, dans le dossier temporaire du système, sans le
// créer : le magasin le crée quand il écrit, et un test hors ligne
// vérifie qu'il ne le fait pas.
fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "svarog-speech-models-{}-{name}",
        std::process::id()
    ))
}

/// Le magasin hors ligne sur la table des tests.
fn offline_store(dir: PathBuf) -> ModelStore {
    ModelStore {
        dir,
        catalog,
        #[cfg(feature = "remote")]
        endpoint: None,
        locks: Locks::default(),
    }
}

/// Les noms de fichiers de `dir`, triés ; vide si le dossier n'existe pas.
fn entries(dir: &PathBuf) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|read| {
            read.filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort_unstable();
    names
}

fn cleanup(dir: &PathBuf) {
    // Le dossier peut ne pas exister : c'est ce que certains tests
    // vérifient, et il n'y a rien à effacer.
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn path_names_the_ggml_file_of_the_size_under_the_directory() {
    let store = ModelStore::new(PathBuf::from("models"), Network::Offline);
    assert_eq!(
        store.path(ModelSize::Tiny),
        PathBuf::from("models").join("ggml-tiny.bin")
    );
    assert_eq!(
        store.path(ModelSize::Large),
        PathBuf::from("models").join("ggml-large-v3.bin")
    );
}

#[test]
fn offline_an_absent_model_is_missing_and_the_directory_stays_untouched() {
    let dir = temp_dir("offline-missing");
    let store = offline_store(dir.clone());
    assert_eq!(
        store.ensure(ModelSize::Tiny),
        Err(Error::ModelMissing {
            size: ModelSize::Tiny,
            path: dir.join("fake-tiny.bin"),
        })
    );
    assert!(!dir.exists(), "{}", dir.display());
}

// Sur la vraie table, par `new` : un magasin construit `Offline` qui
// sortirait sur le réseau irait chercher `ggml-tiny.bin` chez Hugging
// Face, et ne rendrait pas `ModelMissing`.
#[test]
fn a_store_built_offline_says_the_model_missing_without_creating_the_directory() {
    let dir = temp_dir("new-offline");
    let store = ModelStore::new(dir.clone(), Network::Offline);
    assert_eq!(
        store.ensure(ModelSize::Tiny),
        Err(Error::ModelMissing {
            size: ModelSize::Tiny,
            path: dir.join("ggml-tiny.bin"),
        })
    );
    assert!(!dir.exists(), "{}", dir.display());
}

#[test]
fn a_model_held_under_its_lock_does_not_block_another_size() -> TestResult {
    let dir = temp_dir("locks");
    let store = Arc::new(offline_store(dir.clone()));
    let _large_in_progress = store
        .locks
        .of(ModelSize::Large)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let (done, wait) = mpsc::channel();
    let worker = Arc::clone(&store);
    thread::spawn(move || {
        // Le récepteur est parti si le test a expiré : rien à lui dire.
        let _ = done.send(worker.ensure(ModelSize::Tiny));
    });
    // Sous un seul verrou, `ensure(Tiny)` attendrait `Large` et le délai
    // tomberait.
    assert_eq!(
        wait.recv_timeout(Duration::from_secs(5))?,
        Err(Error::ModelMissing {
            size: ModelSize::Tiny,
            path: dir.join("fake-tiny.bin"),
        })
    );
    Ok(())
}

#[test]
fn a_present_file_with_the_right_sum_is_read_once_then_trusted_by_its_marker() -> TestResult {
    let dir = temp_dir("present");
    fs::create_dir_all(&dir)?;
    let path = dir.join("fake-tiny.bin");
    fs::write(&path, fake_model())?;
    let store = offline_store(dir.clone());
    assert_eq!(store.ensure(ModelSize::Tiny)?, path);
    let marker = dir.join("fake-tiny.bin.sha256");
    assert_eq!(
        fs::read_to_string(&marker)?,
        format!("{FAKE_SHA256}  fake-tiny.bin\n")
    );
    // Marqué et de la bonne taille : le fichier n'est pas relu, c'est le
    // choix mesuré de `verify.rs` — un contenu changé sous le marqueur, à
    // taille égale, passe.
    fs::write(&path, fake_model().to_ascii_uppercase())?;
    assert_eq!(store.ensure(ModelSize::Tiny)?, path);
    // Une autre taille, si : le fichier est relu et refusé, et reste.
    fs::write(&path, &fake_model()[..100])?;
    assert!(
        matches!(
            store.ensure(ModelSize::Tiny),
            Err(Error::ModelRejected { size: ModelSize::Tiny, path: rejected, expected, .. })
                if rejected == path && expected == FAKE_SHA256
        ),
        "{}",
        path.display()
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

#[test]
fn a_present_file_with_a_wrong_sum_is_rejected_by_its_path_and_stays_unmarked() -> TestResult {
    let dir = temp_dir("present-wrong");
    fs::create_dir_all(&dir)?;
    let path = dir.join("fake-base.bin");
    fs::write(&path, fake_model())?;
    let store = offline_store(dir.clone());
    let refused = store.ensure(ModelSize::Base);
    assert_eq!(
        refused,
        Err(Error::ModelRejected {
            size: ModelSize::Base,
            path: path.clone(),
            expected: OTHER_SHA256.to_owned(),
            found: FAKE_SHA256.to_owned(),
        })
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err(format!(
            "modèle Base : {} a la somme SHA-256 {FAKE_SHA256}, attendu {OTHER_SHA256} ; laissé en place, à retirer à la main",
            path.display()
        ))
    );
    assert_eq!(entries(&dir), vec!["fake-base.bin".to_owned()]);
    cleanup(&dir);
    Ok(())
}

#[test]
fn a_marker_with_another_sum_makes_the_file_be_read_again_and_rewritten() -> TestResult {
    let dir = temp_dir("stale-marker");
    fs::create_dir_all(&dir)?;
    let path = dir.join("fake-tiny.bin");
    fs::write(&path, fake_model())?;
    let marker = dir.join("fake-tiny.bin.sha256");
    fs::write(&marker, format!("{OTHER_SHA256}  fake-tiny.bin\n"))?;
    let store = offline_store(dir.clone());
    assert_eq!(store.ensure(ModelSize::Tiny)?, path);
    assert_eq!(
        fs::read_to_string(&marker)?,
        format!("{FAKE_SHA256}  fake-tiny.bin\n")
    );
    cleanup(&dir);
    Ok(())
}
