//! Le champ `transform` de `set_clip` (SV-396) : l'image d'un clip
//! transformée, en un objet.
//!
//! **Un objet, et non neuf champs de `set_clip`.** La règle « un seul
//! réglage par appel » (`setting.rs`) existe pour qu'un appel fasse un pas
//! d'historique et un seul. La transformation est **une** valeur du
//! domaine, écrite en un pas (`Editor::set_transform`) : la nommer en un
//! champ garde la règle, là où neuf champs plats l'auraient fait plier —
//! déplacer une image change `x` et `y` ensemble, et deux appels
//! laisseraient un `timeline_undo` défaire la moitié du geste.
//!
//! **Un membre absent garde sa valeur** : `{"opacity": 50}` ne touche ni
//! à la place ni au recadrage. C'est la règle des champs de `set_clip`
//! (« celui en place par défaut »), portée à l'intérieur de l'objet. Un
//! objet vide ne règle rien et est refusé en `empty_update`. Une valeur
//! hors des bornes que le schéma publie est refusée en `invalid_params`,
//! le membre nommé dans `details.parameter`.
//!
//! Chaque membre est fixe ou animé par des images clés (SV-422,
//! `keyed.rs`). `follow` (SV-487, `follow.rs`) écrit ceux de `x`, `y` et
//! `scale` d'après un fichier de suivi : il exclut ces trois-là.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{Animated, Blend, Level, Transform};

use crate::error::adapter::{EMPTY_UPDATE, EXCLUSIVE_PARAMS, INVALID_PARAMS};
use crate::error::{ToolError, tool_error};

use super::follow::{Follow, FollowParams};
use super::keyed::{Member, MemberParam, animated};

/// La transformation de l'image d'un clip ; chaque membre absent garde
/// sa valeur. Chaque membre est un entier, fixe pendant tout le clip, ou
/// `{"keys": [{"at", "value", "ease"}]}`, animé (`keyed.rs`).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct TransformParams {
    /// Décalage du centre de l'image vers la droite, en pixels du cadre
    /// de la timeline ; `0` centrée.
    #[schemars(with = "Option<Member<{ -16384 }, 16384>>")]
    x: Option<MemberParam>,
    /// Décalage du centre vers le bas, en pixels du cadre ; `0` centrée.
    #[schemars(with = "Option<Member<{ -16384 }, 16384>>")]
    y: Option<MemberParam>,
    /// Taille en centièmes de l'image ramenée au cadre : `100` telle quelle.
    #[schemars(with = "Option<Member<1, 1000>>")]
    scale: Option<MemberParam>,
    /// Rotation autour de son centre, en degrés, sens horaire.
    #[schemars(with = "Option<Member<{ -360 }, 360>>")]
    rotation: Option<MemberParam>,
    /// Opacité en centièmes : `0` transparente, `100` opaque ; ce qui est
    /// dessous (la piste vidéo inférieure, ou du noir) paraît au travers.
    #[schemars(with = "Option<Member<0, 100>>")]
    opacity: Option<MemberParam>,
    /// Part de l'image ôtée en haut, en centièmes de sa hauteur ; la part
    /// ôtée devient transparente, l'image ne bouge pas.
    #[schemars(with = "Option<Member<0, 100>>")]
    crop_top: Option<MemberParam>,
    /// Part ôtée en bas, en centièmes de sa hauteur.
    #[schemars(with = "Option<Member<0, 100>>")]
    crop_bottom: Option<MemberParam>,
    /// Part ôtée à gauche, en centièmes de sa largeur.
    #[schemars(with = "Option<Member<0, 100>>")]
    crop_left: Option<MemberParam>,
    /// Part ôtée à droite, en centièmes de sa largeur.
    #[schemars(with = "Option<Member<0, 100>>")]
    crop_right: Option<MemberParam>,
    /// Mode de fusion (SV-521) : comment l'image se mêle aux pistes vidéo
    /// du dessous, l'opacité dosant le mélange ; `normal` les couvre. Sans
    /// effet sur la piste du fond.
    #[serde(default)]
    blend: Option<BlendName>,
    /// Suivre un sujet (SV-487) : les images clés de `x`, `y` et `scale`
    /// calculées d'après un fichier de suivi, qui gardent son centre dans
    /// une zone du cadre, lissées, sans jamais montrer de bord noir.
    /// Exclut `x`, `y` et `scale`.
    #[serde(default)]
    follow: Option<FollowParams>,
}

/// Ce qu'un appel change d'une transformation : chaque membre nommé,
/// déjà borné ; les autres restent ceux du clip.
#[derive(Debug, Clone)]
pub(in crate::tools::timeline::edit) struct TransformPatch {
    x: Option<Animated<-16384, 16384>>,
    y: Option<Animated<-16384, 16384>>,
    scale: Option<Animated<1, 1000>>,
    rotation: Option<Animated<-360, 360>>,
    opacity: Option<Animated<0, 100>>,
    crop: [Option<Animated<0, 100>>; 4],
    blend: Option<Blend>,
}

