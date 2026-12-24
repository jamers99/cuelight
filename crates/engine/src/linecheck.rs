//! The line check: brings up one light at a time in cable order, so someone
//! watching can spot a DMX cable that isn't plugged in. DMX only goes one
//! way, so the app can't tell whether a light came on; the person marks the
//! ones that didn't.
//!
//! It only covers the output while it runs. The cue, live changes, master and
//! blackout carry on underneath and are what's left when it ends. It's never
//! saved. Like the fades, it's given the time and never reads a clock.

use std::collections::BTreeSet;

use serde::Serialize;

/// How long each light stays up before the next one.
pub const SECONDS_PER_LIGHT: f64 = 2.5;
/// A check left on hold this long, with nobody touching it, ends by itself.
/// Long enough to go up a ladder and reseat a cable.
pub const HOLD_LIMIT: f64 = 600.0;

/// How a check came to an end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// It got to the last light.
    Finished,
    /// Someone stopped it, or went on with the show.
    Stopped,
    /// It was left on hold too long.
    TimedOut,
}

/// What to look at for a light that didn't come on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "look_at", rename_all = "snake_case")]
pub enum Hint {
    /// The cable into it. `before` is the light it comes from; `None` is the
    /// ENTTEC box.
    Cable { before: Option<String> },
    /// The light itself (address, mode, power): one further along came on, so
    /// the signal gets past it.
    Light,
    /// It's further along than `first`, which didn't come on either, so that
    /// one comes first.
    After { first: String },
}

/// A light the person said didn't come on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DarkLight {
    pub light: String,
    #[serde(flatten)]
    pub hint: Hint,
}

/// What the screens show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineCheckState {
    /// The light that's up, or was last.
    pub light: String,
    /// Which one it is, from 1.
    pub position: usize,
    pub count: usize,
    pub held: bool,
    /// Set once it's over and only the results are left to read.
    pub ended: Option<Ended>,
    /// The lights marked as not coming on, in cable order.
    pub dark: Vec<DarkLight>,
    /// Lights left out because the app can't bring them up, like one whose
    /// fixture isn't in the library.
    pub skipped: Vec<String>,
}

/// A check that's running, or the results of the last one.
///
/// `order` in these methods is the lights to check, by id, in cable order. It
/// comes in fresh each time, as the lights can change during a check.
#[derive(Debug, Clone)]
pub struct LineCheck {
    light: String,
    index: usize,
    /// When this light came up, or someone last touched the check.
    since: f64,
    held: bool,
    ended: Option<Ended>,
    /// Lights that had their turn.
    passed: BTreeSet<String>,
    dark: BTreeSet<String>,
}

impl LineCheck {
    /// `None` when there's nothing to check.
    pub fn start(order: &[String], now: f64) -> Option<LineCheck> {
        Some(LineCheck {
            light: order.first()?.clone(),
            index: 0,
            since: now,
            held: false,
            ended: None,
            passed: BTreeSet::new(),
            dark: BTreeSet::new(),
        })
    }

    pub fn running(&self) -> bool {
        self.ended.is_none()
    }

    /// The light to bring up, while it's running.
    pub fn lit(&self) -> Option<&str> {
        self.running().then_some(self.light.as_str())
    }

    pub fn has_dark(&self) -> bool {
        !self.dark.is_empty()
    }

    pub fn end(&mut self, how: Ended) {
        if self.running() {
            self.ended = Some(how);
        }
    }

    /// Time for [`LineCheck::advance`].
    pub fn due(&self, now: f64) -> bool {
        let limit = if self.held {
            HOLD_LIMIT
        } else {
            SECONDS_PER_LIGHT
        };
        self.running() && now - self.since >= limit
    }

    /// This light's time is up. Goes one light at a time however late it is,
    /// so a stall never skips a light nobody got to see.
    pub fn advance(&mut self, order: &[String], now: f64) {
        if self.held {
            self.end(Ended::TimedOut);
        } else {
            self.forward(order, now);
        }
    }

    fn forward(&mut self, order: &[String], now: f64) {
        self.passed.insert(self.light.clone());
        if self.index + 1 < order.len() {
            self.show(order, self.index + 1, now);
        } else {
            self.end(Ended::Finished);
        }
    }

    fn show(&mut self, order: &[String], index: usize, now: f64) {
        self.index = index;
        self.light = order[index].clone();
        self.since = now;
    }

    pub fn hold(&mut self, on: bool, now: f64) {
        if self.running() {
            self.held = on;
            self.since = now;
        }
    }

