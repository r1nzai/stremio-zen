//! The picture's window keeps under another one, through what windows go through.
#![cfg(windows)]

use player::window::{Part, Still, VideoWindow};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::ClientToScreen,
        UI::{Accessibility::NotifyWinEvent, WindowsAndMessaging::*},
    },
    core::w,
};

fn on_screen(window: HWND) -> RECT {
    let (mut rect, mut corner) = (RECT::default(), POINT::default());
    unsafe {
        GetClientRect(window, &mut rect).unwrap();
        assert!(ClientToScreen(window, &mut corner).as_bool());
    }
    RECT {
        left: rect.left + corner.x,
        right: rect.right + corner.x,
        top: rect.top + corner.y,
        bottom: rect.bottom + corner.y,
    }
}

fn below(above: HWND, wanted: HWND) -> bool {
    let mut at = above;
    while let Ok(next) = unsafe { GetWindow(at, GW_HWNDNEXT) } {
        if next == wanted {
            return true;
        }
        at = next;
    }
    false
}

#[test]
fn stays_exactly_under() {
    unsafe {
        let app = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("STATIC"),
            w!("app"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            640,
            400,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let video = VideoWindow::under(app.0 as isize).unwrap();
        let picture = HWND(video.handle() as *mut _);
        let together = |when: &str| {
            assert!(IsWindowVisible(picture).as_bool(), "hidden {when}");
            assert_eq!(on_screen(picture), on_screen(app), "apart {when}");
            assert!(below(app, picture), "not under {when}");
        };
        together("at first");
        SetWindowPos(app, None, 220, 140, 800, 500, SWP_NOZORDER).unwrap();
        together("after a move");
        let _ = ShowWindow(app, SW_MAXIMIZE);
        together("maximized");
        let _ = ShowWindow(app, SW_MINIMIZE);
        assert!(!IsWindowVisible(picture).as_bool(), "shown while minimized");
        let _ = ShowWindow(app, SW_RESTORE);
        together("restored");
        // Fullscreen, as GPUI does it: no frame, the whole screen.
        let style = GetWindowLongPtrW(app, GWL_STYLE);
        SetWindowLongPtrW(app, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
        SetWindowPos(app, None, 0, 0, 1024, 768, SWP_NOZORDER | SWP_FRAMECHANGED).unwrap();
        together("fullscreen");
        // Docks and switchers leave out a window that has an owner.
        assert!(GetWindow(app, GW_OWNER).is_err(), "the app is owned");
        // Another window over both, and the app raised again.
        let other = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("STATIC"),
            w!("other"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            100,
            100,
            300,
            200,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(below(other, app) && below(app, picture), "not under both");
        let stay = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        SetWindowPos(app, Some(HWND_TOP), 0, 0, 0, 0, stay).unwrap();
        assert!(below(picture, other), "left behind when raised");
        // The other is put between them, which the app's window isn't told.
        SetWindowPos(other, Some(app), 0, 0, 0, 0, stay).unwrap();
        assert!(below(other, picture));
        // Windows says so; Wine doesn't.
        NotifyWinEvent(EVENT_OBJECT_REORDER, GetDesktopWindow(), 0, 0);
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
        assert!(below(picture, other), "another window is between");
        DestroyWindow(other).unwrap();
        let _ = ShowWindow(app, SW_HIDE);
        assert!(!IsWindowVisible(picture).as_bool(), "shown while hidden");
        let _ = ShowWindow(app, SW_SHOW);
        together("shown again");

        // Under a part of it, and that goes along too.
        let part = Part {
            x: 500,
            y: 300,
            width: 320,
            height: 180,
        };
        video.place(Some(part));
        let in_part = |when: &str| {
            let (app, picture) = (on_screen(app), on_screen(picture));
            assert_eq!(
                (picture.left, picture.top),
                (app.left + 500, app.top + 300),
                "{when}"
            );
            let size = (picture.right - picture.left, picture.bottom - picture.top);
            assert_eq!(size, (320, 180), "{when}");
        };
        in_part("placed");
        SetWindowPos(app, None, 60, 40, 900, 600, SWP_NOZORDER).unwrap();
        in_part("after a move");
        assert!(below(app, picture), "not under in part");
        video.place(None);
        together("under all of it again");

        // Out from under it, and under a small one over all others.
        let small = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("STATIC"),
            w!("small"),
            WS_POPUP | WS_VISIBLE,
            300,
            200,
            320,
            180,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        video
            .move_under(small.0 as isize, Some(16.0 / 9.0))
            .unwrap();
        assert_eq!(on_screen(picture), on_screen(small));
        assert!(below(small, picture) && below(picture, app));
        SetWindowPos(app, None, 0, 0, 900, 600, SWP_NOZORDER).unwrap();
        assert_eq!(on_screen(picture), on_screen(small), "it went with the app");
        let _ = ShowWindow(app, SW_MINIMIZE);
        assert!(IsWindowVisible(picture).as_bool(), "minimized with the app");
        SetWindowPos(small, None, 50, 60, 480, 270, SWP_NOZORDER).unwrap();
        assert_eq!(on_screen(picture), on_screen(small));
        // Pulled by its right edge, and by its top: it keeps the picture's shape.
        let sized = |edge: u32, to: RECT| {
            let mut to = to;
            let at = LPARAM(&raw mut to as isize);
            SendMessageW(small, WM_SIZING, Some(WPARAM(edge as usize)), Some(at));
            (to.left, to.top, to.right - to.left, to.bottom - to.top)
        };
        let at = |right, top| RECT {
            left: 50,
            top,
            right,
            bottom: 330,
        };
        assert_eq!(sized(WMSZ_RIGHT, at(690, 60)), (50, 60, 640, 360));
        assert_eq!(sized(WMSZ_TOP, at(530, 150)), (50, 150, 320, 180));
        assert_eq!(sized(WMSZ_RIGHT, at(60, 60)).2, 240);
        // Back, and the small one goes.
        let _ = ShowWindow(app, SW_RESTORE);
        video.move_under(app.0 as isize, None).unwrap();
        together("back under the app");
        DestroyWindow(small).unwrap();
        together("after the small one went");
        assert_eq!(
            GetWindowLongPtrW(picture, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0,
            0,
            "it stayed over all others"
        );

        // Windows asks for stills only while they're to be had.
        let ask = |small: isize| {
            SendMessageW(app, WM_DWMSENDICONICTHUMBNAIL, None, Some(LPARAM(small)));
            SendMessageW(app, WM_DWMSENDICONICLIVEPREVIEWBITMAP, None, None);
        };
        ask(200 << 16 | 120);
        assert_eq!(video.wanted(), (None, None));
        let asked = std::rc::Rc::new(std::cell::Cell::new(0));
        let asks = asked.clone();
        video.stands_in(Some(Box::new(move || asks.set(asks.get() + 1))));
        ask(200 << 16 | 120);
        let inside = on_screen(app);
        let whole = (inside.right - inside.left, inside.bottom - inside.top);
        assert_eq!(asked.get(), 2);
        assert_eq!(video.wanted(), (Some((200, 120)), Some(whole)));
        assert_eq!(video.wanted(), (None, None), "they were told of");
        let still = Still {
            width: 2,
            height: 2,
            pixels: vec![255; 16],
        };
        video.give(Some(&still), None);
        video.went_on();
        video.stands_in(None);
        ask(200 << 16 | 120);
        assert_eq!(asked.get(), 2);

        drop(video);
        assert!(
            IsWindow(Some(app)).as_bool(),
            "the app's window went with it"
        );
        assert!(!IsWindow(Some(picture)).as_bool());
        SetWindowPos(app, None, 10, 10, 300, 300, SWP_NOZORDER).unwrap();
        DestroyWindow(app).unwrap();
    }
}
