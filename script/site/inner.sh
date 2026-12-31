#!/bin/zsh
# The app pictures on the inner pages (features, guides, compare), in Paper and Night, from the
# isolated test app. home.sh has the parts it shares; its own scenes are in scenes/inner, and
# nothing here calls a model.
#
#   TREK_SITE_SCRATCH=<folder> TREK_SITE_PYTHON=<python with Pillow> script/site/inner.sh all
#
#   inner.sh all            stage, shots, web and stop
#   inner.sh stage          relaunch the test app (clean profile) and start every thread;
#                           KEEP_BUILD=1 takes the app this checkout built last
#   inner.sh shots [STEP…]  take the pictures: $S/NAME-<theme>.png (2x). STEPs, in order: ${STEPS}
#   inner.sh web            cut them into site/assets/img/ask
#   inner.sh stop           quit the test app and the pages' servers
: ${TREK_SITE_SIZE:=1360x850}
HOME_LIB=1
SELF=${0:A:h}   # before home.sh moves to the checkout that runs the app
source $SELF/home.sh
INNER=$SELF/scenes/inner
ASKED=${TREK_SITE_OUT:-${SELF:h:h}/site/assets/img/ask}
API=8765   # the port of the demo's API page
export TREK_ACP_REGISTRY=$S/registry/registry.json
# The app offers Consult only with its tool server beside it, which its test build leaves out. The
# scripted agent never starts that server, so an empty stand-in will do.
export TREK_MCP_BIN=$S/names/trek-mcp
print '#!/bin/sh\nexit 1' > $TREK_MCP_BIN; chmod +x $TREK_MCP_BIN
STEPS=(split browser git inbox subagents pr advice undo request consult place computer details)

# files PROJECT before|after FOLDER: a demo project's files as they are before or after a turn.
files() { cp -R $INNER/files/$1/$2/src $3/; }
# project NAME: its files from before, as the demo repository's last commit.
project() {
  files $1 before $D/$1
  rm -f $D/$1/src/cli.rs $D/$1/src/main.rs
  git -C $D/$1 add -A
  git -C $D/$1 -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm "Add the pages"
}

