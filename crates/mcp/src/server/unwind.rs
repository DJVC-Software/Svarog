//! La garde de déroulement des outils (SV-219) : un appel dont l'outil
//! panique reçoit une erreur `-32603`, et la panique laisse une ligne au
//! journal.
//!
//! **Ce que la garde n'apporte pas : la survie du serveur.** `rmcp` sert
//! chaque requête dans une tâche tokio à elle, et tokio rattrape la
//! panique d'une tâche : sans garde, le processus et la connexion
//! survivent déjà, et l'appel suivant répond. Ce qui manquait est
//! ailleurs. La requête qui panique ne recevait **aucune** réponse — sa
//! tâche meurt avant d'avoir écrit, et le client l'attend sans fin — et la
//! panique n'arrivait pas au journal : seule la ligne brute du crochet de
//! `std` part sur stderr, sans l'outil ni l'identifiant de la requête.
//!
//! **Le verrou du projet reste empoisonné** après une panique qui le
//! tenait : les appels suivants le refusent en `-32603`
//! (`SvarogServer::project`). En stdio, c'est la reconnexion qui rend le
//! projet, parce qu'elle relance le processus. Sur le serveur HTTP
//! partagé (SV-275), chaque session tient un clone qui porte le même
//! verrou, une session neuve comprise : la panique d'une session coupe le
//! projet de toutes, et seul le redémarrage du serveur le rend. Le
//! reprendre ici servirait un service dont un appel est mort au milieu
//! d'une écriture.

use std::any::Any;
use std::future::{Future, poll_fn};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::task::Poll;

use rmcp::model::{ErrorData, RequestId};

// Sous `panic = "abort"`, `catch_unwind` compile et ne rattrape rien : la
// garde serait morte sans que rien ne le dise. La compilation refuse donc
// ce réglage, par quelque chemin qu'il arrive — profil d'un manifeste,
// `--config`, `CARGO_PROFILE_<PROFIL>_PANIC` — dès qu'un binaire ou une
// épreuve d'intégration lie ce crate. `cargo test --lib` seul y échappe,
// cargo y forçant `unwind` : aucune épreuve ne peut donc tenir ce refus,
// et c'est la revue qui voit son retrait.
#[cfg(not(panic = "unwind"))]
compile_error!("SV-219 : la garde des outils MCP exige panic = \"unwind\"");

/// Ce qu'une panique laisse derrière elle : la charge passée à `panic!`.
pub(super) type Payload = Box<dyn Any + Send>;

/// `future` mené à son terme, ou la charge de la panique qui l'a
/// interrompu.
///
/// Chaque `poll` est gardé, pas seulement le premier : un outil
/// asynchrone qui panique après avoir rendu la main le fait dans un `poll`
/// ultérieur. Et pas la seule construction du futur : un outil synchrone
/// de `rmcp` tourne au premier `poll` du routeur, pas avant.
pub(super) async fn caught<F: Future>(future: F) -> Result<F::Output, Payload> {
    let mut future = pin!(future);
    poll_fn(move |cx| {
        // `AssertUnwindSafe`, état par état — rien de ce qu'un outil touche
        // ne se relit à moitié écrit :
        // - le projet est derrière un `Mutex` de `std`, que la panique
        //   empoisonne et que chaque appel suivant refuse ;
        // - la file de rendu reprend son verrou empoisonné, mais chacune de
        //   ses sections critiques est une seule écriture, et rien n'y
        //   panique (`render/src/queue.rs`) ;
        // - la cellule du moteur de rendu du binaire est un `OnceCell` de
        //   tokio : une initialisation qui panique est abandonnée et la
        //   cellule reste vide (documentation de `get_or_try_init`) ;
        // - les racines et le routeur ne changent plus après `new`.
        match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(cx))) {
            Ok(poll) => poll.map(Ok),
            // Piège : le futur ne doit plus jamais être interrogé. Un bloc
            // `async` repris après une panique panique de nouveau, cette
            // fois hors de toute garde ; `Ready` met fin à `poll_fn`.
            Err(payload) => Poll::Ready(Err(payload)),
        }
    })
    .await
}

/// Le refus d'un appel dont l'outil `tool` a paniqué : une ligne `error`
/// au journal, et l'erreur JSON-RPC `-32603` pour le client.
///
/// Journalisée ici et nulle part ailleurs : c'est la frontière. La réponse
/// ne porte ni la charge ni les arguments de l'appel — une défaillance du
/// serveur n'a rien à dire que l'agent puisse corriger (ADR 0007), et le
/// journal ne recopie pas ce que l'agent a écrit.
pub(super) fn refused(tool: &str, request: &RequestId, payload: &(dyn Any + Send)) -> ErrorData {
    tracing::error!(tool, %request, panic = said(payload), "l'outil a paniqué");
    ErrorData::internal_error("l'outil a paniqué", None)
}

/// Le refus d'une lecture de ressource qui a paniqué : comme
/// [`refused`], une ligne `error` et `-32603`. Le journal ne nomme pas
/// l'adresse lue : c'est le client qui l'a écrite.
pub(super) fn unread(request: &RequestId, payload: &(dyn Any + Send)) -> ErrorData {
    tracing::error!(%request, panic = said(payload), "la lecture de la ressource a paniqué");
    ErrorData::internal_error("la lecture de la ressource a paniqué", None)
}

/// Le texte d'une charge : `panic!("littéral")` porte un `&'static str`,
/// `panic!("{x}")` une `String`. Une charge d'un autre type
/// (`std::panic::panic_any`) n'a pas de texte à rendre.
fn said(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&'static str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("<charge sans texte>")
}
