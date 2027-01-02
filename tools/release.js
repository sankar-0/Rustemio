// Publishes dist/RustemioSetup.exe as a GitHub release: node tools/release.js [--dry] [more files…]
// The version comes from Cargo.toml ("0.3.0-beta.1" is a beta), the notes from releases/<version>.md, the place from assets/update-repo.txt.
// Uses the GitHub sign-in that git keeps on this PC; the token is never printed or written down.
const fs = require('fs'), path = require('path'), crypto = require('crypto'), { execFileSync } = require('child_process');
process.chdir(path.join(__dirname, '..'));
const die = m => { console.error(m); process.exit(1); };
const repo = fs.readFileSync('assets/update-repo.txt', 'utf8').trim(), ver = /^version = "(.+?)"/m.exec(fs.readFileSync('Cargo.toml', 'utf8'))[1];
if (!/^[\w-]+\/[\w.-]+$/.test(repo)) die('assets/update-repo.txt has no owner/name');
if (!fs.existsSync(`releases/${ver}.md`)) die(`write releases/${ver}.md first`);
const body = fs.readFileSync(`releases/${ver}.md`, 'utf8').replace(/\r/g, ''), file = 'dist/RustemioSetup.exe', data = fs.readFileSync(file), sha = crypto.createHash('sha256').update(data).digest('hex');
// The app inside must be this version and look in this place, or people would be offered the same update for ever.
const exe = fs.readFileSync('dist/rustemio.exe');
for (const s of [ver, repo]) if (!exe.includes(s)) die(`dist/rustemio.exe does not contain "${s}": run build.ps1 again`);
if (fs.statSync(file).mtimeMs < fs.statSync('dist/rustemio.exe').mtimeMs) die('the installer is older than the app: run build.ps1 again');
if (!body.includes('\n---\n')) die('the notes need English, a line of ---, then Arabic');
console.log(`${repo}  v${ver}${ver.includes('-') ? '  (beta)' : ''}  ${(data.length / 1e6).toFixed(1)} MB  sha256 ${sha}`);
// Other files that go beside the installer, such as the one for the iPhone.
const more = process.argv.slice(2).filter(a => a !== '--dry').map(f => ({ name: path.basename(f), data: fs.readFileSync(f) })).map(f => ({ ...f, sha: crypto.createHash('sha256').update(f.data).digest('hex') }));
for (const f of more) console.log(`and ${f.name}  ${(f.data.length / 1e6).toFixed(1)} MB  sha256 ${f.sha}`);
if (process.argv.includes('--dry')) process.exit(0);
const cred = execFileSync('git', ['credential', 'fill'], { input: `protocol=https\nhost=github.com\nusername=${repo.split('/')[0]}\n\n`, env: { ...process.env, GIT_TERMINAL_PROMPT: '0', GCM_INTERACTIVE: '0' }, stdio: ['pipe', 'pipe', 'ignore'] }).toString();
const token = (/^password=(.+)$/m.exec(cred) || die('not signed in to GitHub'))[1].trim();
const call = async (method, url, json, raw) => {
  const r = await fetch(url, { method, headers: { Authorization: `Bearer ${token}`, Accept: 'application/vnd.github+json', 'User-Agent': 'release-script', ...(raw ? { 'Content-Type': 'application/octet-stream' } : {}) }, body: raw || (json && JSON.stringify(json)) });
  if (!r.ok && r.status !== 404) die(`${method} ${new URL(url).pathname}: ${r.status} ${(await r.text()).slice(0, 300)}`);
  return r.status === 404 ? null : r.status === 204 ? {} : r.json();
};
(async () => {
  const api = `https://api.github.com/repos/${repo}`;
  if (!await call('GET', api)) die(`${repo} does not exist or this account cannot see it`);
  if (await call('GET', `${api}/releases/tags/v${ver}`)) die(`v${ver} is already published: raise the version in Cargo.toml`);
  // The code for televisions leads to releases/latest/download/Rustemio.apk, so the newest release always has to have it.
  const last = await call('GET', `${api}/releases/latest`);
  if (last?.assets.some(a => a.name === 'Rustemio.apk') && !more.some(f => f.name === 'Rustemio.apk')) die('the last release has Rustemio.apk and this one would not: give dist/Rustemio.apk as well');
  // A draft first, so nobody is offered a release whose file is still on its way.
  const rel = await call('POST', `${api}/releases`, { tag_name: `v${ver}`, name: `Rustemio ${ver}`, body, draft: true, prerelease: ver.includes('-') });
  if (!rel) die('the release could not be created');
  const up = await call('POST', `https://uploads.github.com/repos/${repo}/releases/${rel.id}/assets?name=RustemioSetup.exe`, null, data);
  if (!up || up.digest !== `sha256:${sha}`) die(`the uploaded file does not match; the draft ${rel.html_url} was left unpublished`);
  for (const f of more) {
    const u = await call('POST', `https://uploads.github.com/repos/${repo}/releases/${rel.id}/assets?name=${encodeURIComponent(f.name)}`, null, f.data);
    if (!u || u.digest !== `sha256:${f.sha}`) die(`${f.name} does not match; the draft ${rel.html_url} was left unpublished`);
  }
  const done = await call('PATCH', `${api}/releases/${rel.id}`, { draft: false });
  console.log('published', done.html_url);
})();
