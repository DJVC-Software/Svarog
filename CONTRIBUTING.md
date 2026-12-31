# Contribuer à Svarog

Ce guide dit comment travailler. `docs/INGENIERIE.md` dit quoi et pourquoi, et
gagne en cas de contradiction.

## Installer

```bash
gh repo clone DJVC-Software/Svarog
cd Svarog
rustup show
cargo install --locked just cargo-deny cargo-nextest cargo-machete
```

`gh` est authentifié (`gh auth login`) : la PR passe par lui. Une contribution
est publiée sous la licence du dépôt, GPL-3.0 ou ultérieure (`LICENSE`). `rustup show` installe la toolchain épinglée par `rust-toolchain.toml`.
Sur Windows, `just` exécute ses recettes dans Git Bash.

ffmpeg vient du gestionnaire de paquets, comme sur les runners de la CI :

| OS | Commande |
|---|---|
| Debian, Ubuntu | `sudo apt-get install -y ffmpeg` |
| macOS | `brew install ffmpeg` |
| Windows | `winget install Gyan.FFmpeg` |

`otiostat` et `otiotool` relisent l'export OTIO (SV-116) : `pipx install
opentimelineio`, comme en CI. Sans eux sur le `PATH`, ces tests se sautent en
le disant sur stderr ; le critère d'acceptation de SV-116 n'est alors vérifié
nulle part sur ce poste.

## Vérifier

```bash
just fixtures
just check
```

`fixtures` génère les médias de test dans `target/fixtures/` ; aucun binaire
n'entre dans le dépôt. `check` enchaîne les gates de la CI — `fmt`, `lint`,
`deny`, `machete`, `test`, `doc` — et écrit chaque sortie dans
`target/ci-logs/`. Ce qui passe ici passe en CI, et inversement.

## Travailler

1. Une issue décrit le travail ; sinon, l'ouvrir avant (docs/INGENIERIE.md
   § 6.1).
2. Une branche par ticket, depuis `main`, nommée `type/SV-NNN-slug` (§ 6.2) :

   ```bash
   git fetch origin
   git switch -c feat/SV-018-contribuer origin/main
   ```

3. Coder selon § 2 et § 3 ; `just check` vert avant de pousser.
4. Commiter en français, à l'impératif, `type(portée): sujet` ; le corps dit
   pourquoi, jamais ce que fait le diff (§ 6.2).

   ```
   docs(contrib): rédiger le guide de contribution
   ```

## Ouvrir une PR

Une PR = un ticket (§ 5.2). Le titre est le sujet du commit ; le corps suit
`.github/pull_request_template.md` : `Closes #N`, ce qui change, pourquoi,
vérification (commande et sortie réelle), budget de performance touché.

```bash
git push -u origin HEAD
gh pr create --title "$(git log -1 --format=%s)" --body-file pr.md
```

`pr.md` est le gabarit rempli. Depuis l'interface GitHub, il est prérempli.

## Revue

`ci` vert obligatoire. La revue porte sur les points de § 6.3 ; une correction
de bogue arrive avec le test qui échouait avant. La fusion est un squash sur
`main`, faite par un humain (§ 5.2, § 5.3).
