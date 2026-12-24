//! What a stream of any other addon is, read from its words. Such addons say it for people, each
//! in its own way, and only the common ways are known here; what isn't understood is shown as said.

use crate::{ParsedFile, Stream};

/// As the protocol has it: a name, a description of some lines, and the file's name if it's told.
#[derive(Clone, Copy, Debug, Default)]
pub struct Said<'a> {
    pub name: &'a str,
    pub about: &'a str,
    pub filename: Option<&'a str>,
}

const SERVICES: [(&str, &str); 8] = [
    ("RD", "Real-Debrid"),
    ("AD", "AllDebrid"),
    ("PM", "Premiumize"),
    ("TB", "TorBox"),
    ("DL", "Debrid-Link"),
    ("OC", "Offcloud"),
    ("ED", "EasyDebrid"),
    ("PKP", "PikPak"),
];

/// By name and by the flag that some use.
const LANGUAGES: [(&str, &str); 24] = [
    ("English", "🇬🇧"),
    ("English", "🇺🇸"),
    ("Hindi", "🇮🇳"),
    ("Tamil", ""),
    ("Telugu", ""),
    ("Malayalam", ""),
    ("Kannada", ""),
    ("Bengali", "🇧🇩"),
    ("Punjabi", ""),
    ("Marathi", ""),
    ("French", "🇫🇷"),
    ("German", "🇩🇪"),
    ("Spanish", "🇪🇸"),
    ("Italian", "🇮🇹"),
    ("Portuguese", "🇵🇹"),
    ("Russian", "🇷🇺"),
    ("Japanese", "🇯🇵"),
    ("Korean", "🇰🇷"),
    ("Chinese", "🇨🇳"),
    ("Arabic", "🇸🇦"),
    ("Turkish", "🇹🇷"),
    ("Polish", "🇵🇱"),
    ("Dutch", "🇳🇱"),
    ("Swedish", "🇸🇪"),
];

impl Said<'_> {
    /// Fills in what `stream` doesn't know yet.
    pub fn tell(&self, stream: &mut Stream) {
        let whole = [self.name, self.about, self.filename.unwrap_or_default()].join("\n");
        let words = Words::of(&whole);
        let file = &mut stream.parsed_file;
        *file = ParsedFile {
            resolution: words.resolution(),
            quality: words.quality(),
            encode: words.encode(),
            release_group: self.filename.and_then(group),
            visual_tags: words.visual(),
            audio_tags: words.sound(),
            audio_channels: channels(&whole).into_iter().collect(),
            languages: words.languages(&whole),
            ..ParsedFile::default()
        };
        let marks = whole.to_lowercase();
        stream.cached = stream
            .cached
            .or(if marks.contains("+]") || marks.contains('⚡') {
                Some(true)
            } else if marks.contains("download]") || marks.contains('⏳') || marks.contains('⬇')
            {
                Some(false)
            } else {
                None
            });
        stream.service = stream.service.take().or_else(|| service(&whole));
        stream.size = stream.size.or_else(|| size(&whole));
        let said = [self.about, self.name]
            .into_iter()
            .flat_map(str::lines)
            .map(str::trim)
            .find(|line| !line.is_empty());
        stream.said = said.map(str::to_owned);
    }
}

/// The words of a text in small letters, without what stands between them.
struct Words(Vec<String>);

impl Words {
    fn of(text: &str) -> Self {
        let parts = text.split(|c: char| !c.is_alphanumeric() && c != '+');
        Self(
            parts
                .filter(|part| !part.is_empty())
                .map(str::to_lowercase)
                .collect(),
        )
    }

    fn any(&self, words: &[&str]) -> bool {
        self.0.iter().any(|word| words.contains(&word.as_str()))
    }

    /// Two after one another: `WEB-DL`, `Dolby Vision`.
    fn both(&self, first: &str, second: &str) -> bool {
        self.0
            .windows(2)
            .any(|two| two[0] == first && two[1] == second)
    }

    /// `DDP` also as in `DDP5.1`.
    fn begins(&self, start: &str) -> bool {
        self.0.iter().any(|word| {
            word.strip_prefix(start)
                .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
        })
    }