scene() { # in a freshly started test app
  setup $HOME_SCENES atlas atlas-ios console billing-api storefront
  for f in $INNER/*.scene; do sed "s|@CUE@|$CUE|g; s|@SCENES@|$S/scenes|g" $f > $S/scenes/${f:t}; done
  project atlas; project storefront
  mkdir -p $S/api && cp $INNER/billing-api.html $S/api/index.html
  [[ -f $S/api.pid ]] && kill $(cat $S/api.pid) 2>/dev/null && sleep 1
  (cd $S/api && python3 -m http.server $API --bind 127.0.0.1 >/dev/null 2>&1 & echo $! > $S/api.pid)
  q $T control dress "Claude Code|Sonnet 5.6|Opus 5.6"
  thread billing-api "${ASTRA}:Fix checkout timeout" \
    "Checkout times out for some customers. Find out why and fix it mock:scene $S/scenes/fix.scene"
  q $T control wait idle 40000
  thread atlas-ios "${ASTRA}:Port settings to SwiftUI" \
    "Port the settings screens to SwiftUI, one screen at a time mock:scene $S/scenes/ios.scene"
  thread console "${SONNET}:Cut dashboard load time" \
    "The dashboard takes three seconds to open. Get it under one mock:scene $S/scenes/load-time.scene"
  thread atlas "${OPUS}:Add passkey sign-in" \
    "Add passkey sign-in. Then open http://localhost:$PORT and check it mock:scene $S/scenes/passkey.scene"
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
stage_inner() { python3 -I $INNER/codex_list.py $S/registry && stage; }

# Two threads side by side, each in its own worktree, and one question in the Inbox.
shot_split() {
  cue ship; cue routes; q $T control wait 6000
  q $T open "title:Add a CSV export"
  q $T control key 'secondary-\'; q $T control wait 500
  q $T control type "Fix sign-up"; q $T control wait 500
  q $T control key enter
  q $T control models-demo site
  calm 1200; take g-split
  shut "Add a CSV"; shut "Fix sign-up"; shut "Add a CSV"   # the first closes its pane
}

# An agent that tries its own page in the Browser, beside its thread.
shot_browser() {
  cue forms; q $T control wait 8000
  q $T control models-demo site
  cue check
  q $T open "title:Add passkey"; q $T control wait 4000
  q $T open tool:browser
  page
  calm 2500; take g-browser
  q $T control click panel-close
}

# The Git tool beside a finished thread in its own worktree, with real changes in it. Trek counts a
# turn's changes only on the branch it began on, so the branch has its first name while the turn ends.
shot_git() {
  local at=$(sql "select worktree_path from threads where title = 'Add a CSV export'")
  files atlas after $at
  git -C $at branch -m trek/csv trek/${at:t}
  cue csv
  q $T open "title:Add a CSV export"; q $T control wait 4000
  git -C $at branch -m trek/${at:t} trek/csv
  q $T open tool:git; q $T control wait 1000
  q $T control click git-refresh; q $T control wait 1500
  q $T control click "gf-src/reports/ReportsPage.tsx"; q $T control wait 800
  q $T control click git-message
  q $T control type "Add a CSV export to the reports page"
  calm 1500; take g-git
  q $T control click panel-close
}

# Two threads wait; the open one asks to run a command. In a small window, and its row and card alone.
shot_inbox() {
  shut "Add a CSV"; shut "Add passkey"
  thread billing-api "${OPUS}:Add discounts to orders" \
    "Orders need a discount column. Add it, and fill it in for the old orders mock:permission mock:run cargo run --bin migrate"
  q $T control wait 1500
  q $T control models-demo site
  shut "Fix checkout"
  q $T open "title:Add discounts"
  resize 1000x576; calm 1200; take g-inbox   # the sidebar's list ends between two rows
  # As wide as the page's column, with a sidebar that leaves the card's four buttons one row.
  resize 812x700; q $T control drag sidebar-resize 246; calm 1200; take approval
  q $T control dclick sidebar-resize; resize $SIZE
}

# A thread that sent two sub-agents ahead, a while into their work.
shot_subagents() {
  thread atlas "${ASTRA}:Map routes and errors" \
    "Map the HTTP routes and check how errors are handled mock:scene $S/scenes/scouts.scene"
  q $T control wait 4000
  q $T control models-demo site
  sleep ${SCOUT_TIME:-48}
  resize 1090x760; calm; take subagents; resize $SIZE
  cue scouts
}

# A pull request that is ready to merge, as its card in a thread.
shot_pr() {
  q $T open "title:Add a CSV export"
  q $T control pr-demo ready; q $T control wait 1500
  resize 940x850; calm; take pr; resize $SIZE
}

# Codex's own model list, as codex_list.py gives it, in place of the test app's older one.
codex_list() {
  q $T open settings:agents; q $T control wait 800
  q $T control click add-agent; q $T control wait 1500
  q $T control click registry-add-codex; q $T control wait 3000
  q $T control key escape; q $T control wait 500
  q $T control click enable-codex; q $T control wait 300
}

# Codex's review in a Claude Code thread, and its advice in a narrower one.
shot_advice() {
  files atlas after $D/atlas   # what there is to review
  thread atlas "${OPUS}:Review the CSV export" \
    "Review the uncommitted changes. List bugs and missing tests. mock:scene $S/scenes/review.scene"
  thread billing-api "${OPUS}:Check the invoice query" \
    "Ask Codex to check the invoice query before editing. mock:scene $S/scenes/invoices.scene"
  sleep ${ADVICE_TIME:-20}; cue reviewer; cue invoices
  q $T control wait 4000
  q $T control models-demo site
  q $T open "title:Review the CSV"; resize 942x850; calm; take g-advice
  q $T open "title:Check the invoice"; resize 760x850; calm; take advice
  resize $SIZE
}

# A turn that changed three files, the question before it's undone, and the same files in the Editor.
shot_undo() {
  thread storefront "${OPUS}:Move login to sessions" \
    "Move login over to the session code mock:scene $S/scenes/login.scene"
  files storefront after $D/storefront; rm $D/storefront/src/auth/legacy-login.ts
  sleep ${LOGIN_TIME:-20}; cue login; q $T control wait 4000
  q $T control models-demo site
  q $T open "title:Move login"; q $T control wait 1500
  resize 942x1000; calm
  local undo=$(els "undo-turn#[0-9]+")
  q $T control hover $undo; q $T control wait 900; take g-undo-button
  q $T control click $undo; q $T control wait 900; take g-undo
  q $T control key escape; q $T control wait 400
  q $T control click mode-editor; q $T control wait 800
  q $T control click ide-view-scm; q $T control wait 1500
  q $T control click toggle-ai
  q $T control click "scm-file-changes-src/auth/login.ts"; q $T control wait 1000
  resize 829x600
  # The row's buttons are there while the pointer is on it, so both moves go in one batch.
  raw 'hover scm-file-changes-src/auth/login.ts' 'wait 200' 'hover scm-discard-changes-src/auth/login.ts' 'wait 900'
  take g-discard
  q $T control click mode-agents; resize $SIZE
}

# A request to run a command, and the same thread once it's allowed.
shot_request() {
  thread billing-api "${OPUS}:Add an email to users" \
    "Users need an email column mock:permission mock:run ./migrate"
  q $T control wait 1500; q $T control models-demo site
  q $T open "title:Add an email"
  resize 686x760; calm 1200; take request
  sleep ${REQUEST_TIME:-10}
  q $T control click allow; q $T control wait 5000; calm; take completed
  resize $SIZE
}

# The Consult menu with a Codex model chosen, and a message that waits to go with it. From here on
# drafts run on agents the test app can't start, so no step after this one sends anything.
shot_consult() {
  thread atlas "${OPUS}:Find the reports page" "Where is the reports page? mock:scene $S/scenes/where.scene"
  q $T control wait 3000; q $T control models-demo site
  codex_list
  q $T open "title:Find the reports"
  resize 942x850
  q $T control click consult-pill; q $T control wait 400
  q $T control click "consult-rail-acp:codex"; q $T control wait 300
  q $T control click "consult-add-acp:codex-m0"; q $T control wait 300
  q $T control click "consult-then#1"; q $T control hover "consult-menu-body"; q $T control wait 600
  take g-consult
  q $T control key escape
  draft billing-api "Ask Codex to check the invoice query before editing."
  resize 760x700; q $T control hover title-text; q $T control wait 700; take consult
  q $T control click consult-pill; q $T control wait 300; q $T control click consult-clear; q $T control key escape
  resize $SIZE
}
# draft PROJECT TEXT: a new thread's message box on Claude Code's Opus 5.6, with the text typed.
draft() {
  q $T project $D/$1; q $T control wait 500
  [[ -n $(els setup-card-dismiss) ]] && q $T control click setup-card-dismiss
  q $T control click model-pill; q $T control wait 300
  q $T control click mm-model; q $T control wait 300
  q $T control click rail-claude-code; q $T control wait 300
  q $T control click m-claude-code-claude-opus-5-6; q $T control wait 300
  q $T control key escape
  q $T control click composer-text; q $T control key secondary-a
  q $T control type "$2"; q $T control wait 300
}
# A new thread, and the menu that says where it runs: first the project folder, then a worktree.
shot_place() {
  resize 942x850
  draft billing-api "Fix the login redirect"
  q $T control click env-place; q $T control hover title-text; q $T control wait 600; take g-place
  q $T control key escape
  q $T control click composer-text; q $T control key secondary-a; q $T control type "Check invoice totals"
  q $T control click env-place; q $T control hover title-text; q $T control wait 600; take local
  q $T control key "down down down enter"; q $T control wait 500
  q $T control click env-place; q $T control hover title-text; q $T control wait 600; take branch
  q $T control key escape; resize $SIZE
}
# Settings' computer use, off and then on. The switch is this test profile's own.
shot_computer() {
  resize $SIZE; q $T control click open-settings; q $T control wait 500; q $T control click Tools
  resize 640x560; q $T control hover title-text; q $T control wait 500; take off
  q $T control click computer-use; q $T control click setting-row-Accessibility   # off its focus ring
  q $T control hover title-text; q $T control wait 600; take on
  q $T control click computer-use; q $T control click settings-back; resize $SIZE
}
# The Browser on a demo page about an API: as it opens, with the element picker on, and after its
# button was pressed.
shot_details() {
  q $T project $D/billing-api; q $T open tool:browser; q $T control wait 800
  q $T control browser go http://127.0.0.1:$API/; q $T control wait 1500
  q $T control hover title-text; q $T control wait 500; take browse
  q $T control click browser-pick; q $T control hover title-text; q $T control wait 700; take pick
  q $T control click browser-pick; q $T control wait 400
  q $T control browser eval "document.querySelector('button').click()"
  q $T control hover title-text; q $T control wait 700; take response
}

# small NAME FROM X Y RIGHT BOTTOM: a lossless crop at 2x and, for a plain screen, at 1x.
small() {
  piece $@
  local theme
  for theme in paper night; do
    cwebp -quiet -lossless -crop $(($3 * 2)) $(($4 * 2)) $((($5 - $3) * 2)) $((($6 - $4) * 2)) \
      -resize $(($5 - $3)) $(($6 - $4)) $S/$2-$theme.png -o $S/web/$1-$theme@1x.webp
  done
}
# column NAME FROM Y BOTTOM: 640 points across the thread's column, in a window 942 wide.
column() { local x=$(($(at $2 composer-card x) - 11)); small $1 $2 $x $3 $((x + 640)) $4; }

web_inner() {
  rm -rf $S/web $S/lit; mkdir -p $S/web $ASKED
  local theme png size name x y menu
  for theme in paper night; do
    ${=PY} $HERE/lights.py $INNER/lights-$theme.png $S/lit $S/g-{split,browser,git,inbox}-$theme.png || return 1
  done
  for png in $S/lit/*.png; do
    name=${png:t:r} size=$SIZE; [[ $name == g-inbox-* ]] && size=1000x576
    cwebp -quiet -q 92 -m 6 -sharp_yuv $png -o $S/web/$name.webp
    cwebp -quiet -q 92 -m 6 -sharp_yuv -resize ${=size/x/ } $png -o $S/web/$name@1x.webp
  done
  for theme in paper night; do   # the compare pages show the same window
    cp $S/web/g-split-$theme.webp $S/web/w-a-split-$theme.webp
    cp $S/web/g-split-$theme@1x.webp $S/web/w-a-split-$theme@1x.webp
  done
  # On a phone, the panel at the right alone.
  x=$(at g-git tools-out x)
  small g-git-narrow g-git $((x + 1)) 36 $((x + 432)) 842
  small g-browser-narrow g-browser $((x + 1)) 36 $((x + 432)) 558

  small approval approval 0 $(($(at approval inbox y) - 12)) 802 $(($(at approval section-projects b) + 27))
  small subagents subagents 273 76 1082 $(($(at subagents working-bar b) + 12))
  small pr pr $(($(at pr "pr-card#[0-9]+" x) - 9)) $(($(at pr "pr-card#[0-9]+" y) - 9)) \
    $(($(at pr "pr-card#[0-9]+" r) + 9)) $(($(at pr "pr-card#[0-9]+" b) + 9))
  column g-advice g-advice $(($(at g-advice "user-msg#0" y) - 5)) $(($(at g-advice "copy-turn#[0-9]+" b) + 14))
  y=$(($(at g-consult consult-menu-body y) - 16)) menu=$(at g-consult consult-menu-body x)
  column g-consult g-consult $y $(($(at g-consult composer-card b) + 8))
  small g-consult-narrow g-consult $((menu - 5)) $y $((menu + 338)) $(($(at g-consult composer-card b) + 8))
  x=$(at g-place env-place x) y=$(at g-place env-place y)
  column g-place g-place $(($(at g-place composer-card y) - 10)) $((y + 134))
  small g-place-narrow g-place $((x - 110)) $((y - 5)) $((x + 262)) $((y + 134))
  small worktree g-place $((x - 8)) $((y - 5)) $((x + 262)) $((y + 126))
  local turn="undo-turn#[0-9]+"
  column g-undo-button g-undo-button $(($(at g-undo-button "turn-changes#[0-9]+" y) - 10)) $(($(at g-undo-button $turn b) + 14))
  x=$(at g-undo confirm-card x)
  column g-undo g-undo $(($(at g-undo $turn y) - 9)) $(($(at g-undo confirm-card b) + 18))
  small g-undo-narrow g-undo $((x - 4)) $(($(at g-undo confirm-card y) - 4)) $((x + 344)) $(($(at g-undo confirm-card b) + 4))
  small g-undo-button-narrow g-undo-button $(($(at g-undo-button composer-card x) - 11)) $(($(at g-undo-button "turn-changes#[0-9]+" y) - 10)) \
    $(($(at g-undo-button composer-card x) + 349)) $(($(at g-undo-button $turn b) + 14))
  small g-discard g-discard 0 36 829 322
  small g-discard-narrow g-discard 0 36 260 286

  # What the features' pages step through: each set has one size, and tour.py's DETAILS its controls.
  piece detail-consult consult 283 $(($(at consult composer-card y) - 12)) 742 $(($(at consult composer-status b) + 10))
  piece detail-advice advice 283 $(($(at advice "user-msg#0" y) - 5)) 742 $(($(at advice "copy-turn#[0-9]+" b) + 14))
  for name in local branch; do piece detail-$name $name 283 368 807 610; done
  for name in request completed; do piece detail-$name $name 242 173 667 407; done
  for name in off on; do piece detail-$name $name 241 190 601 430; done
  for name in browse pick response; do piece detail-$name $name 922 79 1351 449; done
  [[ -n ${INNER_LOOK:-} ]] && return   # cut only
  cp $S/web/*.webp $ASKED/
}

shots() { local step; for step in ${@:-$STEPS}; do shot_$step; echo "$step taken"; done; }
stop_inner() { stop_all; [[ -f $S/api.pid ]] && kill $(cat $S/api.pid) 2>/dev/null; rm -f $S/api.pid; }

[[ -n ${INNER_LIB:-} ]] && return
case ${1:-} in
  all) stage_inner && shots && web_inner; stop_inner ;;
  stage) stage_inner ;;
  shots) shift; shots $@ ;;
  web) web_inner ;;
  stop) stop_inner ;;
  *) sed -n '2,15p' $0 ;;
esac
