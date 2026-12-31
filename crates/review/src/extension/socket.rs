//! La section `[connector]` du manifeste (SV-498) : la fiche d'un
//! connecteur de publication qu'une extension fournit, jugée à la
//! frontière comme le reste du manifeste.
//!
//! **La fiche vient du manifeste, jamais du processus** : Diffusion la lit
//! au branchement, sans rien lancer (`docs/diffusion/connecteurs.md`), et
//! ce que Réglages montre est ce que l'utilisateur a activé, sous
//! l'empreinte du manifeste.

use serde::Deserialize;

use super::manifest::ManifestError;

/// La plus longue valeur admise d'un champ de la fiche.
const FIELD_MAX: usize = 200;

/// Les capacités qu'une fiche peut déclarer, par leur nom au manifeste.
pub const CAPABILITIES: [&str; 7] = [
    "accounts",
    "publish",
    "schedule",
    "status",
    "delete",
    "post_figures",
    "account_figures",
];

/// La fiche d'un connecteur d'extension, validée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Socket {
    /// Le nom d'usage du service.
    pub name: String,
    /// La lettre de son logo.
    pub glyph: char,
    /// La teinte de son logo.
    pub color: [u8; 3],
    /// La page où l'on crée sa clé ; vide si l'extension n'en dit pas.
    pub key_page: String,
    /// Ce que la clé porte, dit dans son champ (`jeton@instance`).
    pub key_hint: String,
    /// Ce qu'il sait faire, par leur nom de [`CAPABILITIES`].
    pub can: Vec<String>,
    /// Pourquoi il ne sait pas faire le reste.
    pub why: Vec<(String, String)>,
}

/// Ce que la section porte, avant jugement.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Written {
    name: String,
    glyph: String,
    color: String,
    #[serde(default)]
    key_page: String,
    #[serde(default)]
    key_hint: String,
    can: Vec<String>,
    #[serde(default)]
    why: std::collections::BTreeMap<String, String>,
}

impl Written {
    /// La fiche, si chaque champ suit sa règle.
    pub(super) fn judge(self) -> Result<Socket, ManifestError> {
        let short = |value: &str| value.chars().count() <= FIELD_MAX;
        if self.name.trim().is_empty() || !short(&self.name) {
            return Err(ManifestError::Field("connector.name"));
        }
        let mut glyph = self.glyph.chars();
        let (Some(letter), None) = (glyph.next(), glyph.next()) else {
            return Err(ManifestError::Field("connector.glyph"));
        };
        let color = color(&self.color).ok_or(ManifestError::Field("connector.color"))?;
        if !short(&self.key_page) {
            return Err(ManifestError::Field("connector.key_page"));
        }
        if !short(&self.key_hint) {
            return Err(ManifestError::Field("connector.key_hint"));
        }
        let known = |name: &String| CAPABILITIES.contains(&name.as_str());
        if self.can.is_empty() || !self.can.iter().all(known) {
            return Err(ManifestError::Field("connector.can"));
        }
        if !self
            .why
            .iter()
            .all(|(name, said)| known(name) && short(said))
        {
            return Err(ManifestError::Field("connector.why"));
        }
        Ok(Socket {
            name: self.name,
            glyph: letter,
            color,
            key_page: self.key_page,
            key_hint: self.key_hint,
            can: self.can,
            why: self.why.into_iter().collect(),
        })
    }
}

/// La teinte `#rrggbb`.
pub(super) fn color(written: &str) -> Option<[u8; 3]> {
    let hex = written.strip_prefix('#')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}
