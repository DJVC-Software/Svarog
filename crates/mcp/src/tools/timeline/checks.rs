//! `timeline_inspect` avec `checks` (SV-450) : le contrôle du mix, à la
//! place de la page.
//!
//! Les alertes de la timeline seule viennent du domaine
//! ([`check_mix`]) ; celles de la sonie et des crêtes, de la mesure du son
//! rendu ([`level_alerts`]) : le son du montage, celui que `play` lit,
//! rendu s'il ne l'est pas, puis passé à `ebur128`.
//!
//! **La réponse est compacte** : un agent la lit après chaque montage. Un
//! temps s'écrit une fois, en secondes (`time::compact`) ; une alerte ne
//! porte que les champs de son code ; au-delà de [`MOST`] alertes, `count`
//! dit combien il y en a en tout.
//!
//! **Avec un réseau, les conseils avant de publier** (SV-439,
//! `advice.rs`) s'ajoutent sous `advice` : ce sont des conseils, pas des
//! alertes, et `count` ne les compte pas. Et sous `forecast`, la
//! prévision du brouillon d'après les posts de l'utilisateur (SV-463,
//! `forecast.rs`).

mod advice;
mod answer;
mod follow;
mod forecast;
mod marked;
mod published;
mod subject;
mod thresholds;
mod traces;
pub(in crate::tools::timeline) mod track;
mod zone;

use std::path::Path;

use rmcp::model::CallToolResult;
use serde_json::Value;
use svarog_render::FontIndex;
use svarog_timeline::{
    Alert, Avoid, MixThresholds, Network, Spot, Timecode, Tip, check_mix, level_alerts,
    subject_alerts, title_spots,
};

use svarog_project::ProjectService;

use crate::error::{ToolError, ToolFailure};
use crate::roots::Roots;
use crate::server::SvarogServer;

use self::answer::{added, answer};

pub(super) use self::advice::{Aim, NetworkParams};
pub(super) use self::forecast::SlotParams;
pub(super) use self::thresholds::ThresholdsParams;
pub(super) use self::zone::{AvoidParams, Guard};

/// Le plus d'alertes qu'une réponse porte.
const MOST: usize = 100;

impl SvarogServer {
    /// Le contrôle du mix du projet ouvert sous les seuils `written` —
    /// ceux qui manquent tirés de son master (SV-475) —, les titres posés
    /// sur une zone d'`avoid`, et les conseils pour le réseau d'`aim`
    /// s'il en vise un — ses places conseillées posées s'il le demande.
    ///
    /// # Errors
    ///
    /// `no_project` sans projet ouvert ; `no_ffmpeg`, ou le refus du rendu
    /// ou de la mesure du son ; ce que `fix` ne peut pas poser.
    pub(super) async fn checks(
        &self,
        written: Option<ThresholdsParams>,
        aim: Option<Aim>,
        guard: Guard,
    ) -> Result<CallToolResult, ToolFailure> {
        let shield = self.shielded(guard).await?;
        let Reviewed {
            mut alerts,
            duration,
            tips,
            fixed,
            thresholds,
            forecast,
            warnings,
        } = {
            let aimed = aim
                .as_ref()
                .map(|aim| (aim, self.roots(), self.forecasts()));
            reviewed(&mut *self.project()?, written.as_ref(), aimed, &shield)?
        };
        let mut levels = None;
        if duration > Timecode::ZERO {
            let sound = self.mixed_sound().await?;
            let measured = {
                let service = self.project()?;
                service
                    .media()
                    .mix_levels(&sound)
                    .map_err(ToolError::from)?
            };
            let heard = level_alerts(&measured, duration, &thresholds).map_err(ToolError::from)?;
            alerts.extend(heard);
            levels = Some(measured);
        }
        alerts.sort_by_key(|alert| (alert.range.start(), alert.range.end()));
        let advised = aim.zip(tips).map(|(aim, tips)| (aim.network, tips));
        let mut answered = answer(&alerts, levels.as_ref(), advised.as_ref())?;
        added(&mut answered, fixed, forecast, warnings);
        Ok(CallToolResult::structured(answered))
    }
}

