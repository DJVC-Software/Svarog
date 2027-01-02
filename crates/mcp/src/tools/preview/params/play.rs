//! Les paramètres de l'op `play` (SV-366) : c'est le projet ouvert qui se
//! lit, ou le contenu d'un de ses blocs (SV-551).

use rmcp::schemars;
use serde::Deserialize;
use svarog_project::LanguageTag;
use svarog_timeline::{MediaId, Timecode};

use crate::error::ToolError;
use crate::tools::{language, time};

use super::block;

/// Paramètres de l'op `play`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::preview) struct PlayParams {
    /// Instant d'où la lecture part, « num/den » ou « HH:MM:SS.mmm » : le
    /// morceau qui le contient se rend le premier, puis le son, les
    /// morceaux qui suivent, et ceux d'avant. Absent, le début.
    #[serde(default)]
    pub(in crate::tools::preview) from: Option<String>,
    /// Vrai : le son se mixe chez qui lit (SV-469). Rien du son entier ne
    /// se rend ; la réponse donne `sources`, le son de chaque média qu'un
    /// clip mixable lit, décodé en WAV 48 kHz stéréo, et `stem`, le son
    /// des seuls clips qui ne se mixent pas (effets, vitesse, envers,
    /// ducking, fondu croisé). Faux par défaut.
    #[serde(default)]
    pub(in crate::tools::preview) live: bool,
    /// Vrai : les titres se dessinent chez qui lit (SV-470). Les morceaux
    /// de l'image se rendent sans les calques texte, et changer un titre
    /// n'en rend aucun ; la réponse donne `texts`, les calques qui restent
    /// dans l'image, chacun avec sa raison (`typewriter`). Faux par défaut.
    #[serde(default)]
    pub(in crate::tools::preview) live_text: bool,
    /// Étiquette de langue des sous-titres que qui lit dessine lui-même
    /// (SV-479), avec `subtitle_cues`. Absent, aucun sous-titre dans
    /// l'image.
    #[serde(default)]
    pub(in crate::tools::preview) subtitle_language: Option<String>,
    /// Les rangs, à partir de 0 dans l'ordre du fichier, des répliques de
    /// `subtitle_language` que qui lit ne sait pas dessiner : incrustées,
    /// elles entrent dans les morceaux qu'elles touchent, et la réponse
    /// les nomme dans `subtitles`. Vide par défaut.
    #[serde(default)]
    pub(in crate::tools::preview) subtitle_cues: Vec<usize>,
    /// Le bloc imbriqué dont le contenu se lit à la place de la timeline
    /// du projet (SV-551), forme décimale de son `media_id` : ses pistes,
    /// depuis zéro, telles que `timeline_inspect {block}` les rend. Refusé
    /// avec `subtitle_language`, les sous-titres étant ceux du projet.
    #[serde(default)]
    pub(in crate::tools::preview) block: Option<String>,
}

impl PlayParams {
    /// La langue des répliques que l'image doit porter, et leurs rangs ;
    /// `None` sans langue ou sans réplique.
    ///
    /// # Errors
    ///
    /// `invalid_language` pour une étiquette hors du sous-ensemble admis.
    pub(in crate::tools::preview) fn served(
        &self,
    ) -> Result<Option<(LanguageTag, Vec<usize>)>, ToolError> {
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
    pub(in crate::tools::preview) fn from(&self) -> Result<Timecode, ToolError> {
        self.from
            .as_deref()
            .map_or(Ok(Timecode::ZERO), |from| time::read(from, "from"))
    }

    /// Le bloc dont le contenu se lit, s'il en est nommé un.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur un identifiant mal écrit ; `exclusive_params` avec
    /// `subtitle_language`.
    pub(in crate::tools::preview) fn block(&self) -> Result<Option<MediaId>, ToolError> {
        let beside = [("subtitle_language", self.subtitle_language.is_some())];
        block::read(self.block.as_deref(), &beside)
    }
}
