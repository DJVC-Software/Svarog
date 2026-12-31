//! Les paramètres des deux outils du domaine `subtitles` : `snake_case`,
//! `deny_unknown_fields`, une description par champ (ADR 0007).
//!
//! Ce que le schéma ne sait pas exprimer est déclaré `string` et validé
//! ici :
//!
//! - une langue est une étiquette BCP 47 du sous-ensemble que le domaine
//!   admet, lue par la porte unique du crate (`tools/language.rs`) : la
//!   casse est corrigée, pas refusée, et `subtitles_set { "SR-latn" }` et
//!   `subtitles_get { "sr-Latn" }` désignent la même piste ;
//! - un texte `SubRip` vient en clair (`srt`) ou d'un fichier (`path`),
//!   jamais des deux et jamais d'aucun. Une exclusion mutuelle est
//!   exactement ce que `schemars` ne sait pas dire, et un paramètre sans
//!   effet est un paramètre dont l'agent croit qu'il en a un ;
//! - un style n'a de sens que sous `mode: "burn_in"`. L'ADR 0007 impose le
//!   mode en chaîne (`mode: "burn_in"` est son propre exemple), donc le
//!   schéma ne peut pas porter la règle : deux refus de l'outil la
//!   portent.
//!
//! **Aucun défaut de style n'est inventé.** La police est cherchée par
//! fontconfig sur le poste du serveur, et en nommer une d'office serait
//! inventer ce qui y est installé — le rendu écrirait alors dans une
//! police que personne n'a choisie. Le style est donc exigé sous
//! `burn_in`.
//!
//! **La taille est bornée ici, en octets, et par le serveur.** `maxLength`
//! compte des **caractères** ; le plafond de l'ADR compte des **octets**
//! d'UTF-8 échappé. Les deux s'écrivent « 64 Kio » et ne mesurent pas la
//! même chose : un `SubRip` serbe cyrillique de 45 000 caractères pèse
//! 68 000 octets, passe sous la borne publiée et ne ressortirait jamais par
//! `subtitles_get`. Et rien n'applique `maxLength` : `serde` ne lit pas les
//! annotations `schemars`, et le routeur de `rmcp` ne valide aucun schéma —
//! son seul refus est « failed to deserialize parameters ». La borne qui
//! tient est donc celle de `subtitles.rs`, qui **mesure la réponse que
//! `subtitles_get` rendrait** et refuse au-delà par `subtitles_too_large`,
//! pour le texte en clair comme pour le fichier de `path` ; ce que le
//! schéma publie n'est qu'une borne nécessaire, jamais suffisante, et sa
//! constante le dit.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_project::{LanguageTag, SubtitleMode, SubtitleTrack};

use crate::error::adapter::{EXCLUSIVE_PARAMS, MISSING_SOURCE, MISSING_STYLE};
use crate::error::{ToolError, tool_error};
use crate::roots::Roots;
use crate::tools::language;
use crate::tools::paths::{self, ToolPath};

use super::MAX_RESPONSE_BYTES;

mod source;
mod style;
mod words;

pub(super) use self::source::Source;
pub(super) use self::style::Style;
use self::words::WordsParams;
pub(super) use self::words::{FromTrackParams, srt_of};

/// Ce que le schéma publie sous `maxLength`, en **caractères** : le plafond
/// de réponse de l'ADR 0007, pris en nombre.
///
/// **Nécessaire, jamais suffisante, et appliquée par personne ici.** Tout
/// texte de plus de caractères que cela pèse forcément plus d'octets que le
/// plafond, donc sera refusé — c'est en quoi la borne ne ment pas dans ce
/// sens. L'inverse est faux : un texte bien en dessous peut déjà ne pas
/// tenir, et c'est `subtitles.rs` qui le mesure. Publiée quand même parce
/// qu'un agent qui lit le catalogue a besoin d'un ordre de grandeur avant
/// d'envoyer un mégaoctet.
const MAX_SRT_CHARS: u32 = 64 * 1024;

