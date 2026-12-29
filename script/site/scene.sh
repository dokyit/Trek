#!/bin/zsh
# The home page's demo scene in the isolated test app, and its pictures. What the agents say and
# do is in scenes/*.scene, which the scripted agent plays (`mock:scene`); nothing here calls a model.
#
#   scene.sh stage          relaunch the isolated test app (clean profile, 1360x850), start every
#                           thread and give each its Claude Code or Codex identity
#   scene.sh scene          the same in a test app that is already running
#   scene.sh shots          play the scene through and take every picture: $S/NAME-<theme>.png (2x)
#   scene.sh far            on a fresh scene (after `stage`): the same, and an agent starts
#                           the thread on the second computer (job-far, n-far)
#   scene.sh web            turn the pictures into the site's WebP files in $S/web (windows also
#                           at 1x and with an active window's three buttons, crops lossless);
#                           copy them to site/assets/img/ask/
#   scene.sh cue NAME       let a scene go on past its `hold` (ship, routes, forms, check, old,
#                           ask, ios, load)
#   scene.sh shot NAME      the window as it is, in Paper and Night
#   scene.sh narrow NAME    the same at 576x1000, where the chat is 359 points wide
#   scene.sh stop           quit the test app and the demo page's server
#
# The scene: four projects. In billing-api, Codex has fixed a checkout timeout. In atlas-web, "Cut
# the dashboard's load time" waits at `ship` before it asks which of two results ships. In atlas,
# "Add passkey sign-in" (Claude Code) hands parts to three other agents, waits at `check` before it
# tries the page in the Browser and at `ask` before its question; its third helper works until
# `old`. In atlas-ios, Codex waits at `ios` before its question. Last, the app pairs with itself
# as a second computer and a thread runs there; in `far`, an agent here starts that thread.
# Everything is on the invisible Trek Test Display; nothing takes the keyboard or comes to the front.
HERE=${0:A:h}
S=${TREK_SITE_SCRATCH:?set TREK_SITE_SCRATCH to a folder for the scene and its pictures}
W=${TREK_REPO:-${HERE:h:h}}
T=$W/.agents/skills/verify-trek/scripts/trek-dev
D=$S/demo
CUE=$S/cue
PORT=5199
SIZE=${TREK_SITE_SIZE:-1360x850}   # the window, in points
PY=${TREK_SITE_PYTHON:-python3}   # needs Pillow
cd $W
q() { "$@" >/dev/null 2>&1 || echo "FAILED: $*"; }
shotdir() { $T status | python3 -c "import json,sys; print(json.load(sys.stdin)['runtime_dir'] + '/shot')"; }
raw() { python3 $HERE/shotcmd.py $(shotdir) "$@"; }
# els PATTERN: the ids on screen that match, in order.
els() { q $T control elements; grep -oE "^$1" $(shotdir)/elements.txt | sort -u; }
# calm [MS]: the card at the right closed, the pointer parked on the title, and a moment to settle.
calm() {
  [[ -n $(els "hub-card") ]] && q $T control click hub
  q $T control hover title-text; q $T control wait ${1:-700}
}
cue() { touch $CUE/$1; }

# thread PROJECT TITLE PROMPT: a new thread in a project, named once its first words are in.
thread() {
  q $T project $D/$1
  q $T send "$3" --no-wait
  q $T control wait 1500
  q $T control title "$2"
}

# KEEP_BUILD=1 stages again with the test app this checkout built last, without asking cargo.
stage() {
  local kept=() home
  q $T stop
  if [[ -n ${KEEP_BUILD:-} ]]; then
    home=${$(shotdir):h}
    [[ -x $home/bin/trek ]] && { rm -rf $S/bin; mv $home/bin $S/bin; }
  fi
  q $T reset --yes
  [[ -n ${KEEP_BUILD:-} && -d $S/bin ]] && { mkdir -p $home; mv $S/bin $home/bin; kept=(--no-build); }
  $T start --size $SIZE $kept >$S/start.log 2>&1 || { echo "FAILED: start"; tail -5 $S/start.log; return 1; }
  scene
}

