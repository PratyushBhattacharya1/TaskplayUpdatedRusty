//! The notification-area icons: drawing them at any size, and their short click
//! animations. Nothing here depends on Windows.
//!
//! The outlines below were measured from the files in `assets/icons`. Drawing
//! them keeps the icons sharp at every display scaling, not only at the sizes in
//! the files. Frames are drawn when they are needed rather than kept, because an
//! animation is over in a quarter of a second and the app is idle nearly all the
//! time.

use std::f32::consts::PI;
use std::time::{Duration, Instant};

use crate::model::Button;

/// Time between frames, in milliseconds.
pub const FRAME_MS: u32 = 30;
const FRAME: Duration = Duration::from_millis(FRAME_MS as u64);
const MORPH: Duration = Duration::from_millis(200);
const SLIDE: Duration = Duration::from_millis(270);

/// An animation in progress.
#[derive(Clone, Copy, Debug)]
pub struct Animation {
    started: Instant,
    /// How far in it began.
    skipped: Duration,
    length: Duration,
}

impl Animation {
    /// Starts `button`'s animation one frame in, so a click shows at once.
    /// Play/pause turns back from where `running` has got to; the others start
    /// over.
    pub fn start(button: Button, running: Option<Animation>, now: Instant) -> Self {
        let length = if button == Button::PlayPause { MORPH } else { SLIDE };
        let done = running
            .filter(|_| button == Button::PlayPause)
            .map_or(Duration::ZERO, |r| length.saturating_sub(r.elapsed(now)));
        Animation { started: now, skipped: done + FRAME, length }
    }

    /// How much of the animation is done, from 0 to 1, or `None` once it is over.
    pub fn progress(self, now: Instant) -> Option<f32> {
        let elapsed = self.elapsed(now);
        (elapsed < self.length).then_some(elapsed.as_secs_f32() / self.length.as_secs_f32())
    }

    fn elapsed(self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started) + self.skipped
    }
}

/// Outlines are in units of 1/16 of the icon, whatever its size in pixels.
const UNITS: f32 = 16.0;

type Point = [f32; 2];
/// A convex outline. Triangles repeat a corner.
type Quad = [Point; 4];

const fn bar(left: f32, top: f32, right: f32, bottom: f32) -> Quad {
    [[left, top], [right, top], [right, bottom], [left, bottom]]
}

const fn triangle(a: Point, b: Point, c: Point) -> Quad {
    [a, b, c, c]
}

/// The play triangle, cut down the middle.
const PLAY: [Quad; 2] = [
    [[3.2, 1.68], [8.57, 4.84], [8.57, 11.16], [3.2, 14.32]],
    [[8.57, 4.84], [13.94, 8.0], [13.94, 8.0], [8.57, 11.16]],
];
const PAUSE: [Quad; 2] = [bar(3.84, 2.56, 7.04, 13.44), bar(8.96, 2.56, 12.16, 13.44)];

// "Next". "Previous" is its mirror image.
const SKIP_ARROW: Quad = triangle([1.92, 2.54], [10.25, 8.0], [1.92, 13.46]);
const SKIP_BAR: Quad = bar(11.2, 1.92, 13.76, 14.08);
/// Both skip icons span 1.92 to 13.76.
const SKIP_MIRROR: f32 = 1.92 + 13.76;
/// The arrow disappears here, just short of the bar.
const SKIP_EDGE: f32 = 10.7;
/// Distance between the arrow that leaves and the one that follows it.
const SKIP_PITCH: f32 = 12.0;

/// The upper switch arrow. The lower one is the same turned half way round.
const SWITCH_ARROW: [Quad; 2] = [bar(1.0, 4.0, 10.0, 6.0), triangle([10.0, 1.0], [15.0, 5.0], [10.0, 9.0])];
/// The switch icon files are drawn this many pixels to the right and down.
const SWITCH_SHIFT: f32 = 0.5;

/// Draws one frame as the contents of an icon resource. `playing` is the state
/// play/pause is changing to and `t` is the animation's progress. An icon at
/// rest is the last frame, 1.
pub fn frame(button: Button, playing: bool, t: f32, size: usize, dark: bool) -> Vec<u8> {
    icon_image(&coverage(button, playing, t, size), size, if dark { 56 } else { 255 })
}

