"""Generate original loopable PCM chimes for both native sound engines."""
import math
import pathlib
import struct
import wave

root = pathlib.Path(__file__).resolve().parents[1] / "apps/android/src/main/res/raw"
root.mkdir(parents=True, exist_ok=True)
for name, tones in (("dawn", (523, 659, 784, 1047)), ("bell", (880, 660, 880, 660))):
    with wave.open(str(root / (name + ".wav")), "wb") as sound:
        sound.setparams((1, 2, 22050, 0, "NONE", ""))
        for freq in tones:
            def sample(t):
                envelope = min(1, 80*t, 80*(0.6-t))*math.exp(-3*t)
                return int(27000*envelope*math.sin(math.tau*freq*t))
            sound.writeframes(b"".join(struct.pack("<h", sample(i/22050)) for i in range(13230)))
