//! Le téléchargement d'un modèle : un `GET` sur l'hôte fixé, dont la
//! redirection n'est suivie que vers les domaines de Hugging Face, le
//! corps écrit en flux dans `<fichier>.tmp` avec sa somme calculée au fil
//! de l'eau, puis le renommage et le marqueur. Rien n'atteint le nom
//! final qui n'ait la somme de la table ; un échec, quel qu'il soit,
//! efface le provisoire.
//!
//! Relevé le 15 septembre 2026 : `curl -I` sur `BASE_URL` + `ggml-tiny.bin`
//! répond `302 Found` vers `https://us.aws.cdn.hf.co/xet-bridge-us/…`, une
//! URL signée ; le CDN change avec la région et l'époque (`cdn-lfs.hf.co`,
//! `cdn-lfs-eu-1.hf.co`, `cas-bridge.xethub.hf.co` l'ont précédé), tous
//! sous `hf.co`, d'où une liste de domaines plutôt que d'hôtes
//! (`redirect.rs`) : le domaine lui-même ou un sous-domaine, même schéma
//! que l'URL fixée, et pas plus de cinq sauts. Ailleurs, la redirection
//! est refusée avant toute connexion (`Error::RedirectRefused`).
//!
//! Délais : dix secondes pour joindre l'hôte, trente sans un octet — les
//! en-têtes, puis chaque lecture du corps. Pas de délai total : un modèle
//! de 3 Go sur une ligne lente en aurait un faux. La taille de la table
//! plafonne la réponse (docs/INGENIERIE.md § 7) : un `Content-Length`
//! étranger est refusé avant de lire, un corps qui déborde est coupé.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use reqwest::{StatusCode, Url};

use crate::error::Error;
use crate::http::{status, tls};
use crate::port::ModelSize;

use super::catalog::{BASE_URL, Model};
use super::verify;

mod redirect;

/// Délai pour joindre l'hôte.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Délai sans un octet reçu : les en-têtes, puis chaque lecture du corps.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Où une redirection peut mener : le domaine lui-même ou un sous-domaine.
const DOMAINS: [&str; 2] = ["huggingface.co", "hf.co"];
/// Le suffixe du provisoire, après l'extension du modèle.
const TEMP_SUFFIX: &str = ".tmp";

/// Où et sous quelles bornes télécharger. La production est fixée ; les
/// tests visent un serveur factice avec des bornes courtes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Endpoint {
    /// Sous quoi `Model::file` se joint.
    pub(super) base_url: String,
    /// Domaines admis pour une redirection.
    pub(super) domains: &'static [&'static str],
    pub(super) connect_timeout: Duration,
    pub(super) idle_timeout: Duration,
}

impl Endpoint {
    /// Hugging Face, sous les bornes de production.
    pub(super) fn production() -> Self {
        Self {
            base_url: BASE_URL.to_owned(),
            domains: &DOMAINS,
            connect_timeout: CONNECT_TIMEOUT,
            idle_timeout: IDLE_TIMEOUT,
        }
    }
}

/// Un modèle à télécharger, et où.
pub(super) struct Download<'a> {
    pub(super) endpoint: &'a Endpoint,
    pub(super) size: ModelSize,
    pub(super) model: &'a Model,
}

