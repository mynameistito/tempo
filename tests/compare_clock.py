"""Compare the installed Clock apps on the disposable TempoRelease AVD.

Preconditions: both apps on their first-level screens, no active timers,
no stopwatch session, no permission prompts. Does not save alarms.
"""
from pathlib import Path
import os
import subprocess
import time
from io import BytesIO
from PIL import Image, ImageChops

adb = Path(os.environ["ANDROID_HOME"]) / "platform-tools/adb.exe"
lab = "emulator-5578"
out = Path(".tools/clock-comparison")
out.mkdir(exist_ok=True, parents=True)


def device(*args):
    return subprocess.check_output([adb, "-s", lab, *map(str, args)])


def tap(x, y):
    device("shell", "input", "tap", x, y)
    time.sleep(1.6)


def grab(package, name):
    data = device("exec-out", "screencap", "-p")
    assert package.encode() in device("shell", "dumpsys", "window", "windows"), name
    image = Image.open(BytesIO(data)).convert("RGB")
    assert image.size == (720, 1800)
    (out / f"{package}-{name}.png").write_bytes(data)
    return image


def capture(package):
    device("shell", "monkey", "-p", package, 1)
    time.sleep(3)
    result = {}
    for name, x in [("clock", 216), ("timer", 360), ("stopwatch", 504),
                    ("bedtime", 648), ("alarm", 72)]:
        tap(x, 1650)
        result[name] = grab(package, name)
        if name == "timer":
            tap(150, 590)
            tap(150, 1210)
            result["one-minute"] = grab(package, "one-minute")
            tap(570, 1210)
            tap(570, 1210)
            tap(570, 1210)
    tap(360, 1460)
    # Clock can reopen with minute selection focused. Choose hours explicitly.
    tap(175, 565)
    result["picker"] = grab(package, "picker")
    tap(260, 1165)
    tap(560, 990)
    tap(590, 545)
    result["07-15"] = grab(package, "07-15")
    device("shell", "input", "keyevent", 4)
    time.sleep(2.5)
    result["back"] = grab(package, "back")
    return result


if __name__ == "__main__":
    assert device("emu", "avd", "name").splitlines()[0] == b"TempoRelease"
    assert b"320" in device("shell", "wm", "density")
    device("shell", "cmd", "uimode", "night", "yes")
    reference = capture("com.google.android.deskclock")
    actual = capture("nz.tempo")
    # A diagnostic only. Uniform backgrounds can hide interaction errors.
    for name, image in actual.items():
        region = (0, 48, 720, 1752)
        delta = ImageChops.difference(reference[name].crop(region), image.crop(region))
        different = sum(delta.convert("L").histogram()[25:])
        print(f"{name:14} {different / (delta.width * delta.height):.2%} pixels above threshold")
