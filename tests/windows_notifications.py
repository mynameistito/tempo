"""Exercise real WinRT notification history on an interactive Windows desktop, muted."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time
import uuid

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


with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    db = sqlite3.connect(home / "tempo.sqlite")
    db.executescript(Path("crates/domain/src/schema.sql").read_text())
    env = dict(os.environ, TEMPO_HOME=tmp, TEMPO_SILENT_TEST="1", TEMPO_TEST_NOTIFICATIONS="1")
    for kind in ("alarm", "timer"):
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
            db.execute("INSERT INTO meta VALUES(?,?)", ("action-"+kind+"-0", "handled"))
            db.commit()
            assert proc.wait(6) == 0
            time.sleep(0.5)
            assert not history(), "A stale notification remained"
            print(kind, "cleared after a matching action", flush=True)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait()
    db.close()
