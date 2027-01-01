//! `just paquets` (SV-529) : les archives du catalogue et leur index,
//! fabriqués depuis les exemples d'extensions. Rien n'est publié.
//!
//! `cargo run -p svarog-review --example paquets -- <exemples> <sources.toml> <sortie>`

use std::error::Error;
use std::path::PathBuf;

#[expect(
    clippy::print_stdout,
    reason = "la sortie d'un outil de publication lancé à la main"
)]
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [examples, sources, out] = args.as_slice() else {
        return Err("usage : paquets <exemples> <sources.toml> <sortie>".into());
    };
    let packed = svarog_review::pack_packages(examples, sources, out)?;
    for (package, archive) in packed.index.packages.iter().zip(&packed.archives) {
        println!(
            "{:<16} {:<8} {:>9} octets  {}  {}",
            package.name,
            package.version,
            package.size,
            package.sha256,
            archive.display()
        );
    }
    println!("Index : {}", out.join("index.json").display());
    Ok(())
}
