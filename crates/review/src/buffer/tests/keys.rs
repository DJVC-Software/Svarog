//! Les clés : collées, gardées, relues, jamais montrées.

use svarog_platform::secret::SecretString;

use crate::buffer::keys::{BufferKeys, KeyRefusal};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn several_keys_are_written_and_read_back_in_their_order() -> TestResult {
    let mut keys = BufferKeys::default();
    keys.add("  cle-une  ")?;
    keys.add("cle-deux")?;
    let read = BufferKeys::read(&keys.write()?);
    let exposed: Vec<&str> = read.all().iter().map(SecretString::expose_secret).collect();
    assert_eq!(exposed, ["cle-une", "cle-deux"]);
    Ok(())
}

#[test]
fn a_blank_spaced_or_known_key_is_refused() -> TestResult {
    let mut keys = BufferKeys::default();
    keys.add("cle")?;
    assert_eq!(keys.add("   "), Err(KeyRefusal::Empty));
    assert_eq!(keys.add("cle avec espace"), Err(KeyRefusal::Malformed));
    assert_eq!(keys.add("cle\n2"), Err(KeyRefusal::Malformed));
    assert_eq!(keys.add(" cle "), Err(KeyRefusal::Known));
    assert_eq!(keys.all().len(), 1);
    Ok(())
}

#[test]
fn a_key_never_shows_in_debug() -> TestResult {
    let mut keys = BufferKeys::default();
    keys.add("sk-tres-secrete-42")?;
    let shown = format!("{keys:?}");
    assert!(!shown.contains("sk-tres-secrete-42"), "{shown}");
    assert!(shown.contains("masqué"), "{shown}");
    Ok(())
}

#[test]
fn an_unreadable_file_gives_no_key_and_a_bad_key_is_forgotten() {
    assert!(BufferKeys::read(b"pas du json").all().is_empty());
    let read = BufferKeys::read(br#"{"keys":["bonne","", "mauvaise cle","bonne"]}"#);
    let exposed: Vec<&str> = read.all().iter().map(SecretString::expose_secret).collect();
    assert_eq!(exposed, ["bonne"]);
}

#[test]
fn a_key_is_removed_by_its_rank() -> TestResult {
    let mut keys = BufferKeys::default();
    keys.add("a")?;
    keys.add("b")?;
    keys.remove(0);
    keys.remove(5);
    let exposed: Vec<&str> = keys.all().iter().map(SecretString::expose_secret).collect();
    assert_eq!(exposed, ["b"]);
    Ok(())
}
