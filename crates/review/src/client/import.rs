//! L'import des fichiers déposés sur la fenêtre (SV-350) : `media_import`
//! sur chacun, l'un après l'autre, puis la relecture, en un seul échange de
//! la file. En attache enfant, dans la session d'une écriture
//! (`write.rs`) : `project_open`, les imports, `project_save` si l'index a
//! peut-être bougé, la relecture, `project_close`. Sur le serveur partagé,
//! les imports puis la relecture de la ressource, sans ouvrir, sauvegarder
//! ni fermer (`shared.rs`).
//!
//! **Un fichier refusé n'arrête pas les autres** : son refus se dit sous
//! son nom, tel que le serveur l'écrit, et le fichier suivant part. Un
//! chemin que la fenêtre n'envoie pas se dit de même, sans appel
//! (`domain/import.rs`).
//!
//! **Sauf ce qui laisse la session douteuse** : une réponse illisible, dont
//! on ne sait si l'import est fait ; un refus en `unwritable` ou `json`,
//! qui suit l'import fait, seule la sauvegarde automatique ne s'étant pas
//! écrite (`ProjectService::import_media`). La suite s'arrête là, et chaque
//! fichier qui suit se dit « non envoyé ». En attache enfant, la session se
//! ferme alors sans sauvegarde et le projet est relu dans une session
//! neuve, comme après une écriture : ce qui suivrait serait perdu à la
//! fermeture, et chaque fichier entré avant se dit « non sauvegardé ».
//!
//! **La sauvegarde suit ce qui a peut-être changé l'index**, en attache
//! enfant : un import n'entre pas dans l'historique, et `project_close`
//! perd ce que la session n'a pas sauvegardé. Un fichier entré, et un refus
//! en `media`, dont le média reste à l'index si l'échec suit la sonde et
//! l'empreinte, le proxy ou la vignette (`ProjectService::import_media`) :
//! la relecture, dans la même session, le montre, et le fichier doit le
//! porter, comme le processus partagé le garde. La réponse ne dit pas si
//! l'index a bougé ; un média que le projet porte déjà garde son
//! identifiant, et la sauvegarde réécrit alors le fichier sans rien
//! changer. Refusée, la sauvegarde laisse dehors chaque fichier entré, qui
//! se dit sous son refus, à côté de ceux qui n'étaient pas entrés.

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::de::IgnoredAny;
use serde_json::Value;

use super::current;
use super::decode::Failure;
use super::read::call;
use super::write::{self, Step, UNSAVED};
use crate::domain::{Delivery, Dropped, ProjectPath, Said, Unimported};

/// Le code du refus de `media_import` qui peut suivre l'indexation du
/// média, laissé à l'index : `Error::Media` de
/// `ProjectService::import_media`.
const INDEXED: &str = "media";

/// Ce qu'un fichier du dépôt est devenu.
enum Fate {
    /// Il est entré dans l'index de la session.
    Entered,
    /// Il est resté dehors, et voici ce qui l'en a tenu.
    Out(Said),
}

/// Ce que les imports d'un dépôt laissent.
#[derive(Default)]
struct Imports {
    /// Chaque fichier du dépôt, sous son nom, dans l'ordre du dépôt.
    fates: Vec<(String, Fate)>,
    /// L'index de la session a peut-être bougé.
    changed: bool,
    /// La session porte peut-être ce que les réponses ne disent pas.
    doubtful: bool,
}

/// `files` importés dans le projet de `path`, puis le projet relu.
pub(super) async fn own(
    peer: &Peer<RoleClient>,
    path: &ProjectPath,
    files: &[Dropped],
) -> Delivery {
    write::within(peer, path, step(peer, files)).await
}

/// `files` importés dans le projet que le processus tient, puis le projet
/// relu.
pub(super) async fn shared(peer: &Peer<RoleClient>, files: &[Dropped]) -> Delivery {
    match imports(peer, files).await {
        Some(done) => write::wrote(done.said(), current::scene(peer, None).await),
        None => Delivery::Lost,
    }
}

