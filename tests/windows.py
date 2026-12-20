"""Exercise the real waitable timer in an isolated, muted desktop session."""
import ctypes
import json
import os
import pathlib
import sqlite3
import subprocess
import tempfile
import time

binary = pathlib.Path(os.environ.get("TEMPO_TEST_BINARY", "target/debug/tempo.exe")).resolve()
system = ctypes.WinDLL("kernel32", use_last_error=True)
system.OpenEventW.restype = ctypes.c_void_p
system.OpenEventW.argtypes = [ctypes.c_ulong,ctypes.c_int,ctypes.c_wchar_p]
system.SetEvent.argtypes = [ctypes.c_void_p]
system.CloseHandle.argtypes = [ctypes.c_void_p]

def signal(name):
    event = system.OpenEventW(2, False, "Local\\Tempo.test." + name)
    if not event:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        assert system.SetEvent(event)
    finally:
        system.CloseHandle(event)

with tempfile.TemporaryDirectory() as tmp:
    home = pathlib.Path(tmp)
    env = dict(os.environ,TEMPO_HOME=tmp,TEMPO_SILENT_TEST="1")
    db = sqlite3.connect(home/"tempo.sqlite")
    db.executescript(pathlib.Path("crates/domain/src/schema.sql").read_text())
    now = int(time.time()*1000)
    sound = dict(name="Dawn",vibrate=False,snooze=1,silence=1,ramp=False,limit=2)
    for i in range(2):
        start = dict(utc=now,device="remote",boot="other",tick=0)
        session = dict(phase={"Running":start},elapsed=0,generation=1,duration=6000,laps=[])
        body = dict(id=f"event{i}",key=f"timer{i}",parent="",value=dict(item={"Session":session},label="Lab",sound=sound,targets=[]))
        db.execute("INSERT INTO state VALUES(?,?)",(body["key"],json.dumps(body)))
    db.commit()
    daemon = subprocess.Popen([binary,"--background"],env=env)
    try:
        time.sleep(2)
        duplicate = subprocess.run([binary,"--background"],env=env,timeout=6,check=True)
        print("Second scheduler exited",duplicate.returncode)
        print(db.execute("SELECT key,value FROM meta WHERE key IN ('result','ack')").fetchall())
        assert len(json.loads(db.execute("SELECT value FROM meta WHERE key='ack'").fetchone()[0]))==2
        time.sleep(6)
        signal("refresh")
        time.sleep(1)
        rows=db.execute("SELECT occurrence,result FROM delivery").fetchall()
        print("Native claims",rows)
        assert len(rows)==2 and all(row[1]=="started" for row in rows)
        assert len(list(home.glob("ring-*.json")))==2
        print("Two ring launches, no duplicate after refresh")
    finally:
        if daemon.poll() is None:
            signal("stop")
            daemon.wait(timeout=5)
        db.close()
        # Close only the two test processes started by this fixture.
        subprocess.run(["pwsh","-NoProfile","-Command",
            "Get-CimInstance Win32_Process -Filter \"Name='tempo.exe'\" | Where-Object { $_.ParentProcessId -eq "+str(daemon.pid)+" -and $_.CommandLine.Contains($env:TEMPO_HOME) } | ForEach-Object { Stop-Process -Id $_.ProcessId }"],env=env,check=True)
        time.sleep(1)
