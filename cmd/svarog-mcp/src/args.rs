//! Ligne de commande, lue à la main : `--http <addr>` et `--root <dir>`.
//!
//! `clap` n'arrive toujours pas ici, et c'est délibéré : SV-164 est un
//! ticket de sécurité, et échanger l'analyseur dans la même livraison y
//! mêlerait une régression sans rapport — les tests d'ici et celui du
//! binaire qui exerce `--http`. La dette est re-datée vers SV-165
//! (`--log-file`), qui n'a pas cette contrainte. Conséquence assumée :
//! `--help` ne publie toujours rien.
//!
//! **`--http` prend une adresse IP littérale et un port**, jamais un nom.
//! Un nom se résout, et `localhost` se résout ici en `::1`, là en
//! `127.0.0.1`, ailleurs en les deux : le serveur écouterait sur l'une
//! quand le client joint l'autre, et la décision de sécurité — boucle
//! locale ou non (`http/guard.rs`) — se prendrait sur une adresse que
//! l'opérateur n'a pas écrite.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Transport demandé sur la ligne de commande.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// stdin/stdout, le défaut (docs/INGENIERIE.md § 2.6).
    Stdio,
    /// `--http <addr>` : HTTP streamable (SV-166), sur cette adresse. Le
    /// port 0 laisse l'OS choisir ; l'adresse liée va au journal.
    Http(SocketAddr),
}

/// Ce que la ligne de commande déclare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Le transport à servir.
    pub transport: Transport,
    /// Les racines autorisées, dans l'ordre où elles ont été écrites. Vide
    /// veut dire « le répertoire courant », et c'est `svarog_mcp::Roots` qui
    /// l'applique : cet analyseur ne devine rien.
    pub roots: Vec<PathBuf>,
}

/// Argument refusé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// `--http` en dernier, sans adresse.
    #[error("--http attend une adresse (ex. 127.0.0.1:7777)")]
    MissingHttpAddress,
    /// `--http` suivi d'autre chose qu'une adresse IP et un port.
    #[error("--http {0} : adresse IP et port attendus (ex. 127.0.0.1:7777), jamais un nom")]
    InvalidHttpAddress(String),
    /// `--root` en dernier, sans répertoire.
    #[error("--root attend un répertoire")]
    MissingRootDir,
    /// Tout ce qui n'est ni `--http <addr>` ni `--root <dir>`.
    #[error("argument inconnu « {0} » (attendu : --http <addr>, --root <dir>)")]
    Unknown(String),
}

impl Args {
    /// Lit les arguments, sans le nom du programme.
    ///
    /// `--root` est répétable et s'accumule ; `--http` donné deux fois garde
    /// la dernière adresse, comme avant.
    ///
    /// # Errors
    ///
    /// [`Error`] ; rien n'est deviné, et un argument inconnu ne se saute
    /// pas.
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, Error> {
        let mut parsed = Self {
            transport: Transport::Stdio,
            roots: Vec::new(),
        };
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--http" {
                let addr = args.next().ok_or(Error::MissingHttpAddress)?;
                parsed.transport = Transport::Http(address(&addr)?);
            } else if arg == "--root" {
                let dir = args.next().ok_or(Error::MissingRootDir)?;
                parsed.roots.push(PathBuf::from(dir));
            } else {
                return Err(Error::Unknown(arg.to_string_lossy().into_owned()));
            }
        }
        Ok(parsed)
    }
}

fn address(written: &OsString) -> Result<SocketAddr, Error> {
    let written = written.to_string_lossy();
    written
        .parse()
        .map_err(|_| Error::InvalidHttpAddress(written.into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(list: &[&str]) -> Result<Args, Error> {
        Args::parse(list.iter().map(OsString::from))
    }

    #[test]
    fn no_argument_means_stdio_without_any_root() {
        assert_eq!(
            parsed(&[]),
            Ok(Args {
                transport: Transport::Stdio,
                roots: Vec::new(),
            })
        );
    }

    /// L'attendu est bâti de ses octets et de son port, pas relu d'une
    /// chaîne : une analyse qui perdrait le port ou un octet ne le rendrait
    /// pas.
    #[test]
    fn http_with_an_address_is_parsed() {
        assert_eq!(
            parsed(&["--http", "127.0.0.1:7777"]).map(|read| read.transport),
            Ok(Transport::Http(SocketAddr::from(([127, 0, 0, 1], 7777))))
        );
    }

    #[test]
    fn an_ipv6_address_is_written_between_brackets() {
        assert_eq!(
            parsed(&["--http", "[::1]:0"]).map(|read| read.transport),
            Ok(Transport::Http(SocketAddr::from((
                [0, 0, 0, 0, 0, 0, 0, 1_u16],
                0
            ))))
        );
    }

    #[test]
    fn http_without_address_is_refused() {
        assert_eq!(parsed(&["--http"]), Err(Error::MissingHttpAddress));
    }

    /// Un nom se résout, et pas partout en la même adresse : il est
    /// refusé, pas deviné.
    #[test]
    fn a_host_name_is_refused_as_an_http_address() {
        assert_eq!(
            parsed(&["--http", "localhost:7777"]),
            Err(Error::InvalidHttpAddress("localhost:7777".to_owned()))
        );
    }

    #[test]
    fn an_address_without_port_is_refused() {
        assert_eq!(
            parsed(&["--http", "127.0.0.1"]),
            Err(Error::InvalidHttpAddress("127.0.0.1".to_owned()))
        );
    }

    #[test]
    fn an_unknown_argument_is_named_in_the_error() {
        assert_eq!(
            parsed(&["--port", "7777"]),
            Err(Error::Unknown("--port".to_owned()))
        );
    }

    /// Chaque `--root` s'ajoute : n'en garder qu'une fermerait un
    /// répertoire que l'opérateur a nommé.
    #[test]
    fn every_root_is_kept_in_the_order_it_was_written() {
        assert_eq!(
            parsed(&["--root", "/un", "--root", "/deux"]).map(|read| read.roots),
            Ok(vec![PathBuf::from("/un"), PathBuf::from("/deux")])
        );
    }

    #[test]
    fn root_without_a_directory_is_refused() {
        assert_eq!(parsed(&["--root"]), Err(Error::MissingRootDir));
    }

    /// Les deux drapeaux se lisent dans le même passage, dans n'importe quel
    /// ordre.
    #[test]
    fn a_root_and_a_transport_are_read_together() {
        assert_eq!(
            parsed(&["--root", "/un", "--http", "127.0.0.1:7777"]),
            Ok(Args {
                transport: Transport::Http(SocketAddr::from(([127, 0, 0, 1], 7777))),
                roots: vec![PathBuf::from("/un")],
            })
        );
    }
}
