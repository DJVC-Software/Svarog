//! L'attache HTTP (`client/http.rs`) devant une porte brute (`door.rs`) :
//! un refus de la porte — un jeton refusé, un chemin qu'elle ne sert pas —
//! se dit tel qu'elle l'écrit, la question reposée avec le jeton de
//! l'attache ; tout ce qui n'est pas ce refus est un serveur perdu.

use std::error::Error as StdError;
use std::sync::mpsc::{self, Receiver};

use svarog_platform::secret::SecretString;
use tokio::runtime::{Builder, Runtime};

use super::bench::{ANSWER, Bell, PATIENCE, TestResult};
use super::door::{Door, REFUSED, refusing, response};
use crate::client::{HttpServer, Link, ServerUrl, attach_http};
use crate::domain::{Delivery, Refusal};

/// Le client attaché à une porte, et ce que l'épreuve en observe.
pub struct Joined {
    pub link: Link,
    pub rings: Receiver<()>,
    // Dernier : le runtime s'arrête après que le client est lâché.
    pub runtime: Runtime,
}

impl Joined {
    /// Le client attaché à `url`, qui présente `token` s'il est donné.
    pub fn new(url: &str, token: Option<&str>) -> Result<Self, Box<dyn StdError>> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let (bell, rings) = mpsc::channel();
        let server = HttpServer {
            url: ServerUrl::parse(url)?,
            token: token.map(SecretString::new),
            project: None,
            patience: ANSWER,
        };
        let link = attach_http(runtime.handle(), server, Bell(bell))?;
        Ok(Self {
            link,
            rings,
            runtime,
        })
    }

    /// La réponse suivante, relue à chaque réveil.
    pub fn next(&mut self) -> Result<Delivery, Box<dyn StdError>> {
        loop {
            if let Some(delivery) = self.link.try_recv() {
                return Ok(delivery);
            }
            self.rings.recv_timeout(PATIENCE)?;
        }
    }
}

/// Le refus de la porte, tel que le modèle doit le recevoir.
pub fn denied() -> Delivery {
    Delivery::Denied(Refusal {
        code: "401".to_owned(),
        message: REFUSED.to_owned(),
    })
}

/// Les mutations qu'il tue, dans `client/http/door.rs` : le `401` d'
/// `initialize` rendu en serveur perdu, sans reposer la question ; le
/// statut écrit avec sa raison, « 401 Unauthorized » ; le corps perdu.
#[test]
fn a_refused_token_is_denied_with_the_status_and_body_the_door_wrote() -> TestResult {
    let door = Door::open(refusing)?;
    let mut joined = Joined::new(&door.url, Some("faux"))?;
    assert_eq!(joined.next()?, denied());
    Ok(())
}

/// `initialize`, puis la question reposée : deux `POST` au même point, qui
/// portent le jeton de l'attache.
///
/// La mutation qu'il tue : la question reposée sans le jeton, qui lirait
/// le refus d'un jeton absent quand c'est le jeton présenté qui est faux.
#[test]
fn the_token_goes_as_bearer_to_initialize_and_to_the_second_request() -> TestResult {
    let door = Door::open(refusing)?;
    let mut joined = Joined::new(&door.url, Some("faux"))?;
    joined.next()?;
    let seen = door.seen();
    let lines: Vec<&str> = seen.iter().map(|seen| seen.line.as_str()).collect();
    assert_eq!(lines, ["POST /mcp HTTP/1.1", "POST /mcp HTTP/1.1"]);
    for request in &seen {
        assert_eq!(
            request.header("authorization"),
            Some("Bearer faux"),
            "{request:?}"
        );
    }
    Ok(())
}

/// La mutation qu'il tue : un jeton vide présenté quand il n'y en a pas.
#[test]
fn without_a_token_no_request_carries_authorization() -> TestResult {
    let door = Door::open(refusing)?;
    let mut joined = Joined::new(&door.url, None)?;
    assert_eq!(joined.next()?, denied());
    let seen = door.seen();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(
        seen.iter()
            .all(|request| request.header("authorization").is_none()),
        "{seen:?}"
    );
    Ok(())
}

