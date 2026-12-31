//! Épingler une branche d'image à son nombre de trames (SV-266).
//!
//! ```text
//! [v7]tpad=stop_mode=clone:stop_duration=D[v8];[v8]trim=end_frame=N[v9]
//! ```
//!
//! **Pourquoi, et ce que ça répare.** Caler les bornes de segment sur la
//! trame ne suffit pas : `fps` rééchantillonne la branche depuis la grille
//! de la **source**, et une source d'une autre cadence rend un compte de
//! trames faux même sur une timeline irréprochable. Mesuré sur ffmpeg
//! 9.0.1, une pièce de 0,48 s — douze trames à 25 i/s, borne à borne sur
//! la grille — lue à huit débuts de source différents :
//!
//! | source        | `fps` seul | `fps` + `trim` | + `tpad` |
//! |---------------|-----------|-----------------|----------|
//! | 25 i/s        | 12        | 12              | 12       |
//! | 30 i/s        | 12 ou 13  | 12              | 12       |
//! | 30000/1001    | 12 ou 13  | 12              | 12       |
//! | 12 i/s        | 10 ou 13  | 10 ou 12        | 12       |
//!
//! `trim=end_frame` coupe ce qui dépasse ; `tpad` remplit ce qui manque,
//! en **clonant** la dernière trame — une source deux fois moins dense que
//! la timeline n'en a pas assez à donner. Les deux, dans cet ordre. Un
//! troisième nœud, `setpts=PTS-STARTPTS`, ne change rien de mesurable :
//! il n'est pas écrit.
//!
//! **Le tableau ci-dessus ne vaut que pour une branche non vide**, et
//! c'est une condition, non une évidence : ses pièces font douze trames
//! de timeline et captent donc toujours au moins une trame de source. Une
//! pièce plus courte qu'une trame de **source** peut n'en capter aucune,
//! et `tpad` ne clone alors rien — mesuré, une pièce de deux trames à
//! 25 i/s lue entre deux trames d'une source à 12 i/s rend **zéro**
//! trame, avant comme après ces deux nœuds. C'est `capture.rs` qui
//! garantit l'entrée, en descendant le début de lecture à la trame de
//! source qui le contient ; sans lui, l'épinglage épinglerait du vide.
//!
//! **Ce qui n'est pas épinglé.** Ni le noir d'un trou (`gap.rs`), dont
//! `color=d=` rend déjà `ceil(D · R)` trames — exact **par branche**,
//! ce qui ne suffisait pas pour la suite : une branche d'une seule trame
//! ne donnait à `concat` aucune durée de trame à estimer, et la suite
//! sortait trop courte (SV-283, `concat.rs`) ; ni le
//! son, mesuré exact sur les quatre grilles de source, aligné ou non — sur
//! huit `concat` à 30000/1001 son écart résiduel est de 42 µs, trois
//! ordres de grandeur sous la trame. L'écart entre la durée de l'image et
//! celle du son était **entièrement** un défaut d'image.
//!
//! **Sur une timeline dont les bornes tombent sur la trame, la pièce
//! qu'une poignée de fondu élargit est épinglée comme les autres**, et
//! ce n'était pas le cas avant SV-284. L'emprise `[C − D/2, C + D/2)` du
//! domaine ne tombe sur la trame que pour un `D/2` entier en trames ;
//! sinon la pièce élargie ne valait **aucun** compte entier et sortait
//! par la branche `Ok(None)` de [`frames`]. C'était la seule exception
//! de l'épinglage, et elle coûtait exactement ce que ce module répare
//! ailleurs — un compte faux sur une source d'une autre cadence :
//! mesuré, `D = 1 s` rendait **126** trames pour 125 sur une source à
//! 12, 30 ou 30000/1001 i/s. La table est dans
//! `compile/transitions/grid.rs`, qui cale l'emprise **rendue** sur la
//! plus petite fenêtre de trames qui la contient.
//!
//! **La condition de tête n'est pas une précaution de style.** Le calage
//! pose sur la grille les deux bornes de l'**emprise**, non les deux
//! bornes de la **pièce** : une pièce élargie tient une borne du fondu
//! et l'autre de son clip. Sur une timeline relue d'un fichier antérieur
//! à SV-266 — le seul état que [`frames`] dit encore non épinglé — la
//! borne du clip reste hors trame, et la pièce ressort par `Ok(None)`
//! avec fondu comme sans : `a_legacy_bound_leaves_its_fade_piece_unpinned`
//! le tient. C'est **SV-286** qui ferme cet état-là, et lui seul.
//!
//! Ce n'est donc pas [`frames`] qui a changé : la branche `Ok(None)`
//! reste pour la relecture permissive ci-dessous, et un fondu ne
//! l'atteint plus que par elle.
//!
//! **Et l'épinglage par arrondi était le mauvais geste, dans les deux
//! sens.** Mesuré sur ffmpeg 9.0.1, sur la timeline de
//! `tests/transitions.rs` — 5 s, coupe à 2 s, 125 trames attendues —,
//! [`frames`] rendant le compte arrondi au lieu de `None` :
//!
//! | `D`    | pièces          | arrondi haut        | arrondi bas        |
//! |--------|-----------------|---------------------|--------------------|
//! | 1/25 s | 50,5 et 75,5    | **126**, 5,040000 s | **76**, 3,040000 s |
//! | 3/25 s | 51,5 et 76,5    | **126**, 5,040000 s | 125, 5,000000 s    |
//! | 1/4 s  | 53,125 / 78,125 | **126**, 5,040000 s | 125, 5,000000 s    |
//! | 1/2 s  | 56,25 et 81,25  | **126**, 5,040000 s | 125, 5,000000 s    |
//! | 1 s    | 62,5 et 87,5    | **126**, 5,040000 s | 125, 5,000000 s    |
//! | 3/2 s  | 68,75 et 93,75  | **126**, 5,040000 s | 125, 5,000000 s    |
//!
//! Les six lignes sont identiques sur une source à **12 i/s**. Vers le
//! haut, l'arrondi coûte une trame partout, jusque là où le rendu livré
//! était juste. Vers le bas il répare cinq lignes sur six et **détruit
//! la sixième** : à `D = 1/25` s — la plus courte durée que la garde de
//! trame admette —, les deux pièces tombent à 50 et 75 trames,
//! `trim=end_frame` coupe ce que la poignée venait d'ajouter, et le
//! montage rend **76 trames pour 125**. Un épinglage qui casse la durée
//! minimale légale n'en est pas un. C'est pourquoi SV-284 élargit
//! l'emprise au lieu d'arrondir la pièce : le calage n'invente aucun
//! compte, il porte la pièce jusqu'à ce qu'elle en ait un.

