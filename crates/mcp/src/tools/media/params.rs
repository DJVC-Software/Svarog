//! Les paramètres des outils du domaine `media` : `snake_case`,
//! `deny_unknown_fields`, une description par champ (ADR 0007).
//!
//! Ce que le schéma ne sait pas exprimer — la forme d'un identifiant,
//! celle d'un curseur — est déclaré `string` et validé ici, par les règles
//! de l'ADR et par elles seules :
//!
//! - un identifiant est la forme décimale d'un `u64`, telle que le domaine
//!   l'écrit : que des chiffres, et pas de zéro en tête, parce que `"007"`
//!   n'est pas l'écriture de `7` et qu'une seconde écriture serait une
//!   seconde valeur à comparer. Ce que l'agent recopie d'une réponse passe
//!   toujours ; ce qu'il forge est refusé par `invalid_id` ;
//! - un curseur est opaque : sa grammaire est écrite et relue ici, et
//!   nulle part ailleurs. `m:<identifiant>` — le dernier média de la page
//!   précédente. Ce qui n'en a pas la forme est refusé par
//!   `invalid_cursor` ; ce qui l'a mais ne désigne plus rien est périmé, et
//!   c'est l'outil qui le voit, sur l'index (`media.rs`).
//!
//! Le nom du paramètre fautif part dans `details` : c'est ce que l'agent
//! corrige.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_timeline::MediaId;

use crate::error::adapter::{INVALID_CURSOR, INVALID_ID, INVALID_LIMIT};
use crate::error::{ToolError, tool_error};
use crate::tools::paths::ToolPath;
use crate::tools::rhythm::SnapTo;

use super::placed::CutsParams;
use super::transition::DefaultTransitionParams;

/// Combien de médias une page porte quand l'agent ne le dit pas.
///
/// Cinquante lignes tiennent très au large sous les 64 Kio d'une réponse
/// (ADR 0007), et un projet de cinquante médias se lit d'un appel.
pub(super) const DEFAULT_LIMIT: u32 = 50;

/// Ce que le schéma publie sous `default`, et ce que `serde` met quand
/// `limit` est absent.
///
/// L'ADR 0007 (« Pagination ») demande que la valeur par défaut soit
/// *dans le schéma* : `#[serde(default)]` seul y écrirait `null`, qui ne
/// nomme aucune valeur.
#[expect(
    clippy::unnecessary_wraps,
    reason = "serde exige le type du champ, et schemars publie ce qu'elle rend"
)]
fn default_limit() -> Option<u32> {
    Some(DEFAULT_LIMIT)
}

/// Combien de médias une page porte au plus.
///
/// Une ligne coûte moins de 450 octets quand tout y est au plus long : un
/// identifiant de vingt chiffres, un nom de fichier de 255 caractères —
/// ce qu'un composant de chemin admet —, une durée sous ses deux formes.
/// Cent de ces lignes tiennent sous les 64 Kio d'une réponse avec de la
/// marge, et un test les mesure (`tests/listing.rs`). Un nom hors ASCII
/// pèse jusqu'à trois octets par caractère : une page pleine de tels noms
/// dépasserait, et c'est le refus `response_too_large` qui le dirait
/// (`media.rs`), à charge pour l'agent de demander une page plus courte.
pub(super) const MAX_LIMIT: u32 = 100;

/// Le préfixe d'un curseur : ce qui le distingue d'un identifiant qu'un
/// agent recopierait à sa place.
const CURSOR_PREFIX: &str = "m:";

