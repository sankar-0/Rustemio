#!/bin/bash
# Opens every screen in a simulator and takes its picture: shots/*.png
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
B=https://download.blender.org/peach/bigbuckbunny_movies/BigBuckBunny_320x180.mp4
shot warm 50 -lang ar
shot home 25 -lang ar
shot home-en 20 -lang en -arabic NO
shot search 20 -lang ar -tab 1 -q "سبايدرمان"
shot film 20 -lang ar -open movie/tt0063350
shot series 25 -lang ar -open series/tt2560140
shot library 8 -lang ar -tab 2
shot settings 8 -lang ar -tab 3
shot player 30 -lang ar -film $B -at 100
sleep 12; xcrun simctl io "$U" screenshot shots/player-later.png
shot sources 30 -lang ar -play movie/tt0063350
cp ~/Library/Logs/DiagnosticReports/Rustemio* shots/ 2> /dev/null
[ ! -e shots/FAILED ]
