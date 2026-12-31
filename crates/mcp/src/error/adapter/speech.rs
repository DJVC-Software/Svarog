//! Les refus des outils de parole que le câblage du binaire décide : le
//! moteur que le serveur livre, le réseau qu'il s'interdit (SV-148, SV-451).

/// Le moteur de synthèse que `SVAROG_TTS` nomme n'a pas d'adaptateur
/// dans ce binaire : aucun outil de parole ne peut servir (SV-148).
///
/// Ce n'est pas une variante de `speech::Error` : le domaine ne sait pas
/// quels moteurs le binaire livre, c'est le câblage qui le sait. Le refus
/// nomme le moteur et la variable qui le choisit en `details`
/// (`speech.rs`), le ticket qui le livrera dans le message.
pub(crate) const NO_SYNTHESIZER: &str = "no_synthesizer";

/// `SVAROG_OFFLINE=1` et un moteur de synthèse distant : rien ne sort sur
/// le réseau, le moteur n'est donc pas même construit (SV-148).
///
/// Un code de l'adaptateur et non du domaine, pour la raison de
/// `no_synthesizer` : le mode hors ligne est une décision de
/// configuration, que seul le câblage lit. `details` nomme le moteur et la
/// variable à retirer.
pub(crate) const OFFLINE: &str = "offline";

/// Le serveur ne transcrit pas (SV-451) : il a été construit sans
/// whisper.cpp, que la feature `whisper` du binaire compile. `details`
/// nomme la feature ; le message dit comment construire un serveur qui
/// transcrit.
pub(crate) const NO_TRANSCRIBER: &str = "no_transcriber";
