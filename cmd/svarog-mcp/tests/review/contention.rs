//! La fenêtre jointe au serveur partagé pendant que l'agent écrit sans
//! pause (SV-240, SV-276, ADR 0016) : ce qu'elle relit, et ce qu'elle
//! retarde des appels de l'agent.
//!
//! **Le pire cas qu'on sache écrire** : `fixtures::large(1_000)`. L'agent
//! enchaîne des tours sans pause, chacun un `timeline_inspect
//! { track_id, range }` sur une seconde de V1 puis un fondu posé ou retiré
//! en 700 s. L'agent est une session à lui, un client gardé d'un appel à
//! l'autre comme un client MCP le garde ; la fenêtre est le vrai client de
//! `svarog-review`, qui relit en boucle (`rereading.rs`). Le serveur
//! ne journalise rien : chaque ligne de `RUST_LOG=debug` passerait par le
//! verrou de stderr, et chargerait l'agent.
//!
//! **Le critère** (SV-276) : chaque relecture aboutit. La fenêtre lit la
//! ressource du projet, écrite sous une seule prise du verrou, et aucune
//! écriture de l'agent ne tombe au milieu d'une lecture. Lue par pages,
//! chacune reprenant le verrou, elle voyait l'agent écrire entre deux
//! pages, et sous ce même agent aucune relecture n'aboutissait (Écarts de
//! SV-240). L'épreuve fait écrire l'agent jusqu'à ce que la fenêtre ait
//! relu [`READS`] fois : ces relectures-là sont toutes faites pendant
//! qu'il écrit.
//!
//! **Le banc** (SV-240) donne les chiffres des Écarts : [`TURNS`] tours de
//! l'agent seul, puis autant pendant que la fenêtre relit en boucle.
//! **Le banc du suivi** (SV-276) : [`SPAN`] de tours de l'agent seul, puis
//! autant pendant que la fenêtre le suit comme elle le fait sur le serveur
//! partagé, abonnée, relisant sur notification à son rythme
//! (`following.rs`) ; le nombre de tours dit ce que l'agent a perdu. Tous
//! deux sont versés au dépôt et `#[ignore]`, comme le banc du bloc de
//! chaîne (`crates/render/tests/preview/chain_cost.rs`) : leurs chiffres
//! mesurent un poste et non un contrat, et la barrière en ferait une
//! épreuve instable. `just check` les saute ; on les joue à la main :
//!
//! ```text
//! cargo nextest run --cargo-profile release -p svarog-mcp-server \
//!     -E 'test(contention)' --run-ignored only --no-capture
//! ```
//!
//! Il n'asserte que ce qu'il lui faut pour mesurer : chaque appel de
//! l'agent aboutit, et au moins une relecture a eu sa réponse pendant la
//! seconde colonne, sans quoi elle ne mesurerait rien. Les nombres vont au
//! document, jamais dans un `assert`, et s'écrivent avant lui.

#![allow(clippy::print_stdout, reason = "un banc écrit ses chiffres")]

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::agent::Agent;
use super::following::{self, Following};
use super::rereading::Rereading;
use super::scroll::write_large;
use super::served::Served;
use super::{Bounded, Outcome, PATIENCE, Site, TestResult, oracle};

/// Les tours de l'agent, par colonne du banc : chacun une lecture et une
/// écriture.
const TURNS: usize = 1_000;

/// Les relectures que le critère attend de la fenêtre pendant que l'agent
/// écrit.
const READS: usize = 5;

/// Ce que dure chaque colonne du banc du suivi : des dizaines de
/// relectures au rythme de la fenêtre.
const SPAN: Duration = Duration::from_secs(15);

/// L'agent, qui tient `fixtures::large(1_000)` ouvert dans le serveur
/// partagé, et ce que ses tours lisent et écrivent.
struct Busy {
    agent: Agent,
    /// L'identifiant de V1.
    v1: Value,
    url: String,
    // Après l'agent : le serveur s'arrête une fois sa session lâchée.
    _served: Served,
    _site: Site,
}

impl Busy {
    /// Le serveur sur le site `name`, et l'agent qui y ouvre le projet.
    fn start(name: &str) -> Outcome<Self> {
        let site = Site::new(name)?;
        write_large(&site)?;
        let served = Served::start(&site.root, &[])?;
        let url = served.url("/mcp");
        let mut agent = Agent::open(&url)?;
        agent.done("project_open", &json!({ "path": oracle::path(&site)? }))?;
        let page = agent.done("timeline_inspect", &json!({ "limit": 1 }))?;
        let tracks = page["tracks"].as_array().ok_or("page sans pistes")?;
        let v1 = tracks.iter().find(|track| track["name"] == "V1");
        let v1 = v1.ok_or("V1 absente")?["track_id"].clone();
        Ok(Self {
            agent,
            v1,
            url,
            _served: served,
            _site: site,
        })
    }

    /// Le tour `turn` : une seconde de V1 lue, puis le fondu en 700 s posé
    /// au tour pair, retiré au tour impair ; ce que chaque appel a duré.
    fn turn(&mut self, turn: usize) -> Outcome<(Duration, Duration)> {
        let range = json!({ "start": "700/1", "duration": "1/1" });
        let look = json!({ "track_id": self.v1, "range": range, "limit": 100 });
        let fade = if turn.is_multiple_of(2) {
            json!({ "op": "set_transition", "track_id": self.v1, "at": "700/1",
                    "kind": "cross_fade", "duration": "1/2" })
        } else {
            json!({ "op": "remove_transition", "track_id": self.v1, "at": "700/1" })
        };
        let started = Instant::now();
        self.agent.done("timeline_inspect", &look)?;
        let looked = started.elapsed();
        let started = Instant::now();
        self.agent.done("timeline_edit", &fade)?;
        Ok((looked, started.elapsed()))
    }
}

