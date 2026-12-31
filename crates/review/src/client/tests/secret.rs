//! Le jeton de l'attache HTTP n'est écrit nulle part (`client/http.rs`) :
//! une attache menée dans un processus à elle, jusqu'au refus de la porte
//! et à la question reposée, ne laisse le jeton ni sur sa sortie ni sur sa
//! sortie d'erreur. `clippy::print_stderr` ne voit qu'`eprintln!` ; un
//! jeton écrit par `std::io::Write` sur `stderr` passerait sans lui.

use std::env;
use std::process::Command;

use super::bench::TestResult;
use super::denied::{Joined, denied};
use super::door::{Door, refusing};

/// Le jeton que l'attache présente ; il ne doit sortir nulle part.
const SECRET: &str = "jeton-de-l-attache-qui-ne-sort-pas";

/// Attache le client à une porte qui refuse [`SECRET`], jusqu'à ce que la
/// fenêtre reçoive le refus ; lancée seule, dans un processus à elle, par
/// [`the_token_is_written_neither_on_stdout_nor_on_stderr`].
#[test]
#[ignore = "processus lancé par the_token_is_written_neither_on_stdout_nor_on_stderr"]
fn attaches_with_the_token_in_a_process_of_its_own() -> TestResult {
    let door = Door::open(refusing)?;
    let mut joined = Joined::new(&door.url, Some(SECRET))?;
    assert_eq!(joined.next()?, denied());
    Ok(())
}

/// Le témoin : le nom de l'épreuve lancée, que le harnais écrit, dit
/// qu'elle a tourné ; et elle a réussi, si bien que le jeton est bien
/// parti vers la porte, deux fois.
///
/// Les mutations qu'il tue, dans `client/http.rs` : le jeton écrit sur
/// stderr à l'attache, par `eprintln!` comme par `std::io::Write`.
#[test]
fn the_token_is_written_neither_on_stdout_nor_on_stderr() -> TestResult {
    let helper = "client::tests::secret::attaches_with_the_token_in_a_process_of_its_own";
    let output = Command::new(env::current_exe()?)
        .args([
            helper,
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .output()?;
    let written = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    assert!(output.status.success(), "{written}");
    assert!(written.contains(helper), "{written}");
    assert!(!written.contains(SECRET), "{written}");
    Ok(())
}
