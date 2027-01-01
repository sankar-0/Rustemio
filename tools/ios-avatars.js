// node tools/ios-avatars.js: writes ios/Resources/avatars.json, the picture library of src/avatars.rs in its order.
const fs = require('fs'), path = require('path');
process.chdir(path.join(__dirname, '..'));
const rs = fs.readFileSync('src/avatars.rs', 'utf8'), str = '"((?:[^"\\\\]|\\\\.)*)"';
const part = n => { const m = new RegExp(`const ${n}: [^=]*= &\\[([\\s\\S]*?)\\];`).exec(rs); if (!m) throw `${n} is not in src/avatars.rs`; return m[1].replace(/\/\/ .*$/gm, ''); };
const list = n => [...part(n).matchAll(new RegExp(str, 'g'))].map(m => JSON.parse(`"${m[1]}"`));
const KIND = { ANIME: 2, SERIES: 3, MOVIES: 4, CARTOONS: 5, GAMES: 6, OTHER: 7 };
const ONE = list('ONE_TITLE'), GAME = list('GAME'), PLAIN = list('PLAIN'), FIRST = list('FIRST'), LAST = list('LAST'), LEADS = list('LEADS');
const stars = [...part('STARS').matchAll(new RegExp(`\\(${str}, ${str}, ${str}, (\\w+)\\)`, 'g'))].map(m => [m[1], m[3], m[2], KIND[m[4]]]);
const arabic = [...part('ARABIC').matchAll(new RegExp(`\\(${str}, ${str}\\)`, 'g'))].map(m => [m[1], m[2]]);
const titleOf = g => { const t = ONE.find(t => g.startsWith(t)); if (t) return t; const c = g.indexOf(' Season '), d = g.indexOf(' ('); return g.slice(0, c >= 0 ? c : d >= 0 ? d : undefined).replace(/ S\d+$/, ''); };
const FILMS = ['Marvel', 'Disney Collection', 'Pixar', 'Star Wars', 'Hulu and TV Series', '20th Century'];
const base = (name, title) => {
  let n = name.replace(/\d+$/, '').trimEnd() || name;
  n = n.replace(/^S\d /, '');
  for (const e of [' Season', ' Character Art', ' Close up', ' Game Art']) if (n.endsWith(e)) n = n.slice(0, -e.length);
  const i = n.indexOf(' - ');
  return i < 0 ? n : FILMS.includes(title) ? n.slice(i + 3) : n.slice(0, i);
};
const has = (l, t) => l.some(g => t === g || (t.startsWith(g) && g !== 'General' && g !== 'Classics')), of = new Map();
for (const x of JSON.parse(fs.readFileSync('assets/avatars.json', 'utf8'))) {
  const title = titleOf(x.group), cat = { 1: 2, 2: 3, 3: 4 }[x.cat] || (has(GAME, title) ? 6 : has(PLAIN, title) ? 7 : 5), k = `${title}|${cat}`;
  if (!of.has(k)) of.set(k, { title, cat, items: [] });
  of.get(k).items.push([x.name, x.url]);
}
const sections = [...of.values()];
for (const s of sections) {
  // First one picture of everybody, then the second of each, and so on.
  const seen = {}, lead = n => { const i = LEADS.indexOf(n); return i < 0 ? 999 : i; };
  s.items = s.items.map((v, i) => { const b = base(v[0], s.title).toLowerCase(); seen[b] = (seen[b] || 0) + 1; return { v, i, t: seen[b], l: lead(b) }; }).sort((a, b) => a.t - b.t || a.l - b.l || a.i - b.i).map(x => x.v);
}
const place = t => FIRST.includes(t) ? FIRST.indexOf(t) : LAST.includes(t) ? 900 : 500;
sections.sort((a, b) => place(a.title) - place(b.title) || b.items.length - a.items.length || (a.title < b.title ? -1 : 1));
const out = { stars, sections, arabic };
fs.writeFileSync('ios/Resources/avatars.json', JSON.stringify(out));
console.log(`${stars.length} stars, ${sections.length} titles, ${sections.reduce((n, s) => n + s.items.length, 0)} pictures, ${arabic.length} Arabic names; first: ${sections.slice(0, 5).map(s => `${s.title} (${s.items.slice(0, 3).map(i => i[0])})`).join(', ')}`);
if (stars.length < 15 || sections.length < 50 || arabic.length < 60) throw 'the library looks too small';
