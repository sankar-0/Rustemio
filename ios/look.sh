#!/bin/bash
# Opens the screens in a simulator and takes their pictures: bash look.sh pages|player|subs|party|long|torrent
mkdir -p shots
ID=io.github.sankar0.rustemio
U=$(xcrun simctl list devices available | grep "iPhone 17 Pro (" | head -1 | grep -oE "[0-9A-F-]{36}")
xcrun simctl boot "$U"; xcrun simctl bootstatus "$U" -b > /dev/null
# Thmanyah is only put in on the computer that the file is sent from; another Arabic font shows here that the place is right.
A=build/Build/Products/Debug-iphonesimulator/Rustemio.app; mkdir -p $A/fonts; F=$(ls "/System/Library/Fonts/Supplemental/Diwan Kufi.ttc" /System/Library/Fonts/Supplemental/*aghdad* 2> /dev/null | head -1); echo "font: $F"; for w in medium bold black; do cp "$F" $A/fonts/$w.otf; done
xcrun simctl install "$U" build/Build/Products/Debug-iphonesimulator/Rustemio.app || exit 1
# The home screen needs a moment to know of it.
sleep 15
shot() { # name, seconds, arguments
  local n=$1 s=$2; shift 2
  xcrun simctl terminate "$U" $ID 2> /dev/null
  xcrun simctl launch --stdout="$PWD/shots/$n.log" --stderr="$PWD/shots/$n.log" "$U" $ID "$@"
  for ((i = 0; i < s; i += 10)); do sleep $((s - i < 10 ? s - i : 10)); ps -axo rss,command | grep "[R]ustemio.app/Rustemio" | awk -v n="$n" -v t="$i" '{ print n, t "s", int($1 / 1024) " MB" }'; done
  xcrun simctl io "$U" screenshot "shots/$n.png" 2> /dev/null
  xcrun simctl spawn "$U" launchctl list | grep -q $ID || { echo "$n: the app is gone"; touch shots/FAILED; sleep 20; }
}
if [ "$1" = pages ]; then
  shot warm 40 -lang ar
  shot home 22 -lang ar
  shot home-en 18 -lang en -arabic NO
  shot search 18 -lang ar -tab 1 -q "سبايدرمان"
  shot film 18 -lang ar -open movie/tt0063350
  shot series 22 -lang ar -open series/tt2560140
  shot library 8 -lang ar -tab 2
  shot settings 8 -lang ar -tab 3
  shot hearts 6 -lang ar -tab 2 -kind heart
  shot profile 14 -lang ar -tab 3 -screen profile
  shot subs-settings 8 -lang ar -tab 3 -screen subs
  shot around 20 -lang ar -tab 3 -screen around
  shot service 14 -lang ar -tab 3 -screen service
elif [ "$1" = subs ]; then
  # English lines only: the Arabic has to come by itself.
  mkdir -p addon/stream/movie addon/subtitles/movie
  python3 lines.py 0 > addon/en.srt
  echo '{"id":"test.subs","version":"1.0.0","name":"Subs","resources":["stream","subtitles"],"types":["movie"],"idPrefixes":["tt"],"catalogs":[]}' > addon/manifest.json
  echo '{"streams":[{"name":"Good 720p","url":"https://archive.org/download/BigBuckBunny_124/Content/big_buck_bunny_720p_surround.mp4"}]}' > addon/stream/movie/tt9999999.json
  echo '{"subtitles":[{"id":"1","lang":"eng","url":"http://localhost:8099/en.srt"}]}' > addon/subtitles/movie/tt9999999.json
  python3 serve.py addon 8099 > addon.log 2>&1 & SERVER=$!
  shot warm 30 -lang ar
  shot ai 35 -lang ar -addon http://localhost:8099/manifest.json -play movie/tt9999999 -at 100
  shot ai-later 50 -lang ar -addon http://localhost:8099/manifest.json -play movie/tt9999999 -at 200
  shot sync 32 -lang ar -addon http://localhost:8099/manifest.json -play movie/tt9999999 -at 100 -sheet sync
  shot english 30 -lang en -subLang eng -subBox YES -subColor 1 -addon http://localhost:8099/manifest.json -play movie/tt9999999 -at 100
  kill $SERVER
elif [ "$1" = party ]; then
  # Two rooms' ends: this app, and Rustemio for Windows entering with the same code from elsewhere.
  CODE=$(cat room.txt); B=https://archive.org/download/BigBuckBunny_124/Content/big_buck_bunny_720p_surround.mp4
  shot warm 25 -lang ar
  shot party 20 -lang ar -tab 3 -screen party -room "$CODE"
  shot watch 120 -lang ar -room "$CODE" -film $B -at 60
  xcrun simctl terminate "$U" $ID
elif [ "$1" = torrent ]; then
  # Free films: Sintel and Big Buck Bunny, of the Blender Foundation.
  mkdir -p addon/stream/movie
  echo '{"id":"test.torrent","version":"1.0.0","name":"Torrent","resources":["stream"],"types":["movie"],"idPrefixes":["tt"],"catalogs":[]}' > addon/manifest.json
  echo '{"streams":[{"name":"Torrent 1080p","title":"Sintel\n👤 50 💾 129 MB","infoHash":"08ada5a7a6183aae1e09d831df6748d566095a10","sources":["tracker:udp://tracker.opentrackr.org:1337/announce"]},{"name":"Torrent 720p","title":"Big Buck Bunny\n👤 40 💾 276 MB","infoHash":"dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c"}]}' > addon/stream/movie/tt0063350.json
  python3 -m http.server 8099 -d addon > /dev/null 2>&1 & SERVER=$!
  shot warm 30 -lang ar
  shot torrent-start 8 -lang ar -addon http://localhost:8099/manifest.json -play movie/tt0063350
  shot torrent 70 -lang ar -addon http://localhost:8099/manifest.json -play movie/tt0063350
  shot torrent-far 45 -lang ar -addon http://localhost:8099/manifest.json -play movie/tt0063350 -at 500
  kill $SERVER
elif [ "$1" = long ]; then
  shot long 240 -lang ar -film https://archive.org/download/BigBuckBunny_124/Content/big_buck_bunny_720p_surround.mp4 -at 60
else
  B=https://archive.org/download/BigBuckBunny_124/Content/big_buck_bunny_720p_surround.mp4
  # An add-on whose first source is broken: the second has to play by itself.
  mkdir -p addon/stream/movie
  echo '{"id":"test.direct","version":"1.0.0","name":"Direct","resources":["stream"],"types":["movie"],"idPrefixes":["tt"],"catalogs":[]}' > addon/manifest.json
  echo '{"streams":[{"name":"Broken 1080p ⚡","url":"https://archive.org/download/none-such/none.mp4"},{"name":"Good 720p","url":"'$B'"},{"name":"Torrent","infoHash":"11ea02584fa6351956f35671962ab46354d99060"}]}' > addon/stream/movie/tt0063350.json
  python3 -m http.server 8099 -d addon > /dev/null 2>&1 & SERVER=$!
  shot warm 30 -lang ar
  shot player 28 -lang ar -film $B -at 100
  sleep 9; xcrun simctl io "$U" screenshot shots/player-later.png
  shot sources 32 -lang ar -addon http://localhost:8099/manifest.json -play movie/tt0063350
  shot certificate 15 -lang en -film https://expired.badssl.com/film.mp4
  kill $SERVER
fi
find ~/Library/Logs/DiagnosticReports ~/Library/Logs/CoreSimulator/"$U" -name "Rustemio*" -exec cp {} shots/ \; 2> /dev/null
[ -e shots/FAILED ] && xcrun simctl spawn "$U" log show --last 10m --style compact --predicate 'eventMessage CONTAINS "rustemio" AND process != "Rustemio"' 2> /dev/null | grep -iE "exit|kill|crash|termin|jetsam" | tail -40 > shots/why.txt
[ ! -e shots/FAILED ]
