//! Écrit sur la sortie standard le schéma JSON du fichier de projet, tel
//! que `docs/schema/svarog-v2.json` le publie :
//! `cargo run -p svarog-project --features schema --example schema`.

use std::error::Error as StdError;
use std::io::{self, Write as _};

fn main() -> Result<(), Box<dyn StdError>> {
    io::stdout().write_all(svarog_project::schema_json()?.as_bytes())?;
    Ok(())
}
