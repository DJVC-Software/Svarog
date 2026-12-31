//! Le faux, tenu en vol : chaque synthèse entre, se compte, puis attend
//! un relâchement avant de rendre — ce qu'une épreuve de concurrence garde
//! ouvert pendant qu'elle pose d'autres appels.
//!
//! **L'entrée se compte avant l'attente.** Une épreuve qui relâcherait
//! avant que la synthèse soit entrée ne tiendrait rien : le relâchement
//! attendrait dans le canal, et la synthèse le prendrait sans attendre.
//! Avec [`Held::entered`], l'épreuve sait qu'un appel est *dans* le moteur
//! avant de poser le suivant ou de relâcher.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use svarog_speech::{Error, LanguageTag, SynthOutput, SynthRequest, Synthesizer, Voice};

use super::fake::FakeSynthesizer;

/// Combien un moteur tenu attend son relâchement, au plus. Un outil qui le
/// ferait attendre **sur l'exécuteur** ne pendrait pas l'épreuve : il la
/// suspendrait jusque-là, puis la ferait tomber sur l'ordre des réponses.
const HOLD: Duration = Duration::from_secs(5);

/// Le faux, tenu en vol.
pub(crate) struct Held {
    fake: Arc<FakeSynthesizer>,
    release: Mutex<Receiver<()>>,
    entered: AtomicUsize,
}

impl Held {
    /// Le faux tenu, et ce qui le relâche : un envoi par synthèse.
    pub(crate) fn new(fake: Arc<FakeSynthesizer>) -> (Arc<Self>, Sender<()>) {
        let (release, held) = mpsc::channel();
        let held = Self {
            fake,
            release: Mutex::new(held),
            entered: AtomicUsize::new(0),
        };
        (Arc::new(held), release)
    }

    /// Combien de synthèses sont entrées dans le moteur, tenues ou rendues.
    pub(crate) fn entered(&self) -> usize {
        self.entered.load(Ordering::SeqCst)
    }
}

impl Synthesizer for Held {
    fn voices(&self, lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
        self.fake.voices(lang)
    }

    fn synthesize(&self, req: SynthRequest) -> Result<SynthOutput, Error> {
        self.entered.fetch_add(1, Ordering::SeqCst);
        let held = self.release.lock().unwrap_or_else(PoisonError::into_inner);
        // Relâché ou à bout de délai, le faux rend : c'est l'ordre des
        // réponses que l'épreuve juge, pas ce délai.
        let _ = held.recv_timeout(HOLD);
        drop(held);
        self.fake.synthesize(req)
    }
}
