use std::cell::Cell;
use std::time::{Duration, Instant};

use larp_core::i18n;
use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use super::{Bindings, DOWN, UP, fallback_pressure_button, vk_name};

const BOTH_HELD: Duration = Duration::from_millis(200);
const REMINDER_TIME: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Hint {
    #[default]
    Hidden,
    Reminder,
    Active,
}

#[derive(Clone, Copy, Default)]
struct State {
    visible: Hint,
    held_since: Option<Instant>,
    checked_hold: bool,
    reminder_until: Option<Instant>,
}

thread_local! {
    // Only the GameInput poll thread changes the hint.
    static STATE: Cell<State> = Cell::new(State::default());
}

impl State {
    fn next(&mut self, now: Instant, active: bool, both: bool, eligible: impl FnOnce() -> bool) -> Hint {
        if active {
            self.held_since = None;
            self.checked_hold = false;
            self.reminder_until = None;
            return Hint::Active;
        }

        if both {
            let since = *self.held_since.get_or_insert(now);
            if !self.checked_hold && now.duration_since(since) >= BOTH_HELD {
                self.checked_hold = true;
                if eligible() {
                    self.reminder_until = Some(now + REMINDER_TIME);
                }
            }
        } else {
            self.held_since = None;
            self.checked_hold = false;
        }

        if self.reminder_until.is_some_and(|until| now < until) {
            Hint::Reminder
        } else {
            Hint::Hidden
        }
    }
}

pub(super) fn update(cfg: &Bindings, active: bool, both: bool) {
    STATE.with(|slot| {
        let mut state = slot.get();
        let hint = state.next(Instant::now(), active, both, || {
            crate::vehicle::seat() == crate::vehicle::Seat::None && crate::vehicle::is_unarmed() == Some(true)
        });
        if state.visible != hint {
            if hint == Hint::Hidden {
                overlay::hide_input_hint();
            } else {
                overlay::show_input_hint(panel(cfg, hint));
            }
            state.visible = hint;
        }
        slot.set(state);
    });
}

pub(super) fn hide() {
    STATE.with(|slot| {
        if slot.replace(State::default()).visible != Hint::Hidden {
            overlay::hide_input_hint();
        }
    });
}

fn pressure_keys(cfg: &Bindings) -> [Option<u8>; 4] {
    let first = |keys: &[u8]| keys.iter().copied().find(|&vk| vk != 0);
    let dpad = |bit| cfg.buttons.iter().find(|&&(vk, binding)| vk != 0 && binding == bit).map(|&(vk, _)| vk);
    let increase = |bound, fallback, key| fallback_pressure_button(cfg, fallback)
        .or((bound != 0).then_some(bound))
        .or(key);
    [
        increase(cfg.left_trigger_vk, 0x02, first(&cfg.move_right)),
        first(&cfg.move_left),
        increase(cfg.right_trigger_vk, 0x01, dpad(UP)),
        dpad(DOWN),
    ]
}

fn label(vk: Option<u8>) -> String {
    match vk {
        Some(0x01) => i18n::text("controls.pressure.lmb").to_owned(),
        Some(0x02) => i18n::text("controls.pressure.rmb").to_owned(),
        Some(0x26) => "↑".to_owned(),
        Some(0x28) => "↓".to_owned(),
        Some(vk) => vk_name(vk),
        None => i18n::text("controls.pressure.unbound").to_owned(),
    }
}

fn panel(cfg: &Bindings, hint: Hint) -> Panel {
    let row = |text: String, tone| Row { band: Band::Plain, spans: vec![Span { column: 0, text, tone }] };
    let rows = if hint == Hint::Active {
        let [left_up, left_down, right_up, right_down] = pressure_keys(cfg).map(label);
        vec![
            row(i18n::format("controls.pressure.left", &[&left_up, &left_down]), Tone::Text),
            row(i18n::format("controls.pressure.right", &[&right_up, &right_down]), Tone::Text),
            row(i18n::text("controls.pressure.exit").to_owned(), Tone::Dim),
        ]
    } else {
        vec![row(i18n::text("controls.pressure.reminder").to_owned(), Tone::Heading)]
    };
    Panel { columns: 0, rows }.fit(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::gameinput::mouse::{Profile, build_bindings, parse_ini_text, preset_entries};

    #[test]
    fn pressure_reminder_requires_an_eligible_hold_and_expires_without_repeating() {
        let mut state = State::default();
        let start = Instant::now();
        let held = start + BOTH_HELD;
        assert_eq!(state.next(start, false, true, || unreachable!()), Hint::Hidden);
        assert_eq!(state.next(held, false, true, || false), Hint::Hidden);
        assert_eq!(state.next(held, false, false, || unreachable!()), Hint::Hidden);
        assert_eq!(state.next(held, false, true, || unreachable!()), Hint::Hidden);
        let ready = held + BOTH_HELD;
        assert_eq!(state.next(ready, false, true, || true), Hint::Reminder);
        assert_eq!(state.next(ready, false, false, || unreachable!()), Hint::Reminder);
        assert_eq!(state.next(ready + REMINDER_TIME, false, false, || unreachable!()), Hint::Hidden);

        let mut state = State::default();
        state.next(start, false, true, || unreachable!());
        assert_eq!(state.next(held, false, true, || true), Hint::Reminder);
        assert_eq!(state.next(held + REMINDER_TIME, false, true, || unreachable!()), Hint::Hidden);
        assert_eq!(state.next(held + REMINDER_TIME, true, true, || unreachable!()), Hint::Active);
        assert_eq!(state.next(held + REMINDER_TIME, false, false, || unreachable!()), Hint::Hidden);
    }

    #[test]
    fn pressure_hint_uses_the_profile_and_respects_mouse_bindings() {
        let classic = build_bindings(&preset_entries(Profile::Classic));
        assert_eq!(pressure_keys(&classic), [Some(0x02), Some(b'A'), Some(0x01), Some(0x28)]);
        let custom = build_bindings(&parse_ini_text("lt = Mouse1\nrt = Mouse2\nmove_left = Q\ndpad_down = Mouse4\n"));
        assert_eq!(pressure_keys(&custom), [Some(0x01), Some(b'Q'), Some(0x02), Some(0x05)]);
        let rendered = panel(&custom, Hint::Active);
        assert_eq!(rendered.rows.len(), 3);
        assert!(rendered.rows[0].spans[0].text.contains('Q'));
        assert!(rendered.rows[1].spans[0].text.contains("Mouse4"));
    }
}
