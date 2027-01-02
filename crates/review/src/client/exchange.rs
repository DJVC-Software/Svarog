//! Un appel du modèle, porté au serveur, et sa réponse, telle que le
//! modèle la lit.
//!
//! Chaque appel du modèle est un échange de la file : une requête pour
//! `tools/list`, la suite entière que l'attache demande pour une création,
//! une lecture, une écriture, l'import d'un dépôt de fichiers, la
//! description d'un média ou le lancement d'un export (`tenure.rs`), la
//! lecture ou la correction des sous-titres d'une langue (`caption.rs`) ;
//! une requête pour le suivi ou l'arrêt d'un export, qui n'ouvrent rien
//! (`export.rs`).
//!
//! **Le repli se réabonne avant de relire** (SV-276) : la fenêtre ne sait
//! pas si son abonnement tient encore. Une session que le client a refaite
//! n'est abonnée à rien, et le serveur retire un abonné resté sans appel
//! au-delà de son bail (ADR 0017). Le serveur ne garde qu'une place par
//! session : se réabonner deux fois n'en fait pas deux.

use rmcp::service::{Peer, RoleClient};

use super::{Tenure, caption, current, decode, export, listing};
use crate::domain::{Call, Delivery};

/// Envoie `call`, aux règles de `tenure`, et attend sa réponse.
pub(super) async fn exchange(peer: &Peer<RoleClient>, tenure: &Tenure, call: Call) -> Delivery {
    match call {
        // Toutes les pages, une requête à la fois : la première seule
        // tairait les outils qu'un serveur paginé publie ensuite.
        Call::ListTools => match peer.list_all_tools().await {
            Ok(tools) => Delivery::Listed(listing::listing(tools)),
            Err(error) => decode::failed(&error).into(),
        },
        Call::Create(draft) => tenure.create(peer, &draft).await,
        Call::Read => tenure.read(peer).await,
        Call::Reread => tenure.reread(peer).await,
        Call::Fallback => {
            current::subscribe(peer).await;
            tenure.reread(peer).await
        }
        Call::Write(edit) => tenure.write(peer, &edit).await,
        Call::Import(files) => tenure.import(peer, &files).await,
        Call::Describe(media) => tenure.describe(peer, &media).await,
        Call::Hush(hush) => tenure.hush(peer, &hush).await,
        Call::Caption(language) => caption::read(tenure, peer, &language).await,
        Call::Frame(at, block) => tenure.frame(peer, (at, block)).await,
        Call::Export(order) => tenure.export(peer, &order).await,
        Call::Track(id) => export::track(peer, &id).await,
        Call::Halt(id) => export::halt(peer, &id).await,
        Call::Play(from, served, block) => tenure.play(peer, (from, served, block)).await,
        Call::Glance(glance) => tenure.glance(peer, &glance).await,
        Call::Still(still) => tenure.still(peer, still).await,
        Call::Check(thresholds, aim) => tenure.check(peer, &thresholds, aim.as_ref()).await,
    }
}
