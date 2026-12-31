//! Les constats mesurés sur les posts (SV-436), passés à la fenêtre du
//! projet lancé pour ses conseils avant publication (SV-439) ; et les
//! noms des comptes, chaînes de l'écriture (SV-473) ; et les extensions
//! que Recharger relance (SV-498).

use super::{Launch, Screen, Studio};
use crate::extension::Found;
use crate::insight::{Curves, Lessons};

impl<L: Launch> Studio<L> {
    /// Relance les extensions `actives` : dans la fenêtre du projet ouvert,
    /// et pour les prochains lancements de l'accueil.
    pub fn reload_extensions(&mut self, actives: Vec<Found>) {
        self.launcher.remount(&actives);
        if let Screen::Montage(window) = &mut self.screen {
            window.reload_extensions(actives);
        }
    }
}

impl<L> Studio<L> {
    /// Les constats que Diffusion tient à jour ; rien sur l'accueil, où
    /// aucun montage n'est à conseiller.
    pub fn learn(&mut self, lessons: Lessons) {
        if let Screen::Montage(window) = &mut self.screen {
            window.learn(lessons);
        }
    }

    /// Les courbes de rétention que Diffusion tient à jour (SV-464) ;
    /// rien sur l'accueil.
    pub fn know_curves(&mut self, curves: &Curves) {
        if let Screen::Montage(window) = &mut self.screen {
            window.know_curves(curves);
        }
    }

    /// Les noms des comptes de Diffusion, chaînes de l'onglet Générer
    /// (SV-473) ; rien sur l'accueil.
    pub fn know_channels(&mut self, names: Vec<String>) {
        if let Screen::Montage(window) = &mut self.screen {
            window.know_channels(names);
        }
    }
}
