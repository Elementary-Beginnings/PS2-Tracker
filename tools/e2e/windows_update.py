#!/usr/bin/env python3
"""E2E test (Windows): an in-app update ends and saves the running session.

    python tools/e2e/windows_update.py --old OUT/old-fixed.exe --dist OUT/dist \
        --new-version 99.0.0 --expect saved --out results/fixed

The installers come from tools/e2e/windows_update_build.sh. Steps:

1. install the old version silently, start it against tools/fake_ess.py, which
   sends EVENTS deaths/kills to one synthetic character
2. after the last event: Settings -> Updates & Discord -> "Check now" ->
   "Install and restart" -> confirm the native dialog, i.e. the way of a user
   (the page is operated through the DevTools port of WebView2)
3. when the old process has ended and before the new one starts, copy the
   database. This moment counts: the next start closes sessions that were left
   open, with the last *saved* event as their end, and so hides the loss
4. wait for the installer and the new version, copy the database again

--expect saved: after step 3 the session has an end time (between the click and
the end of the process) and all events. --expect lost: the negative control
without the fix has to show an open session with missing events after the same,
successful update.

It removes the installed app and its data first, so it only runs on a CI runner
(or with --i-know-this-deletes-my-data). Needs "websockets".
"""

import argparse
import asyncio
import base64
import ctypes
import functools
import http.server
import json
import os
import pathlib
import shutil
import sqlite3
import subprocess
import sys
import threading
import time
import urllib.request

from websockets.asyncio.client import connect

REPO = pathlib.Path(__file__).resolve().parents[2]
OWN = 5428000000000000042
EVENTS = 40
INTERVAL = 0.5
ESS_PORT, CDP_PORT, HTTP_PORT = 8765, 9222, 8799
LOCAL = pathlib.Path(os.environ.get("LOCALAPPDATA", ""))
DATA = pathlib.Path(os.environ.get("APPDATA", "")) / "ps2-tracker"
INSTALL = LOCAL / "PS2 Session Tracker"
EXE = INSTALL / "ps2-tracker.exe"
DB = DATA / "tracker.sqlite3"
CONFIG = f"""\
[[character]]
name = "E2eOwn"
id = "{OWN}"
faction_id = 2
"""


def log(msg: str) -> None:
    print(f"{time.strftime('%H:%M:%S')} {msg}", flush=True)


def powershell(cmd: str) -> str:
    r = subprocess.run(
        ["powershell", "-NoProfile", "-NonInteractive", "-Command", cmd],
        capture_output=True, text=True, timeout=60,
    )
    return r.stdout.strip()


def exe_version() -> str:
    return powershell(f"(Get-Item '{EXE}').VersionInfo.ProductVersion") if EXE.exists() else ""


def app_processes() -> list[dict]:
    out = powershell(
        "@(Get-CimInstance Win32_Process -Filter \"Name='ps2-tracker.exe'\" | ForEach-Object {"
        " @{pid=$_.ProcessId; path=$_.ExecutablePath;"
        " started=([DateTimeOffset]$_.CreationDate).ToUnixTimeMilliseconds()/1000} }) | ConvertTo-Json"
    )
    v = json.loads(out) if out else []
    return v if isinstance(v, list) else [v]


def wait_for(what: str, fn, timeout: float, step: float = 0.5):
    end = time.time() + timeout
    while time.time() < end:
        if v := fn():
            return v
        time.sleep(step)
    raise TimeoutError(f"timeout after {timeout:.0f} s: {what}")


def screenshot(path: pathlib.Path) -> None:
    powershell(
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
        "$b=[Windows.Forms.SystemInformation]::VirtualScreen;"
        "$i=New-Object Drawing.Bitmap $b.Width,$b.Height;"
        "[Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size);"
        f"$i.Save('{path}')"
    )


def copy_db(out: pathlib.Path) -> pathlib.Path:
    """Plain copy of the database files (with journal/WAL, if there is one)."""
    out.mkdir(parents=True, exist_ok=True)
    for f in DATA.glob("tracker.sqlite3*"):
        shutil.copy2(f, out / f.name)
    return out / DB.name


