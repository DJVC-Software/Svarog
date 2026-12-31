//! Les répliques que la fenêtre ne sait pas dessiner (SV-479) : la lecture
//! les demande au serveur, qui les incruste dans les morceaux qu'elles
//! touchent.
//!
//! **La fenêtre les juge, pas le modèle** : le plan des sous-titres et la
//! police sont au dessin (`overlay/caption.rs`), qui les rend ici à chaque
//! image. Un ensemble changé redemande la lecture, comme une scène
//! changée : les morceaux qu'elles touchent se refont, les autres non.

use super::Playback;
use crate::domain::Review;

/// Des répliques à incruster : la langue, et leurs rangs dans le fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// L'étiquette de la langue, telle que le serveur l'écrit.
    pub language: String,
    /// Les rangs, à partir de 0, dans l'ordre du fichier.
    pub cues: Vec<usize>,
}

impl Playback {
    /// Les répliques que la lecture demande d'incruster.
    #[must_use]
    pub const fn served(&self) -> Option<&Served> {
        self.served.as_ref()
    }
}

impl Review {
    /// Les répliques que la fenêtre ne dessine pas : la lecture se
    /// redemande si elles ont changé et qu'elle est en cours.
    pub fn serve(&mut self, served: Option<Served>) {
        if self.playback.served == served {
            return;
        }
        self.playback.served = served;
        self.playback.touched();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_served_cues_is_kept_and_only_a_change() {
        let mut review = Review::new();
        let served = Served {
            language: "fr".to_owned(),
            cues: vec![2],
        };
        review.serve(Some(served.clone()));
        assert_eq!(review.playback().served(), Some(&served));
        review.serve(None);
        assert_eq!(review.playback().served(), None);
    }
}
