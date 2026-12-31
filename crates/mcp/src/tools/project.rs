//! Les quatre outils du cycle de vie : `project_new`, `project_open`,
//! `project_save`, `project_close`.
//!
//! [`ProjectService`](svarog_project::ProjectService) tient déjà tout le
//! travail (SV-119) — le verrou, la sauvegarde automatique, l'index des
//! médias, la retrouvaille des fichiers déplacés. Ces outils valident ce
//! que le schéma ne sait pas dire, appellent le service, et rendent ce
//! qu'il a dit. Un seul projet par serveur : c'est le service qui le
//! garantit, en refusant d'en ouvrir un second (`already_open`) comme en
//! refusant d'agir sans projet ouvert (`no_project`).
//!
//! **Ce projet est celui de toutes les sessions** (SV-275) : le transport
//! HTTP donne à chaque session un clone du serveur, et les clones partagent
//! le service. Une fermeture vaut donc pour toutes. C'est le choix retenu,
//! et non un effet subi : en 2026-07-28 une requête n'a plus de session, si
//! bien qu'aucune notion fiable de « l'autre session » ne permettrait de
//! compter les ouvertures, de refuser la fermeture tant qu'une autre
//! travaille, ni de la réserver à qui a ouvert. La session qui travaillait
//! reçoit `no_project`, un état nommé dont elle sort par `project_open`.
//! Une fermeture n'interrompt pas un outil synchrone, qui tient le verrou
//! du service pendant tout son appel. Des outils asynchrones,
//! `render_start` prend l'instantané de la timeline avant d'attendre la
//! file, et une fermeture pendant cette attente ne le touche pas
//! (`tools/render.rs`) ; `speech_synthesize` refuse d'importer sa voix
//! dans un autre projet que celui pour lequel il l'a fait dire
//! (`project_changed`, `tools/speech.rs`).
//!
//! **Le `path` des deux premiers est borné** (SV-164) : il passe par
//! `tools/paths::checked` en **première instruction**, avant le service, et
//! un chemin qui ne tombe sous aucune racine déclarée est refusé par
//! `path_outside_roots`. L'ordre porte la règle autant que le refus : le
//! verrou est le premier accès disque de `new_project` comme d'`open`, et
//! une garde posée après lui aurait déjà écrit un `.lock` dehors — c'est
//! ce qu'un test mesure, en constatant l'absence de ce fichier.
//!
//! **Les chemins de médias qu'un fichier `.svarog` nomme sont bornés
//! aussi**, et par les mêmes racines : `svarog_project` déclare le port
//! `PathGuard`, le binaire y injecte `Roots`, et le chargement refuse
//! l'ouverture entière — avant la première sonde — dès qu'un média ne
//! préfixe aucune racine (`media_outside_bounds`). Sans cela, un seul
//! `project_open` sous une racine suffisait à faire sonder, lire, décoder
//! et muxer au serveur n'importe quel fichier du disque : c'est le fichier
//! qui nomme, et docs/INGENIERIE.md § 7 range le `.svarog` parmi les
//! entrées externes à valider à la frontière.
//!
//! **Ce que cette borne ne borne toujours pas**, et qu'il ne faut pas lire
//! à l'envers :
//!
//! - **TOCTOU** : la garde résout, le service ouvre ; un point d'analyse
//!   remplacé entre les deux ne désigne plus la cible jugée.
//! - **Lien dur** : sous une racine, il *est* le fichier qu'il vise —
//!   mesuré, `mklink /H` se crée sans privilège, `canonicalize` rend un
//!   chemin sous la racine, et l'écriture remplace le contenu du fichier
//!   visé au-dehors. Aucune borne de *chemin* ne peut l'arrêter.
//!
//! Fermer l'un ou l'autre demande de juger un **descripteur** et non un
//! chemin. Ce n'est pas § 7 qui l'interdit — § 7 dit qu'un chemin hors
//! racine est refusé avant tout accès, et la garde ouvre déjà des handles
//! pour canonicaliser : c'est le langage qui l'interdit. Mesuré sur la
//! toolchain épinglée (1.98.1) :
//! `std::os::windows::fs::MetadataExt::number_of_links`, seul moyen sans
//! FFI de compter les liens d'une cible, ne compile pas —
//! `error[E0658]: use of unstable library feature windows_by_handle`,
//! issue 63010. L'écart est donc assumé et daté, pas adossé à une règle
//! qui ne le dit pas.
//!
//! **Aucun chemin ne ressort d'une réponse** pour autant — seul le nom
//! d'un fichier de média manquant en sort (`report.rs`). Rendre un chemin
//! relatif à sa racine, ce que l'ADR 0007 appelle, est SV-262 dans
//! le journal des tickets, et non un paragraphe d'en-tête.
//!
//! **Ce que ces outils écrivent sur le disque.** `project_new` et
//! `project_open` prennent le verrou avant tout le reste : le fichier
//! frère `<chemin>.lock` est créé et porte la déclaration de son tenant
//! (`project/io/lock.rs`). Un projet neuf n'écrit donc pas son fichier,
//! mais il écrit son verrou — d'où deux choses que l'agent observe : un
//! répertoire en lecture seule fait refuser `project_new` par `unwritable`
//! (les dossiers qui manquent, eux, se créent : `folder.rs`), et `new → close` sans
//! sauvegarde laisse un `.lock` sans projet à côté, le verrou étant vidé
//! et non effacé. Les descriptions publiées le disent, parce que c'est ce
//! que l'agent constatera.
//!
//! **Aucune sauvegarde automatique n'est écrite par ces quatre outils.**
//! `Autosave::record` n'écrit qu'après une commande d'édition, et aucun
//! outil d'édition n'est livré ici (SV-144) : `project_close` ne promet
//! donc aucune reprise de ce qui n'a pas été sauvegardé. L'ouverture sait
//! en revanche signaler celle qu'un plantage a laissée
//! (`autosave_available`), qui existera dès qu'un outil d'écriture
//! existera.

