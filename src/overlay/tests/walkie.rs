use super::*;
use crate::headset::{Tap, Uses};
use crate::overlay::walkie::{Step, step};
use std::sync::{Arc, Mutex};

/// What a waiting hook was answered: nothing yet, then its reply or None when let go.
type Got = Arc<Mutex<Option<Option<String>>>>;

/// An answer that writes down what it was given, as a hook still there to take it would.
fn hook(got: &Got) -> crate::overlay::walkie::Answer {
    let got = got.clone();
    Box::new(move |said| {
        *got.lock().unwrap() = Some(said.map(str::to_string));
        true
    })
}

/// Sessions `s0` (done, its turn waiting for a reply) and `s1` (at work), walkie talkie on.
fn waiting() -> (Core, Got) {
    let mut core = pill_core(2);
    (core.cfg.walkie, core.cfg.read_aloud) = (true, true);
    core.state.sessions.get_mut("s0").unwrap().status = Status::Done;
    let got = Got::default();
    core.wait_for_reply("s0", hook(&got));
    (core, got)
}

#[test]
fn a_reply_wakes_the_waiting_turn() {
    let (mut core, got) = waiting();
    assert_eq!(core.talk_target().as_deref(), Some("s0"));
    assert!(core.reply("s0", " commit it\n please "));
    assert_eq!(*got.lock().unwrap(), Some(Some("commit it please".into())));
    assert!(!core.walkie.waits("s0"));
    assert_eq!(core.state.sessions["s0"].status, Status::Working);
}

#[test]
fn talking_first_plays_what_was_not_heard() {
    let (mut core, _) = waiting();
    let turn = core.state.sessions["s0"].since;
    core.speaker.made("s0", turn);
    core.tick();
    assert_eq!(core.state.sessions["s0"].speech, Some(Speech::Unheard));
    core.talk();
    assert_eq!(core.speaker.last_played(), Some("s0"));
    assert_ne!(core.state.sessions["s0"].speech, Some(Speech::Unheard));
    // Nothing left to hear: the next press is for talking, to the one just heard.
    assert_eq!(core.talk_target().as_deref(), Some("s0"));
}

#[test]
fn walkie_talkie_off_lets_the_hook_go_at_once() {
    let mut core = pill_core(1);
    let got = Got::default();
    core.wait_for_reply("s0", hook(&got));
    assert_eq!(*got.lock().unwrap(), Some(None));
    assert!(core.talk_target().is_none());
}

#[test]
fn typing_in_the_terminal_lets_the_hook_go() {
    let (mut core, got) = waiting();
    let payload = serde_json::json!({ "session_id": "s0", "hook_event_name": "UserPromptSubmit", "prompt": "hi" });
    core.hook(HookMsg { origin: Default::default(), payload, ts: now_ms(), takes_messages: false });
    assert_eq!(*got.lock().unwrap(), Some(None));
    assert!(!core.walkie.waits("s0"));
}

#[test]
fn a_newer_turn_takes_the_place_of_the_last() {
    let (mut core, first) = waiting();
    let second = Got::default();
    core.wait_for_reply("s0", hook(&second));
    assert_eq!(*first.lock().unwrap(), Some(None));
    assert!(second.lock().unwrap().is_none());
}

#[test]
fn the_answer_heard_last_is_the_one_answered() {
    let (mut core, _) = waiting();
    let s2 = Got::default();
    core.state.sessions.get_mut("s1").unwrap().status = Status::Done;
    core.state.sessions.get_mut("s1").unwrap().since += 1_000;
    core.wait_for_reply("s1", hook(&s2));
    // Nothing heard: the one that finished last.
    assert_eq!(core.talk_target().as_deref(), Some("s1"));
    core.speaker.heard("s0");
    assert_eq!(core.talk_target().as_deref(), Some("s0"));
}

