"""Trouver un Chromium sans fenêtre, lui construire ses arguments, le lancer.

Tout ce qui ne demande pas le navigateur lui-même vit ici, pour s'éprouver
sans lui : Svarog le fait avec un faux navigateur qui note ses arguments.
"""

import ctypes
import glob
import os
import shutil
import signal
import subprocess
import sys
import threading

# Le chemin du navigateur, quand il n'est pas dans le PATH.
VARIABLE = "SVAROG_CHROMIUM"
# Posée à 1, le navigateur part sans son bac à sable : seulement quand le
# système ne le laisse pas démarrer, et en connaissance de cause (README).
NO_SANDBOX = "SVAROG_CHROMIUM_NO_SANDBOX"
# Ce que Chromium écrit avant de s'arrêter quand il ne peut pas monter son
# bac à sable (espaces de noms refusés, AppArmor d'Ubuntu 23.10 et après).
SANDBOX_FAILED = "No usable sandbox"
# Les noms sous lesquels un Chromium s'installe dans le PATH.
NAMES = ["chrome-headless-shell", "chromium", "chromium-browser", "google-chrome", "chrome"]
# Là où Playwright et les installateurs officiels les posent hors du PATH.
KNOWN = {
    "linux": [
        "~/.cache/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-linux64/chrome-headless-shell",
        "~/.cache/ms-playwright/chromium-*/chrome-linux64/chrome",
    ],
    "darwin": [
        "~/Library/Caches/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-mac*/chrome-headless-shell",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    ],
}
# Le code de sortie de l'enfant qui n'a pas pu se donner un réseau à part
# après avoir quitté celui du poste : relancé sans, plutôt que cassé.
NO_NAMESPACE = 97
# unshare(2) : un espace d'utilisateurs, puis un réseau, à soi.
CLONE_NEWUSER = 0x10000000
CLONE_NEWNET = 0x40000000
PR_SET_PDEATHSIG = 1


class Missing(Exception):
    """Navigateur introuvable, ou un chemin réglé qui ne mène à rien."""


def find(environ, platform=sys.platform):
    """Le chemin du navigateur : la variable, le PATH, puis les dossiers connus."""
    asked = environ.get(VARIABLE)
    if asked:
        if os.path.isfile(asked):
            return asked
        raise Missing(f"{VARIABLE} vaut « {asked} », qui n'est pas un fichier : corriger ce chemin")
    for name in NAMES:
        found = shutil.which(name, path=environ.get("PATH", ""))
        if found:
            return found
    home = environ.get("HOME", "")
    for pattern in KNOWN.get("linux" if platform.startswith("linux") else platform, []):
        matches = sorted(glob.glob(pattern.replace("~", home, 1)))
        if matches:
            return matches[-1]
    raise Missing(
        "Chromium introuvable : installer Chromium ou Google Chrome, ou "
        "« python3 -m playwright install chromium-headless-shell », ou donner "
        f"le chemin de son programme dans la variable {VARIABLE}"
    )


def sandboxed(environ):
    """Faux seulement si `NO_SANDBOX` vaut 1 : le bac à sable est la règle."""
    return environ.get(NO_SANDBOX) != "1"


def arguments(browser, profile, size, sandbox=True):
    """La ligne de commande du navigateur, argument par argument.

    Le profil est un dossier jetable : rien ne survit d'une génération à
    l'autre. SwiftShader rend WebGL sur le processeur, pareil sur chaque
    poste. Les options réseau coupent ce que l'interception des requêtes
    ne voit pas (WebSocket, WebRTC) quand l'espace de noms manque.
    """
    width, height = size
    return [
        browser,
        *([] if sandbox else ["--no-sandbox"]),
        "--headless",
        "--remote-debugging-pipe",
        f"--user-data-dir={profile}",
        f"--window-size={width},{height}",
        "--use-angle=swiftshader",
        "--enable-unsafe-swiftshader",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--disable-sync",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-default-apps",
        "--disable-crash-reporter",
        "--mute-audio",
        "--hide-scrollbars",
        "--host-resolver-rules=MAP * ~NOTFOUND",
        "--proxy-server=http://127.0.0.1:9",
        "--proxy-bypass-list=<-loopback>",
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
        "about:blank",
    ]


