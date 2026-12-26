//! Hearing a film without playing it: how loud its speech is, for telling where subtitles belong.
//!
//! A second mpv opens the same link, without a picture and as fast as it comes in, and a filter
//! writes the level of each twentieth of a second to a file.

use std::{
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use crate::{Failure, Library, Media, Options, Phase, Player, Track};

/// Seconds between two levels.
pub const LEVEL_EACH: f64 = 0.05;

pub struct Ear {
    player: Option<Player>,
    file: PathBuf,
    read: u64,
    from: f64,
    time: f64,
    db: Vec<f32>,
}

impl Ear {
    /// Hears `track` of `media`, from `from` on for `seconds` at most.
    pub fn listen(
        library: &Library,
        media: &Media,
        track: Option<&Track>,
        from: f64,
        seconds: f64,
    ) -> Result<Self, Failure> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let file = std::env::temp_dir().join(format!(
            "stremio-zen-heard-{}-{}.txt",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        // Where there's a centre channel, that's where people speak and little else is.
        let centre = track
            .and_then(|track| track.channels)
            .is_some_and(|channels| channels >= 6);
        let filter = filter(&file, centre);
        let extra = [
            ("vo", "null"),
            ("vid", "no"),
            ("ao", "null"),
            ("ao-null-untimed", "yes"),
            ("untimed", "yes"),
            ("ad-lavc-downmix", "no"),
            ("demuxer-max-bytes", "48MiB"),
            ("demuxer-max-back-bytes", "0"),
            ("length", &seconds.to_string()),
            ("af", &filter),
        ];
        let options = Options {
            window: None,
            glass: None,
            extra: extra
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        };
        let player = Player::new(library, options, || {})?;
        player.load(&Media {
            start: from,
            ..media.clone()
        });
        if let Some(track) = track {
            player.set_audio(Some(track.id));
        }
        Ok(Self {
            player: Some(player),
            file,
            read: 0,
            from,
            time: from,
            db: vec![],
        })
    }

    /// What it has heard so far, in decibels from `from` on, and whether there's more to come.
    pub fn heard(&mut self) -> (&[f32], bool) {
        let more = !matches!(
            self.player.as_ref().map(|player| player.state().phase),
            None | Some(Phase::Ended | Phase::Failed(_) | Phase::Idle)
        );
        if let Err(error) = self.read()
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("what was heard can't be read: {error}");
        }
        (&self.db, more)
    }

    fn read(&mut self) -> std::io::Result<()> {
        let mut file = BufReader::new(File::open(&self.file)?);
        file.seek(SeekFrom::Start(self.read))?;
        let mut line = String::new();
        // A line without an end is still being written.
        while file.read_line(&mut line)? > 0 && line.ends_with('\n') {
            self.read += line.len() as u64;
            self.line(line.trim_end());
            line.clear();
        }
        Ok(())
    }

    fn line(&mut self, line: &str) {
        if let Some((_, time)) = line.split_once("pts_time:") {
            self.time = time.trim().parse().unwrap_or(self.time);
        } else if let Some((_, level)) = line.split_once("RMS_level=") {
            let at = ((self.time - self.from) / LEVEL_EACH).round();
            // After a gap the next one still goes where it belongs.
            if (0.0..1e6).contains(&at) {
                let level = level.parse::<f32>().ok().filter(|level| level.is_finite());
                self.db.resize(self.db.len().max(at as usize + 1), -90.0);
                self.db[at as usize] = level.unwrap_or(-90.0);
            }
        }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        // mpv has the file open until it's gone.
        drop(self.player.take());
        let _ = std::fs::remove_file(&self.file);
    }
}

fn filter(file: &Path, centre: bool) -> String {
    let centre = if centre { "pan=mono|c0=FC," } else { "" };
    let graph = format!(
        "{centre}aresample=16000,aformat=channel_layouts=mono,highpass=f=250,lowpass=f=3500,\
         asetnsamples=n=800,\
         astats=metadata=1:reset=1:measure_perchannel=none:measure_overall=RMS_level,\
         ametadata=mode=print:direct=1:key=lavfi.astats.Overall.RMS_level:file={}",
        escaped(&file.to_string_lossy())
    );
    // By its length: nothing in it is taken for the end.
    format!("lavfi=graph=%{}%{graph}", graph.len())
}

/// ffmpeg reads it twice: as a filter's option, and before that as part of the graph.
fn escaped(path: &str) -> String {
    let behind = |text: &str, special: &str| -> String {
        text.chars()
            .flat_map(|c| special.contains(c).then_some('\\').into_iter().chain([c]))
            .collect()
    };
    let option = behind(&path.replace(std::path::MAIN_SEPARATOR, "/"), "\\':");
    behind(&option, "\\'[],;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_survives_ffmpegs_reading() {
        assert_eq!(
            escaped("C:/Users/Ana O'Neil/a,b.txt"),
            "C\\\\:/Users/Ana O\\\\\\'Neil/a\\,b.txt"
        );
    }
}
