# Suivi de mouvement

Le paquet qui suit le sujet d'un clip et écrit le fichier de suivi que le
cœur de Svarog sait lire (SV-545) : un visage, ou un objet dont on donne
le cadre de départ. Il s'installe depuis le catalogue (Réglages ›
Extensions › Catalogue, rayon Montage, ou
`svarog-mcp extension install suivi`).

## Ce qu'il faut

- Python 3.11 ou plus récent, et le SDK MCP officiel, version 2 :
  `pip install --user "mcp>=2"` ;
- OpenCV 4.5.4 ou plus récent : `pip install --user opencv-python-headless`.
  Avec `opencv-contrib-python` à sa place, l'objet est suivi par CSRT,
  plus juste que MIL.

Sans OpenCV, « Détecter et suivre le sujet » le dit avec cette commande, et rien n'est
écrit.

## S'en servir

Dans l'onglet Extensions, la carte **Détecter et suivre le sujet** :

1. Choisissez le clip filmé sur la timeline.
2. Choisissez l'**usage**, puis **Lancer** :
   - **recadrer** : le clip se recadre pour garder le sujet au centre
     (`transform.follow`, SV-487). Dans un projet 9:16 et une source
     16:9, c'est le recadrage vertical automatique ; « Zoom » donne de la
     marge à une source déjà verticale ;
   - **éviter** : les sous-titres incrustés et les titres qui couvrent le
     sujet sont déplacés (`timeline_inspect {avoid, fix}`, SV-486) ;
   - **accrocher** : choisissez d'abord le clip filmé, puis, Maj+clic, le
     clip qui doit le suivre (une image, un titre) ; son centre suit le
     sujet, décalé de sa position actuelle ;
   - **fichier seul** : le fichier est écrit sans rien brancher ; la carte
     Transformation le reprend par `Parcourir…`.
3. Pour un **objet**, donnez son cadre à la première image du clip,
   « x, y, l, h » en pour cent de l'image depuis le coin haut gauche. Pour
   un **visage**, le cadre est facultatif : il désigne le visage à suivre
   parmi plusieurs, sinon le plus grand est pris.

Le fichier va dans `suivi/<média>-<numéro>.json`, à côté du projet.
Chaque geste est un pas de l'historique : Ctrl+Z le défait.

## Comment il marche

| Fichier | Rôle |
|---|---|
| `main.py` | l'outil `track_subject`, et ce qu'il demande au serveur de Svarog |
| `detect.py` | la lecture des images (réduites à 640 de large), YuNet pour les visages, CSRT, KCF ou MIL pour un objet |
| `smooth.py` | un seul visage, sans saut de l'un à l'autre ; les trous de moins d'une demi-seconde comblés ; le lissage gaussien ; le fichier de SV-486 |
| `attach.py` | les temps d'un clip et les images clés du clip accroché, sur le modèle du rendu |
| `link.py` | le lien au serveur de Svarog, en MCP sur HTTP |

Un visage n'est pris que s'il prolonge le précédent (près de lui, de
taille voisine) : un autre visage qui entre dans l'image ne prend pas le
sujet. Perdu plus d'une seconde, le sujet se reprend au visage le plus
proche de là où on l'a vu.

## Le détecteur de visages

`modeles/face_detection_yunet_2023mar.onnx` est YuNet, copié à l'octet
près du dépôt `opencv/opencv_zoo` (`models/face_detection_yunet/`,
commit `48b10fa505aeb51fbd127fc60a5c660040e823b7`), 232 589 octets,
SHA-256 `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4`,
l'empreinte du pointeur Git LFS du dépôt. Il est sous **licence MIT**
(© 2020 Shiqi Yu), reprise dans `modeles/LICENSE-yunet.txt` : elle permet
de le redistribuer, y compris dans Svarog, sous GPL-3.0-or-later, tant
que la notice l'accompagne.

## Épreuves

```sh
python3 -B -m unittest
```

Sans Svarog ni réseau : la vidéo est générée par `ffmpeg -f lavfi`. Les
épreuves qui demandent OpenCV ne sont pas jouées sans lui. L'épreuve
contre le vrai serveur est `cmd/svarog-mcp/tests/review/tracking.rs`.
