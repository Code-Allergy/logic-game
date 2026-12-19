// Underruns and click latency of the web build's audio in headless Chromium.
//
//   node scripts/web-audio-underruns.js <dist dir> [--scenario title|editor|nes-worker|nes-main|click]
//        [--seconds 60] [--early 0..1] [--stall ms] [--click x,y] [--warm 5] [--viewport 1280x720]
//
// The audio backend (cpal's WebAudio host) fills a buffer from a JS callback
// and schedules it with `AudioBufferSourceNode.start(when)`. A buffer whose
// `when` is already behind `AudioContext.currentTime` when it is scheduled
// is an underrun: the part of it that is past is never heard. The script
// wraps `start` (before any page script) and counts those, per minute, and
// sums how much audio they lost. It also records the sound level of every
// scheduled 128-frame block, so a click can be found in the stream: the
// "click" scenario clicks the page, finds the first block that is louder than
// the room tone before it, and reports the time from the pointer event to
// (a) the buffer callback that carried it and (b) its playback time.
//
// Scenarios: `title` (title screen: the room-tone bed and the interface),
// `editor` (nestest in the NES workspace, opened and paused: the clock
// voice off),
// `nes-worker` / `nes-main` (the workspace running unlimited, the simulation
// in a worker or in the page: `?sim=main`), `click` (title screen, one click
// every 2 s).
//
// Headless Chromium has no GPU: frames are software-rendered and slow, so
// stalls are far more frequent than on a real machine; a small --viewport
// makes frames cheaper. Needs `playwright`.
//
// The NES scenarios need nestest for its (shipped empty) cartridge: NES_ROM,
// default nes/roms/other/nestest.nes (`sh nes/tests/fetch_roms.sh other`);
// see scripts/web-bench-common.js. The script stops if the page refuses the
// workspace or it does not run.
const http = require('http');
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');
const { handBenchRom, waitForTicks } = require('./web-bench-common');

const args = process.argv.slice(2);
const dir = path.resolve(args[0]);
const opt = (name, dflt) => {
  const i = args.indexOf('--' + name);
  return i >= 0 ? args[i + 1] : dflt;
};
const scenario = opt('scenario', 'title');
const seconds = +opt('seconds', 60);
const warm = +opt('warm', 5);
const early = opt('early', '');
const stall = +opt('stall', 0);
const [vw, vh] = opt('viewport', '1280x720').split('x').map(Number);
// Where the title's Theme button is (a 1280x720 page; 320,250 at 640x360).
const [cx, cy] = opt('click', `${vw / 2},${vh * 0.6}`).split(',').map(Number);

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

// Runs in the page before anything else.
function instrument() {
  const A = (window.__aud = { starts: [], clicks: [], frames: [], ctxRate: 0 });
  let ctxRef = null;
  const data = new WeakMap();
  const copy = AudioBuffer.prototype.copyToChannel;
  AudioBuffer.prototype.copyToChannel = function (src, ch, off) {
    let d = data.get(this);
    if (!d) data.set(this, (d = []));
    d[ch] = Float32Array.from(src);
    return copy.apply(this, arguments);
  };
  const start = AudioBufferSourceNode.prototype.start;
  AudioBufferSourceNode.prototype.start = function (when) {
    const ctx = this.context;
    const now = ctx.currentTime;
    A.ctxRate = ctx.sampleRate;
    ctxRef = ctx;
    const d = this.buffer && data.get(this.buffer);
    const blocks = [];
    if (d && d[0]) {
      for (let o = 0; o + 128 <= d[0].length; o += 128) {
        let s = 0;
        for (let c = 0; c < d.length; c++) for (let i = o; i < o + 128; i++) s += d[c][i] * d[c][i];
        blocks.push(Math.sqrt(s / (128 * d.length)));
      }
    }
    A.starts.push({ perf: performance.now(), now, when: when || 0, len: this.buffer ? this.buffer.length : 0, blocks });
    return start.apply(this, arguments);
  };
  window.addEventListener('pointerdown', () => {
    const t = performance.now();
    // The context the backend opened: the one that last scheduled a buffer.
    A.clicks.push({ perf: t, now: ctxRef ? ctxRef.currentTime : 0 });
  }, true);
  const raf = (t) => { A.frames.push(t); requestAnimationFrame(raf); };
  requestAnimationFrame(raf);
}

const median = (a) => { const s = [...a].sort((x, y) => x - y); return s[Math.floor(s.length / 2)]; };

