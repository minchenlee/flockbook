# Soundtrack for the Resources brag: the owner's track, cut to the video. No effects (owner, 12-02).
# "Electronic" by sub_clair (Pixabay; work/track/, not committed): 147 BPM (73.5 felt), first beat 0.802 s, a beat 0.40816 s.
# Video 0-27.755 s is the track from 8.965 s, so its drop (13.863 s) lands on the window rising at 4.898 s (video beat 12).
# At video beat 68 (27.755 s, the end card; track 36.72 s, a bar line) it cuts to the track's last bar (141.21 s) and
# plays to its end. 79 beats, 32.245 s.
import numpy as np, wave, os, subprocess
SR = 44100; BEAT = 60 / 147; DUR = 79 * BEAT; N = int(round(DUR * SR))
here = os.path.dirname(os.path.abspath(__file__))
def track(start, dur):
    raw = subprocess.run(['ffmpeg', '-loglevel', 'error', '-ss', f'{start:.4f}', '-t', f'{dur:.4f}', '-i', os.path.join(here, 'track', 'electronic.mp3'),
                          '-f', 's16le', '-ac', '2', '-ar', str(SR), '-'], capture_output=True, check=True).stdout
    return np.frombuffer(raw, '<i2').astype(float).reshape(-1, 2) / 32768
HB = 2 * BEAT; FIRST = 0.802                      # the track's own (half-time) beat
START = FIRST + 10 * HB; CUT = 68 * BEAT; LAST = FIRST + 172 * HB   # 8.965 s, 27.755 s, 141.21 s
XF = int(.012 * SR)
a = track(START, CUT + .05); b = track(LAST, DUR - CUT + .05)
m = np.zeros((N, 2)); n = int(round(CUT * SR)); m[:n] = a[:n]
fo = a[n:n + XF] * np.linspace(1, 0, len(a[n:n + XF]))[:, None]; m[n:n + len(fo)] += fo
bb = b[:N - n].copy(); bb[:XF] *= np.linspace(0, 1, XF)[:, None]; m[n:n + len(bb)] += bb
fin = int(.02 * SR); m[:fin] *= np.linspace(0, 1, fin)[:, None]
fo = int(.6 * SR); m[-fo:] *= (np.linspace(1, 0, fo) ** 1.5)[:, None]
m = m / np.max(np.abs(m)) * 0.89                  # peak about -1 dBFS, no other processing
print('start', round(START, 3), 'cut', round(CUT, 3), 'last bar', round(LAST, 3), 'duration', round(DUR, 3),
      'peak', round(float(np.max(np.abs(m))), 2), 'rms', round(float(np.sqrt(np.mean(m ** 2))), 3))
w = wave.open(os.path.join(here, os.environ.get('OUT', 'music.wav')), 'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR)
w.writeframes((m * 32767).astype('<i2').tobytes()); w.close()
