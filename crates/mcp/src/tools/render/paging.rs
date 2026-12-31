//! La pagination de `render_status` : sa page, sa borne, et son curseur.
//!
//! Séparé des paramètres des deux autres outils parce que c'est une autre
//! responsabilité — non un quota de lignes : `render_start` et
//! `render_cancel` ne paginent rien, et le curseur a sa propre grammaire,
//! ses propres refus et sa propre mesure de budget.
//!
//! Ce que le schéma ne sait pas exprimer est validé ici : un curseur est
//! opaque, `r:<identifiant>`, le dernier rendu de la page précédente, et
//! ce qui n'en a pas la forme est refusé par `invalid_cursor`.
//!
//! **`invalid_cursor` n'a pas ici le sens qu'il a dans `media_list`.** Un
//! curseur dont le rendu n'est plus listé n'est pas périmé : la file
//! promet un ordre total, stable, par identifiant croissant et
//! indépendant des états, et un identifiant ne ressert jamais. Reprendre
//! après une valeur marche donc que cette valeur désigne encore quelque
//! chose ou non — un rendu oublié par la rétention n'invalide rien, un
//! rendu soumis pendant la pagination porte un identifiant supérieur et
//! atterrit sur une page suivante. Ni saut, ni doublon. Seule une forme
//! forgée est refusée.
//!
//! **`limit` et `cursor` sont refusés à côté d'un `render_id`.** Une
//! exclusion mutuelle est exactement ce que `schemars` ne sait pas dire,
//! et deux paramètres sans effet sont deux paramètres dont l'agent croit
//! qu'ils en ont un. Le refus porte son propre code, `exclusive_params` :
//! `invalid_params` est la forme du refus de schéma réécrit — annonce
//! « paramètres hors schéma : », phrase de `serde`, `details` nul —, et
//! l'ADR 0007 § Erreurs veut que ce que l'outil valide lui-même refuse
//! par un code à lui.
//!
//! **Un `render_id` à `null` est refusé, non lu comme absent** (SV-493).
//! Absent, la question est « quels rendus ? » ; `null`, c'est presque
//! toujours l'identifiant d'un `render_start` refusé, recopié tel quel.
//! Le 25/12, un client a ainsi reçu la liste entière, vide, à chaque
//! interrogation, et a attendu quinze minutes un état qui ne pouvait pas
//! venir.

use rmcp::schemars;
use serde::{Deserialize, Deserializer};
use serde_json::json;
use svarog_render::RenderId;

use crate::error::adapter::{EXCLUSIVE_PARAMS, INVALID_CURSOR, INVALID_ID, INVALID_LIMIT};
use crate::error::{ToolError, text, tool_error};
use crate::tools::ids;

/// Combien de rendus une page porte quand l'agent ne le dit pas.
pub(super) const DEFAULT_LIMIT: u32 = 25;

/// Combien de rendus une page porte au plus.
///
/// **Ce n'est pas le plafond de 64 Kio qui fixe cette borne**, mais il
/// n'en est pas loin. Mesure faite (`tests/budget.rs`) : la ligne la plus
/// chère n'est pas un refus — aucune variante de `render::Error` ne porte
/// de `String` ni de `PathBuf`, et ses vingt-trois exemplaires pèsent
/// 226 octets au plus — mais un rendu **abouti**, dont le `file_name` est
/// recopié de l'`output` que l'agent a choisi. Identifiant de vingt
/// chiffres, nom de fichier de 255 caractères hors ASCII, deux temps en
/// deux écritures : 981 octets. Cinquante font 48 Kio, les trois quarts du
/// plafond ; soixante-six le toucheraient. Ce qui borne la page reste ce
/// que l'agent paie à la lire — cinquante états de rendu sont déjà plus
/// qu'il n'en examine d'un coup —, mais monter la borne demanderait de
/// refaire la mesure.
///
/// Le test du budget n'en est pas décoratif : il est le plafond, et il
/// tombe si la borne monte au-delà de ce qu'une ligne permet, ou si une
/// ligne grossit — la sienne est bâtie sur le nom de fichier le plus long
/// qu'un système accepte, et non sur les gabarits du domaine.
pub(super) const MAX_LIMIT: u32 = 50;

/// Le préfixe d'un curseur : ce qui le distingue d'un identifiant qu'un
/// agent recopierait à sa place.
const CURSOR_PREFIX: &str = "r:";

/// Ce que le schéma publie sous `default` (ADR 0007, « Pagination »), pour
/// que l'agent sache ce qu'il obtient sans le demander.
///
/// `schemars` seule la lit : c'est `page()` qui l'applique, et non `serde`
/// — voir le champ.
#[expect(
    clippy::unnecessary_wraps,
    reason = "serde exige le type du champ, et schemars publie ce qu'elle rend"
)]
fn default_limit() -> Option<u32> {
    Some(DEFAULT_LIMIT)
}

/// Paramètres de `render_status`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct StatusParams {
    /// Identifiant du rendu, tel que `render_start` l'a rendu ; absent,
    /// l'outil rend tous les rendus connus. `null` est refusé.
    #[serde(default, deserialize_with = "given")]
    #[schemars(with = "String")]
    pub(super) render_id: Named,
    /// Curseur de la page à lire, recopié tel quel du `next_cursor` de la
    /// page précédente ; absent pour la première page. Refusé à côté d'un
    /// `render_id`.
    #[serde(default)]
    pub(super) cursor: Option<String>,
    // La description est publiée telle quelle et coûte des tokens à
    // chaque `tools/list` : la phrase dit les bornes, `range` les rend
    // exécutables pour un client qui valide, et le pourquoi reste ici.
    /// Nombre de rendus par page, de 1 à 50 ; 25 par défaut. Refusé à
    /// côté d'un `render_id`.
    // La valeur par défaut est publiée par `schemars` mais **pas** posée
    // par `serde` : c'est `page()` qui l'applique. La laisser poser par
    // `serde` rendrait un `limit` absent indiscernable d'un `limit` donné,
    // et l'exclusion avec `render_id` refuserait alors tout appel nommant
    // un rendu — c'est le seul champ du crate où la distinction compte.
    #[serde(default)]
    #[schemars(default = "default_limit", range(min = 1, max = MAX_LIMIT))]
    pub(super) limit: Option<u32>,
}

