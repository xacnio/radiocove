//! Logo search: Google images only answers real browsers, so a hidden WebView reads the results.

use std::{sync::Arc, time::Duration};

use gpui::{prelude::*, *};
use image::RgbaImage;

use crate::{shared, Radio};

/// `source` is a URL or `data:` URI.
#[derive(Clone)]
pub struct Found {
    pub url: String,
    pub image: ImageSource,
}

const EXTRACT: &str = r#"
    Array.from(document.querySelectorAll('img[id^="dimg_"]'))
        .filter(img => {
            const w = parseInt(img.getAttribute('width') || img.naturalWidth || 0, 10);
            const h = parseInt(img.getAttribute('height') || img.naturalHeight || 0, 10);
            return w >= 100 && h >= 100;
        })
        .map(img => img.src)
        .filter(s => s && ((s.startsWith('data:image') && s.length > 1000) || s.startsWith('https://')))
        .slice(0, 30)
"#;

#[cfg(any(windows, target_os = "macos"))]
struct Host(raw_window_handle::RawWindowHandle);

#[cfg(any(windows, target_os = "macos"))]
impl raw_window_handle::HasWindowHandle for Host {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.0) })
    }
}

fn address(query: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    format!("https://www.google.com/search?q={encoded}&udm=2&imgar=s&hl=tr")
}

/// Scrolls further on every attempt so lazy results load, and keeps the largest set seen.
fn script(attempt: u32) -> String {
    format!("window.scrollTo(0, {}); {EXTRACT}", attempt * 1200)
}

const ATTEMPTS: u32 = 20;
const ENOUGH: usize = 10;

fn keep(found: &mut Vec<String>, result: &str) {
    if let Ok(images) = serde_json::from_str::<Vec<String>>(result) {
        if images.len() > found.len() {
            *found = images;
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
async fn scrape(
    query: &str,
    handle: raw_window_handle::RawWindowHandle,
    cx: &mut AsyncWindowContext,
) -> Vec<String> {
    use gpui_component::wry;

    #[cfg(windows)]
    let popup = {
        let popup = crate::browser::native::surface::Popup::create(handle);
        popup.resize_hidden(1280, 900);
        popup
    };
    #[cfg(windows)]
    let handle = popup.raw_handle();
    let Ok(webview) = wry::WebViewBuilder::new()
        .with_url(address(query))
        .with_visible(cfg!(windows))
        .build_as_child(&Host(handle))
    else {
        return Vec::new();
    };
    let _ = webview.set_bounds(wry::Rect {
        position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(0, 0)),
        size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(1280, 900)),
    });

    let (sender, receiver) = async_channel::unbounded::<String>();
    let mut found: Vec<String> = Vec::new();
    for attempt in 0..ATTEMPTS {
        let delay = if attempt == 0 { 600 } else { 500 };
        cx.background_executor()
            .timer(Duration::from_millis(delay))
            .await;
        let reply = sender.clone();
        if webview
            .evaluate_script_with_callback(&script(attempt), move |result| {
                let _ = reply.try_send(result);
            })
            .is_err()
        {
            continue;
        }
        for _ in 0..20 {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            if let Ok(result) = receiver.try_recv() {
                keep(&mut found, &result);
                break;
            }
        }
        if found.len() >= ENOUGH {
            break;
        }
    }
    drop(webview);
    #[cfg(windows)]
    drop(popup);
    found
}

/// WebKitGTK needs a GTK main loop, which GPUI does not run, so it gets its own thread.
#[cfg(target_os = "linux")]
mod gtk_browser {
    use std::{cell::RefCell, rc::Rc, sync::OnceLock, time::Duration};

    use gtk::{glib, prelude::*};
    use wry::WebViewBuilderExtUnix;

    fn context() -> Option<&'static glib::MainContext> {
        static CONTEXT: OnceLock<Option<glib::MainContext>> = OnceLock::new();
        CONTEXT
            .get_or_init(|| {
                let (ready, started) = std::sync::mpsc::channel();
                std::thread::Builder::new()
                    .name("radiocove-gtk".into())
                    .spawn(move || {
                        if gtk::init().is_err() {
                            let _ = ready.send(None);
                            return;
                        }
                        let _ = ready.send(Some(glib::MainContext::default()));
                        gtk::main();
                    })
                    .ok()?;
                started.recv().ok()?
            })
            .as_ref()
    }

    pub fn scrape(query: &str) -> async_channel::Receiver<Vec<String>> {
        let (done, result) = async_channel::bounded(1);
        let address = super::address(query);
        if let Some(context) = context() {
            context.invoke(move || load(address, done));
        }
        result
    }

    fn load(address: String, done: async_channel::Sender<Vec<String>>) {
        let window = gtk::OffscreenWindow::new();
        let container = gtk::Fixed::new();
        container.set_size_request(1280, 900);
        window.add(&container);
        let Ok(webview) = wry::WebViewBuilder::new()
            .with_url(address)
            .with_bounds(wry::Rect {
                position: wry::dpi::LogicalPosition::new(0, 0).into(),
                size: wry::dpi::LogicalSize::new(1280, 900).into(),
            })
            .build_gtk(&container)
        else {
            return;
        };
        window.show_all();

        let found = Rc::new(RefCell::new(Vec::new()));
        let replies = std::sync::mpsc::channel::<String>();
        let mut attempt = 0;
        glib::timeout_add_local(Duration::from_millis(600), move || {
            for result in replies.1.try_iter() {
                super::keep(&mut found.borrow_mut(), &result);
            }
            if attempt >= super::ATTEMPTS || found.borrow().len() >= super::ENOUGH {
                let _ = done.try_send(found.take());
                // The window owns the web view, which is dropped with this timer.
                unsafe { window.destroy() };
                return glib::ControlFlow::Break;
            }
            let reply = replies.0.clone();
            let _ = webview.evaluate_script_with_callback(&super::script(attempt), move |result| {
                let _ = reply.send(result);
            });
            attempt += 1;
            glib::ControlFlow::Continue
        });
    }
}

