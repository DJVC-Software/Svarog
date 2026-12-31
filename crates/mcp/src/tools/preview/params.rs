//! Les paramètres de `preview` : une op par appel, que `op` discrimine
//! (ADR 0007 § Nommage). `frame` et `play` (SV-366) ici ; `sheet`, la
//! planche d'un intervalle, viendra avec SV-150 sous le même nom d'outil.
//!
//! Ce que le schéma ne sait pas dire est jugé ici : la forme d'un temps
//! (`invalid_time`, `tools/time.rs`) et celle d'un identifiant de média
//! (`invalid_id`, `tools/ids.rs`).
//!
//! **Ce qu'on regarde se nomme `media_id`, et son absence est la
//! timeline.** Le ticket écrivait `source?: timeline | media_id` ; l'ADR
//! 0007 § Identifiants veut qu'un paramètre qui désigne une entité par son
//! identifiant se nomme `<famille>_id`, et `timeline_edit` publie déjà un
//! `source` d'une autre forme — un objet `{ media_id, start, duration }` —
//! qu'un agent recopierait ici pour se faire refuser. Le média se désigne
//! donc comme dans `media_info`, par l'identifiant que l'agent recopie
//! d'une réponse de `media_import` ou de `media_list`.
//!
//! **Les trois tailles sont des largeurs sur la timeline, des classes sur
//! un média.** Une timeline se regarde dans le cadre du projet, en pixels
//! (`FrameScale`) : `small` = 480 et `large` = 1280 sont ceux du ticket,
//! `medium` = 960 — sur un cadre 16:9, 960 × 540, ce qu'un proxy de 540
//! lignes couvre encore (SV-287). Un média n'a que les trois classes de
//! [`FrameSource`](svarog_media::FrameSource), calculées sur sa source :
//! 320 colonnes, 540 lignes, sa résolution. La réponse dit les dimensions
//! rendues ; l'agent n'a pas à les déduire.

use std::num::NonZeroU32;
use std::path::PathBuf;

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_media::FrameSize;
use svarog_project::LanguageTag;
use svarog_render::FrameScale;
use svarog_timeline::{MediaId, Timecode};

use crate::error::adapter::EXCLUSIVE_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::roots::Roots;
use crate::tools::paths::{self, ToolPath};
use crate::tools::{ids, language, time};

/// Largeur de l'image `small` d'une timeline.
const SMALL: NonZeroU32 = match NonZeroU32::new(480) {
    Some(width) => width,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Largeur de l'image `medium` d'une timeline.
const MEDIUM: NonZeroU32 = match NonZeroU32::new(960) {
    Some(width) => width,
    None => unreachable!(),
};

/// Largeur de l'image `large` d'une timeline.
const LARGE: NonZeroU32 = match NonZeroU32::new(1_280) {
    Some(width) => width,
    None => unreachable!(),
};

/// Paramètres de `preview`.
// `schemars` écrit un `oneOf` d'objets sans `type` à la racine ; la
// spécification MCP veut que tout `inputSchema` porte `"type": "object"`,
// et `described_tool` refuse le schéma sans lui. Comme pour
// `timeline_edit`, la seule forme est un objet.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(extend("type" = "object"))]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PreviewParams {
    /// L'image d'un instant : la trame de la timeline telle que le rendu
    /// la produira, ou celle d'un média seul.
    Frame(FrameParams),
    /// Le montage entier, rendu par morceaux pour être lu, et ce qu'il
    /// en reste à rendre (SV-366, SV-454, `play.rs`).
    Play(PlayParams),
}

