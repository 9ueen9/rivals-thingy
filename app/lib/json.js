'use strict';
// rivals-cli prints pretty JSON, and on a failed run prints the report and then an error object, so stdout can hold
// several documents back to back. Split them by bracket depth (string-aware) and parse each.
function parseJsonDocs(text) {
  const docs = []; let depth = 0, start = -1, inStr = false, esc = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (inStr) { if (esc) esc = false; else if (c === '\\') esc = true; else if (c === '"') inStr = false; continue; }
    if (c === '"') { if (depth > 0) inStr = true; continue; }
    if (c === '{' || c === '[') { if (depth === 0) start = i; depth++; }
    else if (c === '}' || c === ']') {
      if (depth > 0 && --depth === 0 && start >= 0) { try { docs.push(JSON.parse(text.slice(start, i + 1))); } catch {} start = -1; }
    }
  }
  return docs;
}
module.exports = { parseJsonDocs };