    /// The next light (which finishes on the last one) or the one before.
    /// `from` is the light the person was looking at: a press that lands just
    /// after the check moved on by itself doesn't move it twice.
    pub fn step(&mut self, order: &[String], from: &str, back: bool, now: f64) {
        if !self.running() || from != self.light {
            return;
        }
        if back {
            self.show(order, self.index.saturating_sub(1), now);
        } else {
            self.forward(order, now);
        }
    }

    /// Note that a light did or didn't come on. While it's running, saying one
    /// didn't holds there, back on that light if the check had moved on.
    pub fn mark(&mut self, order: &[String], light: &str, dark: bool, now: f64) {
        if !dark {
            self.dark.remove(light);
            self.since = now;
            return;
        }
        let Some(index) = order.iter().position(|id| id == light) else {
            return;
        };
        self.dark.insert(light.to_string());
        if self.running() {
            self.held = true;
            self.show(order, index, now);
        }
    }

    /// Catch up after the lights or their order changed: stay on the same
    /// light, or take the next if it's gone. False when none are left.
    pub fn follow(&mut self, order: &[String], now: f64) -> bool {
        self.dark.retain(|id| order.contains(id));
        self.passed.retain(|id| order.contains(id));
        if let Some(i) = order.iter().position(|id| *id == self.light) {
            self.index = i;
        } else if let Some(last) = order.len().checked_sub(1) {
            self.show(order, self.index.min(last), now);
        } else {
            return false;
        }
        true
    }

    /// `cable` is every light in cable order, including those that can't be
    /// checked: they still pass the signal on.
    pub fn state(&self, order: &[String], cable: &[String]) -> LineCheckState {
        LineCheckState {
            light: self.light.clone(),
            position: self.index + 1,
            count: order.len(),
            held: self.held,
            ended: self.ended,
            dark: self.hints(cable),
            skipped: cable
                .iter()
                .filter(|id| !order.contains(id))
                .cloned()
                .collect(),
        }
    }