/// Paramètres de l'op `play` : c'est le projet ouvert qui se lit.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PlayParams {
    /// Instant d'où la lecture part, « num/den » ou « HH:MM:SS.mmm » : le
    /// morceau qui le contient se rend le premier, puis le son, les
    /// morceaux qui suivent, et ceux d'avant. Absent, le début.
    #[serde(default)]
    pub(super) from: Option<String>,
    /// Vrai : le son se mixe chez qui lit (SV-469). Rien du son entier ne
    /// se rend ; la réponse donne `sources`, le son de chaque média qu'un
    /// clip mixable lit, décodé en WAV 48 kHz stéréo, et `stem`, le son
    /// des seuls clips qui ne se mixent pas (effets, vitesse, envers,
    /// ducking, fondu croisé). Faux par défaut.
    #[serde(default)]
    pub(super) live: bool,
    /// Vrai : les titres se dessinent chez qui lit (SV-470). Les morceaux
    /// de l'image se rendent sans les calques texte, et changer un titre
    /// n'en rend aucun ; la réponse donne `texts`, les calques qui restent
    /// dans l'image, chacun avec sa raison (`typewriter`). Faux par défaut.
    #[serde(default)]
    pub(super) live_text: bool,
    /// Étiquette de langue des sous-titres que qui lit dessine lui-même
    /// (SV-479), avec `subtitle_cues`. Absent, aucun sous-titre dans
    /// l'image.
    #[serde(default)]
    pub(super) subtitle_language: Option<String>,
    /// Les rangs, à partir de 0 dans l'ordre du fichier, des répliques de
    /// `subtitle_language` que qui lit ne sait pas dessiner : incrustées,
    /// elles entrent dans les morceaux qu'elles touchent, et la réponse
    /// les nomme dans `subtitles`. Vide par défaut.
    #[serde(default)]
    pub(super) subtitle_cues: Vec<usize>,
}

impl PlayParams {
    /// La langue des répliques que l'image doit porter, et leurs rangs ;
    /// `None` sans langue ou sans réplique.
    ///
    /// # Errors
    ///
    /// `invalid_language` pour une étiquette hors du sous-ensemble admis.
    pub(super) fn served(&self) -> Result<Option<(LanguageTag, Vec<usize>)>, ToolError> {
        let Some(written) = self.subtitle_language.as_deref() else {
            return Ok(None);
        };
        let language = language::read(written, "subtitle_language")?;
        Ok((!self.subtitle_cues.is_empty()).then(|| (language, self.subtitle_cues.clone())))
    }

    /// L'instant d'où la lecture part.
    ///
    /// # Errors
    ///
    /// `invalid_time` si `from` n'est d'aucune des formes de l'ADR 0007.
    pub(super) fn from(&self) -> Result<Timecode, ToolError> {
        self.from
            .as_deref()
            .map_or(Ok(Timecode::ZERO), |from| time::read(from, "from"))
    }
}

/// Paramètres de l'op `frame`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct FrameParams {
    /// Instant à voir, « num/den » ou « HH:MM:SS.mmm » : la trame qui le
    /// contient, sur la grille de la timeline, ou sur celle du média que
    /// nomme `media_id` ; `at` de la réponse dit l'instant de cette trame.
    pub(super) at: String,
    /// Taille de l'image ; `small` par défaut.
    #[serde(default)]
    pub(super) size: Option<Size>,
    /// Le média à regarder seul, sans montage : son identifiant, forme
    /// décimale de son entier, `"12"`. Absent, la timeline du projet
    /// ouvert.
    #[serde(default)]
    pub(super) media_id: Option<String>,
    /// Chemin absolu, sous une racine ou le dossier temporaire du serveur,
    /// où écrire l'image en PNG au cadre entier du projet (SV-448) : `size` est alors ignoré, et la réponse
    /// ne porte pas de bloc image. Timeline seulement : refusé par
    /// `exclusive_params` avec `media_id`. Un fichier présent est remplacé.
    #[serde(default)]
    pub(super) output: Option<ToolPath>,
    /// Étiquette de langue (« fr », « pt-BR ») des sous-titres que le
    /// projet attache, comme pour `render_start` (SV-455) : incrustés,
    /// l'image les porte comme l'export ; livrés à côté, elle ne porte
    /// rien. Absent, aucun sous-titre. Timeline seulement : refusé par
    /// `exclusive_params` avec `media_id`.
    #[serde(default)]
    pub(super) subtitle_language: Option<String>,
}

