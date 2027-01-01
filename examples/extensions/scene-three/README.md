# Scène three.js, l'exemple navigateur des médias générés

Une extension qui fournit un **générateur de médias** (SV-515, ADR 0021,
point 4) : une page web three.js rendue image par image par un Chromium
sans fenêtre, et réglable depuis Svarog comme n'importe quelle recette.

La page vient, au choix :

- d'un **fichier `.html`** choisi dans le paramètre « Page web » ; son
  dossier est servi à la page (ses scripts, ses modèles, ses textures) ;
- sans fichier, de la **démonstration** (`demo.html`, `demo.js`) : un objet
  qui tourne au-dessus d'un texte en relief.

## Les réglages

| Groupe | Réglages | Ce qu'ils touchent |
|---|---|---|
| Page | page web | la page à rendre ; sans fichier, la démonstration |
| Objet | forme, couleur, vitesse de rotation | nœud, cube, sphère, tore ou gemme ; la vitesse en degrés par seconde, négative pour l'autre sens |
| Texte | texte, couleur | le texte en relief, dans la police sans empattement du poste ; vide, pas de texte |
| Fond | couleur, transparent | la couleur du fond quand il n'est pas transparent |

La taille, la cadence et la durée sont celles de la recette. Le texte en
relief n'a pas de fichier de police : la police du poste le dessine sur
un canevas, ses contours en sont tirés et three.js les extrude. Tout
alphabet que la police sait écrire passe, mais deux postes aux polices
différentes ne rendent pas tout à fait le même texte.

## Ce qu'il faut

- Python 3.9 ou plus récent, pour le lanceur `main.py` ; rien à installer
  avec `pip` : la bibliothèque standard suffit ;
- **Chromium** (ou Google Chrome, ou le `chrome-headless-shell` de
  Playwright). Il est cherché :
  1. dans la variable d'environnement `SVAROG_CHROMIUM`, si elle est
     posée : le chemin de son programme ;
  2. dans le `PATH` : `chrome-headless-shell`, `chromium`,
     `chromium-browser`, `google-chrome`, `chrome` ;
  3. là où Playwright le télécharge (`~/.cache/ms-playwright` sous Linux,
     `~/Library/Caches/ms-playwright` sous macOS), puis là où Chromium et
     Chrome s'installent sous macOS.

  Introuvable, une génération échoue en le disant : « Chromium
  introuvable : installer Chromium ou Google Chrome, ou « python3 -m
  playwright install chromium-headless-shell », ou donner le chemin de son
  programme dans la variable SVAROG_CHROMIUM ».

- **Un bac à sable qui démarre.** Chromium isole ses pages dans des
  espaces de noms d'utilisateurs. Ubuntu 23.10 et après les refusent, par
  AppArmor, à un programme qui n'a pas son profil : c'est le cas du
  Chromium de Playwright ou d'une archive, pas de Google Chrome installé
  en paquet ni du Chromium en snap. Chromium s'arrête alors au démarrage
  (« No usable sandbox »), et la génération échoue en le disant : « le
  bac à sable de Chromium ne démarre pas sur ce système … ». Le lanceur
  ne le coupe jamais de lui-même. Deux recours : un Chromium que le
  système autorise (le plus sûr), ou la variable
  `SVAROG_CHROMIUM_NO_SANDBOX=1`, qui lance le navigateur avec
  `--no-sandbox` ; le journal de l'extension le note à chaque génération,
  et la section sur l'isolement dit ce qu'on y perd.
- Ni Node ni Playwright : le lanceur parle lui-même au navigateur.
- **three.js est livré** : `three.core.min.js` et `three.module.min.js`,
  ceux du paquet npm `three` 0.185.0, copiés tels quels, sous licence MIT
  (`three-LICENSE.txt`, et `NOTICE-TIERS.md` du dépôt). C'est la dernière
  version publiée avec ses fichiers réduits. Sommes SHA-256 :

  ```
  0e9dd2793e01d0d9eb4f2ab00b4ffcdd4488275ebebee5c31fa8d347bc29f0bf  three.core.min.js
  86bcee248b64f44bcfc23c331ae74619061957d59cab040171dcb6fb5900beb6  three.module.min.js
  ```

