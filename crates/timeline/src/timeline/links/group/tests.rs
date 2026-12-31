//! Ce que la collection des groupes refuse, sans les pistes : un membre
//! seul, un identifiant de groupe déjà pris, un clip déjà lié.

use crate::ids::IdGen;

use super::*;

type TestResult = Result<(), Error>;

fn clips(ids: &mut IdGen, count: usize) -> Result<Vec<ClipId>, Error> {
    (0..count).map(|_| ids.fresh()).collect()
}

#[test]
fn insert_refuses_a_lone_member_a_twin_group_and_a_clip_already_linked() -> TestResult {
    let mut ids = IdGen::new();
    let [a, b, c] = clips(&mut ids, 3)?[..] else {
        return Err(Error::IdsExhausted);
    };
    let mut links = Links::default();
    let lone: LinkGroupId = ids.fresh()?;
    assert_eq!(
        links.insert(LinkGroup::new(lone, [a].into())),
        Err(LinkError::TooFewMembers { found: 1 }.into())
    );
    let pair: LinkGroupId = ids.fresh()?;
    links.insert(LinkGroup::new(pair, [a, b].into()))?;
    assert_eq!(
        links.insert(LinkGroup::new(pair, [b, c].into())),
        Err(LinkError::DuplicateLinkGroup { id: pair }.into())
    );
    let other: LinkGroupId = ids.fresh()?;
    assert_eq!(
        links.insert(LinkGroup::new(other, [b, c].into())),
        Err(LinkError::AlreadyLinked {
            clip: b,
            group: pair
        }
        .into())
    );
    assert_eq!(links.group_of(c), None, "rien n'est écrit sur refus");
    assert_eq!(links.group_of(a).map(LinkGroup::id), Some(pair));
    Ok(())
}

#[test]
fn leave_dissolves_a_pair_and_keeps_a_trio_as_a_pair() -> TestResult {
    let mut ids = IdGen::new();
    let [a, b, c] = clips(&mut ids, 3)?[..] else {
        return Err(Error::IdsExhausted);
    };
    let mut links = Links::default();
    let trio: LinkGroupId = ids.fresh()?;
    links.insert(LinkGroup::new(trio, [a, b, c].into()))?;
    assert_eq!(links.leave(c), Some(Left::Kept(trio)));
    assert_eq!(
        links.group_of(a).map(LinkGroup::members),
        Some(&[a, b].into()),
        "les deux autres restent liés"
    );
    assert_eq!(links.leave(a), Some(Left::Dissolved(trio)));
    assert_eq!(links.group_of(b), None, "seul, b n'a rien à suivre");
    assert_eq!(links.leave(b), None, "et n'a plus rien à quitter");
    assert_eq!(links.iter().count(), 0);
    Ok(())
}

#[test]
fn dissolve_frees_every_member_of_the_named_group_only() -> TestResult {
    let mut ids = IdGen::new();
    let members = clips(&mut ids, 5)?;
    let (linked, apart) = members.split_at(3);
    let mut links = Links::default();
    let trio: LinkGroupId = ids.fresh()?;
    let pair: LinkGroupId = ids.fresh()?;
    links.insert(LinkGroup::new(trio, linked.iter().copied().collect()))?;
    links.insert(LinkGroup::new(pair, apart.iter().copied().collect()))?;
    links.dissolve(trio);
    assert_eq!(links.iter().map(LinkGroup::id).collect::<Vec<_>>(), [pair]);
    assert!(linked.iter().all(|&clip| links.group_of(clip).is_none()));
    links.dissolve(trio);
    assert_eq!(links.group_of(apart[0]).map(LinkGroup::id), Some(pair));
    Ok(())
}
