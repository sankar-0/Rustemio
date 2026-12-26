// Builds assets/titles.tsv.gz: well-known films and series with their English and Arabic names, from Wikidata (CC0).
// The search uses it to match names in either language, spelling mistakes included.
// node tools/titles/make.js [folder with items.tsv and names.tsv saved from an earlier run]
const fs = require('fs'), path = require('path'), zlib = require('zlib');
const PRE = 'PREFIX wd: <http://www.wikidata.org/entity/> PREFIX wdt: <http://www.wikidata.org/prop/direct/> PREFIX wikibase: <http://wikiba.se/ontology#> PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#> PREFIX schema: <http://schema.org/> PREFIX skos: <http://www.w3.org/2004/02/skos/core#> ';
const FILM = 'Q11424 Q24869 Q506240 Q202866 Q20650540 Q229390 Q29168811'.split(' '), SHOW = 'Q5398426 Q1259759 Q63952888 Q581714 Q117467246 Q15416 Q526877 Q100269041 Q113687694 Q113671041 Q98807719'.split(' ');
const BASE = `VALUES ?c {${[...FILM, ...SHOW].map(x => 'wd:' + x).join(' ')}} ?i wdt:P31 ?c . ?i wdt:P345 ?tt . ?i wikibase:sitelinks ?n . FILTER(?n >= 8) `;
const parse = t => t.trim().split('\n').slice(1).map(l => l.split('\t').map(v => v.replace(/^<.*\/|>$/g, '').replace(/^"(.*)"(@\w+)?$/, '$1').replace(/\\"/g, '"').replace(/[|\t]/g, ' ').trim()));
const get = async (name, q, tries = 5) => {
  if (process.argv[2]) return parse(fs.readFileSync(path.join(process.argv[2], name + '.tsv'), 'utf8'));
  const r = await fetch('https://qlever.dev/api/wikidata', { method: 'POST', headers: { 'content-type': 'application/sparql-query', accept: 'text/tab-separated-values' }, body: PRE + q, signal: AbortSignal.timeout(90000) });
  if (r.status === 429 && tries) { await new Promise(k => setTimeout(k, 15000)); return get(name, q, tries - 1); }
  if (!r.ok) throw 'Wikidata: ' + r.status;
  return parse(await r.text());
};
(async () => {
  const items = await get("items", `SELECT ?i (MIN(?tt) AS ?t) (MIN(?c) AS ?cc) (MIN(?n) AS ?nn) (MIN(?en) AS ?e) (MIN(?d) AS ?y) WHERE { ${BASE} OPTIONAL{?i rdfs:label ?en FILTER(LANG(?en)="en" || LANG(?en)="mul")} OPTIONAL{?i wdt:P577|wdt:P580 ?d} } GROUP BY ?i`);
  const names = await get("names", `SELECT DISTINCT ?i ?l WHERE { ${BASE} { ?i rdfs:label|skos:altLabel ?l . FILTER(LANG(?l)="ar") } UNION { ?a schema:about ?i ; schema:isPartOf <https://ar.wikipedia.org/> ; schema:name ?l } }`);
  const ar = new Map();
  for (const [q, l] of names) if (/[\u0600-\u06ff]/.test(l)) ar.set(q, [...(ar.get(q) || []), l]);
  const rows = items.filter(([q, t, , n, e]) => /^tt\d+$/.test(t) && (e || ar.has(q)) && (+n >= 12 || ar.has(q)))
    .sort((a, b) => b[3] - a[3])
    .map(([q, t, c, n, e, y]) => [SHOW.includes(c) ? 's' : 'm', t.slice(2), (y || '').slice(0, 4), n, q.slice(1), e, [...new Set((ar.get(q) || []).map(l => l.replace(/ \([^)]*\)$/, '')))].slice(0, 5).join('|')].join('\t'));
  if (rows.length < 15000) throw 'too few titles: ' + rows.length;
  const out = zlib.gzipSync(rows.join('\n'), { level: 9 });
  fs.writeFileSync(path.join(__dirname, '../../assets/titles.tsv.gz'), out);
  console.log(rows.length, 'titles,', rows.filter(r => !r.endsWith('\t')).length, 'with Arabic names,', out.length >> 10, 'KB');
})();
