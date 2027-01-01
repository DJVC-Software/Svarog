//! `timeline_undo` et `timeline_redo` : les deux sens de l'historique.
//!
//! Un module pour les deux outils : ils ne diffèrent que par la direction,
//! et deux fichiers dupliqueraient la pré-vérification, qui est tout ce
//! qu'ils font avant d'appeler le domaine.
//!
//! **Le compte de pas est vérifié avant la commande, jamais pendant.**
//! `steps` est lu sur [`ProjectService::editor`], en lecture, et refusé
//! entier s'il dépasse ce que l'historique porte : une boucle qui
//! s'arrêterait au premier refus aurait déjà écrit les pas précédents, et
//! l'agent aurait un état qu'il n'a demandé ni tout entier ni pas du tout.
//! Deux conséquences suivent. La première est que `timeline_undo { steps: 3 }`
//! n'est pas trois `timeline_undo { steps: 1 }` quand moins de trois sont
//! disponibles : le premier refuse sans rien écrire, les seconds écrivent
//! deux fois puis refusent. La seconde est que les trois refus de ces
//! outils sortent **plats** — ils ne passent pas par
//! [`ProjectService::command`], dont l'enveloppe niche sous `command` ce que
//! le domaine a refusé (`timeline_edit`).
//!
//! **Ce que la garde ne promet pas.** Elle compte les pas avant d'entrer ;
//! elle ne promet pas que le parcours aille à son terme. Un refus peut donc
//! tomber sur des pas déjà défaits, et de cela un seul cas est joignable :
//! la **sauvegarde automatique**, que [`ProjectService::command`] pose
//! *après* l'écriture et dont l'échec (`json`, `unwritable`) refuse une
//! timeline qui a pourtant bougé. Le refus porte alors sous
//! `details.walked` ce qui a été parcouru : `timeline_inspect` en dit le
//! rang et les deux noms au sommet (SV-269), non la liste des pas que cet
//! appel-ci a faits. L'autre cas —
//! un inverse gardé qui refuserait de s'appliquer — est tenu par le
//! domaine sans être garanti par un type : écart consigné, non masqué.
//!
//! **Pas de plafond publié pour `steps`.** Le vrai plafond est la
//! profondeur gardée de l'historique, fixée au câblage du binaire
//! (`cmd/svarog-mcp/src/project.rs`), hors de portée de ce crate : la
//! recopier dans le schéma ferait mentir le contrat le jour où le binaire
//! change. Cette profondeur est **bornée** : passé elle, le plus ancien pas
//! est oublié, et `history_position` plafonne. Un historique épuisé par
//! l'oubli et un projet qu'aucune écriture n'a touché rendent donc le même
//! couple — rang nul, puis `nothing_to_undo` —, ce que les deux
//! descriptions disent, faute que le domaine compte ce qu'il oublie.

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::{Map, Value, json};
use svarog_timeline::{EditKind, Editor, Error};

use crate::error::adapter::TOO_MANY_STEPS;
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;

use self::params::StepsParams;

mod annexed;
pub(super) mod kind;
mod params;
mod report;
#[cfg(test)]
mod tests;

/// Le nom de l'outil (ADR 0007, `domaine_action`).
pub(super) const UNDO: &str = "timeline_undo";

/// Le nom de l'outil (ADR 0007, `domaine_action`).
pub(super) const REDO: &str = "timeline_redo";

const UNDO_DESCRIPTION: &str = "Défait les dernières opérations écrites sur la timeline du projet \
    ouvert, de la plus récente à la plus ancienne. Rend le nom de chacune dans undone, dans \
    l'ordre où elles sont parcourues — la plus récente d'abord —, les deux rangs de l'historique \
    et la durée après. Refusé entier, sans rien écrire, si steps dépasse ce qui reste à défaire ; \
    un historique vide de ce côté est un refus à part, qui n'annonce aucun compte à redemander. \
    Un refus d'une autre cause peut tomber après coup : il porte alors dans details.walked ce qui \
    a été défait. La profondeur gardée est bornée et les écritures les plus anciennes en sont \
    oubliées : elles ne se défont plus, et history_position à 0 ne dit donc pas que la timeline \
    est celle de l'ouverture. Refusé si aucun projet n'est ouvert.";

const REDO_DESCRIPTION: &str = "Refait les dernières opérations défaites sur la timeline du projet \
    ouvert, à l'identique, mêmes identifiants. Rend le nom de chacune dans redone, dans l'ordre \
    où elles sont rejouées — la plus anciennement défaite d'abord —, les deux rangs de \
    l'historique et la durée après. Refusé entier, sans rien écrire, si steps dépasse ce qui \
    reste à refaire ; un historique vide de ce côté est un refus à part, qui n'annonce aucun \
    compte à redemander. Un refus d'une autre cause peut tomber après coup : il porte alors dans \
    details.walked ce qui a été refait. Refusé si aucun projet n'est ouvert. Une écriture ferme \
    ce qui pouvait se refaire.";

/// Le sens dans lequel l'historique est parcouru.
#[derive(Debug, Clone, Copy)]
enum Way {
    Undo,
    Redo,
}

impl Way {
    /// Le nom du champ qui porte la liste des opérations, dans la réponse.
    const fn field(self) -> &'static str {
        match self {
            Self::Undo => "undone",
            Self::Redo => "redone",
        }
    }

    /// Ce qui reste à parcourir dans ce sens.
    fn available(self, editor: &Editor) -> usize {
        match self {
            Self::Undo => editor.history_position(),
            Self::Redo => editor.redo_position(),
        }
    }

    /// Le refus du domaine quand il n'y a rien à parcourir dans ce sens :
    /// les deux codes que la table publie sans qu'aucun appel ne les
    /// atteignait jusqu'ici.
    fn nothing(self) -> ToolError {
        match self {
            Self::Undo => Error::from(svarog_timeline::HistoryError::NothingToUndo),
            Self::Redo => Error::from(svarog_timeline::HistoryError::NothingToRedo),
        }
        .into()
    }
}

