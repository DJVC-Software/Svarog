//! La scène du contenu d'un bloc imbriqué (SV-526) : ce que la timeline
//! montre quand un double-clic ouvre le bloc.
//!
//! **Rien n'est redemandé au serveur.** La ligne du bloc au catalogue
//! porte son contenu (`nested.content`), relu avec le projet : la scène du
//! bloc en est tirée ici, comme celle du projet l'est de la ressource
//! (`current.rs`), avec le même catalogue et le même historique — un geste
//! dans le bloc est un pas de celui du projet.

use std::num::NonZeroU32;

use svarog_timeline::TimelineSettings;

use super::Scene;
use super::current::scene_of;
use super::facts::Facts;

/// La base de temps de la timeline de travail. Elle ne compte pas ici :
/// la scène garde les temps rationnels tels que le contenu les écrit, et
/// seules la cadence et la résolution du projet jugent une pose.
const BASE: NonZeroU32 = match NonZeroU32::new(48_000) {
    Some(base) => base,
    None => NonZeroU32::MIN,
};

impl Scene {
    /// La scène du contenu du bloc `media`, sur la cadence et au cadre du
    /// projet ; `None` si `media` n'est pas un bloc dont la lecture a
    /// rendu le contenu.
    #[must_use]
    pub fn inside(&self, media: &str) -> Option<Self> {
        let medium = self.facts.media.iter().find(|medium| medium.id == media)?;
        let nest = medium.content.as_ref()?;
        let frame = &self.facts.resolution;
        let frame = (frame.width, frame.height);
        let settings = TimelineSettings::new(BASE, self.facts.frame_rate, frame).ok()?;
        let timeline = nest.timeline(settings).ok()?;
        let facts = Facts {
            duration: timeline.duration(),
            ..self.facts.clone()
        };
        scene_of(&timeline, facts).ok()
    }
}
