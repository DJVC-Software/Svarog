//! De quel côté d'une coupe un fondu réclame son matériau.
//!
//! Le refus [`Error::TransitionWithoutHandle`](crate::Error::TransitionWithoutHandle)
//! disait combien de source manque, jamais où. Or les deux directions
//! appellent des gestes opposés — avancer le point d'entrée de l'entrant,
//! reculer le point de sortie du sortant —, et le monteur ne peut pas
//! choisir sans le savoir.

use std::fmt::{self, Display, Formatter};

/// Le côté de la coupe dont la poignée manque.
///
/// Le compilateur juge les deux et nomme la **queue** en premier
/// (`compile/transitions/handles.rs`) : c'est la direction qu'aucune
/// sonde de durée ne voit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// Le clip **entrant** n'a pas de source avant son point d'entrée :
    /// c'est ce point qu'il faut avancer dans le média.
    Head,
    /// Le clip **sortant** n'a pas de source après son point de sortie :
    /// c'est ce point qu'il faut reculer dans le média.
    Tail,
}

impl Display for Handle {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Head => "en tête de l'entrant",
            Self::Tail => "en queue du sortant",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_side_names_the_clip_whose_point_must_move() {
        assert_eq!(Handle::Head.to_string(), "en tête de l'entrant");
        assert_eq!(Handle::Tail.to_string(), "en queue du sortant");
    }
}
