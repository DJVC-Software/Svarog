//! Ce que les posts de l'utilisateur ont appris (SV-436) et qui juge un
//! conseil avant de publier (SV-439) : la durée et les sous-titres, les
//! deux facteurs du moteur que le projet porte aussi.
//!
//! **Un constat mesuré passe devant le consensus** : il dit ce qui est
//! allé avec plus de vues sur ces posts-là. Seuls les effets démêlés
//! retenus comptent (SV-458 : le modèle a tenu compte des autres facteurs,
//! cinq posts de chaque côté, au moins « probable »), tous réseaux ou d'un
//! réseau : un projet n'a pas de niche.

use super::engine::{Factor, Study};

/// Le facteur d'un constat qu'un conseil reprend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taught {
    /// La durée de la vidéo, par tranche (`traits::duration`).
    Duration,
    /// Des sous-titres ou non : « avec » ou « sans ».
    Subtitles,
}

/// Un constat retenu sur les posts de l'utilisateur.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lesson {
    /// Le réseau Buffer où il vaut ; tous quand `None`.
    pub network: Option<String>,
    pub factor: Taught,
    pub level: String,
    /// L'effet démêlé, en rapport de performance relative.
    pub effect: f64,
    /// Les posts qui ont le niveau, et ceux qui ne l'ont pas.
    pub with: usize,
    pub without: usize,
}

/// Les constats que la fenêtre de montage reçoit de Diffusion.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lessons(pub(crate) Vec<Lesson>);

/// Les constats de `study` qu'un conseil reprend, les plus forts
/// d'abord.
pub(crate) fn lessons(study: &Study) -> Lessons {
    let taught = |factor| match factor {
        Factor::Duration => Some(Taught::Duration),
        Factor::Subtitles => Some(Taught::Subtitles),
        _ => None,
    };
    Lessons(
        study
            .model
            .effects
            .iter()
            .filter(|finding| finding.scope.niche.is_none())
            .filter_map(|finding| {
                Some(Lesson {
                    network: finding.scope.network.clone(),
                    factor: taught(finding.found.factor)?,
                    level: finding.found.level.clone(),
                    effect: finding.ratio.effect,
                    with: finding.with,
                    without: finding.without,
                })
            })
            .collect(),
    )
}
