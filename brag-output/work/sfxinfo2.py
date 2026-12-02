# Per wav: length to -40 dB, attack (to peak), spectral flatness (0 tonal .. 1 noise), centroid, dominant pitch.
import sys, wave, glob, os, numpy as np
rows = []
for f in sorted(glob.glob(os.path.join(sys.argv[1], '*.wav'))):
    w = wave.open(f); sr = w.getframerate(); x = np.frombuffer(w.readframes(w.getnframes()), '<i2').astype(float).reshape(-1, 2).mean(1) / 32768; w.close()
    hop = int(sr * .005); e = np.array([np.sqrt(np.mean(x[i:i + hop] ** 2)) + 1e-9 for i in range(0, len(x) - hop, hop)])
    pk = e.argmax(); db = 20 * np.log10(e / e.max()); tail = np.where(db > -40)[0]; L = (tail[-1] + 1) * .005 if len(tail) else 0
    seg = x[:max(int(L * sr), 512)]; sp = np.abs(np.fft.rfft(seg * np.hanning(len(seg)))) + 1e-12; fr = np.fft.rfftfreq(len(seg), 1 / sr)
    band = (fr > 80) & (fr < 12000); flat = np.exp(np.mean(np.log(sp[band] ** 2))) / np.mean(sp[band] ** 2)
    cen = (sp * fr).sum() / sp.sum(); dom = fr[band][np.argmax(sp[band])]
    rows.append((os.path.basename(f)[:-4], L, pk * .005, flat, cen, dom))
for r in sorted(rows, key=lambda r: r[3]): print(f"{r[0]:12s} len {r[1]:5.2f}s attack {r[2]:4.2f}s flatness {r[3]:.3f} centroid {r[4]:6.0f}Hz dominant {r[5]:6.0f}Hz")
