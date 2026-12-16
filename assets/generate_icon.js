// Generate the RustSpace app/tray icon with only Node's standard library.
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');

const size = 128;
const scale = 4;
const highSize = size * scale;
const arrows = [
  [[64, 20], [45, 43], [56, 43], [56, 67], [72, 67], [72, 43], [83, 43]],
  [[64, 108], [45, 85], [56, 85], [56, 61], [72, 61], [72, 85], [83, 85]],
  [[20, 64], [43, 45], [43, 56], [67, 56], [67, 72], [43, 72], [43, 83]],
  [[108, 64], [85, 45], [85, 56], [61, 56], [61, 72], [85, 72], [85, 83]],
];

function inRoundedRect(x, y) {
  const left = 4, top = 4, right = 124, bottom = 124, radius = 27;
  const cx = Math.min(Math.max(x, left + radius), right - radius);
  const cy = Math.min(Math.max(y, top + radius), bottom - radius);
  return (x - cx) ** 2 + (y - cy) ** 2 <= radius ** 2;
}

function inPolygon(x, y, points) {
  let inside = false;
  let previous = points[points.length - 1];
  for (const current of points) {
    const [x1, y1] = previous;
    const [x2, y2] = current;
    if ((y1 > y) !== (y2 > y) && x < ((x2 - x1) * (y - y1)) / (y2 - y1) + x1) {
      inside = !inside;
    }
    previous = current;
  }
  return inside;
}

const hi = new Uint8Array(highSize * highSize * 4);
for (let py = 0; py < highSize; py++) {
  const y = (py + 0.5) / scale;
  for (let px = 0; px < highSize; px++) {
    const x = (px + 0.5) / scale;
    if (!inRoundedRect(x, y)) continue;
    const blend = Math.max(0, Math.min(1, y / size));
    let color = [
      Math.round(43 + 20 * blend),
      Math.round(97 - 5 * blend),
      Math.round(232 + 17 * blend),
      255,
    ];
    if (arrows.some((points) => inPolygon(x, y, points))) color = [255, 255, 255, 255];
    hi.set(color, (py * highSize + px) * 4);
  }
}

const raw = Buffer.alloc(size * (1 + size * 4));
let offset = 0;
for (let y = 0; y < size; y++) {
  raw[offset++] = 0; // PNG filter: None
  for (let x = 0; x < size; x++) {
    const sums = [0, 0, 0, 0];
    for (let oy = 0; oy < scale; oy++) {
      for (let ox = 0; ox < scale; ox++) {
        const p = ((y * scale + oy) * highSize + (x * scale + ox)) * 4;
        for (let c = 0; c < 4; c++) sums[c] += hi[p + c];
      }
    }
    for (const sum of sums) raw[offset++] = Math.round(sum / (scale * scale));
  }
}

const crcTable = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  crcTable[n] = c >>> 0;
}
function crc32(buffer) {
  let crc = 0xffffffff;
  for (const byte of buffer) crc = crcTable[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const kind = Buffer.from(type, 'ascii');
  const sizeBytes = Buffer.alloc(4);
  sizeBytes.writeUInt32BE(data.length);
  const checksum = Buffer.alloc(4);
  checksum.writeUInt32BE(crc32(Buffer.concat([kind, data])));
  return Buffer.concat([sizeBytes, kind, data, checksum]);
}

const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(size, 0);
ihdr.writeUInt32BE(size, 4);
ihdr[8] = 8;
ihdr[9] = 6; // RGBA
const png = Buffer.concat([
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
  chunk('IHDR', ihdr),
  chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
  chunk('IEND', Buffer.alloc(0)),
]);
const output = path.join(__dirname, 'rustspace.png');
fs.writeFileSync(output, png);
console.log(`Wrote ${output}`);

// Windows uses the executable's icon resource for taskbar pins and file views.
const icoHeader = Buffer.alloc(22);
icoHeader.writeUInt16LE(0, 0); // Reserved.
icoHeader.writeUInt16LE(1, 2); // Image type: icon.
icoHeader.writeUInt16LE(1, 4); // One PNG-backed image.
icoHeader[6] = size;
icoHeader[7] = size;
icoHeader.writeUInt16LE(1, 10); // Color planes.
icoHeader.writeUInt16LE(32, 12); // Bits per pixel.
icoHeader.writeUInt32LE(png.length, 14);
icoHeader.writeUInt32LE(icoHeader.length, 18);
const icoOutput = path.join(__dirname, 'rustspace.ico');
fs.writeFileSync(icoOutput, Buffer.concat([icoHeader, png]));
console.log(`Wrote ${icoOutput}`);
