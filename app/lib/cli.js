'use strict';
const { spawn } = require('child_process');
const path = require('path');
const os = require('os');
const { parseJsonDocs } = require('./json');

// One cap for every rivals-cli process in the app (set from Settings > Speed). Extra jobs wait their turn.
const gate = { limit: 2, running: 0, waiting: [], lowPriority: true };
function setLimits({ limit, lowPriority } = {}) {
  if (limit >= 1) gate.limit = Math.floor(limit);
  if (typeof lowPriority === 'boolean') gate.lowPriority = lowPriority;
  pump();
}
function pump() { while (gate.running < gate.limit && gate.waiting.length) { gate.running++; gate.waiting.shift()(); } }
const takeSlot = () => new Promise(res => { gate.waiting.push(res); pump(); });
const freeSlot = () => { gate.running = Math.max(0, gate.running - 1); pump(); };

/** Thin wrapper around rivals-cli.exe. Nothing here edits the CLI; it only runs it. */
class Cli {
  constructor({ exe, prefixArgs = [], gameRoot = '', usmap = '' }) {
    this.exe = exe; this.prefixArgs = prefixArgs; this.gameRoot = gameRoot; this.usmap = usmap; this.usmapFallback = null; this.children = new Set();
  }
  globals() {
    const g = [];
    if (this.gameRoot) g.push('--game-root', this.gameRoot);
    if (this.usmap) g.push('--usmap', this.usmap);
    return g;
  }
  /** run(args, {json}) -> {code, out, err, docs, error}. Never rejects for a non-zero exit; it fills `error`. */
  async run(args, opts = {}) {
    const born = this.gen || 0, stopped = { code: -1, out: '', err: '', docs: [], error: 'Cancelled.' };
    await takeSlot();
    try {
      if ((this.gen || 0) !== born) return stopped;
      let r = await this._run(args, opts);
      // an old rivals-cli cannot load the original S11 mappings (unknown trailing block): retry ONCE with the cleaned copy and keep using it
      if (this.usmapFallback && /parse usmap|reading without mappings/i.test(`${r.err || ''}\n${r.error || ''}`)) {
        const alt = this.usmapFallback(this.usmap);
        if (alt && alt !== this.usmap && (this.gen || 0) === born) { this.usmap = alt; r = await this._run(args, opts); }
      }
      return r;
    } finally { freeSlot(); }
  }
  _run(args, { json = false } = {}) {
    return new Promise(resolve => {
      const full = [...this.prefixArgs, ...this.globals(), ...args, ...(json ? ['--json'] : [])];
      let out = '', err = '', done = false, proc = null;
      const fin = (code, spawnErr) => {
        if (done) return; done = true; if (proc) this.children.delete(proc);
        const docs = json ? parseJsonDocs(out) : [];
        let error = spawnErr ? String(spawnErr.message || spawnErr) : '';
        if (!error && code !== 0) {
          const e = docs.find(d => d && !Array.isArray(d) && (d.error || d.ok === false));
          error = (e && e.error) || err.trim() || out.trim().split(/\r?\n/).filter(Boolean).slice(-1)[0] || ('exit code ' + code);
        }
        resolve({ code, out, err, docs, error });
      };
      try {
        const c = spawn(this.exe, full, { windowsHide: true, cwd: path.dirname(this.exe) });
        proc = c; this.children.add(c);
        if (gate.lowPriority) { try { os.setPriority(c.pid, os.constants.priority.PRIORITY_BELOW_NORMAL); } catch {} }
        c.stdout.on('data', d => { out += d.toString('utf8'); });
        c.stderr.on('data', d => { err += d.toString('utf8'); });
        c.on('error', e => fin(-1, e));
        c.on('close', code => fin(code === null ? -1 : code));
      } catch (e) { fin(-1, e); }
    });
  }
  cancel() { this.gen = (this.gen || 0) + 1; for (const c of this.children) { try { c.kill(); } catch {} } }
}
module.exports = { Cli, setLimits };
