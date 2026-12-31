//! Le moteur de synthèse des épreuves, tel que le serveur le reçoit : une
//! fabrique, comptée, qui rend un faux ([`FakeSynthesizer`], `fake.rs`)
//! ou un faux tenu en vol ([`Held`], `held.rs`), ou qui refuse de naître.
//!
//! Aucune épreuve ne sort sur le réseau, et aucune ne doit pouvoir le
//! faire : le seul moteur distant livré facture au caractère, sur un
//! forfait qui n'est pas celui des tests. Les compteurs disent combien de
//! fois la fabrique a tourné — c'est ce qu'une épreuve de construction
//! paresseuse compte.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use svarog_speech::{Provider, Synthesizer};

use crate::speech::{SpeechEngine, SynthesizerUnavailable};

use self::fake::NAME;

mod fake;
mod held;

pub(crate) use self::fake::{FakeSynthesizer, WAV_RATE, write_wav};
pub(crate) use self::held::Held;

/// Ce que `SVAROG_TTS` admet et que le binaire sert : ce qu'un refus de
/// moteur non livré publie. Écrit ici en clair, comme le câblage l'écrit.
const SHIPPED: &[&str] = &["elevenlabs", "google-tts"];

/// Le moteur qui rend `synthesizer`, sous le nom du faux, et le compteur
/// des passes de sa fabrique.
pub(crate) fn speaking<S: Synthesizer + 'static>(
    synthesizer: &Arc<S>,
) -> (SpeechEngine, Arc<AtomicUsize>) {
    let builds = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&builds);
    let synthesizer = Arc::clone(synthesizer);
    let engine = SpeechEngine::new(Provider::Other(NAME.to_owned()), move || {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::clone(&synthesizer) as Arc<dyn Synthesizer>)
    });
    (engine, builds)
}

/// Le moteur qui refuse de naître par `refusal`, et le compteur des
/// passes de sa fabrique.
pub(crate) fn refusing(
    provider: Provider,
    refusal: SynthesizerUnavailable,
) -> (SpeechEngine, Arc<AtomicUsize>) {
    let builds = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&builds);
    let engine = SpeechEngine::new(provider, move || {
        counted.fetch_add(1, Ordering::SeqCst);
        Err(refusal.clone())
    });
    (engine, builds)
}

/// Le moteur du serveur de production quand rien n'est posé :
/// `SVAROG_TTS` vaut `piper` par défaut, et ce binaire ne le livre pas.
pub(crate) fn unshipped() -> SpeechEngine {
    let refusal = SynthesizerUnavailable::NotShipped {
        provider: Provider::Piper,
        ticket: "SV-099",
        variable: "SVAROG_TTS",
        shipped: SHIPPED,
    };
    refusing(Provider::Piper, refusal).0
}
