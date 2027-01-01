"""Le protocole DevTools de Chromium, sur les tubes de `--remote-debugging-pipe`.

Un message est un objet JSON suivi d'un octet nul, dans chaque sens. La
bibliothèque standard suffit : ni WebSocket, ni port, ni dépendance.
"""

import json
import os
import select
import time


class Broken(Exception):
    """Le navigateur s'est tu, a fermé ses tubes, ou a refusé une commande."""


class Session:
    """Une connexion au navigateur, et la page qu'elle pilote.

    `on_event` reçoit chaque événement (méthode, paramètres) pendant
    qu'une commande attend sa réponse : c'est là que les requêtes de la
    page sont servies.
    """

    def __init__(self, commands, answers, on_event):
        self._commands = commands
        self._answers = answers
        self.on_event = on_event
        self._pending = b""
        self._next = 0
        self.page = None

    def call(self, method, params=None, timeout=60.0, page=True):
        """Envoie une commande, à la page par défaut, et rend son résultat."""
        sent = self.send(method, params, page)
        deadline = time.monotonic() + timeout
        while True:
            message = self._receive(deadline, method)
            if message.get("id") == sent:
                if "error" in message:
                    raise Broken(f"{method} refusé : {message['error'].get('message')}")
                return message.get("result", {})
            if "method" in message:
                self.on_event(message["method"], message.get("params", {}))

    def send(self, method, params=None, page=True):
        """Envoie une commande sans attendre sa réponse ; rend son numéro."""
        self._next += 1
        message = {"id": self._next, "method": method, "params": params or {}}
        if page and self.page:
            message["sessionId"] = self.page
        data = json.dumps(message).encode("utf-8") + b"\0"
        try:
            while data:
                data = data[os.write(self._commands, data) :]
        except OSError as error:
            raise Broken(f"le navigateur ne lit plus ses commandes : {error}") from error
        return self._next

    def attach(self):
        """S'attache à l'onglet que le navigateur a ouvert sur about:blank."""
        targets = self.call("Target.getTargets", page=False)["targetInfos"]
        pages = [target for target in targets if target.get("type") == "page"]
        if not pages:
            raise Broken("le navigateur n'a ouvert aucun onglet")
        attached = self.call(
            "Target.attachToTarget",
            {"targetId": pages[0]["targetId"], "flatten": True},
            page=False,
        )
        self.page = attached["sessionId"]

    def close(self, timeout=10.0):
        """Ferme le navigateur et le laisse finir d'écrire jusqu'à sa sortie."""
        self.send("Browser.close", page=False)
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            ready, _, _ = select.select([self._answers], [], [], deadline - time.monotonic())
            if ready and not os.read(self._answers, 1 << 20):
                return

    def _receive(self, deadline, method):
        while b"\0" not in self._pending:
            left = deadline - time.monotonic()
            if left <= 0:
                raise Broken(f"le navigateur ne répond plus à {method}")
            ready, _, _ = select.select([self._answers], [], [], left)
            if not ready:
                continue
            chunk = os.read(self._answers, 1 << 20)
            if not chunk:
                raise Broken(f"le navigateur s'est fermé pendant {method}")
            self._pending += chunk
        raw, self._pending = self._pending.split(b"\0", 1)
        return json.loads(raw)
