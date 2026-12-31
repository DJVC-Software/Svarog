//! Les courbes de rétention que la fenêtre de montage superpose à la
//! timeline (SV-464) : celles des posts publiés depuis Svarog, reliés à
//! leur projet (SV-435), avec leurs décrochages. Diffusion les tient à
//! jour ; la fenêtre garde celles de son projet.

use std::path::{Path, PathBuf};

use svarog_timeline::MomentKind;

use super::archive::Archive;
use super::engine::drops::hazard::{Spike, spikes};
use crate::buffer::Account;

/// La courbe d'un post et ses décrochages.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Overlay {
    /// Le `.svarog` de la vidéo publiée.
    pub project: PathBuf,
    /// Le réseau du post, nommé pour l'écran, et son instant de
    /// publication.
    pub network: String,
    pub at: i64,
    /// La part restée à chaque seconde, depuis 0.
    pub curve: Vec<f64>,
    pub spikes: Vec<Spike>,
}

/// Les courbes que la fenêtre de montage reçoit de Diffusion, le post le
/// plus récent d'abord.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curves(pub(crate) Vec<Overlay>);

impl Curves {
    /// Les courbes des posts du projet `project`.
    pub(crate) fn of(&self, project: &Path) -> Vec<Overlay> {
        (self.0.iter())
            .filter(|overlay| overlay.project == project)
            .cloned()
            .collect()
    }
}

/// Les courbes des posts de `archive` reliés à leur projet, sur les
/// comptes `accounts`.
pub(crate) fn curves(archive: &Archive, accounts: &[Account]) -> Curves {
    let mut overlays: Vec<Overlay> = (archive.entries.iter())
        .filter_map(|entry| {
            let curve = archive.curves.get(&entry.key)?;
            let video = archive.video_of(&entry.key)?;
            let network = (accounts.iter())
                .find(|account| account.id == entry.post.account)
                .map(|account| account.network.clone())
                .unwrap_or_default();
            Some(Overlay {
                project: video.project.clone(),
                network,
                at: entry.post.at,
                curve: curve.clone(),
                spikes: spikes(curve, &video.moments),
            })
        })
        .collect();
    overlays.sort_by_key(|overlay| std::cmp::Reverse(overlay.at));
    Curves(overlays)
}

/// Un geste du montage, tel que les phrases le disent.
pub(crate) const fn gesture(kind: MomentKind) -> &'static str {
    match kind {
        MomentKind::Cut => "une coupe",
        MomentKind::Text => "un titre",
        MomentKind::Music => "un changement de musique",
        MomentKind::Silence => "un silence",
    }
}

/// Un instant de la vidéo, « 0:07 ».
pub(crate) fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).round();
    // Une vidéo tient en quelques heures : la conversion ne perd rien.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "un instant positif, arrondi, de quelques heures au plus"
    )]
    let whole = whole as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}
