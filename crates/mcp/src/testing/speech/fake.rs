//! Le moteur de synthèse des épreuves : un faux qui écrit un vrai fichier
//! audio, et qui compte ce qu'on lui demande.
//!
//! Aucune épreuve ne sort sur le réseau, et aucune ne doit pouvoir le
//! faire : le seul moteur distant livré facture au caractère, sur un
//! forfait qui n'est pas celui des tests. Le faux tient donc la place du
//! moteur derrière le même port, et rend ce qu'un vrai rendrait — un
//! fichier que ffprobe lit, une durée, un coût — pour que ce qui le suit
//! (déplacement, import, pose sur la timeline) joue sur un vrai média.
//!
//! **Le fichier est un WAV PCM écrit à la main** : en-tête RIFF de
//! 44 octets, puis une demi-seconde à 48 kHz, mono, 16 bits — du silence,
//! sauf le premier échantillon, qui porte le rang de l'appel. Deux rendus
//! n'ont donc jamais le même contenu, comme deux appels d'un vrai moteur :
//! l'index des médias, qui identifie par le contenu, ne confond pas deux
//! phrases parce que le faux les aurait dites pareil. Aucun encodeur,
//! aucun processus : un poste sans ffmpeg l'écrit aussi. Il vit sous le
//! cache du serveur d'épreuve, hors des racines, là où les adaptateurs
//! réels rendent les leurs (`<cache>/synth`) : un outil qui l'importerait
//! sans le déplacer serait refusé, comme en production.
//!
//! **Une voix hors du catalogue est refusée comme le service la refuse** :
//! `ServiceRefused`, statut 404, `voice_not_found` — le statut que la
//! documentation d'`ElevenLabs` donne à ce refus, la forme que son
//! adaptateur traduit (`speech/elevenlabs/refusal.rs`). Le refus compte
//! comme un appel : le vrai moteur aurait été joint.
//!
//! Ses compteurs disent combien de fois le moteur a été appelé : c'est ce
//! qu'une épreuve de « jamais deux fois la même phrase » compte.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use svarog_speech::{
    AudioFormat, AudioSpec, Cost, CostUnit, Error, LanguageTag, Provider, SynthOutput,
    SynthRequest, Synthesizer, Voice, VoiceId,
};
use svarog_timeline::Timecode;

#[cfg(test)]
mod tests;

/// Fréquence des WAV que les faux rendent : celle que l'outil demande.
pub(crate) const WAV_RATE: u32 = 48_000;

/// Une demi-seconde à `WAV_RATE`.
const SAMPLES: u32 = 24_000;

/// Le nom sous lequel le faux se présente : aucun des moteurs du dépôt.
pub(super) const NAME: &str = "faux";

/// Le catalogue du faux : identifiant, nom, langue.
const CATALOG: [(&str, &str, &str); 2] = [
    ("faux-sr", "Glas", "sr-Latn-RS"),
    ("faux-fr", "Voix", "fr-FR"),
];

/// Un moteur qui rend des WAV de silence et compte ses appels.
pub(crate) struct FakeSynthesizer {
    dir: PathBuf,
    spec: AudioSpec,
    duration: Timecode,
    synthesized: AtomicUsize,
    listed: AtomicUsize,
}

impl FakeSynthesizer {
    /// Un moteur qui écrit ses fichiers sous `dir`, créé au premier rendu.
    ///
    /// # Errors
    ///
    /// Celle du domaine du temps, ou une fréquence nulle : ni l'une ni
    /// l'autre n'arrivent sur ces constantes.
    pub(crate) fn new(dir: PathBuf) -> Result<Arc<Self>, Box<dyn StdError>> {
        Ok(Arc::new(Self {
            dir,
            spec: AudioSpec {
                sample_rate: NonZeroU32::new(WAV_RATE).ok_or("fréquence nulle")?,
                channels: NonZeroU8::MIN,
                format: AudioFormat::Wav,
            },
            duration: Timecode::new(i64::from(SAMPLES), WAV_RATE)?,
            synthesized: AtomicUsize::new(0),
            listed: AtomicUsize::new(0),
        }))
    }

