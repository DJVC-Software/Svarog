//! Le rognage des deux bords d'un clip, et de la même borne de ses
//! membres.

use super::*;

use serde_json::Value;
use svarog_timeline::Edge;

use crate::domain::Seen;

/// Le début de plan3, 6 s, tiré de 12 pixels : 63/10 s, posé sur la trame
/// 151. Le rognage le propose d'un écart de 7/24 s, relatif, avec ce que
/// la scène a lu de plan3, en [6, 9) et lu dans son média depuis 1/2 s ; et
/// l'aperçu montre plan3 en [151/24, 9).
///
/// Les mutations qu'il tue : l'écart brut, 3/10 s ; l'instant d'arrivée
/// proposé au lieu de l'écart ; l'aperçu qui déplace l'autre bord ; la
/// source prise pour la place du clip (`edit/party.rs`).
#[test]
fn twelve_pixels_on_the_in_edge_trim_by_seven_frames() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = dragged(&scene, Hold::Edge(clip("8"), Edge::In), 12, "4");
    let trimmed = placed("4", "8", at(151, 24)?, at(9, 1)?)?;
    assert_eq!(shown(&grip), Some(vec![trimmed]));
    let edit = Edit {
        op: Op::Trim {
            clip: clip("8"),
            edge: Edge::In,
            delta: at(7, 24)?,
            seen: seen_plan3(Vec::new())?,
        },
        guard: vec![plan3()?],
    };
    assert_eq!(grip.release(), Some(edit));
    Ok(())
}

/// Le début de plan3 tiré de 200 pixels, 5 s, bien au-delà de sa fin, en
/// 11 s ; sa fin tirée de −200 pixels, en 4 s, bien avant son début. Il ne
/// reste rien de plan3 : l'aperçu ne le montre plus, et le relâchement
/// propose l'écart demandé, 5 s puis −5 s, que le serveur juge.
///
/// Les mutations qu'il tue : l'écart retenu une trame avant l'autre borne,
/// 71/24 s, qui écrirait un clip d'une trame que le geste ne demandait
/// pas ; un clip vidé encore montré ; l'écart jamais proposé.
#[test]
fn an_edge_pulled_past_the_other_is_proposed_as_asked() -> TestResult {
    let scene = scene(|_| {})?;
    let start = dragged(&scene, Hold::Edge(clip("8"), Edge::In), 200, "4");
    assert_eq!(shown(&start), Some(Vec::new()));
    assert_eq!(emptied(&start), Some(vec![clip("8")]));
    let pushed = Op::Trim {
        clip: clip("8"),
        edge: Edge::In,
        delta: at(5, 1)?,
        seen: seen_plan3(Vec::new())?,
    };
    assert_eq!(released(start), Some(pushed));
    let end = dragged(&scene, Hold::Edge(clip("8"), Edge::Out), -200, "4");
    assert_eq!(emptied(&end), Some(vec![clip("8")]));
    let pulled = Op::Trim {
        clip: clip("8"),
        edge: Edge::Out,
        delta: at(-5, 1)?,
        seen: seen_plan3(Vec::new())?,
    };
    assert_eq!(released(end), Some(pulled));
    Ok(())
}

/// Plan3 lié à la voix : son début tiré de 12 pixels montre aussi le début
/// de la voix avancé de 7/24 s, en [31/24, 11), sa fin en place ; le
/// rognage dit au serveur ce que la scène a lu de plan3 et de la voix, en
/// [1, 11) et lue depuis zéro.
///
/// Les mutations qu'elles tuent : un membre laissé en place ; l'autre
/// borne du membre déplacée ; les membres absents de `seen`
/// (`edit/party.rs`).
#[test]
fn a_linked_trim_moves_the_same_edge_of_each_member() -> TestResult {
    let scene = scene(|reply| link(reply, &[2, 3]))?;
    let grip = dragged(&scene, Hold::Edge(clip("8"), Edge::In), 12, "4");
    let both = vec![
        placed("4", "8", at(151, 24)?, at(9, 1)?)?,
        placed("5", "9", at(31, 24)?, at(11, 1)?)?,
    ];
    assert_eq!(shown(&grip), Some(both));
    let seen = match released(grip) {
        Some(Op::Trim { seen, .. }) => Some(seen),
        _ => None,
    };
    assert_eq!(seen, Some(seen_plan3(vec![voice_seen()?])?));
    Ok(())
}

