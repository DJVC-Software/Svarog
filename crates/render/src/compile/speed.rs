//! La vitesse d'un clip : le temps de piste ramené dans la source, et ce
//! qui rejoue cette source plus vite ou plus lentement — `setpts` pour
//! l'image, une chaîne d'`atempo` pour le son.
//!
//! ```text
//! [v3]setpts=expr=PTS*2/3[v4]
//! [a3]atempo=tempo=1/2[a4];[a4]atempo=tempo=1/2[a5]
//! ```
//!
//! La vitesse est un rationnel exact ([`Ratio`], ADR 0003) : à `2`, une
//! seconde de piste consomme deux secondes de source ; à `1/2`, une
//! demi-seconde. Elle ne devient du texte qu'ici, et sous la forme que
//! ffmpeg lit : l'option `expr` de `setpts` est une expression, où
//! l'inverse de la vitesse s'écrit en fraction — `PTS*den/num` —, exact
//! et sans décimale, comme la cadence de `time.rs`. À vitesse 1 il n'y a
//! pas de nœud : le graphe de SV-072 ne bouge pas.
//!
//! `setpts` laisse au flux une cadence qui n'est plus celle de la source ;
//! c'est le `fps` de `clip.rs`, posé après, qui la ramène à celle de la
//! timeline. Sans lui, deux trames voisines finissent par tomber sur le
//! même instant et ffmpeg le dit à chacune (« non monotonically
//! increasing dts », vu sur ffmpeg 9).
//!
//! **Bornes.** Le MVP joue de `1/4` à `4`, bornes comprises, et refuse le
//! reste ([`Error::SpeedOutOfRange`]) ; ce qui borne est l'audio, pas la
//! vidéo. `atempo` prend un `tempo` de `0,5` à `100` — mesuré sur ffmpeg
//! 9.0.1, qui refuse `atempo=1/4` par « Value 0.250000 for parameter
//! 'tempo' out of range [0.5 - 100] » —, si bien qu'en dessous de `1/2`
//! il faut composer : un premier étage à `1/2` ramène le reste au-dessus
//! de la borne, puisque la vitesse ne descend pas sous `1/4`.
//! `atempo=1/2,atempo=1/2` divise par quatre ; deux étages tiennent donc
//! l'intervalle entier.
//!
//! **Ce qu'`atempo` rend.** Le son ressort quelques millisecondes plus
//! court que la durée exacte — mesuré sur ffmpeg 9.0.1 : 3,984 s pour
//! 4 s attendues à un étage, 3,940 s à deux. L'image, elle, est à la
//! trame près ; c'est la durée de l'image qui fait celle du rendu, et la
//! dérive reste sous la trame de 25 i/s à un étage. Rallonger le son
//! d'un `apad` demanderait de le tailler après, ce qu'aucun ticket ne
//! demande.

use svarog_timeline::{Ratio, Timecode};

use crate::domain::Error;

/// Le plus grand écart à la vitesse normale que le MVP admet, dans les
/// deux sens : de `1/4` à `4`, bornes comprises.
const WIDEST: i128 = 4;

/// Vitesse de lecture jugée : un [`Ratio`] dans `[1/4, 4]`.
///
/// Un type construit est un type valide (docs/INGENIERIE.md § 3.4) : ce
/// qui suit multiplie et divise sans avoir à rejuger, et la vitesse nulle
/// — que [`Ratio`] construit — n'arrive jamais jusqu'à une division.
#[derive(Debug, Clone, Copy)]
pub(super) struct Speed(Ratio);

impl Speed {
    /// Juge `speed` contre les bornes du MVP.
    ///
    /// # Errors
    ///
    /// [`Error::SpeedOutOfRange`] en dessous de `1/4` ou au-dessus de
    /// `4`, la vitesse nulle comprise.
    pub(super) fn new(speed: Ratio) -> Result<Self, Error> {
        // En `i128` : `num` peut valoir `i64::MAX`, que quatre
        // déborderaient.
        let (num, den) = (i128::from(speed.num()), i128::from(speed.den().get()));
        if num > WIDEST * den || num * WIDEST < den {
            return Err(Error::SpeedOutOfRange { speed });
        }
        Ok(Self(speed))
    }

