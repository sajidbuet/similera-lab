// Browser Worker: fetch the three Icarus wasm files and the MINI-CPU fixture, simulate, report.
import { simulate } from './icarus.js';

const FILES = ['tb_mini_cpu.sv', 'mini_board_top.sv', 'mini_cpu.sv', 'mini_ctrl.sv', 'mini_alu.sv', 'mini_rom.sv', 'mini_ram.sv', 'mini_sync.sv', 'mini_debounce.sv', 'mini_ce_gen.sv'];

self.onmessage = async (ev) => {
  const dir = (ev.data && ev.data.dir) || '../out';
  try {
    const t0 = performance.now();
    const mods = {};
    for (const m of ['ivlpp', 'ivl', 'vvp']) mods[m] = await WebAssembly.compileStreaming(fetch(`${dir}/${m}.wasm`));
    const tLoad = performance.now() - t0;
    const sources = {};
    for (const f of [...FILES, 'mini_defs.svh']) sources[f] = new Uint8Array(await (await fetch(`fixture/${f}`)).arrayBuffer());
    const runs = [];
    let last;
    for (let i = 0; i < 3; i++) {
      const t1 = performance.now();
      last = simulate(mods, { sources, order: FILES, tops: ['tb_mini_cpu'] });
      runs.push({ ok: last.ok, t: last.t, total: performance.now() - t1 });
      if (!last.ok) break;
    }
    const vcd = last.files && last.files.get('/tb_mini_cpu.vcd');
    self.postMessage({ ok: last.ok, dir, ua: navigator.userAgent, loadAndCompileMs: tLoad, runs, stdout: last.stdout, stderr: last.stderr, log: last.log || last.compileLog,
      vcd: vcd ? new TextDecoder().decode(vcd) : null });
  } catch (e) {
    self.postMessage({ ok: false, error: String(e && e.stack || e) });
  }
};