// Le même nombre que le plafond de réponse, dans l'autre unité. Écrit deux
// fois et tenu par le compilateur plutôt que converti : une borne publiée
// ne doit pas dépendre d'un `as`, qui tronquerait le jour où le plafond
// grandirait.
const _: () = assert!(MAX_SRT_CHARS as usize == MAX_RESPONSE_BYTES);

/// Paramètres de `subtitles_set`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetParams {
    /// Étiquette de langue BCP 47 : `"fr"`, `"sr-Latn"`, `"sr-Cyrl-RS"` —
    /// langue, puis écriture, puis région. La casse est corrigée. C'est
    /// elle qui range la piste : une langue déjà attachée est remplacée.
    pub(super) language: String,
    /// Ce qu'un rendu fera de ce fichier : `sidecar` le livre à côté de la
    /// sortie sans toucher l'image, `burn_in` l'incruste dans l'image et
    /// exige `style`.
    pub(super) mode: Mode,
    /// Police, taille, marge et modèle du texte incrusté. Exigé sous
    /// `mode: "burn_in"`, refusé sous `mode: "sidecar"` ; aucun défaut
    /// n'est inventé, la police étant celle du poste du serveur.
    #[serde(default)]
    pub(super) style: Option<Style>,
    /// Le texte `SubRip` en clair. Exclusif de `path` et de `words` ; l'un
    /// des trois est exigé.
    #[serde(default)]
    #[schemars(length(max = MAX_SRT_CHARS))]
    pub(super) srt: Option<String>,
    /// Fichier `.srt` à lire : absolu, dans la forme de l'OS du serveur,
    /// sous une racine autorisée du serveur. Exclusif de `srt` et de
    /// `words` ; l'un des trois est exigé.
    // `default` posé à la main : le schéma de `ToolPath` est écrit à la
    // main lui aussi (`tools/paths.rs`) et ne compose pas avec `Option`,
    // si bien que `srt` publiait `"default": null` et pas `path`. L'ADR
    // 0007 § Paramètres veut qu'un facultatif nomme son défaut, et deux
    // formes dans un même outil laisseraient croire que l'un des deux est
    // traité autrement. En commentaire et non en doc : la rustdoc d'un
    // champ est sa description publiée, que l'agent lit.
    #[serde(default)]
    #[schemars(extend("default" = serde_json::Value::Null))]
    pub(super) path: Option<ToolPath>,
    /// Des mots horodatés, `[{ "text", "start", "end" }]`, à la place d'un
    /// texte `SubRip` : chacun devient une réplique à lui seul, au temps
    /// exact que le karaoké surligne. Ou `{ "from_track": "Voix" }` : le
    /// serveur trouve lui-même le temps de chaque mot de la piste
    /// (transcrit, ou aligné sur `text`), en un appel. Exclusif de `srt` et
    /// de `path`.
    #[serde(default)]
    #[schemars(extend("default" = serde_json::Value::Null))]
    pub(super) words: Option<WordsParams>,
}

/// Paramètres de `subtitles_get`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct GetParams {
    /// Étiquette de langue BCP 47 de la piste à rendre, telle que
    /// `subtitles_set` l'a reçue ; la casse est corrigée.
    pub(super) language: String,
}

/// Ce qu'un rendu fait du fichier attaché.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    /// Livré à côté du fichier de sortie : l'image n'est pas touchée.
    Sidecar,
    /// Incrusté dans l'image : aucun lecteur n'a à afficher quoi que ce
    /// soit.
    BurnIn,
}

impl SetParams {
    /// L'étiquette de la piste, lue par la grammaire du domaine.
    ///
    /// # Errors
    ///
    /// `invalid_language` si la chaîne n'est pas une étiquette du
    /// sous-ensemble admis.
    pub(super) fn language(&self) -> Result<LanguageTag, ToolError> {
        language::read(&self.language, "language")
    }

