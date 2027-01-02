//! Les formes d'une transition sous leurs mots du fil (SV-444) : le
//! domaine les sérialise sous leurs noms Rust (`"WipeFromLeft"`), le
//! serveur en `snake_case` (`"wipe_from_left"`,
//! `crates/mcp/src/tools/timeline/items.rs`). Une forme que le fil
//! ajouterait ne se décode pas : la page est refusée plutôt que dessinée
//! sous une autre forme. La même table écrit la forme d'un
//! `set_transition` (`client/write/request.rs`).

use serde::{Deserialize, Serialize};
use svarog_timeline::{ExtensionTransition, TransitionKind};

#[derive(Serialize, Deserialize)]
#[serde(remote = "TransitionKind", rename_all = "snake_case")]
pub(crate) enum ShapeName {
    CrossFade,
    DipToBlack,
    DipToWhite,
    WipeFromLeft,
    WipeFromRight,
    WipeFromTop,
    WipeFromBottom,
    SlideFromLeft,
    SlideFromRight,
    SlideFromTop,
    SlideFromBottom,
    PushFromLeft,
    PushFromRight,
    PushFromTop,
    PushFromBottom,
    ZoomIn,
    CircleOpen,
    CircleClose,
    Dissolve,
    Blur,
    Pixelize,
    CurtainHorizontal,
    CurtainVertical,
    /// Celle d'une extension (SV-552) : `{"extension", "transition"}`,
    /// comme le serveur l'écrit et la reçoit.
    #[serde(untagged)]
    Extension(ExtensionTransition),
}
