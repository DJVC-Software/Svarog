//! Les médias générés dans l'index (SV-512, ADR 0021) : poser une
//! recette, la régler, adopter le fichier qu'une génération a produit.
//!
//! **Une recette prend son identifiant à la pose**, avant tout fichier :
//! c'est lui que les clips citent, et il ne change plus. Chaque fichier
//! produit ensuite devient l'entrée de cet identifiant, à la place du
//! précédent — le clip bascule sans que la timeline le sache.

use std::path::Path;

use svarog_timeline::{IdGen, MediaId, MediaRef};

use super::sequence_entry::count;
use super::{MediaEntry, MediaIndex, unix_now};
use crate::domain::Error;
use crate::fingerprint::fingerprint;
use crate::generated::{Generated, Recipe};
use crate::port::Prober;
use crate::sequence;

/// Un fichier produit, à adopter : où il est, et la clé de la recette
/// qui l'a produit.
#[derive(Clone, Copy, Debug)]
pub struct Produced<'a> {
    /// Le fichier, ou le dossier de ses images numérotées.
    pub path: &'a Path,
    /// La clé de la recette qui l'a produit.
    pub key: &'a str,
}

impl MediaIndex {
    /// Pose `recipe` sous un identifiant neuf de `ids`, sans fichier : le
    /// média a la forme de sa recette, et n'est encore jamais généré.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] si le générateur n'a plus d'identifiant.
    pub fn pose(&mut self, ids: &mut IdGen, recipe: Recipe) -> Result<MediaId, Error> {
        let id = ids.fresh().map_err(|source| Error::IdsExhausted {
            path: recipe.extension.clone().into(),
            source,
        })?;
        self.generated.insert(
            id,
            Generated {
                recipe,
                served: None,
            },
        );
        Ok(id)
    }

    /// La recette du média `id`, et la clé de ce qu'il sert ; `None` pour
    /// un média qui n'est pas généré.
    #[must_use]
    pub fn generated(&self, id: MediaId) -> Option<&Generated> {
        self.generated.get(&id)
    }

    /// Donne au média généré `id` la recette `recipe`. Son entrée, s'il en
    /// a une, reste celle de l'ancien fichier jusqu'à l'adoption du
    /// nouveau.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si `id` n'est pas un média généré.
    pub fn retune(&mut self, id: MediaId, recipe: Recipe) -> Result<(), Error> {
        let generated = self
            .generated
            .get_mut(&id)
            .ok_or(Error::UnknownMedia { id })?;
        generated.recipe = recipe;
        Ok(())
    }

    /// Fait de `produced` l'entrée du média généré `id` : sondé, identifié
    /// par son contenu, à la place du fichier d'avant. Un dossier est une
    /// suite d'images, lue à la cadence de la recette.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si `id` n'est pas un média généré ; celles
    /// de la sonde et de l'empreinte. L'entrée d'avant reste alors.
    pub fn adopt(
        &mut self,
        prober: &(impl Prober + ?Sized),
        id: MediaId,
        produced: Produced<'_>,
    ) -> Result<(), Error> {
        let rate = self
            .generated
            .get(&id)
            .ok_or(Error::UnknownMedia { id })?
            .recipe
            .frame_rate;
        let (path, info, print) = if sequence::is_sequence(produced.path) {
            let counted = count(prober, produced.path, rate)?;
            (counted.pattern, counted.info, counted.print)
        } else {
            let info = prober.probe(produced.path)?;
            let print = fingerprint(produced.path, info.duration)?;
            (produced.path.to_path_buf(), info, print)
        };
        let entry = MediaEntry {
            path,
            fingerprint: print,
            info,
            proxy: None,
            imported_at: unix_now(),
        };
        self.entries.insert(id, entry);
        if let Some(generated) = self.generated.get_mut(&id) {
            generated.served = Some(produced.key.to_owned());
        }
        Ok(())
    }

    /// Les médias générés, par identifiant croissant.
    pub fn generated_media(&self) -> impl Iterator<Item = (MediaId, &Generated)> {
        self.generated
            .iter()
            .map(|(id, generated)| (*id, generated))
    }
}

/// Le média `id` tel que la timeline le lit tant qu'il n'a pas de
/// fichier : la forme que sa recette promet. Un son généré est en
/// stéréo, ce que tout générateur de son du contrat produit
/// (docs/extensions/generateurs.md).
pub(super) fn promised(id: MediaId, generated: &Generated) -> MediaRef {
    let recipe = &generated.recipe;
    let video = recipe.output.has_video();
    MediaRef {
        id,
        duration: recipe.duration,
        has_video: video,
        audio_channels: if video { 0 } else { 2 },
        frame_rate: video.then_some(recipe.frame_rate),
    }
}
