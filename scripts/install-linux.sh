#!/usr/bin/env bash
# Pose Svarog dans le menu des applications, sans droits d'administrateur
# (SV-368) : la fenêtre et son serveur côte à côte, où la fenêtre trouve
# son serveur sans variable ; la commande `svarog` ; un `.svarog` et le
# lien `svarog://ouvrir` du site ouvrent la fenêtre.
#
# Relancée, elle remplace les binaires même pendant que Svarog tourne :
# chaque fichier est copié à côté puis renommé, ce que Linux permet sur un
# programme ouvert, là où une copie par-dessus échouerait.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$HOME/.local/opt/svarog"
bin="$HOME/.local/bin"
release="${CARGO_TARGET_DIR:-$root/target}/release"

cd "$root"
# Le serveur transcrit (SV-451) : whisper.cpp se compile avec CMake et
# libclang.
cargo build --release -p svarog-review-app -p svarog-mcp-server \
    --features svarog-review-app/review,svarog-mcp-server/whisper

mkdir -p "$app" "$bin" "$data/applications" "$data/mime/packages" \
    "$data/icons/hicolor/scalable/apps"
for program in svarog-review svarog-mcp; do
    cp "$release/$program" "$app/.$program.new"
    mv -f "$app/.$program.new" "$app/$program"
done
ln -sfn "$app/svarog-review" "$bin/svarog"

# Un chemin absolu : le menu ne lit pas toujours le PATH de l'utilisateur.
sed "s|@EXEC@|$app/svarog-review|" packaging/linux/svarog.desktop \
    > "$data/applications/svarog.desktop"
cp packaging/linux/svarog-mime.xml "$data/mime/packages/svarog.xml"
cp packaging/linux/svarog.svg "$data/icons/hicolor/scalable/apps/svarog.svg"

# Absents sur un bureau minimal : le menu s'en passe, seule l'association
# des fichiers attend la prochaine session.
command -v update-mime-database >/dev/null && update-mime-database "$data/mime"
command -v update-desktop-database >/dev/null \
    && update-desktop-database "$data/applications"
command -v gtk-update-icon-cache >/dev/null \
    && gtk-update-icon-cache -q -t "$data/icons/hicolor" || true
if command -v xdg-mime >/dev/null; then
    xdg-mime default svarog.desktop application/x-svarog x-scheme-handler/svarog
fi

echo "Svarog installé : $app (commande « svarog », menu des applications)"