/// How much of each pixel the frame covers, row by row from the top.
fn coverage(button: Button, playing: bool, t: f32, size: usize) -> Vec<f32> {
    let eased = (1.0 - (PI * t).cos()) / 2.0;
    let mut canvas = Canvas { size, pixels: vec![0.0; size * size] };
    match button {
        Button::PlayPause => {
            let along = if playing { eased } else { 1.0 - eased };
            for (from, to) in PLAY.iter().zip(&PAUSE) {
                let mix = |i: usize, axis: usize| from[i][axis] + (to[i][axis] - from[i][axis]) * along;
                canvas.fill([0, 1, 2, 3].map(|i| [mix(i, 0), mix(i, 1)]), [0.0, UNITS]);
            }
        }
        Button::Next | Button::Previous => {
            let flip = |x: f32| if button == Button::Previous { SKIP_MIRROR - x } else { x };
            let place = |quad: Quad, along: f32| quad.map(|[x, y]| [flip(x + along), y]);
            let edge = if button == Button::Previous { [flip(SKIP_EDGE), UNITS] } else { [0.0, SKIP_EDGE] };
            let along = eased * SKIP_PITCH;
            canvas.fill(place(SKIP_ARROW, along), edge);
            canvas.fill(place(SKIP_ARROW, along - SKIP_PITCH), edge);
            canvas.fill(place(SKIP_BAR, 0.0), [0.0, UNITS]);
        }
        Button::Switch => {
            let nudge = SWITCH_SHIFT * UNITS / size as f32;
            for along in [eased * UNITS, (eased - 1.0) * UNITS] {
                for part in SWITCH_ARROW {
                    let upper = part.map(|[x, y]| [x + along + nudge, y + nudge]);
                    let lower = part.map(|[x, y]| [UNITS - x - along + nudge, UNITS - y + nudge]);
                    canvas.fill(upper, [0.0, UNITS]);
                    canvas.fill(lower, [0.0, UNITS]);
                }
            }
        }
    }
    canvas.pixels
}

struct Canvas {
    size: usize,
    pixels: Vec<f32>,
}

impl Canvas {
    /// Adds a convex outline, leaving out anything beyond `clip`'s left and
    /// right. Where outlines overlap the coverage adds up; packing caps it.
    fn fill(&mut self, quad: Quad, clip: [f32; 2]) {
        /// Scan lines per pixel. Coverage along each line is exact.
        const LINES: usize = 16;
        let scale = self.size as f32 / UNITS;
        for line in 0..self.size * LINES {
            let y = (line as f32 + 0.5) / LINES as f32 / scale;
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for i in 0..quad.len() {
                let ([x0, y0], [x1, y1]) = (quad[i], quad[(i + 1) % quad.len()]);
                if (y0 <= y) != (y1 <= y) {
                    let x = x0 + (x1 - x0) * (y - y0) / (y1 - y0);
                    (left, right) = (left.min(x), right.max(x));
                }
            }
            let (left, right) = (left.max(clip[0]) * scale, right.min(clip[1]) * scale);
            if left >= right {
                continue;
            }
            let row = line / LINES * self.size;
            for x in left as usize..(right.ceil() as usize).min(self.size) {
                let covered = right.min(x as f32 + 1.0) - left.max(x as f32);
                self.pixels[row + x] += covered / LINES as f32;
            }
        }
    }
}

