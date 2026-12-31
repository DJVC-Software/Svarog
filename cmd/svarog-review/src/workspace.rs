//! La place de la fenêtre dans le cache de Svarog (SV-417) : le
//! répertoire où le serveur qu'elle lance écrit son journal et garde son
//! cache (`server.rs`), réservé par un verrou exclusif.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use crate::server::Unwritable;

/// Combien de fenêtres peuvent être ouvertes à la fois, chacune à sa place.
const PLACES: usize = 64;
/// Le fichier dont le verrou exclusif réserve une place.
const LOCK: &str = "verrou";

/// Le répertoire de la fenêtre, dans le cache de Svarog, jamais à côté du
/// projet, où la fenêtre ne crée aucun fichier : la première place libre
/// de `fenetre/<n>`, réservée par un verrou exclusif tant que la valeur
/// vit, et que le système rend avec le descripteur, même à un arrêt
/// brutal.
pub struct Workspace {
    dir: PathBuf,
    /// Tenu, pas lu : c'est sa vie qui réserve la place.
    _lock: File,
}

impl Workspace {
    /// La première place libre sous `cache`, réservée.
    ///
    /// # Errors
    ///
    /// [`Unwritable`] si une place ne se crée pas ou ne se verrouille pas,
    /// ou si les [`PLACES`] sont toutes prises.
    pub fn claim(cache: &Path) -> Result<Self, Unwritable> {
        let places = cache.join("fenetre");
        for place in 0..PLACES {
            let dir = places.join(place.to_string());
            let unwritable = |source| Unwritable {
                path: dir.clone(),
                source,
            };
            fs::create_dir_all(&dir).map_err(unwritable)?;
            let lock = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join(LOCK))
                .map_err(unwritable)?;
            match lock.try_lock() {
                Ok(()) => return Ok(Self { dir, _lock: lock }),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(source)) => return Err(unwritable(source)),
            }
        }
        Err(Unwritable {
            path: places,
            source: io::Error::other("toutes les places de fenêtre sont prises"),
        })
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }
}
