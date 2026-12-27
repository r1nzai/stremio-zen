//! Glass over the picture. The controls are drawn above mpv's window, and nothing there can blur
//! what's in this one, so mpv does it: a shader of ours softens its finished picture under each
//! pane, with whatever plays, and in the same step as the frame it belongs to. Near a pane's edges
//! the picture is bent, as thick glass with round edges bends what's behind it. The app lays a
//! little tint and the light on the edges over that.
//!
//! Only `gpu-next` takes numbers for a shader while it runs, and only then is there glass.
//!
//! The shader only has the picture. For glass over the black beside it, a newer mpv can put its
//! picture there, enlarged and soft ([`Pane::beside`]); the app covers what isn't behind glass.

use std::fmt::Write;

/// So many panes at most; more are left out.
pub const PANES: usize = 6;
/// What's softer than this can be drawn at a quarter of the size.
const SMALLER: f32 = 4.0;
/// How much of its light the soft picture keeps where it goes on into the black beside it. There
/// the app takes as much away from mpv's, so that both look alike.
pub const BESIDE: f32 = 0.52;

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
    /// It lies on the black beside the picture too, and mpv's soft one is there. Then that's what
    /// is behind all of it, so that nobody sees where the sharp one ends.
    pub beside: bool,
}

/// All panes, in a window of this size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glass {
    pub panes: Vec<Pane>,
    pub window: (f32, f32),
    /// How soft the picture is behind them, as CSS's `blur()` counts it, in pixels.
    pub blur: f32,
    /// So many of the window's pixels are one of the app's.
    pub scale: f32,
}

impl Glass {
    /// The shader's numbers, as mpv's `glsl-shader-opts` wants them.
    pub(crate) fn numbers(&self) -> String {
        let seen = |pane: &&Pane| pane.seen > 0.0 && pane.width > 0.0 && pane.height > 0.0;
        let panes: Vec<_> = self.panes.iter().filter(seen).take(PANES).collect();
        // Without any it isn't run at all.
        let on = u8::from(!panes.is_empty());
        let mut all = format!(
            "glass_on={on},glass_blur={:.2},glass_wide={:.1},glass_high={:.1},glass_scale={:.3},\
             glass_beside={}",
            self.blur.clamp(1.0, 200.0),
            self.window.0,
            self.window.1,
            self.scale.clamp(0.5, 8.0),
            u8::from(panes.iter().any(|pane| pane.beside)),
        );
        for at in 0..PANES {
            let pane = panes.get(at).copied().copied().unwrap_or_default();
            let _ = write!(
                all,
                ",glass_x{at}={:.1},glass_y{at}={:.1},glass_w{at}={:.1},glass_h{at}={:.1},\
                 glass_r{at}={:.1},glass_a{at}={:.3},glass_b{at}={}",
                pane.x,
                pane.y,
                pane.width,
                pane.height,
                pane.round,
                pane.seen.min(1.0),
                u8::from(pane.beside),
            );
        }
        all
    }
}

/// How much of a pane is at `at`, how the picture is bent there (which way out is, and how far that
/// goes, 0 to 1), and whether it's of the picture in the black.
const BENT: &str = "\
void pane(vec2 at, float x, float y, float w, float h, float r, float a, float b,
          inout float glass, inout vec4 bent) {
  const float EDGE = 14.0;
  float d = outside(at, x, y, w, h, r);
  float here = a * clamp(0.5 - d, 0.0, 1.0);
  if (here <= glass) return;
  glass = here;
  // Which way is out turns slowly, or there'd be a line where the sides meet.
  float round_ = max(r, EDGE * glass_scale);
  vec2 from = at - vec2(x, y) - vec2(w, h) * 0.5;
  vec2 q = max(abs(from) - vec2(w, h) * 0.5 + round_, 0.0);
  float k = 1.0 - clamp(-d / (EDGE * glass_scale), 0.0, 1.0);
  bent = vec4(q / max(length(q), 0.001) * sign(from), k * k, b);
}
";

