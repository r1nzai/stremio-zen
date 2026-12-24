//! Languages by either of their codes, or by name: mpv, addons and Stremio's settings each write
//! them their own way.

/// Two letters, three letters (each of them where there are two), name.
const KNOWN: &[(&str, &str, &str)] = &[
    ("af", "afr", "Afrikaans"),
    ("ar", "ara", "Arabic"),
    ("as", "asm", "Assamese"),
    ("be", "bel", "Belarusian"),
    ("bg", "bul", "Bulgarian"),
    ("bn", "ben", "Bengali"),
    ("bs", "bos", "Bosnian"),
    ("ca", "cat", "Catalan"),
    ("cs", "cze ces", "Czech"),
    ("cy", "wel cym", "Welsh"),
    ("da", "dan", "Danish"),
    ("de", "ger deu", "German"),
    ("el", "gre ell", "Greek"),
    ("en", "eng", "English"),
    ("es", "spa", "Spanish"),
    ("et", "est", "Estonian"),
    ("eu", "baq eus", "Basque"),
    ("fa", "per fas", "Persian"),
    ("fi", "fin", "Finnish"),
    ("fr", "fre fra", "French"),
    ("ga", "gle", "Irish"),
    ("gl", "glg", "Galician"),
    ("gu", "guj", "Gujarati"),
    ("he", "heb iw", "Hebrew"),
    ("hi", "hin", "Hindi"),
    ("hr", "hrv scr", "Croatian"),
    ("hu", "hun", "Hungarian"),
    ("hy", "arm hye", "Armenian"),
    ("id", "ind in", "Indonesian"),
    ("is", "ice isl", "Icelandic"),
    ("it", "ita", "Italian"),
    ("ja", "jpn", "Japanese"),
    ("ka", "geo kat", "Georgian"),
    ("kk", "kaz", "Kazakh"),
    ("km", "khm", "Khmer"),
    ("kn", "kan", "Kannada"),
    ("ko", "kor", "Korean"),
    ("la", "lat", "Latin"),
    ("lt", "lit", "Lithuanian"),
    ("lv", "lav", "Latvian"),
    ("mk", "mac mkd", "Macedonian"),
    ("ml", "mal", "Malayalam"),
    ("mn", "mon", "Mongolian"),
    ("mr", "mar", "Marathi"),
    ("ms", "may msa", "Malay"),
    ("my", "bur mya", "Burmese"),
    ("ne", "nep", "Nepali"),
    ("nl", "dut nld", "Dutch"),
    ("no", "nor nob nno nb nn", "Norwegian"),
    ("or", "ori", "Odia"),
    ("pa", "pan", "Punjabi"),
    ("pl", "pol", "Polish"),
    ("pt", "por", "Portuguese"),
    ("pb", "pob pt-br", "Portuguese (Brazil)"),
    ("ro", "rum ron mo", "Romanian"),
    ("ru", "rus", "Russian"),
    ("sa", "san", "Sanskrit"),
    ("si", "sin", "Sinhala"),
    ("sk", "slo slk", "Slovak"),
    ("sl", "slv", "Slovenian"),
    ("sq", "alb sqi", "Albanian"),
    ("sr", "srp scc", "Serbian"),
    ("sv", "swe", "Swedish"),
    ("sw", "swa", "Swahili"),
    ("ta", "tam", "Tamil"),
    ("te", "tel", "Telugu"),
    ("th", "tha", "Thai"),
    ("tl", "tgl fil", "Filipino"),
    ("tr", "tur", "Turkish"),
    ("uk", "ukr", "Ukrainian"),
    ("ur", "urd", "Urdu"),
    ("uz", "uzb", "Uzbek"),
    ("vi", "vie", "Vietnamese"),
    ("zh", "chi zho", "Chinese"),
    ("zt", "zht zh-tw zh-hant", "Chinese (Traditional)"),
];

/// What a language is told apart by: its three letters where it's known, else what it was called.
/// Empty when nothing says.
pub fn code(called: &str) -> String {
    let called = called.trim().to_lowercase().replace('_', "-");
    if matches!(called.as_str(), "" | "und" | "unknown" | "mul" | "zxx") {
        return String::new();
    }
    // `en-US` is English; `pt-br` is its own.
    let short = called.split('-').next().unwrap_or(&called);
    known(&called)
        .or_else(|| known(short))
        .map_or_else(|| called.clone(), |known| first(known.1).to_owned())
}

/// `eng`, `en-US` and `English` are all English. What isn't known is called what it's called.
pub fn name(called: &str) -> String {
    let code = code(called);
    if code.is_empty() {
        return "Unknown language".into();
    }
    known(&code).map_or_else(|| called.trim().to_owned(), |known| known.2.to_owned())
}

/// Whether it's the code of a language there's a name for.
pub fn is_known(code: &str) -> bool {
    known(code).is_some()
}

/// All its codes, for a player that compares them letter by letter.
pub fn codes(called: &str) -> Vec<String> {
    let code = code(called);
    known(&code).map_or_else(
        || vec![code.clone()],
        |(two, three, _)| three.split(' ').chain([*two]).map(str::to_owned).collect(),
    )
}

/// Every one there's a name for, by code, in the order of their names.
pub fn all() -> Vec<(&'static str, &'static str)> {
    let mut all: Vec<_> = KNOWN
        .iter()
        .map(|(_, three, name)| (first(three), *name))
        .collect();
    all.sort_by_key(|(_, name)| *name);
    all
}

fn first(codes: &str) -> &str {
    codes.split(' ').next().unwrap_or(codes)
}

fn known(called: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    KNOWN.iter().find(|(two, three, name)| {
        *two == called
            || three.split(' ').any(|code| code == called)
            || name.to_lowercase() == called
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_language_by_all_its_names() {
        for called in ["eng", "en", "en-US", "EN_gb", "English", " english "] {
            assert_eq!(
                (code(called), name(called)),
                ("eng".into(), "English".into())
            );
        }
        assert_eq!(code("deu"), code("ger"));
        assert_eq!(name("pob"), "Portuguese (Brazil)");
        assert_ne!(code("pt-BR"), code("pt"));
        assert_eq!(name("Klingon"), "Klingon");
        assert_eq!(
            (code("und"), name("")),
            (String::new(), "Unknown language".into())
        );
    }

    #[test]
    fn no_code_is_two_languages() {
        let codes: Vec<&str> = KNOWN
            .iter()
            .flat_map(|(two, three, _)| std::iter::once(*two).chain(three.split(' ')))
            .collect();
        for code in &codes {
            assert_eq!(
                codes.iter().filter(|other| other == &code).count(),
                1,
                "{code}"
            );
        }
    }
}