impl SvarogServer {
    /// Les zones de `zones`, chaque fichier de suivi jugé puis lu avant le
    /// projet — un chemin hors racines se refuse sans être ouvert —, et
    /// les polices qui mesurent les répliques face à un sujet qui bouge,
    /// lues hors du fil de l'exécuteur et seulement alors (SV-486).
    async fn shielded(&self, guard: Guard) -> Result<Shield, ToolError> {
        let zones = subject::resolve(guard.zones, self.roots())?;
        let fonts = if subject::tracked(&zones) {
            let detected = tokio::task::spawn_blocking(FontIndex::detect).await;
            detected.unwrap_or_default()
        } else {
            FontIndex::default()
        };
        Ok(Shield {
            zones,
            fix: guard.fix,
            fonts,
        })
    }
}

/// Ce que le contrôle lit de la timeline, avant la mesure du son.
struct Reviewed {
    alerts: Vec<Alert>,
    duration: Timecode,
    tips: Option<Vec<Tip>>,
    /// Combien de textes `fix` a déplacés, s'il est demandé.
    fixed: Option<usize>,
    /// Les seuils du contrôle, que la mesure du son reprend.
    thresholds: MixThresholds,
    /// La prévision du brouillon, pour un réseau visé.
    forecast: Option<Value>,
    /// Les répliques que `fix` n'a pas pu dégager d'un sujet qui bouge.
    warnings: Option<Vec<Value>>,
}

/// Ce qu'évitent les textes : les zones lues, `fix`, et les polices qui
/// mesurent les répliques.
struct Shield {
    zones: Vec<subject::Resolved>,
    fix: bool,
    fonts: FontIndex,
}

/// Les alertes de la timeline de `service` sous les seuils `written`
/// posés sur son master, et sous `avoid` ; les conseils pour `aim`, ses
/// médias marqués lus sous ses racines, ses places conseillées posées
/// s'il le demande, et la prévision lue dans le fichier qu'il nomme.
///
/// # Errors
///
/// `no_project` sans projet ouvert ; ce que `fix` ne peut pas poser.
fn reviewed(
    service: &mut ProjectService,
    written: Option<&ThresholdsParams>,
    aim: Option<(&Aim, &Roots, Option<&Path>)>,
    shield: &Shield,
) -> Result<Reviewed, ToolError> {
    let editor = service.editor()?;
    let timeline = editor.timeline();
    let avoid = subject::avoid(&shield.zones, timeline);
    let base = thresholds::mastered(timeline.master());
    let thresholds = written.map_or(Ok(base), |written| written.thresholds(base))?;
    let mut alerts = check_mix(timeline, &thresholds)?;
    let burnt = zone::burnt(service)?;
    let band = burnt.as_ref().and_then(|(_, track)| zone::band(track));
    alerts.extend(subject_alerts(timeline, &avoid, band));
    alerts.extend(subject::alerts(service, timeline, &avoid, &shield.fonts)?);
    let duration = timeline.duration();
    let tips = aim
        .map(|(aim, roots, file)| advice::advice(service, aim, &avoid, (roots, file)))
        .transpose()?;
    let forecast = aim
        .map(|(aim, _, file)| forecast::forecast(service, aim, file))
        .transpose()?;
    let spots = match &tips {
        Some(tips) => tips.iter().flat_map(|tip| tip.spots.clone()).collect(),
        None => title_spots(timeline, &avoid),
    };
    let (mut fixed, mut warnings) = (None, None);
    if shield.fix {
        let network = aim.map(|(aim, _, _)| aim.network);
        let (moved, uncleared) = moved(service, (&spots, &avoid), network, shield)?;
        fixed = Some(moved);
        warnings = uncleared;
    }
    Ok(Reviewed {
        alerts,
        duration,
        tips,
        fixed,
        thresholds,
        forecast,
        warnings,
    })
}

/// Pose les places de `spots` hors de `avoid` : les titres à la leur ; les
/// sous-titres à leur marge neuve, ou, face à un sujet qui bouge, chaque
/// réplique à sa hauteur (SV-486). Le nombre de textes déplacés, et les
/// répliques qu'aucune place ne dégage.
fn moved(
    service: &mut ProjectService,
    (spots, avoid): (&[Spot], &[Avoid]),
    network: Option<Network>,
    shield: &Shield,
) -> Result<(usize, Option<Vec<Value>>), ToolError> {
    let burnt = zone::burnt(service)?;
    if !subject::tracked(&shield.zones) {
        return Ok((zone::fix(service, spots, burnt.as_ref())?, None));
    }
    let titles: Vec<Spot> = spots
        .iter()
        .filter(|spot| spot.layer.is_some())
        .copied()
        .collect();
    let moved = zone::fix(service, &titles, None)?;
    let (lifted, warnings) = subject::fix(service, avoid, network, &shield.fonts)?;
    Ok((moved + lifted, Some(warnings)))
}
