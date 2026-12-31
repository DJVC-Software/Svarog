//! Ligne de commande, lue à la main comme celle de `svarog-mcp`. Trois
//! formes :
//!
//! - rien, ou `--server <programme>` seul : l'accueil (SV-355), qui lancera
//!   le serveur au choix d'un projet, avec pour racine son dossier ; le
//!   lien `svarog://ouvrir` du site, que le bureau passe (SV-368), y mène
//!   aussi ;
//! - `[--server <programme>] [--root <dir>]… <projet.svarog>` lance
//!   `svarog-mcp` en enfant ;
//! - `--url http://<hôte>:<port>/mcp [--token-env <VAR>] [<projet.svarog>]`
//!   joint le serveur partagé de l'agent (ADR 0016). Le projet y est
//!   facultatif : la fenêtre lit celui que le processus tient, et n'ouvre
//!   celui-ci que s'il n'en tient aucun. `--server` et `--root` n'y ont pas
//!   de sens, la fenêtre ne lançant rien ; `--token-env` n'en a pas sans
//!   `--url`. Le jeton lui-même ne s'écrit jamais ici (`http.rs`).
//!
//! Les racines ne sont pas jugées ici : elles partent telles quelles au
//! serveur, qui seul les déclare et borne ce qu'il ouvre
//! (docs/INGENIERIE.md § 7). Sans projet, elles n'ont rien à borner :
//! l'accueil donne au serveur le dossier du projet choisi. L'adresse est
//! jugée : `http://` seulement, sans identifiant ([`ServerUrl`]). Le
//! programme ne l'est pas : sans `--server`, celui posé à côté de la
//! fenêtre, sinon celui du `PATH`, ce que le disque dit (`server.rs`).

use std::ffi::OsString;
use std::path::PathBuf;

use svarog_review::{ServerUrl, UrlError};

#[cfg(test)]
mod tests;

/// Le lien `svarog://ouvrir` du site, que le bureau donne à la fenêtre
/// comme premier argument ; certains navigateurs y ajoutent une barre.
const OPEN: &str = "svarog://ouvrir";
const OPEN_SLASH: &str = "svarog://ouvrir/";

/// Ce que la ligne de commande déclare : l'attache, et ce qu'elle lit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Args {
    /// L'accueil : aucun projet sur la ligne.
    Welcome(Welcome),
    /// Un `svarog-mcp` que la fenêtre lance.
    Child(Child),
    /// Le serveur partagé de l'agent, joint à son adresse.
    Http(Http),
}

/// L'accueil, qui lancera un serveur au choix d'un projet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcome {
    /// Le `svarog-mcp` à lancer, tel qu'écrit ; `None` : celui posé à côté
    /// de la fenêtre, sinon celui du `PATH`.
    pub server: Option<PathBuf>,
}

/// L'attache enfant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    /// Le `svarog-mcp` à lancer, tel qu'écrit ; `None` : celui posé à côté
    /// de la fenêtre, sinon celui du `PATH`.
    pub server: Option<PathBuf>,
    /// Chaque `--root`, dans l'ordre où il a été écrit. Vide : le dossier
    /// du projet (`conversions.rs`).
    pub roots: Vec<OsString>,
    /// Le fichier de projet que le serveur ouvrira, tel qu'écrit.
    pub project: PathBuf,
}

/// L'attache HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Http {
    /// Le point MCP du serveur.
    pub url: ServerUrl,
    /// La variable qui porte le jeton, si la ligne en nomme une.
    pub token_env: Option<OsString>,
    /// Le projet à ouvrir si le serveur n'en tient aucun, tel qu'écrit.
    pub project: Option<PathBuf>,
}

