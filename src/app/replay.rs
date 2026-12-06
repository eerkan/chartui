//! Bar replay: the chart is cut at a candle of the past and moves forward one candle at a time,
//! by key or by itself, while every indicator reads the candles of that moment.

use super::market::Candle;
use super::{App, Replay, Severity};
use crate::t;

/// Time between two candles while playing, from the slowest to the quickest. The event loop
/// draws its frames much faster than that, so the quickest still moves one candle at a time.
const SPEEDS: [i64; 5] = [1500, 1000, 600, 350, 150];

/// The speed a replay starts with
const FIRST_SPEED: usize = 2;

impl App {
    /// Starts a replay `back` candles before the newest one; with `None`, at the candle at the
    /// left edge of the window. The chart then shows that moment as if it were live.
    pub fn start_replay(&mut self, back: Option<usize>) {
        self.view.replay = None;
        let at = match back {
            Some(n) => self.replay_candle_before(n),
            None => self.replay_window_start(),
        };
        let Some(at) = at else {
            self.toast(Severity::Error, t!("No candles to replay"));
            return;
        };
        let speed = SPEEDS[FIRST_SPEED];
        self.view.replay = Some(Replay {
            at,
            playing: false,
            every_ms: speed,
            due: 0,
        });
        // The replay hangs at its own right edge, and the price fits its candles
        self.view.offset = 0;
        self.view.price_view = None;
        self.view.drag = None;
        self.toast(
            Severity::Info,
            t!("Replay: {} candle{:p} left", self.replay_ahead_of(at)),
        );
    }

    /// The open time of the candle `n` places before the newest one of the selected series, of
    /// the oldest one when the series is shorter. Zero is nothing to replay.
    fn replay_candle_before(&self, n: usize) -> Option<i64> {
        if n == 0 {
            return None;
        }
        let candles = &self.cur().candles;
        candles
            .get(candles.len().saturating_sub(n + 1))
            .map(|c| c.open_time)
    }

    /// The open time of the candle at the left edge of the window.
    fn replay_window_start(&self) -> Option<i64> {
        let shown = self.shown();
        let from_right = self.view.offset.saturating_add(self.view.visible.max(1));
        let at = shown.candles().len().saturating_sub(from_right);
        shown.candles().get(at).map(|c| c.open_time)
    }

    /// The candles after the candle of the replay: what is left to play. Zero while the chart
    /// is live.
    #[must_use]
    pub fn replay_ahead(&self) -> usize {
        self.view.replay.map_or(0, |r| self.replay_ahead_of(r.at))
    }

    /// The candles of the selected series that open after `at`.
    fn replay_ahead_of(&self, at: i64) -> usize {
        let candles = &self.cur().candles;
        candles.len() - candles.partition_point(|c| c.open_time <= at)
    }

    /// The candles up to the candle of the replay; all of them while the chart is live.
    pub(super) fn replay_cut<'a>(&self, candles: &'a [Candle]) -> &'a [Candle] {
        match self.view.replay {
            Some(r) => &candles[..candles.partition_point(|c| c.open_time <= r.at)],
            None => candles,
        }
    }

    /// The raw candles of the selected series the window moves over: every one, or the ones up
    /// to the candle of a replay. The cut is the front of the series, so an index into it is an
    /// index into the series.
    pub fn raw_total(&self) -> usize {
        self.replay_cut(&self.cur().candles).len()
    }

    /// Moves the replay one candle on or back; a step on from the newest candle ends it.
    pub fn replay_step(&mut self, forward: bool) {
        let Some(r) = self.view.replay else {
            return;
        };
        let candles = &self.cur().candles;
        // The first candle after the one of the replay; the one before it lies two places back
        let end = candles.partition_point(|c| c.open_time <= r.at);
        let target = if forward { end } else { end.saturating_sub(2) };
        if let Some(c) = candles.get(target) {
            self.view.replay = Some(Replay {
                at: c.open_time,
                ..r
            });
        } else if forward {
            self.end_replay();
            self.toast(Severity::Info, t!("Replay over: back to live data"));
        }
    }

    /// Ends the replay: the chart shows the live candles again. Returns whether there was one.
    pub fn end_replay(&mut self) -> bool {
        self.view.replay.take().is_some()
    }

    /// Starts or stops playing; the first candle comes one interval after it starts.
    pub fn replay_play(&mut self, now: i64) {
        if let Some(r) = &mut self.view.replay {
            r.playing = !r.playing;
            r.due = now.saturating_add(r.every_ms);
        }
    }

    /// Plays quicker or slower; the ends of the range hold.
    pub fn replay_speed(&mut self, quicker: bool) {
        let Some(r) = &mut self.view.replay else {
            return;
        };
        let place = SPEEDS
            .iter()
            .position(|ms| *ms == r.every_ms)
            .unwrap_or(FIRST_SPEED);
        let place = if quicker {
            (place + 1).min(SPEEDS.len() - 1)
        } else {
            place.saturating_sub(1)
        };
        if r.every_ms != SPEEDS[place] {
            r.every_ms = SPEEDS[place];
            let every_ms = r.every_ms;
            self.toast(
                Severity::Info,
                t!("Replay speed: {} ms to a candle", every_ms),
            );
        }
    }

    /// Advances a playing replay when its next candle is due; called before every frame. At
    /// most one candle moves per call, so a stall of the application does not rush through the
    /// chart. A series that was loaded again and no longer holds the candle of the replay ends it.
    pub fn replay_tick(&mut self, now: i64) {
        let Some(r) = self.view.replay else {
            return;
        };
        let series = self.cur();
        if series.loaded && series.candles.first().is_none_or(|c| c.open_time > r.at) {
            self.end_replay();
            self.toast(
                Severity::Info,
                t!("Replay ended: the series was loaded again"),
            );
            return;
        }
        if !r.playing || now < r.due {
            return;
        }
        self.replay_step(true);
        if let Some(r) = &mut self.view.replay {
            r.due = now.saturating_add(r.every_ms);
        }
    }
}
