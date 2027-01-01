"""Mener la page image par image : lui donner l'instant, puis capturer.

La page ne voit jamais l'horloge du poste avancer d'elle-même : chaque
image appelle `window.svarogFrame(t, index)` avec l'instant exact de
cette image, attend qu'elle ait dessiné, puis la capture. Une image lente
à rendre reste juste ; seul le temps de la génération s'allonge.
"""

import base64
import json
import os
import sys
import time
from fractions import Fraction

# Ce que la page a pour charger ses scripts et fichiers, en secondes.
LOADING = 60
# Attendre que la page ait défini `svarogFrame`, puis `svarogReady`.
READY = """(async () => {
  for (let i = 0; i < 200 && typeof window.svarogFrame !== "function"; i++)
    await new Promise((done) => setTimeout(done, 25));
  await window.svarogReady;
  return typeof window.svarogFrame;
})()"""


class Refused(Exception):
    """La page ne suit pas le contrat, ou a levé une erreur ; dit en clair."""


def instant(index, fps):
    """L'instant de l'image `index`, comptée depuis 0, en secondes exactes."""
    num, den = fps
    return Fraction(index * den, num)


class Capture:
    """La page chargée dans le navigateur, et ce qu'elle a dit."""

    def __init__(self, session, server):
        self._session = session
        self._server = server
        self._loaded = False
        self._fault = None

    def on_event(self, method, params):
        """Les requêtes de la page servies, ses erreurs et sa console notées."""
        if method == "Fetch.requestPaused":
            self._serve(params)
        elif method == "Page.loadEventFired":
            self._loaded = True
        elif method == "Runtime.exceptionThrown":
            self._fault = _described(params.get("exceptionDetails", {}))
            print(f"page : {self._fault}", file=sys.stderr, flush=True)
        elif method == "Runtime.consoleAPICalled":
            said = " ".join(str(arg.get("value", arg.get("description", ""))) for arg in params.get("args", []))
            print(f"console : {said}", file=sys.stderr, flush=True)

    def open(self, url, settings):
        """Règle l'onglet, y pose `window.svarog`, charge la page et l'attend."""
        session = self._session
        session.call("Fetch.enable", {"patterns": [{"urlPattern": "*"}]})
        session.call("Page.enable")
        session.call("Runtime.enable")
        width, height = settings["width"], settings["height"]
        session.call(
            "Emulation.setDeviceMetricsOverride",
            {"width": width, "height": height, "deviceScaleFactor": 1, "mobile": False},
        )
        if settings["transparent"]:
            transparent = {"color": {"r": 0, "g": 0, "b": 0, "a": 0}}
            session.call("Emulation.setDefaultBackgroundColorOverride", transparent)
        given = json.dumps(settings, ensure_ascii=False)
        session.call("Page.addScriptToEvaluateOnNewDocument", {"source": f"window.svarog = {given};"})
        session.call("Page.navigate", {"url": url})
        deadline = time.monotonic() + LOADING
        while not self._loaded:
            if time.monotonic() > deadline:
                raise Refused(f"la page ne s'est pas chargée en {LOADING} s")
            session.call("Runtime.evaluate", {"expression": "0"})
        kind = self._evaluate(READY, "la page ne s'est pas préparée")
        if kind != "function":
            raise Refused(
                "la page ne définit pas window.svarogFrame(t, index)"
                + (f" ; sa dernière erreur : {self._fault}" if self._fault else "")
            )

    def frame(self, index, fps, path):
        """Rend l'image `index` à son instant, et l'écrit en PNG dans `path`."""
        at = float(instant(index, fps))
        self._evaluate(f"window.svarogFrame({at!r}, {index})", f"l'image {index + 1} a échoué")
        shot = self._session.call("Page.captureScreenshot", {"format": "png", "optimizeForSpeed": True})
        with open(path, "wb") as file:
            file.write(base64.b64decode(shot["data"]))

    def _evaluate(self, expression, failing):
        said = self._session.call(
            "Runtime.evaluate",
            {"expression": expression, "awaitPromise": True, "returnByValue": True},
        )
        if "exceptionDetails" in said:
            raise Refused(f"{failing} : {_described(said['exceptionDetails'])}")
        return said.get("result", {}).get("value")

    def _serve(self, params):
        verdict, detail = self._server.answer(params["request"]["url"])
        if verdict == "fail":
            print(f"requête refusée, {detail}", file=sys.stderr, flush=True)
            self._session.send(
                "Fetch.failRequest",
                {"requestId": params["requestId"], "errorReason": "BlockedByClient"},
            )
        else:
            self._session.send("Fetch.fulfillRequest", {"requestId": params["requestId"], **detail})


def _described(details):
    """La phrase d'une exception JavaScript : sa première ligne, sinon son texte."""
    exception = details.get("exception") or {}
    text = exception.get("description") or details.get("text") or "erreur sans message"
    return text.splitlines()[0]


def run(session, server, page, output_dir, say):
    """Charge `page` (adresse et réglages), puis rend et écrit chaque image."""
    url, settings = page
    capture = Capture(session, server)
    session.on_event = capture.on_event
    capture.open(url, settings)
    frames, fps = settings["frames"], settings["fps"]
    for index in range(frames):
        capture.frame(index, fps, os.path.join(output_dir, f"{index + 1:05}.png"))
        say(progress=round((index + 1) / frames, 4))
