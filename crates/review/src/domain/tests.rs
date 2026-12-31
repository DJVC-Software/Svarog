use std::error::Error as StdError;

use super::*;

mod captioning;
mod creating;
mod denied;
mod exporting;
mod following;
mod glancing;
mod importing;
mod monitoring;
mod rereading;
mod writing;

type TestResult = Result<(), Box<dyn StdError>>;

/// La scène du projet de test, assemblée des réponses du serveur que les
/// épreuves de la scène relisent.
fn scene() -> Result<Scene, Box<dyn StdError>> {
    let page = serde_json::from_str(include_str!("scene/tests/test-100.json"))?;
    let media = serde_json::from_str(include_str!("scene/tests/test-media.json"))?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

pub(in crate::domain) fn read(name: Option<&str>) -> Result<Delivery, Box<dyn StdError>> {
    Ok(Delivery::Read {
        name: name.map(str::to_owned),
        scene: scene()?,
    })
}

/// Le refus que le serveur écrit quand un autre processus tient le projet.
fn locked() -> Refusal {
    Refusal {
        code: "locked".to_owned(),
        message: "projet déjà ouvert par le processus 10964 depuis 1790718498".to_owned(),
    }
}

/// Une fenêtre dont la lecture est en vol.
fn reading() -> Result<Review, Box<dyn StdError>> {
    let mut review = Review::new();
    review.deliver(Delivery::Ready)?;
    review.deliver(Delivery::Listed(Listing::default()))?;
    Ok(review)
}

/// Une fenêtre qui montre la scène d'un projet que son serveur a lu puis
/// fermé.
pub(in crate::domain) fn attached() -> Result<Review, Box<dyn StdError>> {
    let mut review = reading()?;
    review.deliver(read(None)?)?;
    Ok(review)
}

/// Les mutations qu'il tue : un second appel demandé après la scène (une
/// relecture), ou la lecture demandée avant `tools/list`.
#[test]
fn the_attach_lists_the_tools_then_reads_the_project_once() -> TestResult {
    let mut review = Review::new();
    assert_eq!(review.phase().label(), Some("non attaché"));
    assert_eq!(review.deliver(Delivery::Ready)?, Some(Call::ListTools));
    assert_eq!(review.phase().label(), Some("ouverture"));
    let listed = Delivery::Listed(Listing::default());
    assert_eq!(review.deliver(listed)?, Some(Call::Read));
    assert_eq!(review.phase().label(), Some("ouverture"));
    assert_eq!(review.deliver(read(None)?)?, None);
    assert_eq!(review.phase(), &Phase::Attached(Desk::new(scene()?)));
    assert_eq!(review.phase().label(), None);
    Ok(())
}

/// La scène montrée ne se relit pas d'elle-même : aucune réponse, quelle
/// qu'elle soit, ne fait repartir un appel.
///
/// La mutation qu'il tue : une scène qui redemande sa lecture à la
/// réponse suivante, ce qui ferait d'une fenêtre une charge sur le
/// serveur à chaque réveil.
#[test]
fn nothing_the_server_delivers_after_the_scene_asks_for_another_read() -> TestResult {
    let late = [
        Delivery::Ready,
        Delivery::Listed(Listing::default()),
        read(None)?,
        Delivery::Refused(locked()),
        Delivery::Unexpected,
    ];
    for delivery in late {
        let mut review = attached()?;
        let before = format!("{delivery:?}");
        assert!(review.deliver(delivery).is_err(), "{before}");
        assert_eq!(
            review.phase(),
            &Phase::Attached(Desk::new(scene()?)),
            "{before}"
        );
    }
    Ok(())
}

/// Le refus se montre tel que le serveur l'écrit, sans constat ajouté.
///
/// La mutation qu'il tue : le constat « appel refusé » rendu par
/// [`Phase::label`] au-dessus du refus.
#[test]
fn a_refused_read_shows_the_refusal_as_written_and_no_constat() -> TestResult {
    let mut review = reading()?;
    assert_eq!(review.deliver(Delivery::Refused(locked()))?, None);
    assert_eq!(review.phase(), &Phase::Refused(locked()));
    assert_eq!(review.phase().label(), None);
    Ok(())
}

#[test]
fn a_read_that_does_not_read_shows_reponse_inattendue() -> TestResult {
    let mut review = reading()?;
    assert_eq!(review.deliver(Delivery::Unexpected)?, None);
    assert_eq!(review.phase().label(), Some("réponse inattendue"));
    Ok(())
}

#[test]
fn the_title_is_the_name_the_read_rendered_and_not_the_file_stem() -> TestResult {
    let mut review = reading()?;
    assert_eq!(review.title(), "Svarog");
    review.deliver(read(Some("Vidéo de test"))?)?;
    assert_eq!(review.title(), "Vidéo de test");
    Ok(())
}

#[test]
fn a_server_that_names_no_project_leaves_the_title_at_svarog() -> TestResult {
    assert_eq!(attached()?.title(), "Svarog");
    Ok(())
}

#[test]
fn a_lost_server_reads_serveur_perdu_whatever_the_phase() -> TestResult {
    let mut refused = reading()?;
    refused.deliver(Delivery::Refused(locked()))?;
    let mut unexpected = reading()?;
    unexpected.deliver(Delivery::Unexpected)?;
    let mut listing = Review::new();
    listing.deliver(Delivery::Ready)?;
    let phases = [
        Review::new(),
        listing,
        reading()?,
        attached()?,
        refused,
        unexpected,
    ];
    for mut review in phases {
        let before = format!("{:?}", review.phase());
        assert_eq!(review.deliver(Delivery::Lost)?, None, "{before}");
        assert_eq!(review.phase(), &Phase::Lost, "{before}");
        assert_eq!(review.phase().label(), Some("serveur perdu"), "{before}");
    }
    Ok(())
}

#[test]
fn nothing_is_called_once_the_server_is_lost() -> TestResult {
    let mut review = reading()?;
    review.deliver(Delivery::Lost)?;
    // La lecture, partie avant la mort du serveur.
    assert_eq!(review.deliver(read(Some("Vidéo de test"))?)?, None);
    assert_eq!(review.deliver(Delivery::Ready)?, None);
    assert_eq!(review.phase(), &Phase::Lost);
    assert_eq!(review.title(), "Svarog");
    Ok(())
}

#[test]
fn an_answer_no_call_awaits_is_refused_and_changes_nothing() -> TestResult {
    let mut detached = Review::new();
    assert!(
        detached
            .deliver(Delivery::Listed(Listing::default()))
            .is_err()
    );
    assert_eq!(detached.phase(), &Phase::Detached);

    let mut listing = Review::new();
    listing.deliver(Delivery::Ready)?;
    // Un second `initialize`, puis la lecture d'un appel pas encore parti.
    assert!(listing.deliver(Delivery::Ready).is_err());
    assert!(listing.deliver(read(None)?).is_err());
    assert_eq!(listing.phase(), &Phase::Attaching(Call::ListTools));

    let mut reading = reading()?;
    assert!(
        reading
            .deliver(Delivery::Listed(Listing::default()))
            .is_err()
    );
    assert_eq!(reading.phase(), &Phase::Attaching(Call::Read));
    Ok(())
}
