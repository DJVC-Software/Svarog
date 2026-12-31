//! Ce que le serveur répond au protocole : ce qu'il annonce, ses outils,
//! sa ressource et l'abonnement à celle-ci.
//!
//! **Chaque requête qu'une capacité annoncée permet fait repartir le bail**
//! de l'abonnement de sa session (SV-276, `notify.rs`) : un appel d'outil,
//! la liste des outils, celle des ressources ou de leurs gabarits, la
//! lecture de la ressource, un abonnement repris, et `ping`, par lequel la
//! spécification fait vérifier qu'un pair vit. Un client qui écoute son
//! flux `GET` sans rien demander d'autre, l'inspector par exemple, garde
//! ainsi son abonnement par `ping`. Prompts et complétion ne sont pas
//! annoncés : leurs requêtes ne le renouvellent pas.
//!
//! **Un client sans session ne se voit pas annoncer l'abonnement.** Un
//! client du protocole 2026-07-28 découvre le serveur par
//! `server/discover`, et chacune de ses requêtes est servie sans session :
//! `rmcp` lui refuse `resources/subscribe` comme `subscriptions/listen`, en
//! `-32601` (ADR 0017). Lui annoncer `subscribe` lui promettrait ce qui lui
//! sera refusé ; `rmcp` lit justement cette capacité, pour ce protocole,
//! comme l'annonce de `subscriptions/listen`. Une session ouverte par
//! `initialize` la reçoit, elle, et l'abonnement lui est servi.

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, DiscoverResult, ErrorData, Implementation,
    ListResourceTemplatesResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ReadResourceRequestParams, ReadResourceResponse, ServerCapabilities, ServerConfig,
    SubscribeRequestParams, UnsubscribeRequestParams,
};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler};

use super::{SERVER_NAME, SvarogServer, catalog, unwind};
use crate::resources;

impl ServerHandler for SvarogServer {
    fn get_info(&self) -> ServerConfig {
        // `tools` activé : un client sait qu'il peut appeler `tools/list`, et
        // la liste grandit sans changer les capacités. Sans `listChanged` :
        // le catalogue est fixé pour la vie du processus, et une mise à
        // jour de Svarog est un processus neuf, donc une session neuve dont
        // `initialize` porte la version et les op (`catalog.rs`). Une
        // notification `tools/list_changed` n'aurait rien à dire en cours
        // de session, et n'atteindrait pas le client qui garde les schémas
        // d'une session d'avant. `resources` sans
        // `listChanged`, la liste ne changeant jamais, et avec `subscribe`,
        // que les notifications de `notify.rs` tiennent : un client a le
        // droit d'ignorer une notification que le serveur n'a pas annoncée.
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .enable_resources_subscribe()
            .build();
        let announced = catalog::catalog(&self.tool_router.list_all());
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new(SERVER_NAME, announced.version))
            .with_instructions(announced.instructions)
    }

    // Ce que `rmcp` découvre par défaut, moins l'abonnement (en-tête du
    // module).
    fn discover(
        &self,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<DiscoverResult, ErrorData>> {
        let mut info = self.get_info();
        if let Some(resources) = info.capabilities.resources.as_mut() {
            resources.subscribe = None;
        }
        let versions = self.supported_protocol_versions().into_owned();
        std::future::ready(Ok(DiscoverResult::from_server_info(versions, info)))
    }

    fn ping(
        &self,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<(), ErrorData>> {
        self.slot.renew();
        std::future::ready(Ok(()))
    }

    // Le routeur répond sans rien attendre ; `async` ferait porter un état de
    // machine à ce qui est déjà prêt.
    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, ErrorData>> {
        self.slot.renew();
        std::future::ready(Ok(ListToolsResult::with_all_items(
            self.tool_router.list_all(),
        )))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.slot.renew();
        // Journal, fil à part et délai : `server/call.rs` (SV-493).
        self.called(request, context).await
    }

    // La liste ne dépend d'aucun état : prête, comme celle des outils.
    fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListResourcesResult, ErrorData>> {
        self.slot.renew();
        std::future::ready(Ok(resources::listed()))
    }

    // Aucun gabarit : la seule ressource a une adresse fixe. La liste n'est
    // servie que pour le bail (en-tête du module).
    fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListResourceTemplatesResult, ErrorData>> {
        self.slot.renew();
        std::future::ready(Ok(ListResourceTemplatesResult::default()))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        self.slot.renew();
        // La garde de `call_tool` (SV-219), que ses Écarts exigent ici aussi.
        // Rien de ce que la lecture appelle ne panique à la lecture du code,
        // et aucune épreuve ne l'y force : il faudrait au serveur un chemin
        // d'épreuve, que le routeur des outils a et la lecture non.
        let id = context.id.clone();
        let read = async { resources::read(self, &request.uri).map(ReadResourceResponse::from) };
        unwind::caught(read)
            .await
            .unwrap_or_else(|payload| Err(unwind::unread(&id, &*payload)))
    }

    // Prêt, comme les listes : l'abonnement ne fait qu'inscrire le pair.
    fn subscribe(
        &self,
        request: SubscribeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<(), ErrorData>> {
        std::future::ready(resources::subscribe(&self.slot, &request.uri, context.peer))
    }

    fn unsubscribe(
        &self,
        request: UnsubscribeRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<(), ErrorData>> {
        std::future::ready(resources::unsubscribe(&self.slot, &request.uri))
    }
}
