//! Finds a setting by what it's called, or by what else it could be called.

use bridge::plain_name;

use super::Spot;
use crate::{keys, now::Section};

/// What one of the pages has: its name there, and other words for it.
type Held = (&'static str, &'static str);

const HOLDS: &[(Spot, &[Held])] = &[
    (
        Spot::Account,
        &[
            ("Sign out", "log out sign in log in"),
            ("Password and your data", "change export delete account"),
            ("Create an account", "sign up register new"),
        ],
    ),
    (
        Spot::Settings(Section::Profiles),
        &[
            ("Profiles", "people users family kids children switch"),
            ("Add profile", "new user member"),
            ("PIN", "lock code password parental"),
            ("Ask who's watching", "lock timeout start"),
        ],
    ),
    (
        Spot::Addons,
        &[
            ("Addons", "install remove order configure link manifest"),
            ("Add by link", "install address paste"),
        ],
    ),
    (
        Spot::Settings(Section::Sources),
        &[
            ("Debrids", "torbox services account"),
            ("Sources", "torrentio scrapers indexers addons"),
            ("Cached releases only", "hide not cached"),
            ("Resolutions", "4k 1080p quality"),
            ("Ratings on posters", "imdb score"),
        ],
    ),
    (
        Spot::Settings(Section::Trakt),
        &[
            ("Your own Trakt app", "connect history scrobble"),
            ("Rows on Board", "trakt watchlist recommended"),
        ],
    ),
    (
        Spot::Settings(Section::Playback),
        &[
            ("Play the next episode", "autoplay binge automatically"),
            ("Offer it before the end", "next episode popup seconds"),
            ("Skip intros and recaps", "opening credits outro"),
            ("Blur what you haven't seen", "spoilers hide pictures"),
            ("Audio language", "sound track dubbed"),
            (
                "Send Dolby and DTS untouched",
                "passthrough receiver surround atmos",
            ),
            ("Use the graphics card", "hardware decoding gpu"),
            ("Upscale with NVIDIA RTX", "super resolution gpu sharper"),
            ("mpv's own options", "config player advanced"),
            ("Pause when minimized", "background"),
            ("Clock", "time of day ends at"),
            ("Loading speed", "buffering statistics"),
            ("Left and right arrow", "seek seconds jump skip"),
            ("With Shift held", "seek seconds jump arrow"),
        ],
    ),
    (
        Spot::Settings(Section::Subtitles),
        &[
            ("Turn on automatically", "captions show"),
            ("First choice", "captions language"),
            ("Second choice", "captions language"),
            ("List only these two", "captions language hide others"),
            ("Size", "captions font larger smaller"),
            ("Height", "captions position"),
            ("Colour", "captions color text"),
            ("Outline", "captions border edge"),
            ("Background", "captions box behind"),
            ("Bold", "captions font"),
            ("Apply to styled subtitles too", "captions ass anime"),
        ],
    ),
    (
        Spot::Settings(Section::Look),
        &[
            ("Size of everything", "zoom scale larger smaller interface"),
            ("Posters", "size cards larger smaller"),
            ("Colour", "color accent theme"),
            ("Lines behind the pages", "background contours"),
        ],
    ),
    (
        Spot::Settings(Section::Rows),
        &[
            ("Rows", "catalogs order hide board search organize"),
            (
                "Spotlight",
                "banner carousel large pictures board top featured",
            ),
        ],
    ),
    (
        Spot::Settings(Section::ThisPc),
        &[
            (
                "Stay beside the clock",
                "tray icon notifications new episodes close quit background",
            ),
            ("Links from your browser", "stremio link default app open"),
        ],
    ),
    (
        Spot::Updates,
        &[
            ("Check automatically", "new version update"),
            ("Source folder", "git build"),
            (
                "Clear build files after an update",
                "delete disk space storage cargo",
            ),
            (
                "Build files",
                "clear delete disk space storage cargo target",
            ),
        ],
    ),
    (
        Spot::Speed,
        &[("Speed", "memory performance slow addons times measure")],
    ),
    (
        Spot::Settings(Section::About),
        &[
            ("Version", "number commit"),
            ("Log", "file errors crash help"),
            ("Data", "folder files"),
            ("Licences", "license open source"),
        ],
    ),
];

/// Where something is, and what it's called there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub spot: Spot,
    pub name: &'static str,
}

/// All that has every word of `text` at the start of one of its own, in the order of the pages.
/// None if nothing is looked for.
pub fn find(text: &str) -> Option<Vec<Found>> {
    let wanted = plain_name(text);
    if wanted.is_empty() {
        return None;
    }
    let is_it = |spot: Spot, name: &str, others: &str| {
        let has = plain_name(&format!("{} {name} {others}", spot.name()));
        wanted
            .split_whitespace()
            .all(|word| has.split_whitespace().any(|own| own.starts_with(word)))
    };
    let mut found: Vec<Found> = vec![];
    for &(spot, held) in HOLDS {
        for &(name, others) in held {
            if is_it(spot, name, others) {
                found.push(Found { spot, name });
            }
        }
    }
    let shortcuts = Spot::Settings(Section::Keys);
    for (_, lines) in keys::APP.iter().chain(keys::PLAYER) {
        for &(name, _) in *lines {
            if is_it(shortcuts, name, "keyboard key") {
                found.push(Found {
                    spot: shortcuts,
                    name,
                });
            }
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&'static str> {
        find(text).unwrap().iter().map(|found| found.name).collect()
    }

    #[test]
    fn finds_by_name_by_other_words_and_by_page() {
        assert_eq!(names("rtx"), ["Upscale with NVIDIA RTX"]);
        assert_eq!(names("Spoil"), ["Blur what you haven't seen"]);
        assert_eq!(names("subtitles bold"), ["Bold"]);
        assert_eq!(names("mute"), ["Mute"]);
        assert!(names("captions").len() > 5);
        assert!(names("nothing like it").is_empty());
        assert_eq!(find("  "), None);
    }

    /// A setting that's called something else now would still be found by its old name.
    #[test]
    fn what_is_found_is_on_its_page() {
        let source = [
            include_str!("../account.rs"),
            include_str!("../addons.rs"),
            include_str!("../arrange.rs"),
            include_str!("../place.rs"),
            include_str!("../profiles.rs"),
            include_str!("../settings.rs"),
            include_str!("../sources.rs"),
            include_str!("../spotlight.rs"),
            include_str!("../tastes.rs"),
            include_str!("../this_pc.rs"),
            include_str!("../trakt/page.rs"),
            include_str!("../update.rs"),
        ]
        .concat();
        for &(_, held) in HOLDS {
            for (name, _) in held {
                assert!(source.contains(&format!("\"{name}")), "{name}");
            }
        }
    }
}
