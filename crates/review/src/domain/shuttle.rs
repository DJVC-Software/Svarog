//! Le sens et la vitesse d'une lecture (SV-481), comme J, K et L les
//! mènent dans tous les monteurs : L lit en avant, et chaque L de plus
//! double la vitesse jusqu'à ×8 ; J fait de même en arrière ; une touche
//! du sens contraire repart à ×1 dans son sens.
//!
//! **Une valeur, pas un état** : la fenêtre la garde et la donne au
//! lecteur à chaque lancement ; changer de vitesse relance la lecture là
//! où elle en est (`window/deck.rs`).

/// La vitesse la plus haute, en avant comme en arrière.
const TOP: u8 = 8;

/// Le sens et la vitesse d'une lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shuttle {
    backward: bool,
    speed: u8,
}

impl Shuttle {
    /// La lecture ordinaire : en avant, à ×1.
    pub const FORWARD: Self = Self::toward(false);

    /// La lecture à ×1, en arrière si `backward`.
    #[must_use]
    pub const fn toward(backward: bool) -> Self {
        Self { backward, speed: 1 }
    }

    /// La touche du sens `backward` pressée pendant une lecture à cette
    /// vitesse : deux fois plus vite dans le même sens, ×8 au plus ; ×1
    /// dans le sens contraire.
    #[must_use]
    pub const fn faster(self, backward: bool) -> Self {
        if self.backward != backward {
            return Self::toward(backward);
        }
        let doubled = self.speed.saturating_mul(2);
        Self {
            backward,
            speed: if doubled > TOP { TOP } else { doubled },
        }
    }

    /// La lecture va-t-elle en arrière ?
    #[must_use]
    pub const fn backward(self) -> bool {
        self.backward
    }

    /// Combien d'instants du montage passent par instant lu : 1, 2, 4 ou 8.
    #[must_use]
    pub const fn speed(self) -> u8 {
        self.speed
    }

    /// Ce que le moniteur en dit : « ×2 », « arrière ×4 ».
    #[must_use]
    pub fn label(self) -> String {
        if self.backward {
            format!("arrière ×{}", self.speed)
        } else {
            format!("×{}", self.speed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Shuttle;

    /// Tue : L qui ne double pas, un plafond oublié ou mal placé.
    #[test]
    fn each_press_in_the_same_direction_doubles_up_to_eight() {
        let mut shuttle = Shuttle::FORWARD;
        let mut speeds = Vec::new();
        for _ in 0..4 {
            shuttle = shuttle.faster(false);
            speeds.push(shuttle.speed());
        }
        assert_eq!(speeds, [2, 4, 8, 8]);
        assert!(!shuttle.backward());
    }

    /// Tue : J pendant une lecture en avant qui l'accélère au lieu de
    /// repartir à ×1 en arrière, et l'inverse.
    #[test]
    fn the_other_direction_starts_again_at_one() {
        let fast = Shuttle::FORWARD.faster(false).faster(false);
        let back = fast.faster(true);
        assert_eq!(back, Shuttle::toward(true));
        assert_eq!(back.faster(true).speed(), 2);
        assert_eq!(back.faster(false), Shuttle::FORWARD);
    }

    /// Tue : le sens oublié dans ce que le moniteur dit.
    #[test]
    fn the_label_says_the_speed_and_a_backward_reading() {
        assert_eq!(Shuttle::FORWARD.faster(false).label(), "×2");
        assert_eq!(Shuttle::toward(true).faster(true).label(), "arrière ×2");
    }
}
