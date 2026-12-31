//! Ce qu'un message de service garde, et ce qu'il masque.

use crate::provider::error::scrub;

#[test]
fn the_key_is_masked_wherever_it_appears() {
    let said = scrub("bad key sk-1234 here", "sk-1234");
    assert_eq!(said, "bad key [masqué] here");
}

/// La mutation qu'il tue : un fragment de clé que le service recopie
/// (« sk-ab…yz ») passé tel quel, parce qu'il n'est pas la clé entière.
#[test]
fn a_word_long_enough_to_be_a_secret_is_masked_too() {
    let said = scrub("token proj_abcdefghijklmnopqrstuvwxyz refused", "autre");
    assert_eq!(said, "token [masqué] refused");
}

#[test]
fn an_address_and_ordinary_words_are_kept() {
    let said = scrub("voir https://exemple.org/docs/une/page/assez/longue", "k");
    assert_eq!(said, "voir https://exemple.org/docs/une/page/assez/longue");
}
