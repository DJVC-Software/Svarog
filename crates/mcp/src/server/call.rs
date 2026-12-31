//! Un appel d'outil, de son arrivée à sa réponse (SV-493).
//!
//! **Chaque appel laisse deux lignes au journal**, `info` : à l'arrivée,
//! l'outil, la session et l'identifiant de la requête ; à la réponse, les
//! mêmes, la durée et l'issue — `ok`, le code du refus, `timeout`, ou le
//! code JSON-RPC d'une défaillance. Le 25/12, le journal s'arrêtait à
//! « client initialized » : rien ne disait quel appel était arrivé, ni
//! qu'aucun n'avait répondu. La session est le numéro de la place du
//! serveur de la session (`notify/slot.rs`), le même pour tous ses appels :
//! l'identifiant HTTP de `rmcp` n'arrive pas jusqu'ici. Ni les arguments
//! ni la réponse n'y sont : le journal ne recopie pas ce que l'agent a
//! écrit.
//!
//! **L'appel se joue hors de l'exécuteur.** Un outil synchrone tient son
//! fil le temps de son appel, et prend le projet sous un `Mutex` de `std`
//! (`server/held.rs`). Joué sur un fil de l'exécuteur, un appel qui ne
//! rendait pas la main tenait ce `Mutex`, et chaque appel suivant qui le
//! demandait tenait à son tour un fil de l'exécuteur, endormi sur le
//! `Mutex` : au douzième, plus aucun fil ne lisait le réseau, ni `ping`, ni
//! les sessions qui ne touchaient pas au projet. C'est le profil relevé le
//! 25/12 — tous les fils sur un futex, aucun dans `epoll` — et
//! `server/tests/stuck.rs` le reproduit. Joué sur la réserve bloquante, où
//! il se mène par `Handle::block_on`, un appel n'immobilise que son fil, et
//! l'exécuteur reste à ceux qui attendent sa réponse.
//!
//! Ce que `rmcp` attache à la tâche de la requête ne passe pas sur ce fil :
//! la requête d'origine d'une requête du serveur vers le client, qu'aucun
//! outil n'envoie. L'abonné du journal et le span courant, eux, y sont
//! repris, pour que les lignes d'un outil restent celles de son appel.
//!
//! **L'attente a un délai** (`deadline.rs`) : passé celui-ci, l'appel
//! répond `timeout` et le fil de l'outil est laissé à lui-même — rien ne
//! tue un fil. La garde de déroulement (SV-219, `unwind.rs`) reste autour
//! de l'outil, sur son fil.

use std::time::{Duration, Instant};

use rmcp::RoleServer;
use rmcp::handler::server::tool::ToolCallContext;
use rmcp::model::{CallToolRequestParams, CallToolResponse, ErrorData, RequestId};
use rmcp::service::RequestContext;
use tokio::runtime::Handle;

use super::{SvarogServer, unwind};
use crate::error::adapter::{TIMEOUT, timed_out};
use crate::schema::rewrite_schema_refusal;

/// Ce que rend un appel d'outil à `rmcp`.
type Answer = Result<CallToolResponse, ErrorData>;

/// Ce que le journal dit d'un appel.
struct Call {
    tool: String,
    session: u64,
    request: RequestId,
    since: Instant,
}

impl SvarogServer {
    /// L'appel `request`, journalisé, joué hors de l'exécuteur et attendu
    /// au plus son délai.
    pub(super) async fn called(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let call = Call {
            tool: request.name.to_string(),
            session: self.slot.number(),
            request: context.id.clone(),
            since: Instant::now(),
        };
        call.arrived();
        let limit = self.deadlines().of(&call.tool);
        let apart = self.clone().apart(request, context);
        let answer = tokio::time::timeout(limit, apart)
            .await
            .unwrap_or_else(|_| Ok(timed_out(&call.tool, limit).into_call_result().into()));
        call.answered(&answer);
        answer
    }

    /// L'appel sur un fil de la réserve bloquante, mené jusqu'à sa réponse.
    async fn apart(
        self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        let handle = Handle::current();
        let dispatch = tracing::dispatcher::get_default(Clone::clone);
        let span = tracing::Span::current();
        let work = move || {
            tracing::dispatcher::with_default(&dispatch, || {
                span.in_scope(|| handle.block_on(self.routed(request, context)))
            })
        };
        // Un fil qui s'arrête sans rendre : la garde de déroulement a déjà
        // rattrapé ce qu'un outil peut lancer, il ne reste qu'un exécuteur
        // qui s'éteint.
        tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| {
            Err(ErrorData::internal_error(
                "le fil de l'outil s'est arrêté sans rendre",
                None,
            ))
        })
    }

    /// L'appel passé au routeur, sous la garde de déroulement (SV-219).
    async fn routed(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Answer {
        // Relevés avant que l'appel ne les consomme : c'est ce que le
        // journal dira d'une panique.
        let tool = request.name.clone();
        let id = context.id.clone();
        let call = ToolCallContext::new(self, request, context);
        // Le routeur rend le refus de schéma en bloc texte nu, sans code : il
        // repart d'ici sous la forme à trois champs de l'ADR 0007.
        let answer = async {
            self.tool_router
                .call(call)
                .await
                .map(rewrite_schema_refusal)
        };
        // `&*payload` et non `&payload` : la boîte elle-même se contraint
        // aussi en `&dyn Any`, compile, et sa charge ne se lit plus.
        unwind::caught(answer)
            .await
            .unwrap_or_else(|payload| Err(unwind::refused(&tool, &id, &*payload)))
    }
}

impl Call {
    fn arrived(&self) {
        tracing::info!(
            tool = self.tool,
            session = self.session,
            request = %self.request,
            "appel d'outil reçu"
        );
    }

    fn answered(&self, answer: &Answer) {
        let elapsed_ms = millis(self.since.elapsed());
        let outcome = outcome(answer);
        if outcome == TIMEOUT {
            tracing::warn!(
                tool = self.tool,
                session = self.session,
                request = %self.request,
                elapsed_ms,
                outcome,
                "appel d'outil sans réponse dans son délai"
            );
        } else {
            tracing::info!(
                tool = self.tool,
                session = self.session,
                request = %self.request,
                elapsed_ms,
                outcome,
                "appel d'outil rendu"
            );
        }
    }
}

/// L'issue d'un appel, telle que le journal la dit : `ok`, le code d'un
/// refus, ou le code JSON-RPC d'une défaillance.
fn outcome(answer: &Answer) -> String {
    match answer {
        Ok(CallToolResponse::Complete(result)) if result.is_error == Some(true) => result
            .structured_content
            .as_ref()
            .and_then(|content| content.get("code"))
            .and_then(|code| code.as_str())
            .unwrap_or("refused")
            .to_owned(),
        Ok(_) => "ok".to_owned(),
        Err(error) => error.code.0.to_string(),
    }
}

/// Une durée en millisecondes entières (ADR 0003), saturée.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
