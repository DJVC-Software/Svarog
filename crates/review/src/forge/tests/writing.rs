//! L'écriture de l'onglet Générer hors de l'écran (SV-473), contre un
//! Anthropic simulé par un service local, le trousseau en mémoire : ce
//! qui part est ce que la fenêtre montre, les exemples de la chaîne
//! compris ; un texte revient dans le fil, un style n'y entre que dans
//! les limites du rendu.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::json;

use super::{Asleep, fresh, settled};
use crate::domain::ProjectPath;
use crate::forge::{Forge, Outcome, Writer, store};
use crate::provider::tests::keyring::Memory;
use crate::provider::tests::web::{Answer, Seen, Web};
use crate::provider::tests::{TestResult, runtime};
use crate::provider::{Book, Capability, Endpoints, Providers, Setup};

const KEY: &str = "cle-anthropic-de-test-9182";

fn answer(seen: &Seen, text: &str) -> Answer {
    let body = if seen.path.starts_with("/v1/models") {
        json!({ "data": [{ "id": "claude-neuf" }] })
    } else {
        json!({ "content": [{ "type": "text", "text": text }] })
    };
    (200, "application/json", body.to_string().into_bytes())
}

fn hooks(seen: &Seen) -> Answer {
    answer(seen, "  Ton levain rate ? Voilà pourquoi.  ")
}

fn neon(seen: &Seen) -> Answer {
    answer(seen, &STYLE.to_string())
}

fn huge(seen: &Seen) -> Answer {
    let mut style = STYLE.clone();
    style["size_px"] = json!(900);
    answer(seen, &style.to_string())
}

static STYLE: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| {
    json!({
        "name": "Néon pop", "font_family": null, "size_px": 96, "color": "#ffffffff",
        "bold": true, "outline": { "color": "#00e5ffff", "width_px": 6 },
        "shadow": { "color": "#ff00ffcc", "offset_x_px": 0, "offset_y_px": 0, "blur_px": 18 },
        "background": null,
        "entrance": { "kind": "pop", "duration_ms": 120 },
        "exit": { "kind": "fade", "duration_ms": 300 }
    })
});

/// L'onglet du projet `dir/essai.svarog`, Anthropic branché, confirmé et
/// simulé à `base`, les exemples d'écriture sous `dir/ecriture`.
fn writing(runtime: &tokio::runtime::Runtime, dir: &Path, base: &str) -> Result<Forge, String> {
    let keyring = Memory::default();
    keyring.put("anthropic", KEY);
    let book = Book::read(br#"{"plugged": ["anthropic"], "consents": ["anthropic"]}"#);
    let setup = Setup {
        endpoints: Endpoints {
            anthropic: base.into(),
            ..Endpoints::default()
        },
        work: dir.join("travail"),
        local: None,
    };
    let providers = Providers::new(
        runtime.handle().clone(),
        Arc::new(keyring),
        Arc::new(Asleep),
        (book, setup),
    );
    let project = ProjectPath::new(dir.join("essai.svarog")).map_err(|error| error.to_string())?;
    let mut forge = Forge::new(Rc::new(RefCell::new(providers)), &project);
    forge.writer = Writer::new(dir.join("ecriture"));
    forge.draft.kind = Capability::Text;
    Ok(forge)
}

/// LE CRITÈRE : la demande part avec les exemples de la chaîne et
/// l'accroche choisie, telle que « Ce qui part » la montrait ; le texte
/// revient dans le fil, gardé sans clé.
#[test]
fn a_text_leaves_exactly_as_shown_with_the_channel_examples_and_the_hook() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("ecrire")?);
    let web = Web::start(&runtime, hooks)?;
    let mut forge = writing(&runtime, &dir, &web.base)?;
    forge.writer.paste = "Le levain, c'est de la patience en bocal.".into();
    forge.writer.paste_example("Negronis");
    forge.draft.writing.channel = Some("Negronis".into());
    forge.draft.writing.hook = forge
        .writer
        .catalog
        .hooks
        .first()
        .map(|hook| hook.id.clone());
    forge.draft.prompt = "Une accroche sur le pain au levain".into();
    let shown = forge.brief(&forge.request()?).ask;
    forge.send()?;
    settled(&mut forge)?;
    let sent = web.seen()[1].json();
    assert_eq!(sent["system"], json!(shown.system));
    assert_eq!(sent["messages"][0]["content"], json!(shown.prompt));
    assert!(shown.system.contains("patience en bocal") && shown.system.contains("Negronis"));
    let hook = &forge.writer.catalog.hooks[0].fr.name;
    assert!(shown.prompt.contains(hook.as_str()), "{}", shown.prompt);
    assert!(sent.get("output_config").is_none());
    let said = Outcome::Written("Ton levain rate ? Voilà pourquoi.".into());
    assert_eq!(forge.thread.turns[0].outcome, said);
    let thread = std::fs::read_to_string(dir.join("generer").join(store::THREAD))?;
    assert!(
        thread.contains("Negronis") && !thread.contains(KEY),
        "{thread}"
    );
    Ok(())
}

