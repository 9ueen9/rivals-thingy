// writes crates/rms-core/tests/conflicts/golden.txt from app/lib/conflicts.js (the Rust port must give the same answers)
const fs = require('fs'), path = require('path'); const K = require('./app/lib/conflicts');
const dir = path.join(__dirname, 'crates/rms-core/tests/conflicts'); const out = [];
for (const raw of fs.readFileSync(path.join(dir, 'scenario.txt'), 'utf8').replace(/\r/g, '').split('\n').filter(Boolean)) {
  const p = raw.split('\t'), op = p[0];
  if (op === 'base') out.push(['base', K.baseName(p[1]), K.nameKey(p[1]), K.prio(p[1])].join('\t'));
  else if (op === 'order') out.push('order\t' + p[1].split('|').sort(K.loadOrder).join('|'));
  else if (op === 'nsn') out.push('nsn\t' + JSON.stringify(K.noShakeNames(p[1])));
  else if (op === 'swapnames') out.push('swapnames\t' + JSON.stringify(K.readSwapNames(path.join(dir, p[1]))));
  else if (op === 'doc') {
    const ns = JSON.parse(p[1]), sw = JSON.parse(p[2]);
    try { const r = K.parseReport(JSON.parse(p[3])); out.push('doc\t' + JSON.stringify({ report: r, result: K.classify(r, { noShakeNames: ns, swapNames: sw }) })); }
    catch (e) { out.push('doc\tERR ' + e.message); }
  } else throw new Error(op);
}
fs.writeFileSync(path.join(dir, 'golden.txt'), out.join('\n') + '\n');
