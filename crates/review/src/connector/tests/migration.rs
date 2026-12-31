//! Les clés au trousseau : la migration de l'ancien fichier des clés
//! Buffer, sur un trousseau en mémoire, et ce qui se passe quand le
//! trousseau manque.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use super::proof::PROOF;
use crate::buffer::BufferKeys;
use crate::connector::{BUFFER, Vault, keep, open};
use crate::provider::tests::keyring::Memory;
use crate::tabs::Stash;

/// Un ancien fichier des clés, en mémoire.
#[derive(Clone, Debug, Default)]
struct File(Arc<Mutex<Vec<u8>>>);

impl File {
    fn holding(bytes: &[u8]) -> Self {
        Self(Arc::new(Mutex::new(bytes.to_vec())))
    }

    fn bytes(&self) -> Vec<u8> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Stash for File {
    fn read(&self) -> Vec<u8> {
        self.bytes()
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = bytes.to_vec();
        Ok(())
    }
}

const OLD: &[u8] = br#"{"keys":["cle-une","cle-deux"]}"#;

fn said(keys: &[svarog_platform::secret::SecretString]) -> Vec<String> {
    keys.iter()
        .map(|key| key.expose_secret().to_owned())
        .collect()
}

#[tokio::test]
async fn the_old_file_moves_to_the_keyring_and_is_then_emptied() {
    let (keyring, file) = (Memory::default(), File::holding(OLD));
    let vault = Vault::new(Arc::new(keyring.clone()), Box::new(file.clone()));
    let opened = open(vault, vec![BUFFER.into(), PROOF.into()]).await;
    assert!(opened.trouble.is_none(), "{:?}", opened.trouble);
    assert_eq!(said(opened.keys.of(BUFFER)), ["cle-une", "cle-deux"]);
    let kept = keyring.get("connector:buffer").unwrap_or_default();
    assert_eq!(
        said(BufferKeys::read(kept.as_bytes()).all()),
        ["cle-une", "cle-deux"]
    );
    assert!(file.bytes().is_empty(), "le fichier ne porte plus de clé");
}

#[tokio::test]
async fn keys_already_in_the_keyring_are_kept_and_not_doubled() {
    let (keyring, file) = (Memory::default(), File::holding(OLD));
    keyring.put("connector:buffer", r#"{"keys":["cle-deux","cle-trois"]}"#);
    keyring.put("connector:epreuve", r#"{"keys":["p1"]}"#);
    let vault = Vault::new(Arc::new(keyring.clone()), Box::new(file));
    let opened = open(vault, vec![BUFFER.into(), PROOF.into()]).await;
    assert_eq!(
        said(opened.keys.of(BUFFER)),
        ["cle-deux", "cle-trois", "cle-une"]
    );
    assert_eq!(said(opened.keys.of(PROOF)), ["p1"]);
}

#[tokio::test]
async fn without_a_keyring_the_file_stays_and_its_keys_still_serve() {
    let keyring = Memory {
        absent: Some("secret-tool absent".into()),
        ..Memory::default()
    };
    let file = File::holding(OLD);
    let vault = Vault::new(Arc::new(keyring), Box::new(file.clone()));
    let opened = open(vault, vec![BUFFER.into()]).await;
    assert_eq!(said(opened.keys.of(BUFFER)), ["cle-une", "cle-deux"]);
    let trouble = opened.trouble.map(|error| error.to_string());
    assert_eq!(
        trouble.as_deref(),
        Some("trousseau du système introuvable : secret-tool absent")
    );
    assert_eq!(file.bytes(), OLD, "rien n'est perdu");
}

#[tokio::test]
async fn keys_kept_are_read_back_and_an_emptied_list_is_forgotten() {
    let keyring = Memory::default();
    let mut keys = BufferKeys::default();
    let _added = keys.add("cle-une");
    let kept = keep(&keyring, PROOF, &keys).await;
    assert!(kept.is_ok());
    assert!(
        keyring
            .get("connector:epreuve")
            .is_some_and(|kept| kept.contains("cle-une"))
    );
    keys.remove(0);
    let forgotten = keep(&keyring, PROOF, &keys).await;
    assert!(forgotten.is_ok());
    assert_eq!(keyring.get("connector:epreuve"), None);
}
