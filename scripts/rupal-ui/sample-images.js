// Sample pictures for the front-end journey (scripts/screenshots-rupal-front.js):
// PNG files drawn here (gradients, a sun and hills), so the repository holds
// no binary picture and no third-party image. Plain Node (zlib), no package.
//
//   node scripts/rupal-ui/sample-images.js <out dir> [count]
//
// Writes <out dir>/sample-<n>.png (1200 x 675) and prints the paths.
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}

// Palettes: sky top, sky bottom, sun, far hills, near hills.
const PALETTES = [
  [[24, 52, 110], [238, 150, 90], [255, 214, 120], [70, 60, 110], [32, 30, 60]],
  [[120, 190, 235], [220, 240, 250], [255, 250, 210], [90, 150, 110], [40, 100, 70]],
  [[40, 20, 70], [200, 80, 120], [255, 190, 150], [90, 40, 90], [30, 15, 40]],
  [[200, 225, 240], [245, 240, 225], [250, 210, 120], [150, 170, 190], [90, 110, 140]],
  [[10, 30, 50], [40, 110, 130], [220, 240, 230], [20, 70, 80], [5, 35, 45]],
  [[250, 200, 150], [255, 235, 200], [255, 120, 60], [190, 120, 90], [120, 70, 60]],
];

function mix(a, b, t) {
  return a.map((v, i) => Math.round(v + (b[i] - v) * t));
}

function draw(n, w, h) {
  const [skyTop, skyBottom, sun, far, near] = PALETTES[n % PALETTES.length];
  const sunX = w * (0.25 + 0.5 * ((n * 37) % 100) / 100);
  const sunY = h * 0.42;
  const sunR = h * 0.12;
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) {
    const row = y * (w * 3 + 1);
    raw[row] = 0;
    for (let x = 0; x < w; x++) {
      let c = mix(skyTop, skyBottom, y / h);
      const d = Math.hypot(x - sunX, y - sunY);
      if (d < sunR) c = sun;
      else if (d < sunR * 2.2) c = mix(sun, c, (d - sunR) / (sunR * 1.2));
      const farY = h * (0.62 + 0.06 * Math.sin(x / w * 6.3 + n));
      const nearY = h * (0.78 + 0.07 * Math.sin(x / w * 4.1 + n * 2 + 1));
      if (y > farY) c = far;
      if (y > nearY) c = near;
      const o = row + 1 + x * 3;
      raw[o] = c[0];
      raw[o + 1] = c[1];
      raw[o + 2] = c[2];
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 2; // RGB
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

function write(dir, count) {
  fs.mkdirSync(dir, { recursive: true });
  const out = [];
  for (let n = 0; n < count; n++) {
    const file = path.join(dir, `sample-${n + 1}.png`);
    fs.writeFileSync(file, draw(n, 1200, 675));
    out.push(file);
  }
  return out;
}

module.exports = { write };

if (require.main === module) {
  const dir = process.argv[2];
  if (!dir) {
    console.error('usage: sample-images.js <out dir> [count]');
    process.exit(2);
  }
  for (const f of write(dir, Number(process.argv[3] || 6))) console.log(f);
}