Firefox n'est pas pris en charge : il ne parle plus le protocole DevTools
et n'accepte pas de tubes, seulement un port WebDriver BiDi. Windows non
plus pour l'instant : le lanceur passe ses tubes au navigateur par les
descripteurs 3 et 4, ce que Windows ne connaît pas ; une génération y
échoue en le disant.

## Comment il rend

`main.py` lit la demande, trouve le navigateur et le lance avec un tableau
d'arguments, sans shell :

```
chrome-headless-shell --headless --remote-debugging-pipe --user-data-dir=<dossier jetable>
  --window-size=L,H --use-angle=swiftshader --enable-unsafe-swiftshader … about:blank
```

- **Le protocole DevTools passe par deux tubes** (`--remote-debugging-pipe`) :
  aucun port n'est ouvert, aucun autre programme du poste ne peut piloter
  ce navigateur pendant la génération.
- **SwiftShader** rend WebGL sur le processeur : la même recette donne les
  mêmes octets d'une génération à l'autre, avec ou sans carte graphique.
- **L'horloge ne court jamais d'elle-même.** Pour l'image `n` (comptée
  depuis 0), le lanceur appelle `window.svarogFrame(t, n)` avec
  `t = n × den / num` secondes, attend sa fin (une promesse est attendue),
  puis capture la page. Une image lente reste juste ; seule la génération
  dure plus longtemps.
- La progression suit chaque image capturée : une ligne `{"progress": …}`.
- **Annuler arrête le navigateur.** Svarog arrête une génération en tuant
  `main.py` ; sous Linux, le noyau tue le navigateur avec lui
  (`PR_SET_PDEATHSIG`), et partout ailleurs le navigateur s'arrête de
  lui-même quand ses tubes DevTools se ferment, ce que fait la mort du
  lanceur.

## Écrire sa page

La page reçoit, avant tout script, `window.svarog` :

```js
{ values: { /* les valeurs de la recette */ }, width: 1920, height: 1080,
  frames: 120, fps: [30, 1], transparent: true }
```

Elle définit `window.svarogFrame(t, index)`, qui dessine l'instant `t`
(en secondes) et peut rendre une promesse. Si elle doit d'abord charger
quelque chose (un modèle, une texture), elle pose `window.svarogReady`, une
promesse que le lanceur attend avant la première image.

```html
<!doctype html>
<html><head><style>body { margin: 0; background: transparent; }</style></head>
<body><script type="module">
import * as THREE from "three";
const { width, height } = window.svarog;
const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true });
renderer.setSize(width, height);
document.body.appendChild(renderer.domElement);
const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(40, width / height, 0.1, 50);
camera.position.z = 4;
const cube = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshNormalMaterial());
scene.add(cube);
window.svarogFrame = (t) => { cube.rotation.y = t; renderer.render(scene, camera); };
</script></body></html>
```

- `import … from "three"` marche tel quel : le lanceur ajoute à la page
  une table d'import vers le three.js livré. Les modules d'appoint de
  three.js (`three/addons/…`) ne sont pas livrés : copiez ceux qu'il vous
  faut dans le dossier de votre page.
- Dessinez à partir de `t`, jamais de `Date.now()`, de
  `performance.now()` ni de `requestAnimationFrame` : ce temps-là court
  pendant la génération et ne dit rien de l'image demandée.
- La page est servie à `http://scene.localhost/`, son dossier à la racine.
  Un chemin qui sort du dossier (`../`, un lien) répond 404.

La clé du cache hache le fichier `.html` choisi, pas les scripts ni les
modèles qu'il charge : changez la recette, ou la version, pour regénérer
après les avoir changés.

