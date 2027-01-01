#!/bin/bash
# A free film (Sintel, of the Blender Foundation) through the engine: its start, a place far into it, and letting go.
cd "$(dirname "$0")" || exit 1
H=08ada5a7a6183aae1e09d831df6748d566095a10
D=$(mktemp -d); cargo build --release --example try || exit 1
target/release/examples/try "$D" 150 > "$D/address" & E=$!
for i in $(seq 20); do [ -s "$D/address" ] && break; sleep 0.5; done
B=$(cat "$D/address"); [ -n "$B" ] || { echo "it did not start"; exit 1; }
t() { curl -s -m 90 -w ' [%{http_code}, %{time_total} s]\n' "$@"; }
t "$B/open/$H?turn=1&file="; F=$(curl -s "$B/open/$H?turn=1" | grep -oE '"file":[0-9]+' | grep -oE '[0-9]+')
t -o "$D/a" -r 0-3000000 "$B/play/$H/$F"; t -o "$D/b" -r 90000000-91000000 "$B/play/$H/$F"
t "$B/stats/$H"; file "$D/a"; ls -l "$D/a" "$D/b"; A=$(stat -f %z "$D/a" 2> /dev/null || stat -c %s "$D/a"); C=$(stat -f %z "$D/b" 2> /dev/null || stat -c %s "$D/b")
t "${B%/*}/wrong/stats/$H"; t "$B/only/0000000000000000000000000000000000000000?turn=3"; t "$B/open/$H?turn=2"; t "$B/play/$H/$F"
echo "left behind:"; ls "$D/rustemio-torrents"; kill $E
[ "$A" = 3000001 ] && [ "$C" = 1000001 ]
