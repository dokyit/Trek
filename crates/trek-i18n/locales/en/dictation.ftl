## Dictation, wherever Trek runs

dictation-microphone-refused = Trek needs microphone access to dictate.
dictation-speech-refused = Trek needs speech recognition to dictate.
dictation-progress = { $done } of { $total } MB
dictation-model = Whisper base (multilingual)
dictation-model-downloading = The speech model is downloading. Try again once it's done.
dictation-model-not-deleted = Couldn't delete the speech model: { $error }

## On a Mac

dictation-unbundled = Dictation needs a bundled Trek build.
dictation-no-recognizer = Speech recognition isn't available on this Mac.
dictation-no-setup = Couldn't set up recording.
dictation-no-start = Couldn't start recording.
dictation-recognizer-silent = The recognizer didn't answer.
dictation-recognizer-stopped = The recognizer stopped.

## On Windows, and the on-device engine's: why it couldn't start, or stopped

# The paths are pages of Windows' Settings, named as Windows names them in this language.
dictation-online-off = Dictation uses Windows' online speech recognition, which is off. Turn it on in Settings › Privacy & security › Speech.
dictation-online-managed = Your organization has turned off online speech recognition, which dictation uses.
dictation-microphone-off = Windows isn't letting Trek use the microphone. Turn on microphone access for desktop apps in Settings › Privacy & security › Microphone.
dictation-no-microphone = There's no microphone to listen with. Connect one, or choose one in Settings › System › Sound.
dictation-microphone-busy = Another app has the microphone to itself. Close it, then try again.
dictation-microphone-muted = The microphone is muted in Windows. Unmute it (its key, or Settings › System › Sound › Input), then try again.
dictation-offline = Windows' online speech recognition couldn't be reached. Check the internet connection, then try again.
dictation-language-unnamed = Windows can't dictate in its speech language. Choose another in Settings › Time & language › Speech.
dictation-language = Windows can't dictate in { $language }. Choose another speech language in Settings › Time & language › Speech.
dictation-unavailable = Windows speech recognition isn't available on this PC. Press Win+H to dictate.
dictation-no-answer = Windows speech recognition didn't answer. Try again in a moment.
dictation-unclear = The sound from the microphone was too poor for Windows to make out.
dictation-ended-unexplained = Windows speech recognition stopped without saying why.
dictation-code = Windows speech recognition failed (error { $code }).
dictation-model-offline = Dictation runs on this PC, but its speech model ({ $size }) has to be downloaded first, and Trek couldn't reach the internet. Connect, then try again.
dictation-model-stopped = The speech model's download stopped ({ $why }). Try again: it carries on from where it stopped.
dictation-model-corrupt = The speech model didn't download correctly, so it was deleted. Try again to download it afresh.
dictation-no-room = There isn't room on this PC for dictation's speech model ({ $size }). Free up some space, then try again.
dictation-model-unusable = Trek couldn't load its speech model, so it was deleted. Try again to download it afresh.
dictation-no-folder = Dictation has nowhere to keep its speech model.
dictation-not-transcribed = Dictation couldn't turn the recording into text ({ $why }).
dictation-unmade = Trek heard you but couldn't make out the words. Try again.
dictation-cant-run = This PC's processor can't run Trek's dictation, which needs AVX2. Press Win+H to dictate with Windows' voice typing instead.
dictation-not-agreed = Dictation needs its speech model ({ $size }) first. Click the mic in the message box to download it.
dictation-no-sound = The sound service isn't answering. Try again in a moment.

## Why the speech model's download stopped

# In dictation-model-stopped's brackets: a few words, no capital.
dictation-model-status = the server answered { $status }
dictation-model-dropped = the connection dropped
dictation-model-not-saved = it couldn't be saved: { $error }
dictation-model-not-yet = it hasn't been downloaded yet

## On Linux

dictation-linux-microphone-off = The sound server isn't letting Trek use the microphone. Allow it in your desktop's privacy or sound settings, then try again.
dictation-linux-no-microphone = There's no microphone to listen with. Connect one, or choose one in your desktop's sound settings.
dictation-linux-microphone-muted = The microphone is muted. Unmute it (its key, or your desktop's sound settings), then try again.
dictation-linux-no-sound = Trek records through PipeWire or PulseAudio, and neither is answering. On PipeWire, install pipewire-pulse, then try again.
dictation-linux-model-offline = Dictation runs on this computer, but its speech model ({ $size }) has to be downloaded first, and Trek couldn't reach the internet. Connect, then try again.
dictation-linux-no-room = There isn't room on this computer for dictation's speech model ({ $size }). Free up some space, then try again.
dictation-linux-cant-run = This computer's processor can't run Trek's dictation, which needs AVX2.
dictation-linux-code = The microphone couldn't be recorded (sound server error { $code }).
dictation-linux-no-answer = The microphone didn't answer. Try again in a moment.
dictation-linux-none = Trek can't dictate on this computer
