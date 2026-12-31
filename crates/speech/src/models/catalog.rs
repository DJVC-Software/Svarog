//! La table des modèles whisper au format ggml : pour chaque
//! [`ModelSize`], le fichier sous le dépôt `ggerganov/whisper.cpp` de
//! Hugging Face, sa taille et sa somme SHA-256.
//!
//! Les tailles et les sommes sont celles des pointeurs Git LFS du dépôt,
//! relevées le 15 septembre 2026 (commit `5359861c` du dépôt, d'après
//! `X-Repo-Commit`) :
//!
//! ```text
//! for s in tiny base small medium large-v3; do
//!   curl -sL "https://huggingface.co/ggerganov/whisper.cpp/raw/main/ggml-$s.bin"
//! done
//! ```
//!
//! Chaque pointeur porte `oid sha256:<hex>` et `size <octets>`. La table
//! ne suit pas le dépôt : un modèle qui y serait remplacé changerait de
//! somme, et `ensure` refuserait ce qu'on lui sert
//! (`Error::ChecksumMismatch`) plutôt que de le prendre — mettre la table
//! à jour est une décision, avec ce relevé rejoué.
//!
//! Les variantes `.en`, en anglais seul, n'y sont pas : le serbe et le
//! français exigent les modèles multilingues. `Large` est `large-v3`, la
//! dernière révision de la famille ; `ggml-large.bin` sans suffixe n'existe
//! pas sur le dépôt.

use crate::port::ModelSize;

/// Sous quoi les fichiers de la table se joignent : `BASE_URL` + `file`.
/// Hugging Face répond par une redirection vers son CDN
/// (`models/download.rs`). Sans `remote`, rien ne la lit : elle reste, la
/// table est une.
#[cfg_attr(not(feature = "remote"), allow(dead_code))]
pub(super) const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

/// Ce que le magasin sait d'un modèle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Model {
    /// Nom du fichier, sous le dossier du magasin comme sous `BASE_URL`.
    pub(crate) file: &'static str,
    /// Taille attendue : refuse un `Content-Length` étranger avant de
    /// télécharger, plafonne la lecture, et dit sans le relire qu'un
    /// fichier marqué est encore entier.
    pub(crate) bytes: u64,
    /// Somme SHA-256 attendue, en hexadécimal minuscule.
    pub(crate) sha256: &'static str,
}

/// La table : le modèle multilingue de chaque taille.
pub(crate) fn whisper(size: ModelSize) -> Model {
    match size {
        ModelSize::Tiny => Model {
            file: "ggml-tiny.bin",
            bytes: 77_691_713,
            sha256: "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
        },
        ModelSize::Base => Model {
            file: "ggml-base.bin",
            bytes: 147_951_465,
            sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
        },
        ModelSize::Small => Model {
            file: "ggml-small.bin",
            bytes: 487_601_967,
            sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        },
        ModelSize::Medium => Model {
            file: "ggml-medium.bin",
            bytes: 1_533_763_059,
            sha256: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
        },
        ModelSize::Large => Model {
            file: "ggml-large-v3.bin",
            bytes: 3_095_033_483,
            sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [ModelSize; 5] = [
        ModelSize::Tiny,
        ModelSize::Base,
        ModelSize::Small,
        ModelSize::Medium,
        ModelSize::Large,
    ];

    #[test]
    fn every_size_has_its_own_ggml_file_and_a_sha256_in_lowercase_hex() {
        let mut files = Vec::new();
        for size in SIZES {
            let model = whisper(size);
            assert!(model.file.starts_with("ggml-"), "{}", model.file);
            assert_eq!(
                std::path::Path::new(model.file).extension(),
                Some(std::ffi::OsStr::new("bin")),
                "{}",
                model.file
            );
            assert!(!model.file.contains(".en."), "{} : multilingue", model.file);
            assert_eq!(model.sha256.len(), 64, "{size:?}");
            assert!(
                model
                    .sha256
                    .bytes()
                    .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f')),
                "{size:?} : {}",
                model.sha256
            );
            files.push(model.file);
        }
        files.sort_unstable();
        files.dedup();
        assert_eq!(files.len(), SIZES.len());
    }

    #[test]
    fn sizes_grow_from_tiny_to_large_within_the_ticket_bounds() {
        // Le ticket : « de 75 Mo à 3 Go ».
        let bytes: Vec<u64> = SIZES.into_iter().map(|size| whisper(size).bytes).collect();
        assert!(bytes.windows(2).all(|pair| pair[0] < pair[1]), "{bytes:?}");
        assert!(
            bytes[0] > 75_000_000 && bytes[0] < 80_000_000,
            "{}",
            bytes[0]
        );
        assert!(
            bytes[4] > 3_000_000_000 && bytes[4] < 3_200_000_000,
            "{}",
            bytes[4]
        );
    }

    #[test]
    fn the_base_url_is_the_fixed_host_over_tls_and_ends_with_a_slash() {
        assert!(
            BASE_URL.starts_with("https://huggingface.co/"),
            "{BASE_URL}"
        );
        assert!(BASE_URL.ends_with('/'), "{BASE_URL}");
    }
}
