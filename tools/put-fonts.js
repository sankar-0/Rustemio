// Puts the Thmanyah fonts into a finished .apk or .ipa on this computer, as their licence allows embedding and not sharing the files:
// node tools/put-fonts.js <in> <out> [folder with the three fonts]      before tools/apk-sign.js
const fs = require('fs'), path = require('path'), zlib = require('zlib'), [, , from, to, dir = path.join(__dirname, '../assets/fonts')] = process.argv;
const zip = fs.readFileSync(from), end = zip.lastIndexOf(Buffer.from('PK\x05\x06', 'latin1')), count = zip.readUInt16LE(end + 10), size = zip.readUInt32LE(end + 12), at = zip.readUInt32LE(end + 16);
if (end < 0 || at + size !== end) throw Error('not a plain zip, or signed already');
const names = []; for (let p = at, i = 0; i < count; i++) { const n = zip.readUInt16LE(p + 28); names.push(zip.toString('utf8', p + 46, p + 46 + n)); p += 46 + n + zip.readUInt16LE(p + 30) + zip.readUInt16LE(p + 32) }
const ios = names.some(n => n.startsWith('Payload/')), place = ios ? names.find(n => /^Payload\/[^/]+\.app\//.test(n)).split('/').slice(0, 2).join('/') + '/fonts/' : 'assets/fonts/';
if (names.some(n => n.startsWith(place) && /\.otf$/.test(n))) throw Error('it has the fonts already');
const files = [], dirs = []; let where = at;
for (const w of ['Medium', 'Bold', 'Black']) {
  const data = fs.readFileSync(path.join(dir, `thmanyahserifdisplay-${w}.otf`)), name = Buffer.from(place + w.toLowerCase() + '.otf'), crc = zlib.crc32(data);
  // Stored as it is, at a place that can be divided by four.
  const pad = Buffer.alloc((4 - (where + 30 + name.length) % 4) % 4 ? 4 + (4 - (where + 30 + name.length) % 4) % 4 : 0); if (pad.length) { pad.writeUInt16LE(0xd935, 0); pad.writeUInt16LE(pad.length - 4, 2) }
  const h = Buffer.alloc(30); h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(20, 4); h.writeUInt16LE(0x21, 12); h.writeUInt32LE(crc, 14); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(data.length, 22); h.writeUInt16LE(name.length, 26); h.writeUInt16LE(pad.length, 28);
  const c = Buffer.alloc(46); c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE(0x0314, 4); c.writeUInt16LE(20, 6); c.writeUInt16LE(0x21, 14); c.writeUInt32LE(crc, 16); c.writeUInt32LE(data.length, 20); c.writeUInt32LE(data.length, 24); c.writeUInt16LE(name.length, 28); c.writeUInt32LE((0o100644 << 16) >>> 0, 38); c.writeUInt32LE(where, 42);
  files.push(h, name, pad, data); dirs.push(c, name); where += 30 + name.length + pad.length + data.length;
}
const d = Buffer.concat([zip.subarray(at, end), ...dirs]), e = Buffer.from(zip.subarray(end)); e.writeUInt16LE(count + 3, 8); e.writeUInt16LE(count + 3, 10); e.writeUInt32LE(d.length, 12); e.writeUInt32LE(where, 16);
fs.writeFileSync(to, Buffer.concat([zip.subarray(0, at), ...files, d, e])); console.log(to, place, (fs.statSync(to).size / 1048576).toFixed(1) + ' MB');
