use super::*;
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
