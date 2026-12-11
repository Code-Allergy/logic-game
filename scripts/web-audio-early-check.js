// Checks src/audio/web_early.js on its own in headless Chromium, against a
// stand-in for cpal 0.17's WebAudio scheduling (two buffers of one period,
// each rescheduled from its `ended` event at max(cursor, currentTime)).
//
//   node scripts/web-audio-early-check.js
//
// 1. Running context: the queue left when a refill runs (median) is about
//    one period without the early refill and about two with it.
// 2. Suspended context (as before a user gesture): the scheduling cursor
//    must not run ahead of the stopped audio clock. Refilling on wall-clock
//    time queued silence there, which later sounds waited behind.
// Exits non-zero if either fails. Needs `playwright`.
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const SOURCE = fs.readFileSync(path.join(__dirname, '..', 'src', 'audio', 'web_early.js'), 'utf8');
const PERIOD = 2048 / 44100;

async function run(page, early, suspend) {
  return page.evaluate(
    async ({ src, suspend, period }) => {
      new Function(src)();
      const ctx = new AudioContext({ sampleRate: 44100 });
      if (suspend) await ctx.suspend();
      else await ctx.resume();
      let cursor = 0;
      const leads = [];
      const bufs = [ctx.createBuffer(2, 2048, 44100), ctx.createBuffer(2, 2048, 44100)];
      function schedule(i) {
        leads.push(cursor - ctx.currentTime);
        const s = ctx.createBufferSource();
        s.buffer = bufs[i];
        s.connect(ctx.destination);
        s.addEventListener('ended', () => schedule(i));
        const when = Math.max(cursor, ctx.currentTime);
        s.start(when);
        cursor = when + period;
      }
      schedule(0);
      schedule(1);
      await new Promise((r) => setTimeout(r, 3000));
      const ahead = cursor - ctx.currentTime;
      const l = leads.slice(4).sort((a, b) => a - b);
      await ctx.close();
      return { ahead, median: l.length ? l[l.length >> 1] : null };
    },
    { src: SOURCE.replace('@EARLY@', String(early)), suspend, period: PERIOD },
  );
}

(async () => {
  const browser = await chromium.launch({ args: ['--autoplay-policy=no-user-gesture-required'] });
  let ok = true;
  const check = (name, pass, detail) => {
    console.log(`${pass ? 'ok  ' : 'FAIL'} ${name}: ${detail}`);
    ok = ok && pass;
  };
  for (const early of [0, 1]) {
    const page = await browser.newPage();
    const r = await run(page, early, false);
    const want = (1 + early) * PERIOD;
    check(`running, early ${early}`, Math.abs(r.median - want) < 0.5 * PERIOD,
      `queue at refill ${(r.median * 1000).toFixed(1)} ms (want about ${(want * 1000).toFixed(1)})`);
    await page.close();
  }
  const page = await browser.newPage();
  const r = await run(page, 1, true);
  check('suspended, early 1', r.ahead <= 2 * PERIOD + 0.001,
    `cursor ${(r.ahead * 1000).toFixed(1)} ms ahead of the stopped clock (at most ${(2 * PERIOD * 1000).toFixed(1)})`);
  await browser.close();
  process.exit(ok ? 0 : 1);
})();
