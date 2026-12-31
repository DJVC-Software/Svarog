//! Un trousseau en mémoire, qui peut aussi manquer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use svarog_platform::secret::SecretString;

use crate::provider::keyring::{Kept, Keyring, KeyringError};

/// Le trousseau, partagé avec l'épreuve qui le lit.
#[derive(Clone, Default)]
pub(crate) struct Memory {
    pub kept: Arc<Mutex<BTreeMap<String, String>>>,
    /// Pourquoi il manque, s'il manque.
    pub absent: Option<String>,
}

impl Memory {
    /// Ce qui est gardé sous `account`.
    pub(crate) fn get(&self, account: &str) -> Option<String> {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(account)
            .cloned()
    }

    /// Garde `secret` sous `account`, comme un branchement passé.
    pub(crate) fn put(&self, account: &str, secret: &str) {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(account.into(), secret.into());
    }
}

impl Keyring for Memory {
    fn absent(&self) -> Option<String> {
        self.absent.clone()
    }

    fn keep<'a>(&'a self, account: &'a str, secret: SecretString) -> Kept<'a, ()> {
        Box::pin(async move {
            self.put(account, secret.expose_secret());
            Ok(())
        })
    }

    fn read<'a>(&'a self, account: &'a str) -> Kept<'a, Option<SecretString>> {
        Box::pin(async move {
            if let Some(absent) = &self.absent {
                return Err(KeyringError::Absent(absent.clone()));
            }
            Ok(self.get(account).map(SecretString::new))
        })
    }

    fn forget<'a>(&'a self, account: &'a str) -> Kept<'a, ()> {
        Box::pin(async move {
            self.kept
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(account);
            Ok(())
        })
    }
}
