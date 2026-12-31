//! Ce qu'une relève rapporte (SV-370) : les comptes reliés, les posts
//! publiés avec leurs compteurs, et ce qui a échoué, clé par clé. Une clé
//! refusée n'empêche pas les autres : sa raison remonte avec les chiffres
//! des autres. Nés avec Buffer, ces types sont ceux de tous les
//! connecteurs (SV-495) ; un cache d'avant eux se relit comme venu de
//! Buffer.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::harvest::Harvest;
use crate::connector::{BUFFER, ConnectorError};

/// Un compte de réseau social relié à un connecteur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Account {
    /// Son identifiant chez le connecteur, que ses posts reprennent.
    pub id: String,
    pub name: String,
    /// Le réseau, tel que Buffer le nomme : `tiktok`, `instagram`…
    pub network: String,
    pub disconnected: bool,
    /// Le compte du service qui le porte : l'adresse de son compte, ou le
    /// rang de sa clé.
    pub pack: String,
    /// Le rang de la clé qui le porte, depuis zéro, chez son connecteur.
    pub key: usize,
    /// Le connecteur qui le voit (SV-495).
    #[serde(default = "buffer")]
    pub connector: String,
    /// Son identifiant sur le réseau (`@djvc`), qui fait d'un compte vu
    /// par deux connecteurs le même ; vide, son nom en tient lieu.
    #[serde(default)]
    pub handle: String,
    /// L'adresse de son avatar, vide si le connecteur ne la dit pas.
    #[serde(default)]
    pub avatar: String,
    /// Ses abonnés, si son connecteur sait les relever.
    #[serde(default)]
    pub followers: Option<f64>,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            network: String::new(),
            disconnected: false,
            pack: String::new(),
            key: 0,
            connector: buffer(),
            handle: String::new(),
            avatar: String::new(),
            followers: None,
        }
    }
}

/// Le connecteur d'un compte gardé avant SV-495 : Buffer, le seul.
pub(crate) fn buffer() -> String {
    BUFFER.to_owned()
}

/// Un post publié, l'instant de sa publication en secondes depuis
/// l'époque Unix, ce qu'il a récolté, et sa fiche (SV-435). Un cache
/// d'avant la fiche se relit : elle y est vide.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Post {
    pub account: String,
    pub at: i64,
    pub harvest: Harvest,
    #[serde(default)]
    pub sheet: Sheet,
}

/// Ce qu'un post dit de lui-même (SV-435). Chaque champ est vide quand
/// Buffer ne l'a pas rendu.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Sheet {
    /// L'identifiant Buffer du post.
    pub id: String,
    pub text: String,
    /// Le lien du post sur son réseau.
    pub link: String,
    pub media: Media,
}

/// La nature d'un post.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Media {
    Video,
    Image,
    Text,
    #[default]
    Unknown,
}

impl Sheet {
    /// Les hashtags du texte, en minuscules, sans le `#`, dans leur ordre
    /// et sans doublon : Buffer n'a pas de champ pour eux, ils vivent dans
    /// le texte.
    pub(crate) fn hashtags(&self) -> Vec<String> {
        let mut tags: Vec<String> = Vec::new();
        for word in self.text.split(|c: char| c.is_whitespace() || c == ',') {
            let Some(tag) = word.strip_prefix('#') else {
                continue;
            };
            let tag: String = tag
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .flat_map(char::to_lowercase)
                .collect();
            if tag.chars().any(char::is_alphanumeric) && !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        tags
    }

    /// La clé qui suit un post d'une relève à l'autre : son identifiant,
    /// sinon son compte et son instant, pour les posts d'avant la fiche.
    pub(crate) fn key(&self, account: &str, at: i64) -> String {
        if self.id.is_empty() {
            format!("{account}@{at}")
        } else {
            self.id.clone()
        }
    }
}

/// Ce qu'une clé n'a pas rendu.
#[derive(Debug)]
pub(crate) struct Failure {
    /// Le connecteur de la clé.
    pub connector: String,
    /// Le rang de la clé chez lui, depuis zéro.
    pub key: usize,
    pub error: ConnectorError,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "clé {} : {}", self.key + 1, self.error)
    }
}

/// Une relève : ce que les connecteurs ont rendu à l'instant `at`, en secondes depuis
/// l'époque Unix.
#[derive(Debug, Default)]
pub(crate) struct Survey {
    pub accounts: Vec<Account>,
    pub posts: Vec<Post>,
    pub failures: Vec<Failure>,
    pub at: i64,
}

impl Survey {
    /// Cette relève, ou, si elle n'a rien rendu que des échecs, les
    /// chiffres de `before` avec ces échecs : une panne de Buffer n'efface
    /// pas les derniers chiffres connus, et leur heure reste la leur.
    pub(crate) fn over(self, before: Option<Self>) -> Self {
        let failed = self.accounts.is_empty() && !self.failures.is_empty();
        match before {
            Some(before) if failed && !before.accounts.is_empty() => Self {
                failures: self.failures,
                ..before
            },
            _ => self,
        }
    }
}
