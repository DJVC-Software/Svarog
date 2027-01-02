"""Les épreuves du paquet, sans Svarog ni réseau : `python3 -B -m unittest`.

La vidéo est générée par `ffmpeg -f lavfi` dans un dossier temporaire :
une mire de 64 × 64 qui traverse un fond uni. Les épreuves qui demandent
OpenCV ne sont pas jouées sans lui, et le disent.
"""

import math
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from fractions import Fraction
from unittest import mock

import attach
import detect
import main
import smooth

try:
    import cv2
except ImportError:
    cv2 = None

SIZE = (640, 360)
SECONDS = 4
RATE = 24


def square_at(t):
    """Le centre de la mire à l'instant `t`, en pixels : elle va de gauche
    à droite et ondule."""
    return (60 + 120 * t + 32, 80 + 40 * math.sin(2 * t) + 32)


def filmed(folder):
    """La mire qui se déplace, 4 s à 24 i/s."""
    path = os.path.join(folder, "carre.mp4")
    moving = "[0][1]overlay=x='60+120*t':y='80+40*sin(2*t)':shortest=1,format=yuv420p"
    subprocess.run(
        [shutil.which("ffmpeg") or "ffmpeg", "-v", "error", "-y",
         "-f", "lavfi", "-i", f"color=c=0x404850:s={SIZE[0]}x{SIZE[1]}:r={RATE}:d={SECONDS}",
         "-f", "lavfi", "-i", f"testsrc=s=64x64:r={RATE}:d={SECONDS}",
         "-filter_complex", moving, "-c:v", "libx264", path],
        check=True,
    )
    return path


CLIP = {"id": "1", "media_id": "1", "position": "0/1", "duration": f"{SECONDS}/1",
        "speed": "1/1", "source": {"start": "0/1", "end": f"{SECONDS}/1"}}


@unittest.skipIf(cv2 is None, "OpenCV absent (pip install --user opencv-python-headless)")
class Tracking(unittest.TestCase):
    def test_a_moving_square_is_kept_within_two_percent(self):
        start = (60 / SIZE[0] * 100, 80 / SIZE[1] * 100, 64 / SIZE[0] * 100, 64 / SIZE[1] * 100)
        asked = {"subject": "objet", "box": start, "zoom": 100, "smoothing": 0.2}
        with tempfile.TemporaryDirectory() as folder:
            document, seen = main.tracked(cv2, filmed(folder), CLIP, asked)
        self.assertGreater(seen, 0.95)
        worst = 0.0
        for frame in document["frames"]:
            box = frame["boxes"][0]
            x, y = square_at(frame["f"] / RATE)
            worst = max(worst, abs(box["x"] + box["w"] / 2 - 100 * x / SIZE[0]),
                        abs(box["y"] + box["h"] / 2 - 100 * y / SIZE[1]))
        print(f"\nécart le plus grand : {worst:.2f} % de l'image", file=sys.stderr)
        self.assertLess(worst, 2.0)

    def test_the_document_is_within_the_picture_and_counts_from_the_file(self):
        x, y = square_at(1)
        start = (100 * (x - 32) / SIZE[0], 100 * (y - 32) / SIZE[1], 10.0, 17.8)
        asked = {"subject": "objet", "box": start, "zoom": 100, "smoothing": 0.2}
        clip = dict(CLIP, source={"start": "1/1", "end": "3/1"})
        with tempfile.TemporaryDirectory() as folder:
            document, _ = main.tracked(cv2, filmed(folder), clip, asked)
        ranks = [frame["f"] for frame in document["frames"]]
        self.assertEqual((ranks[0], ranks[-1]), (RATE, 3 * RATE - 1))
        self.assertEqual(document["fps"], RATE)
        for frame in document["frames"]:
            box = frame["boxes"][0]
            self.assertTrue(0 <= box["x"] and box["x"] + box["w"] <= 100)
            self.assertTrue(0 <= box["y"] and box["y"] + box["h"] <= 100)

    def test_a_video_without_a_face_gives_no_subject(self):
        asked = {"subject": "visage", "box": None, "zoom": 100, "smoothing": 0.2}
        with tempfile.TemporaryDirectory() as folder:
            document, seen = main.tracked(cv2, filmed(folder), CLIP, asked)
        self.assertEqual((document["frames"], seen), ([], 0))


class Missing(unittest.TestCase):
    def test_without_opencv_the_message_says_how_to_install_it(self):
        with mock.patch.dict(sys.modules, {"cv2": None}):
            with self.assertRaises(detect.Missing) as said:
                detect.load_cv2()
        self.assertIn("pip install --user opencv-python-headless", str(said.exception))


def face(x, y, size=10.0, score=0.9):
    return (x, y, size, size, score)


