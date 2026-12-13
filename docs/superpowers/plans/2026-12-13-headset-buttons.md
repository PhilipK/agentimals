# Headset Buttons Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A double tap on Bluetooth earbuds plays or stops an agent's answer, and a triple tap starts a reply that sends itself when the user stops talking.

**Architecture:** A new `headset` module reads the headset's input device and takes it for itself only while a gesture has a use. It sends taps for agentimals to the overlay as a request, and hands the others to the media player. The overlay works out the uses on every tick. A new `ear` module follows the recording as it grows, to time the animal's call and the sending.

**Tech Stack:** Rust 2024, `libc` (already there), `busctl` as a subprocess. No new crates.

**Spec:** `docs/superpowers/specs/2026-12-13-headset-buttons-design.md`

## Global Constraints

* Work only in `/home/philip/src/agentimals-headset-buttons`, branch `headset-buttons`. Never `git stash`.
* Linux only. Windows and macOS must still build, without warnings.
* `headset` is off by default. Playing needs `read_aloud`, replying needs `walkie`.
* Values: sends after 2.5 s of silence, dropped after 6 s with nothing said, the call comes 2 s in at the latest, an answer can be replied to for 60 s.
* Only devices named `<headset> (AVRCP)` are ever opened.
* Comments and docs: plain sentences, no hyphens or dashes as separators.
* Before each commit, all of these pass:
  `cargo fmt --check`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, and the same clippy with `--target x86_64-pc-windows-msvc` and `--target aarch64-apple-darwin`.
* Commit messages end with the two attribution lines of the spec's commit.

## Review Focus

1. A tap comes while agentimals reads the buds but has not taken them: the desktop gets that tap too, so agentimals must ignore it, or the music and the answer both react (Task 3).
2. The setting is turned off, or the last use ends, while the buds are taken: they are let go, and music works again (Tasks 2 and 3).
3. No player is running, or one hangs: a tap for the music does nothing, and the next tap still works (Task 3).
4. A keyboard or another device with a similar name is connected: it is never opened (Task 3).
5. The recording is read before its header is written, or halfway through a sample: no false speech, no crash (Task 1).

---

### Task 1: Hear when the microphone is live and when the user stops talking

**Files:**
- Create: `src/ear.rs`
- Modify: `src/lib.rs` (`mod ear;`), `src/overlay/walkie.rs`, `src/overlay/frame.rs` (`pace`)
- Test: in `src/ear.rs`, `src/overlay/tests/walkie.rs`

**Interfaces:**
- Produces, in `src/ear.rs`:
  - `pub struct Ear`
  - `pub fn new(path: &Path) -> Ear`
  - `pub fn poll(&mut self)`: take in what the file grew by
  - `pub fn called(&mut self)`: the animal calls now
  - `pub fn live(&self) -> bool`, `pub fn spoke(&self) -> bool`, `pub fn quiet(&self) -> Duration`
- Produces, in `src/overlay/walkie.rs`:
  - `Talk::Recording` gains `ear: Ear`, `called: Option<Instant>`, `hands_free: bool`
  - `fn start_talking(&mut self, hands_free: bool)`; existing callers pass `false`
  - `pub(super) enum Step { Wait, Call, Send, Drop }`
  - `pub(super) fn step(hands_free: bool, recorded: Duration, called: Option<Duration>, ear: &Ear) -> Step`, where `called` is the time since the call

`pw-record` writes a 44 byte header first and then 16 kHz mono `s16` samples as they come (checked: the file grows about every 0.3 s or faster, and its header says length 0 until it is done).

- [ ] **Step 1: Write the failing `Ear` tests.** They feed samples through a private `fn hear(&mut self, samples: &[i16])`. `secs(n, level)` in the tests makes `n` seconds of samples alternating between `level` and `-level`.

```rust
#[test] fn digital_silence_is_not_a_live_microphone()
    // hear(secs(1.0, 0)): !live. then hear(secs(0.1, 3)): live, !spoke.
#[test] fn speech_then_silence_is_counted()
    // secs(1.0, 5000), then secs(2.5, 200): spoke, quiet() == 2.5 s.
    // secs(0.1, 5000) more: quiet() == 0.
#[test] fn background_noise_is_not_speech()
    // secs(3.0, 1100): live, !spoke, quiet() == 0.
#[test] fn the_call_is_not_the_user()
    // called(), secs(0.9, 8000): !spoke. secs(0.5, 8000) more: spoke.
#[test] fn a_file_is_taken_in_as_it_grows()
    // missing file: poll() leaves !live. Write 20 header bytes: !live. Write the rest of the 44 and
    // an odd number of bytes of loud samples: poll(), then the remaining byte and 1 s more: poll().
    // spoke, and the sample count equals what was written.
```