use std::pin::Pin;

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use svarog_project::{NewProject, ProjectService, ProjectSettings};
use svarog_timeline::Editor;

use crate::error::{ToolError, ToolFailure, text};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;
use crate::tools::paths;

use self::params::{NewParams, NoParams, OpenParams, TrackParams};

mod folder;
mod opening;
pub(super) mod params;
mod report;
#[cfg(test)]
mod tests;

/// La réponse de `project_open`, qui attend sa lecture.
type Opening<'a> = Pin<Box<dyn Future<Output = Result<CallToolResult, ToolFailure>> + Send + 'a>>;

const NEW: &str = "project_new";
const OPEN: &str = "project_open";
const SAVE: &str = "project_save";
const CLOSE: &str = "project_close";

// Les descriptions sont en français, comme celles des champs, que la doc
// rustdoc donne : l'agent lit un seul schéma, pas deux langues.
//
// Le serveur tient un seul projet, partagé par toutes ses sessions
// (SV-275) : l'agent et la fenêtre de montage voient le même. Ouvrir et
// fermer valent donc pour toutes, et les descriptions le disent : une
// session qui trouve un projet ouvert sans l'avoir ouvert doit savoir
// qu'elle peut y travailler sans rien ouvrir.
const NEW_DESCRIPTION: &str = "Crée un projet et l'ouvre, pour toutes les sessions du serveur. Le \
    fichier de projet n'est écrit qu'à project_save ; son verrou, le fichier frère .lock, est \
    pris et écrit aussitôt. Les dossiers qui manquent au-dessus de path sont créés ; un dossier \
    existant qui refuse l'écriture fait refuser unwritable. tracks pose ses pistes dans le même appel (synthetic : true marque une piste générée pour le \
    contrôle ai_label) et rend leurs identifiants \
    (created_track_ids) ; leur nom les désigne ensuite dans timeline_edit et text_layer_edit \
    (track : « Voix »), sans relire la timeline. Refusé si un projet est déjà ouvert, par cette \
    session ou une autre.";
const OPEN_DESCRIPTION: &str = "Ouvre un fichier de projet, pour toutes les sessions du serveur, \
    et rapporte ce qu'il porte : les règles que sa timeline viole, les médias introuvables, et si \
    une sauvegarde automatique plus récente l'attend à côté. Refusé si un projet est déjà ouvert, \
    par cette session ou une autre : les autres outils agissent alors sur lui sans rien ouvrir. \
    Une ouverture sans réponse en 60 s est refusée par timeout, et son verrou rendu.";
const SAVE_DESCRIPTION: &str = "Écrit le projet ouvert dans son fichier et efface sa sauvegarde \
    automatique. Refusé si aucun projet n'est ouvert.";
const CLOSE_DESCRIPTION: &str = "Ferme le projet ouvert et rend son verrou, pour toutes les \
    sessions du serveur : une autre session qui y travaillait reçoit ensuite no_project. Ce qui \
    n'a pas été sauvegardé est perdu. Refusé si aucun projet n'est ouvert.";