/// What's seen in the glass, as `soft`.
const BEHIND: &str = "\
  const float BEND = 24.0;
  vec2 pos = HOOKED_pos - bent.xy * bent.z * BEND * glass_scale * HOOKED_pt;
  vec2 large = vec2(glass_wide, glass_high) / HOOKED_size;
  vec2 filled = 0.5 + (pos - 0.5) / max(large.x, large.y);
  vec3 soft = GLASS_A_tex(mix(pos, filled, bent.w)).rgb;
  // Only a little soft: the middle of four places round it.
  vec2 by = 2.0 * glass_scale * HOOKED_pt;
  vec3 clear = (HOOKED_tex(pos + by * vec2(-1.0, -0.5)) + HOOKED_tex(pos + by * vec2(0.5, -1.0))
    + HOOKED_tex(pos + by * vec2(1.0, 0.5)) + HOOKED_tex(pos + by * vec2(-0.5, 1.0))).rgb * 0.25;
  soft = mix(soft, clear, min(1.8 * bent.z, 1.0));
  float grey = dot(soft, vec3(0.2126, 0.7152, 0.0722));
  // The edge is brighter: more of the light behind it is sent up there.
  float gain = 1.25 + 0.5 * bent.z;
  vec3 held = mix(vec3(grey), soft, 1.25) * gain / (1.0 + 1.7 * grey);
  // Over plain black the picture goes over into that, without a line in the glass.
  vec2 edge = min(HOOKED_pos, 1.0 - HOOKED_pos) * HOOKED_size / (2.0 * glass_blur);
  vec2 there = mix(vec2(1.0), smoothstep(0.0, 1.0, edge), step(1.001, large));
  soft = clamp(mix(held * there.x * there.y, soft * GLASS_BESIDE, bent.w), 0.0, 1.0);
";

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
    number("glass_scale", 8);
    number("glass_beside", 1);
    for at in 0..PANES {
        for side in ["x", "y", "w", "h", "r", "a", "b"] {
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
        "{place}bool needed(vec2 at) {{\n  if (glass_beside > 0.0) return true;\n  float reach = glass_blur * 3.0 + 8.0;\n{}  return false;\n}}\n",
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
             \x20 vec2 large = vec2(glass_wide, glass_high) / HOOKED_size;\n\
             \x20 float larger = mix(1.0, max(large.x, large.y), glass_beside);\n\
             \x20 float soft = max(glass_blur / larger / {SMALLER:.1}, 0.5);\n\
             \x20 vec4 sum = vec4(0.0);\n  float all = 0.0;\n\
             \x20 for (int n = -12; n <= 12; n++) {{\n\
             \x20   float at = float(n) * soft * 0.25;\n\
             \x20   float much = exp(-0.5 * at * at / (soft * soft));\n\
             \x20   vec2 half_ = 0.5 * {from}_pt;\n\
             \x20   sum += much * {from}_tex(clamp({from}_pos + {from}_pt * {way}, half_, 1.0 - half_));\n\
             \x20   all += much;\n  }}\n  return sum / all;\n}}\n"
        );
    }
    // Within `EDGE` of a pane's edge the picture is taken from further in, up to `BEND`, and is
    // less soft, so that it's seen to bend. What's bright is held back, so that words can be read
    // over a white picture too, and colours are made a little stronger. A pane that lies on what
    // mpv put beside the picture shows the same: the picture made large enough to fill the window.
    let behind = BEHIND.replace("GLASS_BESIDE", &format!("{BESIDE:.2}"));
    let _ = write!(
        all,
        "\n//!HOOK OUTPUT\n//!BIND HOOKED\n//!BIND GLASS_A\n//!WHEN glass_on\n//!DESC glass\n\
         {place}{BENT}vec4 hook() {{\n  vec4 sharp = HOOKED_texOff(0.0);\n\
         \x20 vec2 at = place(HOOKED_pos);\n  float glass = 0.0;\n  vec4 bent = vec4(0.0);\n{}\
         \x20 if (glass == 0.0) return sharp;\n{behind}\
         \x20 return mix(sharp, vec4(soft, sharp.a), glass);\n}}\n",
        each(
            "  pane(at, glass_x#, glass_y#, glass_w#, glass_h#, glass_r#, glass_a#, glass_b#, \
 glass, bent);\n"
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
                    beside: true,
                },
            ],
            window: (1920.0, 1080.0),
            blur: 18.0,
            scale: 1.0,
        };
        let numbers = glass.numbers();
        // One that isn't seen takes no place.
        assert!(numbers.contains("glass_x0=20.0,"), "{numbers}");
        assert!(numbers.starts_with("glass_on=1,"));
        assert!(numbers.contains("glass_beside=1,") && numbers.contains("glass_b0=1,"));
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
