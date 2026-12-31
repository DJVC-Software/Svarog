//! La table des codes de [`svarog_media::Error`] (ADR 0007) : une
//! variante, un code stable en `snake_case`, son message tel quel, et ce
//! que le refus nomme en `details`.
//!
//! Les `match` de `code` et de `details` n'ont pas de joker : une variante
//! nouvelle ne compile pas sans son code ni sans ses détails. Le code est
//! le `snake_case` du nom de la variante au moment où la table s'écrit.
//!
//! **Quatre codes portent le nom du domaine devant.** Un code est unique
//! sur tout le serveur, tous domaines confondus, et la table écrite en
//! second qualifie la sienne (ADR 0007) : `timeline` avait déjà
//! `ids_exhausted` et `unknown_media`, `project` déjà `unreadable` et
//! `unwritable`. Les quatre variantes homonymes d'ici s'écrivent donc
//! `media_ids_exhausted`, `media_unknown_media`, `media_unreadable` et
//! `media_unwritable` — le nom de la variante, précédé de son domaine. La
//! règle est mécanique pour qu'un lecteur retrouve la variante depuis le
//! code, et un test la tient sur les deux tables écrites avant.
//!
//! **Aucun chemin n'entre dans `details`**, et un test le tient. Le
//! `message`, lui, est celui du domaine, inchangé — **à une variante
//! près**, que [`message`] nomme et justifie.
//!
//! **Ce que SV-164 y a fermé.** L'ADR 0007 n'interdit pas un chemin dans
//! un `message` : il interdit « un chemin absolu **hors racines** ». Trois
//! sources en nommaient un ici, et les trois sont closes :
//!
//! - un import ne peut plus atteindre le domaine sans avoir passé la
//!   borne : le fichier qu'il nomme est sous une racine déclarée ;
//! - les refus qui nomment le chemin d'un index relu — `not_found`,
//!   `media_unreadable`, `unsupported` et `timeout`, que `media_info`
//!   atteint quand le cache a évincé une vignette — tiennent ce chemin
//!   d'un fichier de projet dont **chaque** média est sous une racine,
//!   sans quoi l'ouverture aurait été refusée
//!   (`svarog_project::PathGuard`) ;
//! - `media_unwritable` nommait l'entrée de cache qu'un port écrivait,
//!   hors racines par construction. Son message est réécrit ici, et un
//!   test exige que le répertoire du cache n'apparaisse nulle part dans le
//!   refus sérialisé.
//!
//! Une quatrième est close à sa source, dans `media` (SV-149) : un
//! `media_unreadable` né d'un binaire qui ne se lance plus, ou qui sort
//! en échec sans rien dire, portait la ligne de commande entière, chemin
//! absolu de ffmpeg ou de ffprobe compris. Il ne nomme plus que le
//! programme (`crates/media/src/launch.rs`).

use serde_json::{Value, json};
use svarog_media::Error;

use super::adapter::TIMEOUT;
use super::{ToolError, text};

#[cfg(test)]
mod tests;

impl From<Error> for ToolError {
    fn from(error: Error) -> Self {
        refusal(&error)
    }
}

/// Le refus d'un `Error` emprunté : ce que [`From`] fait, et ce dont les
/// refus qui en enveloppent un autre ont besoin — celui de `media` n'est
/// pas `Clone`, une `io::Error` étant dedans.
pub(super) fn refusal(error: &Error) -> ToolError {
    ToolError {
        code: code(error),
        message: message(error),
        details: details(error),
    }
}

/// Le message du domaine, tel quel — sauf pour la seule variante dont le
/// chemin est un chemin **du serveur**.
///
/// [`Error::Unwritable`] nomme la sortie qu'un port n'a pas su écrire :
/// une entrée de cache, que `SVAROG_CACHE_DIR` place où l'opérateur veut
/// et qui vit hors des racines par conception. Recopier ce message
/// dicterait à l'agent un chemin absolu hors racines — ce que l'ADR 0007
/// interdit dans un `message`, et ce que SV-164 refuse par principe : un
/// refus ne rend pas la forme du disque de celui qui sert. Le refus dit
/// donc l'opération et la cause du système, ce sur quoi l'agent ne peut de
/// toute façon rien.
///
/// Le `match` n'a pas de joker : une variante nouvelle ne compile pas sans
/// dire de quel côté elle tombe.
fn message(error: &Error) -> String {
    match error {
        Error::Unwritable { source, .. } => format!("écrire une entrée de cache : {source}"),
        // Le `Display` d'un import interpole celui de sa cause : sans cette
        // branche, le chemin du cache ressortirait entier par l'enveloppe,
        // et `details.source` seul serait muet. La phrase reste celle du
        // domaine, à sa cause près.
        Error::Import { path, source } => {
            format!("importer le média {} : {}", path.display(), message(source))
        }
        Error::NotFound { .. }
        | Error::Unreadable { .. }
        | Error::Unsupported { .. }
        | Error::Timeout { .. }
        | Error::SequenceGap { .. }
        | Error::FingerprintMismatch { .. }
        | Error::UnknownMedia { .. }
        | Error::IdsExhausted { .. }
        | Error::FrameSize { .. }
        | Error::Referenced { .. } => error.to_string(),
    }
}

fn code(error: &Error) -> &'static str {
    match error {
        Error::NotFound { .. } => "not_found",
        Error::Unreadable { .. } => "media_unreadable",
        Error::Unsupported { .. } => "unsupported",
        Error::Timeout { .. } => TIMEOUT,
        Error::SequenceGap { .. } => "sequence_gap",
        Error::FingerprintMismatch { .. } => "fingerprint_mismatch",
        Error::UnknownMedia { .. } => "media_unknown_media",
        Error::IdsExhausted { .. } => "media_ids_exhausted",
        Error::FrameSize { .. } => "frame_size",
        Error::Unwritable { .. } => "media_unwritable",
        Error::Import { .. } => "import",
        Error::Referenced { .. } => "referenced",
    }
}

/// Ce que la variante nomme, sous les noms de ses champs : l'identifiant
/// du média en chaîne décimale, les longueurs que l'agent compare, et le
/// refus enveloppé sous `source`, à la même forme à trois champs.
///
/// `null` partout où la variante ne nomme qu'un chemin : le message le
/// porte déjà, et un chemin ne sort pas d'ici.
fn details(error: &Error) -> Option<Value> {
    match error {
        Error::NotFound { .. }
        | Error::Unreadable { .. }
        | Error::Unsupported { .. }
        | Error::Timeout { .. }
        | Error::Unwritable { .. } => None,
        Error::FingerprintMismatch { id, .. }
        | Error::UnknownMedia { id }
        | Error::Referenced { id, .. } => Some(json!({ "id": text(*id) })),
        Error::IdsExhausted { source, .. } => {
            Some(json!({ "source": ToolError::from(source.clone()) }))
        }
        Error::SequenceGap { missing, .. } => Some(json!({ "missing": missing })),
        Error::FrameSize { expected, found } => {
            Some(json!({ "expected": expected, "found": found }))
        }
        Error::Import { source, .. } => Some(json!({ "source": refusal(source) })),
    }
}
