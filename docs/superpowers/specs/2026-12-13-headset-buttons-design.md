# Headset buttons: hear and answer agents from Bluetooth earbuds

## Why

Philip wears CMF Buds 2 at the computer and wants to hear a finished agent and answer it with a tap
on the buds, without reaching for the keyboard, the mouse or the terminal. The buds also control his
music, and that has to keep working.

Out of scope: Windows and macOS, the roll call, cancelling a recording from the buds, and playing
answers without being asked.

## What was measured

On the buds, on Linux, with nothing playing (2026-12-13):

* A double tap arrives as `KEY_PLAYCD`, a triple tap as `KEY_PREVIOUSSONG`, on an input device named
  `CMF Buds 2 (AVRCP)`. The test showed no other button.
* No button arrived while the microphone recorded. The recording has two bursts spaced like the two
  earlier taps, so the buds most likely keep taps to themselves then.
* The first sound came 1.5 seconds into the recording. Pauses are mostly digital silence.
* The device is readable by root and the `input` group only.

## What it does

| Gesture | When | Does |
| --- | --- | --- |
| Double tap | an answer is playing | stops it |
| Double tap | music is playing | pauses it |
| Double tap | no music, and an answer is waiting | plays it, the oldest first |
| Triple tap | an answer is playing, or ended less than a minute ago | starts a reply to it |
| Either | any other time | goes to the music |

* An answer stopped by a double tap has ended too, so it can be answered for a minute.
* **Sending.** A reply started from the headset is sent after 2.5 seconds of silence. With nothing
  said within 6 seconds of the animal's call, it is dropped, and the animal shows the microphone
  crossed out, with the error sound, as for any reply that did not go.
* **The call.** The animal calls once the microphone is live: at the first sound in the recording
  that is not digital silence, and after 2 seconds at the latest. This goes for every way to start
  talking, as the shortcut and the controller lose the first word on a Bluetooth microphone too.
* **The setting.** `headset`, off by default, on the settings card with read aloud and walkie talkie,
  on Linux only. Playing needs `read_aloud` and replying needs `walkie`; with one of them off, its
  gesture goes to the music.

Accepted catches: a long pause for thought sends early, and after pausing music, a double tap plays
the waiting answers before it resumes the music.

## Approaches

1. **Read the headset directly (picked).** agentimals opens the headset's input device and takes it
   for itself (`EVIOCGRAB`) only while a gesture has a use. It never sees the keyboard's media keys.
   It costs one udev rule, installed once with `sudo`.
2. **Act as a media player (MPRIS).** No rule, but the desktop decides whether agentimals or the
   music gets a tap, and the keyboard's play key would trigger it too.
3. **A desktop shortcut on the play key.** No code, but the music loses the key completely.

## How it works

* **Finding it.** BlueZ names these devices `<headset> (AVRCP)`. Only those are opened, found in
  `/proc/bus/input/devices` every few seconds, as the controllers are.
* **Taking it.** The overlay says which gestures have a use now: an answer waits or plays, can still
  be answered, or a reply is being recorded. With none, the device is let go, and the desktop gets
  the buttons as it does today.
* **Passing on.** Taking the device takes all its buttons. One that turns out to be for the music is
  handed to the player over D-Bus (MPRIS, through `busctl`): play/pause, previous or next. It goes to
  the player that is playing, else the one last paused this way, else the first paused one.
* **Music playing** is looked up the same way when a button is pressed, off the overlay's thread, so
  nothing polls. A video in a browser counts as music.
* **The rule**, in the guide, as `/etc/udev/rules.d/70-agentimals-headset.rules`. It lets whoever
  sits at the machine read headset buttons, and nothing else:

  ```
  ACTION!="remove", SUBSYSTEM=="input", KERNEL=="event*", ATTRS{name}=="* (AVRCP)", TAG+="uaccess"
  ```

  Without it, the settings row is dimmed and says the rule is missing, like a missing walkie hook.

## Calls made while writing this up

* An answer playing over music: a double tap stops the answer, not the music.
* Music playing and no answer playing: a triple tap is previous track, even within the minute.
* Play, pause, play/pause and stop all count as a double tap, as headsets differ in which they send.
* If a headset does send taps while it records, either gesture sends the reply.
* Without `busctl`, no music is ever seen, so a tap goes to a waiting answer, and buttons meant for
  the music are lost while the device is taken.
* A session that cannot take a reply any more is handled as `agentimals talk` does today.

## To check on the buds

* Taking and letting go of the device, with music before and after.
* Which button a double tap sends while an answer plays; pause is expected.
* How loud speech is next to background noise, to set what counts as silence.

## Left to the builder

How the overlay and the reading thread share what has a use, the silence threshold, and the wording
of the settings row. Tests cover which way a button goes, when the gestures have a use, and the
silence detection, on made up samples.
