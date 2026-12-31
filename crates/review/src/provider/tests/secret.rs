//! Le trousseau par `secret-tool`, sans jamais toucher au vrai : un
//! programme absent, ou introuvable à son chemin.

use svarog_platform::secret::SecretString;

use super::{TestResult, runtime};
use crate::provider::keyring::{Keyring, KeyringError};
use crate::provider::secret_tool::SecretTool;

/// LE CRITÈRE : un trousseau absent se dit, et rien ne se garde ailleurs.
#[test]
fn without_secret_tool_the_keyring_says_it_is_absent() -> TestResult {
    let runtime = runtime()?;
    let keyring = SecretTool::at(None);
    assert!(keyring.absent().is_some());
    let kept = runtime.block_on(keyring.keep("anthropic", SecretString::new("k")));
    assert!(matches!(kept, Err(KeyringError::Absent(_))), "{kept:?}");
    Ok(())
}

#[test]
fn a_program_that_does_not_start_is_a_refusal_not_a_missing_key() -> TestResult {
    let runtime = runtime()?;
    let keyring = SecretTool::at(Some("/nulle-part/secret-tool".into()));
    let read = runtime.block_on(keyring.read("anthropic"));
    assert!(matches!(read, Err(KeyringError::Refused(_))), "{read:?}");
    Ok(())
}