    /// La durée de source que `on_track` de piste consomme :
    /// `on_track × vitesse`.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si le produit sort de l'étendue de
    /// [`Timecode`].
    pub(super) fn source(self, on_track: Timecode) -> Result<Timecode, Error> {
        on_track.checked_mul_ratio(self.0).map_err(super::overflow)
    }

    /// L'expression `setpts` qui joue la source à cette vitesse, ou
    /// `None` à vitesse 1, où il n'y a rien à jouer autrement.
    pub(super) fn pts(self) -> Option<String> {
        if self.0 == Ratio::default() {
            return None;
        }
        Some(format!("PTS*{}/{}", self.0.den(), self.0.num()))
    }

    /// Les `tempo` des étages d'`atempo` qui jouent le son à cette
    /// vitesse, du premier au dernier : aucun à vitesse 1, un seul à
    /// partir de `1/2`, deux en dessous. Chacun est une fraction exacte,
    /// que ffmpeg évalue comme une expression.
    pub(super) fn tempo(self) -> Vec<String> {
        let (num, den) = (self.0.num(), i64::from(self.0.den().get()));
        if self.0 == Ratio::default() {
            return Vec::new();
        }
        // `num ≤ 4 den` par construction : le double tient dans `i64`.
        if num * 2 < den {
            let (num, den) = self.doubled();
            return vec!["1/2".to_owned(), format!("{num}/{den}")];
        }
        vec![format!("{num}/{den}")]
    }

    /// Le double de la vitesse, réduit.
    ///
    /// Sans PGCD : une fraction réduite dont on retire le facteur 2 du
    /// dénominateur l'est encore, et doubler le numérateur d'une
    /// fraction à dénominateur impair ne crée aucun facteur commun.
    fn doubled(self) -> (i64, u32) {
        let (num, den) = (self.0.num(), self.0.den().get());
        if den % 2 == 0 {
            return (num, den / 2);
        }
        (num * 2, den)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
        Ok(Timecode::new(num, den)?)
    }

    fn speed(num: i64, den: u32) -> Result<Speed, Box<dyn StdError>> {
        Ok(Speed::new(Ratio::new(num, den)?)?)
    }

    /// L'expression écrite, « aucune » à vitesse normale, ou le refus :
    /// les trois se lisent dans la même assertion.
    fn written(num: i64, den: u32) -> Result<String, Box<dyn StdError>> {
        Ok(match Speed::new(Ratio::new(num, den)?) {
            Ok(judged) => judged.pts().unwrap_or_else(|| "aucune".to_owned()),
            Err(refusal) => refusal.to_string(),
        })
    }

    #[test]
    fn normal_speed_writes_no_expression() -> TestResult {
        assert_eq!(written(1, 1)?, "aucune");
        assert_eq!(written(30, 30)?, "aucune", "réduite avant d'être comparée");
        Ok(())
    }

    #[test]
    fn a_faster_speed_divides_the_presentation_time() -> TestResult {
        assert_eq!(written(2, 1)?, "PTS*1/2");
        assert_eq!(written(4, 1)?, "PTS*1/4");
        assert_eq!(written(3, 2)?, "PTS*2/3");
        Ok(())
    }

    #[test]
    fn a_slower_speed_multiplies_the_presentation_time() -> TestResult {
        assert_eq!(written(1, 2)?, "PTS*2/1");
        assert_eq!(written(1, 4)?, "PTS*4/1");
        assert_eq!(written(2, 3)?, "PTS*3/2");
        Ok(())
    }

    #[test]
    fn a_quarter_and_four_are_played_the_rest_is_refused_and_named() -> TestResult {
        assert_eq!(written(1, 4)?, "PTS*4/1", "la borne basse est jouée");
        assert_eq!(written(4, 1)?, "PTS*1/4", "la borne haute est jouée");
        assert_eq!(written(5, 1)?, "vitesse 5/1 : attendue entre 1/4 et 4");
        assert_eq!(written(1, 5)?, "vitesse 1/5 : attendue entre 1/4 et 4");
        assert_eq!(written(9, 2)?, "vitesse 9/2 : attendue entre 1/4 et 4");
        Ok(())
    }

