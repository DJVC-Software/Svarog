//! Le lien collé : https, sans identifiants ni port, d'un hôte des quatre
//! réseaux. Le reste est refusé avant tout lancement : yt-dlp sait lire
//! bien d'autres sites, et rien ne doit le mener ailleurs que là où le
//! poste publie.

/// Un réseau dont le poste convertit les liens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    TikTok,
    Instagram,
    X,
    YouTube,
}

impl Network {
    /// Le nom que les fichiers rendus portent en tête.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::TikTok => "tiktok",
            Self::Instagram => "instagram",
            Self::X => "x",
            Self::YouTube => "youtube",
        }
    }

    /// Le nom que la page montre.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TikTok => "TikTok",
            Self::Instagram => "Instagram",
            Self::X => "X",
            Self::YouTube => "YouTube",
        }
    }

    fn of_host(host: &str) -> Option<Self> {
        let host = ["www.", "m.", "mobile."]
            .iter()
            .find_map(|prefix| host.strip_prefix(prefix))
            .unwrap_or(host);
        match host {
            "tiktok.com" | "vm.tiktok.com" | "vt.tiktok.com" => Some(Self::TikTok),
            "instagram.com" => Some(Self::Instagram),
            "x.com" | "twitter.com" => Some(Self::X),
            "youtube.com" | "music.youtube.com" | "youtu.be" => Some(Self::YouTube),
            _ => None,
        }
    }
}

/// Ce qui fait refuser un lien.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    #[error("Colle un lien https de TikTok, Instagram, X ou YouTube.")]
    Unsupported,
}

/// Un lien jugé, et son réseau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub network: Network,
    pub url: String,
}

impl Link {
    /// Le lien que `typed` porte, espaces de bord retirés.
    ///
    /// # Errors
    ///
    /// [`LinkError::Unsupported`] pour tout autre lien.
    pub fn parse(typed: &str) -> Result<Self, LinkError> {
        let url = typed.trim();
        let rest = url.strip_prefix("https://").ok_or(LinkError::Unsupported)?;
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let odd = |c: char| c.is_whitespace() || c.is_control();
        if host.contains(['@', ':']) || url.chars().any(odd) {
            return Err(LinkError::Unsupported);
        }
        let network = Network::of_host(&host.to_ascii_lowercase()).ok_or(LinkError::Unsupported)?;
        Ok(Self {
            network,
            url: url.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Link, LinkError, Network};

    #[test]
    fn links_of_the_four_networks_are_taken_with_their_network() {
        for (typed, network) in [
            ("https://www.tiktok.com/@a/video/1", Network::TikTok),
            ("https://vm.tiktok.com/ZM1/", Network::TikTok),
            ("https://www.instagram.com/reel/abc/", Network::Instagram),
            ("https://x.com/a/status/1", Network::X),
            ("https://mobile.twitter.com/a/status/1", Network::X),
            (" https://youtu.be/xyz\n", Network::YouTube),
        ] {
            assert_eq!(
                Link::parse(typed).map(|link| link.network),
                Ok(network),
                "{typed}"
            );
        }
    }

    #[test]
    fn any_other_link_is_refused_before_a_launch() {
        for typed in [
            "http://www.tiktok.com/@a/video/1",
            "https://evil.com/x",
            "https://user@tiktok.com/x",
            "https://www.tiktok.com.evil.com/",
            "https://tiktok.com:444/x",
            "--exec=rm",
            "https://x.com/a b",
        ] {
            assert_eq!(Link::parse(typed), Err(LinkError::Unsupported), "{typed}");
        }
    }
}
