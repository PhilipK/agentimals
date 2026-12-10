use super::*;

fn prompt(id: &str) -> HookMsg {
    let payload = serde_json::json!({ "session_id": id, "hook_event_name": "UserPromptSubmit", "prompt": "go on" });
    HookMsg { origin: Default::default(), payload, ts: now_ms(), takes_messages: false }
}

/// Two sessions, `s0` done with its answer made into audio, `s1` at work.
fn told() -> Core {
    let mut core = pill_core(2);
    core.cfg.read_aloud = true;
    let s0 = core.state.sessions.get_mut("s0").unwrap();
    s0.status = Status::Done;
    let turn = s0.since;
    core.speaker.made("s0", turn);
    core.tick();
    core
}

#[test]
fn an_answer_made_into_audio_waits_to_be_heard() {
    let core = told();
    assert_eq!(core.state.sessions["s0"].speech, Some(Speech::Unheard));
    assert_eq!(core.state.sessions["s1"].speech, None);
    // The drawn copies know too.
    assert_eq!(core.cast().iter().find(|s| s.id == "s0").unwrap().speech, Some(Speech::Unheard));
}

#[test]
fn the_speaker_takes_the_place_of_the_bubble() {
    let mut core = told();
    core.cfg.messages = true;
    core.expanded = true;
    let rows = placed(&core);
    let (bx, by) = rows[0].bubble;
    assert_eq!(core.hit(bx as f64, by as f64), Some(Target::Listen("s0".into())));
    // One at work has the bubble.
    let (bx, by) = rows[1].bubble;
    assert_eq!(core.hit(bx as f64, by as f64), Some(Target::Message("s1".into())));
}

fn flashed(core: &Core) -> Option<&str> {
    core.flash.as_ref().map(|f| &*f.1)
}

#[test]
fn listen_plays_what_was_not_heard_then_the_last_again() {
    let mut core = told();
    core.listen();
    assert_eq!(core.speaker.last_played(), Some("s0"));
    assert_ne!(core.state.sessions["s0"].speech, Some(Speech::Unheard));
    // Nothing new: the last one again, not an error.
    core.listen();
    assert_eq!(flashed(&core), None);
}

#[test]
fn listen_says_why_there_is_nothing_to_hear() {
    let mut core = pill_core(1);
    core.cfg.read_aloud = true;
    core.listen();
    assert_eq!(flashed(&core), Some("nothing to hear"));
    let mut core = told();
    core.cfg.read_aloud = false;
    core.listen();
    assert_eq!(flashed(&core), Some("read aloud is off"));
    assert_eq!(core.speaker.last_played(), None);
}

#[test]
fn a_new_prompt_throws_the_answer_away() {
    let mut core = told();
    core.hook(prompt("s0"));
    assert_eq!(core.state.sessions["s0"].speech, None);
    assert_eq!(core.speaker.state("s0"), None);
}

#[test]
fn turning_it_off_forgets_every_answer() {
    let mut core = told();
    core.speaker.clear();
    core.speech_changed();
    assert_eq!(core.state.sessions["s0"].speech, None);
}

fn hook(id: &str, name: &str, answer: Option<&str>) -> HookMsg {
    let mut payload = serde_json::json!({ "session_id": id, "hook_event_name": name, "prompt": "go" });
    if let Some(answer) = answer {
        payload["last_assistant_message"] = answer.into();
    }
    HookMsg { origin: Default::default(), payload, ts: now_ms(), takes_messages: false }
}

/// What a finished turn of `s0` would have read.
fn said(core: &mut Core, answer: Option<&str>) -> Option<String> {
    let msg = hook("s0", "Stop", answer);
    let at = msg.ts;
    core.hook(msg);
    core.take_said("s0", answer, at)
}

#[test]
fn what_a_turn_says_takes_the_place_of_its_answer() {
    let mut core = pill_core(1);
    core.cfg.read_aloud = true;
    core.hook(hook("s0", "UserPromptSubmit", None));
    core.say("s0", "Fixed it, and the tests pass.".into());
    assert_eq!(said(&mut core, Some("## Done\n```diff\n...```")).as_deref(), Some("Fixed it, and the tests pass."));
    // Used once: the next turn without one has its answer read.
    core.hook(hook("s0", "UserPromptSubmit", None));
    assert_eq!(said(&mut core, Some("Second answer.")).as_deref(), Some("Second answer."));
}

#[test]
fn what_an_unfinished_turn_said_is_forgotten_with_the_next_prompt() {
    let mut core = pill_core(1);
    core.cfg.read_aloud = true;
    core.say("s0", "Old news.".into());
    assert!(core.spoken.contains_key("s0"));
    core.hook(hook("s0", "UserPromptSubmit", None));
    assert!(!core.spoken.contains_key("s0"));
}

#[test]
fn nothing_is_kept_to_say_while_reading_aloud_is_off() {
    let mut core = pill_core(1);
    core.say("s0", "Hi.".into());
    assert!(core.spoken.is_empty());
}

#[test]
fn demo_cores_never_ask_a_server() {
    let mut core = pill_core(1);
    core.cfg.read_aloud = true;
    let payload = serde_json::json!({
        "session_id": "s0", "hook_event_name": "Stop", "last_assistant_message": "All done."
    });
    core.hook(HookMsg { origin: Default::default(), payload, ts: now_ms(), takes_messages: false });
    assert_eq!(core.state.sessions["s0"].status, Status::Done);
    assert_eq!(core.speaker.state("s0"), None);
}
