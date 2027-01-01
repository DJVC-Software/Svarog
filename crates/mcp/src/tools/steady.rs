//! La stabilisation des clips (SV-522) côté serveur : quelles analyses
//! la timeline demande, où elles se rangent, lesquelles lancer.
//!
//! **Une clé par média et par force d'analyse** : l'empreinte du contenu
//! du média (celle qui nomme déjà ses proxys) et la force, `shake5`. Le
//! lissage, les bords et le zoom ne servent qu'au rendu : les changer ne
//! relance rien. Un média déplacé garde son empreinte, donc son analyse.
//!
//! **Le cache du projet, au régime des médias générés** :
//! `<projet>.svarog.d/stabilize/<clé>.trf`, écrit d'abord sous
//! `.<clé>.partial.trf` puis renommé, si bien qu'un fichier nommé par sa
//! clé est toujours une analyse complète (`launch.rs`).
//!
//! **Celui qui rend la nomme.** L'index que le rendu reçoit apprend, pour
//! chaque clip stabilisé dont l'analyse est là, où la lire
//! ([`MediaIndex::with_steadied`]) ; ce que rend le compilateur en
//! découle, à l'export comme à la lecture et à l'aperçu.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use svarog_media::MediaIndex;
use svarog_timeline::{Clip, ClipId, MediaId, Timecode, Timeline};

mod launch;
mod report;
mod wait;

pub(in crate::tools) use self::wait::unsteadied;

/// L'extension du fichier d'une analyse.
const EXTENSION: &str = "trf";

/// Une analyse qu'un clip stabilisé demande.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::tools) struct Wanted {
    /// Le média analysé.
    pub(in crate::tools) media: MediaId,
    /// La force de l'analyse.
    pub(in crate::tools) shakiness: i32,
    /// Sa clé dans le cache du projet.
    pub(in crate::tools) key: String,
    /// Le fichier source, jamais son proxy.
    pub(in crate::tools) source: PathBuf,
    /// Sa durée sondée, pour la progression.
    pub(in crate::tools) duration: Timecode,
}

impl Wanted {
    /// L'analyse que `clip` demande, s'il est stabilisé et que son média
    /// a une image dans `index`.
    pub(in crate::tools) fn of(clip: &Clip, index: &MediaIndex) -> Option<Self> {
        if !clip.stabilization.enabled {
            return None;
        }
        let entry = index.entry(clip.media)?;
        entry.info.video_height()?;
        let shakiness = clip.stabilization.shakiness.value();
        Some(Self {
            media: clip.media,
            shakiness,
            key: format!("{}-shake{shakiness}", entry.fingerprint),
            source: entry.path.clone(),
            duration: entry.info.duration,
        })
    }

    /// Son fichier dans le cache `dir`.
    pub(in crate::tools) fn file(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.{EXTENSION}", self.key))
    }

    /// Le fichier où l'analyse s'écrit avant d'être renommée.
    fn partial(&self, dir: &Path) -> PathBuf {
        dir.join(format!(".{}.partial.{EXTENSION}", self.key))
    }
}

/// Les analyses que les clips stabilisés de `timeline` demandent, par
/// clip.
pub(in crate::tools) fn wanted(
    timeline: &Timeline,
    index: &MediaIndex,
) -> BTreeMap<ClipId, Wanted> {
    timeline
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values())
        .filter_map(|clip| Wanted::of(clip, index).map(|wanted| (clip.id, wanted)))
        .collect()
}

/// `index`, qui nomme chaque analyse de `wanted` déjà écrite dans `dir`.
fn named<'a>(
    mut index: MediaIndex,
    wanted: impl IntoIterator<Item = &'a Wanted>,
    dir: &Path,
) -> MediaIndex {
    for wanted in wanted {
        let file = wanted.file(dir);
        // Un chemin qui ne s'écrit pas en UTF-8 ne peut pas entrer dans le
        // texte du graphe : le clip se rend alors non stabilisé.
        if let (true, Some(text)) = (file.is_file(), file.to_str()) {
            index = index.with_steadied((wanted.media, wanted.shakiness), text.to_owned());
        }
    }
    index
}
