//! Ce qu'un connecteur dit de lui-même (SV-495) : son nom, son logo de
//! service, la page où l'on crée sa clé, et ce qu'il sait faire. Ce qu'il
//! ne sait pas faire porte sa raison : la fenêtre le grise et la dit,
//! jamais elle ne le simule.

/// Ce qu'un connecteur peut savoir faire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Capability {
    /// Lister les comptes que la clé relie.
    Accounts,
    /// Publier tout de suite.
    Publish,
    /// Programmer un post à une heure dite.
    Schedule,
    /// Lire l'état des posts : programmé, parti, en échec.
    Status,
    /// Supprimer un post qui n'est pas parti.
    Delete,
    /// Relever les chiffres d'un post publié.
    PostFigures,
    /// Relever les chiffres d'un compte : ses abonnés.
    AccountFigures,
}

impl Capability {
    /// Toutes, dans l'ordre où Réglages les montre.
    pub(crate) const ALL: [Self; 7] = [
        Self::Accounts,
        Self::Publish,
        Self::Schedule,
        Self::Status,
        Self::Delete,
        Self::PostFigures,
        Self::AccountFigures,
    ];

    /// Son nom dans Réglages.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Accounts => "Comptes",
            Self::Publish => "Publier",
            Self::Schedule => "Programmer",
            Self::Status => "État des posts",
            Self::Delete => "Supprimer",
            Self::PostFigures => "Chiffres des posts",
            Self::AccountFigures => "Chiffres des comptes",
        }
    }

    /// Ce qu'elle fait, après « ne sait pas ».
    pub(crate) const fn verb(self) -> &'static str {
        match self {
            Self::Accounts => "lister les comptes",
            Self::Publish => "publier",
            Self::Schedule => "programmer un post",
            Self::Status => "lire l'état d'un post",
            Self::Delete => "supprimer un post",
            Self::PostFigures => "relever les chiffres d'un post",
            Self::AccountFigures => "relever les chiffres d'un compte",
        }
    }
}

/// La fiche d'un connecteur.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Card {
    /// Son identifiant, en minuscules : `buffer`. Il nomme sa clé au
    /// trousseau et range ses comptes ; il ne change jamais.
    pub id: String,
    /// Son nom d'usage : `Buffer`.
    pub name: String,
    /// La lettre de son logo, et sa teinte : un logo de service est un
    /// glyphe simple, jamais la marque copiée.
    pub glyph: (char, [u8; 3]),
    /// La page où l'on crée sa clé.
    pub key_page: String,
    /// Ce qu'il sait faire.
    pub can: Vec<Capability>,
    /// Pourquoi il ne sait pas faire le reste, capacité par capacité.
    pub why: Vec<(Capability, String)>,
    /// Le réseau qu'il publie seul, sous le nom de `tabs/network/` : son
    /// logo remplace le glyphe (SV-497). Vide pour un service qui en
    /// publie plusieurs.
    pub network: String,
    /// Ce que la clé porte, dit dans son champ : `jeton@instance`. Vide,
    /// le champ dit « Clé d'API » et le nom du connecteur.
    pub key_hint: String,
    /// Vrai s'il envoie lui-même les fichiers du poste : Publier ne les
    /// dépose pas sur le site Svarog pour lui (SV-497).
    pub reads_files: bool,
    /// Vrai si sa clé s'obtient par un consentement dans le navigateur
    /// ([`Connector::authorize`](super::Connector::authorize)) plutôt
    /// qu'en la collant (SV-497).
    pub consent: bool,
}

impl Card {
    /// Vrai s'il sait faire `capability`.
    pub(crate) fn can(&self, capability: Capability) -> bool {
        self.can.contains(&capability)
    }

    /// Pourquoi il ne sait pas faire `capability` ; rien s'il sait.
    pub(crate) fn lack(&self, capability: Capability) -> Option<String> {
        if self.can(capability) {
            return None;
        }
        let said = self.why.iter().find(|(lacked, _)| *lacked == capability);
        Some(said.map_or_else(
            || format!("{} ne le déclare pas", self.name),
            |(_, why)| why.clone(),
        ))
    }
}
