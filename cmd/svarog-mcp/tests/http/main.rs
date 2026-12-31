//! Le transport HTTP streamable du binaire (SV-166), une session par
//! client et un projet par processus (SV-275).
//!
//! Le binaire lancé en `--http 127.0.0.1:0` (`served.rs`), des clients
//! HTTP qui lui parlent comme un client MCP le fait (`client.rs`,
//! `session.rs`) : le projet partagé entre les sessions (`sharing.rs`), sa
//! fermeture par l'une pendant que l'autre travaille (`closing.rs`), ce
//! qu'une session apprend des écritures d'une autre (`notify.rs`, SV-276),
//! ce que le démarrage refuse (`start.rs`), ce que la porte refuse à une
//! requête (`gate.rs`), ce que le serveur fait des connexions elles-mêmes
//! (`connections.rs`), l'écart qu'une session calcule sur un clip
//! qu'une autre a changé depuis sa lecture (`stale.rs`, SV-273), et
//! l'appel d'une session qui aboutit pendant qu'une autre attend son
//! image (`preview.rs`, SV-149).

use std::error::Error as StdError;
use std::time::Duration;

mod client;
mod closing;
mod connections;
mod feed;
mod frozen;
mod gate;
mod notify;
mod preview;
mod served;
mod session;
mod sharing;
mod stale;
mod start;

/// Ce que rend une épreuve.
pub type TestResult = Result<(), Box<dyn StdError>>;
/// Ce que rend une étape d'épreuve.
pub type Outcome<T> = Result<T, Box<dyn StdError>>;

/// Au-delà, le serveur ne démarre pas ou ne répond pas : l'épreuve échoue
/// au lieu de pendre.
const TIMEOUT: Duration = Duration::from_secs(30);