/// Les quatre routes du domaine `project`.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![
        ToolRoute::new(
            described_tool::<NewParams>(NEW, NEW_DESCRIPTION)?,
            SvarogServer::project_new,
        ),
        ToolRoute::new(
            described_tool::<OpenParams>(OPEN, OPEN_DESCRIPTION)?,
            SvarogServer::project_open,
        ),
        ToolRoute::new(
            described_tool::<NoParams>(SAVE, SAVE_DESCRIPTION)?,
            SvarogServer::project_save,
        ),
        ToolRoute::new(
            described_tool::<NoParams>(CLOSE, CLOSE_DESCRIPTION)?,
            SvarogServer::project_close,
        ),
    ])
}

/// Pose `tracks`, non vide, dans le projet neuf de `service`, en un pas
/// d'historique, et rend leurs identifiants en chaînes, dans l'ordre.
///
/// Un lot plutôt qu'un réglage de [`NewProject`] : les pistes y sont des
/// `add_track` comme les autres, que `timeline_undo` défait d'un pas, et
/// le service n'apprend rien de neuf.
///
/// # Errors
///
/// Ce que le domaine refuse d'une piste — l'épuisement des
/// identifiants —, et la sauvegarde automatique. Le projet reste alors
/// ouvert, sans ses pistes.
fn add_tracks(
    service: &mut ProjectService,
    tracks: Vec<TrackParams>,
) -> Result<Vec<Value>, ToolError> {
    let added = service
        .command(|editor| {
            editor
                .batch(tracks.into_iter().map(|track| {
                    move |editor: &mut Editor| {
                        let id = editor.add_track(track.kind.kind(), track.name)?;
                        if track.synthetic {
                            editor.set_synthetic(id, true)?;
                        }
                        Ok(id)
                    }
                }))
                .map_err(|refusal| refusal.source)
        })
        .map_err(ToolError::from)?;
    Ok(added.into_iter().map(text).collect())
}

/// Ce que rendent les trois outils qui n'ont rien à dire : un objet vide.
///
/// L'absence de refus est la réponse, et l'état du projet est une ressource
/// (docs/INGENIERIE.md § 2.6) : le répéter à chaque appel coûterait des
/// tokens pour ce que l'agent vient d'écrire.
fn done() -> CallToolResult {
    CallToolResult::structured(json!({}))
}

impl SvarogServer {
    /// `project_new` : un projet neuf, ouvert, pas encore écrit.
    fn project_new(
        &self,
        Parameters(params): Parameters<NewParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        // Avant tout le reste : le verrou est pris dès `new_project`, et un
        // refus posé après lui aurait déjà écrit un `.lock` hors racine.
        let path = paths::checked(&params.path, self.roots(), "path")?;
        let timeline = params.timeline()?;
        let project = NewProject {
            name: params.name,
            timeline,
            // Les deux langues de la localisation ne sont pas des
            // paramètres de cet outil : SV-155 les pose quand une passe en
            // a besoin.
            settings: ProjectSettings::default(),
        };
        let mut service = self.project()?;
        folder::prepare(&service, path.as_path()).map_err(ToolError::from)?;
        service
            .new_project(project, path.as_path())
            .map_err(ToolError::from)?;
        // Sans pistes, l'objet vide d'avant SV-430 : rien à rapporter.
        if params.tracks.is_empty() {
            return Ok(done());
        }
        let tracks = add_tracks(&mut service, params.tracks)?;
        Ok(CallToolResult::structured(
            json!({ "created_track_ids": tracks }),
        ))
    }

    /// `project_open` : le projet du fichier, et tout ce que le chargement
    /// en dit, sous son délai et sans tenir le projet pendant la lecture
    /// (SV-493, `opening.rs`).
    fn project_open(&self, Parameters(params): Parameters<OpenParams>) -> Opening<'_> {
        Box::pin(async move {
            // Avant le verrou, qui est pris avant la lecture : un refus posé
            // plus loin laisserait un `.lock` sur un fichier hors racine.
            let path = paths::checked(&params.path, self.roots(), "path")?;
            self.opened(path.into_path()).await
        })
    }

    /// `project_save` : le fichier écrit, la sauvegarde automatique effacée.
    fn project_save(
        &self,
        Parameters(_): Parameters<NoParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        let mut service = self.project()?;
        service.save().map_err(ToolError::from)?;
        Ok(done())
    }

    /// `project_close` : le verrou rendu, l'historique oublié.
    fn project_close(
        &self,
        Parameters(_): Parameters<NoParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        let mut service = self.project()?;
        // `close` sans projet ouvert ne fait rien et ne dit rien : c'est ici
        // que l'agent apprend que son modèle de l'état est faux, plutôt que
        // de croire avoir fermé ce qu'il n'avait pas ouvert.
        service.editor().map_err(ToolError::from)?;
        service.close();
        Ok(done())
    }
}
