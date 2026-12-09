// Quantizes screenshots to 256 colors in place (python3 + Pillow; median cut,
// no dithering), so docs/screenshots/rupal/ grows little per refresh. Files
// that already have a palette are left as they are. Without Pillow the files
// stay RGB and a line says so.
'use strict';
const { spawnSync } = require('child_process');

module.exports = function quantize(files) {
  if (!files.length) return;
  const code =
    'import sys\nfrom PIL import Image\nfor f in sys.argv[1:]:\n' +
    '    im = Image.open(f)\n' +
    "    if im.mode != 'P':\n" +
    "        im.convert('RGB').quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(f, optimize=True)\n";
  const r = spawnSync('python3', ['-I', '-c', code, ...files], { stdio: 'inherit' });
  if (r.status !== 0) console.log('quantize skipped (python3 with Pillow needed)');
};
