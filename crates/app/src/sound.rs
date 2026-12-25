use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use rodio::{Decoder, DeviceSinkBuilder, Player};

pub const EXTENSIONS: [&str; 7] = ["mp3", "wav", "ogg", "oga", "flac", "m4a", "aac"];

#[derive(Default)]
pub struct SoundPlayer {
    playing: Arc<AtomicBool>,
}

impl SoundPlayer {
    pub fn play(&self, path: PathBuf) {
        if self.playing.swap(true, Ordering::AcqRel) {
            eprintln!("Skipped the alert sound because another one is still playing.");
            return;
        }
        let playing = Arc::clone(&self.playing);
        thread::spawn(move || {
            if let Err(error) = play_to_end(&path) {
                eprintln!("Failed to play {}: {error:#}", path.display());
            }
            playing.store(false, Ordering::Release);
        });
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
