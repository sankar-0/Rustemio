#!/bin/bash
# Runs a command, and lets go of it once another machine of this run has the file: bash unless.sh command…
"$@" & P=$!
while kill -0 $P 2> /dev/null; do
  sleep 10
  if curl -s -H "Authorization: Bearer $GH_TOKEN" "https://api.github.com/repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID/artifacts" | grep -q '"name": "ipa-'; then echo "another was first"; echo "LATE=1" >> "$GITHUB_ENV"; kill $P; pkill -x cargo; pkill -x rustc; sleep 5; exit 0; fi
done
wait $P
