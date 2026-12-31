//! `svarog-mcp extension new <nom> [--python|--node|--rust] [--dir <dossier>]`
//! (SV-498) : le squelette d'une extension qui marche, un manifeste, un
//! outil d'exemple, son épreuve et un README, dans le langage choisi.
//!
//! **Le squelette tombe par défaut là où la fenêtre cherche les
//! extensions** (`extensions/` des données de Svarog, ADR 0019) : Réglages
//! le liste aussitôt, et il n'attend que d'être activé. `--dir` le pose
//! ailleurs.
//!
//! **Le nom se juge comme la fenêtre le jugera** : le manifeste écrit est
//! relu par `Manifest::parse` avant que rien ne touche le disque, et un
//! dossier qui existe déjà n'est jamais écrasé.
//!
//! Les modèles sont dans `cmd/svarog-mcp/kit/`, compilés dans le binaire :
//! `{{nom}}` y devient le nom, `{{titre}}` le titre qu'on en tire.
//!
//! Les autres sous-commandes, `install`, `list`, `update` et `remove`,
//! sont dans `kit/manage.rs` (SV-511).

pub(crate) mod manage;

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use svarog_review::{MANIFEST, Manifest, ManifestError};

/// Le langage d'un squelette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Language {
    /// Python et le SDK MCP officiel, version 2 ; le défaut.
    Python,
    /// Node et le SDK MCP officiel.
    Node,
    /// Rust et `rmcp`.
    Rust,
}

/// Ce que la ligne `extension new` demande.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct New {
    /// Le nom de l'extension, et de son dossier.
    pub name: String,
    pub language: Language,
    /// Le dossier où créer le sien ; celui des extensions sans `--dir`.
    pub dir: Option<PathBuf>,
}

/// Ce qui empêche un squelette.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    /// La ligne ne se lit pas.
    #[error(
        "usage : svarog-mcp extension new <nom> [--python|--node|--rust] [--dir <dossier>] ({0})"
    )]
    Usage(String),
    /// Le nom serait refusé par la fenêtre.
    #[error("{0}")]
    Name(ManifestError),
    /// Le dossier de l'extension existe déjà.
    #[error("{} existe déjà : choisis un autre nom ou un autre dossier", .0.display())]
    Exists(PathBuf),
    /// Un fichier ne s'écrit pas.
    #[error("écrire {} : {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
}

/// Un fichier d'un modèle : son chemin dans le squelette, et son texte.
type Template = (&'static str, &'static str);

const PYTHON: [Template; 4] = [
    (MANIFEST, include_str!("../kit/python/extension.toml")),
    ("main.py", include_str!("../kit/python/main.py")),
    ("test_main.py", include_str!("../kit/python/test_main.py")),
    ("README.md", include_str!("../kit/python/README.md")),
];

const NODE: [Template; 6] = [
    (MANIFEST, include_str!("../kit/node/extension.toml")),
    ("package.json", include_str!("../kit/node/package.json")),
    ("server.mjs", include_str!("../kit/node/server.mjs")),
    ("main.mjs", include_str!("../kit/node/main.mjs")),
    (
        "server.test.mjs",
        include_str!("../kit/node/server.test.mjs"),
    ),
    ("README.md", include_str!("../kit/node/README.md")),
];

const RUST: [Template; 4] = [
    (MANIFEST, include_str!("../kit/rust/extension.toml")),
    ("Cargo.toml", include_str!("../kit/rust/Cargo.toml")),
    ("src/main.rs", include_str!("../kit/rust/src/main.rs")),
    ("README.md", include_str!("../kit/rust/README.md")),
];

impl New {
    /// Ce que demandent `args`, ce qui suit `extension`.
    ///
    /// # Errors
    ///
    /// [`Error::Usage`] pour une ligne qui n'est pas `new <nom>` suivie
    /// des drapeaux connus.
    pub(crate) fn parse(args: &[OsString]) -> Result<Self, Error> {
        let mut args = args.iter().map(|arg| arg.to_string_lossy().into_owned());
        if args.next().as_deref() != Some("new") {
            return Err(Error::Usage("seule « new » existe".into()));
        }
        let name = args
            .next()
            .ok_or_else(|| Error::Usage("nom absent".into()))?;
        let mut new = Self {
            name,
            language: Language::Python,
            dir: None,
        };
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--python" => new.language = Language::Python,
                "--node" => new.language = Language::Node,
                "--rust" => new.language = Language::Rust,
                "--dir" => {
                    let dir = args
                        .next()
                        .ok_or_else(|| Error::Usage("--dir sans dossier".into()))?;
                    new.dir = Some(PathBuf::from(dir));
                }
                _ => return Err(Error::Usage(format!("argument inconnu « {arg} »"))),
            }
        }
        Ok(new)
    }

    /// Le squelette, écrit dans `parent/<nom>` ; son dossier.
    ///
    /// # Errors
    ///
    /// [`Error::Name`] pour un nom que la fenêtre refuserait,
    /// [`Error::Exists`] si le dossier est déjà là, [`Error::Write`] si un
    /// fichier ne s'écrit pas.
    pub(crate) fn create(&self, parent: &Path) -> Result<PathBuf, Error> {
        let title = title(&self.name);
        let files: Vec<(&str, String)> = templates(self.language)
            .iter()
            .map(|(path, text)| (*path, filled(text, &self.name, &title)))
            .collect();
        let manifest = files.iter().find(|(path, _)| *path == MANIFEST);
        if let Some((_, text)) = manifest {
            Manifest::parse(text, &self.name).map_err(Error::Name)?;
        }
        let root = parent.join(&self.name);
        if root.exists() {
            return Err(Error::Exists(root));
        }
        for (path, text) in files {
            write(&root.join(path), &text)?;
        }
        Ok(root)
    }
}

fn templates(language: Language) -> &'static [Template] {
    match language {
        Language::Python => &PYTHON,
        Language::Node => &NODE,
        Language::Rust => &RUST,
    }
}

/// Le titre de `name` : ses mots, le premier en capitale (`mon-outil` →
/// « Mon outil »).
fn title(name: &str) -> String {
    let words = name.split('-').filter(|word| !word.is_empty());
    let joined = words.collect::<Vec<_>>().join(" ");
    let mut chars = joined.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// `text`, ses marques remplacées.
fn filled(text: &str, name: &str, title: &str) -> String {
    text.replace("{{nom}}", name).replace("{{titre}}", title)
}

/// `text` dans `path`, son dossier créé.
fn write(path: &Path, text: &str) -> Result<(), Error> {
    let failed = |source| Error::Write {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    fs::write(path, text).map_err(failed)
}

#[cfg(test)]
mod tests;
