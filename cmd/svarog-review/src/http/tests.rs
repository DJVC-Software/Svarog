//! Le serveur que la ligne désigne, et le jeton que l'environnement lui
//! donne : [`server`] mené de bout en bout sur un environnement écrit par
//! l'épreuve, sans toucher à celui du processus.

use std::env;
use std::error::Error as StdError;
use std::process::Command;

use svarog_review::ServerUrl;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le jeton que les épreuves posent ; il ne doit sortir nulle part.
const SECRET: &str = "jeton-de-l-epreuve-qui-ne-sort-pas";

/// L'attache HTTP que la ligne donnerait, `--token-env` nommant `named`.
fn line(named: Option<&str>) -> Result<Http, Box<dyn StdError>> {
    Ok(Http {
        url: ServerUrl::parse("http://127.0.0.1:7777/mcp")?,
        token_env: named.map(OsString::from),
        project: None,
    })
}

/// Un environnement où seule `name` porte `value`.
fn only(name: &'static str, value: &'static str) -> impl Fn(&OsStr) -> Option<OsString> {
    move |asked| (asked == name).then(|| OsString::from(value))
}

/// Le jeton que le serveur présentera, en clair pour l'épreuve.
fn presented(server: &HttpServer) -> Option<&str> {
    server.token.as_ref().map(SecretString::expose_secret)
}

fn read(value: &str) -> Option<String> {
    token(Some(OsString::from(value))).map(|token| token.expose_secret().to_owned())
}

/// La mutation qu'il tue : le jeton présenté avec ses blancs, qu'un
/// en-tête HTTP perd en route et que la porte compare sans eux.
#[test]
fn a_token_is_read_without_its_surrounding_blanks() {
    assert_eq!(read("  s3cret\t\n"), Some("s3cret".to_owned()));
}

/// La mutation qu'il tue : un jeton vide présenté à la porte, qui le
/// refuserait quand elle n'en exige aucun.
#[test]
fn a_blank_or_absent_value_is_no_token() {
    assert_eq!(read(""), None);
    assert_eq!(read(" \t "), None);
    assert!(token(None).is_none());
}

/// La variable que `--token-env` nomme porte le jeton, et c'est lui que le
/// serveur présentera, `SVAROG_MCP_TOKEN` n'y étant pas.
///
/// Les mutations qu'il tue : `--token-env` ignoré, `SVAROG_MCP_TOKEN`
/// toujours lue ; la valeur lue jamais rendue en jeton.
#[test]
fn the_variable_token_env_names_carries_the_token() -> TestResult {
    let server = server(line(Some("MON_JETON"))?, None, only("MON_JETON", SECRET))?;
    assert_eq!(presented(&server), Some(SECRET));
    Ok(())
}

/// Sans `--token-env`, le jeton est celui que le serveur lit lui-même.
///
/// La mutation qu'il tue : une autre variable que celle du serveur lue par
/// défaut, et le jeton posé pour lui jamais présenté.
#[test]
fn without_token_env_the_token_is_svarog_mcp_token() -> TestResult {
    let server = server(line(None)?, None, only("SVAROG_MCP_TOKEN", SECRET))?;
    assert_eq!(presented(&server), Some(SECRET));
    Ok(())
}

/// `SVAROG_MCP_TOKEN` absente : un serveur sans jeton, et rien de faux sur
/// la ligne.
///
/// La mutation qu'il tue : la variable du serveur exigée comme une
/// variable nommée, et un serveur sans jeton injoignable.
#[test]
fn without_token_env_an_absent_variable_is_no_token() -> TestResult {
    let server = server(line(None)?, None, |_: &OsStr| None)?;
    assert_eq!(presented(&server), None);
    Ok(())
}

/// Une variable nommée absente, ou vide, est une ligne fausse, qui nomme
/// la variable : une faute de frappe ne fait pas partir la fenêtre sans
/// jeton.
///
/// La mutation qu'il tue : la variable nommée absente lue comme un serveur
/// sans jeton, la porte refusant ensuite comme d'un mauvais jeton.
#[test]
fn a_named_variable_without_a_token_is_refused_by_name() -> TestResult {
    let absent = server(line(Some("MON_JETON"))?, None, only("AUTRE", SECRET));
    let said = absent.err().ok_or("variable absente acceptée")?.to_string();
    assert_eq!(said, "--token-env MON_JETON : variable absente ou vide");
    let blank = server(line(Some("MON_JETON"))?, None, only("MON_JETON", " "));
    assert!(blank.is_err(), "variable vide acceptée");
    Ok(())
}

/// Lit [`SECRET`] par [`server`], comme la fenêtre au démarrage ; lancée
/// seule, dans un processus à elle, par
/// [`the_token_is_written_neither_on_stdout_nor_on_stderr`].
#[test]
#[ignore = "processus lancé par the_token_is_written_neither_on_stdout_nor_on_stderr"]
fn reads_the_token_in_a_process_of_its_own() -> TestResult {
    let server = server(line(Some("MON_JETON"))?, None, only("MON_JETON", SECRET))?;
    assert!(server.token.is_some());
    Ok(())
}

/// Le jeton n'est écrit nulle part : la lecture de l'environnement, menée
/// dans un processus à elle, n'en laisse rien sur sa sortie ni sur sa
/// sortie d'erreur, que l'épreuve lit en entier. Le témoin : le nom de
/// l'épreuve lancée, que le harnais y écrit, dit qu'elle a bien tourné.
///
/// La mutation qu'il tue : le jeton écrit sur stderr à sa lecture, que
/// `clippy::print_stderr` ne voit pas s'il passe par `std::io::Write`.
#[test]
fn the_token_is_written_neither_on_stdout_nor_on_stderr() -> TestResult {
    let helper = "http::tests::reads_the_token_in_a_process_of_its_own";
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
