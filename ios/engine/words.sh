#!/bin/bash
# Subtitles through the engine: a film made here with English lines inside, and the same lines 3.4 s late as a file.
cd "$(dirname "$0")" || exit 1
D=$(mktemp -d); mkdir "$D/e" "$D/w"
python3 ../lines.py 0 > "$D/w/in.srt"; python3 ../lines.py 3.4 > "$D/w/late.srt"
ffmpeg -v error -f lavfi -i testsrc=s=160x90:r=5:d=600 -i "$D/w/in.srt" -c:v libx264 -preset ultrafast -c:s srt -metadata:s:s:0 language=eng "$D/w/film.mkv" || exit 1
python3 ../serve.py "$D/w" 8077 & W=$!
cargo build --release --example try || exit 1
target/release/examples/try "$D/e" 120 > "$D/address" & E=$!
for i in $(seq 20); do [ -s "$D/address" ] && break; sleep 0.5; done
U=http://127.0.0.1:8077 python3 - "$(cat "$D/address")" <<'PY'
import json, os, re, sys, time, urllib.request
base, U, bad = sys.argv[1], os.environ["U"], []
def ask(what, **j):
    t = time.time()
    r = json.load(urllib.request.urlopen(urllib.request.Request(f"{base}/{what}", json.dumps(j).encode()), timeout=90))
    print(f"{what}: {time.time() - t:.2f} s"); return r
def check(name, ok, *more): print("ok  " if ok else "FAIL", name, *more); ok or bad.append(name)
c = ask("cues", sub=U + "/late.srt")["cues"]; check("lines of a file", len(c) == 150, c[0])
s = ask("sync", film=U + "/film.mkv", sub=U + "/late.srt"); check("laid on the film", abs(s.get("off", 0) + 3.4) < 0.1 and abs(s["cues"][0][0] - 3) < 0.1, s.get("off"), s.get("cues", [0])[0])
def ai(name, late, **j):
    n = ask("ai", t=100, title="Test", key="", **j)["job"]; begun = time.time(); r = {}
    while time.time() - begun < 25:
        r = ask("ai-at", job=n, t=100 + time.time() - begun, loaded=600)
        if sum(1 for l in r["cues"] if l[0] > 100) > 20 and any(99 < l[0] < 112 for l in r["cues"]): break
        time.sleep(1)
    now = [l for l in r["cues"] if l[0] > 98]
    check(name, len(now) > 20 and now[0][0] < 112 and all(re.search("[\u0600-\u06ff]", l[2]) for l in now), f"{time.time() - begun:.1f} s", r["from"], r["fails"], now[:3])
    times = [l[0] for l in c]
    check(name + ", at its time", bool(now) and all(min(abs(l[0] + late - t) for t in times) < 0.1 for l in now))
    return n
a = ai("translated from inside the film", 3.4, film=U + "/film.mkv", nth=0, src=2, sub="")
b = ai("translated from a file, and moved", 3.4, film=U + "/film.mkv", sub=U + "/late.srt")
check("the first one is over", ask("ai-at", job=a, t=1).get("over") is True)
ask("ai-stop", job=a); check("only its own is stopped", "cues" in ask("ai-at", job=b, t=100)); ask("ai-stop", job=b); check("stopped", ask("ai-at", job=b, t=1).get("over") is True)
j = ask("about", type="movie", id="tt0241527", en=False); check("cast", len(j["cast"]) > 5, j["cast"][:2]); check("film series", len((j["set"] or {}).get("items", [])) > 5, (j["set"] or {}).get("name"))
j = ask("market", type="movie", id="tt0241527", name="Harry Potter and the Sorcerer's Stone", country="SA", en=True); check("similar", len(j["like"]) > 5); print("     where:", [o["name"] for o in j["at"]])
j = ask("service", i=0, series=True, after="", en=False); check("a service", len(j["items"]) > 20 and bool(j["next"]), j["items"][:1])
j = ask("sets", en=False); check("collections", len(j["items"]) > 15, len(j["items"]))
j = ask("person", name="Keanu Reeves", en=False); check("a person", len(j["films"]) > 3, len(j["films"]), len(j["shows"]))
sys.exit(f"failed: {bad}" if bad else 0)
PY
R=$?; kill $E $W; exit $R