    /// Combien de synthèses le moteur a rendues — ou tenté de rendre.
    pub(crate) fn synthesized(&self) -> usize {
        self.synthesized.load(Ordering::SeqCst)
    }

    /// Combien de fois le catalogue a été demandé.
    pub(crate) fn listed(&self) -> usize {
        self.listed.load(Ordering::SeqCst)
    }
}

impl Synthesizer for FakeSynthesizer {
    /// Deux voix, une serbe et une française, filtrées par la règle du
    /// domaine (`LanguageTag::refines`).
    fn voices(&self, lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
        self.listed.fetch_add(1, Ordering::SeqCst);
        let mut voices = Vec::new();
        for (id, name, language) in CATALOG {
            let voice = voice(id, name, language)?;
            if voice.language.refines(lang) {
                voices.push(voice);
            }
        }
        Ok(voices)
    }

    /// Un WAV par appel, sous un nom neuf : deux appels pour la même phrase
    /// font deux fichiers, comme un vrai moteur qui facture deux fois.
    fn synthesize(&self, req: SynthRequest) -> Result<SynthOutput, Error> {
        let rank = self.synthesized.fetch_add(1, Ordering::SeqCst);
        if !CATALOG.iter().any(|(id, ..)| *id == req.voice().as_str()) {
            return Err(Error::ServiceRefused {
                provider: Provider::Other(NAME.to_owned()),
                status: 404,
                detail: "voice_not_found".to_owned(),
            });
        }
        let path = self.dir.join(format!("{NAME}-{rank}.wav"));
        write_wav(&path, &ticked(rank)).map_err(|source| Error::OutputUnwritable {
            path: path.clone(),
            detail: source.to_string(),
        })?;
        let characters = req.text().chars().count();
        Ok(SynthOutput {
            path,
            spec: self.spec,
            duration: self.duration,
            cost: Some(Cost {
                units: u64::try_from(characters).unwrap_or(u64::MAX),
                unit: CostUnit::Characters,
            }),
        })
    }
}

fn voice(id: &str, name: &str, language: &str) -> Result<Voice, Error> {
    Ok(Voice {
        id: VoiceId::new(id),
        name: name.to_owned(),
        language: LanguageTag::parse(language)?,
        gender: None,
        provider: Provider::Other(NAME.to_owned()),
    })
}

/// `SAMPLES` échantillons, tous nuls sauf le premier, qui vaut le rang de
/// l'appel plus un. Le rang tourne sur `i16::MAX` : le premier échantillon
/// reste positif, et distinct d'un appel à l'autre sur 32 767 appels.
fn ticked(rank: usize) -> Vec<i16> {
    let mut samples = vec![0; SAMPLES as usize];
    let tick = i16::try_from(rank % usize::from(i16::MAX.unsigned_abs())).unwrap_or(0) + 1;
    if let Some(first) = samples.first_mut() {
        *first = tick;
    }
    samples
}

/// `samples`, PCM 16 bits mono à [`WAV_RATE`], sous un en-tête RIFF canonique
/// de 44 octets.
///
/// # Errors
///
/// Celle du système si le dossier ou le fichier ne s'écrit pas ; un
/// fichier de plus de 4 Gio, dont l'en-tête RIFF ne sait pas dire la
/// taille.
pub(crate) fn write_wav(path: &Path, samples: &[i16]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // La taille du RIFF compte les 36 octets d'en-tête qui suivent son
    // champ : c'est elle qui doit tenir sur 32 bits, pas les seules données.
    let riff = u32::try_from(36 + samples.len() * 2).map_err(io::Error::other)?;
    let data = riff - 36;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&riff.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&WAV_RATE.to_le_bytes());
    bytes.extend_from_slice(&(WAV_RATE * 2).to_le_bytes()); // octets par seconde
    bytes.extend_from_slice(&2_u16.to_le_bytes()); // octets par trame
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, bytes)
}
