//! The animated scene of a theme as one more widget.

use std::{
    fmt,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

use scenes::{Scene, Moment, Material};
use iced::{
    Event, Point, Rectangle, keyboard, mouse, touch,
    widget::{Action, shader::{self, Viewport}},
    wgpu, window,
};

/// Thirty a second: these scenes move slowly, and it takes half the work of sixty.
const STEP: Duration = Duration::from_micros(33_333);

/// When the next frame goes. Counted from the moment the last one was due, not from the one it
/// arrived, so that delays do not add up: with a steady pace each frame lasts two of the screen.
fn next(due: Option<Instant>, now: Instant) -> Instant {
    match due {
        Some(due) if due > now => due,
        Some(due) if now - due < STEP => due + STEP,
        _ => now + STEP,
    }
}

/// The same one can be drawn on several monitors at once: sharing is cheap.
#[derive(Clone)]
pub struct SceneView {
    material: Arc<Material>,
    started: Instant,
    seed: f32,
    /// Seconds it takes to fade in.
    fade_in: f32,
    cursor: bool,
}

impl SceneView {
    pub fn new(material: Material, fade_in: f32, cursor: bool) -> Self {
        Self::shared(Arc::new(material), fade_in, cursor)
    }

    pub fn shared(material: Arc<Material>, fade_in: f32, cursor: bool) -> Self {
        // Nanoseconds are enough for it to start differently each time.
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        Self { material, started: Instant::now(), seed: nanos as f32 / 1e9, fade_in, cursor }
    }

    /// Whether it lets nothing of what is behind it show.
    pub fn covers(&self) -> bool {
        self.seconds() > self.fade_in
    }

    pub fn seconds(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }
}

/// Tells a person's hand from the noise there is when a window opens.
#[derive(Debug, Default)]
pub struct Waking {
    cursor: Option<Point>,
}

/// On start there are mouse movements that nobody made.
const GRACE: f32 = 0.6;
const SHAKE: f32 = 12.0;

impl Waking {
    /// Whether this event closes a screensaver that has been on for `seconds`.
    pub fn by(&mut self, event: &Event, seconds: f32) -> bool {
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed { .. })
            | Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })
            | Event::Touch(touch::Event::FingerPressed { .. }) => true,
            Event::Mouse(mouse::Event::CursorMoved { position }) if seconds >= GRACE => self.cursor.get_or_insert(*position).distance(*position) > SHAKE,
            _ => false,
        }
    }
}

impl<M> shader::Program<M> for SceneView {
    /// When its next frame is due.
    type State = Option<Instant>;
    type Primitive = Quad;

    /// Whoever draws it does not have to ask for the next frame.
    fn update(&self, due: &mut Option<Instant>, event: &Event, _: Rectangle, _: mouse::Cursor) -> Option<Action<M>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return None };
        if !self.material.moves() && self.covers() {
            return None;
        }
        let at = next(*due, *now);
        *due = Some(at);
        Some(Action::request_redraw_at(at))
    }

    fn draw(&self, _: &Option<Instant>, _: mouse::Cursor, _: Rectangle) -> Quad {
        let t = self.seconds();
        let opacity = if self.fade_in > 0.0 { (t / self.fade_in).min(1.0) } else { 1.0 };
        Quad { material: self.material.clone(), second: t, seed: self.seed, opacity: opacity * opacity * (3.0 - 2.0 * opacity) }
    }

    fn mouse_interaction(&self, _: &Option<Instant>, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        if self.cursor { mouse::Interaction::default() } else { mouse::Interaction::Hidden }
    }
}

pub struct Quad {
    material: Arc<Material>,
    second: f32,
    seed: f32,
    opacity: f32,
}

impl fmt::Debug for Quad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Quad").field("second", &self.second).finish_non_exhaustive()
    }
}

/// The scenes already on the graphics card. They go as soon as nobody uses them.
pub struct Pipe {
    kind: wgpu::TextureFormat,
    ready: Vec<(Weak<Material>, Scene)>,
}

impl Pipe {
    fn of(&self, m: &Arc<Material>) -> Option<&Scene> {
        self.ready.iter().find(|(w, _)| std::ptr::eq(w.as_ptr(), Arc::as_ptr(m))).map(|(_, e)| e)
    }
}

impl shader::Pipeline for Pipe {
    fn new(_: &wgpu::Device, _: &wgpu::Queue, kind: wgpu::TextureFormat) -> Self {
        Self { kind, ready: Vec::new() }
    }
}

impl shader::Primitive for Quad {
    type Pipeline = Pipe;

    fn prepare(&self, pipe: &mut Pipe, gpu: &wgpu::Device, queue: &wgpu::Queue, place: &Rectangle, view: &Viewport) {
        pipe.ready.retain(|(m, _)| m.strong_count() > 0);
        if pipe.of(&self.material).is_none() {
            pipe.ready.push((Arc::downgrade(&self.material), Scene::new(gpu, queue, pipe.kind, &self.material)));
        }
        if let Some(scene) = pipe.of(&self.material) {
            let k = view.scale_factor();
            scene.prepare(queue, &Moment { second: self.second, seed: self.seed, origin: [place.x * k, place.y * k], size: [place.width * k, place.height * k], opacity: self.opacity });
        }
    }

    fn draw(&self, pipe: &Pipe, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(scene) = pipe.of(&self.material) {
            scene.paint(pass);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nudge_does_not_wake_it() {
        let to = |x| Event::Mouse(mouse::Event::CursorMoved { position: Point::new(x, 0.0) });
        let mut w = Waking::default();
        assert!(!w.by(&to(500.0), 0.1)); // the window has just opened
        assert!(!w.by(&to(100.0), 1.0));
        assert!(!w.by(&to(108.0), 1.1));
        assert!(w.by(&to(130.0), 1.2));
        assert!(w.by(&Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), 0.0));
    }

    #[test]
    fn a_steady_pace() {
        let start = Instant::now();
        let late = Duration::from_millis(4);
        assert_eq!(next(None, start), start + STEP);
        // A late frame does not delay the next one, and an early one changes nothing.
        assert_eq!(next(Some(start), start + late), start + STEP);
        assert_eq!(next(Some(start + late), start), start + late);
        // After a pause, it does not run to catch up.
        assert_eq!(next(Some(start), start + STEP * 9), start + STEP * 10);
    }
}
