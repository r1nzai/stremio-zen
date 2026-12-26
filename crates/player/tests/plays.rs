//! mpv for real, with no window and no sound. Skips itself where there's no libmpv.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use player::{Failure, Library, Media, Options, Phase, Player, State, TrackKind};

fn player() -> Option<(Player, mpsc::Receiver<()>)> {
    let library = Library::load()
        .inspect_err(|error| eprintln!("skipped: {error}"))
        .ok()?;
    let (send, changes) = mpsc::channel();
    let options = [
        ("vo", "null"),
        ("ao", "null"),
        // So little that a seek has to ask the server.
        ("demuxer-max-bytes", "1MiB"),
        ("demuxer-max-back-bytes", "64KiB"),
    ];
    let options = Options {
        window: None,
        glass: None,
        extra: options.map(|(a, b)| (a.into(), b.into())).into(),
    };
    let player = Player::new(&library, options, move || {
        let _ = send.send(());
    });
    Some((player.unwrap(), changes))
}

fn until(
    player: &Player,
    changes: &mpsc::Receiver<()>,
    what: &str,
    done: impl Fn(&State) -> bool,
) -> State {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let state = player.state();
        if done(&state) {
            return state;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if changes.recv_timeout(left).is_err() {
            panic!("never {what}: {state:?}");
        }
    }
}

fn test_card(seconds: u32) -> Media {
    Media {
        url: format!("av://lavfi:testsrc=size=320x180:rate=25:duration={seconds}"),
        ..Media::default()
    }
}

#[test]
fn plays_pauses_seeks_and_ends() {
    let Some((player, changes)) = player() else {
        return;
    };
    player.load(&test_card(60));
    let state = until(&player, &changes, "showed", |s| {
        s.phase == Phase::Showing && s.time > 0.2 && s.size.is_some()
    });
    assert!(!state.paused && state.first_frame_ms.is_some());
    assert_eq!(state.size, Some((320, 180)));
    assert_eq!(state.tracks[0].kind, TrackKind::Video);

    player.set_paused(true);
    until(&player, &changes, "paused", |s| s.paused);
    player.set_volume(40.0);
    player.set_speed(2.0);
    until(&player, &changes, "took both", |s| {
        s.volume == 40.0 && s.speed == 2.0
    });
    assert_eq!(player.state().phase, Phase::Showing);

    // Above 100 mpv itself stays at 100, and what's asked is still what's told.
    player.set_volume(150.0);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(player.state().volume, 150.0);
    player.set_volume(40.0);
    until(&player, &changes, "took it back", |s| s.volume == 40.0);

    // Another file, from the middle, plays on although the last was paused; the volume stays.
    player.load(&Media {
        start: 1.5,
        ..test_card(3)
    });
    assert_eq!(player.state().phase, Phase::Loading);
    let state = until(&player, &changes, "ended", |s| s.phase == Phase::Ended);
    assert_eq!(state.volume, 40.0);
    player.stop();
    until(&player, &changes, "stopped", |s| s.phase == Phase::Idle);
}

#[test]
fn gives_a_still_of_what_it_shows() {
    let Some((player, changes)) = player() else {
        return;
    };
    let file = std::env::temp_dir().join(format!("still-{}.jpg", std::process::id()));
    let still = || {
        let (send, told) = mpsc::channel();
        player.still(&file.to_string_lossy(), move |could| {
            let _ = send.send(could);
        });
        told.recv_timeout(Duration::from_secs(10))
    };
    assert_eq!(still(), Ok(false), "there's nothing to see yet");
    player.load(&test_card(60));
    until(&player, &changes, "showed", |s| {
        s.phase == Phase::Showing && s.time > 0.2
    });
    assert_eq!(still(), Ok(true));
    let made = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(made[..2], [0xff, 0xd8], "it isn't a JPEG");
}

#[test]
fn sends_the_headers_and_explains_a_dead_link() {
    let Some((player, changes)) = player() else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/film.mkv", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let lines: Vec<String> = BufReader::new(socket.try_clone().unwrap())
            .lines()
            .map(Result::unwrap)
            .take_while(|line| !line.is_empty())
            .collect();
        socket
            .write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            .unwrap();
        lines
    });
    let headers = [
        ("Referer", "https://ref.example/"),
        ("X-List", "one, two, three"),
    ];
    player.load(&Media {
        url,
        headers: HashMap::from(headers.map(|(a, b)| (a.to_owned(), b.to_owned()))),
        ..Media::default()
    });
    let sent = server.join().unwrap();
    assert!(
        sent.contains(&"Referer: https://ref.example/".to_owned()),
        "{sent:?}"
    );
    assert!(
        sent.contains(&"X-List: one, two, three".to_owned()),
        "{sent:?}"
    );
    let state = until(&player, &changes, "failed", |s| {
        matches!(s.phase, Phase::Failed(_))
    });
    assert_eq!(state.phase, Phase::Failed(Failure::Link));

    // It isn't stuck.
    player.load(&test_card(60));
    until(&player, &changes, "showed", |s| s.phase == Phase::Showing);
}

