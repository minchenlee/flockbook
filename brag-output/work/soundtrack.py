# Placeholder soundtrack for the Resources brag (synthesised; swap in a Pixabay track): 120 BPM, A minor / C major, 31.5 s. Music and effects share one beat grid.
import numpy as np, wave
SR=44100; DUR=31.5; BEAT=0.5; N=int(SR*DUR)
rng=np.random.default_rng(3)
L=np.zeros(N); R=np.zeros(N)
def add(sig,t,gain=1.0,pan=0.0):
    i=int(round(t*SR)); 
    if i>=N: return
    sig=sig[:N-i]
    L[i:i+len(sig)]+=sig*gain*(1-max(pan,0)*0.6); R[i:i+len(sig)]+=sig*gain*(1+min(pan,0)*0.6)
def env(n,a,d,curve=4.0):
    t=np.arange(n)/SR; e=np.exp(-t*curve/d); e[:max(1,int(a*SR))]*=np.linspace(0,1,max(1,int(a*SR))); 
    fade=min(n,200); e[-fade:]*=np.linspace(1,0,fade); return e
def lp(x,fc):
    a=1-np.exp(-2*np.pi*fc/SR); y=np.empty_like(x); z=0.0
    for i in range(len(x)): z+=a*(x[i]-z); y[i]=z
    return y
def hp(x,fc): return x-lp(x,fc)
f=lambda m: 440*2**((m-69)/12)
def kick():
    n=int(.32*SR); t=np.arange(n)/SR; ph=2*np.pi*(48*t+ (150-48)*0.035*(1-np.exp(-t/0.035)))
    return np.sin(ph)*env(n,.001,.22,5)
def hat(d=.04):
    n=int(d*2*SR); return hp(rng.standard_normal(n),7000)*env(n,.001,d,6)
def clap():
    n=int(.18*SR); x=hp(lp(rng.standard_normal(n),5000),900); e=env(n,.002,.11,5)
    return x*e
def pluck(m,d=.28,bright=1.0):
    n=int(d*2.2*SR); t=np.arange(n)/SR; fr=f(m)
    x=np.sin(2*np.pi*fr*t)+.35*bright*np.sin(2*np.pi*2*fr*t)*np.exp(-t*9)+.15*bright*np.sin(2*np.pi*3*fr*t)*np.exp(-t*14)
    return x*env(n,.004,d,4.5)
def bass(m,d=.42):
    n=int(d*SR); t=np.arange(n)/SR; fr=f(m)
    x=np.sin(2*np.pi*fr*t)+.3*np.sin(2*np.pi*2*fr*t)+.12*np.sin(2*np.pi*3*fr*t)
    e=np.ones(n); a=int(.006*SR); e[:a]=np.linspace(0,1,a); r=int(.08*SR); e[-r:]=np.linspace(1,0,r)
    return np.tanh(x*1.4)*e
def pad(notes,d):
    n=int(d*SR); t=np.arange(n)/SR; x=np.zeros(n)
    for m in notes:
        for det in (-.004,.004): x+=np.sin(2*np.pi*f(m)*(1+det)*t)+.2*np.sin(2*np.pi*2*f(m)*(1+det)*t)
    e=np.ones(n); a=int(.25*SR); e[:a]=np.linspace(0,1,a)**2; r=int(.5*SR); e[-r:]*=np.linspace(1,0,r)
    return x/len(notes)*e
def whoosh(d=.45):
    n=int(d*SR); x=rng.standard_normal(n); x=hp(lp(x,3200),500); e=np.linspace(0,1,n)**2.5; e[-300:]*=np.linspace(1,0,300); return x*e
def blip(m,d=.09):
    n=int(d*2.5*SR); t=np.arange(n)/SR; return np.sin(2*np.pi*f(m)*t)*env(n,.003,d,5)
def tick():
    n=int(.02*SR); return hp(rng.standard_normal(n),3000)*env(n,.0005,.008,5)

# bars of 2 s (video time). chords: (root for bass, pad notes, arp notes)
import json, os, wave as _w
Am=(45,[57,60,64,67],[69,72,76,79]); F=(41,[57,60,65,69],[69,72,77,81]); C=(48,[55,60,64,67],[67,72,76,79]); G=(43,[55,59,62,67],[67,71,74,79])
bars=[Am,Am, F,G, Am,C, F,G, Am,C, F,G, Am,C, F,G]   # 16 bars; the end card's chord lands at 28.0 s (video beat 56)
for b,(root,pn,ar) in enumerate(bars):
    t0=b*2.0
    hook=b<2; build=b==2; full=3<=b<=12; tail=b>=13 and t0<28.0
    add(pad(pn,2.05),t0,0.035 if hook else 0.05)
    for k in range(4):
        tb=t0+k*BEAT
        if tb>=28.0: break
        if full or (build and k%2==0) or tail: add(kick(),tb,0.55 if full or tail else 0.4)
        if hook and k==0: add(kick(),tb,0.3)
        if full and k in (1,3): add(clap(),tb,0.10,0.1)
        add(hat(),tb+.25,0.03 if hook else 0.045,-0.2)
        if full: add(hat(.025),tb,0.02,0.25); add(hat(.02),tb+.375,0.015,0.3)
    if (full or build or tail) and t0<28.0:
        add(bass(root,.45),t0,0.26); add(bass(root,.3),t0+.75,0.22); add(bass(root+12,.2),t0+1.25,0.14); add(bass(root+7,.4),t0+1.5,0.22)
    if hook:
        for k in range(8): add(pluck(ar[0] if k%2==0 else ar[2],.12,.5),t0+k*.25,0.05,(-1)**k*.4)
    if full or tail:
        pat=[0,2,1,3,2,1,3,2]
        for k,p in enumerate(pat):
            if t0+k*.25<28.0: add(pluck(ar[p],.2),t0+k*.25,0.075,(-1)**k*.35)