/// LE CRITÈRE : un style demande une sortie stricte, et revient en
/// préréglage s'il tient dans les limites du rendu.
#[test]
fn a_style_is_asked_as_strict_json_and_comes_back_as_a_preset() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("style")?);
    let web = Web::start(&runtime, neon)?;
    let mut forge = writing(&runtime, &dir, &web.base)?;
    forge.draft.writing.style = true;
    forge.draft.prompt = "Un titre néon".into();
    forge.send()?;
    settled(&mut forge)?;
    let format = &web.seen()[1].json()["output_config"]["format"];
    assert_eq!(format["type"], "json_schema");
    assert_eq!(format["schema"]["additionalProperties"], false);
    let Outcome::Styled(styling) = &forge.thread.turns[0].outcome else {
        return Err(format!("{:?}", forge.thread.turns[0].outcome).into());
    };
    assert_eq!((styling.name.as_str(), styling.size_px), ("Néon pop", 96));
    assert_eq!(styling.shadow.map(|cast| cast.blur_px), Some(18));
    Ok(())
}

/// LE CRITÈRE : un style hors des limites du rendu est refusé en clair,
/// jamais rogné.
#[test]
fn a_style_beyond_the_render_is_refused_plainly() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("style-refus")?);
    let web = Web::start(&runtime, huge)?;
    let mut forge = writing(&runtime, &dir, &web.base)?;
    forge.draft.writing.style = true;
    forge.draft.prompt = "Un titre énorme".into();
    forge.send()?;
    settled(&mut forge)?;
    let refused = Outcome::Failed("hors des limites du rendu : corps 900 (8 à 400)".into());
    assert_eq!(forge.thread.turns[0].outcome, refused);
    Ok(())
}

#[test]
fn examples_beyond_the_budget_stay_home_and_are_named() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("plafond")?);
    let mut forge = writing(&runtime, &dir, "http://127.0.0.1:9")?;
    let long = "mot ".repeat(crate::forge::BUDGET / 4 + 1);
    forge.writer.paste = format!("a {long}");
    forge.writer.paste_example("Chaîne");
    forge.writer.paste = "b court".into();
    forge.writer.paste_example("Chaîne");
    forge.draft.writing.channel = Some("Chaîne".into());
    forge.draft.prompt = "Un titre".into();
    let brief = forge.brief(&forge.request()?);
    assert!(brief.ask.system.contains("b court"));
    assert_eq!(brief.left_out.len(), 1, "{:?}", brief.left_out);
    Ok(())
}

#[test]
fn a_markdown_example_is_imported_and_a_pdf_refused() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("import")?);
    let forge = writing(&runtime, &dir, "http://127.0.0.1:9")?;
    std::fs::write(dir.join("ancien-script.md"), "# Épisode 3\nOn rate tout.")?;
    std::fs::write(dir.join("notes.pdf"), "%PDF")?;
    let kept = forge
        .writer
        .import_example("Negronis", &dir.join("ancien-script.md"));
    let refused = forge
        .writer
        .import_example("Negronis", &dir.join("notes.pdf"));
    assert!(kept.contains("ancien-script.md"), "{kept}");
    assert!(refused.contains(".txt et les .md"), "{refused}");
    let pen = forge.writer.pen.as_ref().ok_or("aucun dossier")?;
    assert_eq!(pen.channels(), ["Negronis"]);
    assert_eq!(
        pen.examples("Negronis")[0].text,
        "# Épisode 3\nOn rate tout."
    );
    Ok(())
}

/// LE CRITÈRE : un préréglage gardé se relit dans tout projet ; un
/// fichier corrigé à la main hors des limites ne le contourne pas.
#[test]
fn a_kept_preset_is_read_back_unless_edited_beyond_the_render() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("garde")?);
    let web = Web::start(&runtime, neon)?;
    let mut forge = writing(&runtime, &dir, &web.base)?;
    forge.draft.writing.style = true;
    forge.draft.prompt = "Un titre néon".into();
    forge.send()?;
    settled(&mut forge)?;
    let Outcome::Styled(styling) = forge.thread.turns[0].outcome.clone() else {
        return Err("aucun style".into());
    };
    forge.writer.keep(&styling);
    assert_eq!(Writer::new(dir.join("ecriture")).kept, [styling]);
    let file = dir.join("ecriture").join("prereglages.json");
    let edited = std::fs::read_to_string(&file)?.replace("\"size_px\": 96", "\"size_px\": 4000");
    std::fs::write(&file, edited)?;
    assert!(Writer::new(dir.join("ecriture")).kept.is_empty());
    Ok(())
}