    fn hints(&self, cable: &[String]) -> Vec<DarkLight> {
        // The signal gets at least as far as the last light that had its turn
        // and wasn't marked. After that, the first dark one is where to look.
        let last_lit = cable
            .iter()
            .rposition(|id| self.passed.contains(id) && !self.dark.contains(id));
        let mut first: Option<&String> = None;
        cable
            .iter()
            .enumerate()
            .filter(|(_, id)| self.dark.contains(*id))
            .map(|(i, id)| {
                let hint = if last_lit.is_some_and(|lit| i < lit) {
                    Hint::Light
                } else if let Some(first) = first {
                    Hint::After {
                        first: first.clone(),
                    }
                } else {
                    first = Some(id);
                    Hint::Cable {
                        before: i.checked_sub(1).map(|b| cable[b].clone()),
                    }
                };
                DarkLight {
                    light: id.clone(),
                    hint,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    fn hints(check: &LineCheck, cable: &[String]) -> Vec<(String, Hint)> {
        check
            .state(cable, cable)
            .dark
            .into_iter()
            .map(|d| (d.light, d.hint))
            .collect()
    }

    fn cable(before: &str) -> Hint {
        Hint::Cable {
            before: Some(before.into()),
        }
    }

    #[test]
    fn walks_the_lights_by_the_clock() {
        let order = ids("a b c");
        let mut c = LineCheck::start(&order, 10.0).unwrap();
        assert_eq!(c.lit(), Some("a"));
        assert!(!c.due(12.4));
        assert!(c.due(12.5));
        c.advance(&order, 12.5);
        assert_eq!(c.lit(), Some("b"));
        // A long stall still shows every light for its whole time.
        assert!(c.due(60.0));
        c.advance(&order, 60.0);
        assert_eq!(c.lit(), Some("c"));
        assert!(!c.due(62.0));
        c.advance(&order, 62.5);
        assert_eq!(c.lit(), None);
        assert!(!c.due(1000.0));
        assert_eq!(c.state(&order, &order).ended, Some(Ended::Finished));
    }

    #[test]
    fn nothing_to_check() {
        assert!(LineCheck::start(&[], 0.0).is_none());
    }

    #[test]
    fn hold_stops_the_clock_and_gives_up_in_the_end() {
        let order = ids("a b");
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.hold(true, 1.0);
        assert!(!c.due(600.0));
        // Stepping by hand stays on hold, and starts the wait again.
        c.step(&order, "a", false, 500.0);
        assert_eq!(c.lit(), Some("b"));
        assert!(!c.due(1099.0));
        assert!(c.due(1100.0));
        c.advance(&order, 1100.0);
        assert_eq!(c.state(&order, &order).ended, Some(Ended::TimedOut));

        // Carrying on gives the light its whole time again.
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.hold(true, 2.0);
        c.hold(false, 100.0);
        assert!(!c.due(102.0));
        assert!(c.due(102.5));
    }

    #[test]
    fn steps_back_and_on_from_the_light_the_person_saw() {
        let order = ids("a b c");
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.step(&order, "a", true, 1.0);
        assert_eq!(c.lit(), Some("a"));
        c.advance(&order, 3.5);
        // This press was for a, which has just gone.
        c.step(&order, "a", false, 3.6);
        assert_eq!(c.lit(), Some("b"));
        c.step(&order, "b", false, 4.0);
        c.step(&order, "c", true, 5.0);
        assert_eq!(c.lit(), Some("b"));
        assert!(!c.due(7.0));
        c.step(&order, "b", false, 7.0);
        c.step(&order, "c", false, 8.0);
        assert_eq!(c.state(&order, &order).ended, Some(Ended::Finished));
    }

    #[test]
    fn marking_a_light_holds_on_it() {
        let order = ids("a b c");
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.advance(&order, 2.5);
        // A beat late: b is up already, but a is the one that didn't light.
        c.mark(&order, "a", true, 2.6);
        assert_eq!(c.lit(), Some("a"));
        assert!(!c.due(60.0));
        assert_eq!(
            hints(&c, &order),
            [("a".into(), Hint::Cable { before: None })]
        );
        // The cable's back in and it came on.
        c.mark(&order, "a", false, 70.0);
        assert!(!c.has_dark());
        assert_eq!(c.lit(), Some("a"));
        c.mark(&order, "nope", true, 71.0);
        assert!(!c.has_dark());
    }

    #[test]
    fn a_break_in_the_cable_points_at_the_first_dark_light() {
        let order = ids("a b c d");
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.step(&order, "a", false, 1.0);
        c.step(&order, "b", false, 2.0);
        c.mark(&order, "c", true, 3.0);
        assert_eq!(hints(&c, &order), [("c".into(), cable("b"))]);
        c.step(&order, "c", false, 4.0);
        c.mark(&order, "d", true, 5.0);
        let after = Hint::After { first: "c".into() };
        assert_eq!(
            hints(&c, &order),
            [("c".into(), cable("b")), ("d".into(), after)]
        );
    }

    #[test]
    fn a_later_light_coming_on_points_at_the_light_itself() {
        let order = ids("a b c d");
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.step(&order, "a", false, 1.0);
        c.mark(&order, "b", true, 2.0);
        c.step(&order, "b", false, 3.0);
        // c is up, but it hasn't had its turn, so nobody can say yet.
        assert_eq!(hints(&c, &order), [("b".into(), cable("a"))]);
        c.step(&order, "c", false, 4.0);
        assert_eq!(hints(&c, &order), [("b".into(), Hint::Light)]);
        // The last one's cable is a separate problem.
        c.mark(&order, "d", true, 5.0);
        assert_eq!(
            hints(&c, &order),
            [("b".into(), Hint::Light), ("d".into(), cable("c"))]
        );
    }

    #[test]
    fn a_light_that_cant_be_checked_still_carries_the_cable() {
        let order = ids("a c");
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.step(&order, "a", false, 1.0);
        c.mark(&order, "c", true, 2.0);
        let st = c.state(&order, &ids("a b c"));
        assert_eq!((st.position, st.count), (2, 2));
        assert_eq!(st.skipped, ["b"]);
        assert_eq!(st.dark[0].hint, cable("b"));
    }

    #[test]
    fn marks_the_last_light_after_it_finished() {
        let order = ids("a b");
        let mut c = LineCheck::start(&order, 0.0).unwrap();
        c.advance(&order, 2.5);
        c.advance(&order, 5.0);
        c.mark(&order, "b", true, 6.0);
        assert_eq!(c.lit(), None);
        assert_eq!(hints(&c, &order), [("b".into(), cable("a"))]);
    }

    #[test]
    fn follows_the_lights_as_they_change() {
        let mut c = LineCheck::start(&ids("a b c"), 0.0).unwrap();
        c.advance(&ids("a b c"), 2.5);
        assert!(c.follow(&ids("b c a"), 3.0));
        assert_eq!((c.lit(), c.index), (Some("b"), 0));
        assert!(c.follow(&ids("c a"), 4.0));
        assert_eq!(c.lit(), Some("c"));
        assert!(c.follow(&ids("a"), 5.0));
        assert_eq!(c.lit(), Some("a"));
        assert!(!c.follow(&[], 6.0));
    }
}
