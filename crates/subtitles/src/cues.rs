//! SRT, WebVTT and ASS: when each line shows, and what it says.

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    /// Seconds.
    pub start: f64,
    pub end: f64,
    /// Without its markup.
    pub text: String,
}

/// The lines in a file, by when they show. Empty if it's none of the kinds that are read.
pub fn read(bytes: &[u8]) -> Vec<Cue> {
    let text = text(bytes);
    let mut cues = if text
        .lines()
        .any(|line| line.trim_start().starts_with("Dialogue:"))
    {
        text.lines().filter_map(dialogue).collect()
    } else {
        blocks(&text)
    };
    cues.retain(|cue| cue.end > cue.start && cue.start >= 0.0);
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    cues
}

/// UTF-8 or UTF-16, and otherwise byte by byte: the times are read right in any case, and what's
/// shown on the picture is mpv's reading, not this one.
fn text(bytes: &[u8]) -> String {
    let wide = |from: fn([u8; 2]) -> u16| {
        let units = bytes[2..].as_chunks::<2>().0.iter().map(|two| from(*two));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).map_or_else(
            |_| bytes.iter().map(|&byte| byte as char).collect(),
            |text| text.trim_start_matches('\u{feff}').to_owned(),
        ),
    }
}

/// SRT and WebVTT: a line with times, and what's said until an empty one.
fn blocks(text: &str) -> Vec<Cue> {
    let mut cues: Vec<Cue> = vec![];
    let mut inside = false;
    for line in text.lines() {
        if let Some((start, end)) = times(line) {
            cues.push(Cue {
                start,
                end,
                text: String::new(),
            });
            inside = true;
        } else if line.trim().is_empty() {
            inside = false;
        } else if inside && let Some(cue) = cues.last_mut() {
            let said = plain(line, '<', '>');
            let said = plain(&said, '{', '}');
            if !cue.text.is_empty() && !said.trim().is_empty() {
                cue.text.push(' ');
            }
            cue.text.push_str(said.trim());
        }
    }
    cues
}

fn times(line: &str) -> Option<(f64, f64)> {
    let (start, rest) = line.split_once("-->")?;
    // WebVTT may say where on the picture after it.
    let end = rest.split_whitespace().next()?;
    Some((time(start)?, time(end)?))
}

/// `Dialogue: 0,0:01:02.50,0:01:04.00,Default,,0,0,0,,What's said`
fn dialogue(line: &str) -> Option<Cue> {
    let mut parts = line.trim_start().strip_prefix("Dialogue:")?.splitn(10, ',');
    parts.next()?;
    let (start, end) = (time(parts.next()?)?, time(parts.next()?)?);
    let said = plain(parts.nth(6)?, '{', '}');
    Some(Cue {
        start,
        end,
        text: said
            .replace("\\N", " ")
            .replace("\\n", " ")
            .trim()
            .to_owned(),
    })
}

/// `1:02:03,450`, `02:03.450`, `0:01:02.50`.
fn time(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    let mut seconds = 0.0;
    for part in text.split(':') {
        let part: f64 = part.trim().parse().ok()?;
        seconds = seconds * 60.0 + part;
    }
    Some(seconds)
}

fn plain(text: &str, opens: char, closes: char) -> String {
    let mut inside = false;
    text.chars()
        .filter(|&c| {
            let shown = !inside && c != opens;
            inside = c == opens || inside && c != closes;
            shown
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_common_kinds() {
        let srt = "1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Where were you?</i>\r\n- Out.\r\n\r\n2\r\n01:00:00,000 --> 01:00:01,000\r\nHome\r\n";
        let cues = read(srt.as_bytes());
        assert_eq!(cues.len(), 2);
        assert_eq!((cues[0].start, cues[0].end), (1.5, 3.0));
        assert_eq!(cues[0].text, "Where were you? - Out.");
        assert_eq!(cues[1].start, 3600.0);

        let vtt = "WEBVTT\n\nintro\n00:01.000 --> 00:02.000 line:80% align:center\nHello\n";
        assert_eq!(read(vtt.as_bytes())[0].text, "Hello");

        let ass = "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:05.10,0:00:07.00,Default,,0,0,0,,{\\an8}Wait,\\Nplease\n";
        let cues = read(ass.as_bytes());
        assert_eq!(cues[0].text, "Wait, please");
        assert_eq!(cues[0].start, 5.1);
    }

    #[test]
    fn reads_other_encodings_and_nonsense() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nOlá\n";
        let mut wide = vec![0xFF, 0xFE];
        wide.extend(srt.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(read(&wide)[0].text, "Olá");
        let latin: Vec<u8> = srt.chars().map(|c| c as u8).collect();
        assert_eq!(read(&latin)[0].text, "Olá");
        assert!(read(b"<html>404</html>").is_empty());
        assert!(read(b"").is_empty());
    }
}