/// La taille d'une image ; un cadre ou une source plus petits ne sont
/// jamais agrandis.
#[derive(Debug, Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Size {
    /// Timeline : 480 pixels de large, la hauteur au rapport du cadre du
    /// projet. Média : 320 pixels de large.
    #[default]
    Small,
    /// Timeline : 960 pixels de large. Média : 540 pixels de haut.
    Medium,
    /// Timeline : 1280 pixels de large. Média : sa résolution.
    Large,
}

/// Ce qu'on regarde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// La timeline du projet ouvert, montée.
    Timeline,
    /// Un média de son index, seul.
    Media(MediaId),
}

/// L'appel, jugé : plus une seule chaîne à relire.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wanted {
    /// L'instant demandé, tel quel : il se cale sur la trame qui le
    /// contient au moteur pour la timeline, sur la grille du média sinon
    /// (`medium.rs`).
    pub(super) at: Timecode,
    /// La taille demandée.
    pub(super) size: Size,
    /// Ce qu'on regarde.
    pub(super) source: Source,
}

impl FrameParams {
    /// L'appel jugé.
    ///
    /// # Errors
    ///
    /// `invalid_time` si `at` n'est d'aucune des deux formes de l'ADR
    /// 0007 ; `invalid_id` si `media_id` n'est pas la forme décimale d'un
    /// identifiant.
    pub(super) fn wanted(&self) -> Result<Wanted, ToolError> {
        let at = time::read(&self.at, "at")?;
        let source = match self.media_id.as_deref() {
            None => Source::Timeline,
            Some(id) => Source::Media(ids::read(id, "media_id")?),
        };
        Ok(Wanted {
            at,
            size: self.size.unwrap_or_default(),
            source,
        })
    }
}

impl FrameParams {
    /// Le fichier où écrire l'image, s'il est demandé.
    ///
    /// # Errors
    ///
    /// `exclusive_params` avec `media_id` : seule la trame de la timeline
    /// s'enregistre ; `path_outside_roots` hors des racines.
    pub(super) fn output(&self, roots: &Roots) -> Result<Option<PathBuf>, ToolError> {
        let Some(output) = &self.output else {
            return Ok(None);
        };
        if self.media_id.is_some() {
            return Err(tool_error(
                EXCLUSIVE_PARAMS,
                "output enregistre la trame de la timeline : media_id ne l'accompagne pas",
            )
            .with_details(json!({ "parameter": "media_id" })));
        }
        Ok(Some(paths::output(output, roots, "output")?.into_path()))
    }
}

impl FrameParams {
    /// La langue des sous-titres que l'image porte, si l'appel en nomme
    /// une.
    ///
    /// # Errors
    ///
    /// `exclusive_params` avec `media_id` : un média seul n'a pas de
    /// sous-titres ; `invalid_language` pour une étiquette hors du
    /// sous-ensemble admis.
    pub(super) fn subtitle_language(&self) -> Result<Option<LanguageTag>, ToolError> {
        let Some(written) = self.subtitle_language.as_deref() else {
            return Ok(None);
        };
        if self.media_id.is_some() {
            return Err(tool_error(
                EXCLUSIVE_PARAMS,
                "subtitle_language incruste sur la timeline : media_id ne l'accompagne pas",
            )
            .with_details(json!({ "parameter": "media_id" })));
        }
        Ok(Some(language::read(written, "subtitle_language")?))
    }
}

impl Size {
    /// La largeur de l'image d'une timeline, dans le cadre du projet.
    pub(super) const fn scale(self) -> FrameScale {
        FrameScale::Width(match self {
            Self::Small => SMALL,
            Self::Medium => MEDIUM,
            Self::Large => LARGE,
        })
    }

    /// La classe de l'image d'un média.
    pub(super) const fn class(self) -> FrameSize {
        match self {
            Self::Small => FrameSize::Thumbnail,
            Self::Medium => FrameSize::Proxy,
            Self::Large => FrameSize::Native,
        }
    }
}
