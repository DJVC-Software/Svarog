//! Le fichier de prévision tel que Diffusion l'écrit
//! (`crates/review/src/insight/forecasts.rs`), relu avec les types du
//! serveur : la fenêtre et le serveur ne partagent que la forme JSON.

use std::fs;
use std::path::Path;

use serde::Deserialize;
use svarog_timeline::Cues;

/// Le plus gros fichier relu : quelques réseaux de quelques dizaines de
/// niveaux tiennent en quelques kilo-octets.
const MAX_READ: u64 = 1 << 20;

/// Le fichier.
#[derive(Deserialize)]
struct Forecasts {
    networks: Vec<Bench>,
}

/// Ce qu'il dit d'un réseau.
#[derive(Deserialize)]
pub(super) struct Bench {
    pub(super) network: String,
    pub(super) posts: usize,
    #[serde(default)]
    pub(super) silent: Option<String>,
    #[serde(default)]
    pub(super) explained: f64,
    #[serde(default)]
    pub(super) base: f64,
    #[serde(default)]
    pub(super) spread: [f64; 3],
    #[serde(default)]
    pub(super) knobs: Vec<Knob>,
    /// Les accroches du catalogue que les posts du réseau peuvent
    /// recevoir, dans l'ordre où la première l'emporte à égalité.
    #[serde(default)]
    pub(super) hooks: Vec<Hook>,
}

/// Une accroche du catalogue de Diffusion.
#[derive(Deserialize)]
pub(super) struct Hook {
    pub(super) id: String,
    pub(super) name: String,
    #[serde(default)]
    pub(super) cues: Cues,
}

/// Un facteur que le montage fixe.
#[derive(Deserialize)]
pub(super) struct Knob {
    pub(super) knob: String,
    pub(super) levels: Vec<Level>,
}

/// Un de ses niveaux.
#[derive(Deserialize)]
pub(super) struct Level {
    #[serde(default)]
    pub(super) name: Option<String>,
    #[serde(default)]
    pub(super) min: Option<f64>,
    #[serde(default)]
    pub(super) max: Option<f64>,
    #[serde(default)]
    pub(super) value: Option<bool>,
    /// Le jour d'un créneau, depuis lundi.
    #[serde(default)]
    pub(super) day: Option<usize>,
    #[serde(default)]
    pub(super) rest: bool,
    /// Aucune accroche devinée.
    #[serde(default)]
    pub(super) absent: bool,
    pub(super) mean: f64,
    #[serde(default)]
    pub(super) lever: Option<Lever>,
}

/// Le meilleur changement depuis un niveau.
#[derive(Deserialize)]
pub(super) struct Lever {
    pub(super) to: String,
    pub(super) effect: f64,
    pub(super) low: f64,
    pub(super) high: f64,
    pub(super) word: String,
}

impl Level {
    /// Vrai pour « inconnu » : ni nom, ni tranche, ni valeur.
    pub(super) const fn unknown(&self) -> bool {
        self.name.is_none() && !self.rest && !self.absent
    }
}

/// Le banc de `network` dans le fichier `file` ; `Err` si le fichier
/// manque ou ne se lit pas, `Ok(None)` s'il ne connaît pas le réseau.
pub(super) fn read(file: &Path, network: &str) -> Result<Option<Bench>, ()> {
    let size = fs::metadata(file).map_err(drop)?.len();
    if size > MAX_READ {
        return Err(());
    }
    let bytes = fs::read(file).map_err(drop)?;
    let read: Forecasts = serde_json::from_slice(&bytes).map_err(drop)?;
    Ok(read.networks.into_iter().find(|b| b.network == network))
}
