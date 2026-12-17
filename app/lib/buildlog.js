'use strict';
/** What the Skin Swap build log leaves out: lines about other skins / other heroes. The build log is about the one skin being built. */

/** engine note about another skin of the same hero ("     skin 003 LikeBP does not reference the default - not needed"): the line "re-pointed N Blueprint files of M other skins" says it */
const quietLine = l => /^\s+skin .*BP does not reference the default - not needed$/.test(String(l));

/** the hero a table line (MVP scene, Costumes background, voice, portrait) is about - the shared table mod holds every swapped hero - or null when the line is not about one */
function tableLineHero(l) {
  const m = /^(?:MVP|BG|VOICE) skin (\d{4})\d{3} /.exec(l) || /^VOICE state animations \(walk, jump\.\.\.\) of skin (\d{4})\d{3}:/.exec(l) || /^PORTRAIT (?:skin|hero) (\d{4})/.exec(l) || /^PORTRAIT \(names of img_skin_(\d{4})/.exec(l);
  return m ? m[1] : null;
}
module.exports = { quietLine, tableLineHero };
