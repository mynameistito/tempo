"""Exercise real WinRT notification history on an interactive Windows desktop, muted."""
import argparse
from contextlib import closing
import ctypes
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time
import uuid

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--dismiss-button", action="store_true",
                    help="Open Windows 11 Notification Center and invoke the labelled test alert's Dismiss button")
interactive = parser.parse_args().dismiss_button
binary = Path(os.environ.get("TEMPO_TEST_BINARY", "dist/Tempo.exe")).resolve()
marker = "Tempo test " + uuid.uuid4().hex[:8]


def history():
    script = """
$ErrorActionPreference = 'Stop'
$manager = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime]
foreach ($toast in $manager::History.GetHistory('nz.tempo.clock.lab')) {
  $xml = $toast.Content.GetXml()
  if ($xml.Contains($env:TEMPO_MARKER)) {
    Write-Output $xml
  }
}
"""
    return subprocess.check_output(
        ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", script],
        env=dict(os.environ, TEMPO_MARKER=marker),
    ).decode(errors="replace")


# Stand in for the scheduler's refresh event. Do not spawn an unsupervised
# scheduler when testing a notification on its own.
kernel = ctypes.WinDLL("kernel32",use_last_error=True)
kernel.CreateEventW.restype = ctypes.c_void_p
kernel.CreateEventW.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_wchar_p]
refresh = kernel.CreateEventW(None,False,False,r"Local\Tempo.test.refresh")
assert refresh
with tempfile.TemporaryDirectory() as tmp, closing(sqlite3.connect(Path(tmp) / "tempo.sqlite")) as db:
    home = Path(tmp)
    db.executescript(Path("crates/domain/src/schema.sql").read_text())
    env = dict(os.environ, TEMPO_HOME=tmp, TEMPO_SILENT_TEST="1", TEMPO_TEST_NOTIFICATIONS="1")
    for kind in (("alarm", "timer") if interactive else ("alarm", "timer", "center")):
        now = int(time.time() * 1000)
        sound = dict(name="Dawn", vibrate=False, snooze=5, silence=1, ramp=False, limit=3)
        alarm = dict(minute=0, days=0, date=None, zone="", enabled=True, after=now)
        start = dict(utc=now-30000, device="remote", boot="other", tick=0)
        timer = dict(phase={"Running":start}, elapsed=0, generation=1, duration=30000, laps=[])
        item = {"Alarm":alarm} if kind == "alarm" else {"Session":timer}
        event = dict(id=kind, key=kind, parent="", value=dict(item=item,label=marker,sound=sound,targets=[]))
        ring = dict(key=kind, version=kind, occurrence=kind, at=now, label=marker, sound=sound, count=0,
                    alarm=alarm if kind=="alarm" else None)
        db.execute("INSERT INTO state VALUES(?,?)", (kind, json.dumps(event)))
        db.commit()
        path = home / "alert.json"
        path.write_text(json.dumps(ring))
        proc = subprocess.Popen([binary, "--ring", path], env=env)
        try:
            time.sleep(1.5)
            xml = history()
            assert 'scenario="alarm"' in xml and 'Dismiss' in xml, db.execute(
                "SELECT value FROM meta WHERE key='notification_status'").fetchone()
            if kind == "alarm":
                assert "Snooze" in xml and 'defaultInput="5"' in xml
            else:
                assert "+1 minute" in xml
            print(kind, "delivered with expected controls", flush=True)
            key = "action-"+kind+"-0"
            if interactive:
                subprocess.run(
                    ["pwsh", "-NoProfile", "-File", str(Path(__file__).with_name("windows_dismiss.ps1"))],
                    env=dict(os.environ, TEMPO_MARKER=marker), check=True, timeout=15,
                )
                assert proc.wait(6) == 0
                assert not history(), "Notification remained after Dismiss"
                rows = db.execute("SELECT body FROM queue").fetchall()
                assert len(rows) == 1, "Expected exactly one shared action"
                record = json.loads(rows[0][0])
                assert record["key"] == key and record["value"]["targets"] == []
                assert record["value"]["item"]["Action"] == dict(occurrence=kind, count=0, until=None)
                print(kind, "exited, notification gone, one shared dismissal queued", flush=True)
                db.execute("DELETE FROM queue")
                db.commit()
                continue
            if kind=="center":
                time.sleep(2)
                script="""
$ErrorActionPreference = "Stop"
$manager = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime]
foreach ($toast in $manager::History.GetHistory('nz.tempo.clock.lab')) {
  if ($toast.Content.GetXml().Contains($env:TEMPO_MARKER)) {
    $manager::History.Remove($toast.Tag,$toast.Group,'nz.tempo.clock.lab')
  }
}
"""
                subprocess.run(["powershell.exe","-NoProfile","-NonInteractive","-Command",script],
                    env=dict(os.environ, TEMPO_MARKER=marker),check=True)
                assert proc.wait(6) == 0
                assert not history()
                row = db.execute("SELECT body FROM queue").fetchone()
                assert row, "Clearing from Notification Center must queue a dismissal"
                record = json.loads(row[0])
                assert record["key"] == key and record["value"]["targets"] == []
                assert record["value"]["item"]["Action"]["until"] is None
                print("Notification Center removal queued a shared dismissal",flush=True)
                continue
            action = dict(occurrence=kind, count=0, until=None)
            value = dict(item={"Action":action}, label="", sound=sound, targets=[])
            event = dict(id="remote-"+kind, key=key, parent="", value=value)
            db.execute("INSERT INTO state VALUES(?,?)", (key, json.dumps(event)))
            db.commit()
            assert proc.wait(6) == 0
            time.sleep(0.5)
            assert not history(), "A stale notification remained"
            print(kind, "cleared after a matching action", flush=True)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait()
kernel.CloseHandle(ctypes.c_void_p(refresh))
