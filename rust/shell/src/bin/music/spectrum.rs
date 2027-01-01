//! The bars that dance. They listen to what comes out of the speakers, which is not written
//! anywhere, and only while they are in view.

use std::{
    f32::consts::PI,
    io::Read,
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError},
};

use iced::futures::Stream;
use shell::feeds::worker;

pub const BARS: usize = 19;
pub type Levels = [f32; BARS];

const RATE: usize = 22050;
const WINDOW: usize = 1024;
/// How much is new each time: 25 pictures a second.
const STEP: usize = RATE / 25;

static LISTENER: Mutex<Option<Child>> = Mutex::new(None);

/// The thread is asleep waiting for sound, so somebody else has to end it.
pub fn stop() {
    if let Some(mut child) = LISTENER.lock().unwrap_or_else(PoisonError::into_inner).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

pub fn watch() -> impl Stream<Item = Levels> {
    worker("spectrum", |emit| {
        stop();
        let rate = format!("--rate={RATE}");
        let args = ["--raw", "--format=s16le", &rate, "--channels=1", "--device=@DEFAULT_MONITOR@", "--latency-msec=40", "--client-name=drg-music"];
        // Without it, the bars stay down and the music sounds the same.
        let Ok(mut child) = Command::new("parec").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return };
        let mut sound = child.stdout.take().expect("it was asked for");
        *LISTENER.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
        let (mut samples, mut new) = ([0.0; WINDOW], [0u8; STEP * 2]);
        while sound.read_exact(&mut new).is_ok() {
            samples.copy_within(STEP.., 0);
            for (to, from) in samples[WINDOW - STEP..].iter_mut().zip(new.as_chunks::<2>().0) {
                *to = f32::from(i16::from_le_bytes(*from)) / 32768.0;
            }
            if !emit(levels(&samples)) {
                return;
            }
        }
    })
}

/// From 0 to 1, from low to high notes, each bar as wide as the ear hears it.
fn levels(samples: &[f32; WINDOW]) -> Levels {
    let (mut re, mut im) = (*samples, [0.0; WINDOW]);
    for (n, s) in re.iter_mut().enumerate() {
        *s *= 0.5 - 0.5 * (2.0 * PI * n as f32 / WINDOW as f32).cos();
    }
    transform(&mut re, &mut im);
    let (low, high) = (50f32, 10000f32);
    let bin = |n: usize| (low * (high / low).powf(n as f32 / BARS as f32) * WINDOW as f32 / RATE as f32).round() as usize;
    std::array::from_fn(|n| {
        let from = bin(n).max(1);
        let loudest = (from..bin(n + 1).max(from + 1)).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max);
        // A full tone gives a quarter of the window. High notes are weaker in any music.
        let decibels = 20.0 * (loudest / (WINDOW as f32 / 4.0)).max(1e-6).log10() + n as f32 * 0.9;
        ((decibels + 58.0) / 52.0).clamp(0.0, 1.0)
    })
}

/// The fast Fourier transform, in place. The length has to be a power of two.
fn transform(re: &mut [f32; WINDOW], im: &mut [f32; WINDOW]) {
    for i in 0..WINDOW {
        let j = i.reverse_bits() >> (usize::BITS - WINDOW.trailing_zeros());
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= WINDOW {
        let half = size / 2;
        for k in 0..half {
            let (s, c) = (-2.0 * PI * k as f32 / size as f32).sin_cos();
            for a in (k..WINDOW).step_by(size) {
                let b = a + half;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        size *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::{BARS, PI, RATE, WINDOW, levels};

    fn tone(hertz: f32) -> [f32; WINDOW] {
        std::array::from_fn(|n| (2.0 * PI * hertz * n as f32 / RATE as f32).sin() * 0.5)
    }

    #[test]
    fn each_note_in_its_bar() {
        assert!(levels(&[0.0; WINDOW]).iter().all(|l| *l == 0.0));
        let highest = |hertz| {
            let all = levels(&tone(hertz));
            (0..BARS).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap()
        };
        let (low, middle, high) = (highest(90.0), highest(1000.0), highest(8000.0));
        assert!(low < 4 && (8..13).contains(&middle) && high > 16, "{low} {middle} {high}");
        assert!(levels(&tone(1000.0))[2] < 0.3);
    }
}
