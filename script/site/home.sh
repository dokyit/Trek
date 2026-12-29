#!/bin/zsh
# The home page's pictures: six windows, their details and phone crops, in Paper and
# Night, all from one scene in the isolated test app. What the agents say and do is in
# scenes/home/*.scene (`mock:scene`); nothing here calls a model. scene.sh has the parts it shares.
#
#   TREK_SITE_SCRATCH=<folder> TREK_SITE_PYTHON=<python with Pillow> script/site/home.sh all
#
#   home.sh all      stage, shots, web and stop
#   home.sh stage    build and relaunch the test app (clean profile) and start every thread;
#                    KEEP_BUILD=1 takes the app this checkout built last, without asking cargo
#   home.sh shots    play the scene through once and take every picture: $S/NAME-<theme>.png (2x)
#   home.sh web      cut them into $OUT (windows also at 1x and with an active window's buttons,
#                    crops lossless); TREK_SITE_OUT, else site/assets/img/home.
#                    Then: home_looks.py on that folder, and ask/build.py --prune
#   home.sh stop     quit the test app and the demo page's server
#
#   TREK_SITE_SIZE   the window in points (1120x700)
#   TREK_SITE_ALSO   a second size for the first two windows, NAME-<width>, or empty for none
: ${TREK_SITE_SIZE:=1120x700}
HOME_SCENES=${0:A:h}/scenes/home
source ${0:A:h}/scene.sh
ALSO=${TREK_SITE_ALSO-1200x750}
PAIR=${TREK_SITE_PAIR:-1010x900}
MID=${TREK_SITE_MID:-788x760}
ASK=${TREK_SITE_ASK:-760x842}
TALL=${TREK_SITE_TALL:-1120x840}
OUT=${TREK_SITE_OUT:-$W/site/assets/img/home}
# Who works on what, by model. Claude's are ids from Trek's catalog (trek-core/src/catalog.rs). Codex's
# list comes from Codex when Trek runs, so its two are written as Trek then shows them: a name the
# test app doesn't know is shown as given.
OPUS="site:claude=claude-opus-5-6" SONNET="site:claude=claude-sonnet-5-6" ASTRA="site:codex=GPT-6.3 Astra"

# The app names a computer as `scutil` does, and the second computer is this one: it reads the demo's
# name from here. Nothing on the Mac is renamed, and no picture has its real name.
mkdir -p $S/names
print -r '#!/bin/sh
[ "$*" = "--get ComputerName" ] && { echo "Mac mini"; exit; }
exec /usr/sbin/scutil "$@"' > $S/names/scutil
chmod +x $S/names/scutil
path=($S/names $path)

# take NAME: the window in both themes, and where everything in it is (NAME.els), for the crops.
take() { shot $1; q $T control elements; cp $(shotdir)/elements.txt $S/$1.els; }
# thin NAME: the same at 576x1000, where the chat is 359 points wide.
thin() { resize 576x1000; resize 576x1000; take $1; resize $SIZE; }   # twice: once did not always take
resize() { raw "resize ${1/x/ }" "wait 900" >/dev/null; }

# also NAME: the window as it is at the second size.
also() {
  [[ -z $ALSO ]] && return
  resize $ALSO; take $1-${ALSO%x*}; resize $SIZE
}

# apart PROJECT BRANCH TITLE PROMPT: a thread in a worktree of its own, as "New thread runs in" on
# the draft makes it. Trek names the branch after the prompt; BRANCH is a shorter one, so the
# sidebar has room for the title. `rename` gives it, in git and in this test profile's own list,
# and `models-demo` right after makes the app read it.
apart() {
  q $T project $D/$1
  q $T control click env-place; q $T control wait 300
  q $T control key "down down down enter"; q $T control wait 300
  q $T send "$4" --no-wait
  q $T control wait 3000
  q $T control title "$3"
  branches+=("$2:$3")
}
branches=()
sql() { sqlite3 -cmd ".timeout 3000" -separator $'\t' ${$(shotdir):h}/data/trek.sqlite "$1"; }
rename() {
  local one row parts=()
  for one in $branches; do
    row=$(sql "select id, worktree_path, worktree_branch from threads where title = '${${one#*:}//\'/''}'")
    parts=("${(@ps:\t:)row}")
    [[ -d ${parts[2]:-} ]] || { echo "FAILED: no worktree for ${one#*:}"; continue; }
    q git -C $parts[2] branch -m $parts[3] ${one%%:*}
    sql "update threads set worktree_branch = '${one%%:*}' where id = '$parts[1]'"
  done
}
# page: the demo's sign-in page in the Browser, tried again until it's there.
page() {
  local try
  for try in {1..6}; do
    q $T control browser go http://localhost:$PORT/; q $T control wait 1500
    $T control browser expect loaded >/dev/null 2>&1 && return
  done
  echo "FAILED: the page in the Browser"
}
# shut TITLE: that thread's tab closed; it works on.
shut() { q $T open "title:$1"; q $T control key secondary-w; q $T control wait 300; }