/// Paramètres de `media_import`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportParams {
    /// Chemin du fichier à importer : absolu, dans la forme de l'OS du
    /// serveur, sous une racine autorisée du serveur. Une suite d'images
    /// se donne par son motif ou son dossier ; sans `generate`.
    #[serde(default)]
    pub(super) path: Option<ToolPath>,
    /// Un son à générer par un fournisseur branché dans la fenêtre, au
    /// lieu de `path` (SV-472), rangé à côté du projet puis importé.
    #[serde(default)]
    pub(super) generate: Option<super::generate::GenerateParams>,
    /// Au lieu de `path` (SV-489) : les sons d'un dossier rangés dans la
    /// bibliothèque de bruitages, comme variantes d'un nom qu'`add_sfx`
    /// pose ensuite ; rien n'entre au projet, aucun n'est requis.
    #[serde(default)]
    pub(super) sfx_library: Option<super::shelve::ShelfParams>,
    /// Au lieu de `path` (SV-512) : un média généré par une extension
    /// activée dans Réglages, posé comme une recette, ou réglé par son
    /// `media_id`, puis généré en arrière-plan.
    #[serde(default)]
    pub(super) recipe: Option<super::recipe::RecipeParams>,
    /// Cadence d'une suite d'images, fraction `"num/den"` : `"24/1"`.
    /// Celle de la timeline sans elle ; refusée pour un fichier, qui porte
    /// la sienne.
    #[serde(default)]
    pub(super) frame_rate: Option<String>,
    /// Piste où poser le média aussitôt importé, par son nom exact
    /// (SV-474) : un clip qui le joue en entier, à `at`, par-dessus ce qui
    /// s'y trouve. Aucune pose sans elle.
    #[serde(default)]
    pub(super) track: Option<String>,
    /// Instant de la pose sur la piste, avec `track` ; `"0"` par défaut.
    #[serde(default)]
    pub(super) at: Option<String>,
    /// Les plans du média, avec `track` (SV-474) : les instants de sa
    /// source où un plan finit et le suivant commence, en liste
    /// (`["4", "8.5"]`) ou dans un fichier JSON dont on donne le chemin
    /// (une liste, en chaînes ou en secondes, ou `{"cuts": [...]}`). Un
    /// clip par plan, bout à bout, que `created_clip_ids` rend dans
    /// l'ordre ; une transition s'y pose ensuite, ou d'emblée par
    /// `default_transition`.
    #[serde(default)]
    pub(super) cuts: Option<CutsParams>,
    /// Une transition sur chaque coupe de `cuts`, avec lui (SV-490),
    /// dans le même pas d'historique que la pose : un `timeline_undo`
    /// défait les plans et leurs transitions. `transitions_set` dit
    /// combien en sont posées.
    #[serde(default)]
    pub(super) default_transition: Option<DefaultTransitionParams>,
    /// L'aimant de la pose et des coupes, avec `track`, comme dans
    /// `timeline_edit` : `frame` arrondit chaque temps hors trame à la
    /// trame la plus proche.
    #[serde(default)]
    pub(super) snap: Option<SnapTo>,
}

/// Paramètres de `media_list`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListParams {
    /// Curseur de la page à lire, recopié tel quel du `next_cursor` de la
    /// page précédente ; absent pour la première page.
    #[serde(default)]
    pub(super) cursor: Option<String>,
    // La description est publiée telle quelle et coûte des tokens à chaque
    // `tools/list` : la phrase dit les bornes, `range` les rend
    // exécutables pour un client qui valide, et le pourquoi reste ici.
    /// Nombre de médias par page, de 1 à 100 ; 50 par défaut.
    #[serde(default = "default_limit")]
    #[schemars(range(min = 1, max = MAX_LIMIT))]
    pub(super) limit: Option<u32>,
    /// `sfx` : les bruitages que `add_sfx` pose, par nom, avec leurs
    /// variantes, au lieu des médias du projet ; sans projet ouvert.
    #[serde(default)]
    pub(super) library: Option<super::sfx::Library>,
    /// Vrai : les seuls médias générés, chacun avec son état sous
    /// `generated`.
    #[serde(default)]
    pub(super) generated: bool,
    /// Vrai : la ligne d'un bloc imbriqué porte aussi son contenu,
    /// nested.content, ses pistes et ses clips tels que le fichier de
    /// projet les écrit (SV-526). Faux par défaut.
    #[serde(default)]
    pub(super) nested_content: bool,
}

/// Paramètres de `media_info`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct InfoParams {
    /// Identifiant du média, forme décimale de son entier : `"12"`.
    pub(super) media_id: String,
}

