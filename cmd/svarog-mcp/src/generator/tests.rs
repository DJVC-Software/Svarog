//! Le serveur relit le livre de la fenêtre et refuse, sans toucher au
//! trousseau ni au réseau, un compte qu'elle n'a pas branché ou pas
//! confirmé.

use std::path::PathBuf;

use super::*;

/// Un répertoire de données à soi, avec `book` pour livre s'il est donné.
fn wired(name: &str, book: Option<&str>) -> Result<Wired, std::io::Error> {
    let root = std::env::temp_dir().join(format!("svarog-generer-{}-{name}", std::process::id()));
    let paths = Paths {
        cache: root.join("cache"),
        data: root.join("donnees"),
        logs: root.join("journaux"),
    };
    std::fs::create_dir_all(&paths.data)?;
    if let Some(book) = book {
        std::fs::write(paths.data.join(BOOK), book)?;
    }
    Ok(Wired::new(&paths))
}

fn whoosh() -> SoundRequest {
    SoundRequest {
        kind: SoundKind::Effect,
        provider: "elevenlabs".into(),
        prompt: "un whoosh".into(),
        voice: None,
        millis: None,
        reference: None::<PathBuf>,
    }
}

#[tokio::test]
async fn without_the_window_book_nothing_is_plugged() -> Result<(), std::io::Error> {
    let refused = wired("sans-livre", None)?.generate(whoosh()).await;
    assert_eq!(refused, Err(GenerateError::Unplugged("elevenlabs".into())));
    Ok(())
}

#[tokio::test]
async fn a_plugged_account_never_confirmed_in_the_window_is_refused() -> Result<(), std::io::Error>
{
    let book = r#"{"plugged": ["elevenlabs"]}"#;
    let refused = wired("non-confirme", Some(book))?.generate(whoosh()).await;
    assert_eq!(
        refused,
        Err(GenerateError::Unconfirmed("elevenlabs".into()))
    );
    Ok(())
}

#[test]
fn only_a_known_billing_is_announced_as_a_cost() {
    let spoken = cost("elevenlabs", Capability::Voice, "Bonjour");
    assert_eq!(
        spoken.as_deref(),
        Some("Coût : 7 caractères décomptés du crédit")
    );
    assert_eq!(cost("elevenlabs", Capability::Effect, "un whoosh"), None);
    assert_eq!(cost("mcp:sons", Capability::Voice, "Bonjour"), None);
}