/// La page que `render_status` doit rendre.
pub(super) struct Page {
    /// Le seul rendu demandé ; `None` les demande tous.
    pub(super) only: Option<RenderId>,
    /// Le dernier rendu de la page précédente ; la page commence après
    /// lui. `None` pour la première page.
    pub(super) after: Option<RenderId>,
    /// Combien de rendus la page porte au plus.
    pub(super) limit: usize,
}

impl StatusParams {
    /// La page demandée : le rendu nommé, le curseur relu, la limite
    /// jugée.
    ///
    /// # Errors
    ///
    /// `invalid_id` si `render_id` n'est pas la forme décimale d'un
    /// entier, ou s'il est `null` ; `exclusive_params` si `limit` ou `cursor` l'accompagne ;
    /// `invalid_limit` hors de 1..=50, sans rabattre en silence ;
    /// `invalid_cursor` pour un curseur forgé.
    pub(super) fn page(&self) -> Result<Page, ToolError> {
        let only = match &self.render_id {
            Named::Absent => None,
            Named::Null => return Err(null_render_id()),
            Named::Given(written) => Some(ids::read(written, "render_id")?),
        };
        if only.is_some()
            && let Some(parameter) = self.paging_parameter()
        {
            let message = format!("{parameter} : une page ne se demande pas avec un render_id");
            return Err(tool_error(EXCLUSIVE_PARAMS, message)
                .with_details(json!({ "parameter": parameter })));
        }
        let limit = self.limit.unwrap_or(DEFAULT_LIMIT);
        if limit == 0 || limit > MAX_LIMIT {
            let message = format!("limit : de 1 à {MAX_LIMIT} rendus par page");
            return Err(tool_error(INVALID_LIMIT, message).with_details(
                json!({ "parameter": "limit", "minimum": 1, "maximum": MAX_LIMIT }),
            ));
        }
        Ok(Page {
            only,
            after: self.cursor.as_deref().map(resume).transpose()?,
            // `try_from` n'échoue que sur une cible 16 bits, où `limit`,
            // borné à cinquante, tient de toute façon.
            limit: usize::try_from(limit).unwrap_or(usize::MAX),
        })
    }

    /// Le paramètre de pagination que l'appel porte, s'il y en a un.
    const fn paging_parameter(&self) -> Option<&'static str> {
        match (self.limit.is_some(), self.cursor.is_some()) {
            (true, _) => Some("limit"),
            (false, true) => Some("cursor"),
            (false, false) => None,
        }
    }
}

/// Ce que l'appel écrit sous `render_id` : rien, `null`, ou une chaîne.
/// `Option<String>` confondrait les deux premiers.
#[derive(Debug, Default)]
pub(super) enum Named {
    /// Le champ manque : tous les rendus.
    #[default]
    Absent,
    /// `null`, refusé par `page()`.
    Null,
    /// L'identifiant écrit, encore à relire.
    Given(String),
}

/// Un champ présent, `null` compris : `serde` n'appelle ceci que s'il est
/// écrit, et `#[serde(default)]` donne [`Named::Absent`] sinon.
fn given<'de, D: Deserializer<'de>>(given: D) -> Result<Named, D::Error> {
    Ok(Option::<String>::deserialize(given)?.map_or(Named::Null, Named::Given))
}

/// Le refus d'un `render_id` à `null`.
fn null_render_id() -> ToolError {
    tool_error(
        INVALID_ID,
        "render_id : null ne nomme aucun rendu ; sans render_id, l'outil les rend tous",
    )
    .with_details(json!({ "parameter": "render_id" }))
}

/// Le curseur qui reprend après le rendu `id` : ce que `next_cursor`
/// porte, et que l'agent recopie sans le lire.
pub(super) fn cursor(id: RenderId) -> String {
    // Par la même porte que le reste du crate (`error::text`) : deux
    // grammaires pour une valeur que l'agent recopie d'une réponse dans un
    // paramètre en feraient deux valeurs. Le repli est hors d'atteinte —
    // un `RenderId` s'écrit comme l'entier qu'il enveloppe et rien
    // d'autre —, et un curseur vide est le seul qui ne reprenne nulle
    // part : `resume` le refuse par `invalid_cursor`, ce qui est plus
    // honnête qu'un `r:0`, lequel rendrait la première page une seconde
    // fois et ferait boucler l'agent qui recopie `next_cursor`.
    let written = text(id);
    format!("{CURSOR_PREFIX}{}", written.as_str().unwrap_or_default())
}

/// Le rendu après lequel un curseur reprend.
fn resume(cursor: &str) -> Result<RenderId, ToolError> {
    cursor
        .strip_prefix(CURSOR_PREFIX)
        .and_then(|rank| ids::read::<RenderId>(rank, "cursor").ok())
        .ok_or_else(|| {
            tool_error(
                INVALID_CURSOR,
                "cursor : curseur forgé ou d'une autre page que celles de cet outil",
            )
            .with_details(json!({ "parameter": "cursor" }))
        })
}
