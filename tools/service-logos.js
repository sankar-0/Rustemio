// The logos of the streaming services for the phone and television apps, drawn as in Rustemio for Windows (src/extra.rs and src/logos.rs):
// node tools/service-logos.js   writes ios/Resources/service-N.png and android/app/src/main/res/drawable-nodpi/service_N.png
const fs = require('fs'), os = require('os'), path = require('path'), { execFileSync } = require('child_process'), { pathToFileURL } = require('url');
process.chdir(path.join(__dirname, '..'));
const art = Object.fromEntries([...fs.readFileSync('src/logos.rs', 'utf8').matchAll(/pub const (\w+): &str = r#"([\s\S]*?)"#/g)].map(m => [m[1], m[2]]));
const all = [...fs.readFileSync('src/extra.rs', 'utf8').matchAll(/\("([^"]+)", "\w{3}", "\w\w", (?:logos::(\w+)|"")\)/g)].map(m => ({ name: m[1], svg: art[m[2]] }));
if (all.length !== 11) throw Error(`${all.length} services`);
const W = 600, H = 180, tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'logos-')), edge = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(f => fs.existsSync(f));
const font = pathToFileURL(path.resolve('assets/fonts/thmanyahserifdisplay-Bold.otf'));
all.forEach((s, n) => {
  const html = path.join(tmp, n + '.html'), png = path.join(tmp, n + '.png');
  fs.writeFileSync(html, `<meta charset=utf-8><style>@font-face{font-family:T;src:url("${font}")}*{margin:0}body{width:${W}px;height:${H}px;display:grid;place-items:center;overflow:hidden;color:#fff;font:92px/1 T;white-space:nowrap}</style>` + (s.svg ? `<svg width=480 height=180 viewBox="0 7.5 24 9" fill="#fff">${s.svg}</svg>` : `<span>${s.name}</span>`));
  execFileSync(edge, ['--headless=new', '--disable-gpu', '--no-first-run', '--hide-scrollbars', '--default-background-color=00000000', `--user-data-dir=${path.join(tmp, 'profile')}`, '--force-device-scale-factor=1', `--window-size=${W},${H}`, `--screenshot=${png}`, '--virtual-time-budget=1500', pathToFileURL(html).href], { stdio: 'ignore' });
  const d = fs.readFileSync(png); if (d.readUInt32BE(16) !== W || d.readUInt32BE(20) !== H) throw Error(`${s.name}: ${d.readUInt32BE(16)}x${d.readUInt32BE(20)}`);
  fs.writeFileSync(`ios/Resources/service-${n}.png`, d); fs.writeFileSync(`android/app/src/main/res/drawable-nodpi/service_${n}.png`, d); console.log(n, s.name, d.length);
});
