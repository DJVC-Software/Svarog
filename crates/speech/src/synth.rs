//! Ce que le pipeline de localisation attend d'un moteur de synthèse.
//!
//! Second port du crate, à côté de [`Transcriber`](crate::Transcriber) dans
//! `port.rs` ; il a son propre modèle de requête et de sortie, d'où son
//! propre fichier. Il appartient à l'appelant (docs/INGENIERIE.md § 2.2) :
//! un catalogue de [`Voice`] par langue, puis un fichier audio pour une
//! [`SynthRequest`], rendu en [`SynthOutput`] avec sa durée rationnelle et,
//! si le moteur facture, un [`Cost`]. Rien ici ne parle réseau ni ne nomme
//! un moteur : trois adaptateurs (SV-099 à SV-101) traduisent leur API,
//! leurs délais et leurs erreurs vers ce contrat, et l'appelant en tient un
//! en `Arc<dyn Synthesizer>` sans savoir lequel (SV-102).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use svarog_timeline::Timecode;

use crate::error::Error;
use crate::language::LanguageTag;
use crate::synth_request::{AudioSpec, SynthRequest};
use crate::voice::Voice;

/// Moteur de synthèse : d'un texte vers un fichier audio.
///
/// `Send + Sync` : le port se partage en `Arc<dyn Synthesizer>` depuis les
/// binaires asynchrones, qui appellent `synthesize` — synchrone, et long
/// quand un service distant répond — hors de l'exécuteur.
pub trait Synthesizer: Send + Sync {
    /// Voix dont la langue est `lang` ou la raffine : `sr` rend aussi
    /// `sr-Latn-RS`, `sr-Cyrl` ne rend pas `sr-Latn`. Vide quand le moteur
    /// n'en a aucune, sans erreur.
    ///
    /// # Errors
    ///
    /// Les variantes de [`Error`] que l'adaptateur traduit depuis son moteur.
    fn voices(&self, lang: &LanguageTag) -> Result<Vec<Voice>, Error>;

    /// Dit `req.text()` avec `req.voice()` dans un fichier de la forme
    /// `req.output_spec()`. Le chemin est choisi par l'adaptateur ; le
    /// fichier appartient à l'appelant, qui le déplace ou le supprime.
    ///
    /// # Errors
    ///
    /// Les variantes de [`Error`] que l'adaptateur traduit depuis son moteur.
    fn synthesize(&self, req: SynthRequest) -> Result<SynthOutput, Error>;
}

/// Ce qu'une synthèse a produit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SynthOutput {
    /// Fichier audio rendu.
    pub path: PathBuf,
    /// Forme du fichier : celle demandée quand le moteur la produit, sinon
    /// celle qu'il sait produire — du MP3 à 44,1 kHz pour un service
    /// distant (SV-100) — et c'est au service (SV-107) de la convertir
    /// (SV-061) avant l'ajustement. L'appelant compare à
    /// [`SynthRequest::output_spec`] pour le savoir.
    pub spec: AudioSpec,
    /// Durée du fichier, telle que le moteur la connaît — lue dans les
    /// trames d'un MP3, retard d'encodeur compris. L'ajustement (SV-103)
    /// mesure le fichier lui-même avant de le comparer au segment source.
    pub duration: Timecode,
    /// Ce que le moteur a facturé ; `None` quand il ne facture pas ou ne le
    /// dit pas.
    pub cost: Option<Cost>,
}

/// Ce qu'une synthèse a coûté, dans l'unité du fournisseur.
///
/// Pour le suivi : les coûts d'un lot s'additionnent par unité, jamais
/// entre unités.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    /// Quantité facturée.
    pub units: u64,
    /// Ce que compte `units`.
    pub unit: CostUnit,
}