## Une page exécute du JavaScript : ce que l'isolement protège

Une page choisie est du code : elle s'exécute dans le navigateur avec ce
que le navigateur peut faire. L'extension borne ce qu'il peut faire.

**Ce qui est protégé :**

- **Le réseau.** Chaque requête de la page est interceptée par le lanceur
  avant le réseau : celles de `http://scene.localhost/` sont servies
  depuis le disque, toutes les autres sont refusées et notées dans le
  journal. Sous Linux, le navigateur tourne de plus dans un espace de noms
  réseau vide (`unshare`), sans autre interface que sa boucle locale : ni
  WebSocket, ni WebRTC, ni adresse IP en dur ne sortent, même ce que
  l'interception ne voit pas. Si le système refuse cet espace de noms, le
  journal le dit, et ce sont les options du navigateur qui coupent le reste
  (résolveur qui ne trouve rien, mandataire vers un port fermé, WebRTC
  sans UDP direct).
- **Vos fichiers.** La page ne voit que le dossier de sa page et les
  fichiers de three.js ; elle n'est pas chargée en `file://`.
- **Votre profil.** Le navigateur part d'un profil neuf, dans un dossier
  temporaire effacé à la fin : ni vos cookies, ni vos mots de passe, ni vos
  extensions de navigateur, et rien ne reste d'une génération à la suivante.
- **Le poste.** Le bac à sable de Chromium reste actif, sauf si
  `SVAROG_CHROMIUM_NO_SANDBOX=1` est posée (voir plus bas).

**Ce qui ne l'est pas :**

- Une page peut lire tout le dossier où elle se trouve : ne posez pas une
  page à côté de fichiers qu'elle ne doit pas voir.
- Une page peut consommer du processeur et de la mémoire jusqu'à la borne
  de trente minutes de Svarog, ou boucler sans fin : la génération échoue
  alors, à la borne.
- Une faille du navigateur reste une faille : gardez Chromium à jour.
  Ailleurs que sous Linux, l'isolement du réseau ne tient qu'aux options
  du navigateur.
- Le lanceur `main.py` lui-même tourne avec vos droits, comme toute
  extension activée (ADR 0019).
- **Sans bac à sable** (`SVAROG_CHROMIUM_NO_SANDBOX=1`), le moteur qui
  exécute la page tourne lui aussi avec vos droits : une page piégée qui
  exploite une faille du moteur JavaScript ou de WebGL lit et écrit vos
  fichiers, au lieu de rester enfermée. Le réseau reste coupé comme
  ci-dessus, mais souvent par les seules options du navigateur, puisque
  le système qui refuse le bac à sable refuse aussi l'espace de noms
  réseau. Ne posez cette variable que pour des pages que vous avez
  écrites ou relues.

## Brancher

1. Réglages › Extensions › Exemples : installez « Scène three.js », ou
   copiez ce dossier dans le dossier `extensions/` des données de Svarog.
2. Cochez-la.
3. Un agent pose une recette par `media_import` :

   ```json
   {"recipe": {"extension": "scene-three", "generator": "page",
               "values": {"text": "Épisode 3", "shape": "tore"}, "duration": "3"},
    "track": "Titres"}
   ```

## L'essayer sans Svarog

```sh
mkdir -p /tmp/three
echo '{"svarog_generator": 1, "generator": "page", "output_dir": "/tmp/three",
  "frame_rate": "30/1", "frames": 30, "width": 640, "height": 360,
  "values": {"page": null, "shape": "nœud", "shape_color": "#e4572eff",
  "rotation": 90, "text": "SVAROG", "text_color": "#f2efe6ff",
  "background": "#14181fff", "transparent": true}}' | python3 main.py
```

Les images sont `/tmp/three/00001.png` à `00030.png`. Les épreuves du dépôt
sont dans `crates/review/src/extension/generator/tests/three*.rs`.
