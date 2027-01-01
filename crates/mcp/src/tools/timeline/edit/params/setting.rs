//! Les deux opérations qui règlent sans rien déplacer : `set_track`
//! (`track.rs`), et `set_clip`, l'activation, la vitesse, le volume,
//! l'un des fondus, le panoramique, les effets du son ou la transformation
//! de l'image d'un clip (SV-272, SV-391, SV-396, SV-413, SV-414 —
//! `transform.rs` dit pourquoi celle-ci est un objet).
//!
//! **Un seul réglage par appel de `set_clip`.** Le domaine porte un pas
//! par réglage (SV-274) : deux champs feraient deux pas, qu'un retour ne
//! déferait qu'à moitié. L'appel qui en porte deux est refusé avant le
//! domaine, en `exclusive_params`, celui qui n'en porte aucun en
//! `empty_update`, comme l'`update` de `text_layer_edit`.
//!
//! **Une vitesse nulle passe la frontière.** Elle est bien écrite, et c'est
//! le domaine qui la refuse, en `zero_speed`, à l'écriture (SV-270) : la
//! juger ici doublerait sa règle. Seule une fraction mal écrite — pas une
//! fraction, négative, dénominateur nul — est refusée ici, en
//! `invalid_speed`, le code que `speech_synthesize` donne déjà à la même
//! grammaire.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{ClipSound, ExtensionEffect, Key, Ratio, SpeedRamp};

use crate::error::ToolError;
use crate::tools::{ids, time};

use super::Op;
use super::added::{AddedParams, added};
use super::color::{ColorParams, ColorPatch};
use super::cutout::{KeyParams, MaskParams, MaskPatch, Removable, keyed, masked, removable};
use super::effects::{EffectsParams, EffectsPatch};
use super::follow::Follow;
use super::motion::{MotionParams, MotionPatch};
use super::picture::PicturePatch;
use super::ramp::RampName;
use super::scalar::{pan, speed, volume};
use super::single::single;
use super::steady::{SteadyParams, SteadyPatch};
use super::transform::{TransformParams, TransformPatch};