/// Les routes des deux outils de l'historique.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(super) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![
        ToolRoute::new(
            described_tool::<StepsParams>(UNDO, UNDO_DESCRIPTION)?,
            SvarogServer::timeline_undo,
        ),
        ToolRoute::new(
            described_tool::<StepsParams>(REDO, REDO_DESCRIPTION)?,
            SvarogServer::timeline_redo,
        ),
    ])
}

/// Ce qu'un parcours a rencontré : le nom de chaque opération, dans
/// l'ordre où il l'a parcourue, et l'état que chaque pas d'annexe laisse à
/// remettre hors de la timeline (SV-513, `annexed.rs`).
#[derive(Default)]
struct Walked {
    names: Vec<&'static str>,
    annexes: Vec<String>,
}

/// Parcourt `steps` pas de l'historique dans le sens `way` et pousse dans
/// `walked` le nom de chaque opération, dans l'ordre où elle est
/// parcourue : la plus récente d'abord pour un défait, la plus anciennement
/// défaite d'abord pour un refait — le domaine dépile d'un côté ce qu'il a
/// empilé de l'autre, et les deux sens ne se lisent pas dans le même ordre.
///
/// `walked` appartient à l'appelant : un vecteur rendu serait emporté par
/// le refus, et c'est au refus que les noms déjà parcourus comptent, les
/// pas correspondants étant écrits.
///
/// # Errors
///
/// Ce que le domaine refuse d'un pas ; les pas déjà parcourus restent
/// écrits, l'appelant ayant vérifié le compte avant d'entrer.
fn step_names(
    editor: &mut Editor,
    steps: usize,
    way: Way,
    walked: &mut Walked,
) -> Result<(), Error> {
    for _ in 0..steps {
        let (done, annex) = match way {
            Way::Undo => (editor.undo()?, editor.undone_annex()),
            Way::Redo => (editor.redo()?, editor.redone_annex()),
        };
        let mut name = kind::name(done);
        if done == EditKind::Annex {
            // Un geste fait dans un bloc s'est écrit en lot (SV-526).
            if annex.is_some_and(svarog_project::is_block_note) {
                name = "batch";
            }
            walked.annexes.extend(annex.map(str::to_owned));
        }
        walked.names.push(name);
    }
    Ok(())
}

impl SvarogServer {
    /// `timeline_undo` : les dernières opérations défaites, et leurs noms.
    fn timeline_undo(
        &self,
        Parameters(params): Parameters<StepsParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        self.history(params.steps(), Way::Undo)
    }

    /// `timeline_redo` : les dernières opérations refaites, et leurs noms.
    fn timeline_redo(
        &self,
        Parameters(params): Parameters<StepsParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        self.history(params.steps(), Way::Redo)
    }

    /// `steps` pas d'historique dans le sens `way`, tous ou aucun.
    fn history(&self, steps: usize, way: Way) -> Result<CallToolResult, ToolFailure> {
        let mut service = self.project()?;
        // Hors de `command` : une lecture, et un refus qui sort plat.
        let available = way.available(service.editor().map_err(ToolError::from)?);
        if available == 0 {
            return Err(way.nothing().into());
        }
        if steps > available {
            return Err(too_many(steps, available, way).into());
        }
        let mut walked = Walked::default();
        let state = service
            .command(|editor| {
                step_names(editor, steps, way, &mut walked)?;
                Ok(report::State::new(editor))
            })
            .map_err(|error| partial(ToolError::from(error), &walked.names))?;
        drop(service);
        if let Err(failure) = self.annexed(&walked.annexes) {
            return Err(match failure {
                ToolFailure::Refused(error) => partial(error, &walked.names).into(),
                broken @ ToolFailure::Broken(_) => broken,
            });
        }
        Ok(CallToolResult::structured(report::report(
            &state,
            &walked.names,
            way.field(),
        )))
    }
}

/// Le refus d'un parcours entamé, augmenté de ce qu'il avait déjà défait.
///
/// La sauvegarde automatique s'écrit après la commande : son échec refuse
/// une timeline qui a bougé, et `details.walked` est le seul endroit où
/// l'agent lise de combien. Vide si le refus est tombé au premier pas.
fn partial(error: ToolError, walked: &[&'static str]) -> ToolError {
    let ToolError {
        code,
        message,
        details,
    } = error;
    // Les tables de codes ne rendent qu'un objet ou `null` : il n'y a pas
    // d'autre forme de détails à préserver ici.
    let mut fields = match details {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    };
    fields.insert("walked".to_owned(), json!(walked));
    ToolError {
        code,
        message,
        details: Some(Value::Object(fields)),
    }
}

/// Le refus d'un compte de pas au-delà de ce que l'historique porte.
///
/// `available` dit quoi redemander sans relire `timeline_inspect` : aucune
/// réponse de `timeline_edit` ne porte le rang de ce qui reste à refaire.
fn too_many(steps: usize, available: usize, way: Way) -> ToolError {
    let verb = match way {
        Way::Undo => "défaire",
        Way::Redo => "refaire",
    };
    tool_error(
        TOO_MANY_STEPS,
        format!("steps {steps} : {available} à {verb}"),
    )
    .with_details(json!({ "parameter": "steps", "available": available }))
}
