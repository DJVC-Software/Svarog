//! Les fournisseurs de génération (SV-471), câblés pour le poste : le
//! trousseau du Secret Service par `secret-tool`, les adresses officielles
//! des services, la voix locale si Piper est dans le `PATH`. Le livre,
//! sans clé, se lit et s'écrit à côté des autres fichiers privés
//! (`private.rs`).

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use svarog_review::{Book, Endpoints, Providers, SecretTool, Setup, local_voice};
use tokio::runtime::Handle;

use crate::private::PrivateFile;

/// Les fournisseurs de génération (SV-471) : ceux que `book` retient,
/// leurs clés au Secret Service par `secret-tool`, leurs appels sur
/// `runtime`, aux adresses officielles des services.
pub fn wired(
    runtime: &Handle,
    ctx: &egui::Context,
    book: &PrivateFile,
    work: PathBuf,
) -> Providers {
    let setup = Setup {
        endpoints: Endpoints::default(),
        work,
        local: local_voice(),
    };
    Providers::new(
        runtime.clone(),
        Arc::new(SecretTool::new()),
        Arc::new(ctx.clone()),
        (Book::read(&book.read()), setup),
    )
}