fn render_image(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let image = image::load_from_memory(bytes).ok()?.thumbnail(320, 320);
    let mut rgba: RgbaImage = image.into_rgba8();
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
}

fn decode_data(uri: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let data = uri.split_once(',')?.1;
    base64::engine::general_purpose::STANDARD.decode(data).ok()
}

/// Searches the web for images of `query` and hands the hits to `done`.
pub fn search(
    query: String,
    window: &mut Window,
    cx: &mut Context<Radio>,
    done: impl FnOnce(&mut Radio, Vec<Found>, &mut Context<Radio>) + 'static,
) {
    #[cfg(any(windows, target_os = "macos"))]
    let handle = {
        use raw_window_handle::HasWindowHandle;
        window.window_handle().ok().map(|handle| handle.as_raw())
    };
    cx.spawn_in(window, async move |this, cx| {
        #[cfg(any(windows, target_os = "macos"))]
        let urls = match handle {
            Some(handle) => scrape(&query, handle, cx).await,
            None => Vec::new(),
        };
        #[cfg(target_os = "linux")]
        let urls = gtk_browser::scrape(&query).recv().await.unwrap_or_default();
        let found: Vec<Found> = urls
            .into_iter()
            .filter_map(|url| {
                let image = if url.starts_with("data:") {
                    ImageSource::Render(render_image(&decode_data(&url)?)?)
                } else {
                    ImageSource::from(url.clone())
                };
                Some(Found { url, image })
            })
            .collect();
        let _ = this.update(cx, |radio, cx| done(radio, found, cx));
    })
    .detach();
}

/// Caches the picked image and returns its `file://` address.
pub async fn download(url: String) -> anyhow::Result<String> {
    let (bytes, extension) = if url.starts_with("data:image/") {
        let extension = if url.starts_with("data:image/png") {
            "png"
        } else if url.starts_with("data:image/webp") {
            "webp"
        } else {
            "jpg"
        };
        (
            decode_data(&url).ok_or_else(|| anyhow::anyhow!("Invalid data URI"))?,
            extension,
        )
    } else {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/121.0.0.0 Safari/537.36")
            .build()?;
        let response = client.get(&url).send().await?.error_for_status()?;
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let extension = if kind.contains("png") {
            "png"
        } else if kind.contains("webp") {
            "webp"
        } else if kind.contains("gif") {
            "gif"
        } else {
            "jpg"
        };
        (response.bytes().await?.to_vec(), extension)
    };
    anyhow::ensure!(bytes.len() >= 100, "Image too small");
    let directory = shared::cache_directory().ok_or_else(|| anyhow::anyhow!("No cache directory"))?;
    std::fs::create_dir_all(&directory)?;
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis());
    let path = directory.join(format!("custom_dl_{millis}.{extension}"));
    std::fs::write(&path, bytes)?;
    let value = path.to_string_lossy().replace('\\', "/");
    Ok(if cfg!(windows) {
        format!("file:///{value}")
    } else {
        format!("file://{value}")
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    /// Needs the network and a display.
    #[test]
    #[ignore]
    fn google_answers_the_hidden_web_view() {
        let found = super::gtk_browser::scrape("BBC Radio 1 logo").recv_blocking().unwrap_or_default();
        println!("{} images, first: {:.60}", found.len(), found.first().cloned().unwrap_or_default());
        assert!(found.len() >= 5);
    }
}
