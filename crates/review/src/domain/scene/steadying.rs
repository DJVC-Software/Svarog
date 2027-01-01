//! Ce que le catalogue dit des analyses de stabilisation d'un média
//! (SV-522), telles que la carte « Stabilisation » de l'inspecteur les
//! montre.
//!
//! **Le catalogue le dit sans un appel de plus**, comme pour un média
//! généré (`generation.rs`) : la ligne d'un média qu'un clip stabilisé
//! lit porte `stabilization`, une entrée par force demandée. La fenêtre
//! relit le projet tant qu'une analyse attend ou tourne (`follow.rs`).

use serde::Deserialize;

/// Une analyse d'un média, à une force.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Wire")]
pub struct Analysis {
    /// La force de l'analyse, de 1 à 10.
    pub shakiness: i32,
    /// Où elle en est.
    pub state: Steadying,
}

/// Où en est une analyse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Steadying {
    /// Finie : le clip se lit et se rend stabilisé.
    Ready,
    /// Elle tourne ; la part faite, en pour mille.
    Analyzing(u16),
    /// Pas encore lancée : d'autres passent avant elle.
    Waiting,
    /// Annulée ; un réglage la relance.
    Cancelled,
    /// Elle a échoué, pour cette raison.
    Failed(String),
    /// Ce ffmpeg ne sait pas stabiliser, pour cette raison.
    Unavailable(String),
}

impl Steadying {
    /// Vrai tant que l'analyse va encore avancer sans qu'on y touche.
    #[must_use]
    pub const fn pending(&self) -> bool {
        matches!(self, Self::Analyzing(_) | Self::Waiting)
    }
}

/// Une entrée telle que le serveur l'écrit (`tools/steady/report.rs`).
#[derive(Deserialize)]
struct Wire {
    shakiness: i32,
    state: String,
    #[serde(default)]
    progress: Option<f64>,
    #[serde(default)]
    reason: Option<String>,
}

impl TryFrom<Wire> for Analysis {
    type Error = String;

    fn try_from(wire: Wire) -> Result<Self, String> {
        let reason = wire.reason.unwrap_or_default();
        let state = match wire.state.as_str() {
            "ready" => Steadying::Ready,
            "analyzing" => Steadying::Analyzing(thousandths(wire.progress.unwrap_or(0.0))),
            "waiting" => Steadying::Waiting,
            "cancelled" => Steadying::Cancelled,
            "failed" => Steadying::Failed(reason),
            "unavailable" => Steadying::Unavailable(reason),
            other => return Err(format!("état d'analyse inconnu : {other}")),
        };
        Ok(Self {
            shakiness: wire.shakiness,
            state,
        })
    }
}

/// Une part de 0 à 1 en pour mille, bornée : la scène se compare à celle
/// d'avant, et un flottant n'a pas d'égalité qui tienne.
fn thousandths(part: f64) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bornée de 0 à 1000 avant la conversion"
    )]
    let permille = (part.clamp(0.0, 1.0) * 1_000.0).round() as u16;
    permille
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn an_analysis_in_flight_is_read_in_thousandths() -> TestResult {
        let read: Analysis = serde_json::from_value(
            json!({"shakiness": 5, "state": "analyzing", "progress": 0.42}),
        )?;
        assert_eq!(read.state, Steadying::Analyzing(420));
        assert!(read.state.pending());
        Ok(())
    }

    #[test]
    fn a_missing_libvidstab_is_read_with_its_reason() -> TestResult {
        let read: Analysis = serde_json::from_value(
            json!({"shakiness": 5, "state": "unavailable", "reason": "pas de libvidstab"}),
        )?;
        assert_eq!(
            read.state,
            Steadying::Unavailable("pas de libvidstab".to_owned())
        );
        assert!(!read.state.pending());
        Ok(())
    }

    #[test]
    fn an_unknown_state_is_refused() {
        let read = serde_json::from_value::<Analysis>(json!({"shakiness": 5, "state": "lost"}));
        assert!(read.is_err());
    }
}
