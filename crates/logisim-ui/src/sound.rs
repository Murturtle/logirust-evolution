//! Sound output of the Buzzer (`Buzzer.Data.threadFunc`'s `Clip` loop).
//!
//! DEVIATION: Java plays through `javax.sound`; here the one-second buffer the Java thread
//! builds is looped into a system player (`aplay`, or `pw-play`) through a pipe. Without one of
//! them the Buzzer stays silent.

use crate::state::Shared;
use logisim_core::std::dotmatrix::{buzzer_samples, BuzzerState, Waveform};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

struct Player {
    state: BuzzerState,
    child: Child,
    stop: Arc<AtomicBool>,
}

impl Player {
    fn start(state: &BuzzerState) -> Option<Player> {
        let (rate, buf) = buzzer_samples(state)?;
        let candidates: [(&str, Vec<String>); 2] = [
            (
                "aplay",
                vec![
                    "-q".into(),
                    "-t".into(),
                    "raw".into(),
                    "-f".into(),
                    "S16_LE".into(),
                    "-c".into(),
                    "2".into(),
                    "-r".into(),
                    rate.to_string(),
                    "-".into(),
                ],
            ),
            (
                "pw-play",
                vec![
                    "--format".into(),
                    "s16".into(),
                    "--rate".into(),
                    rate.to_string(),
                    "--channels".into(),
                    "2".into(),
                    "-".into(),
                ],
            ),
        ];
        for (cmd, args) in candidates {
            let Ok(mut child) = Command::new(cmd)
                .args(&args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            else {
                continue;
            };
            let mut stdin = child.stdin.take()?;
            let stop = Arc::new(AtomicBool::new(false));
            let stop2 = stop.clone();
            std::thread::Builder::new()
                .name("Sound Thread".into())
                .spawn(move || {
                    while !stop2.load(Ordering::Relaxed) {
                        if stdin.write_all(&buf).is_err() {
                            break;
                        }
                    }
                })
                .ok()?;
            return Some(Player {
                state: state.clone(),
                child,
                stop,
            });
        }
        None
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts, restarts and stops the players so they follow the Buzzers of the simulation.
#[derive(Default)]
pub struct Sound {
    players: HashMap<Vec<u32>, Player>,
}

impl Sound {
    pub fn update(&mut self, editor: &Shared) {
        let mut wanted = Vec::new();
        {
            let Ok(s) = editor.try_borrow() else { return };
            s.sim.collect_buzzers(&mut Vec::new(), &mut wanted);
        }
        let mut seen = Vec::new();
        for (key, st) in wanted {
            if !st.on {
                continue;
            }
            seen.push(key.clone());
            let same = self
                .players
                .get(&key)
                .is_some_and(|p| p.state == st && st.waveform != Waveform::Noise);
            if same {
                continue;
            }
            if let Some(old) = self.players.remove(&key) {
                old.stop();
            }
            if let Some(p) = Player::start(&st) {
                self.players.insert(key, p);
            }
        }
        let gone: Vec<Vec<u32>> = self
            .players
            .keys()
            .filter(|k| !seen.contains(k))
            .cloned()
            .collect();
        for k in gone {
            if let Some(p) = self.players.remove(&k) {
                p.stop();
            }
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        for (_, p) in self.players.drain() {
            p.stop();
        }
    }
}