/// Paramètres de `set_clip`. Un seul champ hors `clip_id`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SetClipParams {
    /// Clip réglé, forme décimale de son identifiant.
    clip_id: String,
    /// Actif (`true`) ou désactivé : désactivé, le clip garde sa place et
    /// ne sort pas au rendu ; l'état en place par défaut.
    #[serde(default)]
    enabled: Option<bool>,
    /// Vitesse en `"num/den"` : `"2/1"` joue la source deux fois plus vite,
    /// `"1/2"` deux fois plus lentement ; celle en place par défaut. Zéro
    /// est refusé à l'écriture (`zero_speed`) ; le rendu n'accepte que de
    /// `1/4` à `4/1` et refuse le reste en `speed_out_of_range`.
    #[serde(default)]
    speed: Option<String>,
    /// Volume du son du clip, en centièmes du niveau du média, multiplié
    /// par celui de sa piste : `100` tel quel, `0` muet, `400` au plus ;
    /// celui en place par défaut.
    #[serde(default)]
    volume: Option<u16>,
    /// Durée du fondu d'entrée du son, en temps de piste depuis le début
    /// du clip : `"num/den"` ou `"HH:MM:SS.mmm"`, `"0/1"` pour aucun ;
    /// celle en place par défaut. Les deux fondus tiennent ensemble dans
    /// la durée du clip, `fades_too_long` sinon.
    #[serde(default)]
    fade_in: Option<String>,
    /// Durée du fondu de sortie du son, jusqu'à la fin du clip, dans les
    /// mêmes formes et sous la même règle que `fade_in`.
    #[serde(default)]
    fade_out: Option<String>,
    /// Panoramique du son du clip, de `-100` à `100`, enchaîné à celui de
    /// sa piste ; celui en place par défaut.
    #[serde(default)]
    #[schemars(range(min = -100, max = 100))]
    pan: Option<i32>,
    /// Les effets du son (SV-414) ou ceux de l'image (SV-446) : flou,
    /// netteté, vignette, grain, noir et blanc, LUT ; un objet comme `color`.
    #[serde(default)]
    effects: Option<EffectsParams>,
    /// L'image du clip transformée (SV-396) : place, échelle, rotation,
    /// opacité, recadrage, en un objet qui compte pour **un** champ et
    /// s'écrit en un pas ; chaque membre absent garde sa valeur.
    #[serde(default)]
    transform: Option<TransformParams>,
    /// La couleur de l'image corrigée (SV-397) : luminosité, contraste,
    /// saturation, gamma, température, un objet de la forme de
    /// `transform`.
    #[serde(default)]
    color: Option<ColorParams>,
    /// Les mouvements de caméra (SV-431) : `punch`, `shake`, `pulse`,
    /// chacun remplacé entier s'il est nommé.
    #[serde(default)]
    motion: Option<MotionParams>,
    /// Le fond rendu transparent (SV-447), `{"color": "#00ff00"}` et ses
    /// réglages, l'image posée sur les pistes du dessous ; `null` le
    /// retire.
    #[serde(default, deserialize_with = "removable")]
    #[schemars(with = "Option<KeyParams>")]
    key: Option<Removable<KeyParams>>,
    /// Le masque rectangle ou ellipse (SV-447) hors duquel l'image est
    /// transparente ; chaque membre absent garde sa valeur, `null` le
    /// retire.
    #[serde(default, deserialize_with = "removable")]
    #[schemars(with = "Option<MaskParams>")]
    mask: Option<Removable<MaskParams>>,
    /// Lu à l'envers (`true`), image et son, ou remis à l'endroit
    /// (SV-428) ; sa place et sa source restent.
    #[serde(default)]
    reverse: Option<bool>,
    /// Vitesse variable (SV-428) : le clip rejoué en cinq morceaux
    /// bout à bout, chacun d'un nombre entier de trames, dont les
    /// identifiants reviennent dans `created_clip_ids` ; ce qui suit sur
    /// sa piste se décale de l'écart de durée. Ses liens et les fondus de
    /// ses coupes partent avec lui.
    #[serde(default)]
    ramp: Option<RampName>,
    /// Les effets qu'apportent les extensions actives (SV-510), la liste
    /// entière dans l'ordre où ils s'appliquent, chacun
    /// `{"extension", "effect", "enabled"?, "values"?}` ; `[]` les retire
    /// tous. Chaque valeur est jugée contre le manifeste de l'extension :
    /// un effet inconnu ou une valeur hors bornes est refusé en
    /// `invalid_params`. Un effet déjà posé, gardé à l'identique, passe
    /// même si son extension manque.
    #[serde(default)]
    extension_effects: Option<Vec<AddedParams>>,
    /// La stabilisation d'un clip filmé à la main (SV-522) : `enabled`,
    /// `shakiness` (1 à 10, la force de l'analyse, qui la relance),
    /// `smoothing` (1 à 60 trames), `edges` (`black` ou `keep`), `zoom` ;
    /// chaque membre absent garde sa valeur. `{"cancel": true}` seul
    /// arrête l'analyse en cours. L'analyse tourne en arrière-plan :
    /// `media_list` dit où elle en est, sous `stabilization`.
    #[serde(default)]
    stabilization: Option<SteadyParams>,
}

/// Le réglage d'une transformation, suivie ou non.
fn transformed((patch, follow): (TransformPatch, Option<Follow>)) -> ClipSetting {
    match follow {
        Some(follow) => ClipSetting::Follow(Box::new((patch, follow))),
        None => ClipSetting::Transform(Box::new(patch)),
    }
}

