//! Les branches d'une piste s'enchaînent vers une seule : l'image vers
//! l'étiquette que l'appelant donne, le son vers une étiquette neuve que
//! le mélange reprend.
//!
//! ```text
//! [v6][v7][v12]concat=n=3:v=1:a=0[v13];
//! [v13]setpts=expr=if(N\,max(PTS\,PREV_OUTPTS+(1/25)/TB)\,PTS)[v1]
//! [a6][a7]concat=n=2:v=0:a=1[a8]
//! ```
//!
//! `concat` lit ses entrées dans l'ordre et les met bout à bout, en
//! décalant les instants de chacune de la durée de ce qui précède :
//! chaque branche commence à zéro (`setpts` ou `asetpts` du clip, source
//! `color` ou `anullsrc` du trou) et a la forme de la timeline. Un genre
//! à la fois — `v=1:a=0` ou `v=0:a=1` — : les deux sorties du graphe se
//! construisent séparément, la vidéo d'une seule piste et le son
//! d'autant de pistes qu'il y en a qui sonnent (`audio.rs`). Une seule
//! branche passe aussi par là : ffmpeg accepte `n=1`, et le graphe garde
//! une seule forme.
//!
//! L'étiquette de l'image est celle que l'appelant donne : la sortie
//! vidéo du graphe quand rien ne suit, une étiquette neuve quand des
//! sous-titres s'incrustent par-dessus (`subtitles.rs`).
//!
//! # La durée que `concat` ne sait pas calculer (SV-283)
//!
//! **`concat` n'avale rien.** `showinfo` derrière lui compte toujours
//! les trames que les branches émettent — six trous d'une trame en
//! donnent six, toutes à `pts 0`. Ce qu'il calcule mal, c'est de combien
//! avancer avant le segment suivant : la durée de la **dernière** trame
//! du segment, qu'aucune branche ne lui déclare et qu'il **estime** sur
//! la durée **moyenne** des trames du segment, `dernier_pts × n/(n−1)`.
//! Mesuré sur ffmpeg 9.0.1, une trame valant 40 000 µs :
//!
//! | segment                        | avance mesurée           |
//! |--------------------------------|--------------------------|
//! | 1 trame                        | **0**                    |
//! | 2 / 3 / 4 / 12 trames          | 80 000 … 480 000         |
//! | 12 trames décalées d'une trame | **523 636**, non 520 000 |
//!
//! La dernière ligne sépare la moyenne (`480 000 × 12/11`) de l'écart
//! entre les deux dernières trames (`480 000 + 40 000`) ; sur un segment
//! régulier les deux coïncident, et c'est pourquoi il faut la décaler
//! pour les distinguer. À `n = 1` la moyenne n'est pas définie et
//! l'avance vaut zéro : **la trame d'une pièce d'une trame est émise sur
//! l'instant de la pièce suivante**, et la suite que `concat` écrit est
//! trop courte d'une trame par pièce d'une trame.
//!
//! **Ce que ça coûtait.** La conversion à cadence constante, à
//! l'encodage, absorbe **une** trame de dérive et jette les suivantes :
//! `rendu = émises − max(0, d − 1)`, `d` comptant les pièces d'une trame
//! qui ne terminent pas leur suite. Vérifié sur vingt dispositions, sans
//! contre-exemple :
//!
//! | suite                | occupe | rendait |
//! |----------------------|--------|---------|
//! | six trous d'une trame| 6      | **2**   |
//! | `[1, 12] × 4`        | 52     | **49**  |
//! | `[1, 1, 12, 12]`     | 26     | **25**  |
//! | `[12, 1, 12, 1]`     | 26     | 26      |
//!
//! Ce n'était ni `color`, ni l'arrondi, ni l'épinglage (`pin.rs`) :
//! quatre **clips** d'une trame sans aucun trou rendaient 2 sur 4.
//!
//! **Le nœud.** [`Builder::regridded`] interdit à deux trames de la
//! suite de partager un créneau. Il ne déplace donc que ce que l'avance
//! manquante avait empilé — mesuré `pts` à `pts` sur des montages sans
//! pièce d'une trame, **aucune trame ne bouge** :
//!
//! | montage                      | trames | déplacées |
//! |------------------------------|--------|-----------|
//! | 25/1, 12 × 12 trames         | 144    | **0**     |
//! | 30000/1001, 40 × 2 trames    | 80     | **0**     |
//! | 30000/1001, 30 × 5 trames    | 150    | **0**     |
//! | 24000/1001, 30 × 4 trames    | 120    | **0**     |
//! | 30000/1001, fixture de SV-266| 50     | **0**     |
//!
//! Ce qui est à l'écran ne change pas : sur `[1, 12] × 4` en FFV1, le
//! rendu livré est **exactement** le rendu corrigé privé de trois trames
//! — 49 empreintes sur 49 retrouvées dans l'ordre, les quatre trames
//! noires identiques des deux côtés. Les trames perdues n'étaient pas
//! celles des pièces d'une trame, mais la **première de la pièce
//! suivante**.
//!
//! **L'invariant dont le nœud dépend** : une branche émet au moins une
//! trame. `capture.rs` le tient côté clip — une pièce qui ne capterait
//! aucune trame de source descend à celle qui la contient — et `gap.rs`
//! côté trou, `color=d=` rendant `ceil(D · R)` trames.
//!
//! **Rien côté son.** L'avance inter-segment du `concat` audio se
//! calcule sur un nombre d'échantillons, qu'un segment porte toujours :
//! mesuré, six silences d'une trame rendent 0,240000 s, exacts. Un nœud
//! jumeau y serait du code que rien ne mesure.