- [ ] **Step 2: Run them.** `cargo test ear::` Expected: does not compile, `Ear` is missing.

- [ ] **Step 3: Implement `Ear`.** Count time in samples, not by the clock. Look at windows of 100 ms. A window is speech when its peak is at least `LOUD: i16 = 1500`. The measured background peaked near 1,060 and taps near 12,500; Task 5 sets the final value. Ignore windows that start within `CALL = 1 s` after `called()`. Live means any sample that is not 0. Keep an odd trailing byte for the next `poll`.

- [ ] **Step 4: Run them.** `cargo test ear::` Expected: 5 passed.

- [ ] **Step 5: Write the failing `step` tests** in `src/overlay/tests/walkie.rs`.

```rust
#[test] fn the_animal_calls_once_the_microphone_is_live()
    // not called, silent ear: Wait at 1.9 s recorded, Call at 2.0 s. Live ear: Call at 0.1 s.
    // The same with hands_free false.
#[test] fn a_hands_free_reply_sends_itself()
    // called 4 s ago, spoke, quiet 2.4 s: Wait. quiet 2.5 s: Send. hands_free false: Wait.
#[test] fn a_hands_free_reply_with_nothing_said_is_dropped()
    // called 5.9 s ago, not spoke: Wait. 6.0 s: Drop. hands_free false: Wait.
```

- [ ] **Step 6: Run them.** `cargo test walkie` Expected: does not compile, `step` is missing.

- [ ] **Step 7: Implement.** `tick_walkie` polls the ear and acts on `step`: `Call` plays the sound `start_talking` plays today and sets `called` (also when muted), `Send` calls `self.talk()`, `Drop` calls `self.cancel_talk("nothing was said")`. `start_talking` no longer plays the call. `pace()` returns at most 100 ms while recording. The 90 second limit stays.

- [ ] **Step 8: Run all checks** (Global Constraints). Expected: all pass.

- [ ] **Step 9: Commit:** `Call once the microphone is live, and hear when the user is done`

---

### Task 2: What a tap does

**Files:**
- Create: `src/headset.rs`
- Modify: `src/lib.rs` (`pub mod headset;`), `src/config.rs`, `src/ipc.rs`, `src/speech/mod.rs`, `src/overlay/mod.rs`, `src/overlay/walkie.rs`, `src/overlay/speech.rs`
- Test: in `src/headset.rs`, `src/config.rs`, `src/overlay/tests/walkie.rs`

**Interfaces:**
- Consumes: `start_talking(hands_free)` from Task 1.
- Produces:
  - `headset::Tap { Play, Previous, Next }`: `Copy`, serde `snake_case`
  - `headset::Uses { pub send: bool, pub stop: bool, pub play: bool, pub reply: bool }`: `Copy, Default, PartialEq`, with `pub fn any(self) -> bool`
  - `headset::Route { Agent, Music }` and `pub fn route(tap: Tap, uses: Uses, music: bool) -> Route`
  - `Config::headset: bool`, default `false`
  - `Request::Headset { tap: Tap }`
  - `Speaker::playing_answer(&self) -> bool`: playing, and its id does not start with `@`
  - `Core::headset(&mut self, tap: Tap)` and `Core::headset_uses(&self) -> Uses`, both `pub(super)`
  - `Walkie::heard_at: Option<Instant>`: when an answer was last playing

- [ ] **Step 1: Write the failing tests for `route`.** One test per row, each with `music` both ways where it matters:

| Uses | Tap | Music | Route |
| --- | --- | --- | --- |
| `send` | Play, Previous | either | Agent |
| `send` | Next | either | Music |
| `stop` | Play | either | Agent |
| `stop`, `reply` | Previous | either | Agent |
| `stop` only | Previous | either | Music |
| `play` | Play | no | Agent |
| `play` | Play | yes | Music |
| `reply` | Previous | no | Agent |
| `reply` | Previous | yes | Music |
| `reply` only | Play | no | Music |
| none | any | either | Music |

- [ ] **Step 2: Write the failing overlay and config tests.** They build on `waiting()` and `told_core()` there, with `core.cfg.headset = true`.

```rust
#[test] fn the_headset_is_off_by_default()             // Config::default().headset == false
#[test] fn an_answer_waiting_gives_a_double_tap_a_use()
    // told_core: uses.play && !uses.reply. With read_aloud false: !uses.play.
#[test] fn an_answer_just_heard_can_be_answered_for_a_minute()
    // heard_at now: uses.reply. 59 s ago: uses.reply. 60 s ago: not. walkie off: not.
#[test] fn the_headset_turned_off_has_no_uses()
    // told_core with heard_at now and cfg.headset false: headset_uses() == Uses::default(),
    // and headset(Tap::Play) leaves last_played() None.
#[test] fn a_double_tap_plays_the_answer_waiting()
    // told_core, headset(Tap::Play): last_played() == Some("s0"), speech is not Unheard.
#[test] fn a_reply_that_went_ends_the_minute()
    // heard_at now, reply("s0", "commit it"): heard_at is None.
```

