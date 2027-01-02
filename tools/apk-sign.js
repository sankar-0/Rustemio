// Signs an APK with a key that stays on this computer (APK Signature Scheme v2, enough from Android 7 on):
// node tools/apk-sign.js <unsigned.apk> <signed.apk> <folder with key.pem and cert.pem>
const fs = require('fs'), crypto = require('crypto'), [, , from, to, keys] = process.argv;
const apk = fs.readFileSync(from), key = crypto.createPrivateKey(fs.readFileSync(keys + '/key.pem')), x509 = new crypto.X509Certificate(fs.readFileSync(keys + '/cert.pem'));
if (!x509.checkPrivateKey(key)) throw Error('the certificate is not of this key');
const ALG = 0x0103; // RSASSA-PKCS1-v1_5 with SHA2-256
const u32 = n => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b }, u64 = n => { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(n)); return b };
const len = (...b) => { const d = Buffer.concat(b); return Buffer.concat([u32(d.length), d]) };
const end = apk.lastIndexOf(Buffer.from('PK\x05\x06', 'latin1'));
if (end < 0 || end + 22 + apk.readUInt16LE(end + 20) !== apk.length) throw Error('not a zip');
const dir = apk.readUInt32LE(end + 16);
if (apk.subarray(dir - 16, dir).toString('latin1') === 'APK Sig Block 42') throw Error('it is signed already');
const parts = [apk.subarray(0, dir), apk.subarray(dir, end), apk.subarray(end)], chunks = [];
for (const p of parts) for (let i = 0; i < p.length; i += 1 << 20) { const c = p.subarray(i, i + (1 << 20)); chunks.push(crypto.createHash('sha256').update(Buffer.concat([Buffer.from([0xa5]), u32(c.length)])).update(c).digest()) }
const digest = crypto.createHash('sha256').update(Buffer.concat([Buffer.from([0x5a]), u32(chunks.length), ...chunks])).digest();
const data = Buffer.concat([len(len(u32(ALG), len(digest))), len(len(x509.raw)), len()]);
const sig = crypto.sign('sha256', data, { key, padding: crypto.constants.RSA_PKCS1_PADDING });
const v2 = len(len(len(data), len(len(u32(ALG), len(sig))), len(crypto.createPublicKey(key).export({ type: 'spki', format: 'der' }))));
const pair = (id, v) => Buffer.concat([u64(4 + v.length), u32(id), v]);
let pairs = pair(0x7109871a, v2);
// The block fills whole pages, as the official tool makes it.
const rest = (4096 - (pairs.length + 32) % 4096) % 4096; if (rest) pairs = Buffer.concat([pairs, pair(0x42726577, Buffer.alloc((rest < 12 ? rest + 4096 : rest) - 12))]);
const size = u64(pairs.length + 24), block = Buffer.concat([size, pairs, size, Buffer.from('APK Sig Block 42', 'latin1')]);
const tail = Buffer.from(parts[2]); tail.writeUInt32LE(dir + block.length, 16);
fs.writeFileSync(to, Buffer.concat([parts[0], block, parts[1], tail]));
console.log(to, (fs.statSync(to).size / 1048576).toFixed(1) + ' MB', 'certificate', x509.fingerprint256.replace(/:/g, '').toLowerCase());
