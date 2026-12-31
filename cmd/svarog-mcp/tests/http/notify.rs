//! Ce qu'une session apprend des écritures d'une autre (SV-276), sur le
//! binaire : la notification arrive par le flux `GET` de la session, que
//! `rmcp` ne sert qu'en mode de session hérité, et à la seule session qui
//! n'a pas écrit, que seule une place par session distingue (ADR 0017).
//!
//! Le registre des abonnés et ce qu'il dit, ou tait, de chaque appel sont
//! éprouvés dans le crate, sur des sessions en mémoire
//! (`crates/mcp/src/notify/tests/`). Ici, ce que le câblage y ajoute : la
//! fabrique de session, la configuration du transport, et le transport
//! lui-même, ses tampons compris, sous un abonné qui ne lit plus, et ce
//! qu'il garde pour un abonné qui n'écoute pas.
//!
//! **Une notification de trop ne se compte qu'à l'issue d'une attente.**
//! Le flux `GET` n'est ordonné avec rien de ce que la session demande par
//! `POST`, et toutes les notifications sont la même : aucune requête ne
//! dit que tout ce qui devait arriver est arrivé. Une notification de trop
//! partirait de la même écriture que celle qu'on attend, et [`QUIET`] lui
//! laisse une seconde pour arriver après elle.

use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use reqwest::blocking::Response;
use serde_json::{Value, json};

use crate::feed::{Feed, QUIET, URI};
use crate::served::{Served, site};
use crate::session::Session;
use crate::sharing::project_new;
use crate::{Outcome, TestResult};

/// Ce qu'un flux `GET` reste ouvert côté client : au-delà de toute
/// épreuve d'ici.
const STREAM: Duration = Duration::from_secs(300);

/// Combien d'écritures l'agent enchaîne sous l'abonné qui ne lit plus :
/// une fois et demie ce que les tampons du transport lui ont tenu sous
/// Windows, avant que le relais ne rythme ses envois.
const WRITES: usize = 2400;

/// Ce que l'agent met au plus à finir ces écritures, quand rien ne le
/// retient : l'épreuve entière en a pris 7,3 s au plus sous Windows 11,
/// sur un poste qui compilait à côté. Un agent retenu ne les finit jamais.
const BUDGET: Duration = Duration::from_secs(60);

/// Ce que l'agent écrit sans pause sous l'abonné qui n'écoute pas : au
/// rythme d'une notification par quart de seconde, de quoi en faire
/// partir plus de vingt.
const WRITING: Duration = Duration::from_secs(6);

/// Les derniers événements que le flux commun d'une session garde, faute
/// de magasin d'événements, pour les rejouer à l'ouverture de son `GET` :
/// seize, le défaut de `rmcp` 3.3.0 (`SessionConfig`, ADR 0017).
const KEPT: usize = 16;

/// Le flux `GET` de `session`, ouvert.
fn listened(session: &Session) -> Outcome<Response> {
    let stream = session.listen_for(STREAM)?;
    if stream.status().as_u16() != 200 {
        return Err(format!("GET : HTTP {}", stream.status()).into());
    }
    Ok(stream)
}

/// Abonne `session` à la ressource du projet.
fn subscribe(session: &mut Session) -> TestResult {
    let reply = session.ask("resources/subscribe", &json!({ "uri": URI }))?;
    if reply["result"] != json!({}) {
        return Err(format!("abonnement refusé : {reply}").into());
    }
    Ok(())
}

/// Le flux de `session` à l'écoute, puis la session abonnée : rien de ce
/// qui suit l'abonnement ne précède l'écoute.
fn subscribed(session: &mut Session) -> Outcome<Feed> {
    let feed = Feed::of(listened(session)?);
    subscribe(session)?;
    Ok(feed)
}

/// La piste vidéo neuve que `session` ajoute au projet ouvert.
fn track(session: &mut Session) -> Outcome<String> {
    let added = json!({ "op": "add_track", "kind": "video", "name": "V1" });
    let report = session.done("timeline_edit", &added)?;
    report["created_track_ids"][0]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("piste absente : {report}").into())
}

/// Une écriture sans média : la piste rendue muette, ou non.
fn muted(track: &str, muted: bool) -> Value {
    json!({ "op": "set_track", "track_id": track, "muted": muted })
}

/// L'agent, une fois faites ses [`WRITES`] écritures sur `track`, sur un
/// fil à lui ; une erreur s'il ne les a pas finies en [`BUDGET`].
///
/// Le délai du client ne borne pas une écriture retenue : sa réponse est
/// un flux SSE où `rmcp` envoie un battement toutes les 15 s, et le
/// client attend chaque ligne de nouveau. L'erreur revient en texte :
/// celle du client n'est pas `Send`.
fn written(mut agent: Session, track: &str) -> Outcome<Session> {
    let (sender, finished) = mpsc::channel();
    let track = track.to_owned();
    thread::spawn(move || {
        let outcome = (0..WRITES).try_for_each(|turn| {
            let edit = muted(&track, turn.is_multiple_of(2));
            agent
                .done("timeline_edit", &edit)
                .map(drop)
                .map_err(|error| error.to_string())
        });
        // Personne n'écoute plus une fois le budget passé : l'épreuve est
        // déjà tombée.
        let _ = sender.send(outcome.map(|()| agent));
    });
    let outcome = finished
        .recv_timeout(BUDGET)
        .map_err(|_| format!("{WRITES} écritures non finies en {BUDGET:?}"))?;
    Ok(outcome?)
}

