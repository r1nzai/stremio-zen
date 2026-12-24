//! mpv for real, with no window and no sound. Skips itself where there's no libmpv.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::mpsc,
    time::{Duration, Instant},
};

use player::{Failure, Library, Media, Options, Phase, Player, State, TrackKind};

fn player() -> Option<(Player, mpsc::Receiver<()>)> {
    let library = Library::load()
        .inspect_err(|error| eprintln!("skipped: {error}"))
        .ok()?;
    let (send, changes) = mpsc::channel();
    let silent = [("vo", "null"), ("ao", "null")];
    let options = Options {
        window: None,
        extra: silent.map(|(a, b)| (a.into(), b.into())).into(),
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