# setup SCENES PROJECT...: the demo projects, the scene files with their cues, the page's server and
# the agents' names, in a freshly started test app.
setup() {
  local from=$1; shift
  rm -rf $D $CUE $S/scenes; mkdir -p $CUE $S/scenes
  for name in $@; do
    mkdir -p $D/$name && python3 $HERE/make_repo.py $D/$name $name >/dev/null
  done
  for f in $from/*.scene; do sed "s|@CUE@|$CUE|g; s|@SCENES@|$S/scenes|g" $f > $S/scenes/${f:t}; done
  # The page the agent opens in the Browser.
  [[ -f $S/server.pid ]] && kill $(cat $S/server.pid) 2>/dev/null && sleep 1   # the port is free a moment later
  local html=$HERE/scenes/sign-in.html; [[ -f $from/sign-in.html ]] && html=$from/sign-in.html
  mkdir -p $S/page && cp $html $S/page/sign-in.html && cp $html $S/page/index.html
  (cd $S/page && python3 -m http.server $PORT --bind 127.0.0.1 >/dev/null 2>&1 & echo $! > $S/server.pid)
  sleep 1; curl -sf -o /dev/null http://127.0.0.1:$PORT/sign-in.html || echo "FAILED: the demo page's server"
  q $T control dress "Claude Code|Sonnet 5.5|Opus 5.5"
  q $T control pace 0
  q $T control glass off
  q $T control theme paper
}

scene() { # in a freshly started test app
  setup $HERE/scenes atlas atlas-web billing-api atlas-ios
  thread billing-api "site:codex:Fix the checkout timeout" \
    "Checkout times out for some customers. Find out why and fix it mock:scene $S/scenes/fix.scene"
  q $T control wait idle 40000
  thread atlas-ios "site:codex:Port settings to SwiftUI" \
    "Port the settings screens to SwiftUI, one screen at a time mock:scene $S/scenes/ios.scene"
  thread atlas-web "site:claude:Cut the dashboard's load time" \
    "The dashboard takes three seconds to open. Get it under one mock:scene $S/scenes/ship.scene"
  thread atlas "site:claude=claude-opus-5-5:Add passkey sign-in" \
    "Add passkey sign-in to the web app and the API mock:scene $S/scenes/job.scene"
  q $T control wait 6000
  q $T control models-demo site
  echo staged
}

shot() { # NAME
  [[ -n ${QUIET:-} ]] && return
  for theme in paper night; do
    q $T control theme $theme
    q $T control wait 700
    q $T screenshot $1-$theme --output $S/$1-$theme.png --real
  done
  q $T control theme paper
}

narrow() { # NAME
  [[ -n ${QUIET:-} ]] && return
  raw "resize 576 1000" "wait 600" >/dev/null
  shot $1
  raw "resize ${SIZE/x/ }" "wait 600" >/dev/null
}

# answer TITLE N [SEND]: open the thread that asks and pick its Nth choice (from 0); SEND answers.
answer() {
  q $T open "title:$1"
  q $T control wait 800
  q $T control click "$(els "q-mock-question-[0-9]+-0-$2" | head -1)"
  [[ -n ${3:-} ]] && { q $T control click q-send; q $T control wait 2500; }
}

play() { # after stage or scene: every thread to its end, with a picture at each step
  # A finished fix is open; three threads work; nothing waits.
  q $T open "title:Fix the checkout"
  calm; shot job-work
  # One thread asks. Its row moves to the Inbox; the note about it goes after a few seconds.
  cue ship; q $T control wait 9000
  calm; shot job-waiting
  # The lead's first helper ends about half a minute in, so its row shows the time it took.
  cue routes
  # The question, with a choice picked, then answered.
  answer "Cut the dashboard" 1
  calm; shot job-question; narrow n-question
  q $T control click q-send; q $T control wait 2500
  calm; shot job-answered; narrow n-answered
  # The lead's second helper ends; the third starts, and gets its identity.
  cue forms; q $T control wait 8000
  q $T control models-demo site
  # The lead and the agents it started, then the page it tries in Trek's Browser.
  q $T open "title:Add passkey"
  calm; narrow n-job
  cue check; q $T control wait 3000
  q $T open tool:browser
  q $T control browser go http://localhost:$PORT/sign-in.html
  calm 2500; shot job-browser
  q $T control click panel-close
  cue old
  # Two projects ask at once.
  cue ask; cue ios; q $T control wait 9000
  q $T open "title:Port settings"
  calm; shot job-inbox
  answer "Port settings" 0 send
  answer "Add passkey" 0 send
}

# A second computer: the app paired with itself, and a thread started there. Every thread here is
# that computer's too, so this computer's projects are folded. The card at the right says where
# the thread runs.
machines() {
  q $T control pair-self; q $T control wait 7000
  q $T project $D/atlas
  q $T control machine-draft
  cue load
  q $T send "Run the load test on the new sign-in mock:scene $S/scenes/load.scene" --no-wait
  q $T control wait 2500
  q $T control title "site:codex:Run the sign-in load test"
  q $T control models-demo site
  for fold in $(els "live-fold-[0-9a-f-]+"); do q $T control click $fold; done
  q $T control click "$(els "live-line-machine:[0-9a-f]+:[0-9a-f-]+" | tail -1)"   # the newest
  calm 1500
  q $T control click hub; q $T control hover title-text; q $T control wait 600
  shot job-machines
}

# The same computer, and an agent here starts the thread there. That computer lets agents start
# threads on it (Settings, Phone & Machines). Run it on a fresh scene: `stage`, then `far`.
far() {
  QUIET=1 play
  q $T control pair-self; q $T control wait 7000
  q $T open settings:phone
  q $T control reveal agent-threads-here
  q $T control click agent-threads-here; q $T control wait 800
  thread atlas "site:claude=claude-opus-5-5:Check sign-in under load" \
    "Check that the new sign-in holds up under load mock:scene $S/scenes/far.scene"
  sleep 140; cue load   # the load test takes a while
  q $T control wait idle 40000
  # That thread is this app's own too: named as Codex's, then its tab here is closed.
  q $T open "title:Sign-in load test"
  q $T control title "site:codex:Sign-in load test"
  q $T control models-demo site
  q $T control key cmd-w; q $T control wait 400
  for fold in $(els "live-fold-[0-9a-f-]+"); do q $T control click $fold; done
  q $T open "title:Check sign-in under load"
  calm 1500; shot job-far; narrow n-far
}

# crop NAME FROM X Y W H: a crop in points of a 2x picture, lossless, in both themes.
crop() {
  for theme in paper night; do
    cwebp -quiet -lossless -crop $(($3 * 2)) $(($4 * 2)) $(($5 * 2)) $(($6 * 2)) $S/$2-$theme.png -o $S/web/$1-$theme.webp
  done
}

web() {
  mkdir -p $S/web
  # The one retouch: the window's three buttons, which macOS draws grey in a window that isn't in
  # front, come from a capture of an active Trek window in the same theme (lights.py).
  for theme in paper night; do
    ${=PY} $HERE/lights.py $W/site/assets/img/ask/w-b-working-$theme.webp $S/lit $S/job-*-$theme.png(N) || return 1
  done
  for png in $S/lit/job-*.png(N); do
    cwebp -quiet -q 92 -m 6 -sharp_yuv $png -o $S/web/${png:t:r}.webp
    cwebp -quiet -q 92 -m 6 -sharp_yuv -resize ${=SIZE/x/ } $png -o $S/web/${png:t:r}@1x.webp
  done
  # The first screen's narrow pictures: the sidebar, then the chat of the 576-wide window.
  crop side-job-work job-work 0 35 272 487
  crop side-job-waiting job-waiting 0 35 272 487
  crop phone-job-question n-question 209 192 359 487
  crop phone-job-answered n-answered 209 192 359 487
  # A crop for each part of the page's middle, for phones.
  crop detail-job-machines job-machines 0 290 272 332
  crop detail-job-handed n-job 209 190 359 286
  crop detail-job-inbox job-inbox 0 196 272 366
  [[ -f $S/n-far-paper.png ]] && crop detail-job-far n-far 209 186 359 220
}

# home.sh takes the functions above and plays a scene of its own.
[[ $ZSH_EVAL_CONTEXT == *:file* ]] && return

case ${1:-} in
  stage) stage ;;
  scene) scene ;;
  shots) play; machines; echo shot ;;
  far) far; echo shot ;;
  cue) cue $2 ;;
  shot) shot $2 ;;
  narrow) narrow $2 ;;
  web) web ;;
  stop) q $T stop; [[ -f $S/server.pid ]] && kill $(cat $S/server.pid) 2>/dev/null; rm -f $S/server.pid ;;
  *) sed -n '2,18p' $0 ;;
esac