/// Argument refusé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// `--server` en dernier.
    #[error("--server sans programme")]
    MissingServer,
    /// `--root` en dernier.
    #[error("--root sans répertoire")]
    MissingRootDir,
    /// `--url` en dernier.
    #[error("--url sans adresse")]
    MissingUrl,
    /// `--token-env` en dernier.
    #[error("--token-env sans variable")]
    MissingTokenEnv,
    /// `--root` sans fichier de projet : l'accueil donne au serveur le
    /// dossier du projet choisi, et une racine écrite ne bornerait rien.
    #[error("--root sans projet")]
    RootWithoutProject,
    /// Un drapeau inconnu, ou un second fichier de projet.
    #[error("argument inconnu : {0}")]
    Unknown(String),
    /// `--server` ou `--root` à côté de `--url`.
    #[error("{0} avec --url")]
    WithUrl(&'static str),
    /// `--token-env` sans `--url`.
    #[error("--token-env sans --url")]
    TokenEnvWithoutUrl,
    /// L'adresse de `--url` n'est pas de l'Unicode.
    #[error("--url : adresse illisible")]
    UrlNotUnicode,
    /// L'adresse de `--url` refusée.
    #[error("--url : {0}")]
    Url(#[from] UrlError),
}

/// Chaque drapeau lu, avant que la forme de l'attache ne soit jugée.
#[derive(Default)]
struct Flags {
    server: Option<PathBuf>,
    roots: Vec<OsString>,
    url: Option<OsString>,
    token_env: Option<OsString>,
    project: Option<PathBuf>,
}

impl Args {
    /// Lit les arguments, sans le nom du programme.
    ///
    /// # Errors
    ///
    /// [`Error`] ; rien n'est deviné, et un argument inconnu ne se saute
    /// pas.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, Error> {
        Flags::read(args)?.into_args()
    }
}

impl Flags {
    /// Chaque drapeau et sa valeur, et le projet ; un drapeau répété garde
    /// sa dernière valeur, `--root` excepté, qui s'ajoute.
    fn read(args: impl IntoIterator<Item = OsString>) -> Result<Self, Error> {
        let mut flags = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = |missing| args.next().ok_or(missing);
            match arg.to_str() {
                Some("--server") => flags.server = Some(value(Error::MissingServer)?.into()),
                Some("--root") => flags.roots.push(value(Error::MissingRootDir)?),
                Some("--url") => flags.url = Some(value(Error::MissingUrl)?),
                Some("--token-env") => flags.token_env = Some(value(Error::MissingTokenEnv)?),
                // Le lien du site (SV-368) : le bureau le passe tel quel, et
                // il ne demande que la fenêtre, sur son accueil.
                Some(OPEN | OPEN_SLASH) => {}
                // Pris pour un projet, un autre lien se dirait « fichier
                // introuvable », ce qu'il n'est pas.
                Some(link) if link.starts_with("svarog://") => {
                    return Err(Error::Unknown(link.to_owned()));
                }
                _ if flags.project.is_some() || arg.to_string_lossy().starts_with("--") => {
                    return Err(Error::Unknown(arg.to_string_lossy().into_owned()));
                }
                _ => flags.project = Some(PathBuf::from(arg)),
            }
        }
        Ok(flags)
    }

    /// L'attache que les drapeaux décrivent : HTTP si `--url` est écrit,
    /// enfant ou accueil sinon.
    fn into_args(mut self) -> Result<Args, Error> {
        let Some(url) = self.url.take() else {
            return self.local();
        };
        if self.server.is_some() {
            return Err(Error::WithUrl("--server"));
        }
        if !self.roots.is_empty() {
            return Err(Error::WithUrl("--root"));
        }
        let url = ServerUrl::parse(url.to_str().ok_or(Error::UrlNotUnicode)?)?;
        Ok(Args::Http(Http {
            url,
            token_env: self.token_env,
            project: self.project,
        }))
    }

    /// Sans `--url` : l'attache enfant du projet écrit, ou l'accueil si la
    /// ligne n'en écrit aucun.
    fn local(self) -> Result<Args, Error> {
        if self.token_env.is_some() {
            return Err(Error::TokenEnvWithoutUrl);
        }
        let Some(project) = self.project else {
            if !self.roots.is_empty() {
                return Err(Error::RootWithoutProject);
            }
            return Ok(Args::Welcome(Welcome {
                server: self.server,
            }));
        };
        Ok(Args::Child(Child {
            server: self.server,
            roots: self.roots,
            project,
        }))
    }
}