- [ ] **Step 3: Run them.** `cargo test headset` Expected: does not compile.

- [ ] **Step 4: Implement.**
  - `headset_uses`: nothing when `cfg.headset` is off. `send` is a recording that is not the controller's (`!talk_held`). `stop` is `speaker.playing()`. `play` is `read_aloud` and an answer `play_first_unheard` would play; share its lookup. `reply` is `walkie`, nothing recorded or written down, and `playing_answer()` or `heard_at` less than 60 s ago.
  - `headset(tap)`, nothing when off: with `send`, Play and Previous call `talk()`. Otherwise Play stops what plays, else plays the first answer not heard, then `speech_changed()`. Previous calls `start_talking(true)` when `reply` holds. Anything else does nothing.
  - `tick` sets `heard_at` to now while `playing_answer()`. `reply` clears it when the reply went.

- [ ] **Step 5: Run all checks.** Expected: all pass.

- [ ] **Step 6: Commit:** `Decide what a tap on a headset does`

---

### Task 3: Read the headset and pass the music its taps

**Files:**
- Create: `src/player.rs`
- Modify: `src/headset.rs`, `src/lib.rs` (`mod player;`, `headset::start()` after `gamepad::start()`), `src/overlay/mod.rs` (`tick`)
- Test: in `src/player.rs`, `src/headset.rs`

**Interfaces:**
- Consumes: everything Task 2 produces.
- Produces:
  - `player::Player { pub name: String, pub playing: bool, pub paused: bool }`
  - `player::players() -> Vec<Player>`
  - `player::pick<'a>(players: &'a [Player], last: Option<&str>) -> Option<&'a str>`
  - `player::press(name: &str, tap: Tap)`
  - `headset::start()`, `headset::set_uses(uses: Uses)`
  - `headset::allowed() -> bool`: a connected headset can be opened; with none connected, `/etc/udev/rules.d/70-agentimals-headset.rules` exists. `true` off Linux.

- [ ] **Step 1: Write the failing `player` tests** for `pick` and the private parsers `fn names(json: &[u8]) -> Vec<String>` and `fn status(json: &[u8]) -> Option<String>`.

```rust
#[test] fn only_players_are_listed()
    // {"type":"as","data":[["org.freedesktop.DBus",":1.0","org.mpris.MediaPlayer2.spotify",
    //  "org.mpris.MediaPlayer2.playerctld"]]}  gives ["org.mpris.MediaPlayer2.spotify"]
    // b"" and b"{}" give []
#[test] fn the_status_is_read()   // {"type":"s","data":"Playing"} gives Some("Playing"); b"" None
#[test] fn the_player_playing_gets_the_tap()
    // playing one wins over `last`; none playing: `last` if it is paused; else the first paused
#[test] fn with_no_player_nobody_gets_it()   // pick(&[], Some("x")) == None; only stopped ones: None
```

- [ ] **Step 2: Write the failing `headset` tests** for the private `fn headsets(devices: &str) -> Vec<String>` and `fn tap(code: u16) -> Option<Tap>`.

```rust
#[test] fn only_headset_buttons_are_read()
    // /proc text with "CMF Buds 2 (AVRCP)" on "kbd event21", "Keychron K3 Pro Keyboard" on event17,
    // "AVRCP Keyboard" on event18, "Bose (AVRCP) Keyboard" on event19: gives ["event21"]. "": [].
#[test] fn play_pause_and_stop_are_one_gesture()
    // 164, 166, 200, 201: Play. 165: Previous. 163: Next. 114, 115, 0: None.
#[test] fn taps_the_desktop_gets_too_are_left_alone()
    // fn counts(taken: bool, value: i32) -> bool: only (true, 1) is true; 0 and 2 are not presses.
#[test] fn the_headset_is_taken_with_the_first_use_and_let_go_with_the_last()
    // fn retake(before: Uses, now: Uses) -> Option<bool>: none to play: Some(true);
    // play to reply: None; reply to none: Some(false); none to none: None.
```

- [ ] **Step 3: Run them.** `cargo test headset && cargo test player` Expected: does not compile.

- [ ] **Step 4: Implement `player`** with `busctl --user --timeout=1 --json=short`: `call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ListNames`, then per player `get-property <name> /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player PlaybackStatus`. `press` calls `PlayPause`, `Previous` or `Next` on that interface. Leave out `playerctld`, which stands in for other players. Any failure means no players.

