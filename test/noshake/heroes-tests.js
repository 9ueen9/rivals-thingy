const H=require(require('path').join(__dirname,'../../app/lib/heroes.js'));const assert=require('assert');
const md='| 1068 | NEW HERO | 1068100 | SKIN |\n| 1068101 | Other |\n| 1067 | Gorr2 | 1067100 | X |';
const r=H.parseHeroes(md);assert.deepStrictEqual(r,{1068:'New Hero',1067:'Gorr2'});
const tab=H.parseHeroes('1069\tAbc\t1069100\tS\n1069300\tMore');assert.deepStrictEqual(tab,{1069:'Abc'});
const t={1067:'Gorr'};require('fs').writeFileSync(''+require('os').tmpdir()+'/ids.md',md);const added=H.refresh(t,{1067:'Gorr'},[require('os').tmpdir()+'/ids.md']);assert.deepStrictEqual(added,['1068']);assert.strictEqual(t[1067],'Gorr');assert.strictEqual(t[1068],'New Hero');
console.log('ok')
console.log('heroes ok')
