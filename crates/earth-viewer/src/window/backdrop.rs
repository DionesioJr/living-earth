use winit::window::Window;

pub struct Picture<'a> {
    pub label: &'a str,
    pub fraction: f64,
}

#[cfg(windows)]
pub fn paint(window: &Window, picture: &Picture) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let size = window.inner_size();
    gdi::paint(
        handle.hwnd.get(),
        (size.width as i32, size.height as i32),
        window.scale_factor(),
        picture,
    );
}

#[cfg(not(windows))]
pub fn paint(_: &Window, _: &Picture) {}

#[cfg(windows)]
mod gdi {
    use super::Picture;

    const DARK: u32 = 0x001d_140e;
    const TRACK: u32 = 0x0061_5045;
    const FILL: u32 = 0x00e7_b376;
    const TITLE: u32 = 0x00ff_f2ec;
    const LABEL: u32 = 0x00d2_bfb3;
    const CENTERED_ON_BASELINE: u32 = 6 | 24;
    const TRANSPARENT: i32 = 1;
    const COPY: u32 = 0x00cc_0020;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(window: isize) -> isize;
        fn ReleaseDC(window: isize, context: isize) -> i32;
        fn FillRect(context: isize, area: *const [i32; 4], brush: isize) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateSolidBrush(color: u32) -> isize;
        fn DeleteObject(object: isize) -> i32;
        fn SelectObject(context: isize, object: isize) -> isize;
        fn CreateCompatibleDC(context: isize) -> isize;
        fn CreateCompatibleBitmap(context: isize, width: i32, height: i32) -> isize;
        fn DeleteDC(context: isize) -> i32;
        fn BitBlt(
            target: isize,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            source: isize,
            source_x: i32,
            source_y: i32,
            operation: u32,
        ) -> i32;
        fn SetBkMode(context: isize, mode: i32) -> i32;
        fn SetTextColor(context: isize, color: u32) -> u32;
        fn SetTextAlign(context: isize, align: u32) -> u32;
        fn TextOutW(context: isize, x: i32, y: i32, text: *const u16, length: i32) -> i32;
        fn CreateFontW(
            height: i32,
            width: i32,
            escapement: i32,
            orientation: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike_out: u32,
            char_set: u32,
            out_precision: u32,
            clip_precision: u32,
            quality: u32,
            pitch_and_family: u32,
            face: *const u16,
        ) -> isize;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    unsafe fn rectangle(context: isize, area: [i32; 4], color: u32) {
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(context, &area, brush);
            DeleteObject(brush);
        }
    }

    unsafe fn line(context: isize, text: &str, position: (i32, i32), height: i32, color: u32) {
        unsafe {
            let face = wide("Segoe UI");
            let font = CreateFontW(-height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
            let previous = SelectObject(context, font);
            SetTextColor(context, color);
            let text = wide(text);
            let length = text.len() as i32 - 1;
            TextOutW(context, position.0, position.1, text.as_ptr(), length);
            SelectObject(context, previous);
            DeleteObject(font);
        }
    }

    pub fn paint(window: isize, (width, height): (i32, i32), scale: f64, picture: &Picture) {
        if width <= 0 || height <= 0 {
            return;
        }
        let scaled = |value: f64| (value * scale).round() as i32;
        let bar_width = scaled(360.0).min(width * 4 / 5);
        let left = (width - bar_width) / 2;
        let top = height / 2 + scaled(20.0);
        let filled = (f64::from(bar_width) * picture.fraction) as i32;
        let bar = |to: i32| [left, top, left + to, top + scaled(6.0)];
        unsafe {
            let screen = GetDC(window);
            let context = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let previous = SelectObject(context, bitmap);
            rectangle(context, [0, 0, width, height], DARK);
            rectangle(context, bar(bar_width), TRACK);
            rectangle(context, bar(filled), FILL);
            SetBkMode(context, TRANSPARENT);
            SetTextAlign(context, CENTERED_ON_BASELINE);
            let middle = width / 2;
            line(
                context,
                "Terra",
                (middle, top - scaled(48.0)),
                scaled(48.0),
                TITLE,
            );
            line(
                context,
                picture.label,
                (middle, top + scaled(36.0)),
                scaled(16.0),
                LABEL,
            );
            BitBlt(screen, 0, 0, width, height, context, 0, 0, COPY);
            SelectObject(context, previous);
            DeleteObject(bitmap);
            DeleteDC(context);
            ReleaseDC(window, screen);
        }
    }
}
