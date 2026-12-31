//! Les fichiers déposés sur la fenêtre de montage (SV-350) : egui rend le
//! chemin de chacun, jugé à la frontière (`domain/import.rs`), et chacun
//! est importé par `media_import`, un appel par fichier, dans un seul
//! échange avec le serveur (`client/import.rs`).
//!
//! **Un dépôt attend que la fenêtre soit libre.** Le modèle ne tient qu'un
//! appel à la fois, et l'import d'un fichier, que le serveur sonde, dont il
//! tire une vignette et, au-delà de 1080p, un proxy, peut être en vol quand
//! un autre tombe : les fichiers attendent avec la fenêtre, puis partent
//! ensemble à la première image où le modèle en accepte l'écriture et où
//! aucun geste n'est tenu. Parti sous un geste, l'import ferait tomber son
//! relâchement, qui ne trouverait plus le modèle libre.
//!
//! **`Importer…` passe par ici aussi** (SV-387) : le fichier que son
//! sélecteur rend attend avec les fichiers déposés.
//!
//! **L'accueil prend les projets déposés** (SV-355, `welcome.rs`) : seuls
//! les fichiers déposés sur la fenêtre d'un projet lancé passent ici, un
//! `.svarog` compris, que le serveur refuse alors comme tout fichier qui
//! n'est pas un média.

use std::path::PathBuf;

use egui::Context;

use super::Window;
use crate::domain::{Call, Dropped};

impl Window {
    /// Les fichiers que le Convertisseur rend (SV-371), importés comme un
    /// dépôt : ils attendent comme lui que la fenêtre soit libre.
    pub fn import_files(&mut self, files: &[PathBuf]) {
        self.dropped
            .extend(files.iter().map(|file| Dropped::new(file)));
    }

    /// Les fichiers déposés à cette image, ajoutés à ceux qui attendent ;
    /// et leur import, si le modèle le fait partir.
    pub(super) fn import(&mut self, ctx: &Context) -> Option<Call> {
        let dropped: Vec<Dropped> = ctx.input(|input| {
            let files = input.raw.dropped_files.iter();
            files.map(|file| Dropped::new(file.path())).collect()
        });
        self.dropped.extend(dropped);
        if let Some(((), picked)) = self.importer.take() {
            self.dropped.push(Dropped::new(&picked));
        }
        if self.dropped.is_empty() || self.hand.holding() {
            return None;
        }
        let call = self.review.import(&self.dropped)?;
        self.dropped.clear();
        Some(call)
    }
}

#[cfg(all(test, unix))]
impl Window {
    /// Le sélecteur de `Importer…` remplacé par `program`, qu'une épreuve
    /// fait répondre à la place de zenity.
    pub(super) fn pick_with(&mut self, program: PathBuf) {
        self.importer = crate::picker::Picker::new(program);
    }
}
