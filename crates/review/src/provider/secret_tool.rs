//! Le trousseau du bureau Linux, par `secret-tool` (libsecret) : le
//! Secret Service, celui que GNOME Keyring et `KWallet` servent.
//!
//! **Pourquoi un programme plutôt qu'une crate.** Les crates qui parlent
//! au Secret Service passent par D-Bus : `zbus`, que `deny.toml` tient
//! déjà hors de l'arbre (la feature `accesskit` d'eframe l'amènerait), ou
//! `dbus`, qui lie la libdbus en C. `secret-tool` est le client de
//! référence de libsecret, livré par les distributions (paquet
//! `libsecret-tools` ou `libsecret`), et ne coûte aucune dépendance. Il se
//! lance sans shell, ses arguments en tableau.
//!
//! **La clé ne passe jamais en argument** : `store` la lit sur l'entrée
//! standard, `lookup` l'écrit sur la sortie ; la ligne de commande, que
//! tout compte du poste lit dans `/proc`, ne porte que des attributs.
//!
//! Hors de Linux, ou sans `secret-tool`, le trousseau est absent et le
//! dit : aucune clé ne se garde ailleurs.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::time::Duration;

use svarog_platform::secret::SecretString;

use super::keyring::{Kept, Keyring, KeyringError};
use super::program::{self, Ran};

/// Le nom du programme dans le `PATH`.
const PROGRAM: &str = "secret-tool";
/// Ce que le trousseau a pour répondre : assez pour qu'on le déverrouille.
const PATIENCE: Duration = Duration::from_secs(60);
/// L'attribut qui range les clés de Svarog à part.
const APPLICATION: &str = "svarog";

/// Le trousseau par `secret-tool`.
#[derive(Clone, Debug)]
pub struct SecretTool {
    program: Option<PathBuf>,
}

impl SecretTool {
    /// Le `secret-tool` du `PATH`, sous Linux ; aucun ailleurs.
    #[must_use]
    pub fn new() -> Self {
        let program = if cfg!(target_os = "linux") {
            program::find(PROGRAM)
        } else {
            None
        };
        Self { program }
    }

    /// Le trousseau par `program`, trouvé ou non.
    #[cfg(test)]
    pub(crate) const fn at(program: Option<PathBuf>) -> Self {
        Self { program }
    }

    /// Lance `secret-tool` avec `verb`, puis les attributs de `account`.
    async fn ask(&self, verb: &[&str], account: &str, input: &[u8]) -> Result<Ran, KeyringError> {
        let program = self
            .program
            .as_ref()
            .ok_or_else(|| KeyringError::Absent(missing()))?;
        let mut args: Vec<&OsStr> = verb.iter().map(OsStr::new).collect();
        args.extend(["application", APPLICATION, "provider", account].map(OsStr::new));
        program::run(program, &args, input, PATIENCE)
            .await
            .map_err(|error| KeyringError::Refused(error.to_string()))
    }
}

impl Default for SecretTool {
    fn default() -> Self {
        Self::new()
    }
}

/// Ce que la carte dit d'un trousseau absent.
fn missing() -> String {
    if cfg!(target_os = "linux") {
        "secret-tool absent du PATH (paquet libsecret-tools ou libsecret)".into()
    } else {
        "seul le Secret Service de Linux est branché pour l'instant".into()
    }
}

/// L'échec de `ran`, ou rien.
fn checked(ran: &Ran) -> Result<(), KeyringError> {
    if ran.success {
        Ok(())
    } else {
        Err(KeyringError::Refused(ran.stderr.clone()))
    }
}

impl Keyring for SecretTool {
    fn absent(&self) -> Option<String> {
        self.program.is_none().then(missing)
    }

    fn keep<'a>(&'a self, account: &'a str, secret: SecretString) -> Kept<'a, ()> {
        Box::pin(async move {
            let label = format!("--label=Svarog : {account}");
            let ran = self
                .ask(
                    &["store", &label],
                    account,
                    secret.expose_secret().as_bytes(),
                )
                .await?;
            checked(&ran)
        })
    }

    fn read<'a>(&'a self, account: &'a str) -> Kept<'a, Option<SecretString>> {
        Box::pin(async move {
            let ran = self.ask(&["lookup"], account, &[]).await?;
            // Une clé absente se dit par un échec muet ; un trousseau qui
            // refuse dit pourquoi sur sa sortie d'erreur.
            if !ran.success && !ran.stderr.is_empty() {
                return Err(KeyringError::Refused(ran.stderr));
            }
            let key = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
            Ok((!key.is_empty()).then(|| SecretString::new(key)))
        })
    }

    fn forget<'a>(&'a self, account: &'a str) -> Kept<'a, ()> {
        Box::pin(async move {
            let ran = self.ask(&["clear"], account, &[]).await?;
            checked(&ran)
        })
    }
}
