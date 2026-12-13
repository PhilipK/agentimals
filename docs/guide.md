# agentimals guide

The details behind the [README](../README.md), which has the pictures and the install commands.

* [Meet the agentimals](#meet-the-agentimals)
* [Layout and size](#layout-and-size)
* [The panel](#the-panel)
* [Messages](#messages)
* [Usage limits](#usage-limits)
* [Sounds](#sounds)
* [Read aloud](#read-aloud)
* [Walkie talkie](#walkie-talkie)
* [Auto hide](#auto-hide)
* [Quiet sessions](#quiet-sessions)
* [Settings](#settings)
* [Config](#config)
* [Commands](#commands)
* [Platforms](#platforms)
* [Safety](#safety)
* [Copilot CLI](#copilot-cli)
* [How it works](#how-it-works)
* [Upgrading from agentdot](#upgrading-from-agentdot)
* [Screenshots](#screenshots)

## Meet the agentimals

How far an animal is out of its hole tells a session's status. Its coat never changes color, so
you always know whose it is.

| Agentimal | Meaning |
| --- | --- |
| peeking over the rim, eyes reading, a sign beside it with what it does | working |
| standing up, hops and smiles, a white tick beside it until you look | turn finished, your move |
| all the way out, waving a sign with an exclamation mark, in an orange light; project name shown | permission prompt or question |
| feet in the air beside a red cross, in a red light; project name shown | turn failed (API error) |
| top of the head, at night | stopped by the usage limit |
| top of the head | idle / interrupted |
| squeezing with eyes tight shut, then a burp | compacting context (`/compact` or automatic) |
| small heads in front of the hole | running subagents, up to three |
| rim turning from grass to mint, left to right | tasks of its list done so far |
| two in one wide hole with a yellow rim | both edit the same checkout, see [below](#the-same-checkout) |
| dim and low, staring at the wall, `quiet 12m` in the panel | working, but nothing happened for a while (possibly stuck) |

While one asks or has failed, the sky and the others step back into the shade, finished ones aside,
and the pill's border pulses. Look at it and the light goes off; the sign stays up until it is
answered.

When something happens to one, the others look at it. New sessions dig themselves up; ended ones hop
and go underground, dismissed ones sink out of sight. In the panel agentimals stand at the head of
their row, larger, and follow the pointer with their eyes.

### The same checkout

Two sessions in the middle of a turn that both edited files in the same checkout (their subagents
included) can overwrite each other's work. Next to each other they share one wide hole; further
apart, and in a column or the panel, each has a hole of its own with the same yellow rim. Their
rows in the panel name each other, in every style. Sessions in worktrees of their own do not count,
nor do edits made by shell commands, which agentimals cannot see.

### An animal per repository

A repository gets an animal the first time a session runs there and keeps it, worktrees included.
Outside git the folder counts. It is fixed when the session starts, so a later `cd` changes nothing.
With more than thirteen repositories some share. Each session also has one of 12 looks (plain, or an
accessory such as a scarf, a top hat or a balloon), which it keeps, and
the only one of its kind when it starts stays plain.
Turn Accessories off in the settings, or set `accessories` to `false`, and nobody wears any.

To pick animals yourself, click one in the field guide of the [settings](#settings) window and then
a repository, or name repositories in the [config](#config) by folder, by the name in their origin
URL, or by full path (the rest keep choosing on their own):

```json
"repo_critters": { "agentimals": "owl", "webapp": "cat" }
```

The names of the creatures of earlier versions work too; each has an animal that stands in for it.

### Styles

Pick one under Style in the [settings](#settings), or set `style`:

* **`burrow`** (default): animals in their holes under a sky that shows your plan usage.
* **`tiles`**: their faces on colored squares, with a tick, an exclamation mark or a cross. The
  macOS menu bar uses these for a burrow.

The `classic` style of versions up to 0.9 is gone; with it set you get the burrow.

### Belly and mood

* **Belly:** cheeks fill as the session's context window does, and
  empty with a burp when the context is compacted. The number comes from the status line, so Copilot
  sessions stay slim.
* **Mood:** cheerful, content or grumpy, shown in the mouth and, after a turn, the eyes. Finished
  turns, finished task lists and quick answers cheer an agentimal up; failed turns and auto mode
  denials do the opposite. It drifts back to content within a couple of hours, slow answers cost
  nothing, and running into the usage limit is not held against anyone.

Animals and the moods of the last 200 sessions are kept in `critters.json` next to the
config, so a resumed session gets its mood back.

### In the status line

With `status_face` set to `true` in the [config](#config), your status line starts with the
session's animal as text, such as `=o.o=` for a cat at work.

### Plain dots

Rather not have faces at work? Turn off Agentimals in the [settings](#settings) window, or set
`critters` to `false` in the [config](#config), for a smaller pill of plain dots, colored by status: purple working, teal done,
orange asking, red failed, gray idle.

## Layout and size

* **Vertical:** the pill runs down the screen as a column instead of a row, project name and
  countdown reading downwards. Pick it under Layout in the [settings](#settings), or set `layout`
  to `vertical` (default `horizontal`).
* **Large:** the pill is drawn at twice its size, with [more to see](#large), agentimals in the panel grow to match, or both; the
  panel's text stays as it is. Pick Pill, Panel or Both under Large in the settings, or set `large` to
  `"pill"`, `"panel"` or `true`. With Panel the pill stays small and the animals are large once you
  hover it.

Layout and size go together, and work with plain dots too. The macOS menu bar keeps its row and size.

### Large

Animals drawn large, in the pill or in the panel, have more to them:

* **At work** they hold the thing they work with instead of putting up a sign: a book, a pad and
  pencil, a magnifying glass, a laptop, a globe, a checklist, a cup of tea while their young work, or a
  wand for any other tool. Thinking and compacting still show beside them.
* **Asleep** they rest their chin on their paws. **Failed** they hang over the rim, dizzy and with a
  plaster, in the same red light beside the same cross.
* **Stuck** ones have a snail creep past their hole. It is past after 40 minutes.
* **Cheeks** get rosy as the [mood](#belly-and-mood) rises, ears twitch, droop and fold, and the sun
  lights the side of them it is on.
* **Young** look like their parent, and show the acorn they found when they are done.
* **Goodbye:** a session that ends waves before it goes underground.

The large pill in burrow style also has clouds, hills and grass, hearts and Zzz over the animals, and a
**garden**: every finished turn plants a flower, a finished task list a sunflower, and a session that
ends leaves a tulip in the color of its animal. After six hours with nothing new the grass is bare
again. Turn it off with Garden in the settings, or set `garden` to `false`. The flowers are kept in
`critters.json`.

## The panel

Rest the pointer on the pill for a moment to expand it. Click an animal in the pill before then to
jump to its terminal straight away; the panel then stays shut until the pointer leaves. The sessions come in the same order as in the pill, and whoever needs
you has a tinted row. A question or failure shows in full
with the command it is about, and an idle session takes a single line. Each row has the project and time in that state, the session's title (the one in its
terminal tab), and after the branch its current tool or last answer. Left click a row to jump to its terminal window; right click to dismiss it until its
status changes. The panel opens over the pill: until you move the pointer, a click still goes to the
animal it was on, whose row is lit. When the rows do not all fit on the screen, those looked at, then
those at work and then finished ones fold to a single line, the oldest first. The cog at the bottom right opens the [settings](#settings) window.

If you know your animals by heart and only ever click through to their terminals, turn off "Open on
hover" in the [settings](#settings), or set `panel_on_hover` to `false`. Resting the pointer on the
pill then opens nothing; a cog shows at its end instead (in the middle when no sessions run) for
the settings, and `agentimals toggle` still opens the panel. The macOS menu bar always opens it on
hover, as it has no other way to it.

With `messages` on (off by default, "Message bubble" in the [settings](#settings)), you
can also write to a session, see [messages](#messages).

Drag the pill (or the open panel) to put the agentimals anywhere on screen. The panel shuts while you
drag and the spot is remembered. The pill sticks to the screen corner nearest to where you drop
it, so it grows and opens towards the middle of the screen. Picking a corner in the settings
puts it back into that corner.

In a git repository each row also names the branch, or the short commit when detached. A session
started in the main checkout whose agent works in another worktree of that repository (edits files
there, `cd`s into it or makes it in Bash) shows the worktree's branch, also after the worktree is
merged and removed, until the agent works elsewhere. Turn the branch off with "Git branch" in
the settings, or `show_branch`.

Subagents show up too: in the pill, up to three young in front of a hole (with plain dots, dots in orbit). In the panel each
session lists its subagents (up to four, then "+N more") with their type or task,
current tool and run time. Finished ones linger for 20 s.

A session with a task list (Claude's TaskCreate/TaskUpdate tools, or TodoWrite) gets a line
with a progress pie, `2/5`, and the task in progress, or the next one up. The list stays across
turns until every task is done. When auto mode's classifier refuses a call, a red line names it
and the verdict (`Denied 2× · Bash · terraform apply · Production Deploy`); Claude carries on
without it, so the session keeps its status and only gets the badge. Denials clear with the next
prompt, or when you click the finished session (or jump to it). Compacting has its own pose
and returns to the previous state afterwards, without a sound.

## Messages

Off by default. Turn on "Message bubble" in the [settings](#settings), or set `messages`
to `true` in the [config](#config). While off, there is no bubble and hooks never hold a turn open.

A hovered row of a Claude Code session that is working (or waiting at a prompt in the middle of a
turn) then shows a speech bubble next to its time. Click it, write a line, press Enter (Esc cancels,
Ctrl+V pastes). The message waits in the overlay until the session's turn ends; then its Stop hook
hands it over and Claude carries on with it, as if you had sent it right after the turn.

Nothing is ever typed into a window, so a message cannot land in the wrong tab, shell, editor or
chat, and cannot answer a permission prompt. That has limits:

- **Claude Code only.** Copilot rows have no bubble.
- **Only while it works.** A session already waiting for you has no turn left to end, so it has no
  bubble either; write to it where it runs.
- **Only from the box.** The daemon hands each box it opens a one time key, and takes a message
  only with that key. Other users on the machine are kept out altogether. Programs that run as you
  are not: one that sets out to can stop the daemon and answer in its place, just as it could edit
  your Claude Code settings. Leave messages off if you run agents you would not trust with that.

A message whose turn is interrupted or fails is dropped, and the pill says "message not sent".
Waiting messages are kept in memory only: restarting the overlay or turning messages off drops them.

## Usage limits

In a burrow the sky shows your 5 hour ("session") plan usage as one day: the sun crosses the pill
from left to right, and the light goes from morning to dusk. Once the window resets it is morning
again. From 20 minutes in, a white ring marks how much of the 5 hours has gone by: with the sun ahead
of it you use your plan faster than it lasts. The ring steps aside while someone calls. With the other styles and plain dots the pill's border traces it: it starts at the top center
and runs clockwise, a full lap at 100%, gray and from 95% red. While a session waits on a question
or has failed, the pulsing border in its color takes its place. The panel lists usage too: `63%`
with a bar (teal below 50%, yellow from 50%, peach from 80%, red from 95%), time until the window
resets (`lasts 29m of 2h14` when at the pace so far it runs out first), and weekly usage.

When a turn is refused because a limit was reached, night falls and the pill shows a clock and a ticking
countdown to when you can resume (`1:23:45`), the session's row says `Usage limit · resumes in
…`, and the panel shows the limit in red. The pill stays visible while the countdown runs, even
in auto hide mode. When the limit lifts it flashes "limit reset" (with the done sound if
`sound_done` is on).

Claude Code only hands usage to status line commands, not to hooks, so `agentimals install` puts
`agentimals statusline` in front of your status line: it forwards `rate_limits` and the session's context use to the daemon and
then runs your original command (kept in `~/.config/agentimals/statusline.json`) with the same
input, so the status line looks the same. Without a status line of your own it prints nothing.
`agentimals uninstall` restores the original. Usage needs a Claude subscription (API key sessions
have no `rate_limits`) and updates whenever a session with a new answer redraws its status line. The ring and
panel line can be turned off with `show_session_limit`; the countdown always shows. Set
`session_limit_levels` to `false` to keep the sky, the ring and the bar (`usage`) one steady color
instead of changing with the level.

## Sounds

A short sound plays when a session needs you (permission prompt, question or failed turn,
`sound_needs_input`, on by default) and when a turn finishes (`sound_done`, off by default).
Set either to `false` in the config to drop it; `volume` sets the loudness.

With agentimals on, each animal calls in its own voice, so you can hear which repository it is. The melody says what happened, the same for every
agentimal: a finished turn falls and settles, a
question or permission prompt rises twice, a failed turn is three low thuds. Accessories make no
difference. If two repositories sound too much alike, give one another agentimal with
`repo_critters`. `critter_sounds: false` plays the system's sounds instead, as with agentimals off.

`agentimals mute` silences all sounds at runtime and flashes "sound off"; run it again for
"sound on" plus a sample sound. Muting survives daemon restarts (kept in `agentimals-mute.json`
next to the socket/state file) and leaves the config flags as they are.

## Read aloud

Off by default. With Read aloud on (in the [settings](#settings), or `read_aloud` in the config),
the answer that ends each turn is read by a text to speech server as it lands, but nothing plays
until you ask: an animal with an answer you have not heard shows sound waves beside its head. Click
it to jump to its terminal and hear the answer. A hovered panel row of a finished session has a
speaker button where working rows have the message bubble: it plays the answer again, or stops it
while it plays. `agentimals listen`, for a global shortcut, stops the answer playing, else plays the
first one you have not heard, else the last one again. One answer plays at a time, and a new prompt
(or the session ending) throws its answer away.

Better still, the agent writes a version to be heard: during its turn it runs
`agentimals say "..."` (or pipes the text in), and that is read when the turn ends, in place of its
answer. The terminal shows the answer as usual. It is made into audio as soon as `say` runs, so
it is usually ready the moment the turn ends. `say` finds its session by `CLAUDE_CODE_SESSION_ID`,
which Claude Code gives the commands it runs, so it works from Claude Code only; a new prompt
forgets what the last turn asked to say. To have Claude do it every turn, tell it so in a
`UserPromptSubmit` hook or in `CLAUDE.md`, for example: "As the last thing of each turn, run
`agentimals say` with your answer written to be heard: plain sentences, no code, paths or tables,
the conclusion first, at most about 80 words." Allow `Bash(agentimals say:*)` so it does not ask.

Without that, what is read is the answer made fit to be heard: code blocks and tables become "There is code on
screen" or a table, links keep their words, web addresses become "a link", paths their file name,
markdown marks go, and an answer longer than about 1200 characters stops at a sentence with "The
rest is on screen."

It needs a text to speech server, by default [Kokoro](https://github.com/remsky/Kokoro-FastAPI)
on this machine. To set it up:

1. Run Kokoro-FastAPI on port 8880, for example with Docker:
   `docker run -d --restart unless-stopped -p 127.0.0.1:8880:8880 ghcr.io/remsky/kokoro-fastapi-cpu:latest`,
   or from its source as a service of your own. The CPU version is fast enough: a few seconds of
   speech takes well under a second on a desktop processor.
2. Turn on Read aloud in the settings.

Without a server nothing is read, no animal shows sound waves, and the overlay's log says why.
Linux plays answers with `pw-play` (PipeWire), macOS with `afplay`, Windows through the system's
own player.

```json
{
  "read_aloud": true,
  "speech_url": "http://127.0.0.1:8880/v1/audio/speech",
  "speech_model": "kokoro",
  "speech_voices": {},
  "speech_volume": 1.0
}
```

With Kokoro each animal has a voice that suits it, so you know a project by ear here too: the fox
is quick and playful, the owl slow and measured, the mouse high and fast, the whale deep and slow.

| Animal | Voice | Speed | | Animal | Voice | Speed |
|---|---|---|---|---|---|---|
| fox | `am_puck` | 1.2 | | pig | `am_santa` | 1.0 |
| rabbit | `af_jessica` | 1.2 | | hedgehog | `af_nicole` | 1.2 |
| mouse | `bf_alice` | 1.15 | | cat | `bf_emma` | 0.95 |
| duck | `bf_lily` | 1.1 | | octopus | `af_aoede` | 0.95 |
| frog | `am_liam` | 1.1 | | owl | `bm_george` | 0.9 |
| crab | `bm_daniel` | 1.1 | | bear | `am_onyx` | 0.9 |
| | | | | whale | `bm_lewis` | 0.8 |

`speech_voices` changes some of them: `{"fox": "bf_emma"}`, or with a pace from 0.5 to 2,
`{"fox": {"voice": "am_michael", "speed": 1.3}}`. `speech_voice` gives every other animal one voice
instead (`"speech_voice": "bm_fable"`). Any OpenAI compatible `/v1/audio/speech` endpoint works,
asked through `curl`; with a `speech_model` other than `kokoro`, set `speech_voice` to one of its
voices.

`agentimals mute` leaves it alone, as it only plays when asked. Windows plays answers at the system
volume. Clips are WAV files in the runtime folder (`agentimals-speech`), kept in memory only:
restarting the overlay drops them. There are no keys for hosted voices yet, so a server that needs
one does not work.

## Walkie talkie

Off by default. Hear and answer a Claude Code session by voice without going to its terminal: from
a game, the couch, or another window. Nothing plays by itself: an animal's call tells you a turn is
done, and `agentimals talk` does the rest, one press at a time:

1. With an answer you have not heard, it plays it (as `agentimals listen` would).
2. Pressed while that plays, or when there is nothing to hear, it starts recording, and the animal
   you talk to calls once your microphone is live, which takes a Bluetooth headset a second or two.
   It is the one you heard last, else the one that finished last. Wait for the call before you speak.
3. Pressed again, it sends. A speech to text server turns your words into text, and the pill shows
   them for a few seconds, so you can catch a misheard word.

Claude wakes up with your words, as if you had typed them, and gets to work. Its answer waits for
your next press.

The animal you talk to shows how it goes, with a sign like the ones it works with: a microphone
while it listens (the others step back), the pencil while your words are written down, and the
microphone crossed out when a reply did not go. A finished turn that can be answered by voice has
a small walkie talkie beside it once you have seen it.

With nobody to answer, talking starts a new agent instead: the pill says "new agent: say what to
do", and what you say becomes its first prompt. It runs `claude` in a new tab of the kitty (through
its remote control) or iTerm2 the last session ran in, else in a new kitty window, else on macOS in
iTerm2, in the folder of the session last heard from (`new_agent_dir` sets one). iTerm2 gets the
line typed into a new tab's shell, so `claude` is found on your `PATH`; the first time, macOS asks
whether agentimals may control iTerm2. Any other terminal goes in
`new_agent_command`, with `{dir}` and `{prompt}` filled in, for example
`["wezterm", "start", "--cwd", "{dir}", "claude", "{prompt}"]`; on Windows that is the only way.

Bind `agentimals talk` to a global shortcut, and that to a spare mouse button, and one button does
it all. `agentimals listen` still plays an answer again.

### With a game controller

On Linux, agentimals reads two buttons of a game controller itself, so it also knows when you let
go, like a real walkie talkie:

| Button | Tap | Hold |
| --- | --- | --- |
| `pad_listen` | as `agentimals listen`: stop the answer playing, else play the next one, else the last again | after a moment, a roll call: who needs you, who is done, who is at work |
| `pad_talk` | (let go too soon: nothing is sent) | talk while you hold it, send when you let go; it cuts short an answer that plays and answers that one |

Tap `pad_listen` while you hold `pad_talk` to throw the recording away. A sent reply plays the
animal's finished sound, in its voice, so you know it went without seeing the pill. The roll call
needs `read_aloud`.

Buttons are given as input event codes; `evtest` shows them as you press. The defaults, 306
(`BTN_C`) and 309 (`BTN_Z`), are the left and right back buttons of an 8BitDo Ultimate 2C, which no
game uses. Only game controllers are read (devices with a joystick handler), never keyboards or
mice, and only those two buttons; 0 turns one off. Controllers that come and go are found within a
few seconds. Nothing is typed into a window, so your reply cannot land in a game or the wrong tab.

### With a headset

On Linux, the buttons of Bluetooth earbuds or headphones work too, with Headset buttons on in the
settings (or `headset` in the config). On many earbuds, play is a double tap and previous a triple
tap:

| Button | When | Does |
| --- | --- | --- |
| Play or pause | an answer is playing | stops it |
| Play or pause | music is playing | pauses it |
| Play or pause | no music, and an answer is waiting | plays it, the oldest first |
| Previous | an answer is playing | starts a reply to it |
| Previous | no music, and an answer ended less than a minute ago | starts a reply to it |
| Any | any other time | goes to your music |

Wait for the animal's call, then talk. The reply goes by itself after two and a half seconds of
silence, as many headsets keep their buttons to themselves while the microphone is on. Say nothing
for six seconds and it is dropped.

Hearing answers needs `read_aloud`, and replying needs `walkie`. Music is any player the desktop can
control (MPRIS), a video in a browser too, found through systemd's `busctl`.

Linux lets only root read these buttons, so it takes a rule, once:

```sh
echo 'ACTION!="remove", SUBSYSTEM=="input", KERNEL=="event*", ATTRS{name}=="* (AVRCP)", TAG+="uaccess"' |
  sudo tee /etc/udev/rules.d/70-agentimals-headset.rules
sudo udevadm control --reload
```

Then disconnect the headset and connect it again. agentimals takes the buttons only while one has a
use, and leaves them to the desktop the rest of the time.

### How it works

A finished turn's Stop hook keeps running in the background (`agentimals wait`,
with Claude Code's `asyncRewake`), so the turn ends as usual and the terminal stays free. Your
reply makes the hook exit with code 2, and Claude Code wakes the session with its words. That has
limits:

- **Claude Code only**, as Copilot CLI has no such hook.
- **An hour to answer.** After `walkie_wait_mins` (default 60, at most a day) the turn stops
  waiting, and a reply starts a new agent instead.
- **Only finished turns, and working ones.** A reply to a session at work waits for its turn to
  end, like a [message](#messages). A permission prompt or a question with choices still needs the
  terminal.
- **Typing wins.** A prompt typed in the terminal lets the waiting hook go.
- The terminal shows "Stop hook feedback" where your reply went in, not the words themselves.

It needs a speech to text server with an OpenAI compatible `/v1/audio/transcriptions` endpoint, by
default [Speaches](https://github.com/speaches-ai/speaches) (Whisper) on port 8000 of this
machine, and `pw-record` (PipeWire) to record, so for now it works on Linux only:

1. Run Speaches, for example with Docker:
   `docker run -d --restart unless-stopped -p 127.0.0.1:8000:8000 ghcr.io/speaches-ai/speaches:latest-cpu`,
   and fetch the model once: `curl -X POST http://127.0.0.1:8000/v1/models/Systran/faster-whisper-small`.
2. Turn on Walkie talkie in the settings (or `walkie` in the config). If agentimals was installed
   before the walkie talkie came along, run `agentimals install` again for its background hook; the
   settings dim the switch and say so while it is missing.

```json
{
  "walkie": true,
  "walkie_wait_mins": 60,
  "transcribe_url": "http://127.0.0.1:8000/v1/audio/transcriptions",
  "transcribe_model": "Systran/faster-whisper-small",
  "pad_listen": 306,
  "pad_talk": 309,
  "headset": false,
  "new_agent_command": [],
  "new_agent_dir": null
}
```

A recording stops by itself after 90 seconds. If the server cannot be reached, the microphone is
crossed out and the overlay's log says why. Recordings are deleted once written down.

## Auto hide

In auto hide mode the overlay stays fully hidden (and click through) until a session has
something for you: a finished turn, a permission prompt or question, or a failure. It then shows
the normal pill with all sessions. A finished turn hides again once you jump to it, dismiss it, or
after `auto_hide_linger_secs`; questions and failures stay until you look at them or they resolve.
`agentimals toggle` still opens the panel while hidden.

Auto hide is also the mode for games on Linux: while anything is drawn above a fullscreen game, the
compositor may not be able to hand the game's frames straight to the screen. Hidden, the overlay
has no surface at all.

`agentimals autohide` flips the mode at runtime and flashes "auto hide on" / "auto hide off" in the
pill. That choice overrides `auto_hide` in the config and survives daemon restarts (it is kept in
`agentimals-autohide.json` next to the socket/state file; delete it to fall back to the config).

## Quiet sessions

A session that is working but shows no sign of life for `stuck_after_mins` minutes (default 10:
no hook event, and no write to its transcript) goes dim and stares at the wall, and its panel row
says how long it has been quiet (`quiet 12m`). That catches a turn that hangs, a command waiting
for input, or an interrupt agentimals could not see. It is only a hint: no sound, and auto
hide stays hidden. A long build legitimately shows up too; the row's tool line says which. Any
new event clears it. Set `stuck_after_mins` to `0` to turn it off.

## Settings

Click the cog in the expanded panel (or run `agentimals settings`) for a settings window with every
option the overlay reacts to, all in view at once: sounds, when the pill shows, answers and replies
(read aloud, walkie talkie, headset buttons, messages), its place, look and style, the panel and usage, and a field
guide to give repositories their animals. Point at a setting to read what it does at the bottom. A dimmed one has no
effect as things are set, and the bottom line says why; it can still be changed. Changes apply right away, no restart. They are written to the config file
below, keeping everything else in it, and mute and auto hide flip the same runtime switches as
`agentimals mute` and `agentimals autohide`. Colors and the margin are only in the file; "Open
config.json" opens it in your default editor. While the file has a syntax error the window
shows it and saves nothing until it is fixed.

## Config

`~/.config/agentimals/config.json` (`%APPDATA%\agentimals\config.json` on Windows), all fields optional:

```json
{
  "corner": "top-right",
  "margin": 14,
  "layout": "horizontal",
  "large": false,
  "sound_needs_input": true,
  "sound_done": false,
  "critter_sounds": true,
  "volume": 0.5,
  "opacity": 0.9,
  "hide_when_empty": true,
  "auto_hide": false,
  "auto_hide_linger_secs": 25,
  "show_session_limit": true,
  "session_limit_levels": true,
  "critters": true,
  "style": "burrow",
  "accessories": true,
  "garden": true,
  "status_face": false,
  "repo_critters": {},
  "panel_on_hover": true,
  "show_branch": true,
  "messages": false,
  "menu_bar": true,
  "stuck_after_mins": 10,
  "read_aloud": false,
  "speech_url": "http://127.0.0.1:8880/v1/audio/speech",
  "speech_model": "kokoro",
  "speech_voice": null,
  "speech_voices": {},
  "speech_volume": 1.0,
  "walkie": false,
  "walkie_wait_mins": 60,
  "transcribe_url": "http://127.0.0.1:8000/v1/audio/transcriptions",
  "transcribe_model": "Systran/faster-whisper-small",
  "pad_listen": 306,
  "pad_talk": 309,
  "headset": false,
  "new_agent_command": [],
  "new_agent_dir": null,
  "colors": {
    "background": "#11111b",
    "text": "#cdd6f4",
    "subtle": "#9399b2",
    "faint": "#7f849c",
    "working": "#cba6f7",
    "done": "#94e2d5",
    "warning": "#bfae8a",
    "usage": "#9399b2",
    "attention": "#fab387",
    "error": "#f38ba8"
  }
}
```

`colors` defaults to Catppuccin Mocha; set only the ones you want to change. Each is `#rrggbb`
(also `#rgb`, or `#rrggbbaa` for extra transparency). `working`, `done`, `attention` and `error`
color plain dots; `attention` and `error` also the rims, borders and labels of
questions and failures, `error` the limit countdown. Coats and sky are not configurable. The usage
bar goes `done`, then `warning` from 50%, `attention` from 80% and `error` from 95%, the ring `usage`
and from 95% `error`; both stay `usage` with `session_limit_levels` off. `opacity` fades the pill
only while no agentimal is up to anything. `text`, `subtle` and
`faint` are the panel's text shades, `faint` also idle sessions. A malformed color, an unknown agentimal name, style or layout makes the whole
config invalid: at startup the daemon falls back to defaults, later edits keep the last good config
until the file is fixed, with the reason in the daemon log.

`corner` is one of `top-right`, `top-left`, `bottom-right`, `bottom-left`. On Windows and macOS
the margin is measured from the work area, so it keeps clear of the taskbar, menu bar and Dock.
Dragging the pill sets `corner` and `offset`, `{"x": 300, "y": 14}`: the gaps from the pill to
that corner's side edge and its top or bottom edge, used in place of `margin`.
With more than one display, drag the pill onto any of them: the drop also sets `monitor`, that
display's name, and the pill stays there. The name is the output on Linux (`"DP-1"`), the device
name on Windows (`"\\\\.\\DISPLAY2"`), and the one in System Settings on macOS (`"DELL U2720Q"`).
Unset, or while that display is unplugged, the pill sits on the primary display, or on Linux
wherever the compositor puts it.
The daemon watches the file, so changes apply within about two seconds, whether made in the
settings window or by hand. A save that leaves the file invalid (say, halfway through an edit)
keeps the last good config and logs why.

## Commands

```
agentimals status     # sessions the daemon knows, as JSON
agentimals statusline # status line wrapper set up by install: forwards usage limits
agentimals toggle     # expand/collapse the panel; bind to a global shortcut
agentimals jump       # focus the session that most needs you, again for the next; bind to a global shortcut
agentimals listen     # stop the answer playing, else play the next one, else the last again; see read aloud
agentimals say TEXT   # from a Claude Code turn: read TEXT (or stdin) aloud for it instead of the answer
agentimals talk       # start a spoken reply to the session you heard last, or stop and send it; see walkie talkie
agentimals wait       # the walkie talkie's background Stop hook; not for use by hand
agentimals autohide   # toggle auto hide mode; bind to a global shortcut
agentimals mute       # mute or unmute all sounds; bind to a global shortcut
agentimals settings   # open the settings window (same as the cog in the panel)
agentimals quit       # stop the daemon
agentimals install    # add the hooks and the status line wrapper, start the daemon at login
agentimals uninstall  # take them out again
agentimals --version  # print the version (also -V)
```

## Platforms

The same binary builds on all three; `agentimals install` sets up hooks and login autostart for each.

| | Linux (KDE Wayland) | Windows 10/11 | macOS |
| --- | --- | --- | --- |
| Window | wlr layer shell, overlay layer | topmost layered window, no taskbar button, never takes focus | menu bar item, panel in a borderless window at status level on all Spaces, no Dock icon |
| Above fullscreen | yes, also games | borderless/windowed fullscreen only; exclusive fullscreen games cover it | yes, including fullscreen Spaces (as the corner pill) |
| Jump | KWin script raises the terminal window | raises the terminal window (Windows Terminal, VS Code, conhost); no tab switching | activates the terminal app; picks the app, not the exact window/tab, except in kitty and iTerm2 |
| Multiple displays | drag the pill to any display; remembered by output name | drag the pill to any display; remembered by device name | drag the corner pill to any display; remembered by display name |
| kitty tab switching | yes | n/a | yes |
| iTerm2 tab switching | n/a | n/a | yes, through AppleScript; macOS asks once to let agentimals control iTerm2 |
| tmux pane switching | yes | n/a | yes |
| Autostart | systemd user service | `HKCU\…\Run` value starting `agentimalsd.exe` | LaunchAgent `net.local.agentimals` |
| Socket / state | `$XDG_RUNTIME_DIR`, else `/run/user/<uid>` or `~/.cache/agentimals` | named pipe `\\.\pipe\agentimals-<user>`, state in `%LOCALAPPDATA%\agentimals` | `~/Library/Caches/agentimals` |
| Config | `~/.config/agentimals/config.json` | `%APPDATA%\agentimals\config.json` | `~/.config/agentimals/config.json` |
| Sounds | `pw-play`, agentimal voices or freedesktop sounds | agentimal voices or Windows Media sounds (`volume` ignored) | `afplay`, agentimal voices or system sounds |

Other catches: Windows and macOS builds are compile checked but less tested than Linux. On
macOS, hover is polled from the mouse position (AppKit sends no mouse moves to an inactive app),
so expanding can lag by up to 80 ms, and on macOS 14+ activating another app from the background
can be refused, in which case agentimals falls back to `open -a`. Sessions only get reaped when the
`claude` or `copilot` process is found in the hook's process chain, which needs a native binary
(`claude`, `copilot`, or their `.exe`), not one running under `node`. Copilot's npm package brings its
native binary along.

### Linux

Optional, for tab switching in kitty, add to `kitty.conf` and restart kitty:

```
allow_remote_control socket-only
listen_on unix:${XDG_RUNTIME_DIR}/kitty-{kitty_pid}
```

KDE global shortcuts: put a `net.local.agentimals-jump.desktop` (Exec `agentimals jump`,
`X-KDE-GlobalAccel-CommandShortcut=true`) in `~/.local/share/applications`, then bind it in
System Settings → Shortcuts. Make one such file per command, e.g.
`net.local.agentimals-autohide.desktop` with Exec `agentimals autohide`. Here: Meta+J toggles the list,
Meta+Shift+J jumps, Meta+Ctrl+Shift+J toggles auto hide, Meta+Alt+J mutes.

### Windows

`agentimalsd.exe` is the same daemon built as a GUI program, so starting it at login opens no
console window; keep it next to `agentimals.exe`. Hooks are written with forward slashes since
Claude Code runs them through Git Bash. `agentimals quit` stops the daemon, `agentimals uninstall`
removes hooks and autostart.

Global shortcuts: Windows has none built in for running commands; PowerToys Keyboard Manager
("Remap a shortcut" → Run program) can bind Win+J etc. to `agentimals.exe toggle`, `jump` and
`autohide`.

### macOS

Global shortcuts: a Shortcuts.app shortcut with a "Run Shell Script" action (`~/.local/bin/agentimals
jump`), bound under its details, or skhd / Hammerspoon.

#### Menu bar

On macOS the agentimals live in the menu bar instead of a screen corner, smaller (13 px tiles) to
fit its height. They sit on the bare bar,
with Catppuccin Latte colors on a light one (colors you set yourself stay as they are), and the
5 hour usage becomes a small ring after them. Up to 8 show, then `+N`. Hovering the item
opens the panel under it; clicking one jumps to that session, right clicking dismisses it.
Cmd-drag the item to move it; the spot is remembered.

When the menu bar is out of sight (a fullscreen app, or "Automatically hide and show the menu
bar"), the corner pill takes over until it comes back, so fullscreen video and games still show
it. On a notched MacBook, an item that does not fit next to the notch is hidden by macOS, and the
corner pill should show instead. Set `menu_bar` to `false` (or turn off Menu bar in the settings) to
float the pill on screen as on Linux, at full size and draggable.

## Safety

agentimals needs no special rights; on macOS iTerm2 tab switching asks for one, and on Linux
[headset buttons](#with-a-headset) take a udev rule, which lets your programs read the buttons of
Bluetooth headsets and nothing else. It goes on the
network only for [read aloud](#read-aloud) and the [walkie talkie](#walkie-talkie), both off by
default: they hand answers and your recordings to the speech servers in the config through `curl`,
which are on this machine unless you point them elsewhere. Its hooks never answer a permission prompt: they print nothing at all, unless
[messages](#messages) or the [walkie talkie](#walkie-talkie) are on and one is waiting.
`agentimals wait` hands Claude only a reply you spoke, and only to the session you were talking to.

The socket takes and gives nothing to other users: both ends check who they talk to, and the folder
it is in must be yours alone. On Windows the pipe belongs to your account and is closed to others.

`install` keeps your settings as they were before it in
`~/.claude/settings.json.agentimals-backup`, and never overwrites that file. Settings it cannot read
it leaves alone. `uninstall` takes out only agentimals' own hooks; the backup stays, so delete it
yourself if your settings hold secrets.

Releases come with `SHA256SUMS`, and with a proof that GitHub built them from this repository
(releases up to 0.9.0 have neither):

```sh
sha256sum --check --ignore-missing SHA256SUMS
gh attestation verify agentimals-*.tar.gz --repo PhilipK/agentimals
```

## Copilot CLI

`agentimals install` also writes `~/.copilot/hooks/agentimals.json` (or `$COPILOT_HOME/hooks/`) when that
directory exists; run it again after installing Copilot CLI. Copilot sessions show in the same
pill, tagged "Copilot" in the panel. The hooks use Copilot's Claude style event names
(`PreToolUse`, `Stop`, ...), which make it send Claude shaped payloads. Differences from Claude Code:

* Copilot runs a subagent as a session of its own that names its parent, so it shows as a dot there
  rather than as a critter of its own. With versions that name no parent, it counts as one of the
  session mid turn in the same `copilot` process.
* Finished turns read "Done" instead of the last answer, as Copilot's stop event carries no text.
* Permission prompts come from the `permission_prompt` notification; `PermissionRequest` is not
  hooked since Copilot fires it before deciding whether a prompt is needed.
* Interrupts and errors that end a turn come from Copilot's transcript
  (`~/.copilot/session-state/<session>/events.jsonl`), as no hook tells: its error hook calls those
  errors `recoverable: true` as well. They show a few seconds late. An error the hook calls
  `recoverable: false` turns a session red at once.
* Copilot denies every tool call whose `PreToolUse` hook fails, so its hook commands always succeed,
  even when the binary is gone.

`agentimals uninstall` removes the file again.

## How it works

* Claude Code hooks (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PermissionRequest`,
  `Notification`, `Stop`, `PreCompact`, `PermissionDenied`, `TaskCreated`, ...) run `agentimals hook`, which forwards the event JSON plus the terminal's
  process chain to the daemon over a local socket (`$XDG_RUNTIME_DIR/agentimals.sock` on Linux). It
  takes about 2 ms and exits silently when the daemon is down.
* The daemon draws in software with tiny-skia. On Linux it is a wlr layer shell
  surface on the overlay layer, so it draws above fullscreen windows.
* Sessions vanish when their `claude` or `copilot` process exits. Interrupts fire no hook, so the daemon
  peeks at the transcript tail to notice them.
* Jumping to a session raises the terminal window through a one shot KWin script. First it
  selects the session's tab where it can: the right kitty tab if kitty remote control is on
  (`KITTY_LISTEN_ON` set), the right iTerm2 tab and split on macOS, and the right tmux window and
  pane inside tmux (switching the most recently used tmux client to it if none shows it).

## Upgrading from agentdot

agentimals was called agentdot up to 0.4.0. Install it as below; `agentimals install` stops agentdot,
takes over its hooks, status line and autostart, and copies its settings, animals and moods. Then
delete the old `agentdot` binary (on Windows `agentdotd.exe` too) and config folder, and point global
shortcuts at `agentimals`.

## Screenshots

The images in this folder are drawn by the real overlay code with made up sessions. After changing
how the overlay looks, regenerate them with `cargo run --release --example screenshots`.
