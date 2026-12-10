// Profile the web build in headless Chromium: the page and the simulator's
// worker, each with the DevTools protocol's sampling profiler (raw CDP over
// the remote debugging port, auto-attached to the dedicated worker). See
// perf/profile/README.md.
//
//   node perf/profile/web_profile.js <trunk dist dir> <out prefix> [query] [warm s] [profile s]
//
// Writes <out prefix>-page.cpuprofile and <out prefix>-worker.cpuprofile
// (open them in DevTools, or summarize with web_summary.js) and prints the
// ticks and frames per second over the profile. VW and VH set the viewport
// (software WebGL draws a small one faster).
const http = require('http');
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const dir = path.resolve(process.argv[2]);
const out = process.argv[3];
const query = process.argv[4] || 'bench=nes';
const warm = +(process.argv[5] || 15);
const secs = +(process.argv[6] || 10);

const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json' };
const server = http.createServer((req, res) => {
  let name = decodeURIComponent(req.url.split('?')[0]);
  if (name === '/') name = '/index.html';
  const file = path.join(dir, name);
  fs.readFile(file, (err, data) => {
    if (err) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { 'Content-Type': types[path.extname(file)] || 'application/octet-stream' });
    res.end(data);
  });
});

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

server.listen(0, async () => {
  const port = 9300 + Math.floor(Math.random() * 500);
  const browser = await chromium.launch({
    args: [`--remote-debugging-port=${port}`, '--autoplay-policy=no-user-gesture-required', '--use-gl=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'],
  });
  const page = await browser.newPage({ viewport: { width: +(process.env.VW||1280), height: +(process.env.VH||800) } });
  page.on('console', (m) => { const t = m.text(); if (!/wgpu|WebGL|GPU stall/.test(t)) console.log('  [page]', t.slice(0, 200)); });
  page.on('pageerror', (e) => console.log('  [pageerror]', e.message.slice(0, 300)));
  const url = `http://127.0.0.1:${server.address().port}/index.html?${query}`;
  await page.goto(url);
  // Unlock audio as a click would.
  await sleep(3000);
  await page.mouse.click(5, 5);

  const ver = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  const ws = new WebSocket(ver.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener('open', r));
  let id = 0; const pending = new Map(); const sessions = [];
  ws.addEventListener('message', (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.rej(new Error(JSON.stringify(msg.error))) : p.res(msg.result); }
    if (msg.method === 'Target.attachedToTarget') {
      sessions.push({ id: msg.params.sessionId, type: msg.params.targetInfo.type, url: msg.params.targetInfo.url });
    }
  });
  const send = (method, params = {}, sessionId) => new Promise((res, rej) => {
    const i = ++id; pending.set(i, { res, rej });
    ws.send(JSON.stringify({ id: i, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
  const { targetInfos } = await send('Target.getTargets');
  const pt = targetInfos.find((t) => t.type === 'page' && t.url.includes('index.html'));
  const { sessionId: pageS } = await send('Target.attachToTarget', { targetId: pt.targetId, flatten: true });
  await send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }, pageS);
  await sleep(500);
  console.log('sessions', sessions.map((s) => `${s.type} ${s.url.slice(-40)}`));

  const t0 = Date.now();
  let gq0;
  while (Date.now() - t0 < warm * 1000) { await sleep(1000); gq0 = await page.evaluate(() => window.__gq); }
  console.log('after warm-up', JSON.stringify(gq0));
  const all = [{ id: pageS, type: 'page' }, ...sessions.filter((s) => s.type === 'worker')];
  for (const s of all) { await send('Profiler.enable', {}, s.id); await send('Profiler.setSamplingInterval', { interval: 200 }, s.id); }
  const a = await page.evaluate(() => ({ ...window.__gq, t: performance.now() }));
  for (const s of all) await send('Profiler.start', {}, s.id);
  await sleep(secs * 1000);
  const b = await page.evaluate(() => ({ ...window.__gq, t: performance.now() }));
  for (const s of all) {
    const { profile } = await send('Profiler.stop', {}, s.id);
    fs.writeFileSync(`${out}-${s.type}.cpuprofile`, JSON.stringify(profile));
  }
  const dt = (b.t - a.t) / 1000;
  console.log(`ticks/s ${((b.tick - a.tick) / dt).toFixed(0)}  frames/s ${((b.frames - a.frames) / dt).toFixed(1)}  mode ${b.mode}`);
  ws.close();
  await browser.close();
  server.close();
});