scene() { # in a freshly started test app
  setup $HOME_SCENES atlas atlas-ios console billing-api
  q $T control dress "Claude Code|Sonnet 5.6|Opus 5.6"
  thread billing-api "${ASTRA}:Fix checkout timeout" \
    "Checkout times out for some customers. Find out why and fix it mock:scene $S/scenes/fix.scene"
  q $T control wait idle 40000
  thread atlas-ios "${ASTRA}:Port settings to SwiftUI" \
    "Port the settings screens to SwiftUI, one screen at a time mock:scene $S/scenes/ios.scene"
  thread console "${SONNET}:Cut dashboard load time" \
    "The dashboard takes three seconds to open. Get it under one mock:scene $S/scenes/load-time.scene"
  thread atlas "${OPUS}:Add passkey sign-in" \
    "Add passkey sign-in to the web app and the API mock:scene $S/scenes/passkey.scene"
  apart atlas trek/csv "${OPUS}:Add a CSV export" \
    "Add a CSV export to the reports page mock:scene $S/scenes/csv.scene"
  apart atlas trek/form "${ASTRA}:Fix sign-up form" \
    "Make each sign-up field say what's wrong with it mock:scene $S/scenes/signup.scene"
  q $T control wait 2000
  rename
  q $T control models-demo site
  shut "Add passkey"
  echo staged
}

play() {
  # 1. Two threads side by side, and one question in the Inbox.
  cue ship; cue routes; q $T control wait 6000
  q $T open "title:Add a CSV export"
  q $T control key 'secondary-\'; q $T control wait 500
  q $T control type "Fix sign-up"; q $T control wait 500
  q $T control key enter
  calm 1200; take home-split; also home-split
  resize $PAIR; take n-split; resize $SIZE       # each pane 359 wide, with its own header
  shut "Add a CSV"; shut "Fix sign-up"; shut "Add a CSV"   # the first closes its pane
  cue forms; q $T control wait 8000
  q $T control models-demo site

  # 2. Three parts handed out, and the page checked in the Browser.
  cue check
  q $T open "title:Add passkey"; q $T control wait 2500
  q $T open tool:browser
  page
  calm 2500; take home-handed; also home-handed
  resize $TALL; calm; take w-handed; resize $SIZE   # tall enough to start at the request
  q $T control click panel-close
  thin n-handed

  # 3. The question, with a choice picked.
  answer "Cut dashboard" 1
  calm; take home-question; thin n-question
  cue ios; q $T control wait 9000        # a second thread asks, for the Inbox's own picture
  calm; take w-inbox
  # The other question in a small window of its own: the Inbox, the whole thread from its request to the
  # diff it asks about, the card and the box under it. 760 wide is the least at which the sidebar's
  # titles are whole; 842 high is what the thread needs.
  q $T open "title:Port settings"; q $T control wait 800
  resize $ASK; calm; take w-ask
  resize 576x868; calm; take n-ask; resize $SIZE   # thin, and as high as that thread with its card and box
  answer "Port settings" 0 send

  # 4. Answered: the Inbox is clear and the others still work.
  answer "Cut dashboard" 1 send
  q $T control wait 4000
  calm; take home-answered; thin n-answered

  # 5. An agent here starts a thread on the second computer. The rest finishes first, but for one
  # question, which waits in the Inbox.
  for c in csv signup old passkey ios-again; do cue $c; done
  q $T control wait 6000
  machines
}

