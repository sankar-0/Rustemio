#!/bin/bash
# Opens the screens in a simulator and takes their pictures: bash look.sh pages|player|party
mkdir -p shots
ID=io.github.sankar0.rustemio
U=$(xcrun simctl list devices available | grep "iPhone 17 Pro (" | head -1 | grep -oE "[0-9A-F-]{36}")
xcrun simctl boot "$U"; xcrun simctl bootstatus "$U" -b > /dev/null
xcrun simctl install "$U" build/Build/Products/Debug-iphonesimulator/Rustemio.app || exit 1
shot() { # name, seconds, arguments
  local n=$1 s=$2; shift 2
  xcrun simctl terminate "$U" $ID 2> /dev/null
  xcrun simctl launch --stdout="$PWD/shots/$n.log" --stderr="$PWD/shots/$n.log" "$U" $ID "$@"
  sleep "$s"; xcrun simctl io "$U" screenshot "shots/$n.png" 2> /dev/null
  xcrun simctl spawn "$U" launchctl list | grep -q $ID || { echo "$n: the app is gone"; touch shots/FAILED; }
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
elif [ "$1" = party ]; then
  # Two rooms' ends: this app, and Rustemio for Windows entering with the same code from elsewhere.
  CODE=$(cat room.txt); B=https://archive.org/download/BigBuckBunny_124/Content/big_buck_bunny_720p_surround.mp4
  shot warm 25 -lang ar
  shot party 20 -lang ar -tab 3 -screen party -room "$CODE"
  shot watch 120 -lang ar -room "$CODE" -film $B -at 60
  xcrun simctl terminate "$U" $ID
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
cp ~/Library/Logs/DiagnosticReports/Rustemio* shots/ 2> /dev/null
[ ! -e shots/FAILED ]
