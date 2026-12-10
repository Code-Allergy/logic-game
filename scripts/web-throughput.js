// Simulation throughput of the real web app in headless Chromium: the
// game opens a built-in workspace (`?bench=gb`: Libbet in its cartridge;
// the built-in NES ships with an empty cartridge, which the page refuses),
// runs it unlimited, and the script samples the tick counter the page
// publishes (`window.__gq`, src/sim/webbench.rs).
//
//   node scripts/web-throughput.js <dist dir> [--mode worker|main] [--seconds 20]
//        [--warm 8] [--bench gb] [--runs 3] [--viewport 1280x720] [--watch]
//
// Headless Chromium has no GPU: the page renders in software, so its frame
// rate (printed with every result) is far below a real machine's, and a
// small --viewport raises it. The in-frame engine gets 8 ms of every frame,
// so its rate follows the frame rate; the worker's does not.
//
// Prints one JSON object per run: ticks per second (median over the
// samples), the fraction of the NES clock that is, frames per second, the
// median frame interval, and where the simulation ran. Needs `playwright`.
const http = require('http');
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const args = process.argv.slice(2);
const dir = path.resolve(args[0]);
const opt = (name, dflt) => {
  const i = args.indexOf('--' + name);
  return i >= 0 ? args[i + 1] : dflt;
};
const mode = opt('mode', 'worker');
const seconds = +opt('seconds', 20);
const warm = +opt('warm', 8);
const bench = opt('bench', 'gb');
const runs = +opt('runs', 3);
const watch = args.includes('--watch');
const [vw, vh] = opt('viewport', '1280x720').split('x').map(Number);
const CLOCK = { nes: 5369318, gb: 4194304, riscv: 1e6 }[bench] || 1e6;

const types = {
  '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm',
  '.json': 'application/json', '.png': 'image/png', '.ogg': 'audio/ogg', '.wav': 'audio/wav',
};
const server = http.createServer((req, res) => {
  let p = decodeURIComponent(req.url.split('?')[0]);
  if (p === '/') p = '/index.html';
  const f = path.join(dir, p);
  fs.readFile(f, (e, b) => {
    if (e) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { 'content-type': types[path.extname(f)] || 'application/octet-stream' });
    res.end(b);
  });
});

const median = (a) => { const s = [...a].sort((x, y) => x - y); return s[Math.floor(s.length / 2)]; };

server.listen(0, async () => {
  const port = server.address().port;
  const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  for (let r = 0; r < runs; r++) {
    const page = await browser.newPage({ viewport: { width: vw, height: vh } });
    page.on('pageerror', (e) => console.error('[pageerror]', e.message));
    page.on('console', (m) => { if (/error|panick|worker/i.test(m.text())) console.error('[page]', m.text().slice(0, 200)); });
    await page.addInitScript(() => {
      window.__raf = [];
      let last = performance.now();
      const loop = (t) => { window.__raf.push(t - last); last = t; requestAnimationFrame(loop); };
      requestAnimationFrame(loop);
    });
    const q = `?bench=${bench}` + (mode === 'main' ? '&sim=main' : '') + (watch ? '&watch=1' : '');
    await page.goto(`http://127.0.0.1:${port}/${q}`);
    await page.waitForFunction(() => window.__gq && (window.__gq.tick > 0 || window.__gq.error), null, { timeout: 120000 }).catch(() => {});
    const refused = await page.evaluate(() => window.__gq && window.__gq.error);
    if (refused) {
      console.error(`refused: ${refused}`);
      process.exit(1);
    }
    await page.waitForTimeout(warm * 1000);
    await page.evaluate(() => { window.__raf = []; });
    const samples = [];
    let prev = await page.evaluate(() => window.__gq && window.__gq.tick);
    let t0 = Date.now();
    for (let i = 0; i < seconds; i++) {
      await page.waitForTimeout(1000);
      const tick = await page.evaluate(() => window.__gq && window.__gq.tick);
      const now = Date.now();
      samples.push((tick - prev) / ((now - t0) / 1000));
      prev = tick; t0 = now;
    }
    const raf = await page.evaluate(() => window.__raf);
    const gq = await page.evaluate(() => window.__gq);
    const rate = median(samples);
    console.log(JSON.stringify({
      mode: gq && gq.mode, waveChanges: gq && gq.waveChanges, run: r + 1, ticksPerSecond: Math.round(rate),
      percentOfRealTime: +(100 * rate / CLOCK).toFixed(1),
      framesPerSecond: +(1000 / (raf.reduce((a, b) => a + b, 0) / raf.length)).toFixed(1),
      medianFrameMs: +median(raf).toFixed(1), samples: samples.map((s) => Math.round(s)),
    }));
    await page.close();
  }
  await browser.close();
  server.close();
});
