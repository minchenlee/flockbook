// Usage: node render.mjs stills 1.2 3.0 ...   |   node render.mjs all
import { createRequire } from 'node:module';
import { mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = path.dirname(fileURLToPath(import.meta.url));
// SCALE maps video time to the composition's own timeline (written at 120 BPM): SCALE = track BPM / 120.
const FPS = 30, SCALE = Number(process.env.SCALE || 1), DUR = Number(process.env.DUR || 31.846);
const [mode, ...rest] = process.argv.slice(2);
// TIMEMAP=timemap.json: video seconds -> composition seconds through beat-aligned points (see the file); else SCALE.
import { readFileSync } from 'node:fs';
const tm = process.env.TIMEMAP ? JSON.parse(readFileSync(path.join(here, process.env.TIMEMAP), 'utf8')) : null;
function toComp(sec) {
  if (!tm) return sec * SCALE;
  const b = sec * tm.bpm / 60, p = tm.points; let i = 0; while (i < p.length - 2 && b >= p[i + 1][0]) i++;
  return p[i][1] + (b - p[i][0]) * (p[i + 1][1] - p[i][1]) / (p[i + 1][0] - p[i][0]);
}
const browser = await chromium.launch();
const P45 = process.env.FORMAT === '45';   // FORMAT=45: the 4:5 social version, 1080x1350
const page = await browser.newPage({ viewport: P45 ? { width: 1080, height: 1350 } : { width: 1920, height: 1080 }, deviceScaleFactor: Number(process.env.DSF || 1) });
page.on('console', (m) => { if (m.type() === 'error') console.log('console:', m.text()); });
page.on('pageerror', (e) => console.log('pageerror:', e.message));
await page.goto('file://' + path.join(here, 'composition.html') + (P45 ? '#45' : ''));
await page.evaluate(() => window.ready);
// warm every scene once so background-image pieces are decoded before capture
for (let t = 0; t < 23.5; t += 0.5) await page.evaluate((t) => window.seek(t), t);
if (mode === 'stills') {
  mkdirSync(path.join(here, process.env.OUT || 'stills2'), { recursive: true });
  for (const s of rest) {
    const t = Number(s);
    await page.evaluate((t) => window.seek(t), t);
    await page.screenshot({ path: path.join(here, process.env.OUT || 'stills2', `t${t.toFixed(2).padStart(5, '0')}.jpg`), type: 'jpeg', quality: 80 });
  }
} else {
  mkdirSync(path.join(here, process.env.FRAMES || 'frames2'), { recursive: true });
  for (let f = Number(process.env.START || 0); f < Number(process.env.END || FPS * DUR); f++) {
    await page.evaluate((t) => window.seek(t), toComp(f / FPS));
    await page.screenshot({ path: path.join(here, process.env.FRAMES || 'frames2', `f${String(f).padStart(4, '0')}.jpg`), type: 'jpeg', quality: 96 });
    if (f % 90 === 0) console.log('frame', f);
  }
}
await browser.close();