use svarog_timeline::{Clip, Error as TimelineError, FrameRate, GridError, TimeRange, Timecode};

use crate::domain::Error;
use crate::graph::VideoLabel;

use super::fade::Part;
use super::time::seconds;
use super::{Builder, overflow};

impl Builder<'_> {
    /// La branche `played` de `clip` posée dans le cadre depuis `origin`
    /// dans le clip, filmée, puis épinglée à la durée de `part`.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si la durée de la pièce déborde.
    pub(super) fn framed_branch(
        &mut self,
        played: VideoLabel,
        clip: &Clip,
        (part, origin): (Part, Timecode),
    ) -> Result<VideoLabel, Error> {
        let fitted = self.fit(played, clip, origin);
        // La caméra filme le cadre composé (SV-431, `camera.rs`).
        let branch = TimeRange::new(origin, part.duration()?).map_err(overflow)?;
        let fitted = self.filmed(fitted, clip, branch);
        // La branche vaut alors un nombre entier de trames de la source,
        // qui n'est pas celui de la timeline dès que les deux cadences
        // diffèrent : `pin.rs` l'épingle, et dit ce que ça répare.
        self.pinned(fitted, part.duration()?)
    }

    /// `label` épinglé au nombre de trames que `duration` occupe, quand
    /// elle en occupe un nombre entier ; `label` tel quel sinon.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si le compte de trames ou la durée écrite
    /// sort de l'étendue de [`Timecode`].
    pub(super) fn pinned(
        &mut self,
        label: VideoLabel,
        duration: Timecode,
    ) -> Result<VideoLabel, Error> {
        let Some(count) = frames(duration, self.settings.frame_rate())? else {
            return Ok(label);
        };
        let padded = self.video_node(
            "tpad",
            [
                ("stop_mode", "clone".to_owned()),
                ("stop_duration", seconds(duration)?),
            ],
            label,
        );
        Ok(self.video_node("trim", [("end_frame", count.to_string())], padded))
    }
}