class Said:
    """Ce que le navigateur écrit sur sa sortie d'erreur, relayé au journal.

    Chromium dit là, et seulement là, pourquoi il s'arrête au démarrage :
    la ligne est gardée, pour que l'échec le dise en clair plutôt que
    « le navigateur s'est fermé ».
    """

    def __init__(self, stream):
        self.refused = False
        self._thread = threading.Thread(target=self._relay, args=(stream,), daemon=True)
        self._thread.start()

    def _relay(self, stream):
        for raw in stream:
            line = raw.decode("utf-8", "replace")
            self.refused = self.refused or SANDBOX_FAILED in line
            sys.stderr.write(line)
            sys.stderr.flush()

    def sandbox_refused(self):
        """Vrai si le navigateur a dit ne pas pouvoir monter son bac à sable."""
        self._thread.join(timeout=5)
        return self.refused


def start(line, isolate):
    """Le navigateur lancé, ses deux tubes DevTools, et ce qu'il dit.

    Chromium lit ses commandes sur le descripteur 3 et répond sur le 4 :
    aucun port ouvert qu'un autre programme du poste pourrait joindre. Il
    s'arrête quand ces tubes se ferment, donc quand ce lanceur meurt.
    """
    import fcntl  # POSIX seulement : main.py refuse Windows avant d'arriver ici

    to_browser, commands = os.pipe()
    answers, from_browser = os.pipe()

    def prepare():
        _die_with_parent()
        if isolate:
            _own_network()
        low = fcntl.fcntl(to_browser, fcntl.F_DUPFD, 10)
        high = fcntl.fcntl(from_browser, fcntl.F_DUPFD, 10)
        os.dup2(low, 3)
        os.dup2(high, 4)
        os.close(low)
        os.close(high)

    process = subprocess.Popen(
        line,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        close_fds=False,
        preexec_fn=prepare,
    )
    os.close(to_browser)
    os.close(from_browser)
    return process, commands, answers, Said(process.stderr)


def isolated(pid):
    """Vrai si le processus `pid` a un réseau à lui, autre que celui du poste."""
    try:
        return os.readlink(f"/proc/{pid}/ns/net") != os.readlink("/proc/self/ns/net")
    except OSError:
        return False


def _die_with_parent():
    """Dans l'enfant, sous Linux : le noyau le tue quand le lanceur meurt.

    Svarog arrête une génération en tuant ce lanceur, sans signal
    rattrapable. Ailleurs, la fermeture des tubes DevTools suffit.
    """
    if sys.platform.startswith("linux"):
        ctypes.CDLL(None, use_errno=True).prctl(PR_SET_PDEATHSIG, signal.SIGKILL)


def _own_network():
    """Dans l'enfant, sous Linux : un réseau vide, sans interface que lo.

    Sans espace d'utilisateurs permis (noyau ou AppArmor qui le refusent),
    l'enfant garde le réseau du poste et seules les options le coupent.
    """
    if not sys.platform.startswith("linux"):
        return
    libc = ctypes.CDLL(None, use_errno=True)
    uid, gid = os.getuid(), os.getgid()
    if libc.unshare(CLONE_NEWUSER) != 0:
        return
    try:
        with open("/proc/self/setgroups", "w") as setgroups:
            setgroups.write("deny")
        with open("/proc/self/uid_map", "w") as uid_map:
            uid_map.write(f"{uid} {uid} 1")
        with open("/proc/self/gid_map", "w") as gid_map:
            gid_map.write(f"{gid} {gid} 1")
    except OSError:
        os._exit(NO_NAMESPACE)
    if libc.unshare(CLONE_NEWNET) != 0:
        os._exit(NO_NAMESPACE)
