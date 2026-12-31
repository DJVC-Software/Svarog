//! La liste des posts publiés que le serveur relit pour juger
//! l'originalité (SV-439).

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::insight::Link;
use crate::insight::published::text;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Un lien sans projet lu, l'identité `print` connue ou non.
fn link(post: &str, print: Option<&str>) -> Link {
    Link {
        post: post.to_owned(),
        file: PathBuf::from("/exports/final.mp4"),
        video: None,
        print: print.map(str::to_owned),
    }
}

#[test]
fn a_surveyed_post_is_listed_with_its_network_day_and_print() -> TestResult {
    let links = [link("p1", Some("7:aa:bb"))];
    let written = text(&links, |key| {
        (key == "p1").then(|| ("TikTok".to_owned(), "12/12/2026".to_owned()))
    });
    let read: Value = serde_json::from_str(&written)?;
    assert_eq!(
        read,
        json!({ "posts": [{ "network": "TikTok", "day": "12/12/2026", "print": "7:aa:bb" }] })
    );
    Ok(())
}

#[test]
fn a_post_not_yet_surveyed_is_still_listed_without_its_network() -> TestResult {
    let links = [link("p2", None)];
    let read: Value = serde_json::from_str(&text(&links, |_| None))?;
    assert_eq!(read["posts"][0]["network"], json!("Buffer"));
    assert_eq!(read["posts"][0].get("print"), None);
    Ok(())
}
