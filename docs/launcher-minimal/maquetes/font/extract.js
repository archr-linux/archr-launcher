#!/usr/bin/env node
// Extracts the glyphs the mock-ups (and the proposed baked font) use from
// Fusion Pixel Font BDF files (TakWolf, SIL OFL 1.1, see OFL.txt) into
// f10.json / f12.json: Latin, Latin-1, Latin Extended-A, Cyrillic, general
// punctuation, arrows, box drawing, geometric shapes and a few symbols.
//
//   node font/extract.js <dir holding both of
//     fusion-pixel-10px-proportional-latin.bdf, fusion-pixel-12px-proportional-latin.bdf>
'use strict';
const fs = require('fs');
const path = require('path');
const RANGES = [[0x20, 0x7e], [0xa0, 0x17f], [0x400, 0x45f], [0x2010, 0x203a], [0x2190, 0x21ff],
  [0x2500, 0x257f], [0x2580, 0x25ff], [0x2600, 0x266f], [0x2713, 0x2717]];
const want = (c) => RANGES.some(([a, b]) => c >= a && c <= b);

function parse(file) {
  const lines = fs.readFileSync(file, 'utf8').split('\n');
  const font = { ascent: 0, descent: 0, glyphs: {} };
  let g = null, bitmap = null;
  for (const l of lines) {
    const [k, ...v] = l.trim().split(/\s+/);
    if (k === 'FONT_ASCENT') font.ascent = +v[0];
    else if (k === 'FONT_DESCENT') font.descent = +v[0];
    else if (k === 'STARTCHAR') g = {};
    else if (k === 'ENCODING') g.c = +v[0];
    else if (k === 'DWIDTH') g.dw = +v[0];
    else if (k === 'BBX') [g.w, g.h, g.x, g.y] = v.map(Number);
    else if (k === 'BITMAP') bitmap = [];
    else if (k === 'ENDCHAR') {
      if (g && want(g.c)) font.glyphs[g.c] = [g.dw, g.w, g.h, g.x, g.y, bitmap.join('')];
      g = null; bitmap = null;
    } else if (bitmap && k) bitmap.push(k);
  }
  return font;
}
const dir = process.argv[2];
if (!dir) { console.error('usage: extract.js <bdf dir>'); process.exit(2); }
for (const px of [10, 12]) {
  const f = parse(path.join(dir, `fusion-pixel-${px}px-proportional-latin.bdf`));
  fs.writeFileSync(path.join(__dirname, `f${px}.json`), JSON.stringify(f));
  console.log(`f${px}.json: ${Object.keys(f.glyphs).length} glyphs, ascent ${f.ascent}, descent ${f.descent}`);
}
