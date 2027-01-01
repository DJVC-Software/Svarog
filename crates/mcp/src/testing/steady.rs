//! Une analyse de stabilisation d'épreuve : celle d'un ffmpeg sans
//! libvidstab, qui ne lance rien (SV-522).

use crate::recipes::{Progress, Running};
use crate::steady::Steadier;
use svarog_render::Detect;

/// L'analyse d'un poste dont le ffmpeg n'a pas libvidstab.
pub(crate) struct Unsteady;

impl Steadier for Unsteady {
    fn detects(&self) -> bool {
        false
    }

    fn analyze(&self, _detect: Detect, _progress: Progress) -> Running {
        Box::pin(async { Err("aucune analyse sur ce poste d'épreuve".to_owned()) })
    }
}
