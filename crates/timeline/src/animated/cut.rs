//! Les images clés d'un clip qu'on coupe, rogne ou accélère.
//!
//! **Les images clés suivent l'image** : rogner le début d'un clip les
//! décale d'autant (celles qui tombent avant le nouveau début restent,
//! hors du clip, et un rognage inverse les retrouve) ; changer sa vitesse
//! les garde sur les mêmes trames de la source. Les deux ne sont qu'un
//! changement d'horloge, [`Animated::retimed`].
//!
//! **Une découpe donne à chaque moitié les siennes**, et à chacune une
//! image clé à la coupure, à la valeur qu'avait le clip à cet instant :
//! chaque moitié commence ou finit là où l'image était. Sur un segment
//! linéaire l'image reste la même partout ; sur un segment adouci la
//! courbe repart de la coupure, et le milieu de chaque moitié s'en écarte
//! un peu — Premiere fait de même.

use crate::error::Error;
use crate::timecode::Timecode;

use super::{Animated, Ease, Keyframe, Keys};

impl<const MIN: i32, const MAX: i32> Animated<MIN, MAX> {
    /// Les mêmes images clés, chaque instant passé par `clock`, qui doit
    /// croître strictement : l'ordre est gardé.
    ///
    /// # Errors
    ///
    /// Ce que `clock` refuse.
    pub(crate) fn retimed(
        &self,
        clock: &impl Fn(Timecode) -> Result<Timecode, Error>,
    ) -> Result<Self, Error> {
        let Self::Keyed { keys } = self else {
            return Ok(self.clone());
        };
        let moved = keys
            .as_slice()
            .iter()
            .map(|key| {
                Ok(Keyframe {
                    at: clock(key.at)?,
                    ..*key
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Self::Keyed {
            keys: Keys(moved.into_boxed_slice()),
        })
    }

    /// Les deux moitiés d'une coupure à `cut`, instant du clip : la gauche
    /// garde ses instants, la droite compte depuis la coupure.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si un instant sort de l'étendue de [`Timecode`].
    pub(crate) fn split(&self, cut: Timecode) -> Result<(Self, Self), Error> {
        let Self::Keyed { keys } = self else {
            return Ok((self.clone(), self.clone()));
        };
        let keys = keys.as_slice();
        let value = self.at(cut)?;
        let before = keys.partition_point(|key| key.at < cut);
        let after = keys.partition_point(|key| key.at <= cut);
        let ease = after
            .checked_sub(1)
            .map_or(Ease::Linear, |last| keys[last].ease);
        let mut left = keys[..before].to_vec();
        left.push(Keyframe {
            at: cut,
            value,
            ease: Ease::Linear,
        });
        let mut right = vec![Keyframe {
            at: Timecode::ZERO,
            value,
            ease,
        }];
        for key in &keys[after..] {
            right.push(Keyframe {
                at: key.at.checked_sub(cut)?,
                ..*key
            });
        }
        Ok((
            Self::Keyed {
                keys: Keys(left.into_boxed_slice()),
            },
            Self::Keyed {
                keys: Keys(right.into_boxed_slice()),
            },
        ))
    }
}
