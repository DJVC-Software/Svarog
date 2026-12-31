//! La fusion des sources d'étiquettes : la main, puis l'agent, puis les
//! indices.

use crate::insight::labels::{Axis, Label, Labels, Source, Tags};

fn tags(axis: Axis, id: &str) -> Tags {
    let mut tags = Tags::default();
    tags.set(axis, Some(id.into()));
    tags
}

#[test]
fn the_hand_wins_over_the_agent_and_the_agent_over_the_guess() {
    let mut labels = Labels::default();
    let guessed = tags(Axis::Hook, "question");
    assert_eq!(
        labels.resolve("p1", Axis::Hook, &guessed),
        Some(Label {
            id: "question".into(),
            source: Source::Guess
        })
    );
    labels.agent.insert("p1".into(), tags(Axis::Hook, "secret"));
    assert_eq!(
        labels.resolve("p1", Axis::Hook, &guessed).map(|l| l.source),
        Some(Source::Agent)
    );
    labels.hand_set("p1", Axis::Hook, Some("pov".into()));
    let kept = labels.resolve("p1", Axis::Hook, &guessed);
    assert_eq!(
        kept,
        Some(Label {
            id: "pov".into(),
            source: Source::Hand
        })
    );
}

#[test]
fn each_axis_is_resolved_on_its_own() {
    let mut labels = Labels::default();
    labels.hand_set("p1", Axis::Format, Some("tutorial".into()));
    labels.agent.insert("p1".into(), tags(Axis::Hook, "secret"));
    let none = Tags::default();
    assert_eq!(
        labels.resolve("p1", Axis::Hook, &none).map(|l| l.source),
        Some(Source::Agent)
    );
    assert_eq!(
        labels.resolve("p1", Axis::Format, &none).map(|l| l.source),
        Some(Source::Hand)
    );
    assert_eq!(labels.resolve("p1", Axis::Tone, &none), None);
}

#[test]
fn a_hand_label_taken_back_leaves_the_others_speak() {
    let mut labels = Labels::default();
    labels.agent.insert("p1".into(), tags(Axis::Hook, "secret"));
    labels.hand_set("p1", Axis::Hook, Some("pov".into()));
    labels.hand_set("p1", Axis::Hook, None);
    assert!(labels.hand.is_empty(), "rien de vide ne se garde");
    let back = labels.resolve("p1", Axis::Hook, &Tags::default());
    assert_eq!(back.map(|l| l.id), Some("secret".into()));
}