    fn resolution(&self) -> Option<String> {
        let known: [(&str, &[&str]); 7] = [
            ("2160p", &["2160p", "4k", "uhd"]),
            ("1440p", &["1440p", "2k"]),
            ("1080p", &["1080p", "1080i", "fhd"]),
            ("720p", &["720p"]),
            ("576p", &["576p"]),
            ("480p", &["480p"]),
            ("360p", &["360p"]),
        ];
        let mut found = known.iter().filter(|(_, words)| self.any(words));
        // `1080p` beside `UHD BluRay` was made from one, and is what it says.
        let exact = known.iter().find(|(name, _)| self.any(&[name]));
        exact.or(found.next()).map(|(name, _)| (*name).to_owned())
    }

    fn quality(&self) -> Option<String> {
        let blu = self.any(&["bluray", "bdrip", "brrip", "bd"]) || self.both("blu", "ray");
        let dvd = self.any(&["dvd", "dvdrip", "dvd5", "dvd9"]);
        let name = if self.any(&["remux", "bdremux"]) {
            if dvd { "DVD REMUX" } else { "BluRay REMUX" }
        } else if blu {
            "BluRay"
        } else if self.any(&["webrip"]) || self.both("web", "rip") {
            "WEBRip"
        } else if self.any(&["webdl", "web"]) {
            "WEB-DL"
        } else if self.any(&["hdtv", "tvrip"]) {
            "HDTV"
        } else if dvd {
            "DVDRip"
        } else if self.any(&["cam", "hdcam", "camrip"]) {
            "CAM"
        } else if self.any(&["telesync", "hdts"]) {
            "TS"
        } else {
            return None;
        };
        Some(name.to_owned())
    }

    fn encode(&self) -> Option<String> {
        let name = if self.any(&["hevc", "x265", "h265"]) || self.both("h", "265") {
            "HEVC"
        } else if self.any(&["av1"]) {
            "AV1"
        } else if self.any(&["avc", "x264", "h264"]) || self.both("h", "264") {
            "AVC"
        } else {
            return None;
        };
        Some(name.to_owned())
    }

    fn visual(&self) -> Vec<String> {
        let hdr10_plus = self.any(&["hdr10+", "hdr10plus"]);
        let hdr10 = self.any(&["hdr10"]);
        [
            (
                self.any(&["dv", "dovi"]) || self.both("dolby", "vision"),
                "DV",
            ),
            (hdr10_plus, "HDR10+"),
            (hdr10, "HDR10"),
            (self.any(&["hdr"]) && !hdr10 && !hdr10_plus, "HDR"),
            (self.any(&["10bit"]) || self.both("10", "bit"), "10bit"),
        ]
        .into_iter()
        .filter(|(there, _)| *there)
        .map(|(_, tag)| tag.to_owned())
        .collect()
    }

    fn sound(&self) -> Vec<String> {
        let plus = self.begins("ddp") || self.begins("dd+") || self.begins("eac3");
        let master = self.any(&["dtshd"]) || self.both("dts", "hd");
        [
            (self.any(&["atmos", "ddpa"]), "Atmos"),
            (self.begins("truehd"), "TrueHD"),
            (master, "DTS-HD MA"),
            (self.begins("dts") && !master, "DTS"),
            (plus, "DD+"),
            (self.begins("ac3") || self.begins("dd"), "DD"),
            (self.begins("aac"), "AAC"),
            (self.begins("flac"), "FLAC"),
            (self.begins("opus"), "OPUS"),
        ]
        .into_iter()
        .filter(|(there, _)| *there)
        .map(|(_, tag)| tag.to_owned())
        .collect()
    }

    fn languages(&self, whole: &str) -> Vec<String> {
        let mut found: Vec<String> = vec![];
        for (name, flag) in LANGUAGES {
            let named = self.any(&[name.to_lowercase().as_str()]);
            let there = named || !flag.is_empty() && whole.contains(flag);
            if there && !found.iter().any(|known| known == name) {
                found.push(name.to_owned());
            }
        }
        found
    }
}

/// `5.1` where it's no part of a larger number.
fn channels(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    ["7.1", "5.1", "2.0"]
        .into_iter()
        .find(|layout| {
            text.match_indices(layout).any(|(at, _)| {
                let after = bytes.get(at + 3);
                let digit = |back: usize| {
                    let at = at.checked_sub(back);
                    at.is_some_and(|at| bytes[at].is_ascii_digit())
                };
                let longer = digit(1) || digit(2) && bytes[at - 1] == b'.';
                !after.is_some_and(u8::is_ascii_alphanumeric) && !longer
            })
        })
        .map(str::to_owned)
}