/// La page que `media_list` doit rendre : par où reprendre, et combien.
pub(super) struct Page {
    /// Le dernier média de la page précédente ; la page commence après
    /// lui. `None` pour la première page.
    pub(super) after: Option<MediaId>,
    /// Combien de médias la page porte au plus.
    pub(super) limit: usize,
}

impl InfoParams {
    /// Le média demandé.
    ///
    /// # Errors
    ///
    /// `invalid_id` si `media_id` n'est pas la forme décimale d'un entier.
    pub(super) fn id(&self) -> Result<MediaId, ToolError> {
        media_id(&self.media_id)
    }
}

impl ListParams {
    /// La page demandée, curseur relu et limite jugée.
    ///
    /// # Errors
    ///
    /// `invalid_cursor` si `cursor` n'a pas la forme qu'écrit
    /// [`cursor`] ; `invalid_limit` si `limit` est hors de 1..=100, sans
    /// rabattre en silence.
    pub(super) fn page(&self) -> Result<Page, ToolError> {
        let after = self.cursor.as_deref().map(resume).transpose()?;
        let limit = self.limit.unwrap_or(DEFAULT_LIMIT);
        if limit == 0 || limit > MAX_LIMIT {
            let message = format!("limit : de 1 à {MAX_LIMIT} médias par page");
            return Err(tool_error(INVALID_LIMIT, message).with_details(
                json!({ "parameter": "limit", "minimum": 1, "maximum": MAX_LIMIT }),
            ));
        }
        Ok(Page {
            after,
            // `try_from` n'échoue que sur une cible 16 bits, où `limit`,
            // borné à cent, tient de toute façon.
            limit: usize::try_from(limit).unwrap_or(usize::MAX),
        })
    }
}

/// Le curseur qui reprend après le média `id` : ce que `next_cursor`
/// porte, et que l'agent recopie sans le lire.
pub(super) fn cursor(id: MediaId) -> String {
    format!("{CURSOR_PREFIX}{}", raw(id))
}

/// Le média après lequel un curseur reprend.
fn resume(cursor: &str) -> Result<MediaId, ToolError> {
    cursor
        .strip_prefix(CURSOR_PREFIX)
        .and_then(decimal)
        .and_then(identifier)
        .ok_or_else(|| {
            refused(
                INVALID_CURSOR,
                "cursor : curseur forgé ou d'une autre page que celles de cet outil",
                "cursor",
            )
        })
}

/// L'identifiant que porte `text`, forme décimale d'un entier.
pub(super) fn media_id(text: &str) -> Result<MediaId, ToolError> {
    decimal(text).and_then(identifier).ok_or_else(|| {
        refused(
            INVALID_ID,
            "media_id : la forme décimale de l'entier d'un média est attendue",
            "media_id",
        )
    })
}

/// L'entier qu'un identifiant décimal écrit : que des chiffres, et pas de
/// zéro en tête — `"0"` est le seul à en commencer un.
fn decimal(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let canonical = digits && (text.len() == 1 || !text.starts_with('0'));
    canonical.then(|| text.parse().ok()).flatten()
}

/// L'identifiant du domaine sur cet entier, par la forme qu'il sérialise :
/// l'entier nu (ADR 0005). C'est la réciproque de
/// [`text`](crate::error::text), qui écrit les identifiants des réponses.
fn identifier(raw: u64) -> Option<MediaId> {
    serde_json::from_value(Value::Number(raw.into())).ok()
}

/// L'entier d'un identifiant, tel qu'il se sérialise.
fn raw(id: MediaId) -> u64 {
    // Un `MediaId` s'écrit comme l'entier qu'il enveloppe et rien d'autre ;
    // zéro, qu'aucun échec ne donne, serait un curseur que l'outil
    // refuserait lui-même à la page suivante.
    serde_json::to_value(id)
        .ok()
        .and_then(|value| value.as_u64())
        .unwrap_or_default()
}

/// Un refus de la frontière : son code, son message, et le paramètre
/// fautif dans les détails (ADR 0007).
pub(super) fn refused(
    code: &'static str,
    message: impl Into<String>,
    parameter: &str,
) -> ToolError {
    tool_error(code, message).with_details(json!({ "parameter": parameter }))
}
