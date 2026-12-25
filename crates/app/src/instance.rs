use std::fs::{self, File, TryLockError};
use std::io;
use std::path::Path;
use std::thread;
use std::time::Duration;

use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{GenericFilePath, ListenerOptions, Name, Stream};

pub struct Instance {
    lock: File,
    listener: LocalSocketListener,
}

impl Instance {
    pub fn claim(directory: &Path) -> anyhow::Result<Option<Self>> {
        fs::create_dir_all(directory)?;
        let lock = File::create(directory.join("instance.lock"))?;
        match lock.try_lock() {
            Ok(()) => {
                let listener = ListenerOptions::new()
                    .name(socket_name(directory)?)
                    .try_overwrite(true)
                    .create_sync()?;
                Ok(Some(Self { lock, listener }))
            }
            Err(TryLockError::WouldBlock) => {
                raise_running_instance(directory)?;
                Ok(None)
            }
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    pub fn on_second_launch(self, raise: impl Fn() + Send + 'static) {
        thread::spawn(move || {
            let Self { lock: _held, listener } = self;
            for connection in listener.incoming() {
                match connection {
                    Ok(_) => raise(),
                    Err(error) => eprintln!("Failed to answer a second launch: {error}"),
                }
            }
        });
    }
}

fn raise_running_instance(directory: &Path) -> io::Result<()> {
    const ATTEMPTS: usize = 40;
    let mut result = Ok(());
    for _ in 0..ATTEMPTS {
        result = Stream::connect(socket_name(directory)?).map(drop);
        if result.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    result
}

#[cfg(unix)]
fn socket_name(directory: &Path) -> io::Result<Name<'static>> {
    directory.join("instance.sock").to_fs_name::<GenericFilePath>()
}

#[cfg(windows)]
fn socket_name(_directory: &Path) -> io::Result<Name<'static>> {
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!(r"\\.\pipe\{}-{user}", crate::identity::IDENTITY.app_id).to_fs_name::<GenericFilePath>()
}
