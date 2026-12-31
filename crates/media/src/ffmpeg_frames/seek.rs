//! L'instant demandé, en deux arguments `-ss` : un avant `-i`, un après.
//!
//! `-ss` avant `-i` est une recherche dans l'index du conteneur : le
//! démultiplexeur saute à un point de synchronisation sans décoder ce qui
//! précède. C'est rapide, mais un index peut être approximatif — certains
//! conteneurs n'ont que des repères espacés ou arrondis — et atterrir
//! *après* l'instant voulu ; ce qui a été sauté ne se rattrape plus. `-ss`
//! après `-i` compte, lui, en trames décodées depuis le point atteint : exact
//! à la trame, mais au prix du décodage de tout ce qu'il traverse.
//!
//! D'où les deux temps : chercher [`SEEK_MARGIN`] *avant* l'instant par
//! l'index, pour être sûr d'arriver en deçà, puis finir en décodant. Le
//! surcoût est borné : au plus une marge de décodage, jamais le fichier
//! depuis son début.
//!
//! Les instants s'écrivent en secondes et microsecondes, tronqués
//! ([`seconds`]) : c'est la résolution de ffmpeg lui-même (`AV_TIME_BASE`),
//! tout chiffre au-delà serait perdu à l'entrée. Le calcul est entier,
//! comme le veut l'ADR 0003.

use svarog_timeline::Timecode;

/// Une seconde en microsecondes, la base de temps de ffmpeg.
const MICROS_PER_SECOND: i128 = 1_000_000;

/// Distance cherchée par l'index avant l'instant demandé, puis décodée.
///
/// Une seconde : au-dessus de l'imprécision des index qu'on rencontre
/// (quelques trames), en dessous d'un groupe d'images courant (deux à dix
/// secondes), pour ne pas décoder un groupe entier de plus à chaque trame.
const SEEK_MARGIN: i128 = MICROS_PER_SECOND;

/// Les deux arguments `-ss`, prêts pour la ligne de commande.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seek {
    /// Avant `-i` : `max(t − SEEK_MARGIN, 0)`.
    pub coarse: String,
    /// Après `-i` : ce qui reste jusqu'à `t`.
    pub fine: String,
}

impl Seek {
    /// Découpe `t`, positif ou nul, en recherche par l'index puis décodage.
    pub(crate) fn split(t: Timecode) -> Self {
        let total = micros(t);
        let coarse = (total - SEEK_MARGIN).max(0);
        Self {
            coarse: format_micros(coarse),
            fine: format_micros(total - coarse),
        }
    }
}

/// `t` tel que ffmpeg le lit, en argument ou dans une expression de filtre :
/// secondes et microsecondes, tronquées.
pub(crate) fn seconds(t: Timecode) -> String {
    format_micros(micros(t))
}

// Tronqué vers zéro : un `t` positif est arrondi vers le bas, jamais après
// l'instant demandé.
fn micros(t: Timecode) -> i128 {
    i128::from(t.num()) * MICROS_PER_SECOND / i128::from(t.den().get())
}

fn format_micros(micros: i128) -> String {
    format!(
        "{}.{:06}",
        micros / MICROS_PER_SECOND,
        micros % MICROS_PER_SECOND
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use svarog_timeline::Error;

    type TestResult = Result<(), Error>;

    fn split(num: i64, den: u32) -> Result<(String, String), Error> {
        let seek = Seek::split(Timecode::new(num, den)?);
        Ok((seek.coarse, seek.fine))
    }

    #[test]
    fn an_instant_past_the_margin_seeks_one_second_before_then_decodes_one_second() -> TestResult {
        assert_eq!(split(5, 1)?, ("4.000000".to_owned(), "1.000000".to_owned()));
        assert_eq!(
            split(21, 2)?,
            ("9.500000".to_owned(), "1.000000".to_owned())
        );
        Ok(())
    }

    #[test]
    fn an_instant_within_the_margin_decodes_from_the_start() -> TestResult {
        assert_eq!(split(0, 1)?, ("0.000000".to_owned(), "0.000000".to_owned()));
        assert_eq!(split(1, 2)?, ("0.000000".to_owned(), "0.500000".to_owned()));
        assert_eq!(split(1, 1)?, ("0.000000".to_owned(), "1.000000".to_owned()));
        Ok(())
    }

    #[test]
    fn instants_are_written_in_microseconds_truncated_not_rounded() -> TestResult {
        // 1/3 s = 333 333,33… µs : tronqué, jamais 333 334.
        assert_eq!(split(1, 3)?.1, "0.333333");
        // 2/3 s = 666 666,66… µs.
        assert_eq!(split(2, 3)?.1, "0.666666");
        // Une trame à 24000/1001 : 41 708,33… µs.
        assert_eq!(split(1_001, 24_000)?.1, "0.041708");
        Ok(())
    }

    #[test]
    fn the_coarse_and_fine_parts_add_up_to_the_instant() -> TestResult {
        let (coarse, fine) = split(3_601_001, 1_000)?;
        assert_eq!(
            (coarse, fine),
            ("3600.001000".to_owned(), "1.000000".to_owned())
        );
        Ok(())
    }
}