#[test]
fn a_reply_to_a_working_session_waits_for_its_turn_to_end() {
    let (mut core, _) = waiting();
    core.state.sessions.get_mut("s1").unwrap().origin.agent = Agent::Claude;
    assert!(core.reply("s1", "also add a test"));
    assert_eq!(core.mail.waiting(), 1);
    // Done, and nothing waiting for it: nowhere to go.
    core.state.sessions.get_mut("s1").unwrap().status = Status::Done;
    core.let_go("s0");
    assert!(!core.reply("s0", "hello"));
}

#[test]
fn a_hook_that_went_away_takes_no_reply() {
    let mut core = pill_core(1);
    core.cfg.walkie = true;
    core.state.sessions.get_mut("s0").unwrap().status = Status::Done;
    core.wait_for_reply("s0", Box::new(|_| false));
    assert!(!core.reply("s0", "hello"));
    assert_eq!(core.state.sessions["s0"].status, Status::Done);
}

#[test]
fn nothing_said_sends_nothing() {
    let (mut core, got) = waiting();
    assert!(!core.reply("s0", " \n "));
    assert!(got.lock().unwrap().is_none());
    assert!(core.walkie.waits("s0"));
}

#[test]
fn waits_end_after_a_while_or_with_their_session() {
    let (mut core, got) = waiting();
    core.cfg.walkie_wait_mins = 0;
    std::thread::sleep(std::time::Duration::from_millis(2));
    core.tick_walkie();
    assert_eq!(*got.lock().unwrap(), Some(None));
    let (mut core, got) = waiting();
    core.state.sessions.remove("s0");
    core.tick_walkie();
    assert_eq!(*got.lock().unwrap(), Some(None));
}

#[test]
fn tapping_listen_on_the_controller_plays_the_next_answer() {
    let (mut core, _) = waiting();
    let turn = core.state.sessions["s0"].since;
    core.speaker.made("s0", turn);
    core.tick();
    core.pad(crate::gamepad::Pad::Listen, true);
    core.pad(crate::gamepad::Pad::Listen, false);
    assert_eq!(core.speaker.last_played(), Some("s0"));
    assert_ne!(core.state.sessions["s0"].speech, Some(Speech::Unheard));
}

#[test]
fn the_controller_does_nothing_with_walkie_talkie_off() {
    let mut core = told_core();
    core.cfg.walkie = false;
    core.pad(crate::gamepad::Pad::Listen, true);
    core.pad(crate::gamepad::Pad::Listen, false);
    assert_eq!(core.speaker.last_played(), None);
}

/// `s0` done with an answer not heard, as in `waiting`, walkie talkie on.
fn told_core() -> Core {
    let (mut core, _) = waiting();
    let turn = core.state.sessions["s0"].since;
    core.speaker.made("s0", turn);
    core.tick();
    core
}

#[test]
fn the_roll_call_puts_who_needs_you_first() {
    let mut core = pill_core(4);
    core.cfg.walkie = true;
    let set = |core: &mut Core, id: &str, status| core.state.sessions.get_mut(id).unwrap().status = status;
    set(&mut core, "s0", Status::Working);
    set(&mut core, "s1", Status::Done);
    set(&mut core, "s2", Status::NeedsInput);
    set(&mut core, "s3", Status::Idle);
    assert_eq!(core.roll_call_text(), "p2 needs you. p1 is done. p0 is working.");
    for s in core.state.sessions.values_mut() {
        s.status = Status::Idle;
    }
    assert_eq!(core.roll_call_text(), "Nobody is at work.");
}

#[test]
fn with_nobody_to_answer_talking_starts_a_new_agent_where_the_last_one_works() {
    let mut core = pill_core(2);
    core.cfg.walkie = true;
    assert!(core.talk_target().is_none());
    let origin = crate::session::Origin { kitty_listen_on: Some("unix:/kitty-1".into()), ..Default::default() };
    let payload = serde_json::json!({ "session_id": "s1", "cwd": "/src/fox", "hook_event_name": "UserPromptSubmit", "prompt": "hi" });
    core.hook(HookMsg { origin, payload, ts: now_ms(), takes_messages: false });
    let launch = core.new_agent("add a test");
    assert_eq!(launch.dir, core.state.sessions["s1"].cwd);
    assert_eq!(launch.kitty.as_deref(), Some("unix:/kitty-1"));
    assert!(launch.prompt.ends_with(": add a test"));
    core.cfg.new_agent_dir = Some("/src/owl".into());
    assert_eq!(core.new_agent("x").dir, "/src/owl");
    // Not live: nothing is started, but it went.
    assert!(core.reply(crate::overlay::walkie::NEW_AGENT, "add a test"));
}

