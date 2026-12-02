# Soundtrack for the Resources brag: the owner's track plus effects from their sound pack, on one 120 BPM grid.
import numpy as np, wave, json, os, subprocess, wave as _w
# Soundtrack: "The Abstract" (fugu_vibes, Pixabay; chosen by the owner; work/track/, not committed), 120 BPM, first beat at 0.04 s.
# Video 0-29 s is the track from 3.04 s, so the bass entry (8.04 s) lands on the window rising at 5.0 s; at 29.0 s (the end
# card, a bar line) it cuts to the track's last bar (86.04 s) and rings out to its end. 33 s.
SR=44100; DUR=33.0; N=int(SR*DUR)
here=os.path.dirname(os.path.abspath(__file__))
def track(start, dur):
    raw=subprocess.run(['ffmpeg','-loglevel','error','-ss',str(start),'-t',str(dur),'-i',os.path.join(here,'track','the-abstract.mp3'),'-f','s16le','-ac','2','-ar',str(SR),'-'],capture_output=True,check=True).stdout
    return np.frombuffer(raw,'<i2').astype(float).reshape(-1,2)/32768
CUT=29.0; XF=int(.012*SR)
a=track(3.04, CUT+.05); b=track(86.04, DUR-CUT)
m=np.zeros((N,2)); n=int(CUT*SR); m[:n]=a[:n]
fo=a[n:n+XF]*np.linspace(1,0,len(a[n:n+XF]))[:,None]; m[n:n+len(fo)]+=fo
bb=b[:N-n].copy(); bb[:XF]*=np.linspace(0,1,XF)[:,None]; m[n:n+len(bb)]+=bb
m*=0.2/np.sqrt(np.mean(m[:n]**2))       # the music's level; the effects sit in it
L=m[:,0].copy(); R=m[:,1].copy()
TM=json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'timemap.json')))
def to_video(t):
    p=TM['points']; i=0
    while i<len(p)-2 and t>=p[i+1][1]: i+=1
    return (p[i][0]+(t-p[i][1])*(p[i+1][0]-p[i][0])/(p[i+1][1]-p[i][1]))*60/TM['bpm']
def sample(name, hp=250):
    # cleaned up: below `hp` Hz out (small percussion lives up top), tail faded 40 dB under the peak, peak set to 0.5
    w=_w.open(os.path.join(here,'sfx44',name+'.wav')); x=np.frombuffer(w.readframes(w.getnframes()),'<i2').astype(float)/32768; w.close()
    x=x.reshape(-1,2).copy(); a=np.exp(-2*np.pi*hp/SR)
    for ch in range(2):
        y=x[:,ch]; lo=0.0; out=np.empty_like(y)
        for k in range(len(y)): lo=a*lo+(1-a)*y[k]; out[k]=y[k]-lo
        x[:,ch]=out
    hop=int(.005*SR); e=np.array([np.sqrt(np.mean(x[k:k+hop]**2)) for k in range(0,len(x)-hop,hop)])+1e-9
    keep=np.where(20*np.log10(e/e.max())>-40)[0]; n=min(len(x),(keep[-1]+1)*hop+int(.03*SR))
    x=x[:n]; f=min(n,int(.03*SR)); x[-f:]*=np.linspace(1,0,f)[:,None]
    return x/np.max(np.abs(x))*0.5, int(np.argmax(e))*hop/SR
_cache={}
def sfx(name,t,gain=1.0,pan=0.0):
    if os.environ.get('NOSFX'): return
    if name not in _cache: _cache[name]=sample(name)
    if 5.0<=t<19.5: gain*=1.75   # the product scene sits on the full beat (kick peaks near -2 dBFS): +5 dB so the clicks read
    x,peak=_cache[name]; i=int(round((to_video(t)-peak)*SR))
    if i<0: x=x[-i:]; i=0
    x=x[:N-i]
    L[i:i+len(x)]+=x[:,0]*gain*(1-max(pan,0)*0.6); R[i:i+len(x)]+=x[:,1]*gain*(1+min(pan,0)*0.6)
A=5.0
# Fine percussion, played in the track's grid: chiclet (a crisp click) for every press, tink (a small metallic hit) when
# something opens, keycap when it closes, bead for Copied and the titles, notch ticks as items arrive, tickertape (a roll
# of tiny ticks) under lists that fill or scroll. Small, high, panned a little, under the music.
CLICK=.42
sfx('tink',2.2,.42,-.15); sfx('bead',2.2,.3,.15)                 # "Resources keeps them in one list."
for k,tt in enumerate([.85,1.05,1.25]): sfx('notch',A+tt,.26,(-1)**k*.35)   # the links arrive
sfx('notch',A+1.5,.22,.3)
sfx('tink',A+2.25,.38,.3)                                        # the badge
sfx('chiclet',A+2.9,CLICK,.3); sfx('tink',A+2.95,.34,.3)          # click: the Resources window opens
sfx('tickertape',A+3.4,.2,.25)                                   # its rows fill
sfx('chiclet',A+5.4,CLICK,-.1); sfx('tink',A+5.45,.34)            # a doc: its app opens
sfx('chiclet',A+7.0,CLICK*.8,-.3); sfx('keycap',A+7.05,.28,-.3)   # closed
sfx('tickertape',A+7.75,.16,.3)                                  # the list scrolls
sfx('chiclet',A+8.4,CLICK,.3); sfx('tink',A+8.45,.34)             # a link: the browser opens
for k in range(3): sfx('notch',A+8.6+k*.125,.16,(-1)**k*.3)        # the page fills in
sfx('chiclet',A+9.55,CLICK*.8,-.3); sfx('keycap',A+9.6,.28,-.3)   # closed
sfx('chiclet',A+10.5,CLICK,.3); sfx('bead',A+10.55,.38,.3)        # a command: Copied.
sfx('chiclet',A+12.75,CLICK,.3)                                   # Show in chat
sfx('tickertape',A+13.4,.24,-.15)                                 # the chat scrolls
sfx('tink',A+14.5,.36,-.2); sfx('bead',A+14.5,.3,.2)              # end card

mix=np.stack([L,R],1)
mix=np.tanh(mix*1.1)/np.tanh(1.1)
fin=int(.02*SR); mix[:fin]*=np.linspace(0,1,fin)[:,None]
fo=int(1.2*SR); mix[-fo:]*=(np.linspace(1,0,fo)**1.5)[:,None]
mix=mix/np.max(np.abs(mix))*0.84
print('peak',np.max(np.abs(mix)),'rms',np.sqrt(np.mean(mix**2)))
w=wave.open(os.environ.get('OUT','music.wav'),'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes((mix*32767).astype('<i2').tobytes()); w.close()
