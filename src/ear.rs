//! Listening along while the user is recorded: when the microphone is live, and when the user has
//! stopped talking.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Samples a second, as `walkie::record` asks for.
const RATE: u64 = 16_000;

/// Sound is looked at this many samples at a time: a tenth of a second.
const WINDOW: u64 = RATE / 10;

/// A window whose loudest sample is this loud has the user talking in it. Earbuds in a quiet room
/// stay below 1,100.
const LOUD: u16 = 1500;

/// How long the animal's call may be heard by the microphone, in samples.
const CALL: u64 = RATE;

/// The bytes `pw-record` writes ahead of the sound.
const HEADER: usize = 44;

/// Follows a recording as its file grows: 16 bit samples, mono. Time is counted in samples.
pub struct Ear {
    path: PathBuf,
    file: Option<File>,
    /// Bytes of the header still to come.
    header: usize,
    /// The first half of a sample whose second half is not written yet.
    half: Option<u8>,
    heard: u64,
    /// The loudest sample of the window so far.
    peak: u16,
    live: bool,
    /// The end of the last window the user talked in.
    talked: Option<u64>,
    /// Windows that start before this have the call in them.
    call_until: u64,
}

impl Ear {
    /// Listen along to the recording going into `path`, which need not be there yet.
    pub fn new(path: &Path) -> Ear {
        Ear {
            path: path.to_path_buf(),
            file: None,
            header: HEADER,
            half: None,
            heard: 0,
            peak: 0,
            live: false,
            talked: None,
            call_until: 0,
        }
    }

    /// Take in what was recorded since the last time.
    pub fn poll(&mut self) {
        if self.file.is_none() {
            self.file = File::open(&self.path).ok();
        }
        let mut bytes: Vec<u8> = self.half.take().into_iter().collect();
        if let Some(file) = &mut self.file {
            // What was read before an error still counts.
            let _ = file.read_to_end(&mut bytes);
        }
        let header = self.header.min(bytes.len());
        self.header -= header;
        let (pairs, half) = bytes[header..].as_chunks::<2>();
        self.half = half.first().copied();
        let samples: Vec<i16> = pairs.iter().map(|&b| i16::from_le_bytes(b)).collect();
        self.hear(&samples);
    }

    pub(crate) fn hear(&mut self, samples: &[i16]) {
        for sample in samples {
            self.heard += 1;
            self.live |= *sample != 0;
            self.peak = self.peak.max(sample.unsigned_abs());
            if self.heard.is_multiple_of(WINDOW) {
                let peak = std::mem::take(&mut self.peak);
                if peak >= LOUD && self.heard - WINDOW >= self.call_until {
                    self.talked = Some(self.heard);
                }
            }
        }
    }

    /// The animal calls now: what came before it and the call itself are not the user talking.
    pub fn called(&mut self) {
        self.talked = None;
        self.call_until = self.heard + CALL;
    }

    /// Whether the microphone gives sound. One still being switched on gives digital silence.
    pub fn live(&self) -> bool {
        self.live
    }

    /// Whether the user said something since the call.
    pub fn spoke(&self) -> bool {
        self.talked.is_some()
    }

    /// How long the user has been quiet after saying something.
    pub fn quiet(&self) -> Duration {
        Duration::from_millis(self.talked.map_or(0, |at| (self.heard - at) * 1000 / RATE))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `n` seconds of samples that swing between `level` and `-level`.
    pub(crate) fn secs(n: f32, level: i16) -> Vec<i16> {
        (0..(n * RATE as f32).round() as usize).map(|i| if i % 2 == 0 { level } else { -level }).collect()
    }

    fn ear() -> Ear {
        Ear::new(Path::new("/nowhere/talk.wav"))
    }

    #[test]
    fn digital_silence_is_not_a_live_microphone() {
        let mut ear = ear();
        ear.hear(&secs(1.0, 0));
        assert!(!ear.live());
        ear.hear(&secs(0.1, 3));
        assert!(ear.live() && !ear.spoke());
    }

    #[test]
    fn speech_then_silence_is_counted() {
        let mut ear = ear();
        ear.hear(&secs(1.0, 5000));
        ear.hear(&secs(2.5, 200));
        assert!(ear.spoke());
        assert_eq!(ear.quiet(), Duration::from_millis(2500));
        ear.hear(&secs(0.1, 5000));
        assert_eq!(ear.quiet(), Duration::ZERO);
    }

    #[test]
    fn background_noise_is_not_speech() {
        let mut ear = ear();
        ear.hear(&secs(3.0, 1100));
        assert!(ear.live() && !ear.spoke());
        assert_eq!(ear.quiet(), Duration::ZERO);
    }

    #[test]
    fn the_call_is_not_the_user() {
        let mut ear = ear();
        // A click as the microphone comes on is not either.
        ear.hear(&secs(0.1, 8000));
        ear.called();
        assert!(!ear.spoke());
        ear.hear(&secs(0.9, 8000));
        assert!(!ear.spoke());
        ear.hear(&secs(0.5, 8000));
        assert!(ear.spoke());
    }

    #[test]
    fn a_file_is_taken_in_as_it_grows() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("agentimals-ear-{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut ear = Ear::new(&path);
        ear.poll();
        assert!(!ear.live(), "not there yet");
        let mut file = std::fs::File::create(&path).unwrap();
        // The header is not sound, however loud its bytes.
        file.write_all(&[0x7f; 20]).unwrap();
        ear.poll();
        assert!(!ear.live());
        let loud: Vec<u8> = secs(1.5, 5000).iter().flat_map(|s| s.to_le_bytes()).collect();
        file.write_all(&[0x7f; 24]).unwrap();
        file.write_all(&loud[..16_001]).unwrap();
        ear.poll();
        assert!(ear.live() && ear.spoke());
        assert_eq!(ear.heard, 8_000);
        file.write_all(&loud[16_001..]).unwrap();
        ear.poll();
        assert_eq!(ear.heard, 24_000);
        assert_eq!(ear.quiet(), Duration::ZERO);
        let _ = std::fs::remove_file(&path);
    }
}
