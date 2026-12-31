//! La relève sur le faux Buffer : clés, organisations, pages, échecs.

use reqwest::StatusCode;
use serde_json::{Value, json};

use super::{Fake, edge, query_of, surveyed, world};
use crate::buffer::envelope;
use crate::buffer::https::status;
use crate::buffer::port::BufferError;

const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

#[tokio::test]
async fn a_survey_reads_the_accounts_and_posts_of_every_organization() {
    let fake = Fake::new(world(
        &[("tt", "tiktok"), ("ig", "instagram")],
        &[
            ("tt", NOW - DAY, 100.0, 5.0),
            ("ig", NOW - 2 * DAY, 50.0, 1.0),
        ],
    ));
    let survey = surveyed(fake, &["k1"], (NOW - 60 * DAY, NOW)).await;
    assert!(survey.failures.is_empty(), "{:?}", survey.failures);
    let ids: Vec<&str> = survey
        .accounts
        .iter()
        .map(|account| account.id.as_str())
        .collect();
    assert_eq!(ids, ["tt", "ig"]);
    assert_eq!(survey.accounts[0].pack, "moi@exemple.fr");
    assert_eq!(survey.posts.len(), 2);
    assert_eq!(survey.posts[0].at, NOW - DAY);
    assert!((survey.posts[0].harvest.views - 100.0).abs() < 1e-9);
    assert_eq!(survey.at, NOW);
}

#[tokio::test]
async fn a_refused_key_is_told_and_the_other_keys_still_count() {
    let good = world(&[("tt", "tiktok")], &[("tt", NOW - DAY, 100.0, 5.0)]);
    let fake = Fake::new(move |key, body| {
        if key == "mauvaise" {
            Err(BufferError::KeyRefused)
        } else {
            good(key, body)
        }
    });
    let survey = surveyed(fake, &["mauvaise", "bonne"], (NOW - 60 * DAY, NOW)).await;
    assert_eq!(survey.accounts.len(), 1);
    assert_eq!(survey.posts.len(), 1);
    let told: Vec<String> = survey.failures.iter().map(ToString::to_string).collect();
    assert_eq!(told, ["clé 1 : clé refusée par Buffer"]);
}

#[tokio::test]
async fn an_unreachable_network_is_told_for_each_key() {
    let fake = Fake::new(|_, _| Err(BufferError::Unreachable("délai dépassé".into())));
    let survey = surveyed(fake, &["a", "b"], (NOW - DAY, NOW)).await;
    let told: Vec<String> = survey.failures.iter().map(ToString::to_string).collect();
    assert_eq!(
        told,
        [
            "clé 1 : Buffer injoignable : délai dépassé",
            "clé 2 : Buffer injoignable : délai dépassé"
        ]
    );
}

/// Deux pages : la première dit qu'une autre suit, la seconde finit sur un
/// post trop vieux, qui arrête la lecture.
fn paged(_key: &str, body: &Value) -> Result<Value, BufferError> {
    let after = &body["variables"]["after"];
    Ok(match (query_of(body), after.as_str()) {
        ("posts", None) => json!({ "posts": {
            "edges": [edge(("tt", NOW - DAY, 1.0, 0.0))],
            "pageInfo": { "hasNextPage": true, "endCursor": "page-2" } } }),
        ("posts", Some("page-2")) => json!({ "posts": {
            "edges": [edge(("tt", NOW - 2 * DAY, 2.0, 0.0)), edge(("tt", NOW - 90 * DAY, 3.0, 0.0))],
            "pageInfo": { "hasNextPage": true, "endCursor": "page-3" } } }),
        ("posts", Some(_)) => return Err(BufferError::Refused("page de trop".into())),
        ("channels", _) => json!({ "channels": [{ "id": "tt", "service": "tiktok" }] }),
        _ => json!({ "account": { "organizations": [{ "id": "org" }] } }),
    })
}

#[tokio::test]
async fn posts_are_read_page_by_page_until_one_is_older_than_asked() {
    let survey = surveyed(Fake::new(paged), &["k"], (NOW - 60 * DAY, NOW)).await;
    assert!(survey.failures.is_empty(), "{:?}", survey.failures);
    let views: Vec<f64> = survey.posts.iter().map(|post| post.harvest.views).collect();
    assert_eq!(views, [1.0, 2.0]);
    assert_eq!(survey.accounts[0].pack, "Clé 1", "sans adresse, le rang");
}

#[test]
fn a_graphql_error_is_told_as_refused_by_buffer() {
    let reply = br#"{"data":null,"errors":[{"message":"Unknown organization"}]}"#;
    let error = envelope::data::<Value>(reply)
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        error.as_deref(),
        Some("Buffer refuse la requête : Unknown organization")
    );
}

#[test]
fn a_reply_longer_than_the_bound_is_not_read() {
    let long = vec![b' '; envelope::MAX_REPLY + 1];
    let error = envelope::data::<Value>(&long);
    assert!(matches!(error, Err(BufferError::Unreadable(_))));
}

#[test]
fn http_statuses_say_a_refused_key_a_quota_or_an_outage() {
    let said = |code: u16| {
        let code = StatusCode::from_u16(code).unwrap_or(StatusCode::OK);
        status(code).err().map(|error| error.to_string())
    };
    assert_eq!(said(200), None);
    assert_eq!(said(401).as_deref(), Some("clé refusée par Buffer"));
    assert_eq!(
        said(429).as_deref(),
        Some("Buffer limite les requêtes, réessayer plus tard")
    );
    assert_eq!(said(503).as_deref(), Some("Buffer en panne (HTTP 503)"));
    assert_eq!(said(404).as_deref(), Some("Buffer répond HTTP 404"));
}
