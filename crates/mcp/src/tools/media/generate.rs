//! `media_import {generate}` (SV-472) : un son généré par un fournisseur
//! branché dans la fenêtre, rangé à côté du projet ouvert, puis importé
//! comme tout fichier.
//!
//! **Pas un outil de plus.** Le catalogue de l'ADR 0007 est arrêté à
//! trente noms : générer, c'est importer un média qui n'existe pas encore.
//! L'appel garde tout ce que `media_import` sait faire après l'import (la
//! pose sur `track` à `at`), et rend la même réponse, plus `generated`.
//!
//! **Le fichier va dans `generer/`, à côté du projet** : là où l'onglet
//! Générer de la fenêtre garde ses résultats. Écrit sous un nom caché puis
//! renommé, jamais par-dessus un autre ; aucun chemin ne sort de la
//! réponse, seulement le nom du fichier.

use std::fs;
use std::path::{Path, PathBuf};

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::adapter::{
    EXAMPLE_UNSUPPORTED, GENERATION_FAILED, INVALID_PARAMS, NO_GENERATOR, PATH_OUTSIDE_ROOTS,
    PROVIDER_UNCONFIRMED, PROVIDER_UNPLUGGED,
};
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::generate::{GenerateError, Generated, SoundKind, SoundRequest};
use crate::server::SvarogServer;
use crate::tools::paths::{self, ToolPath};
use crate::tools::time;

/// Le dossier des générations, à côté du projet ; celui de la fenêtre.
const FOLDER: &str = "generer";
/// La plus longue durée qu'un fournisseur compose : dix minutes.
const MAX_MILLIS: i128 = 600_000;

/// La sorte de son demandée.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    /// Une voix qui dit `prompt`.
    Voice,
    /// Un bruitage que `prompt` décrit.
    Effect,
    /// Une musique que `prompt` décrit.
    Music,
}

/// Un son à générer, puis à importer.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct GenerateParams {
    /// `voice`, `effect` ou `music`.
    pub(super) kind: Kind,
    /// La phrase à dire, ou la description du son.
    pub(super) prompt: String,
    /// Le compte du fournisseur branché dans la fenêtre (Réglages ›
    /// Fournisseurs) : `elevenlabs`, `openai`, `local`, `mcp:<nom>`.
    pub(super) provider: String,
    /// Un son d'exemple sous une racine, si le fournisseur en prend un.
    #[serde(default)]
    pub(super) reference: Option<ToolPath>,
    /// La durée voulue, en secondes (`"2.5"`), si le fournisseur en prend
    /// une.
    #[serde(default)]
    pub(super) duration: Option<String>,
    /// La voix, telle que le fournisseur la nomme.
    #[serde(default)]
    pub(super) voice: Option<String>,
}

/// Un son généré, rangé à côté du projet où il a été demandé.
pub(super) struct Made {
    pub(super) file: PathBuf,
    pub(super) project: PathBuf,
    pub(super) report: Value,
}

impl GenerateParams {
    /// La demande, jugée : invite non vide, durée lisible et positive,
    /// exemple sous une racine.
    fn request(&self, server: &SvarogServer) -> Result<SoundRequest, ToolError> {
        let prompt = self.prompt.trim();
        if prompt.is_empty() {
            return Err(refused(
                INVALID_PARAMS,
                "generate.prompt : vide",
                "generate.prompt",
            ));
        }
        let millis = self.duration.as_deref().map(millis).transpose()?;
        let reference = self.reference.as_ref().map(|path| {
            paths::checked(path, server.roots(), "generate.reference")
                .map(paths::CheckedPath::into_path)
        });
        Ok(SoundRequest {
            kind: match self.kind {
                Kind::Voice => SoundKind::Voice,
                Kind::Effect => SoundKind::Effect,
                Kind::Music => SoundKind::Music,
            },
            provider: self.provider.trim().to_owned(),
            prompt: prompt.to_owned(),
            voice: self.voice.clone().filter(|voice| !voice.trim().is_empty()),
            millis,
            reference: reference.transpose()?,
        })
    }
}

/// `text`, une durée de fournisseur, en millisecondes.
fn millis(text: &str) -> Result<u32, ToolError> {
    let time = time::read(text, "generate.duration")?;
    let thousandths = i128::from(time.num()) * 1000 / i128::from(time.den().get());
    if !(1..=MAX_MILLIS).contains(&thousandths) {
        let message = "generate.duration : de 0.001 à 600 secondes";
        return Err(refused(INVALID_PARAMS, message, "generate.duration"));
    }
    Ok(u32::try_from(thousandths).unwrap_or(u32::MAX))
}

