//! Progress is local to a comparison. No model, history or checkpoint
//! mutations occur on a frame. Pause and manual seeking keep the same pair.
use super::*;
use std::time::Instant;

const SECONDS: f32 = 4.;
pub const MARGIN: f32 = 100.;

#[derive(Default)]
pub(super) struct Transition {
    progress: Option<f32>,
    last: Option<Instant>,
    pub(super) dragging: bool,
}

// r[impl migration.transition]
impl Transition {
    pub(super) fn toggle(&mut self, now: Instant) {
        if self.last.is_some() {
            self.tick(now);
            self.last = None;
        } else {
            if self.progress.is_none_or(|p| p >= 1.) {
                self.progress = Some(0.);
            }
            self.last = Some(now);
        }
    }
    fn tick(&mut self, now: Instant) -> bool {
        let Some(last) = self.last else { return false };
        let p = (self.progress.unwrap_or_default()
            + now.saturating_duration_since(last).as_secs_f32() / SECONDS)
            .min(1.);
        self.progress = Some(p);
        self.last = (p < 1.).then_some(now);
        self.last.is_some()
    }
    fn seek(&mut self, p: f32) {
        self.last = None;
        self.progress = Some(p.clamp(0., 1.));
    }
}

impl Review {
    pub fn tick(&mut self) -> bool {
        self.transition.tick(Instant::now())
    }

    pub fn progress(&self) -> Option<f32> {
        self.transition.progress
    }

    pub fn timeline_length(size: XY) -> f32 {
        (size.x - 2. * MARGIN).max(1.)
    }

    pub fn seek_at(&mut self, at: XY, size: XY, start: bool) -> bool {
        if self.comparison.is_none() {
            return false;
        }
        if start {
            if at.y < size.y - 36. {
                return false;
            }
            self.transition.dragging = true;
        }
        if !self.transition.dragging {
            return false;
        }
        self.transition
            .seek((at.x - MARGIN) / Self::timeline_length(size));
        true
    }

    pub fn endpoint(&self) -> (&Model, &Frame) {
        let index = if self.progress().is_some_and(|p| p < 0.5) {
            self.source.unwrap_or(self.current)
        } else {
            self.current
        };
        (
            &self.migration.checkpoints[index].model,
            &self.plan.frames[index],
        )
    }

    // Hold the combined diagram through the midpoint. In particular,
    // never swap geometry while the combined diagram is translucent.
    pub fn overlay_opacity(&self) -> f32 {
        self.progress().map_or(1., |p| {
            let x = (p.min(1. - p) / 0.4).clamp(0., 1.);
            x * x * (3. - 2. * x)
        })
    }
    pub(super) fn controls(&self, cx: &mut Context<Editor>) -> Div {
        let label = if self.transition.last.is_some() {
            "Pause"
        } else {
            match self.progress() {
                None => "Play transition",
                Some(p) if p >= 1. => "Replay",
                Some(_) => "Resume",
            }
        };
        div()
            .flex()
            .gap_2()
            .child(button(label, Command::Play, cx))
            .child(button("Show diff", Command::Static, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use std::time::Duration;
    // r[verify migration.transition]
    #[test]
    fn pause_seek_resume_and_replay() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut transition = Transition::default();
        transition.toggle(t);
        assert!(transition.tick(at(1)));
        assert_eq!(transition.progress, Some(0.25));
        transition.toggle(at(2));
        assert!(!transition.tick(at(20)));
        assert_eq!(transition.progress, Some(0.5));
        transition.seek(0.625);
        transition.toggle(at(21));
        assert!(transition.tick(at(22)));
        assert_eq!(transition.progress, Some(0.875));
        assert!(!transition.tick(at(23)));
        assert_eq!(transition.progress, Some(1.));
        transition.toggle(at(24));
        assert_eq!(transition.progress, Some(0.));
    }
}
