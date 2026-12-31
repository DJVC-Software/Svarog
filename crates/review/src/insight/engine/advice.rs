//! Les suggestions (SV-436), déduites des constats retenus seulement :
//! aucune quand les données manquent. Chacune garde le constat qui la
//! fonde, pour que l'écran dise sa preuve.

use super::findings::Finding;
use super::sample::Factor;

/// Ce qu'une suggestion propose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    /// Publier à ce créneau, ce jour ou à cette heure.
    When,
    /// Garder ou refaire ce qui marche.
    More,
    /// Moins de ce qui marche moins.
    Less,
}

/// Une suggestion et le constat qui la fonde.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Advice {
    pub act: Move,
    pub finding: Finding,
}

/// Les suggestions les plus fortes, au plus `most`, sans deux sur le même
/// facteur dans le même découpage : les constats arrivent triés. Ce qui
/// marche passe devant ce qui marche moins : d'un facteur à deux niveaux,
/// « mise sur la question » dit la même chose que « moins de POV », en
/// mieux.
pub(crate) fn advise(findings: &[Finding], most: usize) -> Vec<Advice> {
    let mut said: Vec<Advice> = Vec::new();
    let (up, down): (Vec<&Finding>, Vec<&Finding>) = findings
        .iter()
        .partition(|finding| finding.ratio.effect > 1.0);
    for finding in up.into_iter().chain(down) {
        let factor = finding.found.factor;
        let timing = matches!(factor, Factor::Slot | Factor::Weekday | Factor::Hour);
        let up = finding.ratio.effect > 1.0;
        // Un mot du texte va avec l'accroche ou le sujet qui l'emploient :
        // il se lit dans le rapport, pas en conseil. Et « ne publie pas le
        // lundi » n'aide pas : le meilleur créneau le dit mieux. Une
        // rétention se constate, elle ne se décide pas.
        if factor == Factor::Word || factor.outcome() || (timing && !up) {
            continue;
        }
        let repeated = said
            .iter()
            .any(|kept| kept.finding.scope == finding.scope && kept.finding.found.factor == factor);
        if repeated {
            continue;
        }
        let act = match (timing, up) {
            (true, _) => Move::When,
            (false, true) => Move::More,
            (false, false) => Move::Less,
        };
        said.push(Advice {
            act,
            finding: finding.clone(),
        });
        if said.len() == most {
            break;
        }
    }
    said
}