    #[test]
    fn a_zero_speed_is_refused_before_anything_divides_by_it() -> TestResult {
        assert_eq!(written(0, 1)?, "vitesse 0/1 : attendue entre 1/4 et 4");
        assert!(matches!(
            Speed::new(Ratio::new(0, 7)?),
            Err(Error::SpeedOutOfRange { .. })
        ));
        Ok(())
    }

    /// Les `tempo` écrits, étage par étage.
    fn stages(num: i64, den: u32) -> Result<Vec<String>, Box<dyn StdError>> {
        Ok(speed(num, den)?.tempo())
    }

    /// La fraction d'un étage, relue en `(num, den)`.
    fn fraction(stage: &str) -> Result<(i64, i64), Box<dyn StdError>> {
        let (num, den) = stage.split_once('/').ok_or("étage sans fraction")?;
        Ok((num.parse()?, den.parse()?))
    }

    #[test]
    fn normal_speed_writes_no_tempo_stage() -> TestResult {
        assert!(stages(1, 1)?.is_empty());
        assert!(stages(30, 30)?.is_empty(), "réduite avant d'être comparée");
        Ok(())
    }

    #[test]
    fn a_speed_at_a_half_or_above_writes_one_stage() -> TestResult {
        assert_eq!(stages(2, 1)?, ["2/1"]);
        assert_eq!(stages(4, 1)?, ["4/1"]);
        assert_eq!(stages(3, 2)?, ["3/2"]);
        assert_eq!(stages(2, 3)?, ["2/3"]);
        assert_eq!(stages(1, 2)?, ["1/2"], "la borne d'atempo passe entière");
        Ok(())
    }

    #[test]
    fn a_speed_below_a_half_writes_two_stages() -> TestResult {
        assert_eq!(stages(1, 4)?, ["1/2", "1/2"]);
        assert_eq!(stages(3, 8)?, ["1/2", "3/4"]);
        assert_eq!(stages(2, 5)?, ["1/2", "4/5"]);
        Ok(())
    }

    #[test]
    fn the_stages_multiply_to_the_speed_and_none_goes_under_a_half() -> TestResult {
        for (num, den) in [
            (1, 4),
            (3, 8),
            (2, 5),
            (1, 2),
            (7, 10),
            (1, 1),
            (5, 2),
            (4, 1),
        ] {
            let (mut product, mut divisor) = (1, 1);
            for stage in stages(num, den)? {
                let (top, bottom) = fraction(&stage)?;
                assert!(top * 2 >= bottom, "étage {stage} sous la borne d'atempo");
                product *= top;
                divisor *= bottom;
            }
            // Produit en croix : le produit des étages vaut la vitesse.
            assert_eq!(
                product * i64::from(den),
                divisor * num,
                "les étages de {num}/{den} ne composent pas la vitesse"
            );
        }
        Ok(())
    }

    #[test]
    fn a_second_of_track_consumes_the_source_in_proportion() -> TestResult {
        assert_eq!(speed(2, 1)?.source(at(1, 1)?)?, at(2, 1)?);
        assert_eq!(speed(1, 2)?.source(at(1, 1)?)?, at(1, 2)?);
        assert_eq!(speed(3, 2)?.source(at(2, 1)?)?, at(3, 1)?);
        assert_eq!(speed(1, 1)?.source(at(7, 25)?)?, at(7, 25)?);
        Ok(())
    }

    #[test]
    fn a_source_duration_beyond_the_type_is_an_overflow() -> TestResult {
        let refused = speed(4, 1)?.source(at(i64::MAX, 1)?);
        assert!(
            matches!(refused, Err(Error::TimeOverflow { .. })),
            "{refused:?}"
        );
        Ok(())
    }
}
