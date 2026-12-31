//! Upload-Post, service de programmation (SV-496) : une clé d'API créée
//! dans son tableau de bord, dix envois par mois sans payer, et des
//! profils qui portent chacun ses comptes de réseau. Les requêtes et leur
//! jugement sont dans `api.rs`, les entités lues dans `wire.rs`, les
//! comptes et la file dans `read.rs`, les chiffres dans `figures.rs`,
//! l'envoi dans `send.rs`, le port dans `connector.rs`. Documentation lue
//! le 26/12/2026 : <https://docs.upload-post.com/llm.txt>.

mod api;
mod connector;
mod figures;
mod read;
mod send;
#[cfg(test)]
mod tests;
mod wire;

pub(crate) use connector::UploadPost;
