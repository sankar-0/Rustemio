// Draws the app icon and writes assets/rustemio.ico. Uses Edge (headless) to paint the SVG.
// node tools/icon/make.js [preview.png]
const fs = require('fs'), os = require('os'), path = require('path'), { execFileSync } = require('child_process');
// The mark says "video player": MARK=moon|screen picks one.
const tri = (x, y, h, r) => { const w = h * 0.86; return `<path d="M${x - w / 3} ${y - h / 2}V${y + h / 2}L${x + w * 2 / 3} ${y}Z" fill="url(#o)" stroke="url(#o)" stroke-width="${r}" stroke-linejoin="round"/>`; };
const MARKS = {
  // A moon behind a play button, after the midnight theme.
  moon: `<mask id="q" maskUnits="userSpaceOnUse" x="0" y="0" width="1024" height="1024"><rect width="1024" height="1024" fill="#fff"/>${tri(612, 512, 344, 180).replaceAll('url(#o)', '#000')}</mask><circle cx="452" cy="512" r="248" fill="url(#m)" mask="url(#q)"/>${tri(612, 512, 344, 88)}`,
  screen: `<rect x="236" y="262" width="568" height="400" rx="84" fill="none" stroke="url(#o)" stroke-width="62"/>${tri(512, 462, 160, 56)}<path d="M400 762H640" stroke="url(#o)" stroke-width="62" stroke-linecap="round"/>`,
};
// Small sizes get a larger mark, so they stay readable. The rim is black with a faint grey light along the top.
const svg = (small, mark = MARKS[process.env.MARK || 'moon']) => {
  const k = small ? 1.2 : 1, e = small ? 30 : 14;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024"><defs>
<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2b2d33"/><stop offset=".5" stop-color="#141519"/><stop offset="1" stop-color="#08080a"/></linearGradient>
<linearGradient id="e" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".34"/><stop offset=".3" stop-color="#fff" stop-opacity=".12"/><stop offset="1" stop-color="#fff" stop-opacity=".04"/></linearGradient>
<linearGradient id="o" gradientUnits="userSpaceOnUse" x1="512" y1="290" x2="512" y2="740"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#cfd2da"/></linearGradient><linearGradient id="m" gradientUnits="userSpaceOnUse" x1="300" y1="270" x2="440" y2="760"><stop offset="0" stop-color="#8d93a3"/><stop offset="1" stop-color="#4b4f5b"/></linearGradient>
<radialGradient id="g"><stop offset="0" stop-color="#aab4d0" stop-opacity=".13"/><stop offset="1" stop-color="#aab4d0" stop-opacity="0"/></radialGradient></defs>
<rect x="36" y="36" width="952" height="952" rx="228" fill="url(#b)"/><circle cx="512" cy="512" r="420" fill="url(#g)"/>
<rect x="${36 + e / 2}" y="${36 + e / 2}" width="${952 - e}" height="${952 - e}" rx="${228 - e / 2}" fill="none" stroke="url(#e)" stroke-width="${e}"/>
<g transform="translate(512 512) scale(${k}) translate(-520 -512)">${mark}</g></svg>`;
};
const sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256], dir = fs.mkdtempSync(path.join(os.tmpdir(), 'icon-')), html = path.join(dir, 'i.html');
fs.writeFileSync(html, `<body><script>const A=${JSON.stringify([svg(false), svg(true)])};(async()=>{const im=await Promise.all(A.map(s=>new Promise(k=>{const i=new Image;i.onload=()=>k(i);i.src='data:image/svg+xml;base64,'+btoa(s)})));
const at=(n,small)=>{let c=document.createElement('canvas');c.width=c.height=n;const x=c.getContext('2d');x.imageSmoothingQuality='high';x.drawImage(im[small?1:0],0,0,n,n);return c};
const o=${JSON.stringify(sizes)}.map(n=>at(n,n<=24).toDataURL());
const p=document.createElement('canvas');p.width=1180;p.height=560;const x=p.getContext('2d');x.fillStyle='#0f3b33';x.fillRect(0,0,1180,560);x.fillStyle='#f3f3f3';x.fillRect(560,280,620,280);x.drawImage(at(512,false),24,24);
for(const y of [60,340]){let q=590;for(const n of [128,64,48,32,24,16]){x.drawImage(at(n,n<=24),q,y);q+=n+28}}
o.push(p.toDataURL());document.body.textContent=o.join('|')})()</script>`);
const edge = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(fs.existsSync);
const dom = execFileSync(edge, ['--headless=new', '--disable-gpu', '--no-first-run', '--user-data-dir=' + path.join(dir, 'u'), '--virtual-time-budget=4000', '--dump-dom', 'file:///' + html.replace(/\\/g, '/')], { maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'ignore'] }).toString();
const png = [...dom.matchAll(/data:image\/png;base64,([A-Za-z0-9+/=]+)/g)].map(m => Buffer.from(m[1], 'base64'));
if (png.length !== sizes.length + 1) throw 'painting failed: ' + png.length;
if (process.argv[2]) fs.writeFileSync(process.argv[2], png[sizes.length]);
const head = Buffer.alloc(6 + 16 * sizes.length); head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
let off = head.length;
sizes.forEach((n, i) => { const e = 6 + 16 * i; head[e] = head[e + 1] = n & 255; head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6); head.writeUInt32LE(png[i].length, e + 8); head.writeUInt32LE(off, e + 12); off += png[i].length; });
fs.writeFileSync(path.join(__dirname, '../../assets/rustemio.ico'), Buffer.concat([head, ...png.slice(0, sizes.length)]));
try { fs.rmSync(dir, { recursive: true, force: true }); } catch {}
