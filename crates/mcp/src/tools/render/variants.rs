//! Plusieurs fichiers d'un seul `render_start` (SV-484) : le fichier
//! demandé, ses variantes, et ses pistes séparées.
//!
//! **Le fichier demandé est toujours rendu**, sous le `mute` de l'appel.
//! Chaque variante en est un de plus, à côté, nommé
//! `<sortie sans extension>.<variante>.<extension>` — `ep12.mp4` et
//! `ep12.sans_musique.mp4` —, sous son propre `mute` seul : ce qu'un
//! fichier tait se lit dans sa seule variante. C'est la forme du `.srt`
//! livré à côté (`RenderOutput::sidecar_path`), qui garde le nom de la
//! sortie et change ce qui suit.
//!
//! **Un rendu par fichier dans la file.** Chaque variante a son
//! identifiant, sa progression et son issue, que `render_status` suit
//! comme tout rendu ; la réponse les liste dans `renders`, le fichier
//! demandé d'abord. Les pistes séparées vont avec le fichier demandé,
//! écrites avant lui : sa réponse les liste dans `stems`.
//!
//! Tout se juge avant la première soumission : un appel refusé ne laisse
//! aucun rendu en file.

use std::path::{Path, PathBuf};

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_render::{Mixdown, RenderJob, RenderOutput};

use crate::error::adapter::INVALID_VARIANT;
use crate::error::{ToolError, text, tool_error};

use super::mute;

/// Le plus de variantes qu'un appel rend.
const MOST: usize = 8;
/// Le plus long nom de variante.
const LONGEST: usize = 40;

/// Une variante du fichier demandé.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Variant {
    /// Ce qui s'ajoute au nom du fichier : `sans_musique` donne
    /// `<sortie>.sans_musique.<extension>`. De 1 à 40 signes parmi `a-z`,
    /// `0-9`, `_` et `-`, unique dans l'appel.
    pub(super) name: String,
    /// Les pistes que cette variante tait, par nom ou identifiant ; le
    /// `mute` de l'appel ne s'y ajoute pas.
    #[serde(default)]
    pub(super) mute: Vec<String>,
}

/// Ce que l'appel demande en plus du fichier : son `mute`, ses
/// variantes, ses pistes séparées.
pub(super) struct Asked<'a> {
    pub(super) mute: &'a [String],
    pub(super) variants: &'a [Variant],
    pub(super) stems: bool,
}

/// Les tâches de l'appel, le fichier demandé d'abord, chacune sous le nom
/// de sa variante.
///
/// # Errors
///
/// `invalid_variant` pour un nom refusé, en double, ou trop de variantes ;
/// `unknown_mute_track` pour une piste qu'un `mute` ne désigne pas.
pub(super) fn jobs(
    job: RenderJob,
    asked: &Asked<'_>,
) -> Result<Vec<(Option<String>, RenderJob)>, ToolError> {
    check(asked.variants)?;
    let mut jobs = Vec::with_capacity(asked.variants.len() + 1);
    for variant in asked.variants {
        let silenced = mute::resolve(&job.timeline, &variant.mute, "variants.mute")?;
        let output = RenderOutput {
            path: beside(&job.output.path, &variant.name),
            ..job.output.clone()
        };
        let mixdown = Mixdown {
            silenced,
            stems: Vec::new(),
            audition: false,
        };
        let variant_job = RenderJob {
            output,
            ..job.clone()
        };
        jobs.push((
            Some(variant.name.clone()),
            variant_job.with_mixdown(mixdown),
        ));
    }
    let silenced = mute::resolve(&job.timeline, asked.mute, "mute")?;
    let stems = if asked.stems {
        mute::stems(&job.timeline, &job.media_index, &job.output.path, &silenced)
    } else {
        Vec::new()
    };
    let main = job.with_mixdown(Mixdown {
        silenced,
        stems,
        audition: false,
    });
    jobs.insert(0, (None, main));
    Ok(jobs)
}

/// Refuse un nom de variante hors de sa forme, un nom en double, et plus
/// de [`MOST`] variantes.
fn check(variants: &[Variant]) -> Result<(), ToolError> {
    if variants.len() > MOST {
        return Err(tool_error(
            INVALID_VARIANT,
            format!("{} variantes, au plus {MOST}", variants.len()),
        )
        .with_details(json!({ "name": null })));
    }
    for (rank, variant) in variants.iter().enumerate() {
        let name = variant.name.as_str();
        let formed = (1..=LONGEST).contains(&name.len())
            && name
                .bytes()
                .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'));
        let twice = variants[..rank].iter().any(|before| before.name == name);
        if !formed || twice {
            let why = if twice {
                "donné deux fois"
            } else {
                "de 1 à 40 signes parmi a-z, 0-9, _ et -"
            };
            return Err(
                tool_error(INVALID_VARIANT, format!("variante « {name} » : {why}"))
                    .with_details(json!({ "name": name })),
            );
        }
    }
    Ok(())
}

/// `output` sous le nom de la variante `name`, dans le même dossier.
fn beside(output: &Path, name: &str) -> PathBuf {
    let base = output
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let named = match output.extension() {
        Some(extension) => format!("{base}.{name}.{}", extension.to_string_lossy()),
        None => format!("{base}.{name}"),
    };
    output.with_file_name(named)
}

/// La réponse de l'appel : le rendu du fichier demandé, puis chaque
/// fichier, son rendu et sa variante, et les pistes séparées.
pub(super) fn started(
    submitted: &[(Option<String>, RenderJob, Value)],
    warnings: &[Value],
) -> Value {
    let renders: Vec<Value> = submitted
        .iter()
        .map(|(variant, job, id)| {
            json!({ "render_id": id, "output": job.output.path.to_string_lossy(), "variant": variant })
        })
        .collect();
    let stems: Vec<Value> = submitted
        .first()
        .map(|(_, job, _)| {
            job.mixdown
                .stems
                .iter()
                .map(|stem| {
                    let name = job
                        .timeline
                        .track(stem.track)
                        .map(|track| track.name.as_str());
                    json!({
                        "track_id": text(stem.track),
                        "name": name,
                        "output": stem.path.to_string_lossy(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let mut reply = json!({
        "render_id": submitted.first().map_or(Value::Null, |(_, _, id)| id.clone()),
        "renders": renders,
    });
    if !stems.is_empty() {
        reply["stems"] = Value::Array(stems);
    }
    if !warnings.is_empty() {
        reply["warnings"] = Value::Array(warnings.to_vec());
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_sits_beside_the_output_under_its_name() {
        assert_eq!(
            beside(Path::new("/ep/ep12.mp4"), "sans_musique"),
            Path::new("/ep/ep12.sans_musique.mp4")
        );
        assert_eq!(
            beside(Path::new("/ep/brut"), "voix"),
            Path::new("/ep/brut.voix")
        );
    }
}
