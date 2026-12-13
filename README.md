<img src="docs/icon.png" alt="a fox looking out of its hole" width="72" align="right">

# agentimals

[![CI](https://github.com/PhilipK/agentimals/actions/workflows/ci.yml/badge.svg)](https://github.com/PhilipK/agentimals/actions/workflows/ci.yml)

**Every Claude Code and Copilot CLI session is a little animal in your screen corner, one kind per
repository. It climbs out and waves when it needs you.**

<p align="center">
  <img src="docs/hero.gif" alt="agentimals in a screen corner: sessions work, one finishes, one asks for permission, hovering opens the panel" width="500">
</p>

Run a few coding agents at once and you soon lose track of which one is done and which one is
waiting for you. agentimals keeps them all in sight, above your other windows, and takes you to the
right terminal in one click.

It runs on Linux (built for KDE Plasma on Wayland), Windows and macOS. [Install it](#install), or
read the [guide](docs/guide.md) for all the details.

## See what each session is doing

An animal at work peeks over the rim of its hole, one that is done stands up, and one that needs you
climbs all the way out and waves. A question or a failed turn also shows the project's name and
plays a sound.

<p align="center">
  <img src="docs/states.png" alt="an agentimal in each state: working, subagents, your move, question, failed, idle, compacting, task list, quiet, limit reached, two in the same checkout, each with what it means" width="466">
</p>

While it works, a sign shows what it is busy with:

<p align="center">
  <img src="docs/badges.png" alt="the signs of a working agentimal: thinking, reading, searching, writing, running, browsing, planning, waiting on agents, using a tool" width="516">
</p>

## One animal per repository

A repository gets its animal the first time you run a session there and keeps it, so you soon know
that the fox is your web app. Each animal has its own voice too. Two sessions in the same repository
can be told apart by what they wear, and you can pick the animals yourself in the settings.

<p align="center">
  <img src="docs/critter-cast.png" alt="all thirteen animals asleep, working, done, asking and failed, and a cat in each of the 12 looks; one animal per repository, sessions in the same one wear different looks" width="628">
</p>

## Hover for the details

Point at the animals and they open into a panel with every session. Click an animal, or a row of the
panel, to jump to its terminal. Drag the animals to wherever on the screen you want them.

<p align="center">
  <img src="docs/panel.png" alt="expanded panel with a note on each part: repository, title, branch and current tool, task list, subagents, question, last answer, denials, usage limits, settings" width="560">
</p>

## Write to a session at work

Thought of something while Claude is busy? Leave it a message, and it carries on with that as soon as
the turn ends.

<p align="center">
  <img src="docs/message.gif" alt="hover a working session, click its speech bubble, write a line, press Enter; Claude gets it when the turn ends" width="500">
</p>

This is for Claude Code only, and off until you turn on "Message bubble" in the settings
([more](docs/guide.md#messages)).

## Hear answers, and answer by voice

With Read aloud on, each finished answer is read in its animal's voice by a text to speech server on
your machine. Click the animal to hear it. With the walkie talkie (Linux) you answer by voice too,
from a shortcut, a game controller or your earbuds, without going to the terminal.

<p align="center">
  <img src="docs/voice.png" alt="an agentimal with an answer to hear, playing it, waiting for a reply, listening, writing your words down, and a reply that did not go" width="466">
</p>

Both are off until you turn them on in the settings, and need a server for the voices ([read
aloud](docs/guide.md#read-aloud), [walkie talkie](docs/guide.md#walkie-talkie)).

## Know how much of your plan is left

The sky follows your 5 hour limit: the more you have used, the later in the day. A ring marks where
the sun would be at an even pace. When you hit the
limit, night falls and a countdown shows when you can go on.

<p align="center">
  <img src="docs/limits.png" alt="the sky as a day: morning at 32 percent used, afternoon at 63, dusk at 88, and night with a countdown once the limit is reached" width="528">
</p>

## Make it yours

There are two styles, and the pill they sit in can be a row or a column, small or large. It can also
stay hidden until something needs you ([auto hide](docs/guide.md#auto-hide)).

<p align="center">
  <img src="docs/styles.png" alt="the same four sessions as a burrow and as tiles" width="500">
</p>

<p align="center">
  <img src="docs/layouts.png" alt="the pill as a row and as a column, each at normal and at large size" width="500">
</p>

At large size there is room for more: they hold what they work with, sleep on their paws, and a flower
grows for each turn they finish ([more](docs/guide.md#large)).

<p align="center">
  <img src="docs/large.png" alt="the pill at large size: a fox writing with its young beside it, an owl reading, a cat looking through a magnifying glass, a frog done, a bear asleep, a dizzy rabbit that failed, flowers between them" width="500">
</p>

Rather not have faces at work? Turn them into plain dots:

<p align="center">
  <img src="docs/dots.png" alt="plain dots in each state" width="466">
</p>

On macOS the animals live in the menu bar:

<p align="center">
  <img src="docs/menubar.png" alt="agentimals in a dark and a light macOS menu bar, next to wifi, battery and the clock" width="440">
</p>

The cog in the panel opens the settings. Colors and a few more options are in the
[config file](docs/guide.md#config).

<p align="center">
  <img src="docs/settings.png" alt="settings window with cards for sounds, when to show, answers and replies, the pill, the panel and usage, and the field guide" width="640">
</p>

## Install

Build it as below, or put the files from a [release](https://github.com/PhilipK/agentimals/releases) in
`~/.local/bin` and run only the last line.

**Linux**

```sh
cargo build --release
install -Dm755 target/release/agentimals ~/.local/bin/agentimals
~/.local/bin/agentimals install
```

**macOS**

```sh
cargo build --release
mkdir -p ~/.local/bin
install -m755 target/release/agentimals ~/.local/bin/agentimals
~/.local/bin/agentimals install
```

**Windows**

```powershell
cargo build --release
mkdir $HOME\.local\bin -Force
copy target\release\agentimals.exe, target\release\agentimalsd.exe $HOME\.local\bin\
& $HOME\.local\bin\agentimals.exe install
```

`install` adds the hooks and a status line wrapper to your Claude Code settings (the wrapper runs
your own status line and reads the plan usage), the hooks to Copilot CLI if you have it, and starts
agentimals at login. `uninstall` takes it all out again. Running sessions pick up the hooks without
a restart.

See the guide for [what differs per platform](docs/guide.md#platforms), [tab switching in
kitty](docs/guide.md#linux), [Copilot CLI](docs/guide.md#copilot-cli) and [upgrading from
agentdot](docs/guide.md#upgrading-from-agentdot).

## Commands

Bind these to global shortcuts ([how](docs/guide.md#platforms)):

| | |
| --- | --- |
| `agentimals jump` | go to the session that most needs you, again for the next |
| `agentimals toggle` | open or close the panel |
| `agentimals listen` | hear the next answer, or stop the one playing |
| `agentimals talk` | answer by voice: press to talk, again to send |
| `agentimals autohide` | stay hidden until a session needs you, on or off |
| `agentimals mute` | sounds on or off |

[All commands](docs/guide.md#commands)

## License

MIT, see [LICENSE](LICENSE).