/// Who made it: what's after the last hyphen of its name.
fn group(filename: &str) -> Option<String> {
    let (stem, _) = filename.rsplit_once('.')?;
    let (_, group) = stem.rsplit_once('-')?;
    let plain = group.chars().all(|c| c.is_ascii_alphanumeric());
    (plain && (2..=20).contains(&group.len())).then(|| group.to_owned())
}

/// `[RD+]` and the like.
fn service(text: &str) -> Option<String> {
    text.split('[').skip(1).find_map(|rest| {
        let (inside, _) = rest.split_once(']')?;
        let code = inside.split([' ', '+', '⚡']).next()?;
        let mut known = SERVICES.iter();
        let (_, name) = known.find(|(short, _)| short.eq_ignore_ascii_case(code))?;
        Some((*name).to_owned())
    })
}

/// In bytes: `💾 12.3 GB`, `1,4GiB`.
fn size(text: &str) -> Option<f64> {
    let text = text.to_lowercase();
    for (unit, scale) in [("gb", 30), ("gib", 30), ("mb", 20), ("mib", 20)] {
        for (at, _) in text.match_indices(unit) {
            let whole = !text[at + unit.len()..].starts_with(|c: char| c.is_alphanumeric());
            let before = text[..at].trim_end();
            let digits = |c: char| c.is_ascii_digit() || c == '.' || c == ',';
            let from = before.rfind(|c| !digits(c)).map_or(0, |at| {
                at + before[at..].chars().next().map_or(1, char::len_utf8)
            });
            let number = before[from..].replace(',', ".").parse::<f64>();
            if let (true, Ok(number)) = (whole, number) {
                return Some(number * f64::from(1u32 << scale));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(name: &str, about: &str, filename: Option<&str>) -> Stream {
        let mut stream = Stream::default();
        let said = Said {
            name,
            about,
            filename,
        };
        said.tell(&mut stream);
        stream
    }

    #[test]
    fn reads_the_common_ways_of_saying_it() {
        let stream = told(
            "[RD+] Somewhere\n4k DV | HDR10+",
            "A.Film.2020.2160p.WEB-DL.DDP5.1.Atmos.DV.HDR10+.H.265-GROUP.mkv\n👤 12 💾 18.25 GB ⚙️ Site\n🇬🇧 / 🇮🇳",
            Some("A.Film.2020.2160p.WEB-DL.DDP5.1.Atmos.DV.HDR10+.H.265-GROUP.mkv"),
        );
        let file = &stream.parsed_file;
        assert_eq!(file.resolution.as_deref(), Some("2160p"));
        assert_eq!(file.quality.as_deref(), Some("WEB-DL"));
        assert_eq!(file.encode.as_deref(), Some("HEVC"));
        assert_eq!(file.release_group.as_deref(), Some("GROUP"));
        assert_eq!(file.visual_tags, ["DV", "HDR10+"]);
        assert_eq!(file.audio_tags, ["Atmos", "DD+"]);
        assert_eq!(file.audio_channels, ["5.1"]);
        assert_eq!(file.languages, ["English", "Hindi"]);
        assert_eq!(stream.service.as_deref(), Some("Real-Debrid"));
        assert_eq!(stream.cached, Some(true));
        assert_eq!(stream.size_label().as_deref(), Some("18.2 GB"));
    }

    #[test]
    fn says_nothing_it_wasnt_told() {
        let stream = told("Public library", "Watch it in full", None);
        assert_eq!(stream.parsed_file, ParsedFile::default());
        assert_eq!((stream.cached, stream.size), (None, None));
        assert_eq!(stream.said.as_deref(), Some("Watch it in full"));
        assert_eq!(told("[TB download] X", "", None).cached, Some(false));
    }

    #[test]
    fn isnt_led_astray_by_what_looks_alike() {
        let of = |name: &str| told("X", name, Some(name)).parsed_file;
        let made = of("Film.1080p.UHD.BluRay.x265.DTS-HD.MA.7.1-ONE.mkv");
        assert_eq!(made.resolution.as_deref(), Some("1080p"));
        assert_eq!(made.audio_tags, ["DTS-HD MA"]);
        assert_eq!(made.audio_channels, ["7.1"]);
        // A version, and a size.
        assert_eq!(of("Film.v15.1.720p").audio_channels, [""; 0]);
        assert_eq!(size("Season 2, 800MB each, GBR"), Some(800.0 * 1048576.0));
        assert_eq!(size("💾 1,5 GiB"), Some(1.5 * 1073741824.0));
    }
}
