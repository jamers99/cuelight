//! The line check, a preshow checklist: one light at a time in cable order,
//! and the person says whether it came on. DMX only goes one way, so the app
//! can't tell for itself. Each No points at the cable or the light to look at.
//!
//! It only covers the output while it runs. The cue, live changes, master and
//! blackout carry on underneath and are what's left when it ends. It's never
//! saved.

use std::collections::BTreeMap;

use serde::Serialize;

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

/// The person's answer for one light.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub light: String,
    pub works: bool,
    /// Where to look, for a light that didn't come on.
    #[serde(flatten)]
    pub hint: Option<Hint>,
}

/// What the screens show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineCheckState {
    /// The light that's up, or `None` once every light has an answer and only
    /// the results are left to read.
    pub light: Option<String>,
    /// Which one it is, from 1.
    pub position: usize,
    pub count: usize,
    /// The answers so far, in cable order.
    pub answers: Vec<Answer>,
    /// Lights left out because the app can't bring them up, like one whose
    /// fixture isn't in the library.
    pub skipped: Vec<String>,
}

/// A check that's running, or the results of one that's done.
#[derive(Debug, Clone)]
pub struct LineCheck {
    /// The lights to check, by id, in cable order.
    order: Vec<String>,
    /// Every light in cable order, including those that can't be checked:
    /// they still pass the signal on.
    cable: Vec<String>,
    /// Where it's up to in `order`; its length once it's done.
    index: usize,
    works: BTreeMap<String, bool>,
}

impl LineCheck {
    /// `None` when there's nothing to check.
    pub fn start(order: Vec<String>, cable: Vec<String>) -> Option<LineCheck> {
        (!order.is_empty()).then_some(LineCheck {
            order,
            cable,
            index: 0,
            works: BTreeMap::new(),
        })
    }

    pub fn order(&self) -> &[String] {
        &self.order
    }

    /// The light to bring up, while it's running.
    pub fn lit(&self) -> Option<&str> {
        self.order.get(self.index).map(String::as_str)
    }

    /// Note whether the light that's up came on, and go on to the next.
    pub fn answer(&mut self, works: bool) {
        if let Some(id) = self.order.get(self.index) {
            self.works.insert(id.clone(), works);
            self.index += 1;
        }
    }

    /// Back to the light before, to answer it again. From the results, that's
    /// the last light.
    pub fn previous(&mut self) {
        self.index = self.index.saturating_sub(1);
    }

    pub fn state(&self) -> LineCheckState {
        LineCheckState {
            light: self.lit().map(String::from),
            position: self.index + 1,
            count: self.order.len(),
            answers: self.answers(),
            skipped: self
                .cable
                .iter()
                .filter(|id| !self.order.contains(id))
                .cloned()
                .collect(),
        }
    }

    fn answers(&self) -> Vec<Answer> {
        // The signal gets at least as far as the last light that came on.
        // After that, the first one that didn't is where to look.
        let last_on = self
            .cable
            .iter()
            .rposition(|id| self.works.get(id) == Some(&true));
        let mut first: Option<&String> = None;
        let mut answers = Vec::new();
        for (i, id) in self.cable.iter().enumerate() {
            let Some(&works) = self.works.get(id) else {
                continue;
            };
            let hint = if works {
                None
            } else if last_on.is_some_and(|on| i < on) {
                Some(Hint::Light)
            } else if let Some(first) = first {
                Some(Hint::After {
                    first: first.clone(),
                })
            } else {
                first = Some(id);
                Some(Hint::Cable {
                    before: i.checked_sub(1).map(|b| self.cable[b].clone()),
                })
            };
            answers.push(Answer {
                light: id.clone(),
                works,
                hint,
            });
        }
        answers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    /// A check of `cable` answered in turn: y for yes, n for no.
    fn answered(cable: &str, said: &str) -> LineCheck {
        let mut c = LineCheck::start(ids(cable), ids(cable)).unwrap();
        for a in said.chars() {
            c.answer(a == 'y');
        }
        c
    }

    fn hints(c: &LineCheck) -> Vec<(String, Hint)> {
        c.state()
            .answers
            .into_iter()
            .filter_map(|a| Some((a.light, a.hint?)))
            .collect()
    }

    fn cable(before: &str) -> Hint {
        Hint::Cable {
            before: Some(before.into()),
        }
    }

    #[test]
    fn answers_each_light_in_turn() {
        let mut c = LineCheck::start(ids("a b c"), ids("a b c")).unwrap();
        assert_eq!(c.lit(), Some("a"));
        c.answer(true);
        c.answer(false);
        let st = c.state();
        assert_eq!(
            (st.light.as_deref(), st.position, st.count),
            (Some("c"), 3, 3)
        );
        assert_eq!(st.answers.len(), 2);
        // Back to b, and it came on after all.
        c.previous();
        assert_eq!(c.lit(), Some("b"));
        c.answer(true);
        c.answer(true);
        assert_eq!(c.lit(), None);
        assert!(
            c.state()
                .answers
                .iter()
                .all(|a| a.works && a.hint.is_none())
        );
        // A stray answer once it's done changes nothing; Previous reopens c.
        c.answer(false);
        assert!(hints(&c).is_empty());
        c.previous();
        assert_eq!(c.lit(), Some("c"));
        c.previous();
        c.previous();
        c.previous();
        assert_eq!(c.lit(), Some("a"));
    }

    #[test]
    fn nothing_to_check() {
        assert!(LineCheck::start(vec![], ids("a")).is_none());
    }

    #[test]
    fn a_break_in_the_cable_points_at_the_first_dark_light() {
        assert_eq!(
            hints(&answered("a b c", "n")),
            [("a".into(), Hint::Cable { before: None })]
        );
        let after = Hint::After { first: "c".into() };
        assert_eq!(
            hints(&answered("a b c d", "yynn")),
            [("c".into(), cable("b")), ("d".into(), after)]
        );
    }

    #[test]
    fn a_later_light_coming_on_points_at_the_light_itself() {
        // c hasn't had its answer yet, so nobody can say.
        assert_eq!(
            hints(&answered("a b c d", "yn")),
            [("b".into(), cable("a"))]
        );
        assert_eq!(
            hints(&answered("a b c d", "yny")),
            [("b".into(), Hint::Light)]
        );
        // The last one's cable is a separate problem.
        assert_eq!(
            hints(&answered("a b c d", "ynyn")),
            [("b".into(), Hint::Light), ("d".into(), cable("c"))]
        );
    }

    #[test]
    fn a_light_that_cant_be_checked_still_carries_the_cable() {
        let mut c = LineCheck::start(ids("a c"), ids("a b c")).unwrap();
        c.answer(true);
        c.answer(false);
        let st = c.state();
        assert_eq!((st.position, st.count), (3, 2));
        assert_eq!(st.skipped, ["b"]);
        assert_eq!(st.answers[1].hint, Some(cable("b")));
    }
}