/// Le premier critère de SV-276 sur le binaire : deux sessions HTTP,
/// chacune abonnée et à l'écoute sur son flux `GET`. L'écriture de l'agent
/// arrive une fois chez la fenêtre, aucune chez lui ; celle de la
/// fenêtre, une fois chez l'agent, aucune chez elle.
///
/// L'absence chez l'émettrice se lit après l'attente de l'autre flux : sa
/// notification de trop serait partie en même temps que celle de l'autre.
///
/// Tue, mutations jouées : la fabrique qui rend un clone du serveur ; le
/// mode de session hérité retiré ; l'émettrice réveillée avec les autres ;
/// deux envois par réveil.
#[test]
fn a_write_reaches_the_other_sessions_stream_once_and_never_its_own() -> TestResult {
    let root = site("notifie")?;
    let served = Served::start(&root, &[])?;
    let mut agent = served.session()?;
    let mut window = served.session()?;
    project_new(&mut agent, &root)?;
    let track = track(&mut agent)?;
    let to_agent = subscribed(&mut agent)?;
    let to_window = subscribed(&mut window)?;

    agent.done("timeline_edit", &muted(&track, true))?;
    to_window.once()?;
    to_agent.none()?;
    window.done("timeline_edit", &muted(&track, false))?;
    to_agent.once()?;
    to_window.none()?;
    drop(served);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

/// Le cinquième critère de SV-276 sur le binaire : un abonné parti sans
/// `DELETE`, son flux `GET` ouvert et que plus rien ne lit — un client
/// figé, un poste coupé du réseau —, ne retient aucune écriture de
/// l'agent, et la fenêtre, abonnée à côté, apprend encore la dernière.
///
/// Les tampons du transport tiennent un temps ce que l'abonné ne lit pas,
/// puis l'envoi de son relais attend, et les réveils suivants se fondent
/// en un. Avant que le relais ne rythme ses envois, un essai de 4 000
/// écritures sous Windows 11 : la fenêtre en avait reçu 4 000
/// notifications, l'abonné parti, lu après coup, 1 590 ; [`WRITES`] menait
/// donc l'agent à écrire longtemps pendant que ce relais attendait.
/// Depuis, le relais n'envoie qu'une notification par quart de seconde au
/// plus (`crates/mcp/src/notify/relay.rs`) : pendant les quelques secondes
/// de l'épreuve, les tampons tiennent tout, et elle ne garde que l'issue
/// des écritures et la fenêtre.
///
/// Tue, mutations jouées avant ce rythme : l'écriture qui attend l'envoi
/// à chaque autre abonné au lieu de réveiller son relais — l'épreuve
/// tombait sur [`BUDGET`], celle d'à côté passait ; la fabrique qui rend
/// un clone du serveur.
#[test]
fn a_subscriber_gone_without_delete_holds_back_no_write_of_the_agent() -> TestResult {
    let root = site("abonne-parti")?;
    let served = Served::start(&root, &[])?;
    let mut agent = served.session()?;
    project_new(&mut agent, &root)?;
    let track = track(&mut agent)?;
    let mut gone = served.session()?;
    let unread = listened(&gone)?;
    subscribe(&mut gone)?;
    let mut window = served.session()?;
    let to_window = subscribed(&mut window)?;

    agent.keep_connection()?;
    let mut agent = written(agent, &track)?;
    to_window.drain();
    agent.done("timeline_edit", &muted(&track, WRITES.is_multiple_of(2)))?;
    to_window.next()?;
    drop(unread);
    drop(served);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

/// Un abonné qui n'écoute pas — abonné par `POST`, sans flux `GET` ouvert —
/// ne coûte au serveur que les seize dernières notifications de sa session,
/// gardées pour son flux et rejouées quand il l'ouvre, pendant que l'agent
/// écrit six secondes sans pause.
///
/// Tue, mutation jouée : le flux d'une session porté à 2 048 événements
/// gardés (`channel_capacity` du gestionnaire de sessions de
/// `cmd/svarog-mcp/src/http.rs`), qui rejoue chaque notification partie.
#[test]
fn a_subscriber_that_never_listens_holds_sixteen_notifications_at_most() -> TestResult {
    let root = site("abonne-sourd")?;
    let served = Served::start(&root, &[])?;
    let mut agent = served.session()?;
    project_new(&mut agent, &root)?;
    let track = track(&mut agent)?;
    let mut deaf = served.session()?;
    subscribe(&mut deaf)?;

    agent.keep_connection()?;
    let started = Instant::now();
    let mut turns = 0_usize;
    while started.elapsed() < WRITING {
        agent.done("timeline_edit", &muted(&track, turns.is_multiple_of(2)))?;
        turns += 1;
    }
    // La dernière notification, retenue par le rythme du relais, part
    // pendant ce temps.
    thread::sleep(QUIET);
    let replayed = Feed::of(listened(&deaf)?).count()?;
    drop(served);
    let _ = fs::remove_dir_all(&root);
    assert_eq!(replayed, KEPT, "en {turns} écritures");
    Ok(())
}