/// Unité de facturation d'un fournisseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CostUnit {
    /// Caractères du texte soumis.
    Characters,
    /// Secondes d'audio rendu.
    Seconds,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::{NonZeroU8, NonZeroU32};
    use std::path::Path;
    use std::sync::Arc;

    use svarog_timeline::Ratio;

    use crate::synth_request::AudioFormat;
    use crate::voice::{Provider, VoiceId};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Rend toujours le même catalogue et la même sortie : la forme d'un
    /// adaptateur, sans moteur.
    struct Fixed {
        voices: Vec<Voice>,
        output: SynthOutput,
    }

    impl Synthesizer for Fixed {
        fn voices(&self, _lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
            Ok(self.voices.clone())
        }

        fn synthesize(&self, _req: SynthRequest) -> Result<SynthOutput, Error> {
            Ok(self.output.clone())
        }
    }

    fn output() -> Result<SynthOutput, Box<dyn StdError>> {
        Ok(SynthOutput {
            path: PathBuf::from("out/0001.wav"),
            spec: AudioSpec {
                sample_rate: NonZeroU32::try_from(48_000)?,
                channels: NonZeroU8::MIN,
                format: AudioFormat::Wav,
            },
            duration: Timecode::new(3, 2)?,
            cost: Some(Cost {
                units: 9,
                unit: CostUnit::Characters,
            }),
        })
    }

    #[test]
    fn the_port_is_shared_as_a_trait_object() -> TestResult {
        let voice = Voice {
            id: VoiceId::new("v"),
            name: "V".to_owned(),
            language: LanguageTag::parse("sr-Latn")?,
            gender: None,
            provider: Provider::Other("test".to_owned()),
        };
        let synthesizer: Arc<dyn Synthesizer> = Arc::new(Fixed {
            voices: vec![voice.clone()],
            output: output()?,
        });
        assert_eq!(synthesizer.voices(&LanguageTag::parse("sr")?)?, vec![voice]);
        let req = SynthRequest::new(
            "Dobar dan",
            VoiceId::new("v"),
            Ratio::default(),
            AudioSpec {
                sample_rate: NonZeroU32::try_from(48_000)?,
                channels: NonZeroU8::MIN,
                format: AudioFormat::Wav,
            },
        )?;
        let out = synthesizer.synthesize(req.clone())?;
        assert_eq!(out.path, Path::new("out/0001.wav"));
        assert_eq!(out.spec, req.output_spec());
        assert_eq!(out.duration, Timecode::new(3, 2)?);
        Ok(())
    }

    #[test]
    fn output_names_every_field_and_round_trips() -> TestResult {
        let billed = output()?;
        let json = serde_json::to_string(&billed)?;
        assert_eq!(
            json,
            concat!(
                r#"{"path":"out/0001.wav","#,
                r#""spec":{"sample_rate":48000,"channels":1,"format":"Wav"},"#,
                r#""duration":"3/2","cost":{"units":9,"unit":"Characters"}}"#
            )
        );
        assert_eq!(serde_json::from_str::<SynthOutput>(&json)?, billed);
        let free = SynthOutput {
            cost: None,
            ..billed
        };
        let json = serde_json::to_string(&free)?;
        assert!(json.ends_with(r#""cost":null}"#), "{json}");
        assert_eq!(serde_json::from_str::<SynthOutput>(&json)?, free);
        Ok(())
    }

    #[test]
    fn every_cost_unit_round_trips_through_json() -> TestResult {
        for unit in [CostUnit::Characters, CostUnit::Seconds] {
            let cost = Cost { units: 1_500, unit };
            let json = serde_json::to_string(&cost)?;
            assert_eq!(serde_json::from_str::<Cost>(&json)?, cost, "{json}");
        }
        assert_eq!(
            serde_json::to_string(&Cost {
                units: 12,
                unit: CostUnit::Seconds
            })?,
            r#"{"units":12,"unit":"Seconds"}"#
        );
        Ok(())
    }

    #[test]
    fn json_refuses_an_unknown_field_on_the_output_and_the_cost() {
        let refused_output = serde_json::from_str::<SynthOutput>(concat!(
            r#"{"path":"a.wav","spec":{"sample_rate":48000,"channels":1,"format":"Wav"},"#,
            r#""duration":"1/1","cost":null,"engine":"local"}"#
        ))
        .map_err(|error| error.to_string());
        assert!(
            refused_output.is_err_and(|message| message.starts_with("unknown field `engine`")),
            "le moteur n'a pas sa place dans la sortie"
        );
        let refused_cost =
            serde_json::from_str::<Cost>(r#"{"units":1,"unit":"Seconds","currency":"EUR"}"#)
                .map_err(|error| error.to_string());
        assert!(
            refused_cost.is_err_and(|message| message.starts_with("unknown field `currency`")),
            "le prix est celui du fournisseur, pas du domaine"
        );
    }
}