def session(db: pathlib.Path) -> dict:
    con = sqlite3.connect(db)
    try:
        rows = con.execute(
            "SELECT id, started_at, ended_at, kills, deaths, data FROM sessions WHERE character_id=?", [str(OWN)]
        ).fetchall()
    finally:
        con.close()
    if len(rows) != 1:
        raise AssertionError(f"{db}: expected one session, found {len(rows)}")
    sid, started, ended, kills, deaths, data = rows[0]
    d = json.loads(data)
    return {
        "id": sid, "started_at": started, "ended_at": ended, "kills": kills, "deaths": deaths,
        "events": len(d["timeline"]), "last_event_at": d["last_event_at"],
    }


# --- the app's main window through the DevTools protocol ---------------------


async def _cdp(calls: list[tuple[str, dict]]) -> list[dict]:
    with urllib.request.urlopen(f"http://127.0.0.1:{CDP_PORT}/json", timeout=5) as r:
        pages = json.load(r)
    main = [p for p in pages if p["type"] == "page" and p["title"] == "PS2 Session Tracker"
            and not any(x in p["url"] for x in ("overlay", "popup", "crosshair", "move"))]
    if not main:
        raise OSError(f"main window not found: {[(p['title'], p['url']) for p in pages]}")
    res = []
    async with connect(main[0]["webSocketDebuggerUrl"], max_size=None) as ws:
        for n, (method, params) in enumerate(calls):
            await ws.send(json.dumps({"id": n, "method": method, "params": params}))
            while (m := json.loads(await asyncio.wait_for(ws.recv(), 20))).get("id") != n:
                pass
            res.append(m.get("result", m))
    return res


def js(expr: str):
    r = asyncio.run(_cdp([("Runtime.evaluate", {"expression": expr, "awaitPromise": True, "returnByValue": True})]))[0]
    if "exceptionDetails" in r:
        raise RuntimeError(r["exceptionDetails"])
    return r["result"].get("value")


def click(text: str) -> None:
    """Clicks the visible button/tab with exactly this text, waits until it exists."""
    expr = (
        "(() => { const b = [...document.querySelectorAll('button, [role=tab], a')]"
        f".find(e => e.textContent.trim() === {json.dumps(text)} && !e.disabled && e.offsetParent);"
        " if (b) setTimeout(() => b.click()); return !!b; })()"
    )
    wait_for(f"button {text!r}", lambda: js(expr), 20)
    log(f"clicked {text!r}")


def page_png(path: pathlib.Path) -> None:
    r = asyncio.run(_cdp([("Page.captureScreenshot", {"format": "png"})]))[0]
    path.write_bytes(base64.b64decode(r["data"]))


# --- the native confirmation dialog ------------------------------------------


def dialog_buttons(title: str) -> dict[str, int]:
    u = ctypes.windll.user32
    proto = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def text(h) -> str:
        buf = ctypes.create_unicode_buffer(512)
        u.GetWindowTextW(ctypes.c_void_p(h), buf, 512)
        return buf.value

    tops: list[int] = []
    found: dict[str, int] = {}

    def on_top(h, _):
        if u.IsWindowVisible(ctypes.c_void_p(h)) and text(h) == title:
            tops.append(h)
        return True

    def on_child(h, _):
        cls = ctypes.create_unicode_buffer(64)
        u.GetClassNameW(ctypes.c_void_p(h), cls, 64)
        if cls.value == "Button" and text(h):
            found[text(h).replace("&", "")] = h
        return True

    u.EnumWindows(proto(on_top), None)
    for t in tops:
        u.EnumChildWindows(ctypes.c_void_p(t), proto(on_child), None)
    return found


def confirm_dialog(out: pathlib.Path) -> None:
    buttons = wait_for("dialog 'Install update'", lambda: dialog_buttons("Install update"), 20, 0.2)
    log(f"dialog buttons: {list(buttons)}")
    screenshot(out / "2-dialog.png")
    h = next(buttons[b] for b in ("Install and restart", "OK", "Yes") if b in buttons)
    ctypes.windll.user32.PostMessageW(ctypes.c_void_p(h), 0x00F5, None, None)  # BM_CLICK


# --- test --------------------------------------------------------------------


def open_devtools_port() -> None:
    """WebView2 policy for this program name. The environment variable
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS had no effect on the CI runner, where
    everything runs elevated."""
    key = r"HKLM\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
    subprocess.run(["reg", "add", key, "/v", "ps2-tracker.exe", "/t", "REG_SZ",
                    "/d", f"--remote-debugging-port={CDP_PORT}", "/f"], check=True, capture_output=True)


