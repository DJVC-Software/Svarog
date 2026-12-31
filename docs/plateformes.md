# Svarog hors de Linux : Windows et macOS

État au 31/12/2026 (SV-508). `release.yml` vise six cibles, mais la CI GitHub
n'a jamais tourné hors Linux : tout ce qui suit a été vérifié depuis un poste
Linux (Fedora, rustc 1.98.1, mingw-w64 GCC 16.2, clang 23), en compilation
croisée. Rien n'a été lancé sur un vrai Windows ni sur un vrai Mac.

`just check-cross` rejoue les vérifications de compilation.

## Ce qui compile

| Cible | `check` + clippy `-D warnings` (tout le workspace, tests compris, fenêtre comprise) | Build release | Démarrage |
|---|---|---|---|
| `x86_64-pc-windows-gnu` | oui | oui : `svarog.exe`, `svarog-mcp.exe`, `svarog-review.exe` | non vérifié (pas de wine sur le poste) |
| `x86_64-pc-windows-gnu`, feature `whisper` | oui (whisper.cpp compilé par CMake et mingw) | **non** : le lien échoue, voir plus bas | non vérifié |
| `x86_64-pc-windows-msvc` | non vérifié (voir « gnu et msvc ») | non vérifié | non vérifié |
| `aarch64-pc-windows-msvc` | non vérifié | non vérifié | non vérifié |
| `aarch64-apple-darwin` | oui, sans le SDK d'Apple (voir plus bas) | impossible sans le SDK | non vérifié |
| `x86_64-apple-darwin` | oui, sans le SDK d'Apple | impossible sans le SDK | non vérifié |

Les trois `.exe` ne dépendent que de DLL du système (`kernel32`, `user32`,
`opengl32`, `bcrypt`, `ws2_32`, `msvcrt`…) : rien à livrer à côté. ffmpeg
reste un programme externe, jamais une bibliothèque liée.

### Ce qui a été corrigé

Le code de production compilait déjà sous Windows et macOS. Seules des
épreuves cassaient la cible Windows :

- `cmd/svarog-mcp/tests/review/shelf_folder.rs` utilisait
  `std::os::unix::fs::PermissionsExt` sans garde : erreur de compilation
  sous Windows. Le module est désormais `#[cfg(unix)]`.
- Les épreuves qui remplacent le sélecteur de fichiers par un script `sh`
  étaient déjà `#[cfg(unix)]`, mais pas leurs aides (`pick_exports_with`,
  `pick_curves_with`, `pick_with`, `save_with`, `polled`, `saved`, des
  imports) : du code mort sous Windows, que clippy `-D warnings` refuse.
  Elles passent sous `#[cfg(all(test, unix))]`. Rien ne change sous Linux.

### Les dépendances C, et pourquoi macOS se vérifie sans se lier

- **ring** (TLS de `reqwest`) compile du C. Sans le SDK d'Apple, il manque
  `TargetConditionals.h`, `assert.h` et `string.h`. `just check-cross`
  compile ce C avec clang en mode autonome et trois en-têtes de
  remplacement (`scripts/cross/macos-sans-sdk/`). Les objets produits ne
  sont jamais liés : ils ne servent qu'à laisser `cargo check` arriver au
  Rust. Sur un vrai Mac, Xcode fournit ces en-têtes et rien de tout ça ne
  sert.
- **blake3** compile ses versions SIMD en C. Pour le check, la variable
  `CARGO_FEATURE_PURE=1` lui fait prendre sa version en Rust seul. Sur un
  vrai Mac, le C se compile normalement.
- **whisper.cpp** (feature `whisper`, hors du défaut) : CMake et libclang au
  build. Sous Windows gnu, le C++ se compile, mais le lien de
  `whisper-rs-sys` 0.15 échoue : `could not find native static library
  ggml`. CMake, sous mingw, écrit `ggml.a`, `ggml-base.a` et `ggml-cpu.a`
  sans le préfixe `lib`, alors que rustc cherche `libggml.a` pour
  `-l static=ggml` (seul `libwhisper.a` porte le préfixe). Le script de
  build de `whisper-rs-sys` demande en plus `dylib=stdc++` : le binaire
  aurait besoin de `libstdc++-6.dll` à côté de lui. Rien n'est contourné
  ici ; à revoir avec une version de `whisper-rs-sys` qui gère mingw, ou en
  `msvc`, où la bibliothèque s'appelle `ggml.lib` comme rustc l'attend. Pas
  vérifié pour macOS, où il faut le SDK.
- Le lien d'un binaire macOS exige `ld64` et les bibliothèques du SDK
  (`libSystem`, AppKit pour la fenêtre) : impossible sans Xcode, et le SDK
  ne se redistribue pas.

## Windows : gnu et msvc

`release.yml` construit `x86_64-pc-windows-msvc` et
`aarch64-pc-windows-msvc`. La vérification ci-dessus porte sur `gnu`, la
seule cible Windows qui se croise depuis Linux avec des paquets libres. Ce
qui diffère :

