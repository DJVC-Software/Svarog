//! Ce que le générateur dit d'un identifiant qu'un fichier porte : servi
//! ou non, et le relever au-delà.
//!
//! Le générateur s'écrit par son prochain identifiant, jamais redérivé de
//! ce que la timeline porte (`ids.rs`). Un fichier retouché à la main peut
//! donc porter un identifiant que ce prochain n'a pas dépassé, et
//! [`IdGen::fresh`] le resservirait : deux entités indiscernables.
//! [`Timeline::validate`](crate::Timeline::validate) le rapporte,
//! [`Timeline::repair`](crate::Timeline::repair) relève le prochain.

use crate::ids::{AnyId, IdGen};

impl IdGen {
    /// Ce générateur ne servira jamais `id` : il est sous le prochain
    /// identifiant — servi par lui, ou par celui dont il reprend le compte —
    /// ou bien le générateur est épuisé et ne sert plus rien. Le dernier
    /// identifiant possible, `u64::MAX`, ne se sert jamais ([`IdGen::fresh`]
    /// refuse avant) : porté, il n'a rien à craindre d'un générateur relevé
    /// jusqu'à lui.
    pub(crate) fn has_served(&self, id: AnyId) -> bool {
        id.raw() < self.next || self.next == u64::MAX
    }

    /// Relève le prochain identifiant au-delà de `id`, s'il ne l'est pas
    /// déjà : `id` ne sera jamais servi. Au-delà du dernier identifiant
    /// possible, il n'y a rien à servir : le générateur est épuisé, et
    /// [`IdGen::fresh`] le dit.
    pub(crate) fn skip_past(&mut self, id: AnyId) {
        self.next = self.next.max(id.raw().saturating_add(1));
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::ids::{ClipId, MarkerId, TrackId};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn has_served_holds_below_the_next_identifier_only() -> TestResult {
        let mut ids = IdGen::new();
        let clip: ClipId = ids.fresh()?;
        let track: TrackId = ids.fresh()?;
        assert!(ids.has_served(clip.into()) && ids.has_served(track.into()));
        // Un autre générateur nomme pareil : ses identifiants sont ceux
        // qu'un fichier forgé porterait.
        let mut other = IdGen { next: 2 };
        let forged: MarkerId = other.fresh()?;
        assert!(
            !ids.has_served(forged.into()),
            "{forged:?} n'a pas été servi"
        );
        assert!(other.has_served(forged.into()));
        Ok(())
    }

    #[test]
    fn skip_past_raises_the_next_identifier_and_never_lowers_it() -> TestResult {
        let mut ids = IdGen::new();
        let mut other = IdGen { next: 6 };
        let forged: ClipId = other.fresh()?;
        ids.skip_past(forged.into());
        assert!(ids.has_served(forged.into()));
        assert_eq!(ids.fresh::<ClipId>()?, ClipId(7), "juste au-delà");
        let early: ClipId = IdGen::new().fresh()?;
        ids.skip_past(early.into());
        assert_eq!(
            ids.fresh::<ClipId>()?,
            ClipId(8),
            "un identifiant déjà servi ne fait rien reculer"
        );
        Ok(())
    }

    #[test]
    fn skip_past_the_last_identifier_exhausts_the_generator() {
        let mut ids = IdGen::new();
        ids.skip_past(AnyId::Clip(ClipId(u64::MAX)));
        assert_eq!(ids.fresh::<ClipId>(), Err(Error::IdsExhausted));
    }

    #[test]
    fn an_exhausted_generator_has_served_the_last_identifier_it_was_raised_past() {
        let last = AnyId::Track(TrackId(u64::MAX));
        let mut ids = IdGen::new();
        assert!(!ids.has_served(last));
        ids.skip_past(last);
        assert!(
            ids.has_served(last),
            "le prochain ne peut pas le dépasser : il ne sert plus rien, rien n'est resservi"
        );
        ids.skip_past(last);
        assert!(ids.has_served(last), "le relever encore ne change rien");
    }

    #[test]
    fn any_id_displays_as_the_identifier_it_wraps() {
        assert_eq!(AnyId::Track(TrackId(4)).to_string(), "TrackId(4)");
        assert_eq!(
            format!("{:?}", AnyId::from(MarkerId(5))),
            "Marker(MarkerId(5))"
        );
    }
}