def clean() -> None:
    subprocess.run(["taskkill", "/F", "/T", "/IM", "ps2-tracker.exe"], capture_output=True)
    time.sleep(2)
    un = INSTALL / "uninstall.exe"
    if un.exists():
        # _?= : run in place, so that the call waits for the end
        subprocess.run(f'"{un}" /S _?={INSTALL}', timeout=120)
    for d in (INSTALL, DATA, LOCAL / "dev.herz.ps2tracker"):
        shutil.rmtree(d, ignore_errors=True)


def run(a: argparse.Namespace, out: pathlib.Path, r: dict) -> None:
    clean()
    open_devtools_port()
    DATA.mkdir(parents=True)
    (DATA / "config.toml").write_text(CONFIG, encoding="utf-8")
    subprocess.run([str(a.old.resolve()), "/S"], check=True, timeout=300)
    r["version_before"] = wait_for("installed app", exe_version, 30)
    log(f"installed {r['version_before']}")

    requests: list[str] = []
    r["http_requests"] = requests

    class Handler(http.server.SimpleHTTPRequestHandler):
        def log_message(self, fmt, *args):
            requests.append(fmt % args)

    srv = http.server.ThreadingHTTPServer(
        ("127.0.0.1", HTTP_PORT), functools.partial(Handler, directory=str(a.dist))
    )
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    ess_log = out / "fake_ess.log"
    ess = subprocess.Popen(
        [sys.executable, "-u", str(REPO / "tools/fake_ess.py"), "--own", str(OWN), "--kills", str(EVENTS),
         "--interval", str(INTERVAL), "--port", str(ESS_PORT)],
        stdout=ess_log.open("w"), stderr=subprocess.STDOUT,
    )
    try:
        app_out = (out / "app-old-stdout.log").open("w")
        app = subprocess.Popen(
            [str(EXE)], stdout=app_out, stderr=subprocess.STDOUT,
            env={**os.environ, "PS2_TRACKER_ESS_URL": f"ws://127.0.0.1:{ESS_PORT}"},
        )
        log(f"app started, pid {app.pid}")
        wait_for("all events sent", lambda: "done, keeping" in ess_log.read_text(), 90)
        r["last_event_sent"] = time.time()
        log(f"{EVENTS} events sent")

        def page_ready():
            try:
                return js("document.readyState === 'complete' && !!document.querySelector('nav')")
            except (OSError, RuntimeError) as e:
                r["devtools_error"] = repr(e)
                return False

        wait_for("main window (DevTools)", page_ready, 30)
        click("Settings")
        click("Updates & Discord")
        click("Check now")
        wait_for("offered version", lambda: js(
            f"document.body.innerText.includes('Version {a.new_version} is available')"), 30)
        page_png(out / "1-update-offered.png")
        # distance between the last event and the update: an end time taken
        # from the last event can then not pass for one set at the exit
        time.sleep(max(0.0, r["last_event_sent"] + 4 - time.time()))
        r["db_before_click"] = session(copy_db(out / "db-1-before-click"))
        click("Install and restart")
        confirm_dialog(out)
        r["confirmed"] = time.time()
        app.wait(timeout=120)
        r["old_exit"] = time.time()
        ended = copy_db(out / "db-2-after-exit")
        r["db_copied"] = time.time()
        r["old_exit_code"] = app.returncode
        log(f"old version ended, exit code {app.returncode}")
    finally:
        ess.kill()  # the new version must not get events

    screenshot(out / "3-installer.png")
    r["db_after_exit"] = session(ended)
    r["version_after"] = wait_for("new version installed",
                                  lambda: (v := exe_version()).startswith(a.new_version) and v, 120)
    new = wait_for("new version started", lambda: [
        p for p in app_processes() if p["pid"] != app.pid and p["path"] and pathlib.Path(p["path"]) == EXE], 60)[0]
    r["new_process"] = new
    log(f"new version runs, pid {new['pid']}")
    time.sleep(12)  # start-up incl. closing open sessions
    r["new_still_running"] = any(p["pid"] == new["pid"] for p in app_processes())
    try:
        r["new_ui_version"] = js("(async () => (await window.__TAURI_INTERNALS__.invoke('update_status')).current)()")
        page_png(out / "4-new-version-page.png")
    except (OSError, RuntimeError) as e:
        r["new_ui_version"] = f"not readable ({e})"
    screenshot(out / "4-new-version.png")
    r["db_after_restart"] = session(copy_db(out / "db-3-after-restart"))
    srv.shutdown()


