//! La saisie, refusée d'avance comme le site la refuse.

use std::path::PathBuf;

use crate::buffer::Account;
use crate::publish::request::{Kind, Refusal, Request};

const NOW: i64 = 1_800_000_000;

fn request(channels: &[&str], files: &[&str], kind: Kind) -> Request {
    Request {
        channels: channels.iter().map(|id| (*id).to_owned()).collect(),
        files: files.iter().map(PathBuf::from).collect(),
        kind,
        caption: "légende".into(),
        ..Request::default()
    }
}

#[test]
fn a_request_is_refused_before_anything_is_sent_as_the_site_refuses_it() {
    assert_eq!(
        request(&["c"], &["a.mp4"], Kind::Reel).validate(NOW),
        Ok(())
    );
    assert_eq!(request(&["c"], &[], Kind::Text).validate(NOW), Ok(()));
    let cases = [
        (request(&[], &["a.mp4"], Kind::Reel), Refusal::NoChannel),
        (request(&["c"], &[], Kind::Reel), Refusal::NoFile),
        (
            request(&["c"], &["a.mp4", "b.mp4"], Kind::Story),
            Refusal::OnlyOne,
        ),
        (
            request(&["c"], &["a.png", "b.png"], Kind::Post),
            Refusal::OnePost,
        ),
        (
            request(&["c"], &["a.png"], Kind::Carousel),
            Refusal::Carousel,
        ),
        (request(&["c"], &["a.png"], Kind::Text), Refusal::TextOnly),
        (
            request(&["c"], &["a.pdf"], Kind::Post),
            Refusal::NotMedia("a.pdf".into()),
        ),
    ];
    for (request, refusal) in cases {
        assert_eq!(request.validate(NOW), Err(refusal));
    }
    let mut empty = request(&["c"], &[], Kind::Text);
    empty.caption = "  ".into();
    assert_eq!(empty.validate(NOW), Err(Refusal::EmptyText));
    let mut long = request(&["c"], &["a.mp4"], Kind::Reel);
    long.caption = "é".repeat(2_201);
    assert_eq!(long.validate(NOW), Err(Refusal::Caption));
    let mut past = request(&["c"], &["a.mp4"], Kind::Reel);
    past.when = Some(NOW);
    assert_eq!(past.validate(NOW), Err(Refusal::Past));
}

fn account(id: &str, network: &str) -> Account {
    Account {
        id: id.into(),
        name: id.into(),
        network: network.into(),
        ..Account::default()
    }
}

#[test]
fn text_alone_goes_to_x_but_not_to_instagram_and_x_takes_four_files() {
    let known = [account("ig", "instagram"), account("x", "twitter")];
    let text = request(&["x"], &[], Kind::Text);
    assert_eq!(text.chosen(&known).map(|chosen| chosen.len()), Ok(1));
    let text = request(&["ig"], &[], Kind::Text);
    assert_eq!(
        text.chosen(&known),
        Err(Refusal::MediaRequired("ig".into()))
    );
    let five = ["1.png", "2.png", "3.png", "4.png", "5.png"];
    let carousel = request(&["x"], &five, Kind::Carousel);
    assert_eq!(
        carousel.chosen(&known),
        Err(Refusal::TooManyForX("x".into()))
    );
    assert!(
        request(&["x"], &five[..4], Kind::Carousel)
            .chosen(&known)
            .is_ok()
    );
    let unknown = request(&["ailleurs"], &["a.mp4"], Kind::Reel);
    assert_eq!(
        unknown.chosen(&known),
        Err(Refusal::UnknownChannel("ailleurs".into()))
    );
}

#[test]
fn a_disconnected_account_is_refused() {
    let mut gone = account("gone", "tiktok");
    gone.disconnected = true;
    let reel = request(&["gone"], &["a.mp4"], Kind::Reel);
    assert_eq!(
        reel.chosen(&[gone]),
        Err(Refusal::Disconnected("gone".into()))
    );
}
