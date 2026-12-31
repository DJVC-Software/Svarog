//! Le réglage du site : adresse, clé du PC, jamais montrée.

use reqwest::StatusCode;
use svarog_platform::secret::SecretString;

use super::PC_KEY;
use crate::publish::https::{body, reply};
use crate::publish::site::{DEFAULT_ADDRESS, SiteConfig, SiteRefusal};
use crate::publish::upload::UploadError;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_site_address_and_pc_key_read_back_and_the_key_never_shows() -> TestResult {
    let mut site = SiteConfig::default();
    assert_eq!(site.address(), DEFAULT_ADDRESS);
    site.set(" https://svarog.test/ ", PC_KEY)?;
    let read = SiteConfig::read(&site.write()?);
    assert_eq!(read.address(), "https://svarog.test");
    assert_eq!(read.key().map(SecretString::expose_secret), Some(PC_KEY));
    assert!(!format!("{read:?}").contains(PC_KEY));
    Ok(())
}

#[test]
fn an_address_without_https_or_a_malformed_key_is_refused() -> TestResult {
    let mut site = SiteConfig::default();
    assert_eq!(
        site.set("http://svarog.test", ""),
        Err(SiteRefusal::Address)
    );
    assert_eq!(site.set("", "svm_court"), Err(SiteRefusal::Key));
    assert_eq!(
        site.set("", &PC_KEY.replace("svm_", "abc_")),
        Err(SiteRefusal::Key)
    );
    site.set("", PC_KEY)?;
    site.set("https://autre.test", "")?;
    assert!(site.key().is_some(), "une clé vide garde la précédente");
    assert!(SiteConfig::read(b"pas du json").key().is_none());
    Ok(())
}

#[test]
fn the_file_goes_under_the_fichier_field_and_its_name_cannot_close_the_header() {
    let sent = body("frontiere", "a\"b\r\n.mp4", b"octets");
    let text = String::from_utf8_lossy(&sent);
    assert!(text.starts_with("--frontiere\r\nContent-Disposition: form-data; name=\"fichier\"; filename=\"a_b__.mp4\"\r\n"));
    assert!(text.ends_with("\r\n\r\noctets\r\n--frontiere--\r\n"));
}

#[test]
fn the_site_reply_gives_the_signed_links_or_says_its_refusal() {
    let created = br#"{"fichier":"a.png","publier":"https://s/comptes?fichier=a.png","liens":{"brut":"https://s/b","fil":"https://s/f","jpeg":"https://s/j"}}"#;
    let links = reply(StatusCode::CREATED, created).ok();
    assert_eq!(
        links.map(|links| (links.raw, links.feed, links.jpeg)),
        Some((
            "https://s/b".into(),
            "https://s/f".into(),
            "https://s/j".into()
        ))
    );
    let said = |code: u16, body: &[u8]| {
        let code = StatusCode::from_u16(code).unwrap_or(StatusCode::OK);
        reply(code, body).err().map(|error| error.to_string())
    };
    assert_eq!(said(401, b""), Some(UploadError::KeyRefused.to_string()));
    assert_eq!(
        said(413, b""),
        Some("fichier trop gros pour le site".into())
    );
    assert_eq!(
        said(400, br#"{"erreur":"champ absent"}"#),
        Some("le site refuse le dépôt : champ absent".into())
    );
    assert_eq!(
        said(502, b"<html>"),
        Some("le site refuse le dépôt : HTTP 502".into())
    );
}
