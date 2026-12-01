// skinart.collect: BC7 head/show textures -> pngs; a missing pixel format ends in the report
const fs = require('fs'), os = require('os'), path = require('path'), assert = require('assert');
const SA = require('../app/lib/skinart');
const d = fs.mkdtempSync(path.join(os.tmpdir(), 'sa-'));
fs.writeFileSync(path.join(d, 'item_skin_1011100.uexp'), Buffer.alloc(200));
const r = SA.collect(d);
assert.deepStrictEqual(r.heads, {}); assert.ok(/1011100 head:/.test(r.report[0]), r.report[0]);
console.log('skinart ok');