/// Packs coverage into the format of a 32-bit image inside an `.ico` file: a
/// `BITMAPINFOHEADER`, BGRA rows from the bottom up, then a 1-bit mask, which
/// Windows ignores when there is an alpha channel.
fn icon_image(coverage: &[f32], size: usize, shade: u8) -> Vec<u8> {
    let mask = size.div_ceil(32) * 4 * size;
    let mut image = Vec::with_capacity(40 + size * size * 4 + mask);
    image.extend(40u32.to_le_bytes());
    image.extend((size as u32).to_le_bytes());
    image.extend((size as u32 * 2).to_le_bytes()); // the image and the mask
    image.extend(1u16.to_le_bytes()); // planes
    image.extend(32u16.to_le_bytes()); // bits per pixel
    image.resize(40, 0);
    for row in coverage.rchunks(size) {
        for alpha in row {
            image.extend([shade, shade, shade, (alpha.min(1.0) * 255.0).round() as u8]);
        }
    }
    image.resize(image.len() + mask, 0);
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [usize; 8] = [12, 16, 20, 24, 28, 32, 40, 48];

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    /// The 32-bit image of `size` pixels in an `.ico` file, as coverage.
    fn icon_file(name: &str, size: usize) -> Vec<f32> {
        let path = format!("{}/assets/icons/{name}.ico", env!("CARGO_MANIFEST_DIR"));
        let file = std::fs::read(path).unwrap();
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let entry = (0..usize::from(file[4])).map(|i| 6 + i * 16).find(|&e| usize::from(file[e]) == size);
        let pixels = number(entry.unwrap() + 12) + 40;
        let rows = file[pixels..pixels + size * size * 4].chunks(size * 4).rev();
        rows.flat_map(|row| row.chunks(4).map(|p| f32::from(p[3]) / 255.0)).collect()
    }

    #[test]
    fn animations_start_and_end_on_the_icon_files() {
        for (button, playing, before, after) in [
            (Button::PlayPause, true, "Play", "Pause"),
            (Button::PlayPause, false, "Pause", "Play"),
            (Button::Next, false, "Forward", "Forward"),
            (Button::Previous, false, "Backward", "Backward"),
        ] {
            for size in [16, 32, 48] {
                for (t, name) in [(0.0, before), (1.0, after)] {
                    let drawn = coverage(button, playing, t, size);
                    let apart: f32 =
                        drawn.iter().zip(icon_file(name, size)).map(|(a, b)| (a - b).abs()).sum();
                    let apart = apart / (size * size) as f32;
                    assert!(apart < 0.01, "{name} at {size} px differs by {apart}");
                }
            }
        }
    }

    #[test]
    fn every_frame_moves() {
        for button in Button::TRAY_ORDER {
            for size in SIZES {
                let frames: Vec<_> = (0..=8).map(|i| coverage(button, true, i as f32 / 8.0, size)).collect();
                for (i, pair) in frames.windows(2).enumerate() {
                    assert_ne!(pair[0], pair[1], "{button:?} stands still at frame {i}");
                }
            }
        }
    }

    #[test]
    fn skips_and_switch_end_where_they_began() {
        for button in [Button::Previous, Button::Next, Button::Switch] {
            for size in SIZES {
                let (first, last) = (coverage(button, false, 0.0, size), coverage(button, false, 1.0, size));
                assert!(first.iter().zip(&last).all(|(a, b)| (a - b).abs() < 0.001), "{button:?} {size}");
            }
        }
    }

    #[test]
    fn a_click_shows_the_second_frame_at_once_and_ends_on_time() {
        let now = Instant::now();
        let slide = Animation::start(Button::Next, None, now);
        assert!((slide.progress(now).unwrap() - 30.0 / 270.0).abs() < 1e-6);
        assert!(slide.progress(at(now, 239)).is_some());
        assert!(slide.progress(at(now, 240)).is_none());
        // Clicking again starts over.
        let again = Animation::start(Button::Next, Some(slide), at(now, 100));
        assert_eq!(again.progress(at(now, 100)), slide.progress(now));
    }

    #[test]
    fn play_pause_turns_back_from_where_it_is() {
        let now = Instant::now();
        let there = Animation::start(Button::PlayPause, None, now);
        let turned = at(now, 30);
        let back = Animation::start(Button::PlayPause, Some(there), turned);
        // 60 of 200 ms done, so 140 ms counts as done on the way back, plus a frame.
        assert!((back.progress(turned).unwrap() - 170.0 / 200.0).abs() < 1e-6);
        assert!(back.progress(at(turned, 30)).is_none());
        // An animation that already ended doesn't shorten the next one.
        let later = Animation::start(Button::PlayPause, Some(there), at(now, 5000));
        assert!((later.progress(at(now, 5000)).unwrap() - 30.0 / 200.0).abs() < 1e-6);
    }

    #[test]
    fn frames_are_packed_like_an_icon_file() {
        let image = frame(Button::PlayPause, true, 1.0, 16, true);
        assert_eq!(image.len(), 40 + 16 * 16 * 4 + 16 * 4);
        assert_eq!(image[..16], [40, 0, 0, 0, 16, 0, 0, 0, 32, 0, 0, 0, 1, 0, 32, 0]);
        // Eight rows up, in the left bar and then between the bars.
        let pixel = |x: usize| &image[40 + (8 * 16 + x) * 4..][..4];
        assert_eq!(pixel(5), [56, 56, 56, 255]);
        assert_eq!(pixel(8)[3], 10);
        assert_eq!(frame(Button::PlayPause, true, 1.0, 16, false)[40..43], [255, 255, 255]);
    }
}
