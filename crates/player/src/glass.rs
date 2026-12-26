//! Glass over the picture. The controls are drawn above mpv's window, and nothing there can blur
//! what's in this one, so mpv does it: a shader of ours softens its finished picture under each
//! pane, with whatever plays, and in the same step as the frame it belongs to. The app lays its
//! own tint and edges over that.
//!
//! Only `gpu-next` takes numbers for a shader while it runs, and only then is there glass.

use std::fmt::Write;

/// So many panes at most; more are left out.
pub const PANES: usize = 4;
/// What's softer than this can be drawn at a quarter of the size.
const SMALLER: f32 = 4.0;

/// Where the picture is behind glass, in pixels of the window that mpv draws in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pane {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Its corners.
    pub round: f32,
    /// How much of it is there, 0 to 1, for as it comes and goes.
    pub seen: f32,
}

/// All panes, in a window of this size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glass {
    pub panes: Vec<Pane>,
    pub window: (f32, f32),
    /// How soft the picture is behind them, as CSS's `blur()` counts it, in pixels.
    pub blur: f32,
}

impl Glass {
    /// The shader's numbers, as mpv's `glsl-shader-opts` wants them.
    pub(crate) fn numbers(&self) -> String {
        let seen = |pane: &&Pane| pane.seen > 0.0 && pane.width > 0.0 && pane.height > 0.0;
        let panes: Vec<_> = self.panes.iter().filter(seen).take(PANES).collect();
        // Without any it isn't run at all.
        let on = u8::from(!panes.is_empty());
        let mut all = format!(
            "glass_on={on},glass_blur={:.2},glass_wide={:.1},glass_high={:.1}",
            self.blur.clamp(1.0, 200.0),
            self.window.0,
            self.window.1,
        );
        for at in 0..PANES {
            let pane = panes.get(at).copied().copied().unwrap_or_default();
            let _ = write!(
                all,
                ",glass_x{at}={:.1},glass_y{at}={:.1},glass_w{at}={:.1},glass_h{at}={:.1},\
                 glass_r{at}={:.1},glass_a{at}={:.3}",
                pane.x,
                pane.y,
                pane.width,
                pane.height,
                pane.round,
                pane.seen.min(1.0),
            );
        }
        all
    }
}

