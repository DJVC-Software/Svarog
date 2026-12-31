//! Ce que la fenêtre fait de l'album de la timeline (SV-395) : le recevoir
//! du binaire avec son cache disque, l'ouvrir au début de chaque image sur
//! les réponses arrivées, et demander au serveur, à la fin, ce que le
//! dessin n'a trouvé ni en mémoire ni sur le disque.

use std::path::PathBuf;

use egui::Context;

use super::Window;
use crate::album::Album;
use crate::domain::Phase;

impl Window {
    /// L'album garde ses images et ses pics sous `root` d'un lancement à
    /// l'autre ; sans lui, en mémoire seulement.
    pub fn keep_album(&mut self, root: PathBuf) {
        self.album = Album::new(Some(root));
    }

    /// Les réponses arrivées remises à l'album, et les médias de la scène
    /// montrée nommés pour son disque.
    pub(super) fn open_album(&mut self, ctx: &Context) {
        let landed = self.review.glanced();
        let media = match self.review.phase() {
            Phase::Attached(desk) => desk.scene().facts().media.as_slice(),
            _ => &[],
        };
        self.album.begin(ctx, media, landed);
    }

    /// Ce qui a manqué au dessin, demandé au serveur — par une fenêtre qui
    /// a reçu son album seulement. Sans dossier où les garder, les mêmes
    /// images se redemanderaient à chaque lancement : la fenêtre embarquée
    /// sans cache (les épreuves, un hôte qui ne le donne pas) dessine ses
    /// clips sans vignettes plutôt que de charger le serveur.
    pub(super) fn glance(&mut self) {
        if !self.album.kept() {
            return;
        }
        if let Some(call) = self.review.glance(self.album.wanted()) {
            self.link.send(call);
        }
    }
}
