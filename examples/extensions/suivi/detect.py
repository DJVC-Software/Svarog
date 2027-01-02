"""Le sujet de chaque image d'une vidéo, par OpenCV : un visage (YuNet),
ou un objet dont on donne le cadre de départ (tracker CSRT, KCF ou MIL).

Les cadres sont rendus en pour cent de l'image, `(x, y, w, h)`, coin haut
gauche, ou `None` pour une image où rien n'est vu. Le choix d'un seul
visage parmi plusieurs et le lissage sont dans `smooth.py`.
"""

import os

HERE = os.path.dirname(os.path.abspath(__file__))
MODEL = os.path.join(HERE, "modeles", "face_detection_yunet_2023mar.onnx")

# Plus large, la détection et le suivi coûtent plus sans voir mieux : un
# visage de 10 pixels reste visible à cette taille.
WIDTH_MAX = 640
# Sous ce score, YuNet prend des ombres et des motifs pour des visages.
SCORE_MIN = 0.6
# Un long clip n'est pas analysé image par image : au plus ce nombre de
# détections, les images sautées sont comblées par `smooth.py`.
DETECTIONS_MAX = 9000

INSTALL = "pip install --user opencv-python-headless"


class Missing(RuntimeError):
    """OpenCV absent, ou trop ancien : le message dit comment l'installer."""


class Unreadable(RuntimeError):
    """La vidéo ne se lit pas."""


def load_cv2():
    """`cv2`, ou `Missing` qui dit comment l'installer."""
    try:
        import cv2
    except ImportError as missing:
        raise Missing(
            f"OpenCV manque : l'installer avec « {INSTALL} », puis relancer l'extension"
        ) from missing
    if not hasattr(cv2, "FaceDetectorYN"):
        raise Missing(f"OpenCV {cv2.__version__} est trop ancien (4.5.4 au moins) : « {INSTALL} -U »")
    return cv2


def tracker(cv2):
    """Le meilleur tracker présent : CSRT et KCF viennent avec
    `opencv-contrib-python`, MIL avec `opencv-python-headless`."""
    for name in ("TrackerCSRT_create", "TrackerKCF_create", "TrackerMIL_create"):
        make = getattr(cv2, name, None) or getattr(getattr(cv2, "legacy", None), name, None)
        if make is not None:
            return make()
    raise Missing(f"aucun tracker dans OpenCV {cv2.__version__} : « {INSTALL} -U »")


class Video:
    """Les images `first` à `last` (exclue) d'une vidéo, réduites à
    `WIDTH_MAX` de large."""

    def __init__(self, cv2, path):
        self.cv2 = cv2
        self.capture = cv2.VideoCapture(path)
        if not self.capture.isOpened():
            raise Unreadable(f"OpenCV ne lit pas « {os.path.basename(path)} »")
        self.fps = self.capture.get(cv2.CAP_PROP_FPS) or 0.0
        self.width = int(self.capture.get(cv2.CAP_PROP_FRAME_WIDTH))
        self.height = int(self.capture.get(cv2.CAP_PROP_FRAME_HEIGHT))
        self.count = int(self.capture.get(cv2.CAP_PROP_FRAME_COUNT))
        if self.fps <= 0 or self.width <= 0 or self.height <= 0:
            raise Unreadable(f"« {os.path.basename(path)} » n'a pas d'image lisible")

    def frames(self, first, last):
        """`(rang, image réduite)` de `first` à `last`, exclue."""
        if first > 0:
            self.capture.set(self.cv2.CAP_PROP_POS_FRAMES, first)
        scale = min(1.0, WIDTH_MAX / self.width)
        size = (max(1, round(self.width * scale)), max(1, round(self.height * scale)))
        for rank in range(first, last):
            read, image = self.capture.read()
            if not read:
                return
            if scale < 1.0:
                image = self.cv2.resize(image, size, interpolation=self.cv2.INTER_AREA)
            yield rank, image

    def close(self):
        self.capture.release()


def percent(box, image):
    """Le cadre `box`, en pixels de `image`, en pour cent."""
    height, width = image.shape[:2]
    x, y, w, h = (float(value) for value in box[:4])
    return (100 * x / width, 100 * y / height, 100 * w / width, 100 * h / height)


def pixels(box, image):
    """Le cadre `box`, en pour cent, en pixels entiers de `image`."""
    height, width = image.shape[:2]
    x, y, w, h = box
    return (round(x * width / 100), round(y * height / 100),
            max(2, round(w * width / 100)), max(2, round(h * height / 100)))


def faces(cv2, video, first, last):
    """Pour chaque rang de `first` à `last`, la liste des visages vus
    (`(x, y, w, h, score)` en pour cent), ou `None` pour une image sautée."""
    step = max(1, -(-(last - first) // DETECTIONS_MAX))
    detector = None
    seen = {}
    for rank, image in video.frames(first, last):
        if (rank - first) % step:
            seen[rank] = None
            continue
        height, width = image.shape[:2]
        if detector is None:
            detector = cv2.FaceDetectorYN.create(MODEL, "", (width, height), SCORE_MIN)
        _, found = detector.detect(image)
        rows = [] if found is None else found
        seen[rank] = [percent(row, image) + (float(row[-1]),) for row in rows]
    return seen


def followed(cv2, video, first, last, start):
    """Pour chaque rang de `first` à `last`, le cadre de l'objet parti de
    `start` (pour cent) à la première image, ou `None` là où le tracker
    l'a perdu."""
    seen = {}
    follower = None
    for rank, image in video.frames(first, last):
        if follower is None:
            follower = tracker(cv2)
            follower.init(image, pixels(start, image))
            seen[rank] = start
            continue
        kept, box = follower.update(image)
        seen[rank] = percent(box, image) if kept else None
    return seen