#[test]
fn a_new_agent_is_not_started_with_nothing_said() {
    let mut core = pill_core(0);
    core.cfg.walkie = true;
    assert!(!core.reply(crate::overlay::walkie::NEW_AGENT, "  "));
}

#[test]
fn a_new_agent_opens_in_the_terminal_the_last_session_ran_in() {
    let mut core = pill_core(1);
    core.cfg.walkie = true;
    let iterm = crate::session::Origin { iterm_session_id: Some("w0t1p0:abc".into()), ..Default::default() };
    let payload = serde_json::json!({ "session_id": "s0", "hook_event_name": "UserPromptSubmit", "prompt": "hi" });
    core.hook(HookMsg { origin: iterm, payload: payload.clone(), ts: now_ms(), takes_messages: false });
    assert!(core.new_agent("x").iterm);
    let kitty = crate::session::Origin { kitty_listen_on: Some("unix:/kitty-1".into()), ..Default::default() };
    core.hook(HookMsg { origin: kitty, payload, ts: now_ms(), takes_messages: false });
    let launch = core.new_agent("x");
    assert!(!launch.iterm);
    assert_eq!(launch.kitty.as_deref(), Some("unix:/kitty-1"));
}

/// An ear that has heard each of these: seconds at a level.
fn ear(heard: &[(f32, i16)]) -> crate::ear::Ear {
    let mut ear = crate::ear::Ear::new(std::path::Path::new("/nowhere/talk.wav"));
    for &(n, level) in heard {
        ear.hear(&crate::ear::tests::secs(n, level));
    }
    ear
}

fn secs(n: f32) -> std::time::Duration {
    std::time::Duration::from_secs_f32(n)
}

#[test]
fn the_animal_calls_once_the_microphone_is_live() {
    for hands_free in [true, false] {
        let silent = ear(&[(1.0, 0)]);
        assert_eq!(step(hands_free, secs(1.9), None, &silent), Step::Wait);
        assert_eq!(step(hands_free, secs(2.0), None, &silent), Step::Call);
        assert_eq!(step(hands_free, secs(0.1), None, &ear(&[(0.1, 3)])), Step::Call);
    }
}

#[test]
fn a_hands_free_reply_sends_itself() {
    let called = Some(secs(4.0));
    let pause = ear(&[(1.0, 5000), (2.4, 0)]);
    assert_eq!(step(true, secs(5.0), called, &pause), Step::Wait);
    let done = ear(&[(1.0, 5000), (2.5, 0)]);
    assert_eq!(step(true, secs(5.0), called, &done), Step::Send);
    assert_eq!(step(false, secs(5.0), called, &done), Step::Wait);
}

#[test]
fn a_hands_free_reply_with_nothing_said_is_dropped() {
    let nothing = ear(&[(6.0, 200)]);
    assert_eq!(step(true, secs(6.5), Some(secs(5.9)), &nothing), Step::Wait);
    assert_eq!(step(true, secs(6.5), Some(secs(6.0)), &nothing), Step::Drop);
    assert_eq!(step(false, secs(6.5), Some(secs(6.0)), &nothing), Step::Wait);
    // Still talking.
    assert_eq!(step(true, secs(9.0), Some(secs(8.0)), &ear(&[(8.0, 5000)])), Step::Wait);
}

/// `told_core`, with the headset on.
fn worn_core() -> Core {
    let mut core = told_core();
    core.cfg.headset = true;
    core
}

#[test]
fn an_answer_waiting_gives_a_double_tap_a_use() {
    let mut core = worn_core();
    assert_eq!(core.headset_uses(), Uses { play: true, ..Uses::default() });
    core.cfg.read_aloud = false;
    assert_eq!(core.headset_uses(), Uses::default());
}