/// The shader, in mpv's own format for them.
pub(crate) fn shader() -> String {
    let mut all =
        String::from("// Stremio Zen's glass over the picture. Written anew by the app.\n");
    let mut number = |name: &str, most: u32| {
        let _ = write!(
            all,
            "\n//!PARAM {name}\n//!TYPE DYNAMIC float\n//!MINIMUM -{most}\n//!MAXIMUM {most}\n0.0\n"
        );
    };
    number("glass_on", 1);
    number("glass_blur", 200);
    number("glass_wide", 100_000);
    number("glass_high", 100_000);
    for at in 0..PANES {
        for side in ["x", "y", "w", "h", "r", "a"] {
            number(&format!("glass_{side}{at}"), 100_000);
        }
    }
    let each = |line: &str| -> String {
        (0..PANES)
            .map(|at| line.replace('#', &at.to_string()))
            .collect()
    };
    // The picture is in the middle of its window, with black beside it or without.
    let place = "vec2 place(vec2 at) {\n\
                 \x20 return at * HOOKED_size + (vec2(glass_wide, glass_high) - HOOKED_size) * 0.5;\n\
                 }\n\
                 float outside(vec2 at, float x, float y, float w, float h, float r) {\n\
                 \x20 vec2 q = abs(at - vec2(x, y) - vec2(w, h) * 0.5) - vec2(w, h) * 0.5 + r;\n\
                 \x20 return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;\n\
                 }\n";
    // What's far from every pane isn't worked out.
    let needed = format!(
        "{place}bool needed(vec2 at) {{\n  float reach = glass_blur * 3.0 + 8.0;\n{}  return false;\n}}\n",
        each(
            "  if (glass_a# > 0.0 && outside(at, glass_x#, glass_y#, glass_w#, glass_h#, 0.0) < reach) \
             return true;\n"
        ),
    );
    let _ = write!(
        all,
        "\n//!HOOK OUTPUT\n//!BIND HOOKED\n//!SAVE GLASS_A\n//!WIDTH HOOKED.w {SMALLER} /\n\
         //!HEIGHT HOOKED.h {SMALLER} /\n//!WHEN glass_on\n//!DESC glass: a smaller picture\n\
         {needed}vec4 hook() {{\n  if (!needed(place(HOOKED_pos))) return vec4(0.0);\n\
         \x20 return (HOOKED_texOff(vec2(-1.0, -1.0)) + HOOKED_texOff(vec2(1.0, -1.0))\n\
         \x20   + HOOKED_texOff(vec2(-1.0, 1.0)) + HOOKED_texOff(vec2(1.0, 1.0))) * 0.25;\n}}\n"
    );
    for (from, to, way, says) in [
        ("GLASS_A", "GLASS_B", "vec2(at, 0.0)", "across"),
        ("GLASS_B", "GLASS_A", "vec2(0.0, at)", "down"),
    ] {
        let _ = write!(
            all,
            "\n//!HOOK OUTPUT\n//!BIND HOOKED\n//!BIND {from}\n//!SAVE {to}\n//!WIDTH {from}.w\n\
             //!HEIGHT {from}.h\n//!WHEN glass_on\n//!DESC glass: softer {says}\n\
             {needed}vec4 hook() {{\n  if (!needed(place({from}_pos))) return vec4(0.0);\n\
             \x20 float soft = max(glass_blur / {SMALLER:.1}, 0.5);\n\
             \x20 vec4 sum = vec4(0.0);\n  float all = 0.0;\n\
             \x20 for (int n = -12; n <= 12; n++) {{\n\
             \x20   float at = float(n) * soft * 0.25;\n\
             \x20   float much = exp(-0.5 * at * at / (soft * soft));\n\
             \x20   vec2 half_ = 0.5 * {from}_pt;\n\
             \x20   sum += much * {from}_tex(clamp({from}_pos + {from}_pt * {way}, half_, 1.0 - half_));\n\
             \x20   all += much;\n  }}\n  return sum / all;\n}}\n"
        );
    }
    // Stronger colours than the picture's, since the tint over them takes most away. What's bright
    // is held back, so that words can be read over a white picture too, and what's dark is lifted.
    // Where there's black beside the picture it goes over into that, without a line in the glass.
    let _ = write!(
        all,
        "\n//!HOOK OUTPUT\n//!BIND HOOKED\n//!BIND GLASS_A\n//!WHEN glass_on\n//!DESC glass\n\
         {place}vec4 hook() {{\n  vec4 sharp = HOOKED_texOff(0.0);\n\
         \x20 vec2 at = place(HOOKED_pos);\n  float glass = 0.0;\n{}\
         \x20 if (glass == 0.0) return sharp;\n\
         \x20 vec4 soft = GLASS_A_tex(GLASS_A_pos);\n\
         \x20 float grey = dot(soft.rgb, vec3(0.2126, 0.7152, 0.0722));\n\
         \x20 soft.rgb = clamp(mix(vec3(grey), soft.rgb, 1.8) * 2.0 / (1.0 + 2.6 * grey), 0.0, 1.0);\n\
         \x20 vec2 beside = step(vec2(1.0), vec2(glass_wide, glass_high) - HOOKED_size);\n\
         \x20 vec2 edge = min(HOOKED_pos, 1.0 - HOOKED_pos) * HOOKED_size / (2.0 * glass_blur);\n\
         \x20 vec2 there = mix(vec2(1.0), smoothstep(0.0, 1.0, edge), beside);\n\
         \x20 return mix(sharp, vec4(soft.rgb * there.x * there.y, soft.a), glass);\n}}\n",
        each(
            "  glass = max(glass, glass_a# * clamp(0.5 - outside(at, glass_x#, glass_y#, glass_w#, \
             glass_h#, glass_r#), 0.0, 1.0));\n"
        ),
    );
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_every_number_that_the_shader_has() {
        let glass = Glass {
            panes: vec![
                Pane {
                    seen: 0.0,
                    ..Pane::default()
                },
                Pane {
                    x: 20.0,
                    y: 900.0,
                    width: 1200.0,
                    height: 112.0,
                    round: 12.0,
                    seen: 0.5,
                },
            ],
            window: (1920.0, 1080.0),
            blur: 18.0,
        };
        let numbers = glass.numbers();
        // One that isn't seen takes no place.
        assert!(numbers.contains("glass_x0=20.0,"), "{numbers}");
        assert!(numbers.starts_with("glass_on=1,"));
        assert!(Glass::default().numbers().starts_with("glass_on=0,"));
        let shader = shader();
        let has: Vec<_> = shader
            .lines()
            .filter_map(|line| line.strip_prefix("//!PARAM "))
            .collect();
        let told: Vec<_> = numbers
            .split(',')
            .filter_map(|one| one.split('=').next())
            .collect();
        assert_eq!(has, told);
    }
}
