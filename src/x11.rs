//! X11 calls GPUI lacks: hide to tray, show again and read the work area.

use x11rb::{
    connection::Connection,
    protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, MapState, UnmapNotifyEvent, Window,
        UNMAP_NOTIFY_EVENT,
    },
    rust_connection::RustConnection,
};

/// The main window, remembered because a hidden one leaves the client list.
static MAIN: std::sync::OnceLock<Window> = std::sync::OnceLock::new();

fn connect() -> Option<(RustConnection, Window)> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    Some((connection, root))
}

fn atom(connection: &RustConnection, name: &str) -> Option<u32> {
    Some(connection.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
}

fn cardinals(connection: &RustConnection, window: Window, name: &str) -> Vec<u32> {
    atom(connection, name)
        .and_then(|property| {
            connection
                .get_property(false, window, property, AtomEnum::ANY, 0, 4096)
                .ok()?
                .reply()
                .ok()
        })
        .and_then(|reply| reply.value32().map(Iterator::collect))
        .unwrap_or_default()
}

/// Waits until the server has handled every request sent so far. The connection is dropped
/// right after, and a server may discard requests still pending from a closed client.
fn sync(connection: &RustConnection) -> Option<()> {
    connection.get_input_focus().ok()?.reply().ok().map(drop)
}

fn main_window(connection: &RustConnection, root: Window) -> Option<Window> {
    if let Some(window) = MAIN.get() {
        return Some(*window);
    }
    let title = atom(connection, "_NET_WM_NAME")?;
    let found = cardinals(connection, root, "_NET_CLIENT_LIST")
        .into_iter()
        .find(|&window| {
            cardinals(connection, window, "_NET_WM_PID").first() == Some(&std::process::id())
                && connection
                    .get_property(false, window, title, AtomEnum::ANY, 0, 64)
                    .ok()
                    .and_then(|cookie| cookie.reply().ok())
                    .is_some_and(|reply| reply.value == b"Radiocove")
        })?;
    Some(*MAIN.get_or_init(|| found))
}

/// Withdraws the main window. False when it could not be done.
pub fn hide() -> bool {
    let hidden = || {
        let (connection, root) = connect()?;
        let window = main_window(&connection, root)?;
        connection.unmap_window(window).ok()?;
        // ICCCM: tell the window manager the window was withdrawn.
        let event = UnmapNotifyEvent {
            response_type: UNMAP_NOTIFY_EVENT,
            sequence: 0,
            event: root,
            window,
            from_configure: false,
        };
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        connection.send_event(false, root, mask, event).ok()?;
        sync(&connection)?;
        // Some window managers ignore the withdraw and keep the window listed; put it back
        // then, so the caller falls back to a plain minimize or close.
        for _ in 0..30 {
            if !cardinals(&connection, root, "_NET_CLIENT_LIST").contains(&window) {
                return Some(());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        connection.map_window(window).ok()?;
        sync(&connection);
        None
    };
    hidden().is_some()
}

/// Maps the main window again and asks the window manager to focus it.
pub fn show() {
    let shown = || {
        let (connection, root) = connect()?;
        let window = main_window(&connection, root)?;
        let attributes = connection.get_window_attributes(window).ok()?.reply().ok()?;
        if attributes.map_state == MapState::UNMAPPED {
            connection.map_window(window).ok()?;
        }
        let active = atom(&connection, "_NET_ACTIVE_WINDOW")?;
        // Source 2 (pager): the request comes from a direct user action.
        let event = ClientMessageEvent::new(32, window, active, [2, 0, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        connection.send_event(false, root, mask, event).ok()?;
        sync(&connection)
    };
    let _ = shown();
}

/// `_NET_WORKAREA` of the first desktop: x, y, width, height.
pub fn work_area() -> Option<(f32, f32, f32, f32)> {
    let (connection, root) = connect()?;
    match cardinals(&connection, root, "_NET_WORKAREA").as_slice() {
        &[x, y, width, height, ..] => Some((x as f32, y as f32, width as f32, height as f32)),
        _ => None,
    }
}

/// Window class of every Radiocove window; the desktop entry is named after it.
pub const APP_ID: &str = "dev.xacnio.radiocove";

/// The dock needs a desktop entry for the name and icon; a bare binary writes its own.
pub fn register_desktop_entry() {
    let system = format!("/usr/share/applications/{APP_ID}.desktop");
    let (Some(data), Ok(program)) = (dirs::data_dir(), std::env::current_exe()) else {
        return;
    };
    if std::path::Path::new(&system).exists() {
        return;
    }
    let icon = data.join(format!("icons/hicolor/128x128/apps/{APP_ID}.png"));
    let entry = data.join(format!("applications/{APP_ID}.desktop"));
    let exec = program
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%");
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=Radiocove\nComment=Internet radio\n\
         Exec=\"{exec}\"\nIcon={}\nTerminal=false\nCategories=AudioVideo;Audio;\n\
         StartupWMClass={APP_ID}\n",
        icon.display()
    );
    let write = |path: &std::path::Path, bytes: &[u8]| {
        if std::fs::read(path).is_ok_and(|old| old == bytes) {
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, bytes);
    };
    write(&icon, include_bytes!("../assets/app/128x128.png"));
    write(&entry, content.as_bytes());
}
