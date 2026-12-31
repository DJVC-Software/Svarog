//! Ce que la fenêtre fait de l'onglet Générer (SV-472) : le recevoir du
//! binaire, qui lui prête les fournisseurs de Réglages, nomme le projet
//! à côté duquel le fil se garde et le dossier où les chaînes gardent
//! leurs exemples d'écriture (SV-473) ; puis les noms des comptes de
//! Diffusion, que l'écriture propose comme chaînes.

use std::path::Path;

use super::Window;
use crate::domain::ProjectPath;
use crate::forge::{Forge, Writer};
use crate::provider::SharedProviders;

impl Window {
    /// L'onglet Générer du projet `project`, ses envois par `providers`,
    /// les exemples d'écriture sous `writing` ; sans lui, les sources
    /// n'ont pas cet onglet.
    pub fn forge(&mut self, providers: SharedProviders, project: &ProjectPath, writing: &Path) {
        let mut forge = Forge::new(providers, project);
        forge.writer = Writer::new(writing.to_path_buf());
        self.forge = Some(forge);
    }

    /// Les noms des comptes de Diffusion, chaînes de l'écriture (SV-473).
    pub fn know_channels(&mut self, names: Vec<String>) {
        if let Some(forge) = &mut self.forge {
            forge.writer.known = names;
        }
    }
}
