//! `OTIO_SCHEMA` : le nom et la version qu'un objet déclare, et le plafond
//! de ce que cette lecture lit.
//!
//! OTIO versionne **chaque schéma séparément** : un fichier n'a aucune
//! version d'ensemble, et un `Clip.2` voisine avec un `RationalTime.1`. Le
//! nom dit quoi lire, la version jusqu'où. Les deux se lisent d'une chaîne
//! `Nom.version` dont la version est ce qui suit le **dernier** point : le
//! nom est ce qui reste, points compris, plutôt que le premier segment —
//! ainsi un nom composé ne fait pas passer sa fin pour un numéro.
//!
//! Le plafond est celui de **cette** lecture, jamais celui de la
//! bibliothèque de référence : `opentimelineio` 0.18.1 réécrit nos `Clip.1`
//! en `Clip.2` (SV-117, obstacle 4), donc `Clip.2` se lit ; `Clip.3` est
//! refusé tant que personne n'a dit ce qu'il porte de plus, le lire comme la
//! version connue en perdrait une part sans le dire. Un nom que la lecture
//! ne connaît pas n'a pas de plafond à opposer : sa version ne veut rien
//! dire pour nous, et c'est l'objet entier qui part dans `dropped`.

use crate::error::Error;

/// Le nom et la version d'un objet : `"Clip.2"` → `Clip`, 2.
#[derive(Debug)]
pub(super) struct Schema<'a> {
    /// Le nom, sans sa version.
    pub(super) name: &'a str,
    /// La version que l'objet déclare, jamais nulle.
    pub(super) version: u32,
}

impl<'a> Schema<'a> {
    /// Le schéma que `declared` déclare, lu à `at` dans le document.
    ///
    /// # Errors
    ///
    /// [`Error::OtioField`] si `declared` n'est pas `Nom.version`, ou si sa
    /// version est nulle : la numérotation des schémas commence à 1, comme
    /// celle du fichier projet (ADR 0005), et un zéro n'est pas une version
    /// ancienne à lire au mieux.
    pub(super) fn read(declared: &'a str, at: &str) -> Result<Self, Error> {
        let refusal = || {
            super::field_refusal(
                at,
                &format!("« OTIO_SCHEMA » vaut « {declared} », attendu « Nom.version »"),
            )
        };
        let (name, version) = declared.rsplit_once('.').ok_or_else(refusal)?;
        let version: u32 = version.parse().map_err(|_| refusal())?;
        if name.is_empty() || version == 0 {
            return Err(refusal());
        }
        Ok(Self { name, version })
    }

    /// Vérifie que la version ne passe pas `ceiling`.
    ///
    /// # Errors
    ///
    /// [`Error::OtioSchemaTooNew`], qui nomme la place, le schéma, la version
    /// déclarée puis celle qui est lue.
    pub(super) fn at_most(&self, ceiling: u32, at: &str) -> Result<(), Error> {
        if self.version > ceiling {
            return Err(Error::OtioSchemaTooNew {
                at: at.to_owned(),
                schema: self.name.to_owned(),
                found: self.version,
                supported: ceiling,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