#[test]
fn an_answer_just_heard_can_be_answered_for_a_minute() {
    let mut core = worn_core();
    let ago = |s: u64| Some(std::time::Instant::now() - std::time::Duration::from_secs(s));
    core.walkie.heard_at = ago(0);
    assert!(core.headset_uses().reply);
    core.walkie.heard_at = ago(59);
    assert!(core.headset_uses().reply);
    core.walkie.heard_at = ago(60);
    assert!(!core.headset_uses().reply);
    core.walkie.heard_at = ago(0);
    core.cfg.walkie = false;
    assert!(!core.headset_uses().reply);
}

#[test]
fn the_headset_turned_off_has_no_uses() {
    let mut core = worn_core();
    core.walkie.heard_at = Some(std::time::Instant::now());
    core.cfg.headset = false;
    assert_eq!(core.headset_uses(), Uses::default());
    core.headset(Tap::Play);
    assert_eq!(core.speaker.last_played(), None);
}

#[test]
fn a_double_tap_plays_the_answer_waiting() {
    let mut core = worn_core();
    core.headset(Tap::Previous);
    core.headset(Tap::Next);
    assert_eq!(core.speaker.last_played(), None);
    core.headset(Tap::Play);
    assert_eq!(core.speaker.last_played(), Some("s0"));
    assert_ne!(core.state.sessions["s0"].speech, Some(Speech::Unheard));
}

#[test]
fn a_reply_that_went_ends_the_minute() {
    let mut core = worn_core();
    core.walkie.heard_at = Some(std::time::Instant::now());
    assert!(!core.reply("s0", ""));
    assert!(core.walkie.heard_at.is_some(), "it can be tried again");
    assert!(core.reply("s0", "commit it"));
    assert!(core.walkie.heard_at.is_none());
}

#[cfg(unix)]
#[test]
fn an_answer_playing_can_be_stopped_and_answered() {
    let mut core = worn_core();
    core.speaker.plays("s0");
    core.tick();
    assert!(core.walkie.heard_at.is_some());
    let uses = core.headset_uses();
    assert!(uses.stop && uses.reply);
    core.headset(Tap::Play);
    assert!(!core.speaker.playing());
    assert!(core.headset_uses().reply, "stopped, it can still be answered");
    // The roll call is nobody's answer.
    core.walkie.heard_at = None;
    core.speaker.plays("@roll-call");
    core.tick();
    let uses = core.headset_uses();
    assert!(uses.stop && !uses.reply);
}

#[cfg(unix)]
#[test]
fn a_tap_before_the_call_sends_nothing_yet() {
    let mut core = worn_core();
    core.cfg.transcribe_url = "http://127.0.0.1:9/none".into();
    core.walkie.records("s0", ear(&[(0.5, 0)]), std::time::Instant::now());
    for tap in [Tap::Previous, Tap::Play] {
        core.headset(tap);
        assert_eq!(core.walkie.called_and_spoke(), Some((false, false)), "still recording");
    }
    assert!(core.headset_uses().send, "the music does not get it either");
    core.walkie.records("s0", ear(&[(0.1, 3)]), std::time::Instant::now());
    core.tick_walkie();
    assert_eq!(core.walkie.called_and_spoke(), Some((true, false)));
    core.headset(Tap::Play);
    assert!(!core.walkie.recording());
}

#[cfg(unix)]
#[test]
fn with_no_call_to_hear_what_was_said_early_counts() {
    let said_early = || ear(&[(0.5, 5000)]);
    let mut core = worn_core();
    core.walkie.records("s0", said_early(), std::time::Instant::now());
    core.tick_walkie();
    assert_eq!(core.walkie.called_and_spoke(), Some((true, false)));
    core.muted = true;
    core.walkie.records("s0", said_early(), std::time::Instant::now());
    core.tick_walkie();
    assert_eq!(core.walkie.called_and_spoke(), Some((true, true)));
}