/// A minute of silence, as a sound file: every byte of it is a place to seek to.
fn silence() -> Vec<u8> {
    let (rate, seconds) = (48_000u32, 60);
    let size = rate * 4 * seconds;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    file.extend(rate.to_le_bytes());
    file.extend((rate * 4).to_le_bytes());
    file.extend(b"\x04\0\x10\0data");
    file.extend(size.to_le_bytes());
    file.resize(44 + size as usize, 0);
    file
}

/// Gives a file from the byte asked for on, and hangs up as it was asked to, without saying so.
fn serve(listener: TcpListener, file: Arc<[u8]>) {
    for socket in listener.incoming() {
        let (mut socket, file) = (socket.unwrap(), file.clone());
        std::thread::spawn(move || {
            let asked = BufReader::new(socket.try_clone().unwrap())
                .lines()
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .find_map(|line| {
                    line.strip_prefix("Range: bytes=")?
                        .split('-')
                        .next()?
                        .parse()
                        .ok()
                });
            let (from, whole): (usize, usize) = (asked.unwrap_or(0), file.len());
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\naccept-ranges: bytes\r\n\
             content-range: bytes {from}-{}/{whole}\r\n\r\n",
                whole - from,
                whole - 1,
            );
            // It may have heard enough before the end.
            let _ = socket
                .write_all(head.as_bytes())
                .and_then(|()| socket.write_all(&file[from..]));
        });
    }
}

#[test]
fn goes_back_after_all_of_the_file_came() {
    let Some((player, changes)) = player() else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/film.wav", listener.local_addr().unwrap());
    std::thread::spawn(move || serve(listener, silence().into()));
    player.load(&Media {
        url,
        start: 57.0,
        ..Media::default()
    });
    until(&player, &changes, "played near the end", |s| s.time > 57.2);
    for to in [2.0, 58.0, 30.0] {
        player.seek_to(to);
        until(&player, &changes, "went on from there", |s| {
            s.phase == Phase::Showing && (to + 0.1..to + 1.5).contains(&s.time)
        });
    }
}

#[test]
fn starts_elsewhere_in_a_shorter_file() {
    let Some((player, changes)) = player() else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/film.wav", listener.local_addr().unwrap());
    std::thread::spawn(move || serve(listener, silence().into()));
    player.load(&Media {
        url,
        start: 3000.0,
        start_of: Some(6000.0),
        ..Media::default()
    });
    let state = until(&player, &changes, "began", |s| {
        // Its end would count as having watched it.
        assert_ne!(s.phase, Phase::Ended);
        s.phase == Phase::Showing
    });
    assert!((28.0..33.0).contains(&state.time), "{}", state.time);
    until(&player, &changes, "went on", |s| s.time > 30.5 && !s.paused);
}

#[test]
fn starts_at_a_share_of_a_file_as_long_as_it_is() {
    let Some((player, changes)) = player() else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/film.wav", listener.local_addr().unwrap());
    std::thread::spawn(move || serve(listener, silence().into()));
    // A quarter of a minute, though the second it would be is in the file too.
    player.load(&Media {
        url,
        start: 30.0,
        start_of: Some(120.0),
        start_rough: true,
        ..Media::default()
    });
    let state = until(&player, &changes, "began", |s| s.phase == Phase::Showing);
    assert!((13.0..18.0).contains(&state.time), "{}", state.time);
}

#[test]
fn a_notice_isnt_the_film() {
    let Some((player, changes)) = player() else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/film.wav", listener.local_addr().unwrap());
    std::thread::spawn(move || serve(listener, silence().into()));
    let film = |size| Media {
        url: url.clone(),
        size: Some(size),
        ..Media::default()
    };
    // A minute of 11 MB came for 4 GB.
    player.load(&film(4 << 30));
    let state = until(&player, &changes, "gave up", |s| s.phase != Phase::Loading);
    assert_eq!(state.phase, Phase::Failed(Failure::Notice));
    // As large as it should be, or about.
    player.load(&film(12 << 20));
    until(&player, &changes, "showed", |s| s.phase == Phase::Showing);
}

#[test]
fn a_stream_that_breaks_off_hasnt_ended() {
    let Some((player, changes)) = player() else {
        return;
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/film.wav", listener.local_addr().unwrap());
    let file = silence();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let asked = BufReader::new(socket.try_clone().unwrap()).lines();
        asked.map_while(Result::ok).find(String::is_empty);
        let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", file.len());
        // Five of its sixty seconds, and nobody answers after that.
        let _ = socket.write_all(head.as_bytes());
        let _ = socket.write_all(&file[..960_000]);
    });
    player.load(&Media {
        url,
        ..Media::default()
    });
    player.set_speed(4.0);
    let over = |s: &State| !matches!(s.phase, Phase::Loading | Phase::Showing);
    let state = until(&player, &changes, "stopped", over);
    assert_eq!(state.phase, Phase::Failed(Failure::Broke));
    assert!((3.0..10.0).contains(&state.time), "{}", state.time);
}
