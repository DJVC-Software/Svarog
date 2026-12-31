//! Les exemples d'écriture de chaque chaîne (SV-473) : les textes que le
//! créateur aime — anciens scripts, légendes, accroches — collés ou
//! importés depuis un `.txt` ou un `.md`, gardés avec la chaîne dans le
//! dossier de données de Svarog et envoyés comme exemples avec une
//! demande de texte.
//!
//! **Une chaîne est un dossier** : `ecriture/<nom>/`, son nom montré dans
//! `chaine.json`, chaque exemple un fichier texte à côté, qu'on peut
//! ouvrir et corriger hors de Svarog. Rien n'y entre que du texte de
//! l'utilisateur ; aucune clé.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::brief::is_text;
use super::store::{slug, written};

/// Le fichier qui nomme une chaîne, dans son dossier.
const NAME: &str = "chaine.json";

/// Un exemple d'écriture : son fichier, et son texte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Example {
    pub file: String,
    pub text: String,
}

#[derive(Serialize, Deserialize)]
struct Named {
    name: String,
}

/// Les chaînes et leurs exemples, sous un dossier.
#[derive(Clone, Debug)]
pub(crate) struct Pen {
    dir: PathBuf,
}

impl Pen {
    /// Les chaînes gardées sous `dir`.
    pub(crate) const fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Les chaînes, par leur nom, dans l'ordre alphabétique.
    pub(crate) fn channels(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| fs::read(entry.path().join(NAME)).ok())
            .filter_map(|bytes| serde_json::from_slice::<Named>(&bytes).ok())
            .map(|named| named.name)
            .collect();
        names.sort();
        names
    }

    /// Les exemples de `channel`, par nom de fichier.
    pub(crate) fn examples(&self, channel: &str) -> Vec<Example> {
        let mut examples: Vec<Example> = fs::read_dir(self.folder(channel))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| is_text(path))
            .filter_map(|path| {
                let text = fs::read_to_string(&path).ok()?;
                let file = path.file_name()?.to_string_lossy().into_owned();
                Some(Example { file, text })
            })
            .collect();
        examples.sort_by(|a, b| a.file.cmp(&b.file));
        examples
    }

    /// `text` gardé comme exemple de `channel`, sous un nom tiré de
    /// `title`, la chaîne créée si elle n'existait pas ; le nom du fichier.
    pub(crate) fn add(&self, channel: &str, (title, text): (&str, &str)) -> io::Result<String> {
        let folder = self.folder(channel);
        fs::create_dir_all(&folder)?;
        let named = serde_json::to_vec(&Named {
            name: channel.to_owned(),
        })?;
        fs::write(folder.join(NAME), named)?;
        let path = written(&folder, (&slug(title), "md"), text.as_bytes())?;
        Ok(path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default())
    }

    /// L'exemple `file` de `channel` retiré.
    pub(crate) fn remove(&self, channel: &str, file: &str) -> io::Result<()> {
        let path = self.folder(channel).join(file);
        // Un nom qui sortirait du dossier de la chaîne n'est pas un exemple.
        if Path::new(file).components().count() != 1 || !is_text(&path) {
            return Err(io::Error::other("pas un exemple de la chaîne"));
        }
        fs::remove_file(path)
    }

    fn folder(&self, channel: &str) -> PathBuf {
        self.dir.join(slug(channel))
    }
}
