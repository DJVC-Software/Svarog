"""Scène three.js : l'exemple navigateur des médias générés de Svarog (SV-515).

Le contrat (docs/extensions/generateurs.md) : Svarog lance ce programme
une fois par génération, sans shell, depuis ce dossier. La demande arrive
en une ligne JSON sur l'entrée standard ; ce programme trouve un Chromium,
le lance sans fenêtre et sans réseau, y charge la page, lui donne
l'instant de chaque image et la capture. Les images numérotées
(00001.png…) vont dans `output_dir` ; une ligne `{"progress": …}` suit
chacune, `{"error": "…"}` précède un échec.
"""

import json
import os
import subprocess
import sys
import tempfile

# Le protocole est en UTF-8 ; sous Windows, un tube serait sinon lu et
# écrit dans la page de code de la console (SV-539).
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")

CONTRACT = 1
HERE = os.path.dirname(os.path.abspath(__file__))
DEMO = "demo.html"


def say(**message):
    print(json.dumps(message, ensure_ascii=False), flush=True)


def fail(reason):
    say(error=reason)
    sys.exit(2)


def read_request():
    try:
        asked = json.loads(sys.stdin.readline())
    except json.JSONDecodeError as error:
        fail(f"demande illisible : {error}")
    if asked.get("svarog_generator") != CONTRACT:
        fail(f"contrat {asked.get('svarog_generator')} inconnu, celui-ci parle le {CONTRACT}")
    if asked.get("generator") != "page":
        fail(f"générateur « {asked.get('generator')} » inconnu de cette extension")
    if int(asked.get("frames") or 0) < 1:
        fail("la demande ne dit pas combien d'images rendre")
    return asked


def page_of(asked):
    """L'adresse de la page, son dossier servi, et ce qu'elle reçoit."""
    import served

    values = asked.get("values") or {}
    chosen = values.get("page")
    if chosen and not os.path.isfile(chosen):
        fail(f"page introuvable : {chosen}")
    root, name = os.path.split(os.path.abspath(chosen)) if chosen else (HERE, DEMO)
    num, den = (int(part) for part in str(asked.get("frame_rate", "30/1")).split("/"))
    settings = {
        "values": values,
        "frames": int(asked["frames"]),
        "width": int(asked["width"]),
        "height": int(asked["height"]),
        "fps": [num, den],
        "transparent": bool(values.get("transparent", True)),
    }
    return root, (f"{served.ORIGIN}/{name}", settings)


def launched(browser, size):
    """Le navigateur lancé dans un profil jetable, isolé du réseau si possible."""
    import browser as chromium

    profile = tempfile.TemporaryDirectory(prefix="svarog-three-")
    sandbox = chromium.sandboxed(os.environ)
    if not sandbox:
        note(f"bac à sable de Chromium coupé à la demande ({chromium.NO_SANDBOX}=1)")
    line = chromium.arguments(browser, profile.name, size, sandbox)
    process, commands, answers, said = chromium.start(line, isolate=True)
    alone = chromium.isolated(process.pid)
    if not alone and _exit_soon(process) == chromium.NO_NAMESPACE:
        note("réseau à part refusé par le système : options seules")
        os.close(commands)
        os.close(answers)
        process, commands, answers, said = chromium.start(line, isolate=False)
    network = "un réseau à lui, vide" if alone else "celui du poste, coupé par ses options"
    note(f"navigateur lancé : {browser} (pid {process.pid}), réseau : {network}")
    return process, (commands, answers), said, profile


def note(line):
    print(line, file=sys.stderr, flush=True)


def refusal(error, said):
    """La raison d'un échec : le bac à sable refusé se dit avec son recours."""
    import browser as chromium

    if not said.sandbox_refused():
        return str(error)
    return (
        "le bac à sable de Chromium ne démarre pas sur ce système (espaces de noms "
        "d'utilisateurs refusés, par AppArmor sous Ubuntu 23.10 et après) : utiliser "
        "un Chromium que le système autorise (Google Chrome en paquet, Chromium en snap), "
        f"ou poser {chromium.NO_SANDBOX}=1 pour le lancer sans bac à sable, en sachant "
        "qu'une page piégée aurait alors vos droits (README)"
    )


def main():
    import browser as chromium
    import capture
    import devtools
    import served

    asked = read_request()
    root, page = page_of(asked)
    try:
        found = chromium.find(os.environ)
    except chromium.Missing as missing:
        fail(str(missing))
    if sys.platform == "win32":
        fail("cet exemple pilote Chromium par des tubes POSIX : Windows n'est pas encore pris en charge")
    process, (commands, answers), said, profile = launched(found, (page[1]["width"], page[1]["height"]))
    session = devtools.Session(commands, answers, lambda *_: None)
    try:
        session.attach()
        capture.run(session, served.Server(root, HERE), page, asked["output_dir"], say)
        session.close()
    except devtools.Broken as error:
        fail(refusal(error, said))
    except capture.Refused as error:
        fail(str(error))
    finally:
        os.close(commands)
        os.close(answers)
        _closed(process)
        profile.cleanup()


def _exit_soon(process):
    """Le code de sortie d'un enfant mort avant d'avoir lancé le navigateur."""
    try:
        return process.wait(timeout=0.5)
    except subprocess.TimeoutExpired:
        return None


def _closed(process):
    """Le navigateur fermé : de lui-même, ses tubes fermés, sinon tué."""
    try:
        process.wait(timeout=10)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    sys.path.insert(0, HERE)
    main()
