use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use rodio::{Decoder, DeviceSinkBuilder, Player};

pub const EXTENSIONS: [&str; 7] = ["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac"];

#[derive(Default)]
pub struct SoundPlayer {
    playing: Mutex<Option<JoinHandle<()>>>,
}

impl SoundPlayer {
    pub fn play(&self, path: PathBuf) {
        let mut playing = self.playing.lock().expect("no holder of this lock panics");
        if playing.as_ref().is_some_and(|sound| !sound.is_finished()) {
            eprintln!("Skipped the alert sound because another one is still playing.");
            return;
        }
        *playing = Some(thread::spawn(move || {
            if let Err(error) = play_to_end(&path) {
                eprintln!("Failed to play {}: {error:#}", path.display());
            }
        }));
    }
}

fn play_to_end(path: &Path) -> anyhow::Result<()> {
    let sound = Decoder::try_from(File::open(path)?)?;
    let mut device = DeviceSinkBuilder::open_default_sink()?;
    device.log_on_drop(false);
    let player = Player::connect_new(device.mixer());
    player.append(sound);
    player.sleep_until_end();
    Ok(())
}
