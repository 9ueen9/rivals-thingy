#!/usr/bin/env node
'use strict';
// Packs folders into one file that is compiled into the exe (so the app is a single .exe):  node pack-payload.js <out> <dir>...
// Format: repeated [u16 path length][path utf8, '/' separated, relative to the dir's parent][u32 size][bytes]
const fs = require('fs'), path = require('path');
const out = process.argv[2], dirs = process.argv.slice(3), parts = [];
const walk = (d, base) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const f = path.join(d, e.name); if (e.isDirectory()) walk(f, base); else { const rel = path.relative(base, f).split(path.sep).join('/'), data = fs.readFileSync(f), h = Buffer.alloc(2), s = Buffer.alloc(4); h.writeUInt16LE(Buffer.byteLength(rel)); s.writeUInt32LE(data.length); parts.push(h, Buffer.from(rel), s, data); } } };
for (const d of dirs) walk(path.resolve(d), path.dirname(path.resolve(d)));
fs.writeFileSync(out, Buffer.concat(parts)); console.log('payload', out, fs.statSync(out).size, 'bytes');
