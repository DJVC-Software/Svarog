//! Le bloc `frames` (SV-536, ADR 0024) : des vignettes, chacune l'image
//! d'un clip du projet sous la tête de lecture de la fenêtre, et un bouton
//! vers un outil de l'extension, au clic ou à sa touche.
//!
//! **L'extension ne donne que le nom d'un clip** : la fenêtre tire l'image
//! de son album, par le serveur. Une touche est un seul chiffre de 1 à 9,
//! jamais deux fois dans la rangée : elle part sans modificateur, et deux
//! vignettes se la disputeraient.

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Action, LABEL_MAX, bounded};

/// Le plus de vignettes d'une rangée : une par touche.
const FRAMES_MAX: usize = 9;

/// Une vignette, validée.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Le clip dont la fenêtre montre l'image sous sa tête de lecture.
    pub clip_id: String,
    /// Ce que la vignette appelle au clic ; son libellé s'écrit sous
    /// l'image. Une vignette n'est jamais l'action principale.
    pub action: Action,
    /// Sa touche, de 1 à 9, si elle en a une.
    pub key: Option<u8>,
    /// Vrai pour la vignette marquée de l'accent : l'angle à l'antenne.
    pub chosen: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WrittenFrame {
    clip_id: String,
    label: String,
    tool: String,
    #[serde(default)]
    arguments: Map<String, Value>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    chosen: bool,
}

/// Les vignettes `written`, si elles tiennent dans leurs bornes.
pub(super) fn read(written: Vec<WrittenFrame>) -> Result<Vec<Frame>, String> {
    if written.is_empty() || written.len() > FRAMES_MAX {
        return Err(format!("de 1 à {FRAMES_MAX} vignettes"));
    }
    let mut frames: Vec<Frame> = Vec::with_capacity(written.len());
    for frame in written {
        let frame = judge(frame)?;
        if frame.key.is_some() && frames.iter().any(|other| other.key == frame.key) {
            return Err("deux vignettes ont la même touche".into());
        }
        frames.push(frame);
    }
    Ok(frames)
}

fn judge(written: WrittenFrame) -> Result<Frame, String> {
    for (value, what) in [
        (&written.clip_id, "clip"),
        (&written.label, "libellé"),
        (&written.tool, "outil"),
    ] {
        bounded(value, LABEL_MAX, what)?;
    }
    if written.clip_id.is_empty() || written.tool.is_empty() || written.label.trim().is_empty() {
        return Err("une vignette sans clip, sans libellé ou sans outil".into());
    }
    let key = written.key.as_deref().map(digit).transpose()?;
    Ok(Frame {
        clip_id: written.clip_id,
        action: Action {
            label: written.label,
            tool: written.tool,
            arguments: written.arguments,
            primary: false,
        },
        key,
        chosen: written.chosen,
    })
}

/// La touche `key`, un seul chiffre de 1 à 9.
fn digit(key: &str) -> Result<u8, String> {
    match key.as_bytes() {
        [byte @ b'1'..=b'9'] => Ok(byte - b'0'),
        _ => Err(format!("touche « {key} » : un seul chiffre de 1 à 9")),
    }
}
