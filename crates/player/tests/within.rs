//! The picture's window keeps to the one it's in, through what windows go through.
#![cfg(windows)]

use player::window::{Part, VideoWindow};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::*,
    },
    core::{PCWSTR, w},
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

fn size(window: HWND) -> (i32, i32) {
    let at = on_screen(window);
    (at.right - at.left, at.bottom - at.top)
}

unsafe fn open(name: PCWSTR, how: (WINDOW_EX_STYLE, WINDOW_STYLE), at: [i32; 4]) -> HWND {
    let [x, y, width, height] = at;
    let style = how.1 | WS_VISIBLE;
    unsafe {
        CreateWindowExW(
            how.0,
            // A dialog's: one that takes the pointer.
            w!("#32770"),
            name,
            style,
            x,
            y,
            width,
            height,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap()
}

#[test]
fn stays_in_its_window() {
    unsafe {
        let usual = (WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW);
        let app = open(w!("app"), usual, [100, 100, 640, 400]);
        let video = VideoWindow::within(app.0 as isize).unwrap();
        let picture = HWND(video.handle() as *mut _);
        let together = |when: &str| {
            assert!(IsWindowVisible(picture).as_bool(), "hidden {when}");
            assert_eq!(on_screen(picture), on_screen(app), "apart {when}");
        };
        assert_eq!(GetAncestor(picture, GA_PARENT), app);
        together("at first");
        SetWindowPos(app, None, 220, 140, 800, 500, SWP_NOZORDER).unwrap();
        together("after a move");
        let _ = ShowWindow(app, SW_MAXIMIZE);
        together("maximized");
        let before = size(picture);
        let _ = ShowWindow(app, SW_MINIMIZE);
        assert_eq!(size(picture), before, "sized while minimized");
        let _ = ShowWindow(app, SW_RESTORE);
        together("restored");
        // Fullscreen, as GPUI does it: no frame, the whole screen.
        let style = GetWindowLongPtrW(app, GWL_STYLE);
        SetWindowLongPtrW(app, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
        SetWindowPos(app, None, 0, 0, 1024, 768, SWP_NOZORDER | SWP_FRAMECHANGED).unwrap();
        together("fullscreen");
        // The pointer is the app's all over it.
        let point = POINT { x: 500, y: 400 };
        assert_eq!(WindowFromPoint(point), app);

        // In a part of it, and that keeps its place.
        let part = Part {
            x: 500,
            y: 300,
            width: 320,
            height: 180,
        };
        video.place(Some(part));
        let in_part = |when: &str| {
            let (app, at) = (on_screen(app), on_screen(picture));
            assert_eq!((at.left, at.top), (app.left + 500, app.top + 300), "{when}");
            assert_eq!(size(picture), (320, 180), "{when}");
        };
        in_part("placed");
        SetWindowPos(app, None, 60, 40, 900, 600, SWP_NOZORDER).unwrap();
        in_part("after a move");
        video.place(None);
        together("in all of it again");

        // Out of it, and into a small one over all others.
        let floats = (WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP);
        let small = open(w!("small"), floats, [300, 200, 320, 180]);
        let shape = Some(16.0 / 9.0);
        video.move_into(small.0 as isize, shape).unwrap();
        assert_eq!(on_screen(picture), on_screen(small));
        SetWindowPos(app, None, 0, 0, 900, 600, SWP_NOZORDER).unwrap();
        assert_eq!(on_screen(picture), on_screen(small), "it went with the app");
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
        video.move_into(app.0 as isize, None).unwrap();
        together("back in the app");
        DestroyWindow(small).unwrap();
        together("after the small one went");

        // A window that goes doesn't take the film with it: it goes on in the next one.
        let small = open(w!("small"), floats, [300, 200, 320, 180]);
        video.move_into(small.0 as isize, shape).unwrap();
        DestroyWindow(small).unwrap();
        assert!(IsWindow(Some(picture)).as_bool(), "gone with its window");
        assert!(!IsWindowVisible(picture).as_bool());
        video.move_into(app.0 as isize, None).unwrap();
        together("after its window went");

        drop(video);
        assert!(IsWindow(Some(app)).as_bool(), "the app's window went too");
        assert!(!IsWindow(Some(picture)).as_bool());
        SetWindowPos(app, None, 10, 10, 300, 300, SWP_NOZORDER).unwrap();
        // The other way round.
        let video = VideoWindow::within(app.0 as isize).unwrap();
        DestroyWindow(app).unwrap();
        drop(video);
    }
}

/// Another thread's window in it, as mpv's is, and that thread never answers again.
#[test]
fn doesnt_wait_for_one_thats_stuck() {
    let (done, hears) = std::sync::mpsc::channel();
    // By itself, or the test would be what's stuck.
    std::thread::spawn(move || unsafe {
        let usual = (WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW);
        let app = open(w!("app"), usual, [100, 100, 640, 400]);
        let video = VideoWindow::within(app.0 as isize).unwrap();
        let (made, is_made) = std::sync::mpsc::channel();
        let within = video.handle();
        std::thread::spawn(move || {
            let style = WS_CHILD | WS_VISIBLE;
            let parent = Some(HWND(within as *mut _));
            let how = WS_EX_NOPARENTNOTIFY;
            let name = w!("STATIC");
            let picture = CreateWindowExW(
                how, name, name, style, 0, 0, 64, 64, parent, None, None, None,
            );
            made.send(picture.unwrap().0 as isize).unwrap();
            loop {
                std::thread::park();
            }
        });
        let picture = HWND(is_made.recv().unwrap() as *mut _);
        assert_eq!(GetParent(picture).unwrap(), HWND(within as *mut _));
        let part = Part {
            x: 40,
            y: 30,
            width: 320,
            height: 180,
        };
        video.place(Some(part));
        let next = video.another().unwrap();
        assert!(!IsWindowVisible(picture).as_bool());
        // In the same place, and it hears of the window's size as the one before did.
        let there = HWND(next.handle() as *mut _);
        assert!(IsWindowVisible(there).as_bool());
        assert_eq!(size(there), (320, 180));
        next.place(None);
        SetWindowPos(app, None, 0, 0, 800, 600, SWP_NOZORDER).unwrap();
        assert_eq!(on_screen(there), on_screen(app));
        drop(next);
        DestroyWindow(app).unwrap();
        // It's still there for whoever draws in it.
        assert!(IsWindow(Some(picture)).as_bool());
        done.send(()).unwrap();
    });
    let went = hears.recv_timeout(std::time::Duration::from_secs(5));
    assert!(went.is_ok(), "it waited, or failed");
}