# The app pairs with itself as the second computer, which lets agents start threads on it
# (Settings, Phone & Machines). Every thread here is that computer's too, so its list starts with
# threads made there, and this computer's projects are folded.
there() { # TITLE PROMPT: a thread on the second computer
  q $T project $D/atlas; q $T control machine-draft
  q $T send "$2" --no-wait; q $T control wait 2500
  q $T control title "$1"
}
machines() {
  q $T control pair-self; q $T control wait 7000
  q $T open settings:phone
  q $T control reveal agent-threads-here
  q $T control click agent-threads-here; q $T control wait 800
  there "${SONNET}:Rebuild search index" "Rebuild the search index mock:scene $S/scenes/index.scene"
  there "${ASTRA}:Check the backup" "Check that last night's backup restores mock:scene $S/scenes/backup.scene"
  thread atlas "${OPUS}:Check search under load" \
    "Check that search holds up under load mock:scene $S/scenes/far.scene"
  sleep ${LOAD_TIME:-95}; cue load   # the load test takes a while
  q $T control wait 6000
  cue mini; q $T control wait 5000
  q $T control click inbox-mark-read; q $T control wait 500
  q $T open "title:Search load test"
  q $T control title "${ASTRA}:Search load test"
  # Both computers are this app, so four things are set as two computers would have them: the
  # thread that was asked for is first in the other's list (the one that asked is in it as well),
  # its "Started by" line names that one and a laptop, and its request ends before the scene's file,
  # which `models-demo` leaves on a thread that starts with such a line. And the thread that waits is
  # kept from the other computer's list (as a hidden import is), or the Inbox would have it twice.
  local load="thread_id = (select id from threads where title = '${ASTRA}:Search load test')"
  sql "update items set data = json_set(data, '\$.detail', '“Check search under load” on MacBook Air') where $load and seq = 0"
  sql "update items set data = json_set(data, '\$.text', substr(data ->> 'text', 1, instr(data ->> 'text', ' mock:') - 1)) where $load and seq = 1"
  sql "update threads set import_hidden = 1 where title like '%Port settings to SwiftUI'"
  sql "update threads set updated_at = (select max(updated_at) + 1 from threads) where title = '${ASTRA}:Search load test'"
  q $T control models-demo site
  q $T control key secondary-w; q $T control wait 400
  shut "Rebuild search"; shut "Check the backup"; shut "Add passkey"
  for fold in $(els "live-fold-[0-9a-f-]+"); do q $T control click $fold; done
  q $T open "title:Check search under load"
  calm 1500; take home-far; thin n-far
  resize $MID; calm; take m-far; resize $SIZE

  # 6. That thread on the second computer itself.
  q $T control click "$(els "live-line-machine:[0-9a-f]+:$(sql "select id from threads where title = 'Search load test'")" | head -1)"
  calm 1500; take home-machines; thin n-machines
  # The same in a window whose thread is about 500 points wide.
  resize $MID; calm; take m-mini; resize $SIZE
}

# at NAME ID x|y|r|b [N]: an edge of an element of a picture, in points (ID is a grep -E pattern; the
# first that matches, or the Nth), so the crops follow the app when its layout moves.
at() {
  local line=$(grep -E "^$2 " $S/$1.els | sed -n "${4:-1}p") x y w h
  [[ $line =~ '@ ([0-9]+),([0-9]+) ([0-9]+)×([0-9]+)' ]] || { echo "FAILED: no $2 in $1" >&2; echo 0; return; }
  x=$match[1] y=$match[2] w=$match[3] h=$match[4]
  case $3 in x) echo $x ;; y) echo $y ;; r) echo $((x + w)) ;; b) echo $((y + h)) ;; esac
}
# piece NAME FROM X Y RIGHT BOTTOM: a lossless crop by its edges.
piece() { crop $1 $2 $3 $4 $(($5 - $3)) $(($6 - $4)); }

