//! Ce que le serveur fait des connexions elles-mêmes : il en sert
//! plusieurs à la fois, ferme celle qui n'envoie pas ses en-têtes, et n'en
//! sert pas plus que sa borne.
//!
//! Le client des autres bancs ouvre une connexion par requête et la ferme
//! à la réponse : deux connexions n'y coexistent jamais, et un serveur qui
//! les servirait l'une après l'autre passerait toutes leurs épreuves.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::client::{initialize, post, post_within};
use crate::served::{Served, site};
use crate::{TIMEOUT, TestResult};

/// Au-delà du délai d'en-têtes du serveur (10 s) : un flux qu'il
/// couperait à ce délai serait fermé avant.
const HELD: Duration = Duration::from_secs(12);

/// La borne du serveur, écrite ici et non relue de son code.
const CAP: usize = 64;

/// Ce qu'on attend d'une connexion de trop avant de conclure qu'elle n'est
/// pas servie : un `initialize` servi répond en quelques millisecondes.
const UNSERVED: Duration = Duration::from_secs(2);

/// Une session garde son flux SSE ouvert — ce que fait un client pour
/// recevoir ce que le serveur lui envoie — pendant qu'une autre appelle un
/// outil : l'appel est servi, et le flux vit encore au-delà du délai
/// d'en-têtes.
///
/// Un serveur qui servirait ses connexions l'une après l'autre laisserait
/// l'appel en attente derrière le flux, jusqu'au délai du client.
#[test]
fn a_stream_held_open_by_one_session_does_not_stall_another() -> TestResult {
    let root = site("flux")?;
    let served = Served::start(&root, &[])?;
    let watcher = served.session()?;
    let mut caller = served.session()?;
    let opened = Instant::now();
    let stream = watcher.listen()?;
    assert_eq!(stream.status().as_u16(), 200);

    let refused = caller.call("timeline_inspect", &json!({}))?;
    assert_eq!(
        refused["structuredContent"]["code"], "no_project",
        "{refused}"
    );

    // Une ligne du flux reçue après `HELD` — le battement que `rmcp` y
    // envoie toutes les 15 s : le serveur ne l'a pas fermé.
    let mut lines = BufReader::new(stream).lines();
    while opened.elapsed() < HELD {
        lines.next().ok_or("flux fermé par le serveur")??;
    }
    Ok(())
}

/// Une connexion qui ne finit jamais ses en-têtes est fermée par le
/// serveur, au lieu d'être tenue sans fin.
#[test]
fn a_connection_that_never_finishes_its_headers_is_closed() -> TestResult {
    let root = site("muette")?;
    let served = Served::start(&root, &[])?;
    let mut stream = TcpStream::connect(served.address())?;
    stream.write_all(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n")?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    let mut rest = Vec::new();
    match stream.read_to_end(&mut rest) {
        Ok(_) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(format!("toujours ouverte après {TIMEOUT:?} : {error}").into()),
    }
}

/// Au-delà de sa borne, une connexion attend qu'une autre se ferme : elle
/// n'est pas servie tant que les autres sont tenues, et l'est dès qu'une
/// se libère.
#[test]
fn beyond_its_bound_a_connection_waits_until_another_closes() -> TestResult {
    let root = site("borne")?;
    let served = Served::start(&root, &[])?;
    let url = served.url("/mcp");
    let mut held = (0..CAP)
        .map(|_| TcpStream::connect(served.address()))
        .collect::<Result<Vec<_>, _>>()?;

    let waiting = post_within(&url, &[], &initialize(1), UNSERVED);
    assert!(
        waiting.is_err(),
        "servie au-delà de {CAP} connexions tenues"
    );
    drop(held.pop());
    assert_eq!(post(&url, &[], &initialize(1))?.status, 200);
    drop(held);
    Ok(())
}