/// LE CRITÈRE : sous un agent qui écrit à chaque tour, sans pause, chaque
/// relecture de la fenêtre aboutit, et l'agent aussi.
///
/// La mutation qu'il tue, dans `crates/review/src/client/shared.rs` : la
/// relecture partagée faite des pages de `timeline_inspect` et de
/// `media_list`, comme avant SV-276 ; les relectures y finissent en
/// `invalid_cursor` ou en « projet modifié ».
#[test]
fn under_an_agent_that_never_pauses_every_reread_of_the_window_reads() -> TestResult {
    let mut busy = Busy::start("relectures")?;
    let runtime = Bounded::new()?;
    let window = Rereading::start(&busy.url, &runtime)?;
    let deadline = Instant::now() + PATIENCE;
    let mut turns = 0;
    while window.answered() < READS {
        if Instant::now() > deadline {
            return Err(format!("{} relectures en {turns} tours", window.answered()).into());
        }
        busy.turn(turns)?;
        turns += 1;
    }
    let tally = window.stop()?;
    assert_eq!(tally.failed, Vec::<String>::new(), "en {turns} tours");
    assert!(tally.read >= READS, "{} relectures", tally.read);
    Ok(())
}

/// Ce qu'une colonne du banc mesure.
#[derive(Default)]
struct Timings {
    looks: Vec<Duration>,
    edits: Vec<Duration>,
    elapsed: Duration,
}

/// [`TURNS`] tours de l'agent, ou autant qu'il en fait en `span`.
fn turns(busy: &mut Busy, span: Option<Duration>) -> Outcome<Timings> {
    let mut timings = Timings::default();
    let started = Instant::now();
    let mut turn = 0;
    while span.map_or(turn < TURNS, |span| started.elapsed() < span) {
        let (looked, edited) = busy.turn(turn)?;
        timings.looks.push(looked);
        timings.edits.push(edited);
        turn += 1;
    }
    timings.elapsed = started.elapsed();
    Ok(timings)
}

/// Une ligne du tableau : le compte, puis le minimum, la médiane, le
/// 95ᵉ centile et le maximum de `samples`, en millisecondes.
fn row(label: &str, samples: &mut [Duration]) -> String {
    samples.sort();
    let at = |rank: usize| {
        let index = (samples.len() - 1) * rank / 100;
        samples
            .get(index)
            .map_or(f64::NAN, |sample| sample.as_secs_f64() * 1e3)
    };
    format!(
        "| {label} | {} | {:.2} | {:.2} | {:.2} | {:.2} |",
        samples.len(),
        at(0),
        at(50),
        at(95),
        at(100)
    )
}

/// LE BANC : l'agent seul, puis l'agent pendant que la fenêtre relit.
#[test]
#[ignore = "banc : il mesure un poste, et ses chiffres vont au document"]
fn contention_of_the_agent_alone_then_beside_a_window_rereading() -> TestResult {
    let mut busy = Busy::start("contention")?;
    let mut alone = turns(&mut busy, None)?;
    let runtime = Bounded::new()?;
    let window = Rereading::start(&busy.url, &runtime)?;
    let mut beside = turns(&mut busy, None)?;
    let tally = window.stop()?;
    table(&mut alone, &mut beside, "fenêtre relisant");
    println!("relectures de la fenêtre : {} abouties", tally.read);
    let mut codes = tally.failed.clone();
    codes.sort();
    codes.dedup();
    let refused = tally.failed.len();
    println!("relectures refusées : {refused} {codes:?}");
    assert!(
        tally.read + tally.failed.len() > 0,
        "aucune relecture répondue pendant la seconde colonne"
    );
    Ok(())
}

/// LE BANC DU SUIVI : l'agent seul, puis l'agent pendant que la fenêtre le
/// suit sur notification ; chaque colonne dure [`SPAN`].
#[test]
#[ignore = "banc : il mesure un poste, et ses chiffres vont au document"]
fn contention_of_the_agent_alone_then_beside_a_window_following() -> TestResult {
    let mut busy = Busy::start("suivi")?;
    let mut alone = turns(&mut busy, Some(SPAN))?;
    let runtime = Bounded::new()?;
    let window = Following::start(&busy.url, &runtime)?;
    let mut beside = turns(&mut busy, Some(SPAN))?;
    let tally = window.stop()?;
    table(&mut alone, &mut beside, "fenêtre suivant");
    let following::Tally {
        rereads,
        fallbacks,
        read,
        failed,
    } = &tally;
    println!("fenêtre : {rereads} relectures sur notification, {fallbacks} replis");
    println!("lectures : {read} abouties, refusées {failed:?}");
    assert!(*rereads > 0, "aucune relecture sur notification");
    Ok(())
}

/// Le tableau des deux colonnes, la seconde à côté de `window`, et leurs
/// tours.
fn table(alone: &mut Timings, beside: &mut Timings, window: &str) {
    let (first, second) = (alone.looks.len(), beside.looks.len());
    println!("\n| appel de l'agent | n | min | médiane | p95 | max |");
    println!("|---|---|---|---|---|---|");
    println!("{}", row("timeline_inspect, seul", &mut alone.looks));
    let label = format!("timeline_inspect, {window}");
    println!("{}", row(&label, &mut beside.looks));
    println!("{}", row("timeline_edit, seul", &mut alone.edits));
    let label = format!("timeline_edit, {window}");
    println!("{}", row(&label, &mut beside.edits));
    let (first_ms, second_ms) = (alone.elapsed.as_millis(), beside.elapsed.as_millis());
    println!(
        "\ncolonnes : {first} tours en {first_ms} ms seul, {second} en {second_ms} ms {window}"
    );
}