use svarog_timeline::FrameRate;

use crate::graph::{AudioLabel, FilterNode, Label, VideoLabel};

use super::Builder;

impl Builder<'_> {
    /// Écrit `out` avec `branches` bout à bout, dans cet ordre, reposées
    /// sur la grille de la timeline.
    pub(super) fn concat(&mut self, branches: Vec<VideoLabel>, out: VideoLabel) {
        let count = branches.len().to_string();
        let joined = self.labels.video();
        self.graph.nodes.push(FilterNode::new(
            "concat",
            [("n", count.as_str()), ("v", "1"), ("a", "0")],
            branches.into_iter().map(Label::from),
            [joined.into()],
        ));
        self.regridded(joined, out);
    }

    /// Repose `from` sur la grille : une trame qui percute la précédente
    /// part une trame plus loin, **et la suite de son segment la suit** ;
    /// un segment qui ne percute rien ne bouge pas.
    ///
    /// Le décalage se propage, la trame poussée devenant `PREV_OUTPTS`,
    /// et c'est ce qui recale un segment entier : mesuré `pts` à `pts`
    /// derrière le nœud sur `[trou 1, clip 12]`, le clip passe de
    /// 0…440000 à 40000…480000 — douze trames déplacées, non une ; sur
    /// `[trou 1, clip 12] × 4`, la dernière passe de 1880000 à 2040000.
    ///
    /// Le nœud vit ici, et non chez l'appelant, parce qu'il est
    /// inséparable du `concat` qu'il répare : la suite que `video.rs`
    /// replie ensuite par `xfade` doit déjà être sur la grille, sans
    /// quoi le fondu compte les trames empilées — mesuré sur le montage
    /// de `a_one_frame_piece_inside_a_faded_run_renders_every_frame`,
    /// **52** trames et 2,080000 s quand le nœud est posé à la sortie du
    /// graphe, pour les 50 trames et 2,000000 s qu'il occupe.
    ///
    /// Écrit derrière **tout** `concat` d'image, `n = 1` compris, où il
    /// est inerte : une branche arrive au pas d'une trame exactement
    /// (`fps` du clip, `color=…:r=R` du trou, `tpad` qui clone au même
    /// pas), et une suite d'une seule branche n'a aucune paire de trames
    /// à séparer. Mesuré, le gater derrière `branches.len() > 1` ne
    /// déplace aucun compte ni aucune durée rendue — des 376 épreuves de
    /// `svarog-render`, seules les deux qui lisent la **forme** du graphe
    /// bougent. Ce n'est donc pas un choix de justesse : le graphe garde
    /// une seule forme, pour la raison qui fait déjà écrire `concat n=1`
    /// plutôt que de le contourner, et l'invariant « la sortie de tout
    /// `concat` d'image est sur la grille » se garde sans exception.
    fn regridded(&mut self, from: VideoLabel, out: VideoLabel) {
        let frame = frame_in_tb(self.settings.frame_rate());
        self.graph.nodes.push(FilterNode::new(
            "setpts",
            [("expr", format!("if(N,max(PTS,PREV_OUTPTS+{frame}),PTS)"))],
            [from.into()],
            [out.into()],
        ));
    }

    /// Enchaîne `branches` bout à bout, dans cet ordre, et rend
    /// l'étiquette neuve qui porte la piste entière.
    pub(super) fn concat_audio(&mut self, branches: Vec<AudioLabel>) -> AudioLabel {
        let count = branches.len().to_string();
        let out = self.labels.audio();
        self.graph.nodes.push(FilterNode::new(
            "concat",
            [("n", count.as_str()), ("v", "0"), ("a", "1")],
            branches.into_iter().map(Label::from),
            [out.into()],
        ));
        out
    }
}