class Chaining(unittest.TestCase):
    def test_a_second_face_elsewhere_does_not_take_the_subject(self):
        seen = {rank: [face(20 + rank * 0.2, 30)] for rank in range(48)}
        for rank in range(10, 48):
            seen[rank] = [face(70, 30, 14)] + seen[rank]
        chain = smooth.chained(seen, RATE)
        self.assertTrue(all(abs(chain[rank][0] - (20 + rank * 0.2)) < 1e-9 for rank in range(48)))

    def test_when_the_subject_leaves_the_other_face_is_not_taken_at_once(self):
        seen = {rank: [face(20, 30), face(70, 30)] for rank in range(10)}
        seen.update({rank: [face(70, 30)] for rank in range(10, 20)})
        chain = smooth.chained(seen, RATE)
        self.assertEqual(chain[5][0], 20)
        self.assertTrue(all(chain[rank] is None for rank in range(10, 20)))

    def test_the_first_face_is_the_one_near_the_given_box(self):
        seen = {0: [face(20, 30, 20), face(70, 30)]}
        self.assertEqual(smooth.chained(seen, RATE, (68, 28, 12, 12))[0][0], 70)
        self.assertEqual(smooth.chained(seen, RATE)[0][0], 20)


class Smoothing(unittest.TestCase):
    def test_jitter_is_smoothed_and_a_steady_move_keeps_its_place(self):
        boxes = {rank: (10 + rank * 0.5 + (0.8 if rank % 2 else -0.8), 40, 10, 10)
                 for rank in range(96)}
        out = smooth.smoothed(boxes, RATE, 0.2)
        for rank in range(20, 76):
            self.assertLess(abs(out[rank][0] - (10 + rank * 0.5)), 0.1)

    def test_a_short_gap_is_filled_and_a_long_one_stays_empty(self):
        boxes = {rank: (10.0, 10, 5, 5) for rank in range(60)}
        for rank in list(range(5, 9)) + list(range(20, 50)):
            boxes[rank] = None
        out = smooth.filled(boxes, RATE)
        self.assertTrue(all(out[rank] for rank in range(5, 9)))
        self.assertTrue(all(out[rank] is None for rank in range(20, 50)))

    def test_a_box_over_the_edge_is_cut_to_the_picture(self):
        box = smooth.bounded((95.0, -2.0, 10.0, 10.0))
        self.assertEqual((box["x"], box["y"], box["w"], box["h"]), (95.0, 0.0, 5.0, 8.0))


class Attaching(unittest.TestCase):
    def shot(self):
        clip = dict(CLIP, position="2/1")
        return {"clip": clip, "frame": (1920, 1080), "media": (640, 360), "rate": Fraction(24)}

    def test_the_overlay_center_goes_onto_the_subject(self):
        track = {"fps": 24, "frames": [
            {"f": f, "boxes": [{"x": 70, "y": 20, "w": 10, "h": 10}]} for f in range(96)]}
        overlay = {"id": "2", "position": "3/1", "duration": "1/1"}
        members = attach.attached(self.shot(), overlay, track)
        self.assertEqual(members["x"]["keys"][0]["value"], round(0.25 * 1920))
        self.assertEqual(members["y"]["keys"][0]["value"], round(-0.25 * 1080))
        self.assertEqual(len(members["x"]["keys"]), 2)

    def test_the_overlay_keeps_its_fixed_offset_and_follows_the_subject_in_time(self):
        track = {"fps": 24, "frames": [
            {"f": f, "boxes": [{"x": f * 0.5, "y": 45, "w": 10, "h": 10}]} for f in range(96)]}
        overlay = {"id": "2", "position": "3/1", "duration": "1/1",
                   "transform": {"x": 0, "y": -200}}
        members = attach.attached(self.shot(), overlay, track)
        first, last = members["x"]["keys"][0], members["x"]["keys"][-1]
        # La timeline à 3 s montre la seconde 1 de la source, image 24.
        self.assertEqual(first["value"], round((24 * 0.5 + 5 - 50) / 100 * 1920))
        self.assertEqual((last["at"], last["value"]), ("1/1", round((48 * 0.5 + 5 - 50) / 100 * 1920)))
        self.assertEqual(members["y"]["keys"][0]["value"], -200)


class Box(unittest.TestCase):
    def test_a_box_is_read_with_commas_or_spaces(self):
        self.assertEqual(main.parsed_box("40, 30, 20, 20"), (40, 30, 20, 20))
        self.assertEqual(main.parsed_box("40,5; 30 20 20"), (40.5, 30, 20, 20))
        self.assertIsNone(main.parsed_box(" "))

    def test_a_box_outside_the_picture_is_refused(self):
        with self.assertRaisesRegex(RuntimeError, "illisible"):
            main.parsed_box("90, 30, 20, 20")


if __name__ == "__main__":
    unittest.main()