/// Un mode de fusion, dans les mots de l'appel.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum BlendName {
    /// L'image couvre le dessous, à son opacité.
    Normal,
    /// Produit : assombrit, le blanc ne change rien.
    Multiply,
    /// Superposition : contraste, selon le dessous.
    Overlay,
    /// Écran : éclaircit, le noir ne change rien.
    Screen,
    /// Éclaircir : le plus clair des deux.
    Lighten,
    /// Assombrir : le plus sombre des deux.
    Darken,
    /// Différence : l'écart des deux.
    Difference,
    /// Lumière douce : une superposition adoucie.
    SoftLight,
}

impl From<BlendName> for Blend {
    fn from(name: BlendName) -> Self {
        match name {
            BlendName::Normal => Self::Normal,
            BlendName::Multiply => Self::Multiply,
            BlendName::Overlay => Self::Overlay,
            BlendName::Screen => Self::Screen,
            BlendName::Lighten => Self::Lighten,
            BlendName::Darken => Self::Darken,
            BlendName::Difference => Self::Difference,
            BlendName::SoftLight => Self::SoftLight,
        }
    }
}

impl TransformParams {
    /// Le changement que l'appel décrit, chaque membre borné, et le suivi
    /// qui écrira `x`, `y` et `scale` s'il y en a un.
    ///
    /// # Errors
    ///
    /// `empty_update` si aucun membre n'est nommé ; `invalid_params` si
    /// l'un sort de ses bornes ou si ses images clés ne se suivent pas ;
    /// `invalid_time` pour un instant mal écrit ; `exclusive_params` pour
    /// `follow` avec `x`, `y` ou `scale`.
    pub(in crate::tools::timeline::edit) fn patch(
        self,
    ) -> Result<(TransformPatch, Option<Follow>), ToolError> {
        let placed = self.x.is_some() || self.y.is_some() || self.scale.is_some();
        if placed && self.follow.is_some() {
            return Err(tool_error(
                EXCLUSIVE_PARAMS,
                "transform.follow écrit x, y et scale : ne les nomme pas avec lui",
            )
            .with_details(json!({ "parameter": "transform.follow" })));
        }
        let follow = self.follow.map(FollowParams::follow).transpose()?;
        let patch = TransformPatch {
            x: animated(self.x, "transform", "x")?,
            y: animated(self.y, "transform", "y")?,
            scale: animated(self.scale, "transform", "scale")?,
            rotation: animated(self.rotation, "transform", "rotation")?,
            opacity: animated(self.opacity, "transform", "opacity")?,
            crop: [
                animated(self.crop_top, "transform", "crop_top")?,
                animated(self.crop_bottom, "transform", "crop_bottom")?,
                animated(self.crop_left, "transform", "crop_left")?,
                animated(self.crop_right, "transform", "crop_right")?,
            ],
            blend: self.blend.map(Blend::from),
        };
        let named = [&patch.x, &patch.y].iter().any(|member| member.is_some())
            || follow.is_some()
            || patch.scale.is_some()
            || patch.rotation.is_some()
            || patch.opacity.is_some()
            || patch.crop.iter().any(Option::is_some)
            || patch.blend.is_some();
        if !named {
            return Err(tool_error(EMPTY_UPDATE, "transform sans membre à changer"));
        }
        Ok((patch, follow))
    }
}

impl TransformPatch {
    /// Le changement, `x`, `y` et `scale` écrits par le suivi.
    pub(in crate::tools::timeline::edit) fn followed(
        self,
        (x, y): (Animated<-16384, 16384>, Animated<-16384, 16384>),
        scale: Animated<1, 1000>,
    ) -> Self {
        Self {
            x: Some(x),
            y: Some(y),
            scale: Some(scale),
            ..self
        }
    }

    /// `base` dont chaque membre nommé par l'appel est remplacé.
    pub(in crate::tools::timeline::edit) fn over(self, base: Transform) -> Transform {
        let [top, bottom, left, right] = self.crop;
        Transform {
            x: self.x.unwrap_or(base.x),
            y: self.y.unwrap_or(base.y),
            scale: self.scale.unwrap_or(base.scale),
            rotation: self.rotation.unwrap_or(base.rotation),
            opacity: self.opacity.unwrap_or(base.opacity),
            crop_top: top.unwrap_or(base.crop_top),
            crop_bottom: bottom.unwrap_or(base.crop_bottom),
            crop_left: left.unwrap_or(base.crop_left),
            crop_right: right.unwrap_or(base.crop_right),
            blend: self.blend.unwrap_or(base.blend),
        }
    }
}

/// `given`, le membre `name` de l'objet `object`, borné s'il est nommé.
///
/// # Errors
///
/// `invalid_params` hors des bornes, le membre nommé.
pub(super) fn member<const MIN: i32, const MAX: i32>(
    object: &str,
    given: Option<i32>,
    name: &str,
) -> Result<Option<Level<MIN, MAX>>, ToolError> {
    given
        .map(|value| {
            Level::new(value).map_err(|refusal| {
                tool_error(INVALID_PARAMS, format!("{object}.{name} : {refusal}"))
                    .with_details(json!({ "parameter": format!("{object}.{name}") }))
            })
        })
        .transpose()
}
