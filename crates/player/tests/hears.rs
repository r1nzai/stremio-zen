//! An [`Ear`] on a film that beeps, with no window and no sound. Skips itself where there's no
//! libmpv.

use std::time::{Duration, Instant};

use player::{Ear, LEVEL_EACH, Library, Media};

#[test]
fn hears_when_its_loud() {
    let Ok(library) = Library::load() else {
        return;
    };
    // A second of a tone in every four.
    let media = Media {
        url: "av://lavfi:aevalsrc=0.5*sin(2*PI*800*t)*lt(mod(t\\,4)\\,1):d=20".into(),
        ..Media::default()
    };
    let mut ear = Ear::listen(&library, &media, None, 0.0, 60.0).unwrap();
    let start = Instant::now();
    while ear.heard().1 || start.elapsed() < Duration::from_millis(300) {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(50));
    }
    let heard = ear.heard().0.to_vec();
    assert!(
        (heard.len() as f64 * LEVEL_EACH - 20.0).abs() < 0.3,
        "{}",
        heard.len()
    );
    let at = |second: f64| heard[(second / LEVEL_EACH) as usize];
    for beep in [0.5, 4.5, 12.5] {
        assert!(at(beep) > -20.0 && at(beep + 1.5) < -60.0, "{beep}");
    }
}