/// L'écart d'une trame de `rate` dans la base de temps du lien : une
/// durée en secondes que `setpts` divise par `TB`.
///
/// Divisée, et non convertie une fois pour toutes : la base de temps
/// d'un lien de graphe n'est pas celle de la timeline, et `TB` est la
/// seule forme qui tienne à une cadence fractionnaire — mesuré, une
/// trame écrite en dur `1/25` sur une timeline à 30000/1001 rend le bon
/// compte mais 0,233567 s pour 0,200200.
fn frame_in_tb(rate: FrameRate) -> String {
    format!("({}/{})/TB", rate.den(), rate.num())
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{FrameRate, fixtures};

    use crate::compile::compile;
    use crate::compile::tests::media::sounding_for;
    use crate::compile::tests::{Files, lines};
    use crate::graph::FilterGraph;

    use super::frame_in_tb;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Pour chaque `concat` du graphe : le genre qu'il porte, et les
    /// noms des nœuds qui lisent ce qu'il écrit.
    ///
    /// Les lecteurs, et non le nœud suivant : une piste qui sonne écrit
    /// ses branches **après** son `concat`, et l'ordre d'écriture ne dit
    /// donc rien du chaînage.
    fn readers_of_each_concat(graph: &FilterGraph) -> Vec<(String, Vec<String>)> {
        let mut seen = Vec::new();
        for node in graph.nodes.iter().filter(|node| node.name == "concat") {
            let kind = node
                .args
                .iter()
                .find(|(key, _)| key == "v")
                .map_or_else(String::new, |(_, value)| format!("v={value}"));
            let readers = graph
                .nodes
                .iter()
                .filter(|other| other.inputs.iter().any(|from| node.outputs.contains(from)))
                .map(|other| other.name.clone())
                .collect();
            seen.push((kind, readers));
        }
        seen
    }

    /// L'écart est écrit à la main, jamais rebâti depuis la cadence : un
    /// vérificateur qui partage la formule du code ne garde rien.
    /// `den/num` et non `num/den` — une trame de 25 i/s dure `1/25` s.
    #[test]
    fn a_frame_is_written_as_its_duration_over_the_link_time_base() {
        assert_eq!(frame_in_tb(FrameRate::FPS_25), "(1/25)/TB");
        assert_eq!(frame_in_tb(FrameRate::FPS_29_97), "(1001/30000)/TB");
    }

    /// La suite d'une timeline à 25 i/s porte l'expression littérale que
    /// la mesure de l'en-tête a validée sur ffmpeg 9.0.1, échappement du
    /// graphe compris.
    #[test]
    fn the_run_of_a_twenty_five_frame_timeline_carries_the_measured_expression() -> TestResult {
        let timeline = fixtures::simple_cut()?;
        let files = Files::of(&timeline)?;
        let graph = compile(&timeline, files.assets(), None, None)?;
        graph.validate()?;
        let text = lines(&graph);
        assert!(
            text.contains(r"setpts=expr=if(N\,max(PTS\,PREV_OUTPTS+(1/25)/TB)\,PTS)"),
            "{text}"
        );
        Ok(())
    }

    /// Le nœud suit chaque `concat` d'image, y compris quand un fondu en
    /// fait deux, et **aucun** `concat` de son : l'avance audio se
    /// calcule sur des échantillons, elle est déjà exacte.
    ///
    /// Les médias **sonnent**, et il le faut : muets, aucune piste ne
    /// sonne, le graphe n'a aucun `concat` audio et la seconde moitié de
    /// l'assertion ne mesurerait rien.
    #[test]
    fn every_video_concat_is_regridded_and_no_audio_one_is() -> TestResult {
        for build in [
            fixtures::simple_cut,
            fixtures::with_transition,
            fixtures::multitrack,
        ] {
            let timeline = build()?;
            let files = Files::on(sounding_for(&timeline)?);
            let graph = compile(&timeline, files.assets(), None, None)?;
            graph.validate()?;
            let seen = readers_of_each_concat(&graph);
            let sounds = seen.iter().any(|(kind, _)| kind == "v=0");
            assert!(sounds, "aucun concat de son à mesurer : {seen:?}");
            for (kind, readers) in &seen {
                if kind == "v=1" {
                    assert_eq!(readers, &["setpts"], "{seen:?}");
                } else {
                    // `asetpts` autant que `setpts` : un jumeau côté son
                    // serait du code que rien ne mesure.
                    let grid = readers.iter().any(|name| name.ends_with("setpts"));
                    assert!(!grid, "{seen:?}");
                }
            }
        }
        Ok(())
    }
}
