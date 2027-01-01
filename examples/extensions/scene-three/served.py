"""Ce que la page a le droit de charger, et rien d'autre.

Chaque requête de la page est interceptée avant le réseau : une adresse
de l'origine locale est servie depuis le disque, toute autre est refusée.
Aucun serveur n'écoute : les fichiers passent par le protocole DevTools.
"""

import base64
import os
import re
from urllib.parse import unquote, urlsplit

# L'origine de la page. `.localhost` ne quitte jamais le poste, et Chromium
# la tient pour un contexte sûr, comme `https://`.
ORIGIN = "http://scene.localhost"
# Le dossier virtuel des fichiers de l'extension, à côté de ceux de la page.
OWN = "/svarog/"
# Les seuls fichiers de l'extension qu'une page peut charger.
SHIPPED = {"three.module.min.js", "three.core.min.js", "demo.js", "lettering.js"}
# `import * as THREE from "three"` marche comme dans la documentation.
IMPORT_MAP = (
    '<script type="importmap">{"imports": {"three": "'
    + OWN
    + 'three.module.min.js"}}</script>'
)
HEAD = re.compile(rb"<head\b[^>]*>", re.IGNORECASE)
DOCTYPE = re.compile(rb"^\s*<!doctype[^>]*>", re.IGNORECASE)
TYPES = {
    ".html": "text/html; charset=utf-8",
    ".htm": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".json": "application/json",
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".webp": "image/webp",
    ".svg": "image/svg+xml",
    ".gltf": "model/gltf+json",
    ".glb": "model/gltf-binary",
    ".wasm": "application/wasm",
    ".woff2": "font/woff2",
    ".ttf": "font/ttf",
}


class Server:
    """Les fichiers du dossier de la page, et ceux de l'extension."""

    def __init__(self, page_root, own_root):
        self._page_root = os.path.realpath(page_root)
        self._own_root = os.path.realpath(own_root)

    def answer(self, url):
        """La réponse à `url` : `("fulfill", paramètres)` ou `("fail", raison)`."""
        parts = urlsplit(url)
        if f"{parts.scheme}://{parts.netloc}" != ORIGIN:
            return "fail", f"hors du poste : {url}"
        path = self.resolve(unquote(parts.path))
        if path is None or not os.path.isfile(path):
            return "fulfill", {"responseCode": 404, "body": ""}
        with open(path, "rb") as file:
            body = file.read()
        extension = os.path.splitext(path)[1].lower()
        if extension in (".html", ".htm"):
            body = with_import_map(body)
        headers = [{"name": "Content-Type", "value": TYPES.get(extension, "application/octet-stream")}]
        return "fulfill", {
            "responseCode": 200,
            "responseHeaders": headers,
            "body": base64.b64encode(body).decode("ascii"),
        }

    def resolve(self, path):
        """Le fichier sur le disque, ou None s'il sort de son dossier."""
        if path.startswith(OWN):
            name = path[len(OWN) :]
            return os.path.join(self._own_root, name) if name in SHIPPED else None
        found = os.path.realpath(os.path.join(self._page_root, path.lstrip("/")))
        if os.path.commonpath([found, self._page_root]) != self._page_root:
            return None
        return found


def with_import_map(html):
    """La page, avec la table d'import de three.js avant tout script."""
    tag = IMPORT_MAP.encode("utf-8")
    for anchor in (HEAD, DOCTYPE):
        found = anchor.search(html)
        if found:
            return html[: found.end()] + tag + html[found.end() :]
    return tag + html
