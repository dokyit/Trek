#!/bin/zsh
# holdup.sh PLAYWRIGHT_DIR [PAGE] [WAIT_MS]  -- a page with chosen requests left unanswered (stall.py), in
# the Safari engine: the load event must still fire unless the stalled file is part of the first screen.
# PLAYWRIGHT_DIR is a folder whose node_modules holds playwright-webkit; PAGE is a path of the site ("/").
# PATTERNS names what to leave unanswered, one run each (a regular expression of the file's address).
# The last three of the home page's patterns are its first screen: with those the load event must wait.
PW=$1; PAGE=${2:-/}; HERE=${0:A:h}; SITE=${HERE:h:h:h}/site; PORT=${PORT:-4311}
setopt noglob
for pat in ${=PATTERNS:-home-handed|phone-handed gorge|lake window-ask|pane-|detail-|phone-ask|phone-far valley home-split site.css}; do
  python3 $HERE/stall.py $PORT $SITE $pat 2>/dev/null &
  pid=$!; sleep 1
  echo "== left unanswered: $pat"
  node $HERE/holdup.mjs $PW "http://127.0.0.1:$PORT$PAGE" ${3:-7000} | grep -v "^   before"
  kill $pid; wait $pid 2>/dev/null
done
true
