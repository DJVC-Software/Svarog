//! Une pose réglée à un instant d'un clip animé (SV-422) : la poignée du
//! moniteur ou le réglage de l'inspecteur, tenus à la tête de lecture.

use super::pose::Pose;
use super::transform::Transform;
use crate::animated::Animated;
use crate::error::Error;
use crate::timecode::Timecode;

impl Transform {
    /// La transformation qui vaut `pose` à `offset` : chaque membre que
    /// `pose` change y est écrit ([`Animated::set_at`](crate::Animated::set_at)),
    /// image clé de l'instant pour un membre animé ; les autres restent tels
    /// quels, sans image clé de plus.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la pose à `offset` ne se calcule pas.
    pub fn posed_at(&self, offset: Timecode, pose: Pose) -> Result<Self, Error> {
        let now = self.at(offset)?;
        let mut posed = self.clone();
        if pose.x != now.x {
            posed.x = self.x.set_at(offset, pose.x);
        }
        if pose.y != now.y {
            posed.y = self.y.set_at(offset, pose.y);
        }
        if pose.scale != now.scale {
            posed.scale = self.scale.set_at(offset, pose.scale);
        }
        if pose.rotation != now.rotation {
            posed.rotation = self.rotation.set_at(offset, pose.rotation);
        }
        if pose.opacity != now.opacity {
            posed.opacity = self.opacity.set_at(offset, pose.opacity);
        }
        if pose.crop_top != now.crop_top {
            posed.crop_top = self.crop_top.set_at(offset, pose.crop_top);
        }
        if pose.crop_bottom != now.crop_bottom {
            posed.crop_bottom = self.crop_bottom.set_at(offset, pose.crop_bottom);
        }
        if pose.crop_left != now.crop_left {
            posed.crop_left = self.crop_left.set_at(offset, pose.crop_left);
        }
        if pose.crop_right != now.crop_right {
            posed.crop_right = self.crop_right.set_at(offset, pose.crop_right);
        }
        Ok(posed)
    }

    /// Les instants, depuis le début du clip, où un membre porte une image
    /// clé : rangés, chacun une seule fois. Vide pour une transformation
    /// fixe.
    #[must_use]
    pub fn key_instants(&self) -> Vec<Timecode> {
        let mut all = [
            instants(&self.x),
            instants(&self.y),
            instants(&self.scale),
            instants(&self.rotation),
            instants(&self.opacity),
            instants(&self.crop_top),
            instants(&self.crop_bottom),
            instants(&self.crop_left),
            instants(&self.crop_right),
        ]
        .concat();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// Les instants des images clés de `member`.
fn instants<const MIN: i32, const MAX: i32>(member: &Animated<MIN, MAX>) -> Vec<Timecode> {
    member.keys().iter().map(|key| key.at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animated::{Ease, Keyframe, Keys};
    use crate::level::Level;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn at(seconds: i64) -> Result<Timecode, Error> {
        Timecode::new(seconds, 1)
    }

    /// L'opacité de 0 à 100 entre 0 et 4 s ; le reste fixe.
    fn fading() -> Result<Transform, Box<dyn std::error::Error>> {
        let key = |seconds, value| -> Result<Keyframe<0, 100>, Box<dyn std::error::Error>> {
            Ok(Keyframe {
                at: at(seconds)?,
                value: Level::new(value)?,
                ease: Ease::Ease,
            })
        };
        Ok(Transform {
            opacity: Animated::Keyed {
                keys: Keys::new(vec![key(0, 0)?, key(4, 100)?])?,
            },
            ..Transform::IDENTITY
        })
    }

    #[test]
    fn posing_an_animated_member_writes_the_key_of_the_instant_only() -> TestResult {
        let fading = fading()?;
        let mut pose = fading.at(at(2)?)?;
        pose.opacity = Level::new(80)?;
        pose.x = Level::new(30)?;
        let posed = fading.posed_at(at(2)?, pose)?;
        assert_eq!(posed.at(at(2)?)?, pose);
        assert_eq!(
            posed.opacity.keys().len(),
            3,
            "une image clé de plus, à 2 s"
        );
        assert_eq!(
            posed.x,
            Animated::Fixed(Level::new(30)?),
            "fixe, reste fixe"
        );
        assert_eq!(posed.scale, fading.scale);
        let again = posed.posed_at(at(2)?, posed.at(at(2)?)?)?;
        assert_eq!(again, posed, "la même pose ne pose rien");
        Ok(())
    }

    #[test]
    fn posing_on_a_key_changes_its_value_and_keeps_its_ease() -> TestResult {
        let fading = fading()?;
        let mut pose = fading.at(at(4)?)?;
        pose.opacity = Level::new(60)?;
        let posed = fading.posed_at(at(4)?, pose)?;
        let last = posed
            .opacity
            .keys()
            .last()
            .copied()
            .ok_or("une image clé")?;
        assert_eq!((last.value.value(), last.ease), (60, Ease::Ease));
        assert_eq!(posed.opacity.keys().len(), 2);
        Ok(())
    }

    #[test]
    fn the_diamond_adds_a_key_where_the_curve_is_and_removes_it() -> TestResult {
        let fading = fading()?.opacity;
        let added = fading.toggled_at(at(2)?)?;
        assert_eq!(added.keys().len(), 3);
        assert_eq!(
            added.at(at(2)?)?,
            fading.at(at(2)?)?,
            "l'image ne change pas"
        );
        assert_eq!(
            added.toggled_at(at(2)?)?,
            fading,
            "le losange défait le losange"
        );
        Ok(())
    }

    #[test]
    fn the_diamond_animates_a_fixed_value_and_its_last_key_fixes_it_again() -> TestResult {
        let fixed = Animated::<0, 100>::Fixed(Level::new(70)?);
        let keyed = fixed.toggled_at(at(1)?)?;
        assert_eq!(keyed.keys().len(), 1);
        assert_eq!(keyed.at(at(9)?)?.value(), 70);
        assert_eq!(keyed.toggled_at(at(1)?)?, fixed);
        Ok(())
    }

    #[test]
    fn the_instants_of_all_members_are_sorted_once_each() -> TestResult {
        let mut transform = fading()?;
        transform.x = Animated::Fixed(Level::new(5)?).toggled_at(at(2)?)?;
        transform.y = Animated::Fixed(Level::new(5)?).toggled_at(at(4)?)?;
        assert_eq!(transform.key_instants(), vec![at(0)?, at(2)?, at(4)?]);
        assert!(Transform::IDENTITY.key_instants().is_empty());
        Ok(())
    }
}
