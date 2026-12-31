//! La fabrique d'attache que le binaire donne à l'accueil (SV-355) : au
//! choix d'un projet, le `svarog-mcp` de la fenêtre lancé pour lui, avec
//! pour racine le dossier du projet, et la fenêtre attachée comme par la
//! ligne de commande (`server.rs`).
//!
//! **Ce que le disque dit se juge ici, avant le lancement.** Un serveur
//! dont la racine n'existe pas s'arrête avant `initialize` : la fenêtre ne
//! dirait que « serveur perdu », la cause restant dans un journal que
//! personne ne lit. Le dossier d'un projet neuf doit donc exister, et son
//! fichier ne pas exister encore : `project_new` ne refuse pas un fichier
//! présent, et `project_save` écraserait sans un mot le projet qui porte
//! déjà ce nom. Le fichier d'un projet à ouvrir doit exister. Le disque
//! peut changer après ce jugement, et le serveur ne juge pas tout : un
//! projet à ouvrir effacé depuis, `project_open` le refuse, mot pour mot ;
//! un fichier écrit depuis au chemin du projet neuf, la création le revoit
//! sous son verrou et ne l'écrit pas, « fichier existant »
//! (`client/create.rs` de svarog-review) ; un dossier retiré avant que le
//! serveur ne démarre le fait perdre.
//!
//! **Un projet lancé entre en tête des récents**, avant même sa lecture :
//! un récent qui ne s'ouvre pas montrera son refus au prochain clic, comme
//! au premier.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use eframe::egui;
use svarog_review::{
    Bench, Choice, Found, Launch, Link, ProjectPath, Recent, ServeError, SpawnError, attach_child,
    attach_served,
};
use tokio::runtime::Handle;

use crate::extensions::Mount;
use crate::recents::Recents;
use crate::server::{self, Unwritable};

/// Ce que l'accueil fait lancer, et où.
pub struct Launcher {
    /// Le runtime du client.
    pub runtime: Handle,
    /// Le `svarog-mcp` que la fenêtre lance.
    pub program: PathBuf,
    /// Le répertoire de la fenêtre, où le serveur journalise et garde son
    /// cache.
    pub dir: PathBuf,
    /// Le contexte que le client réveille à chaque réponse.
    pub ctx: egui::Context,
    /// Les récents, réécrits à chaque lancement.
    pub recents: Recents,
    /// Les dossiers de la fenêtre, racines de plus de chaque serveur : les
    /// conversions, puis la bibliothèque (SV-390).
    pub outside: Vec<PathBuf>,
    /// Les extensions qu'un projet lancé lance avec lui (SV-407) : s'il y
    /// en a, le serveur est servi en HTTP.
    pub mount: Mount,
    /// Les extensions du dernier lancement, que le studio prend.
    pub bench: Option<Bench>,
}

/// Ce qui empêche un lancement : un constat court, que l'accueil montre.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Le projet à ouvrir n'est pas là.
    #[error("fichier introuvable : {}", .0.display())]
    Missing(PathBuf),
    /// Le dossier d'un projet neuf n'est pas là.
    #[error("dossier introuvable : {}", .0.display())]
    NoFolder(PathBuf),
    /// Un projet neuf écraserait ce fichier.
    #[error("fichier existant : {}", .0.display())]
    Exists(PathBuf),
    /// Le répertoire de la fenêtre ou le journal du serveur ne se crée
    /// pas.
    #[error("{0}")]
    Unwritable(#[from] Unwritable),
    /// Le serveur ne démarre pas.
    #[error("{0}")]
    Spawn(#[from] SpawnError),
    /// Le serveur ne démarre pas en HTTP.
    #[error("{0}")]
    Serve(#[from] ServeError),
}

impl Launch for Launcher {
    type Error = Error;

    fn launch(&mut self, choice: &Choice) -> Result<Link, Error> {
        judge(choice)?;
        let roots = roots(&self.outside, choice);
        let (program, dir, project) = (&self.program, &self.dir, choice.path().clone());
        let link = if self.mount.any() {
            let server = server::served(program, &roots, dir, project)?;
            let attached = attach_served(&self.runtime, server, self.ctx.clone())?;
            self.bench = self.mount.bench(&self.runtime, attached.session, &self.ctx);
            attached.link
        } else {
            let server = server::server(program, &roots, dir, project)?;
            attach_child(&self.runtime, server, self.ctx.clone())?.link
        };
        // Un récent qui ne s'écrit pas n'empêche pas le montage : la liste
        // du prochain lancement reste celle d'avant, et la fenêtre n'a pas
        // de journal où le dire.
        let _ = self.recents.record(choice.path());
        Ok(link)
    }

    fn recents(&mut self) -> Vec<Recent> {
        self.recents.listed()
    }

    fn forget(&mut self, path: &ProjectPath) {
        // Comme un récent qui ne s'écrit pas au lancement : le retrait
        // revient au prochain, et la fenêtre n'a pas de journal où le dire.
        let _ = self.recents.forget(path);
    }

    fn extensions(&mut self) -> Option<Bench> {
        self.bench.take()
    }

    fn remount(&mut self, actives: &[Found]) {
        self.mount.replace(actives);
    }
}

/// Les racines du serveur de `choice` : le dossier du projet, puis
/// `outside`, les conversions d'où le Convertisseur importe (SV-371) et la
/// bibliothèque (SV-390).
fn roots(outside: &[PathBuf], choice: &Choice) -> Vec<OsString> {
    let mut roots = vec![OsString::from(choice.path().folder())];
    roots.extend(outside.iter().map(OsString::from));
    roots
}

/// Ce que le disque dit de `choice`, avant que rien ne soit lancé.
fn judge(choice: &Choice) -> Result<(), Error> {
    let file = Path::new(choice.path().as_str());
    let folder = choice.path().folder();
    match choice {
        Choice::Open(_) if !file.is_file() => Err(Error::Missing(file.to_path_buf())),
        Choice::Create { .. } if !folder.is_dir() => Err(Error::NoFolder(folder.to_path_buf())),
        Choice::Create { .. } if file.exists() => Err(Error::Exists(file.to_path_buf())),
        Choice::Open(_) | Choice::Create { .. } => Ok(()),
    }
}

#[cfg(test)]
mod tests;
