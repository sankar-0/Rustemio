#!/bin/bash
# Opens the screens in an emulator and takes their pictures: bash look.sh pages|player phone|tv
mkdir -p shots; ID=io.github.sankar0.rustemio; TV=; [ "$2" = tv ] && TV=1
adb install -r android/probe/*.apk || exit 1
adb shell settings put secure immersive_mode_confirmations confirmed; adb shell settings put global hide_error_dialogs 1
adb logcat -G 8M; adb logcat -c
snap() { adb exec-out screencap -p > "shots/$1.png"; }
key() { for k in "$@"; do adb shell input keyevent "$k"; sleep 0.7; done; }
shot() { # name, seconds, extras
  local n=$1 s=$2; shift 2
  adb shell am start -n $ID/.Main "$@" > /dev/null; sleep "$s"; [ $TV ] || adb shell am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS > /dev/null; snap "$n"
  adb shell pidof $ID > /dev/null || { echo "$n: the app is gone"; touch shots/FAILED; }
}
if [ "$1" = pages ]; then
  shot home 45 --es lang ar
  if [ $TV ]; then key DPAD_DOWN DPAD_LEFT DPAD_LEFT; sleep 4; snap home-down; key DPAD_DOWN DPAD_DOWN; sleep 3; snap home-services; key DPAD_DOWN DPAD_DOWN DPAD_DOWN; sleep 4; snap home-far; key DPAD_CENTER; sleep 9; snap opened; key BACK; sleep 3; snap back; key BACK; sleep 2; snap home-top; key DPAD_RIGHT; sleep 1; snap rail; fi
  shot home-en 12 --es lang en
  shot film 16 --es lang ar --es open movie/tt0063350
  shot series 18 --es lang ar --es open series/tt2560140
  if [ $TV ]; then key DPAD_DOWN DPAD_DOWN; sleep 2; snap series-down; else adb shell input swipe 500 1800 500 500 300; sleep 2; snap series-down; fi
  shot search 6 --es lang ar --ei tab 1
  shot library 5 --es lang ar --ei tab 2
  shot settings 6 --es lang ar --ei tab 3
  if [ $TV ]; then key DPAD_DOWN DPAD_DOWN DPAD_CENTER; else adb shell input swipe 500 1800 500 600 300; fi; sleep 2; snap settings-down
  shot profile 12 --es lang ar --es screen profile
  shot subs 6 --es lang ar --es screen subs
  shot signin 9 --es lang ar --es screen signin
  shot party 9 --es lang ar --es screen party --es room new
  shot service 14 --es lang ar --es screen service
else
  B=https://archive.org/download/BigBuckBunny_124/Content/big_buck_bunny_720p_surround.mp4
  mkdir -p addon/stream/movie addon/subtitles/movie
  (cd ios && python3 lines.py 0) > addon/en.srt
  echo '{"id":"test.all","version":"1.0.0","name":"Test","resources":["stream","subtitles"],"types":["movie"],"idPrefixes":["tt"],"catalogs":[]}' > addon/manifest.json
  # The first source is broken: the second has to play by itself.
  echo '{"streams":[{"name":"Broken 1080p ⚡","url":"https://archive.org/download/none-such/none.mp4"},{"name":"Good 720p","url":"'$B'"}]}' > addon/stream/movie/tt9999999.json
  echo '{"subtitles":[{"id":"1","lang":"eng","url":"http://localhost:8099/en.srt"}]}' > addon/subtitles/movie/tt9999999.json
  python3 ios/serve.py addon 8099 > shots/addon.log 2>&1 & SERVER=$!
  adb reverse tcp:8099 tcp:8099
  shot warm 30 --es lang ar --es addon http://localhost:8099/manifest.json
  shot ai 40 --es lang ar --es play movie/tt9999999
  if [ $TV ]; then key DPAD_RIGHT DPAD_RIGHT DPAD_RIGHT; snap seek; sleep 6; key DPAD_UP; sleep 1; snap bars; key DPAD_UP DPAD_CENTER; sleep 2; snap panel; key BACK BACK; sleep 1; snap plain; else adb shell input tap 1200 540; sleep 1; snap bars; fi
  key MEDIA_PAUSE; sleep 1; snap paused
  shot film 30 --es lang en --es film $B
  # Free films of the Blender Foundation, as torrents.
  shot torrent-start 6 --es lang ar --es film 08ada5a7a6183aae1e09d831df6748d566095a10
  sleep 50; snap torrent; adb logcat -d | grep -E " rustemio *:" | tail -12
  adb shell dumpsys meminfo $ID | grep -E "TOTAL|Native Heap|Java Heap" | head -5
  kill $SERVER
fi
adb logcat -d > shots/all.log; grep -E "AndroidRuntime|FATAL| rustemio *:|ANR in" shots/all.log | tail -60 > shots/log.txt; cat shots/log.txt
[ ! -e shots/FAILED ]
