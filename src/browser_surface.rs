// GPUI's swap chain covers child windows, so on Windows the WebView sits in an owned popup.

use gpui::{prelude::*, *};
use gpui_component::{wry, PixelsExt as _};
use raw_window_handle::RawWindowHandle;

pub struct Popup {
    #[cfg(windows)]
    hwnd: isize,
    #[cfg(not(windows))]
    parent: RawWindowHandle,
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::ClientToScreen,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos,
            SWP_HIDEWINDOW, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, WNDCLASSW, WS_CLIPCHILDREN,
            WS_EX_TOOLWINDOW, WS_POPUP,
        },
    };

    const CLASS: &[u16] = &[
        b'R' as u16, b'c' as u16, b'B' as u16, b'r' as u16, b'o' as u16, b'w' as u16, b's' as u16,
        b'e' as u16, 0,
    ];

    pub fn create(parent: isize) -> isize {
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(DefWindowProcW),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: module,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: CLASS.as_ptr(),
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS.as_ptr(),
                std::ptr::null(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                parent as HWND,
                std::ptr::null_mut(),
                module,
                std::ptr::null(),
            ) as isize
        }
    }

    pub fn destroy(hwnd: isize) {
        unsafe {
            DestroyWindow(hwnd as HWND);
        }
    }

    /// Moves the popup over `x, y, width, height` given in the parent's client pixels.
    pub fn place(parent: isize, popup: isize, rect: (i32, i32, i32, i32), visible: bool) {
        unsafe {
            let mut point = POINT { x: rect.0, y: rect.1 };
            ClientToScreen(parent as HWND, &mut point);
            SetWindowPos(
                popup as HWND,
                std::ptr::null_mut(),
                point.x,
                point.y,
                rect.2.max(1),
                rect.3.max(1),
                SWP_NOOWNERZORDER
                    | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                    | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                    | if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
            );
        }
    }
}

impl Popup {
    pub fn create(parent: RawWindowHandle) -> Self {
        #[cfg(windows)]
        {
            let RawWindowHandle::Win32(handle) = parent else {
                unreachable!("Windows windows have Win32 handles")
            };
            Self {
                hwnd: win::create(handle.hwnd.get()),
            }
        }
        #[cfg(not(windows))]
        Self { parent }
    }

    /// Gives the (hidden) popup a fixed size, for off-screen page rendering.
    pub fn resize_hidden(&self, width: i32, height: i32) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER,
            };
            SetWindowPos(
                self.hwnd as _,
                std::ptr::null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_HIDEWINDOW,
            );
        }
        #[cfg(not(windows))]
        let _ = (width, height);
    }

    pub fn raw_handle(&self) -> RawWindowHandle {
        #[cfg(windows)]
        {
            let hwnd = std::num::NonZeroIsize::new(self.hwnd).expect("popup window");
            RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(hwnd))
        }
        #[cfg(not(windows))]
        self.parent
    }
}

pub struct Surface {
    webview: wry::WebView,
    popup: Popup,
    parent: RawWindowHandle,
    visible: bool,
    bounds: Bounds<Pixels>,
    scale: f32,
}

impl Drop for Popup {
    fn drop(&mut self) {
        #[cfg(windows)]
        win::destroy(self.hwnd);
    }
}

impl Surface {
    pub fn new(webview: wry::WebView, popup: Popup, parent: RawWindowHandle) -> Self {
        Self {
            webview,
            popup,
            parent,
            visible: true,
            bounds: Bounds::default(),
            scale: 1.,
        }
    }

    pub fn raw(&self) -> &wry::WebView {
        &self.webview
    }

    pub fn back(&mut self) -> anyhow::Result<()> {
        Ok(self.webview.evaluate_script("history.back();")?)
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn show(&mut self) {
        self.visible = true;
        self.place();
    }

    pub fn hide(&mut self) {
        self.visible = false;
        self.place();
    }

    pub fn place(&self) {
        let rect = (
            (self.bounds.origin.x.as_f32() * self.scale).round() as i32,
            (self.bounds.origin.y.as_f32() * self.scale).round() as i32,
            (self.bounds.size.width.as_f32() * self.scale).round() as i32,
            (self.bounds.size.height.as_f32() * self.scale).round() as i32,
        );
        #[cfg(windows)]
        if let RawWindowHandle::Win32(parent) = self.parent {
            win::place(parent.hwnd.get(), self.popup.hwnd, rect, self.visible);
            let _ = self.webview.set_visible(self.visible);
            let _ = self.webview.set_bounds(wry::Rect {
                position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(0, 0)),
                size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(
                    rect.2.max(1) as u32,
                    rect.3.max(1) as u32,
                )),
            });
        }
        #[cfg(not(windows))]
        {
            let _ = &self.parent;
            let _ = &self.popup;
            let _ = self.webview.set_visible(self.visible);
            let _ = self.webview.set_bounds(wry::Rect {
                position: wry::dpi::Position::Logical(wry::dpi::LogicalPosition::new(
                    self.bounds.origin.x.as_f32() as f64,
                    self.bounds.origin.y.as_f32() as f64,
                )),
                size: wry::dpi::Size::Logical(wry::dpi::LogicalSize::new(
                    self.bounds.size.width.as_f32() as f64,
                    self.bounds.size.height.as_f32() as f64,
                )),
            });
        }
    }
}

impl Render for Surface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        div().size_full().child(
            canvas(
                move |bounds, window, cx| {
                    let scale = window.scale_factor();
                    view.update(cx, |surface, _| {
                        surface.bounds = bounds;
                        surface.scale = scale;
                        surface.place();
                    })
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
    }
}
