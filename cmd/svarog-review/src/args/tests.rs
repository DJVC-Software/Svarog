use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

fn parsed(list: &[&str]) -> Result<Args, Error> {
    Args::parse(list.iter().map(OsString::from))
}

fn url(text: &str) -> Result<ServerUrl, UrlError> {
    ServerUrl::parse(text)
}

/// Le programme n'est pas choisi ici : celui posé à côté de la fenêtre ou
/// celui du `PATH`, c'est le disque qui le dit (`server.rs`).
#[test]
fn a_project_alone_launches_the_default_server_without_any_root() {
    assert_eq!(
        parsed(&["test.svarog"]),
        Ok(Args::Child(Child {
            server: None,
            roots: Vec::new(),
            project: PathBuf::from("test.svarog"),
        }))
    );
}

/// Le critère de SV-355, côté ligne : lancée sans argument, la fenêtre
/// montre l'accueil, son serveur à trouver ; `--server` seul le nomme.
///
/// La mutation qu'il tue : la ligne vide refusée, comme avant l'accueil.
#[test]
fn no_argument_opens_the_welcome() {
    assert_eq!(parsed(&[]), Ok(Args::Welcome(Welcome { server: None })));
    assert_eq!(
        parsed(&["--server", "/bin/mcp"]),
        Ok(Args::Welcome(Welcome {
            server: Some(PathBuf::from("/bin/mcp")),
        }))
    );
}

/// Le lien du site, que le bureau passe à la fenêtre, ouvre l'accueil
/// (SV-368) ; un autre lien `svarog://` reste inconnu.
#[test]
fn the_open_link_of_the_site_opens_the_welcome() {
    for link in ["svarog://ouvrir", "svarog://ouvrir/"] {
        assert_eq!(
            parsed(&[link]),
            Ok(Args::Welcome(Welcome { server: None })),
            "{link}"
        );
    }
    assert_eq!(
        parsed(&["svarog://effacer"]),
        Err(Error::Unknown("svarog://effacer".to_owned()))
    );
}

/// Chaque `--root` s'ajoute, dans l'ordre : le serveur les reçoit
/// toutes, et n'en garder qu'une fermerait un répertoire nommé.
#[test]
fn the_server_and_every_root_are_read_around_the_project() {
    assert_eq!(
        parsed(&[
            "--root", "/un", "p.svarog", "--server", "/bin/mcp", "--root", "/deux"
        ]),
        Ok(Args::Child(Child {
            server: Some(PathBuf::from("/bin/mcp")),
            roots: vec![OsString::from("/un"), OsString::from("/deux")],
            project: PathBuf::from("p.svarog"),
        }))
    );
}

/// L'accueil donne au serveur le dossier du projet choisi : une racine
/// écrite sans projet ne bornerait rien, et l'opérateur la croirait posée.
///
/// La mutation qu'il tue : la racine lue et oubliée par l'accueil.
#[test]
fn a_root_without_a_project_is_refused() {
    assert_eq!(parsed(&["--root", "/un"]), Err(Error::RootWithoutProject));
}

#[test]
fn a_second_project_is_refused_by_name() {
    assert_eq!(
        parsed(&["a.svarog", "b.svarog"]),
        Err(Error::Unknown("b.svarog".to_owned()))
    );
}

#[test]
fn an_unknown_flag_is_refused_by_name() {
    assert_eq!(
        parsed(&["--http", "127.0.0.1:7777", "p.svarog"]),
        Err(Error::Unknown("--http".to_owned()))
    );
}

#[test]
fn a_flag_without_its_value_is_refused() {
    assert_eq!(parsed(&["p.svarog", "--server"]), Err(Error::MissingServer));
    assert_eq!(parsed(&["p.svarog", "--root"]), Err(Error::MissingRootDir));
    assert_eq!(parsed(&["--url"]), Err(Error::MissingUrl));
    let token = ["--url", "http://127.0.0.1:7777/mcp", "--token-env"];
    assert_eq!(parsed(&token), Err(Error::MissingTokenEnv));
}

/// L'adresse seule suffit : la fenêtre lit le projet que le serveur
/// tient, et le jeton vient de `SVAROG_MCP_TOKEN`.
///
/// La mutation qu'il tue : le projet exigé en attache HTTP comme en
/// attache enfant.
#[test]
fn an_address_alone_joins_the_shared_server_without_project_or_variable() -> TestResult {
    assert_eq!(
        parsed(&["--url", "http://127.0.0.1:7777/mcp"]),
        Ok(Args::Http(Http {
            url: url("http://127.0.0.1:7777/mcp")?,
            token_env: None,
            project: None,
        }))
    );
    Ok(())
}

#[test]
fn an_address_reads_its_token_variable_and_its_project() -> TestResult {
    let line = [
        "--token-env",
        "MON_JETON",
        "montage.svarog",
        "--url",
        "http://127.0.0.1:7777/mcp",
    ];
    assert_eq!(
        parsed(&line),
        Ok(Args::Http(Http {
            url: url("http://127.0.0.1:7777/mcp")?,
            token_env: Some(OsString::from("MON_JETON")),
            project: Some(PathBuf::from("montage.svarog")),
        }))
    );
    Ok(())
}

/// La fenêtre attachée en HTTP ne lance rien : un programme ou une racine
/// ne bornerait rien, et l'opérateur croirait l'un ou l'autre posé.
///
/// La mutation qu'il tue : `--server` ou `--root` lus et oubliés.
#[test]
fn an_address_refuses_a_server_and_a_root() {
    let address = "http://127.0.0.1:7777/mcp";
    let server = ["--url", address, "--server", "/bin/mcp"];
    assert_eq!(parsed(&server), Err(Error::WithUrl("--server")));
    let root = ["--root", "/un", "--url", address, "p.svarog"];
    assert_eq!(parsed(&root), Err(Error::WithUrl("--root")));
}

/// La mutation qu'il tue : une variable de jeton lue et oubliée par
/// l'attache enfant, qui n'a pas de porte.
#[test]
fn a_token_variable_without_an_address_is_refused() {
    let line = ["--token-env", "MON_JETON", "p.svarog"];
    assert_eq!(parsed(&line), Err(Error::TokenEnvWithoutUrl));
}

/// La mutation qu'il tue : l'adresse passée sans être jugée.
#[test]
fn an_https_address_is_refused_on_the_command_line() {
    assert_eq!(
        parsed(&["--url", "https://127.0.0.1:7777/mcp"]),
        Err(Error::Url(UrlError::Scheme {
            scheme: "https".to_owned()
        }))
    );
}