def evaluate(a: argparse.Namespace, r: dict) -> list[tuple[bool, str]]:
    before, gap, final = r["db_before_click"], r["db_after_exit"], r["db_after_restart"]
    new_log = (DATA / "ps2-tracker.log").read_text(encoding="utf-8", errors="replace")
    closed_later = "closed sessions left open by the last run" in new_log
    c = [
        (before["ended_at"] is None and before["events"] < EVENTS,
         f"before the click: session open, not everything saved yet ({before['events']}/{EVENTS} events in the database)"),
        (any("ps2-tracker-x64-setup.exe" in q and " 200 " in q for q in r["http_requests"]),
         "the app downloaded the installer from the local endpoint"),
        (not r["version_before"].startswith(a.new_version) and r["version_after"].startswith(a.new_version),
         f"installed version {r['version_before']} -> {r['version_after']}"),
        (r["new_still_running"], "the new version was started by the installer and keeps running"),
        (r["db_copied"] < r["new_process"]["started"], "database copied before the new version started"),
    ]
    if a.expect == "saved":
        end = gap["ended_at"]
        c += [
            (end is not None and int(r["confirmed"]) - 1 <= end <= r["old_exit"] + 1,
             f"session ended by the old version, end time {end} between confirmation and exit"),
            (gap["events"] == EVENTS and gap["kills"] + gap["deaths"] == EVENTS,
             f"all events saved before the exit ({gap['events']}/{EVENTS}, {gap['kills']} kills, {gap['deaths']} deaths)"),
            (abs(gap["last_event_at"] - r["last_event_sent"]) <= 3, "the last event sent is in the session"),
            (final == gap, "unchanged after the start of the new version"),
            (not closed_later, "the new version found no session left open"),
        ]
    else:
        c += [
            (gap["ended_at"] is None, "control: session still open in the database after the exit"),
            (gap["events"] < EVENTS, f"control: events lost ({gap['events']}/{EVENTS} saved)"),
            (closed_later and final["ended_at"] == final["last_event_at"] and final["events"] < EVENTS,
             "control: only the new version closed it, at the last saved event, events still missing"),
        ]
    return c


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--old", type=pathlib.Path, required=True)
    p.add_argument("--dist", type=pathlib.Path, required=True)
    p.add_argument("--new-version", required=True)
    p.add_argument("--expect", choices=("saved", "lost"), required=True)
    p.add_argument("--out", type=pathlib.Path, required=True)
    p.add_argument("--i-know-this-deletes-my-data", action="store_true")
    a = p.parse_args()
    if os.name != "nt" or not (os.environ.get("GITHUB_ACTIONS") or a.i_know_this_deletes_my_data):
        sys.exit("only on a Windows CI runner: removes the installed app and its data")
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    r: dict = {"expect": a.expect}
    try:
        run(a, out, r)
        checks = evaluate(a, r)
    except BaseException:
        screenshot(out / "error.png")
        log(f"processes: {app_processes()}, installed: {exe_version()}, DevTools: {r.get('devtools_error')}")
        print(powershell("Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | "
                         "ForEach-Object CommandLine | Where-Object { $_ -notmatch '--type=' }"))
        print(powershell(f"Get-NetTCPConnection -LocalPort {CDP_PORT} -ErrorAction SilentlyContinue | Out-String"))
        raise
    finally:
        (out / "result.json").write_text(json.dumps(r, indent=2), encoding="utf-8")
        for f in DATA.glob("*.log*"):
            shutil.copy2(f, out / f.name)
        subprocess.run(["taskkill", "/F", "/T", "/IM", "ps2-tracker.exe"], capture_output=True)
    lines = [f"{'ok  ' if ok else 'FAIL'} {text}" for ok, text in checks]
    print("\n".join(lines))
    if s := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(s, "a", encoding="utf-8") as f:
            f.write(f"### {a.old.name} (expect: {a.expect})\n\n```\n" + "\n".join(lines) + "\n```\n")
    return 0 if all(ok for ok, _ in checks) else 1


if __name__ == "__main__":
    sys.exit(main())
