//! La version de ffmpeg, lue dans la bannière de `ffmpeg -version`.
//!
//! Première ligne : `ffmpeg version 7.1.1-3ubuntu5 Copyright …`. Le jeton
//! qui suit `version` varie selon la distribution (`n7.1`, `9.0.1-full_build`,
//! `7.0-static`) ; seul `majeure.mineure` en tête compte, le correctif ne
//! change pas les filtres. Un instantané git (`N-118000-g0123abc`) n'a pas
//! de numéro : il est illisible, pas « récent ».

use std::fmt;

use serde::{Deserialize, Serialize};

use super::error::Error;

const BANNER_PREFIX: &str = "ffmpeg version ";

/// `majeure.mineure` d'un ffmpeg ; s'ordonne comme les versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version {
    /// Numéro majeur (`7` dans `7.1.1`).
    pub major: u32,
    /// Numéro mineur (`1` dans `7.1.1`).
    pub minor: u32,
}

impl Version {
    /// Lit la version dans la sortie de `ffmpeg -version`.
    ///
    /// # Errors
    ///
    /// [`Error::Unparseable`] avec la ligne fautive : la bannière, ou la
    /// première ligne si aucune ne commence par `ffmpeg version`.
    pub(super) fn from_banner(stdout: &str) -> Result<Self, Error> {
        let banner = stdout
            .lines()
            .find(|line| line.starts_with(BANNER_PREFIX))
            .or_else(|| stdout.lines().next())
            .unwrap_or_default();
        banner
            .strip_prefix(BANNER_PREFIX)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(parse_token)
            .ok_or_else(|| Error::Unparseable {
                output: banner.to_owned(),
            })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

// `n7.1` (gentoo, msys2) porte un `n` devant ; tout ce qui suit le mineur
// (`.1`, `-static`, `-full_build`) est ignoré.
fn parse_token(token: &str) -> Option<Version> {
    let numbers = token.strip_prefix('n').unwrap_or(token);
    let mut parts = numbers.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some(Version { major, minor })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_two_numbers_of_a_distribution_token_are_the_version() -> Result<(), Error> {
        let banner = "ffmpeg version 9.0.1-full_build-www.gyan.dev Copyright (c) 2000-2026\n\
                      built with gcc 16.1.0\n";
        assert_eq!(
            Version::from_banner(banner)?,
            Version { major: 9, minor: 0 }
        );
        assert_eq!(
            Version::from_banner("ffmpeg version n7.1 Copyright")?,
            Version { major: 7, minor: 1 }
        );
        assert_eq!(
            Version::from_banner("ffmpeg version 4.4.2-0ubuntu0.22.04.1 Copyright")?,
            Version { major: 4, minor: 4 }
        );
        Ok(())
    }

    #[test]
    fn a_git_snapshot_without_number_is_unparseable_and_quoted() {
        let banner = "ffmpeg version N-118000-g0123abc Copyright (c) 2000-2026";
        assert!(matches!(
            Version::from_banner(banner),
            Err(Error::Unparseable { output }) if output == banner
        ));
    }

    #[test]
    fn an_empty_or_foreign_output_is_unparseable() {
        assert!(matches!(
            Version::from_banner(""),
            Err(Error::Unparseable { output }) if output.is_empty()
        ));
        assert!(matches!(
            Version::from_banner("not ffmpeg at all\n"),
            Err(Error::Unparseable { output }) if output == "not ffmpeg at all"
        ));
    }

    #[test]
    fn versions_order_by_major_then_minor() {
        let v4_4 = Version { major: 4, minor: 4 };
        let v7_0 = Version { major: 7, minor: 0 };
        let v7_1 = Version { major: 7, minor: 1 };
        assert!(v4_4 < v7_0);
        assert!(v7_0 < v7_1);
        assert_eq!(v7_1.to_string(), "7.1");
    }
}