impl SvarogServer {
    /// Le son que `params` demande, rangé dans `generer/` à côté du projet
    /// ouvert.
    pub(super) async fn generated(&self, params: GenerateParams) -> Result<Made, ToolFailure> {
        let request = params.request(self)?;
        let generator = self
            .generator()
            .ok_or_else(|| tool_error(NO_GENERATOR, "ce serveur ne génère pas de sons"))?;
        let project = {
            let service = self.project()?;
            service.path().map_err(ToolError::from)?.to_path_buf()
        };
        let dir = project
            .parent()
            .map_or_else(|| PathBuf::from(FOLDER), |p| p.join(FOLDER));
        if !self.roots().admits(&dir) {
            return Err(
                tool_error(PATH_OUTSIDE_ROOTS, "generer : hors des racines autorisées").into(),
            );
        }
        let account = request.provider.clone();
        let stem = stem(&request.prompt);
        let made = generator.generate(request).await.map_err(|e| refusal(&e))?;
        let file = written(&dir, &stem, &made)?;
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let report = json!({
            "provider": account,
            "kind": kind_name(params.kind),
            "file_name": name,
            "cost": made.cost,
        });
        Ok(Made {
            file,
            project,
            report,
        })
    }
}

const fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Voice => "voice",
        Kind::Effect => "effect",
        Kind::Music => "music",
    }
}

/// Le refus d'une génération, sans clé.
fn refusal(error: &GenerateError) -> ToolFailure {
    let (code, provider) = match error {
        GenerateError::Unplugged(provider) => (PROVIDER_UNPLUGGED, Some(provider.clone())),
        GenerateError::Unconfirmed(provider) => (PROVIDER_UNCONFIRMED, Some(provider.clone())),
        GenerateError::NoExample => (EXAMPLE_UNSUPPORTED, None),
        GenerateError::Failed(_) => (GENERATION_FAILED, None),
    };
    let refused = tool_error(code, error.to_string());
    match provider {
        Some(provider) => refused.with_details(json!({ "provider": provider })).into(),
        None => refused.into(),
    }
}

/// Le début du nom de fichier : les premiers mots de `prompt`, en
/// minuscules ASCII et tirets.
fn stem(prompt: &str) -> String {
    let folded: String = prompt
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    let words: Vec<&str> = folded.split_whitespace().take(3).collect();
    if words.is_empty() {
        "son".to_owned()
    } else {
        words.join("-")
    }
}

/// `made` écrit dans `dir` sous `<stem>.<ext>` ou un nom voisin libre,
/// d'abord sous un nom caché.
fn written(dir: &Path, stem: &str, made: &Generated) -> Result<PathBuf, ToolError> {
    let ext = extension(&made.mime).ok_or_else(|| {
        tool_error(
            GENERATION_FAILED,
            format!("son d'un type inconnu : {}", made.mime),
        )
    })?;
    let failed =
        |why: std::io::Error| tool_error(GENERATION_FAILED, format!("son non rangé : {why}"));
    fs::create_dir_all(dir).map_err(failed)?;
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut rank = 2_u32;
    while path.exists() {
        path = dir.join(format!("{stem}-{rank}.{ext}"));
        rank += 1;
    }
    let partial = dir.join(format!(".{stem}-{rank}.{ext}.partial"));
    fs::write(&partial, &made.bytes).map_err(failed)?;
    fs::rename(&partial, &path).map_err(failed)?;
    Ok(path)
}

/// L'extension d'un son de type `mime`.
fn extension(mime: &str) -> Option<&'static str> {
    match mime.split(';').next().unwrap_or_default().trim() {
        "audio/mpeg" | "audio/mp3" => Some("mp3"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => Some("wav"),
        "audio/ogg" => Some("ogg"),
        "audio/opus" => Some("opus"),
        "audio/flac" | "audio/x-flac" => Some("flac"),
        "audio/mp4" | "audio/aac" => Some("m4a"),
        _ => None,
    }
}

fn refused(code: &'static str, message: &str, parameter: &str) -> ToolError {
    tool_error(code, message).with_details(json!({ "parameter": parameter }))
}