server.listen(0, async () => {
  const port = server.address().port;
  const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required'] });
  const page = await browser.newPage({ viewport: { width: vw, height: vh } });
  page.on('pageerror', (e) => console.error('[pageerror]', e.message));
  await page.addInitScript(instrument);
  // A synthetic stall: the main thread busy for --stall ms once a second, as a
  // slow frame would be. The title screen is otherwise clean at a small viewport.
  if (stall > 0) await page.addInitScript(`setInterval(() => { const e = performance.now() + ${stall}; while (performance.now() < e); }, 1000);`);
  if (early !== '') await page.addInitScript(`window.__gqEarly = ${+early};`);
  const bench = scenario === 'editor' || scenario.startsWith('nes');
  const q = bench ? '?bench=nes' + (scenario === 'nes-main' ? '&sim=main' : '') : '';
  if (bench) await handBenchRom(page, 'nes');
  await page.goto(`http://127.0.0.1:${port}/${q}`);
  await page.waitForTimeout(8000);
  // A click unlocks the audio (docs/audio.md, The web).
  await page.mouse.click(vw - 5, vh - 5);
  if (bench) await waitForTicks(page);
  if (scenario === 'editor') {
    await page.keyboard.press('Space');
    await page.waitForTimeout(1000);
    console.error('running after Space:', await page.evaluate(() => window.__gq && window.__gq.running));
  }
  await page.waitForTimeout(warm * 1000);
  const t0 = await page.evaluate(() => ({ n: window.__aud.starts.length, c: window.__aud.clicks.length, f: window.__aud.frames.length }));
  const clickTimes = [];
  const end = Date.now() + seconds * 1000;
  while (Date.now() < end) {
    if (scenario === 'click') {
      await page.mouse.move(cx, cy);
      await page.mouse.click(cx, cy); // the title's "Theme" button
    }
    await page.waitForTimeout(scenario === 'click' ? 2000 : 1000);
  }
  const A = await page.evaluate(() => window.__aud);
  const starts = A.starts.slice(t0.n);
  const late = starts.filter((s) => s.when < s.now - 1e-4);
  const minutes = (starts[starts.length - 1].perf - starts[0].perf) / 60000;
  const dur = starts[0].len / A.ctxRate;
  const frames = A.frames.slice(t0.f);
  const fi = frames.slice(1).map((t, i) => t - frames[i]);
  const out = {
    scenario, viewport: `${vw}x${vh}`, sim: scenario === 'nes-main' ? 'main' : bench ? 'worker' : '-',
    bufferMs: +(dur * 1000).toFixed(1), buffers: starts.length, seconds: +(minutes * 60).toFixed(1),
    lateBuffers: late.length, latePerMinute: +(late.length / minutes).toFixed(1),
    lostMsPerMinute: +(late.reduce((a, s) => a + (s.now - s.when) * 1000, 0) / minutes).toFixed(0),
    worstLateMs: +Math.max(0, ...late.map((s) => (s.now - s.when) * 1000)).toFixed(0),
    // How far ahead of the playback position a buffer is scheduled: the stall it survives.
    leadMs: { min: +(Math.min(...starts.map((s) => s.when - s.now)) * 1000).toFixed(0), median: +(median(starts.map((s) => s.when - s.now)) * 1000).toFixed(0) },
    framesPerSecond: +(1000 / (fi.reduce((a, b) => a + b, 0) / fi.length)).toFixed(1),
    worstFrameMs: +Math.max(...fi).toFixed(0),
  };
  if (scenario === 'click') {
    // Room-tone level: the median block RMS; a click is the first block > 4x it
    // (and above an absolute floor) after the pointer event.
    const all = starts.flatMap((s) => s.blocks);
    const base = median(all);
    const lat = [];
    const clicks = A.clicks.slice(t0.c);
    for (const c of clicks) {
      for (let k = 0; k < A.starts.length; k++) {
        const s = A.starts[k];
        if (s.perf < c.perf) continue;
        const j = s.blocks.findIndex((b) => b > Math.max(4 * base, 0.004));
        if (j >= 0) {
          const bufWait = s.perf - c.perf;
          const playAt = s.when + (j * 128) / A.ctxRate;
          lat.push({ callbackMs: +bufWait.toFixed(0), playbackMs: +((playAt - c.now) * 1000).toFixed(0) });
          break;
        }
      }
    }
    out.roomToneRms = +base.toFixed(5);
    out.clicks = lat.length;
    out.clickToCallbackMs = { median: median(lat.map((l) => l.callbackMs)), max: Math.max(...lat.map((l) => l.callbackMs)) };
    out.clickToPlaybackMs = { median: median(lat.map((l) => l.playbackMs)), max: Math.max(...lat.map((l) => l.playbackMs)) };
  }
  console.log(JSON.stringify(out));
  await browser.close();
  server.close();
});
