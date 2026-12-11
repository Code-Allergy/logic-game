// What the scripts that open the web build with `?bench=<workspace>`
// (src/sim/webbench.rs) share: handing the NES its cartridge, and making
// sure the workspace runs before anything is measured.
//
// The built-in NES ships with an empty cartridge slot, which the page
// refuses to bench (`window.__gq.error`). For `nes`, the ROM in NES_ROM
// (default nes/roms/other/nestest.nes: `sh nes/tests/fetch_roms.sh other`)
// is handed to the page as `window.__gqBenchRom` before its scripts run,
// and the page inserts it as the editor would.
const fs = require('fs');
const path = require('path');

function fail(message) {
  console.error(message);
  process.exit(1);
}

// Call before `page.goto`.
async function handBenchRom(page, bench) {
  if (bench !== 'nes') return;
  const rom = process.env.NES_ROM || path.join(__dirname, '../nes/roms/other/nestest.nes');
  if (!fs.existsSync(rom)) {
    fail(`?bench=nes needs a ROM for the NES's empty cartridge at ${rom}: ` +
      'sh nes/tests/fetch_roms.sh other, or set NES_ROM');
  }
  await page.addInitScript((b64) => {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    window.__gqBenchRom = bytes;
  }, fs.readFileSync(rom).toString('base64'));
}

// Wait until the bench workspace ticks, and keeps ticking; exit with a
// message if the page refused it or it never ran.
async function waitForTicks(page, timeoutMs = 120000) {
  await page.waitForFunction(() => window.__gq && (window.__gq.tick > 0 || window.__gq.error),
    null, { timeout: timeoutMs }).catch(() => {});
  const gq = await page.evaluate(() => window.__gq || null);
  if (gq && gq.error) fail(`refused: ${gq.error}`);
  if (!gq || !(gq.tick > 0)) fail(`the bench workspace did not start within ${timeoutMs / 1000} s`);
  await page.waitForTimeout(1000);
  const later = await page.evaluate(() => window.__gq && window.__gq.tick);
  if (!(later > gq.tick)) fail(`the bench workspace stopped at tick ${gq.tick}`);
}

module.exports = { handBenchRom, waitForTicks, fail };
