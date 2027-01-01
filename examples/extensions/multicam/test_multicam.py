"""Les épreuves du paquet, sans Svarog ni réseau : `python3 -B -m unittest`.

Les prises sont générées par `ffmpeg -f lavfi` dans un dossier temporaire :
un même bruit rose, la seconde caméra partie 1,3 s après la première.
"""

import os
import subprocess
import tempfile
import unittest
from fractions import Fraction
from unittest import mock

import plan
import sync

# Une image à 24 i/s : la précision que le ticket demande.
FRAME = 1 / 24


def lavfi(folder: str) -> tuple[str, str]:
    """Deux prises d'une même scène de 10 s, la seconde commencée 1,3 s
    après la première."""
    ffmpeg = sync.ffmpeg()
    scene = os.path.join(folder, "scene.wav")
    noise = "anoisesrc=d=10:c=pink:seed=11:a=0.5"
    subprocess.run([ffmpeg, "-v", "error", "-y", "-f", "lavfi", "-i", noise, scene], check=True)
    takes = []
    for name, start in (("a.mp4", 0.0), ("b.mp4", 1.3)):
        path = os.path.join(folder, name)
        subprocess.run(
            [ffmpeg, "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=24",
             "-ss", str(start), "-i", scene, "-map", "0:v", "-map", "1:a", "-t", "7",
             "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", path],
            check=True,
        )
        takes.append(path)
    return takes[0], takes[1]


class Synchronizing(unittest.TestCase):
    def test_a_take_started_later_is_found_within_one_frame(self):
        with tempfile.TemporaryDirectory() as folder:
            first, second = lavfi(folder)
            offsets = sync.aligned([first, second], 300)
            swapped = sync.aligned([second, first], 300)
        self.assertEqual(offsets[0], 0.0)
        self.assertLessEqual(abs(offsets[1] - 1.3), FRAME)
        self.assertLessEqual(abs(swapped[1] + 1.3), FRAME)

    def test_takes_without_a_common_sound_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            paths = []
            for seed in (1, 2):
                path = os.path.join(folder, f"{seed}.wav")
                source = f"anoisesrc=d=4:c=white:seed={seed}"
                subprocess.run([sync.ffmpeg(), "-v", "error", "-f", "lavfi", "-i", source, path],
                               check=True)
                paths.append(path)
            with self.assertRaisesRegex(sync.Unsynced, "aucun son commun"):
                sync.aligned(paths, 300)

    def test_a_missing_ffmpeg_or_numpy_is_said_clearly(self):
        with mock.patch.dict(os.environ, {"PATH": "", "SVAROG_FFMPEG_DIR": "/nulle-part"}):
            said = sync.lacking()
        self.assertEqual(said, ["ffmpeg introuvable : ni dans SVAROG_FFMPEG_DIR, ni dans le PATH"])
        with mock.patch.dict("sys.modules", {"numpy": None}):
            self.assertIn("pip install --user numpy", " ".join(sync.lacking()))


def view(program: list[tuple[str, str, str]]) -> dict:
    """Deux angles de 8 s, le second posé à 31/24, et « Montage » fait des
    clips `program` : (position, durée, média)."""
    tracks = [
        {"track_id": "4", "name": "Angle 1", "kind": "video"},
        {"track_id": "6", "name": "Angle 2", "kind": "video"},
        {"track_id": "10", "name": "Montage", "kind": "video"},
    ]
    clips = [
        {"id": "5", "track_id": "4", "media_id": "1", "position": "0/1", "duration": "8/1",
         "source": {"start": "0/1"}},
        {"id": "7", "track_id": "6", "media_id": "2", "position": "31/24", "duration": "8/1",
         "source": {"start": "1/2"}},
    ]
    for rank, (position, duration, media) in enumerate(program):
        clips.append({"id": f"p{rank}", "track_id": "10", "media_id": media,
                      "position": position, "duration": duration, "source": {"start": "0/1"}})
    return {"tracks": tracks, "clips": clips}


class Cutting(unittest.TestCase):
    def test_a_cut_plays_the_angle_from_the_same_moment_of_the_scene(self):
        op = plan.cut_op(view([("0/1", "8/1", "1")]), 2, Fraction(3))
        # 3 s de timeline, l'angle posé à 31/24 et lu depuis 1/2 : 3 − 31/24 + 1/2.
        self.assertEqual(op["source"]["start"], "53/24")
        self.assertEqual((op["at"], op["source"]["duration"]), ("3/1", "5/1"))
        self.assertEqual((op["track"], op["volume"]), ("Montage", 0))

    def test_a_cut_stops_at_the_end_of_the_shot_it_replaces(self):
        op = plan.cut_op(view([("0/1", "4/1", "1"), ("4/1", "4/1", "1")]), 2, Fraction(3))
        self.assertEqual(op["source"]["duration"], "1/1")

    def test_an_angle_outside_the_playhead_or_already_on_air_is_refused(self):
        shown = view([("0/1", "8/1", "1")])
        with self.assertRaisesRegex(plan.Refusal, "ne couvre pas"):
            plan.cut_op(shown, 2, Fraction(1))
        with self.assertRaisesRegex(plan.Refusal, "déjà à l'antenne"):
            plan.cut_op(shown, 1, Fraction(1))
        self.assertEqual(plan.on_air(shown, Fraction(1)), 1)


class Laying(unittest.TestCase):
    def test_takes_are_laid_aligned_under_the_program_track(self):
        takes = [plan.Take("1", "a.mp4", True), plan.Take("2", "b.mp4", True),
                 plan.Take("3", "micro.wav", False)]
        ops = plan.sync_ops(takes, [0.0, 1.3, -0.6], ["9"])
        laid = {op["track"]: op["at"] for op in ops if op["op"] == "overwrite"}
        # La prise la plus précoce, le micro, part de zéro.
        self.assertEqual(laid, {"Angle 1": "3/5", "Angle 2": "19/10", "Micro 1": "0/1",
                                "Montage": "3/5"})
        self.assertEqual(ops[0], {"op": "lift_clips", "clip_ids": ["9"]})
        self.assertEqual(ops[-2], {"op": "add_track", "kind": "video", "name": "Montage"})
        muted = [op["track"] for op in ops if op.get("muted")]
        self.assertEqual(muted, ["Angle 1", "Angle 2"])

    def test_without_a_micro_the_first_angle_is_the_sound(self):
        takes = [plan.Take("1", "a.mp4", True), plan.Take("2", "b.mp4", True)]
        ops = plan.sync_ops(takes, [0.0, 1.3], [])
        self.assertEqual(ops[-1]["track"], "Son")
        self.assertEqual(ops[-1]["source"], {"media_id": "1"})

    def test_takes_without_a_camera_are_refused(self):
        takes = [plan.Take("1", "a.wav", False), plan.Take("2", "b.wav", False)]
        with self.assertRaisesRegex(plan.Refusal, "aucune caméra"):
            plan.sync_ops(takes, [0.0, 1.0], [])


if __name__ == "__main__":
    unittest.main()
