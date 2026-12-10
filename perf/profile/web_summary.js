// Self time of a .cpuprofile by category and per function:
//   node perf/profile/web_summary.js <file.cpuprofile> [top]
const fs = require('fs');
const p = JSON.parse(fs.readFileSync(process.argv[2]));
const top = +(process.argv[3] || 25);
const byId = new Map(p.nodes.map((n) => [n.id, n]));
const count = new Map();
for (const s of p.samples) count.set(s, (count.get(s) || 0) + 1);
const total = p.samples.length;
const self = new Map();
const cat = new Map();
const classify = (n) => {
  const f = n.callFrame; const name = f.functionName; const url = f.url || '';
  if (name === '(idle)') return 'idle';
  if (name === '(program)' || name === '(garbage collector)') return name;
  if (/^(settle|commit|key)\d*$|^\$?jit|^f\d+$/.test(name) || (url === '' && /^\d+$/.test(name))) return 'JIT (generated wasm)';
  if (url.endsWith('.wasm') || /wasm:\/\//.test(url) || f.scriptId && /wasm/.test(url)) {
    if (/logi_sim/.test(name)) return 'wasm logi-sim';
    if (/gate_quest|sim_worker/.test(name)) return 'wasm game';
    if (/bevy|wgpu|naga|egui/.test(name)) return 'wasm bevy/wgpu/egui';
    if (/postcard|serde/.test(name)) return 'wasm serde/postcard';
    return 'wasm other';
  }
  if (url) return 'JS';
  return 'native/other';
};
for (const [id, c] of count) {
  const n = byId.get(id); const f = n.callFrame;
  const key = `${f.functionName || '(anon)'}  ${(f.url || '').split('/').pop()}`;
  self.set(key, (self.get(key) || 0) + c);
  const k = classify(n); cat.set(k, (cat.get(k) || 0) + c);
}
const dur = (p.endTime - p.startTime) / 1e6;
console.log(`${process.argv[2]}: ${total} samples over ${dur.toFixed(1)} s`);
for (const [k, v] of [...cat].sort((a, b) => b[1] - a[1])) console.log(`  ${(100 * v / total).toFixed(2).padStart(6)}%  ${k}`);
console.log(' top self:');
for (const [k, v] of [...self].sort((a, b) => b[1] - a[1]).slice(0, top)) console.log(`  ${(100 * v / total).toFixed(2).padStart(6)}%  ${k.slice(0, 150)}`);
