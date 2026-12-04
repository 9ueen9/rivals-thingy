// writes crates/rms-core/tests/install/golden.txt from app/lib/install.js (the Rust port must give the same answers)
const fs = require('fs'), path = require('path'); const I = require('./app/lib/install');
const dir = path.join(__dirname, 'crates/rms-core/tests/install'), rd = f => fs.readFileSync(path.join(dir, f), 'utf8');
const out = [];
for (const n of rd('names.txt').replace(/\r/g, '').split('\n').filter(Boolean)) out.push(['name', n, I.SUFFIX.test(n), I.stagingName(n)].join('\t'));
for (const f of ['ovr-hand.txt', 'ovr-empty.txt', '../ni/overrides-b.txt', '../ni/overrides-c.txt']) out.push('ovr\t' + f + '\t' + JSON.stringify(I.parseOverrides(rd(f))));
fs.writeFileSync(path.join(dir, 'golden.txt'), out.join('\n') + '\n');