/// Les imports dans la session ouverte, puis la sauvegarde si l'index a
/// peut-être bougé.
async fn step(peer: &Peer<RoleClient>, files: &[Dropped]) -> Step {
    let Some(done) = imports(peer, files).await else {
        return Step::Lost;
    };
    if done.doubtful {
        return Step::Spoiled(done.lost(&Said::Unsaved));
    }
    if !done.changed {
        return Step::Kept(done.said());
    }
    match write::save(peer).await {
        Step::Kept(_) => Step::Kept(done.said()),
        Step::Spoiled(refused) => Step::Spoiled(done.lost(&refused)),
        Step::Lost => Step::Lost,
    }
}

/// `media_import` sur chaque fichier de `files` qui a un chemin, jusqu'au
/// premier qui laisse la session douteuse ; `None` si le serveur est perdu.
async fn imports(peer: &Peer<RoleClient>, files: &[Dropped]) -> Option<Imports> {
    let mut done = Imports::default();
    for file in files {
        let fate = match &file.path {
            _ if done.doubtful => Fate::Out(Said::Skipped),
            Ok(path) => import(peer, path, &mut done).await?,
            Err(constat) => Fate::Out(Said::Unsent(constat)),
        };
        done.fates.push((file.name.clone(), fate));
    }
    Some(done)
}

/// `media_import` sur `path`, et ce que sa réponse dit de la session dans
/// `done` ; `None` si le serveur est perdu.
async fn import(peer: &Peer<RoleClient>, path: &str, done: &mut Imports) -> Option<Fate> {
    match call::<IgnoredAny>(peer, request(path)).await {
        Ok(IgnoredAny) => {
            done.changed = true;
            Some(Fate::Entered)
        }
        Err(failure) => {
            done.doubtful = doubtful(&failure);
            done.changed |= indexed(&failure);
            failure.said().map(Fate::Out)
        }
    }
}

impl Imports {
    /// Ce qui est à dire des fichiers restés dehors ; `None` s'ils sont
    /// tous entrés.
    fn said(self) -> Option<Said> {
        let out: Vec<Unimported> = self.fates.into_iter().filter_map(out).collect();
        (!out.is_empty()).then_some(Said::Unimported(out))
    }

    /// Ce qui est à dire quand la session se ferme sans sauvegarde : chaque
    /// fichier du dépôt, ceux qui étaient entrés sous `why`.
    fn lost(self, why: &Said) -> Said {
        let files = self.fates.into_iter().map(|(name, fate)| {
            let said = match fate {
                Fate::Entered => why.clone(),
                Fate::Out(said) => said,
            };
            Unimported { name, said }
        });
        Said::Unimported(files.collect())
    }
}

/// Le fichier `name`, s'il est resté dehors, et ce qui l'en a tenu.
fn out((name, fate): (String, Fate)) -> Option<Unimported> {
    match fate {
        Fate::Entered => None,
        Fate::Out(said) => Some(Unimported { name, said }),
    }
}

/// Vrai si `failure` laisse douter de ce que la session porte : une réponse
/// illisible, ou un refus qui suit l'import fait.
fn doubtful(failure: &Failure) -> bool {
    match failure {
        Failure::Unexpected => true,
        Failure::Refused(refusal) => UNSAVED.contains(&refusal.code.as_str()),
        Failure::Moved | Failure::Lost => false,
    }
}

/// Vrai si `failure` peut suivre l'indexation du média, resté à l'index.
fn indexed(failure: &Failure) -> bool {
    matches!(failure, Failure::Refused(refusal) if refusal.code == INDEXED)
}

/// `media_import` sur `path`, tel qu'écrit.
fn request(path: &str) -> CallToolRequestParams {
    let arguments = JsonObject::from_iter([("path".to_owned(), Value::from(path))]);
    CallToolRequestParams::new("media_import").with_arguments(arguments)
}
