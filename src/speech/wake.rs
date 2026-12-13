//! A Bluetooth headset sleeps while nothing plays, and misses the first words as it wakes up.
//! Whether the default output is one that sleeps, as PipeWire tells it.

/// Whether sound played now goes to a Bluetooth headset that has to wake up for it.
#[cfg(target_os = "linux")]
pub fn headset_sleeps() -> bool {
    let mut cmd = std::process::Command::new("pw-dump");
    cmd.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    cmd.output().is_ok_and(|out| sleeps(&out.stdout))
}

/// Whether the default output in what `pw-dump` prints is a Bluetooth one that plays nothing.
fn sleeps(dump: &[u8]) -> bool {
    let all: serde_json::Value = serde_json::from_slice(dump).unwrap_or_default();
    let objects = || all.as_array().into_iter().flatten();
    let default = objects()
        .filter(|o| o["props"]["metadata.name"] == "default")
        .filter_map(|o| o["metadata"].as_array())
        .flatten()
        .find(|entry| entry["key"] == "default.audio.sink")
        .and_then(|entry| entry["value"]["name"].as_str());
    let Some(default) = default else { return false };
    objects()
        .map(|o| &o["info"])
        .find(|info| info["props"]["node.name"] == default)
        .is_some_and(|info| info["props"]["device.api"] == "bluez5" && info["state"] != "running")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `pw-dump` tells of a default output of `kind` in `state`, beside one that plays.
    fn dump(kind: &str, state: &str) -> String {
        format!(
            r#"[{{"type":"PipeWire:Interface:Node","info":{{"state":"running","props":{{"node.name":"hdmi","device.api":"alsa"}}}}}},
                {{"type":"PipeWire:Interface:Node","info":{{"state":"{state}","props":{{"node.name":"out","device.api":"{kind}"}}}}}},
                {{"type":"PipeWire:Interface:Metadata","props":{{"metadata.name":"settings"}},"metadata":[]}},
                {{"type":"PipeWire:Interface:Metadata","props":{{"metadata.name":"default"}},"metadata":[
                    {{"subject":0,"key":"default.audio.sink","type":"Spa:String:JSON","value":{{"name":"out"}}}}]}}]"#
        )
    }

    #[test]
    fn only_a_bluetooth_output_that_plays_nothing_sleeps() {
        assert!(sleeps(dump("bluez5", "suspended").as_bytes()));
        assert!(sleeps(dump("bluez5", "idle").as_bytes()));
        assert!(!sleeps(dump("bluez5", "running").as_bytes()));
        assert!(!sleeps(dump("alsa", "suspended").as_bytes()));
        assert!(!sleeps(b"") && !sleeps(b"[]"));
    }
}