add(pad([48,55,60,64,67,72],3.4),28.0,0.07); add(pluck(84,.9),28.0,0.07); add(pluck(79,.9),28.0,0.06,.3); add(kick(),28.0,0.5); add(bass(36,1.4),28.0,0.22)

# effects: the owner's sound pack (work/sfx44, not committed); event times are on the composition's timeline and go
# through timemap.json, each sample placed so its loudest moment lands on the event
TM=json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'timemap.json')))
def to_video(t):
    p=TM['points']; i=0
    while i<len(p)-2 and t>=p[i+1][1]: i+=1
    return (p[i][0]+(t-p[i][1])*(p[i+1][0]-p[i][0])/(p[i+1][1]-p[i][1]))*60/TM['bpm']
def sample(name):
    w=_w.open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'sfx44',name+'.wav')); x=np.frombuffer(w.readframes(w.getnframes()),'<i2').astype(float)/32768; w.close()
    return x.reshape(-1,2)
PEAK={'swoop':.25,'drawer':.17,'swish':.07,'arrive':.25,'emblem':.05,'glide':.03}
def sfx(name,t,gain=1.0,pan=0.0):
    if os.environ.get('NOSFX'): return
    if 5.0<=t<19.5: gain*=2.2   # the product scene's clicks must read over the groove (measured 7-18 dB under it at 1x)
    x=sample(name); i=int(round((to_video(t)-PEAK.get(name,0.0))*SR))
    if i<0: x=x[-i:]; i=0
    x=x[:N-i]
    L[i:i+len(x)]+=x[:,0]*gain*(1-max(pan,0)*0.5); R[i:i+len(x)]+=x[:,1]*gain*(1+min(pan,0)*0.5)
A=5.0
sfx('hint',2.2,.5)                                     # "Resources keeps them in one list."
sfx('popover',2.65,.3)                                 # "New in Flockbook v0.15"
sfx('swoop',A-0.2,.35); sfx('swish',A,.40)             # into the window
sfx('appear',A+.5,.25)
for k,tt in enumerate([.85,1.05,1.25]): sfx('tab',A+tt,.14,(-1)**k*.3)   # the links arrive
sfx('appear',A+1.5,.14)
sfx('dot',A+2.25,.45,.2)                                # the badge: 4 new
sfx('thock',A+2.9,.42,.2); sfx('drawer',A+2.95,.5,.3)   # click, the window opens
sfx('tally',A+3.15,.25,.3)
for k in range(4): sfx('stack',A+3.2+k*.125,.12,(-1)**k*.2)   # rows fill in
sfx('thock',A+5.4,.42,.2); sfx('popover',A+5.45,.45)    # a doc: its app opens
sfx('thock',A+7.0,.3,-.2); sfx('swish',A+7.05,.22)      # closed
sfx('glide',A+7.5,.22,.2)                               # the list scrolls
sfx('thock',A+8.4,.42,.2); sfx('popover',A+8.45,.45)    # a link: the browser opens
for k in range(3): sfx('stack',A+8.55+k*.1,.1,(-1)**k*.2)
sfx('thock',A+9.55,.3,-.2); sfx('swish',A+9.6,.22)      # closed
sfx('thock',A+10.5,.42,.2); sfx('check',A+10.55,.5,.2)  # a command: Copied.
sfx('tab',A+12.2,.2,.2)                                # hover: the row's actions
sfx('thock',A+12.75,.42,.2); sfx('glide',A+12.9,.2); sfx('swish',A+13.05,.3,-.2)  # Show in chat, the chat scrolls
sfx('swish',A+14.5,.35); sfx('arrive',A+14.85,.5)       # end card

mix=np.stack([L,R],1)
mix=np.tanh(mix*1.5)/np.tanh(1.5)
fin=int(.02*SR); mix[:fin]*=np.linspace(0,1,fin)[:,None]
fo=int(1.2*SR); mix[-fo:]*=(np.linspace(1,0,fo)**1.5)[:,None]
mix=mix/np.max(np.abs(mix))*0.84
print('peak',np.max(np.abs(mix)),'rms',np.sqrt(np.mean(mix**2)))
w=wave.open(os.environ.get('OUT','music.wav'),'wb'); w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR); w.writeframes((mix*32767).astype('<i2').tobytes()); w.close()