/// Plan3, 3 s, lié à la voix, 10 s. Le début de la voix tiré de 200
/// pixels, 5 s : la voix en reste sur [6, 11), plan3, rogné du même écart,
/// n'a plus rien. L'aperçu montre la voix rognée et plus plan3, et le
/// relâchement propose 5 s, que le serveur juge pour les deux.
///
/// Les mutations qu'il tue : l'écart retenu où plan3 garderait une trame,
/// 71/24 s ; le membre vidé encore montré à sa place.
#[test]
fn a_linked_trim_proposes_its_delta_and_hides_the_member_it_empties() -> TestResult {
    let scene = scene(|reply| link(reply, &[2, 3]))?;
    let grip = dragged(&scene, Hold::Edge(clip("9"), Edge::In), 200, "5");
    let voice = placed("5", "9", at(6, 1)?, at(11, 1)?)?;
    assert_eq!(shown(&grip), Some(vec![voice]));
    assert_eq!(emptied(&grip), Some(vec![clip("8")]));
    let (_, voice) = voice_seen()?;
    let trimmed = Op::Trim {
        clip: clip("9"),
        edge: Edge::In,
        delta: at(5, 1)?,
        seen: Seen {
            clip: voice,
            links: vec![(clip("8"), times(&plan3()?, at(1, 2)?)?)],
        },
    };
    assert_eq!(released(grip), Some(trimmed));
    Ok(())
}

/// Plan3 posé hors trame, en 433/72 s, 6 s et un tiers de trame, comme un
/// projet ouvert malgré ses violations le porte. Son début tiré de 12
/// pixels, 4 546/720 s, va à la trame 152, 19/3 s : 23/72 s plus loin, un
/// écart hors trame, 7,67 trames, que le domaine refuserait en
/// `off_frame`. L'écart proposé est la trame la plus proche, 8, soit
/// 1/3 s, et l'aperçu montre plan3 là où le serveur le rognera, en
/// [457/72, 649/72).
///
/// La mutation qu'il tue : l'écart pris jusqu'à la borne aimantée, 23/72 s,
/// sans passer lui-même à la trame.
#[test]
fn an_edge_off_the_frames_is_trimmed_by_whole_frames() -> TestResult {
    let scene = scene(|reply| reply["clips"][2]["position"] = Value::from("433/72"))?;
    let grip = dragged(&scene, Hold::Edge(clip("8"), Edge::In), 12, "4");
    let trimmed = placed("4", "8", at(457, 72)?, at(649, 72)?)?;
    assert_eq!(shown(&grip), Some(vec![trimmed]));
    let off = placed("4", "8", at(433, 72)?, at(649, 72)?)?;
    let trim = Op::Trim {
        clip: clip("8"),
        edge: Edge::In,
        delta: at(1, 3)?,
        seen: Seen {
            clip: times(&off, at(1, 2)?)?,
            links: Vec::new(),
        },
    };
    assert_eq!(released(grip), Some(trim));
    Ok(())
}

/// La tête de lecture en 15/2 s. La fin de plan3, 9 s, tirée de −62
/// pixels : 149/20 s, à 2 pixels de la tête de lecture, qui la tient : un
/// écart de −3/2 s. Sans elle, 149/20 s irait à la trame 179, −37/24 s.
///
/// La mutation qu'il tue : la tête de lecture absente des cibles d'un
/// rognage.
#[test]
fn the_playhead_holds_a_trimmed_edge() -> TestResult {
    let scene = scene(|_| {})?;
    let mut grip = Grip::default();
    let hold = Hold::Edge(clip("8"), Edge::Out);
    grip.press(&scene, stage(at(15, 2)?), hold);
    grip.drag(&scene, -62, Some(&track("4")));
    let trimmed = Op::Trim {
        clip: clip("8"),
        edge: Edge::Out,
        delta: at(-3, 2)?,
        seen: seen_plan3(Vec::new())?,
    };
    assert_eq!(released(grip), Some(trimmed));
    Ok(())
}