- **Le code Rust est le même** : aucun `cfg(target_env)` dans Svarog, les
  `cfg(windows)` valent pour les deux. Ce qui compile en `gnu` compile en
  `msvc`, aux dépendances C près.
- **L'éditeur de liens** : `link.exe` et le SDK Windows de Visual Studio
  pour `msvc`, `x86_64-w64-mingw32-gcc` pour `gnu`. `cargo-xwin` sait
  télécharger le SDK et la CRT de Microsoft pour lier `msvc` depuis Linux,
  sous la licence de Microsoft ; ce n'est pas fait ici.
- **La bibliothèque C** : `msvcrt.dll` en `gnu`, l'UCRT et
  `vcruntime140.dll` en `msvc`. Sans `-C target-feature=+crt-static`, un
  binaire `msvc` demande le redistribuable Visual C++ sur un poste qui ne
  l'a pas.
- **Le C des dépendances** : `cc` appelle `cl.exe` en `msvc`. ring exige
  en plus clang (LLVM) pour `aarch64-pc-windows-msvc`. whisper.cpp passe
  par le générateur Visual Studio de CMake.
- **Les symboles de débogage** : PDB à part en `msvc`, DWARF en `gnu`.

## Ce qui n'est pas vérifié, et ce qu'on sait déjà du comportement

Compiler ne prouve pas que ça marche. À la lecture du code, hors Linux :

- **Le sélecteur de fichiers** (`crates/review/src/picker.rs`) lance
  `zenity`. Sous Windows et macOS, « Parcourir… », « Importer… » et
  « Enregistrer l'image… » ne font rien : il reste à taper le chemin ou à
  glisser le fichier.
- **Le trousseau** (`crates/review/src/provider/secret_tool.rs`) passe par
  `secret-tool`. Hors Linux il est absent et le dit : aucune clé de
  fournisseur ne se garde.
- **Les polices** : le registre sous Windows (Segoe UI), `fc-list` ailleurs.
  Un macOS sans fontconfig (celui de Homebrew) ne trouve aucune police, et
  `svarog-review` refuse de démarrer (`SystemFont::detect`). Le rendu des
  titres par ffmpeg dépend aussi de `fc-list` sur macOS.
- **La lecture du son** passe par `ffplay` : il doit être dans le `PATH`,
  avec `ffmpeg` et `ffprobe`.
- **`svarog-review.exe`** est un programme console : une fenêtre de
  terminal s'ouvre à côté de la fenêtre de montage quand on le lance d'un
  double clic.
- **L'intégration au bureau** (`svarog://`, `.svarog`, menu des
  applications) n'existe que pour Linux (`packaging/linux`,
  `scripts/install-linux.sh`).
- **`release.yml`** ne construit ni la fenêtre (`svarog-review`, sous la
  feature `review`) ni la transcription (`whisper`) : ses archives
  Windows et macOS n'auraient que `svarog` et `svarog-mcp`.
- **Les tests** n'ont tourné que sous Linux. Ceux qui portent un
  `cfg(windows)` (chemins `C:\`, verrou par mode de partage, `explorer.exe`,
  `seek_read`) n'ont jamais tourné.

## Finir la vérification sur une vraie machine

Sur Windows (10 ou 11, x86_64) :

1. Installer Rust (rustup, toolchain épinglée par `rust-toolchain.toml`),
   Visual Studio Build Tools (charge « Développement Desktop en C++ »),
   Git pour Windows (son `bash` sert à `just`), `just`, `cargo-nextest`.
2. Installer ffmpeg complet (avec `ffplay` et `ffprobe`) dans le `PATH`.
3. `pwsh scripts/fixtures.ps1`, puis :
   ```
   cargo clippy --workspace --all-targets --features svarog-review-app/review -- -D warnings
   $env:SVAROG_REQUIRE_FFMPEG=1; cargo nextest run --workspace --features svarog-review-app/review --no-fail-fast
   cargo build --release -p svarog -p svarog-mcp-server -p svarog-review-app --features svarog-review-app/review
   ```
4. Lancer `target\release\svarog-mcp.exe --help`, puis la fenêtre, ouvrir un
   projet, lire, exporter ; noter ce que les points de la liste plus haut
   donnent vraiment.
5. Pour `whisper` : installer CMake et LLVM (libclang), puis
   `cargo build --release -p svarog-mcp-server --features whisper`.

Sur macOS (Apple Silicon, et Intel si possible) :

1. Xcode ou ses outils en ligne de commande (`xcode-select --install`),
   rustup, `brew install ffmpeg just cargo-nextest fontconfig`.
2. `scripts/fixtures.sh`, puis les mêmes commandes qu'au point 3 de Windows
   (`SVAROG_REQUIRE_FFMPEG=1 cargo nextest run …`).
3. Lancer `target/release/svarog-mcp --help`, puis la fenêtre ; vérifier
   d'abord qu'elle trouve une police, ensuite la lecture et l'export.
4. Un binaire non signé est bloqué par Gatekeeper : `xattr -d
   com.apple.quarantine` sur une archive téléchargée, en attendant une
   signature.

Chaque écart trouvé devient un ticket `SV-NNN`.