web() {
  rm -rf $S/web $S/lit; mkdir -p $S/web $OUT
  local theme png size
  for theme in paper night; do
    ${=PY} $HERE/lights.py $W/site/assets/img/ask/w-b-working-$theme.webp $S/lit $S/home-*-$theme.png $S/w-ask-$theme.png || return 1
  done
  local name
  for png in $S/n-*-paper.png; do   # a thin capture that is not thin would give a phone a cut-off picture
    [[ $png == */n-split-* || $(sips -g pixelWidth $png | awk '/pixelWidth/ { print $2 }') == 1152 ]] || { echo "FAILED: $png is not 576 wide" >&2; return 1; }
  done
  for png in $S/lit/*.png; do
    size=$SIZE name=${png:t:r}
    [[ $name == *-${ALSO%x*}-(paper|night) ]] && size=$ALSO
    [[ $name == w-ask-* ]] && size=$ASK name=window-ask-${name##*-}    # the small window with the question
    cwebp -quiet -q 92 -m 6 -sharp_yuv $png -o $S/web/$name.webp
    cwebp -quiet -q 92 -m 6 -sharp_yuv -resize ${=size/x/ } $png -o $S/web/$name@1x.webp
  done
  # Details, at real size.
  # The Inbox from the small window, where the thread it has open is the one the phone shows under it.
  piece detail-inbox w-ask 0 $(($(at w-ask inbox y) - 8)) $(at w-ask sidebar r) $(($(at w-ask section-projects b) + 28 * 3 + 4))
  piece detail-question home-question $(($(at home-question composer-card x) - 8)) $(($(at home-question question-scroll y) - 55)) \
    $(($(at home-question composer-card r) + 8)) $(($(at home-question q-send b) + 22))
  piece detail-handed home-handed $(at home-handed transcript-scroll x) $(($(at home-handed "subagent#3" y) - 8)) \
    $(at home-handed transcript-scroll r) $(($(at home-handed "subagent#7" b) + 6))
  # The hand-offs, the line about the page and the page itself, down to 14 points under the status line.
  piece detail-browser w-handed $(at w-handed transcript-scroll x) 35 \
    $(($(at w-handed tools-out r) - 8)) $(($(at w-handed working-bar b) + 6))
  # Phones: 359 points wide.
  local l=$(at n-split split-pane-left x) r=$(at n-split split-pane-right x) t=$(at n-split split-pane-left y)
  # Each of the two ends on what its agent found, above its second row of tools.
  piece phone-split-a n-split $l $t $((l + 359)) $(($(at n-split "tool-group#7" y) - 1))
  piece phone-split-b n-split $r $t $((r + 359)) $(($(at n-split "tool-group#7" y 2) - 1))
  chat phone-handed n-handed $(($(at n-handed transcript-scroll y) + 2)) $(($(at n-handed working-bar b) + 4))
  # The question on a phone: what it asks about, the card, and the box its last line points at.
  chat phone-ask n-ask $(($(at n-ask transcript-scroll y) + 2)) $(($(at n-ask composer-card b) + 6))
  chat phone-question n-question $(($(at n-question "answer#7" y) - 2)) $(($(at n-question q-send b) + 30))
  chat phone-answered n-answered $(($(at n-answered "user-msg#8" y) + 2)) $(($(at n-answered "copy-turn#[0-9]+" b) + 10))
  # From its tab, so the thread's name is in the picture: the other computer's thread names it.
  chat phone-far n-far $(($(at n-far transcript-scroll y) - 36)) $(($(at n-far "copy-turn#[0-9]+" b) + 10))
  chat phone-machines-thread n-machines $(($(at n-machines "user-msg#1" y) - 34)) $(($(at n-machines "copy-turn#[0-9]+" b) + 10))
  # The two computers' threads at one width, for the page to set side by side, each down to its answer.
  # The laptop's starts at its tab: the other computer's first line names that thread.
  local x=$(($(at m-far transcript-scroll x) + 2)) r=$(($(at m-far transcript-scroll r) - 2))
  piece pane-laptop m-far $x $(($(at m-far transcript-scroll y) - 36)) $r $(($(at m-far "copy-turn#[0-9]+" b) + 16))
  piece pane-mini m-mini $x $(($(at m-mini transcript-scroll y) + 6)) $r $(($(at m-mini "copy-turn#[0-9]+" b) + 16))
  # The second computer in the sidebar, as wide as the sidebar.
  piece phone-machines home-machines 0 $(($(at home-machines section-projects y) + 2)) \
    $(at home-machines sidebar r) $(($(at home-machines "machine-more-[0-9a-f]+" b) + 8))
  rm -f $OUT/(home|detail|phone|pane|window)-*.webp(N);   # look-* is home_looks.py's
  cp $S/web/*.webp $OUT/
  ls $OUT | wc -l
}
chat() { piece $1 $2 $(at $2 transcript-scroll x) $3 $(at $2 transcript-scroll r) $4; }

all() {
  stage && play && web
  stop_all
}
stop_all() { q $T stop; [[ -f $S/server.pid ]] && kill $(cat $S/server.pid) 2>/dev/null; rm -f $S/server.pid; }

[[ -n ${HOME_LIB:-} ]] && return
case ${1:-} in
  all) all ;;
  stage) stage ;;
  shots) play; echo shot ;;
  web) web ;;
  stop) stop_all ;;
  *) sed -n '2,20p' $0 ;;
esac
