//! Le bloc ouvert dans la fenêtre (SV-551) : la lecture et le moniteur
//! demandent au serveur son contenu (`preview {block}`) à la place de la
//! timeline du projet.
//!
//! **Changer de timeline arrête la lecture** : ses morceaux, sa durée et
//! son temps sont ceux de l'autre. Une réponse encore en vol est alors
//! jetée à son arrivée, comme après Espace.

use super::Playback;
use crate::domain::Review;

impl Playback {
    /// Le bloc dont la lecture et le moniteur montrent le contenu ; `None`
    /// pour le projet.
    #[must_use]
    pub fn block(&self) -> Option<&str> {
        self.block.as_deref()
    }
}

impl Review {
    /// `block`, le média du bloc ouvert dans la timeline, ou `None` pour
    /// le projet : la lecture en cours s'arrête s'il change.
    pub fn look_inside(&mut self, block: Option<&str>) {
        if self.playback.block.as_deref() == block {
            return;
        }
        self.playback.block = block.map(str::to_owned);
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use svarog_timeline::Timecode;

    use crate::domain::tests::attached;
    use crate::domain::{Call, Reading};

    /// LE CRITÈRE : bloc ouvert, l'image et la lecture demandent son
    /// contenu.
    #[test]
    fn an_open_block_is_asked_for_by_the_frame_and_the_play() -> Result<(), Box<dyn Error>> {
        let mut review = attached()?;
        review.look_inside(Some("4"));
        let block = Some("4".to_owned());
        let started = review.toggle(Timecode::ZERO);
        assert_eq!(
            started,
            Some(Call::Play(Timecode::ZERO, None, block.clone()))
        );
        let frame = review.frame(Timecode::ZERO);
        assert_eq!(frame, Some(Call::Frame(Timecode::ZERO, block)));
        Ok(())
    }

    /// LE CRITÈRE : ouvrir un bloc arrête la lecture du projet ; le
    /// refermer rend la lecture au projet.
    #[test]
    fn opening_a_block_stops_the_play_and_closing_it_asks_the_project_again()
    -> Result<(), Box<dyn Error>> {
        let mut review = attached()?;
        assert!(review.toggle(Timecode::ZERO).is_some());
        review.look_inside(Some("4"));
        assert_eq!(review.playback().reading(), &Reading::Stopped);
        review.look_inside(None);
        assert_eq!(review.playback().block(), None);
        Ok(())
    }
}