/// Le nombre entier de trames que `duration` occupe, s'il y en a un.
///
/// Depuis SV-266, toute borne posée par une **opération gardée** tombe
/// sur la trame : une pièce en vaut un nombre entier, et c'est ce nombre
/// que le graphe écrit. **Un seul** état y échappe encore, et ce n'est
/// pas un cas de bord : **toute timeline relue d'un fichier écrit avant
/// SV-266**, que le domaine n'a jamais gardée et qu'il continue
/// d'accepter à l'identique (`timeline/frames.rs`). Ses pièces passent
/// par la branche `Ok(None)`, sans épinglage, et le rendu y garde le
/// défaut que SV-266 ferme ailleurs
/// (`render/tests/frames/legacy.rs`, `a_project_written_before_the_rule_still_renders_fifty_six_frames`) ;
/// **SV-286** en programme la fermeture.
///
/// La pièce qu'une poignée de fondu élargissait en était le second, et
/// **SV-284 l'a retiré sur une timeline gardée** : l'emprise rendue est
/// calée sur la trame avant d'arriver ici (`transitions/grid.rs`), et la
/// pièce tient alors ses deux bornes de la grille — celle du fondu par
/// le calage, celle du clip par la règle de SV-266. Aucun fondu d'une
/// telle timeline n'atteint plus `Ok(None)`.
///
/// **L'état hérité emporte aussi ses fondus**, et c'est le même état,
/// non un troisième : le calage ne touche que l'emprise, si bien qu'une
/// pièce qui tient du clip une borne hors trame ressort ici sans compte,
/// fondu ou pas. Calculé sur la géométrie de `render/tests/frames/legacy.rs`
/// et tenu par `a_legacy_bound_leaves_its_fade_piece_unpinned` :
/// `D = 1/2` s à 25 i/s sur une coupe en 2 s, un entrant qui finit en
/// 4,99 s — emprise calée `[1,72 ; 2,28)`, tête de `7/25` s, pièce
/// `[1,72 ; 4,99)` de 3,27 s, soit **81,75 trames**. **SV-286** ferme
/// les deux d'un coup.
pub(in crate::compile) fn frames(
    duration: Timecode,
    rate: FrameRate,
) -> Result<Option<i64>, Error> {
    match duration.frames_at(rate) {
        Ok(count) => Ok(Some(count)),
        Err(TimelineError::Grid(GridError::Precision { .. })) => Ok(None),
        Err(other) => Err(overflow(other)),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Timeline, Unvalidated, fixtures};

    use crate::compile::compile;
    use crate::compile::tests::{Files, lines};

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Les noms des nœuds de `timeline` compilée, jusqu'au premier
    /// `concat` : la forme des deux branches de clip, dans l'ordre.
    fn branch_names(timeline: &Timeline) -> Result<Vec<String>, Box<dyn StdError>> {
        let files = Files::of(timeline)?;
        let graph = compile(timeline, files.assets(), None, None)?;
        graph.validate()?;
        let names = graph
            .nodes
            .iter()
            .map(|node| node.name.clone())
            .take_while(|name| name != "concat")
            .collect();
        Ok(names)
    }

    /// Les noms des nœuds d'une branche de clip, dans l'ordre : c'est la
    /// forme que la mesure de l'en-tête a validée, et elle tombe si l'un
    /// des deux nœuds d'épinglage part.
    ///
    /// **Les deux fixtures, et la seconde est celle qui parle** : le
    /// fondu d'une demi-seconde de `with_transition` élargit ses deux
    /// pièces de 6,25 trames, et elles valaient donc 56,25 et 81,25
    /// trames — aucun compte entier, aucun épinglage. Avant SV-284, la
    /// même lecture sur `with_transition` rendait `["trim", "setpts",
    /// "scale", "pad", "fps"]` : cinq nœuds, sans `tpad` ni `trim` de
    /// queue. C'est ici que se lit que l'exception est partie.
    #[test]
    fn a_clip_branch_ends_on_tpad_then_trim() -> TestResult {
        for build in [fixtures::simple_cut, fixtures::with_transition] {
            let timeline = build()?;
            assert_eq!(
                branch_names(&timeline)?,
                [
                    "trim", "setpts", "scale", "pad", "fps", "tpad", "trim", "trim", "setpts",
                    "scale", "pad", "fps", "tpad", "trim",
                ],
                "{}",
                lines(&compile(
                    &timeline,
                    Files::of(&timeline)?.assets(),
                    None,
                    None
                )?)
            );
        }
        Ok(())
    }

    /// Le calage de SV-284 ne rend pas l'épinglage universel : il pose
    /// sur la grille les deux bornes de l'**emprise**, et une pièce
    /// élargie tient son autre borne de son **clip**.
    ///
    /// `with_transition` relue sans ses règles, l'entrant raccourci de
    /// 3 s à 2,99 s : la coupe reste en 2 s et le fondu garde son
    /// emprise calée `[1,72 ; 2,28)`, mais la pièce entrante devient
    /// `[1,72 ; 4,99)` — 3,27 s, soit 81,75 trames. Elle sort par
    /// `Ok(None)`, et sa branche perd `tpad` et le `trim` de queue,
    /// quand celle du sortant — `[0 ; 2,28)`, 57 trames — les garde.
    ///
    /// C'est l'état que `frames` nomme et que **SV-286** ferme ; ce test
    /// est ce qui empêche d'écrire une seconde fois qu'aucun fondu
    /// n'atteint plus `Ok(None)`.
    #[test]
    fn a_legacy_bound_leaves_its_fade_piece_unpinned() -> TestResult {
        let written = serde_json::to_string(&fixtures::with_transition()?)?;
        let broken = written.replace(
            r#""start":"1/1","duration":"3/1""#,
            r#""start":"1/1","duration":"299/100""#,
        );
        assert_ne!(broken, written, "le clip entrant n'a pas été trouvé");
        let timeline = Timeline::try_from(serde_json::from_str::<Unvalidated>(&broken)?)?;
        assert!(
            !timeline.validate().is_empty(),
            "la relecture rapporte la borne hors trame sans la corriger"
        );
        assert_eq!(
            branch_names(&timeline)?,
            [
                "trim", "setpts", "scale", "pad", "fps", "tpad", "trim", "trim", "setpts", "scale",
                "pad", "fps",
            ],
            "{}",
            lines(&compile(
                &timeline,
                Files::of(&timeline)?.assets(),
                None,
                None
            )?)
        );
        Ok(())
    }
}
