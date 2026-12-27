#!/bin/sh
# A microphone for a Linux session that has none (CI, a container), with somebody talking into it:
# a PulseAudio server of its own whose default source hears whatever is played to its one speaker,
# and a sentence from espeak-ng played there again and again. Dictation can then be checked from
# the microphone to the composer's text.
#
#   script/linux/virtual-mic.sh "<sentence>" >> "$GITHUB_ENV"
#
# Prints PULSE_SERVER, which points Trek (and pactl) at it: a sound server the session already has
# is left alone. It runs until the session ends, or `kill $(cat <folder>/pid)`.
set -eu

[ $# -eq 1 ] || { echo "usage: $0 \"<sentence>\"" >&2; exit 2; }
dir="${XDG_RUNTIME_DIR:-/tmp}/trek-virtual-mic"
mkdir -p "$dir" && chmod 700 "$dir"
export PULSE_SERVER="unix:$dir/native"

# A source of its own over the speaker's monitor: a monitor isn't a microphone, and Trek says so.
pulseaudio -n --daemonize=no --exit-idle-time=-1 --use-pid-file=no \
  --load="module-native-protocol-unix socket=$dir/native auth-anonymous=1" \
  --load="module-null-sink sink_name=speaker" \
  --load="module-remap-source master=speaker.monitor source_name=microphone" \
  </dev/null >"$dir/pulseaudio.log" 2>&1 &
echo $! >"$dir/pid"

i=0
until pactl set-default-source microphone >/dev/null 2>&1; do
  i=$((i + 1))
  [ $i -lt 100 ] || { cat "$dir/pulseaudio.log" >&2; exit 1; }
  sleep 0.1
done

espeak-ng -v en-us -s 150 -w "$dir/sentence.wav" "$1"
# Until the server goes.
nohup sh -c 'while paplay --device=speaker "$0"; do sleep 1.5; done' "$dir/sentence.wav" \
  </dev/null >"$dir/talk.log" 2>&1 &

echo "PULSE_SERVER=$PULSE_SERVER"