/// La porte a refusé `initialize`, mais la question reposée passe : un
/// serveur relancé sans jeton entre les deux. Rien n'est montré que la
/// porte n'a pas refusé.
///
/// La mutation qu'il tue : le statut et le corps de toute seconde
/// réponse montrés comme un refus.
#[test]
fn a_second_answer_that_is_not_a_refusal_leaves_the_server_lost() -> TestResult {
    fn changed(rank: usize) -> String {
        match rank {
            0 => refusing(rank),
            _ => response("200 OK", "", "{}"),
        }
    }
    let door = Door::open(changed)?;
    let mut joined = Joined::new(&door.url, Some("faux"))?;
    assert_eq!(joined.next()?, Delivery::Lost);
    Ok(())
}

/// La mutation qu'elle tue : un corps de refus lu sans borne.
#[test]
fn a_refusal_whose_body_is_too_long_leaves_the_server_lost() -> TestResult {
    fn long(_rank: usize) -> String {
        response(
            "401 Unauthorized",
            "www-authenticate: Bearer\r\n",
            &"x".repeat(5000),
        )
    }
    let door = Door::open(long)?;
    let mut joined = Joined::new(&door.url, Some("faux"))?;
    assert_eq!(joined.next()?, Delivery::Lost);
    Ok(())
}

/// Une redirection n'est pas suivie : ni `initialize` ni la question
/// reposée ne partent à l'adresse qu'elle nomme.
///
/// La mutation qu'elle tue, dans `client/http.rs` : le client par défaut
/// de reqwest, qui suit dix redirections, et porte la session à une
/// adresse que personne n'a donnée.
#[test]
fn a_redirect_is_not_followed() -> TestResult {
    let elsewhere = Door::open(refusing)?;
    let location = format!("location: {}\r\n", elsewhere.url);
    let redirect = Door::open(move |_| response("307 Temporary Redirect", &location, ""))?;
    let mut joined = Joined::new(&redirect.url, Some("faux"))?;
    assert_eq!(joined.next()?, Delivery::Lost);
    assert!(elsewhere.seen().is_empty(), "{:?}", elsewhere.seen());
    Ok(())
}

/// Le corps que la porte de `svarog-mcp` écrit sous son `404`.
const UNSERVED: &str = "seul /mcp est servi";

/// Une adresse dont le chemin n'est pas `/mcp` : la porte refuse par un
/// `404` et son corps, et la fenêtre le dit tel quel au lieu d'un serveur
/// perdu, qui serait faux ; le serveur est là, et a écrit son refus.
///
/// La mutation qu'il tue, dans `client/http/door.rs` : seul le `401`
/// d'`initialize` reposé à la porte, tout autre refus rendu en serveur
/// perdu.
#[test]
fn a_path_the_door_does_not_serve_is_denied_with_its_404_and_body() -> TestResult {
    let door = Door::open(|_| response("404 Not Found", "", UNSERVED))?;
    let mut joined = Joined::new(&door.url, None)?;
    let expected = Delivery::Denied(Refusal {
        code: "404".to_owned(),
        message: UNSERVED.to_owned(),
    });
    assert_eq!(joined.next()?, expected);
    Ok(())
}

/// `initialize` reçoit un `404`, la question reposée un `401` : la seconde
/// réponse ne dit pas le refus de la première, et rien n'est montré.
///
/// La mutation qu'il tue, dans `client/http/door.rs` : toute erreur du
/// client de la seconde réponse montrée comme le refus de l'attache.
#[test]
fn a_second_answer_of_another_status_leaves_the_server_lost() -> TestResult {
    fn changed(rank: usize) -> String {
        match rank {
            0 => response("404 Not Found", "", UNSERVED),
            _ => refusing(rank),
        }
    }
    let door = Door::open(changed)?;
    let mut joined = Joined::new(&door.url, Some("faux"))?;
    assert_eq!(joined.next()?, Delivery::Lost);
    Ok(())
}

/// Le corps du refus se montre tel que la porte l'écrit, blancs compris :
/// la fenêtre n'en retire rien.
///
/// La mutation qu'il tue, dans `client/http/door.rs` : le corps rogné de
/// ses blancs, que la porte de `svarog-mcp`, qui n'en écrit aucun, ne
/// verrait pas.
#[test]
fn a_refusal_body_is_shown_with_its_blanks() -> TestResult {
    const PADDED: &str = "  jeton absent ou refusé\n";
    let door =
        Door::open(|_| response("401 Unauthorized", "www-authenticate: Bearer\r\n", PADDED))?;
    let mut joined = Joined::new(&door.url, Some("faux"))?;
    let expected = Delivery::Denied(Refusal {
        code: "401".to_owned(),
        message: PADDED.to_owned(),
    });
    assert_eq!(joined.next()?, expected);
    Ok(())
}