    /// La piste à attacher : son mode, et le style que `burn_in` exige.
    ///
    /// # Errors
    ///
    /// `missing_style` sous `burn_in` sans style ; `exclusive_params` sous
    /// `sidecar` avec un style — ignorer le second serait laisser l'agent
    /// croire qu'il a choisi une police ; `invalid_params` sur un karaoké
    /// hors bornes.
    pub(super) fn track(&self) -> Result<SubtitleTrack, ToolError> {
        let mode = match (&self.mode, &self.style) {
            (Mode::Sidecar, None) => SubtitleMode::Sidecar,
            (Mode::BurnIn, Some(style)) => SubtitleMode::BurnIn {
                style: style.domain()?,
            },
            (Mode::BurnIn, None) => {
                return Err(tool_error(
                    MISSING_STYLE,
                    "style : exigé sous mode « burn_in », aucune police par défaut",
                )
                .with_details(json!({ "parameter": "style" })));
            }
            (Mode::Sidecar, Some(_)) => {
                return Err(tool_error(
                    EXCLUSIVE_PARAMS,
                    "style : sans effet sous mode « sidecar », l'image n'est pas touchée",
                )
                .with_details(json!({ "parameter": "style" })));
            }
        };
        Ok(SubtitleTrack { mode })
    }

    /// D'où vient le texte `SubRip` : de `srt`, ou du fichier de `path`
    /// **jugé contre les racines, pas encore ouvert**.
    ///
    /// **L'ordre est la règle autant que le refus.** L'exclusion ne touche
    /// rien — elle se lit sur les paramètres —, et la garde des racines ne
    /// touche pas le fichier visé : un `path` hors racines est refusé sans
    /// qu'il soit ouvert, donc sans que le refus dise s'il existe. La
    /// **lecture**, elle, n'a pas sa place ici : `subtitles.rs` l'appelle
    /// après avoir exigé un projet ouvert, sans quoi un `path` sous racine
    /// mais absent rendrait `unreadable` là où c'est `no_project` qu'il
    /// faut corriger.
    ///
    /// # Errors
    ///
    /// `exclusive_params` si deux de `srt`, `path` et `words` sont donnés ;
    /// `invalid_time` ou `invalid_params` sur un mot mal écrit ;
    /// `missing_source` si aucun ne l'est ; `path_outside_roots` si `path`
    /// ne tombe sous aucune racine.
    pub(super) fn source(&self, roots: &Roots) -> Result<Source, ToolError> {
        if let Some(words) = &self.words {
            if self.srt.is_some() || self.path.is_some() {
                return Err(tool_error(
                    EXCLUSIVE_PARAMS,
                    "words : des mots et un texte `SubRip` ne se donnent pas ensemble",
                )
                .with_details(json!({ "parameter": "words" })));
            }
            return Ok(match words {
                WordsParams::Given(words) => Source::Words(words::srt(words)?),
                WordsParams::FromTrack(track) => Source::Track(track.clone()),
            });
        }
        match (&self.srt, &self.path) {
            (Some(_), Some(_)) => Err(tool_error(
                EXCLUSIVE_PARAMS,
                "srt : le texte et un fichier ne se donnent pas ensemble",
            )
            .with_details(json!({ "parameter": "srt" }))),
            (None, None) => Err(tool_error(
                MISSING_SOURCE,
                "srt : le texte `SubRip`, en clair ou par un fichier, est exigé",
            )
            .with_details(json!({ "parameter": "srt" }))),
            (Some(text), None) => Ok(Source::Text(text.clone())),
            (None, Some(path)) => Ok(Source::File(paths::checked(path, roots, "path")?)),
        }
    }
}

impl GetParams {
    /// L'étiquette de la piste demandée.
    ///
    /// # Errors
    ///
    /// `invalid_language` si la chaîne n'est pas une étiquette du
    /// sous-ensemble admis.
    pub(super) fn language(&self) -> Result<LanguageTag, ToolError> {
        language::read(&self.language, "language")
    }
}