- [ ] **Step 5: Implement the reading.**
  - Look for headsets every 3 seconds while `headset` is on, each read in a thread of its own, as `gamepad::imp::watch` does.
  - One `Mutex` holds the current `Uses` and the open devices. `set_uses` takes (`EVIOCGRAB` with 1) or lets go (0) of every open device as `retake` says. A device found later is taken at once if `any()` holds. Closing a device lets it go.
  - A tap counts only if the device was taken when it was read. Look up the players unless `uses.send` or `uses.stop` settles it, then `route`. `Agent` sends `Request::Headset`, `Music` goes to `press` on the picked player. Remember the player a `Play` paused, for `last`.
  - `tick` ends with `headset::set_uses(self.headset_uses())` on a live core only.

- [ ] **Step 6: Run all checks.** Expected: all pass.

- [ ] **Step 7: Commit:** `Read a headset's buttons while an agent has a use for them`

---

### Task 4: The setting and the guide

**Files:**
- Modify: `src/windows/settings/mod.rs`, `examples/screenshots.rs`, `docs/guide.md`, `README.md`, `docs/settings.png`
- Test: in `src/windows/settings/mod.rs`

**Interfaces:**
- Consumes: `Config::headset`, `headset::allowed()`.
- Produces: `Item::Headset`, `Model::headset_allowed: bool`.

- [ ] **Step 1: Write the failing tests.** Add to the existing tests:

```rust
// toggles_flip_their_config_field
assert!(!m.on(Item::Headset));
assert_eq!(m.apply(Hit::Toggle(Item::Headset)), Some(Change::Config("headset", Value::Bool(true))));
// items_without_effect_say_why
m.cfg.read_aloud = false;
assert!(footer_note(&m, Some(Item::Headset)).0.ends_with("No effect while Read aloud is off."));
(m.cfg.read_aloud, m.headset_allowed) = (true, false);
assert!(footer_note(&m, Some(Item::Headset)).0.ends_with("its rule is missing: see the guide."));
m.headset_allowed = true;
assert_eq!(m.inert(Item::Headset), None);
```

Set `headset_allowed = false` with `read_aloud = true` in the `inert` model of the test that checks every note fits.

- [ ] **Step 2: Run them.** `cargo test settings` Expected: does not compile.

- [ ] **Step 3: Implement.** Label `Headset buttons`, description `Tap your earbuds to hear an answer, and to reply`, below Walkie talkie, on Linux only.

- [ ] **Step 4: Run all checks.** Expected: all pass.

- [ ] **Step 5: Write the guide.** A section "With a headset" after "With a game controller": the spec's gesture table, how a reply sends itself, what counts as music, that `busctl` is needed, and the setup:

```sh
echo 'ACTION!="remove", SUBSYSTEM=="input", KERNEL=="event*", ATTRS{name}=="* (AVRCP)", TAG+="uaccess"' |
  sudo tee /etc/udev/rules.d/70-agentimals-headset.rules
sudo udevadm control --reload
```

Then take the headset off the computer and connect it again. Also: `"headset": false` in both config listings, the call waiting for the microphone in the walkie talkie steps, "from a shortcut, a game controller or your earbuds" in the README, and in Safety that the rule lets your programs read headset buttons and nothing else.

- [ ] **Step 6: Regenerate the image.** `cargo run --release --example screenshots`, then `git status --short docs`. Keep `docs/settings.png` and restore the other images. Look at it: the new row shows and nothing is cut off.

- [ ] **Step 7: Commit:** `Add a switch for headset buttons, and how to set them up`

---

### Task 5: Check it on the buds, with Philip

Needs Philip: their hands, their `sudo`, and their OK to replace the running agentimals and turn on Walkie talkie and Headset buttons. Ask for all of it in one message first.

- [ ] **Step 1:** Philip installs the rule and reconnects the buds. Run `getfacl /dev/input/<event>`. Expected: a `user:philip:rw-` line.
- [ ] **Step 2:** Build with `cargo build --release`, keep a copy of `~/.local/bin/agentimals`, put the new one there, and restart `agentimals.service`.
- [ ] **Step 3:** Philip tries each row of the gesture table, with music and without. For each, note what happened. Music must still react to taps when no answer waits, and after the setting is turned off.
- [ ] **Step 4:** Philip records three clips with `pw-record --rate 16000 --channels 1 --format s16 <scratchpad file>`: normal speech, quiet speech, and no speech. Note the peaks of the speech and of the background, delete the clips, and set `LOUD` halfway between them on a log scale. Then try three replies for real: the call must not count as speech, and the first word must not be lost.
- [ ] **Step 5:** Run all checks, and commit what changed: `Set the silence level from the buds`