/// Le réglage de lecture d'un clip que l'appel nomme.
#[derive(Clone)]
pub(in crate::tools::timeline::edit) enum ClipSetting {
    /// Actif ou non.
    Enabled(bool),
    /// Sa vitesse.
    Speed(Ratio),
    /// Son volume ou l'un de ses fondus.
    Sound(ClipSound),
    /// Ce que l'appel change de la transformation de son image ; en
    /// boîte depuis le mode de fusion (SV-521), qui la faisait passer la
    /// taille permise à chaque opération.
    Transform(Box<TransformPatch>),
    /// Le même, dont `x`, `y` et `scale` suivent un sujet (SV-487) :
    /// `edit/follow.rs` le résout en [`ClipSetting::Transform`] avant la
    /// commande. En boîte, pour ne pas grossir chaque opération.
    Follow(Box<(TransformPatch, Follow)>),
    /// Ce que l'appel change de la couleur de son image.
    Color(ColorPatch),
    /// Ce que l'appel change de ses mouvements de caméra.
    Motion(MotionPatch),
    /// Ce que l'appel change des effets de son son.
    Effects(EffectsPatch),
    /// Ce que l'appel change des effets de son image (SV-446).
    Picture(PicturePatch),
    /// Son incrustation, ou aucune (SV-447).
    Key(Option<Key>),
    /// Ce que l'appel change de son masque, ou aucun (SV-447).
    Mask(Option<MaskPatch>),
    /// Son sens.
    Reverse(bool),
    /// Sa vitesse variable.
    Ramp(SpeedRamp),
    /// Ses effets d'extension, la liste entière (SV-510).
    Extensions(Vec<ExtensionEffect>),
    /// Ce que l'appel change de sa stabilisation (SV-522) ; `None`,
    /// l'arrêt de l'analyse de son média, qui n'écrit rien
    /// (`steadying.rs`).
    Steady(Option<SteadyPatch>),
}

impl SetClipParams {
    /// Le réglage, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le clip ; `invalid_speed` sur une vitesse mal
    /// écrite ; `invalid_volume` sur un volume hors bornes ;
    /// `invalid_time` sur un fondu mal écrit ; `invalid_params` sur un
    /// membre de `transform` ou de `color` hors bornes ; `empty_update`
    /// si aucun réglage n'est nommé, ou un objet vide, `exclusive_params`
    /// s'il y en a plus d'un.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let clip = ids::read(&self.clip_id, "clip_id")?;
        let speed = self.speed.as_deref().map(speed).transpose()?;
        let volume = self.volume.map(volume).transpose()?;
        let fade = |text: Option<String>, name| text.map(|t| time::read(&t, name)).transpose();
        let (fade_in, fade_out) = (
            fade(self.fade_in, "fade_in")?,
            fade(self.fade_out, "fade_out")?,
        );
        let pan = self.pan.map(pan).transpose()?;
        let transform = self.transform.map(TransformParams::patch).transpose()?;
        let color = self.color.map(ColorParams::patch).transpose()?;
        let motion = self.motion.map(MotionParams::patch).transpose()?;
        let effects = self.effects.map(EffectsParams::setting).transpose()?;
        let extensions = self.extension_effects.map(added).transpose()?;
        let steady = self.stabilization.map(SteadyParams::setting).transpose()?;
        let sound = |setting| ClipSetting::Sound(setting);
        let setting = single(
            "set_clip",
            [
                ("enabled", self.enabled.map(ClipSetting::Enabled)),
                ("speed", speed.map(ClipSetting::Speed)),
                ("volume", volume.map(|v| sound(ClipSound::Volume(v)))),
                ("fade_in", fade_in.map(|d| sound(ClipSound::FadeIn(d)))),
                ("fade_out", fade_out.map(|d| sound(ClipSound::FadeOut(d)))),
                ("pan", pan.map(|p| sound(ClipSound::Pan(p)))),
                ("transform", transform.map(transformed)),
                ("color", color.map(ClipSetting::Color)),
                ("motion", motion.map(ClipSetting::Motion)),
                ("effects", effects),
                ("key", keyed(self.key)?),
                ("mask", masked(self.mask)?),
                ("reverse", self.reverse.map(ClipSetting::Reverse)),
                ("ramp", self.ramp.map(|name| ClipSetting::Ramp(name.ramp()))),
                ("extension_effects", extensions.map(ClipSetting::Extensions)),
                ("stabilization", steady),
            ],
        )?;
        Ok(Op::SetClip(clip, setting))
    }
}
