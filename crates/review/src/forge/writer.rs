//! Ce que l'écriture de l'onglet Générer tient (SV-473) : les chaînes et
//! leurs exemples, le catalogue d'accroches d'où une demande peut partir,
//! et ce qu'on tape pour ajouter un exemple.
//!
//! **Les chaînes viennent de deux côtés** : celles qui ont déjà des
//! exemples, et les comptes de Diffusion, par leur nom — une même chaîne
//! publiée sur plusieurs réseaux n'y paraît qu'une fois.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::pen::Pen;
use super::presets::Presets;
use crate::domain::Styling;
use crate::insight::catalog::Catalog;
use crate::picker::Picker;

/// Les chaînes, leurs exemples et le catalogue.
#[derive(Debug, Default)]
pub(crate) struct Writer {
    /// Où les exemples se gardent ; aucun, et l'onglet n'en propose pas.
    pub pen: Option<Pen>,
    /// Les accroches du catalogue livré (SV-438).
    pub catalog: Catalog,
    /// Les noms des comptes de Diffusion.
    pub known: Vec<String>,
    /// Le texte d'un exemple à coller.
    pub paste: String,
    /// Le nom d'une chaîne neuve.
    pub naming: String,
    /// Où les préréglages gardés s'écrivent.
    pub presets: Option<Presets>,
    /// Les préréglages gardés, que le panneau « Textes » propose.
    pub kept: Vec<Styling>,
    /// Le sélecteur des exemples à importer, et la chaîne qui les attend.
    pub picker: Picker<()>,
}

impl Writer {
    /// L'écriture dont les exemples se gardent sous `dir`.
    pub(crate) fn new(dir: PathBuf) -> Self {
        let presets = Presets::new(&dir);
        Self {
            kept: presets.read(),
            presets: Some(presets),
            pen: Some(Pen::new(dir)),
            // Un catalogue livré faux est refusé par ses épreuves : vide,
            // l'onglet ne propose simplement aucune accroche.
            catalog: Catalog::shipped().unwrap_or_default(),
            ..Self::default()
        }
    }

    /// Les chaînes, sans doublon, dans l'ordre alphabétique.
    pub(crate) fn channels(&self) -> Vec<String> {
        let kept = self.pen.iter().flat_map(Pen::channels);
        let known = self.known.iter().cloned();
        let all: BTreeSet<String> = kept.chain(known).collect();
        all.into_iter().collect()
    }

    /// Le texte collé gardé comme exemple de `channel` ; ce qui est dit
    /// sous le champ.
    pub(crate) fn paste_example(&mut self, channel: &str) -> String {
        let text = self.paste.trim().to_owned();
        if text.is_empty() {
            return "rien à garder : coller un texte d'abord".into();
        }
        let title: String = text
            .split_whitespace()
            .take(4)
            .collect::<Vec<_>>()
            .join(" ");
        match self.add(channel, (&title, &text)) {
            Ok(file) => {
                self.paste.clear();
                format!("gardé dans « {channel} » : {file}")
            }
            Err(error) => error,
        }
    }

    /// Le `.txt` ou le `.md` de `path` gardé comme exemple de `channel`.
    pub(crate) fn import_example(&self, channel: &str, path: &std::path::Path) -> String {
        let read = super::brief::imported(path).map_err(|error| format!("non importé : {error}"));
        match read.and_then(|(title, text)| self.add(channel, (&title, &text))) {
            Ok(file) => format!("gardé dans « {channel} » : {file}"),
            Err(error) => error,
        }
    }

    /// `styling` gardé parmi les préréglages ; ce qui est dit.
    pub(crate) fn keep(&mut self, styling: &Styling) -> String {
        let Some(presets) = &self.presets else {
            return "aucun dossier où garder les préréglages".into();
        };
        match presets.keep(styling) {
            Ok(kept) => {
                self.kept = kept;
                format!("« {} » gardé dans Textes", styling.name)
            }
            Err(error) => format!("non gardé : {error}"),
        }
    }

    fn add(&self, channel: &str, example: (&str, &str)) -> Result<String, String> {
        let pen = self
            .pen
            .as_ref()
            .ok_or("aucun dossier où garder les exemples")?;
        pen.add(channel, example)
            .map_err(|error| format!("non gardé : {error}"))
    }
}
