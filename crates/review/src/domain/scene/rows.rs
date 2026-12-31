//! L'ordre où la fenêtre montre les pistes (SV-442) : celui de l'image,
//! la piste qui passe devant en haut, comme le demande le guide
//! (`docs/design/README.md` § Disposition).
//!
//! **Un ordre d'affichage, pas celui du serveur.** Le fichier et le
//! serveur empilent les pistes du fond vers le haut, la première au fond
//! ([`Scene::lanes`]) ; la fenêtre les montre de haut en bas : les pistes
//! vidéo de la plus haute à la plus basse, puis les titres de la même
//! façon — le calque d'une piste haute recouvre celui d'une basse
//! (`render/compile/text/stack.rs`) —, puis les sous-titres et le son
//! dans l'ordre du fichier.
//!
//! **Tout ce qui se lit par rangée passe par ici** : le dessin des
//! rangées, la piste sous le pointeur, la sélection au cadre, la piste où
//! descend une sélection glissée, la piste ajoutée qu'on révèle. Deux
//! ordres dans la même fenêtre viseraient, sous le pointeur, une autre
//! piste que celle dessinée.

use svarog_timeline::TrackKind;

use super::Scene;
use super::item::Lane;

impl Scene {
    /// Les pistes de haut en bas, telles que la fenêtre les montre.
    #[must_use]
    pub fn rows(&self) -> Vec<&Lane> {
        stacked(self.lanes())
    }
}

/// `lanes`, en ordre d'empilement du serveur, rangées de haut en bas.
fn stacked(lanes: &[Lane]) -> Vec<&Lane> {
    let of = |kind: TrackKind| lanes.iter().filter(move |lane| lane.kind == kind);
    of(TrackKind::Video)
        .rev()
        .chain(of(TrackKind::Text).rev())
        .chain(of(TrackKind::Subtitle))
        .chain(of(TrackKind::Audio))
        .collect()
}

#[cfg(test)]
mod tests {
    use svarog_timeline::TrackKind;

    use super::stacked;
    use crate::domain::scene::item::{Lane, TrackId};
    use crate::domain::scene::row::Row;

    /// Une piste vide de nature `kind`, nommée `name`.
    fn lane(kind: TrackKind, name: &str) -> Lane {
        Lane {
            track_id: TrackId(name.to_owned()),
            kind,
            name: name.to_owned(),
            muted: false,
            locked: false,
            volume: 100,
            solo: false,
            pan: 0,
            duck: None,
            guide: false,
            clips: Row::new(Vec::new()),
            layers: Row::new(Vec::new()),
            fades: Row::new(Vec::new()),
        }
    }

    /// Les noms des rangées de `lanes`, de haut en bas.
    fn names(lanes: &[Lane]) -> Vec<&str> {
        stacked(lanes)
            .iter()
            .map(|lane| lane.name.as_str())
            .collect()
    }

    /// La capture d'avant SV-442 : V1, la voix, les titres, puis V2 et V3
    /// ajoutées sous tout ; montrées V3, V2, V1, les titres, la voix.
    ///
    /// La mutation qu'elle tue : les pistes vidéo dans l'ordre du fichier,
    /// V1 en haut sous V2 qui la couvre.
    #[test]
    fn the_highest_video_track_is_shown_first_then_titles_then_sound() {
        let lanes = [
            lane(TrackKind::Video, "V1"),
            lane(TrackKind::Audio, "Voix"),
            lane(TrackKind::Text, "Titres"),
            lane(TrackKind::Video, "V2"),
            lane(TrackKind::Video, "V3"),
        ];
        assert_eq!(names(&lanes), ["V3", "V2", "V1", "Titres", "Voix"]);
    }

    /// Deux pistes de titres s'empilent comme les vidéo ; deux pistes son
    /// et les sous-titres gardent l'ordre du fichier, les sous-titres
    /// d'abord.
    #[test]
    fn titles_stack_like_pictures_and_sound_keeps_the_file_order() {
        let lanes = [
            lane(TrackKind::Audio, "A1"),
            lane(TrackKind::Text, "T1"),
            lane(TrackKind::Audio, "A2"),
            lane(TrackKind::Subtitle, "S1"),
            lane(TrackKind::Text, "T2"),
        ];
        assert_eq!(names(&lanes), ["T2", "T1", "S1", "A1", "A2"]);
    }
}
