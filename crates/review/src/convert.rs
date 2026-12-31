//! Les convertisseurs du site, sur le poste (SV-371) : un lien `TikTok`,
//! `Instagram`, `X` ou `YouTube`, jugé avant tout lancement (`link.rs`), puis
//! téléchargé par yt-dlp (`ytdlp.rs`) dans un processus que l'adaptateur
//! suit sans retenir la fenêtre (`run.rs`).
//!
//! Le fichier rendu se range dans le dossier des conversions, que chaque
//! serveur lancé par la fenêtre reçoit pour racine (`cmd/svarog-review`) :
//! hors de ses racines, `media_import` le refuserait.

mod link;
mod run;
mod ytdlp;

pub use link::Link;
pub use run::{Job, JobState, Runner};
