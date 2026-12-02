# Soundtrack for the Resources brag: the owner's track, cut to the video. No effects (owner, 12-02).
# "Minimal Abstraction" by berrydeep (Pixabay; work/track/, not committed): 130 BPM, first beat 0.46 s, a beat 0.4615 s.
# Video 0-27.69 s is the track from bar 5 (9.69 s), so its bass entry (bar 8, 15.23 s) lands on the window rising at 5.54 s
# (video beat 12) and its full drop (bar 16, 30.0 s) on the Copy scene (beat 44). At video beat 60 (27.69 s, the end card;
# track bar 21, a bar line) it cuts to bar 63 (116.77 s), where the drums drop out, and fades out. 69 beats, 31.85 s.
import numpy as np, wave, os, subprocess
SR = 44100; BEAT = 60 / 130; DUR = 69 * BEAT; N = int(round(DUR * SR))
here = os.path.dirname(os.path.abspath(__file__))
def track(start, dur):
    raw = subprocess.run(['ffmpeg', '-loglevel', 'error', '-ss', f'{start:.4f}', '-t', f'{dur:.4f}', '-i', os.path.join(here, 'track', 'minimal-abstraction.mp3'),
                          '-f', 's16le', '-ac', '2', '-ar', str(SR), '-'], capture_output=True, check=True).stdout
    return np.frombuffer(raw, '<i2').astype(float).reshape(-1, 2) / 32768
FIRST = 0.46
START = FIRST + 20 * BEAT; CUT = 60 * BEAT; LAST = FIRST + 252 * BEAT   # 9.69 s, 27.69 s, 116.77 s
XF = int(.012 * SR)
a = track(START, CUT + .05); b = track(LAST, DUR - CUT + .05)
m = np.zeros((N, 2)); n = int(round(CUT * SR)); m[:n] = a[:n]
fo = a[n:n + XF] * np.linspace(1, 0, len(a[n:n + XF]))[:, None]; m[n:n + len(fo)] += fo
bb = b[:N - n].copy(); bb[:XF] *= np.linspace(0, 1, XF)[:, None]; m[n:n + len(bb)] += bb
fin = int(.02 * SR); m[:fin] *= np.linspace(0, 1, fin)[:, None]
fo = int(1.6 * SR); m[-fo:] *= (np.linspace(1, 0, fo) ** 1.5)[:, None]
m = m / np.max(np.abs(m)) * 0.89                  # peak about -1 dBFS, no other processing
print('start', round(START, 3), 'cut', round(CUT, 3), 'last bar', round(LAST, 3), 'duration', round(DUR, 3),
      'peak', round(float(np.max(np.abs(m))), 2), 'rms', round(float(np.sqrt(np.mean(m ** 2))), 3))
w = wave.open(os.path.join(here, os.environ.get('OUT', 'music.wav')), 'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR)
w.writeframes((m * 32767).astype('<i2').tobytes()); w.close()
