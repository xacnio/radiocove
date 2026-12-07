//! One running copy: a second launch asks the first to show itself and exits.

use tokio::runtime::Handle;

/// Waits out the previous process after an update restart.
fn attempts() -> u32 {
    if std::env::var_os(crate::update::RELAUNCH).is_some() {
        std::env::remove_var(crate::update::RELAUNCH);
        50
    } else {
        1
    }
}

#[cfg(windows)]
pub fn acquire(runtime: &Handle, show: async_channel::Sender<()>) -> bool {
    use std::io::Write;
    use tokio::net::windows::named_pipe::ServerOptions;

    let user = std::env::var("USERNAME").unwrap_or_default();
    let name = format!(r"\\.\pipe\{}-{user}", crate::shared::APP_ID);
    let _context = runtime.enter();
    let mut server = None;
    for attempt in (0..attempts()).rev() {
        server = ServerOptions::new().first_pipe_instance(true).create(&name).ok();
        if server.is_some() || attempt == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let Some(mut server) = server else {
        // Lets the first instance take the foreground.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX) };
        let signalled = std::fs::OpenOptions::new()
            .write(true)
            .open(&name)
            .and_then(|mut pipe| pipe.write_all(b"show"));
        return signalled.is_err();
    };
    runtime.spawn(async move {
        loop {
            if server.connect().await.is_err() {
                break;
            }
            let Ok(next) = ServerOptions::new().create(&name) else {
                break;
            };
            server = next;
            if show.send(()).await.is_err() {
                break;
            }
        }
    });
    true
}

#[cfg(unix)]
pub fn acquire(runtime: &Handle, show: async_channel::Sender<()>) -> bool {
    use std::os::unix::net::{UnixListener, UnixStream};

    let Some(directory) = dirs::runtime_dir().or_else(crate::shared::cache_directory) else {
        return true;
    };
    let _ = std::fs::create_dir_all(&directory);
    let path = directory.join(format!("{}.sock", crate::shared::APP_ID));
    for attempt in (0..attempts()).rev() {
        if UnixStream::connect(&path).is_err() {
            break;
        }
        if attempt == 0 {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        return true;
    };
    let _context = runtime.enter();
    let listener = listener
        .set_nonblocking(true)
        .and_then(|()| tokio::net::UnixListener::from_std(listener));
    if let Ok(listener) = listener {
        runtime.spawn(async move {
            while listener.accept().await.is_ok() {
                if show.send(()).await.is_err() {
                    break;
                }
            }
        });
    }
    true
}