impl Download<'_> {
    /// Télécharge le modèle en `path`, par `<path>.tmp`, vérifié et
    /// marqué.
    ///
    /// # Errors
    ///
    /// [`Error::ModelDownloadFailed`] si l'hôte ne répond pas, pas dans le
    /// délai, pas `200`, ou pas à la taille de la table ;
    /// [`Error::RedirectRefused`] si la redirection sort des domaines
    /// fixés ; [`Error::ChecksumMismatch`] si la somme n'est pas celle de
    /// la table ; [`Error::OutputUnwritable`] si le dossier, le
    /// provisoire, le fichier ou le marqueur ne s'écrivent pas. Le
    /// provisoire est effacé dans tous les cas.
    pub(super) fn run(&self, path: &Path) -> Result<(), Error> {
        let url = Url::parse(&self.endpoint.base_url)
            .and_then(|base| base.join(self.model.file))
            .map_err(|source| self.failed(format!("URL fixée : {source}")))?;
        let client = client(self.endpoint, url.scheme()).map_err(|detail| self.failed(detail))?;
        tracing::info!(model = ?self.size, %url, bytes = self.model.bytes, "téléchargement du modèle");
        let response = client
            .get(url)
            .send()
            .map_err(|source| self.translate(&source))?;
        let response = self.accept(response)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|source| unwritable(dir, &source))?;
        }
        let temp = verify::with_suffix(path, TEMP_SUFFIX);
        let done = self
            .receive(response, &temp)
            .and_then(|found| commit(&temp, path, &found));
        if done.is_err() {
            discard(&temp);
        }
        done
    }

    fn failed(&self, detail: String) -> Error {
        Error::ModelDownloadFailed {
            size: self.size,
            detail,
        }
    }

    /// La réponse si elle est `200` et annonce la taille de la table, ou
    /// rien.
    fn accept(&self, response: Response) -> Result<Response, Error> {
        let code = response.status();
        if code != StatusCode::OK {
            return Err(self.failed(format!("HTTP {}", code.as_u16())));
        }
        let expected = self.model.bytes;
        if let Some(announced) = response
            .content_length()
            .filter(|&length| length != expected)
        {
            return Err(self.failed(format!("{announced} octets annoncés, {expected} attendus")));
        }
        Ok(response)
    }

    /// Écrit le corps en `temp` en le condensant ; la somme si elle est
    /// celle de la table et que la taille l'est aussi.
    fn receive(&self, response: Response, temp: &Path) -> Result<String, Error> {
        let mut file = File::create(temp).map_err(|source| unwritable(temp, &source))?;
        // Un octet de plus que la table : un corps qui déborde se voit
        // sans être lu en entier.
        let expected = self.model.bytes;
        let mut body = response.take(expected.saturating_add(1));
        let (found, bytes) = verify::copy_hashing(&mut body, &mut file)
            .map_err(|source| self.read_error(source, temp))?;
        file.sync_all()
            .map_err(|source| unwritable(temp, &source))?;
        if bytes > expected {
            return Err(self.failed(format!("plus de {expected} octets reçus")));
        }
        if bytes < expected {
            return Err(self.failed(format!("{bytes} octets reçus, {expected} attendus")));
        }
        if found != self.model.sha256 {
            return Err(Error::ChecksumMismatch {
                size: self.size,
                expected: self.model.sha256.to_owned(),
                found,
            });
        }
        Ok(found)
    }

    /// Un échec avant toute réponse : redirection refusée, délai, ou
    /// réseau.
    fn translate(&self, source: &reqwest::Error) -> Error {
        if let Some(host) = redirect::foreign_host(source) {
            return Error::RedirectRefused { host };
        }
        if source.is_timeout() {
            return self.failed(format!("pas un octet en {:?}", self.endpoint.idle_timeout));
        }
        self.failed(status::describe(source))
    }

    /// Un échec en copiant le corps : reqwest enveloppe les siens en
    /// `io::Error` et ils se traduisent comme avant la réponse ; le reste
    /// est le disque.
    fn read_error(&self, source: io::Error, temp: &Path) -> Error {
        match source.downcast::<reqwest::Error>() {
            Ok(network) => self.translate(&network),
            Err(other) if other.kind() == io::ErrorKind::TimedOut => {
                self.failed(format!("pas un octet en {:?}", self.endpoint.idle_timeout))
            }
            Err(other) => unwritable(temp, &other),
        }
    }
}

fn client(endpoint: &Endpoint, scheme: &str) -> Result<Client, String> {
    let tls = tls::client_config().map_err(|source| format!("pile TLS : {source}"))?;
    Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(redirect::policy(endpoint.domains, scheme.to_owned()))
        .connect_timeout(endpoint.connect_timeout)
        .timeout(endpoint.idle_timeout)
        .user_agent("svarog-speech")
        .build()
        .map_err(|source| format!("client HTTP : {}", status::describe(&source)))
}

fn commit(temp: &Path, path: &Path, found: &str) -> Result<(), Error> {
    fs::rename(temp, path).map_err(|source| unwritable(path, &source))?;
    verify::record(path, found)
}

/// Efface le provisoire s'il existe. L'échec qui remonte est celui du
/// téléchargement ; un provisoire qui résiste se signale, il ne le
/// remplace pas.
fn discard(temp: &Path) {
    match fs::remove_file(temp) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(path = %temp.display(), %error, "provisoire non effacé");
        }
    }
}

fn unwritable(path: &Path, source: &io::Error) -> Error {
    Error::OutputUnwritable {
        path: path.to_path_buf(),
        detail: source.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_points_at_the_fixed_host_under_the_documented_bounds() {
        let endpoint = Endpoint::production();
        assert!(endpoint.base_url.starts_with("https://huggingface.co/"));
        assert_eq!(endpoint.domains, &["huggingface.co", "hf.co"]);
        assert_eq!(endpoint.connect_timeout, Duration::from_secs(10));
        assert_eq!(endpoint.idle_timeout, Duration::from_secs(30));
    }
}
