//! Le nom d'une phrase : il vient de la requête, pas du fichier.
//!
//! Moteur, voix, vitesse, forme demandée et texte, hachés par BLAKE3, et
//! non par `DefaultHasher`, dont la sortie n'est promise stable ni d'une
//! version de Rust à l'autre ni d'un processus à l'autre : un nom qui
//! changerait referait payer chaque phrase déjà dite. Chaque champ entre
//! précédé de sa longueur — sans cela, la voix `ab` et le texte `c`
//! hacheraient comme la voix `a` et le texte `bc` —, et le tout derrière une
//! étiquette de version, qui change le jour où l'encodage change. Le texte
//! entre tel quel, sans normalisation : deux écritures d'une phrase peuvent
//! se dire différemment. Une vitesse entre réduite : « 2/2 » est « 1/1 ».
//!
//! **Ce que le nom ne porte pas** : le modèle d'un moteur distant
//! (`ElevenLabsConfig::model_id`), que le câblage laisse aujourd'hui à son
//! défaut. Le jour où il se règle, il entre ici, ou une phrase dite par un
//! modèle serait resservie pour un autre.

use svarog_speech::{AudioFormat, Provider, SynthRequest};

/// L'étiquette de l'encodage haché : la changer renomme toutes les voix.
const ENCODING: &[u8] = b"svarog-voix-1";

/// Combien de chiffres hexadécimaux de l'empreinte le nom garde : 128 bits,
/// pour qu'aucune phrase d'un projet n'en reprenne une autre par collision.
const STEM_DIGITS: usize = 32;

/// L'extension d'un fichier de la forme `format`.
pub(super) const fn extension(format: AudioFormat) -> &'static str {
    match format {
        AudioFormat::Wav => "wav",
        AudioFormat::Flac => "flac",
        AudioFormat::Mp3 => "mp3",
    }
}

/// Le nom de la phrase : les premiers chiffres de l'empreinte de ce qui la
/// fait dire.
pub(super) fn stem(provider: &Provider, request: &SynthRequest) -> String {
    let speed = request.speed();
    let spec = request.output_spec();
    let fields = [
        engine(provider),
        request.voice().as_str().to_owned(),
        format!("{}/{}", speed.num(), speed.den()),
        format!(
            "{}/{}/{}",
            spec.sample_rate,
            spec.channels,
            extension(spec.format)
        ),
        request.text().to_owned(),
    ];
    let mut hasher = blake3::Hasher::new();
    hasher.update(ENCODING);
    for field in &fields {
        let len = u64::try_from(field.len()).unwrap_or(u64::MAX);
        hasher.update(&len.to_le_bytes());
        hasher.update(field.as_bytes());
    }
    hasher
        .finalize()
        .to_hex()
        .chars()
        .take(STEM_DIGITS)
        .collect()
}

/// Le moteur, tel que l'empreinte le lit : écrit ici, et non emprunté au
/// nom que les refus publient, pour qu'un renommage de celui-ci ne renomme
/// pas les voix.
fn engine(provider: &Provider) -> String {
    match provider {
        Provider::ElevenLabs => "eleven_labs".to_owned(),
        Provider::GoogleTts => "google_tts".to_owned(),
        Provider::Piper => "piper".to_owned(),
        Provider::Other(name) => format!("other:{name}"),
    }
}
