#![cfg(x11_platform)]

use winit::dpi::PhysicalSize;
use winit::event_loop::EventLoop;
use winit::platform::x11::EventLoopBuilderExtX11;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;
use x11rb::protocol::xproto::ConnectionExt;

#[test]
#[ignore = "requires an isolated X server without a window manager"]
fn geometry_after_destroy() {
    let event_loop = EventLoop::builder().with_x11().with_any_thread(true).build().unwrap();
    let (conn, _) = x11rb::connect(None).unwrap();

    for cached in [false, true] {
        #[allow(deprecated)]
        let window = event_loop.create_window(Window::default_attributes()).unwrap();
        let size = window.inner_size();
        assert!(size.width > 0 && size.height > 0);
        if cached {
            window.outer_position().unwrap();
            assert_eq!(window.outer_size(), size);
        }

        // Wait for the server to destroy the window without dispatching DestroyNotify.
        let RawWindowHandle::Xlib(handle) = window.window_handle().unwrap().as_raw() else {
            panic!("not an X11 window");
        };
        conn.destroy_window(handle.window as u32).unwrap().check().unwrap();
        assert!(window.outer_position().is_err());
        assert!(window.inner_position().is_err());
        assert_eq!(window.outer_size(), PhysicalSize::default());
        assert_eq!(window.inner_size(), PhysicalSize::default());
    }
}
