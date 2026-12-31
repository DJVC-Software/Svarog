//! Ce qui part chez le fournisseur pour une demande de texte (SV-473) :
//! les consignes, les exemples de la chaîne, l'accroche du catalogue d'où
//! l'on part, et l'invite. **La fenêtre montre ce que cette fonction
//! rend, et l'envoi part de la même** : ce qu'on lit avant d'envoyer est
//! ce qui part, au caractère près.
//!
//! **Les exemples ont un plafond** : entiers, dans leur ordre, tant que
//! leur somme tient sous [`BUDGET`] caractères ; les suivants restent
//! chez soi et la fenêtre les nomme. Un serveur MCP ne reçoit que
//! l'invite (`provider/mcp/offer.rs`) : les consignes y sont donc mises
//! devant elle, pour que rien ne se perde en silence.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use super::pen::Example;
use super::style;
use super::thread::Request;
use crate::insight::catalog::Entry;
use crate::provider::TextAsk;

/// Ce que les exemples d'une demande portent au plus, en caractères.
pub(crate) const BUDGET: usize = 20_000;
/// Ce qu'un exemple importé pèse au plus, en octets.
const LARGEST: u64 = 256 * 1024;

/// Une demande prête à partir, et les exemples laissés de côté.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Brief {
    pub ask: TextAsk,
    pub left_out: Vec<String>,
}

/// La demande de texte de `request`, avec `examples` et l'accroche `hook`.
pub(crate) fn brief(request: &Request, examples: &[Example], hook: Option<&Entry>) -> Brief {
    let writing = &request.writing;
    let mut system = String::from(if writing.style {
        style::RULES
    } else {
        "Tu écris pour une vidéo courte. Rends seulement le texte demandé, \
         sans préambule, sans guillemets autour."
    });
    let mut left_out = Vec::new();
    if let Some(channel) = &writing.channel {
        left_out = shown(&mut system, channel, examples);
    }
    let mut prompt = request.prompt.clone();
    if let Some(hook) = hook {
        let fr = &hook.fr;
        let _ = write!(
            prompt,
            "\n\nPars de l'accroche « {} » : {} Exemple : {}",
            fr.name, fr.definition, fr.example
        );
    }
    let mut ask = TextAsk {
        prompt,
        system,
        schema: writing.style.then(style::schema),
        ..TextAsk::default()
    };
    if request.account.starts_with("mcp:") {
        ask.prompt = format!("{}\n\n{}", ask.system, ask.prompt);
        ask.system.clear();
    }
    Brief { ask, left_out }
}

/// Les exemples de `channel` ajoutés à `system` sous le plafond ; les
/// noms de ceux qui n'y tiennent pas.
fn shown(system: &mut String, channel: &str, examples: &[Example]) -> Vec<String> {
    if examples.is_empty() {
        return Vec::new();
    }
    let _ = write!(
        system,
        "\n\nVoici des textes de la chaîne « {channel} » que son auteur aime : \
         reprends leur ton, leur rythme et leur vocabulaire, sans les recopier."
    );
    let mut used = 0;
    let mut left_out = Vec::new();
    for example in examples {
        let size = example.text.chars().count();
        if used + size > BUDGET {
            left_out.push(example.file.clone());
            continue;
        }
        used += size;
        let _ = write!(
            system,
            "\n\n<exemple fichier=\"{}\">\n{}\n</exemple>",
            example.file,
            example.text.trim()
        );
    }
    left_out
}

/// Vrai pour un fichier `.txt` ou `.md`.
pub(crate) fn is_text(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("md"))
}

/// Le titre et le texte d'un exemple importé de `path` ; refusé s'il
/// n'est pas un `.txt` ou un `.md` en UTF-8 de taille raisonnable.
pub(crate) fn imported(path: &Path) -> io::Result<(String, String)> {
    if !is_text(path) {
        return Err(io::Error::other("seuls les .txt et les .md s'importent"));
    }
    if std::fs::metadata(path)?.len() > LARGEST {
        return Err(io::Error::other("fichier de plus de 256 Kio"));
    }
    let text = std::fs::read_to_string(path)?;
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok((title, text))
}
