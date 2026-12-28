//! The profiler: what a run spent its time on, function by function.
//!
//! The numbers are the interpreter's, not the machine's. Time is read at the statement boundary the
//! debugger already uses, so what this measures is what the interpreter spends running a program; a build
//! that emits counters into the compiled code is a different change. Statement counts are collected beside
//! the times because they do not move with machine load, and on a run too short to time they are the honest
//! number.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::interp::{Observer, Stop};

/// The name the run's own top-level statements are reported under.
pub const TOP_LEVEL: &str = "<top level>";

/// What one function cost.
#[derive(Default)]
pub struct FunctionProfile {
    /// How many times it was called.
    pub calls: u64,
    /// Time inside it, its callees included.
    pub total: Duration,
    /// Time inside it, its callees left out.
    pub own: Duration,
    /// Statements run while it was the innermost frame.
    pub statements: u64,
}

/// What a run came to.
pub struct Profile {
    /// Every function the run entered, by the name it was called by.
    pub functions: HashMap<String, FunctionProfile>,
    /// How long the run took.
    pub total: Duration,
    /// How many statements it ran.
    pub statements: u64,
    /// The clock's resolution, as measured at the start.
    pub resolution: Duration,
}

/// One call in progress.
struct Frame {
    name: String,
    own: Duration,
    children: Duration,
}

/// The observer that measures a run.
pub struct Profiler {
    functions: HashMap<String, FunctionProfile>,
    stack: Vec<Frame>,
    last: Instant,
    started: Instant,
    statements: u64,
    resolution: Duration,
}

/// The clock's resolution, measured: the smallest gap between two reads that is not zero.
pub fn resolution() -> Duration {
    let mut smallest = Duration::from_millis(1);
    for _ in 0..1000 {
        let first = Instant::now();
        let second = Instant::now();
        let gap = second.duration_since(first);
        if !gap.is_zero() && gap < smallest {
            smallest = gap;
        }
    }
    smallest
}

impl Profiler {
    /// A profiler that starts measuring now.
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            functions: HashMap::new(),
            stack: Vec::new(),
            last: now,
            started: now,
            statements: 0,
            resolution: resolution(),
        }
    }

    /// The measurements, with the run's own statements closed off.
    pub fn finish(mut self) -> Profile {
        let now = Instant::now();
        self.attribute(now);
        while !self.stack.is_empty() {
            self.close(now);
        }
        Profile {
            functions: self.functions,
            total: now.duration_since(self.started),
            statements: self.statements,
            resolution: self.resolution,
        }
    }

    /// Add the time since the last statement to the innermost frame.
    fn attribute(&mut self, now: Instant) {
        let gap = now.duration_since(self.last);
        match self.stack.last_mut() {
            Some(frame) => frame.own += gap,
            None => {
                let top = self.functions.entry(TOP_LEVEL.to_string()).or_default();
                top.own += gap;
                top.total += gap;
            }
        }
        self.last = now;
    }

    /// Close the innermost frame at `now`, adding what it cost to its function and to its caller.
    fn close(&mut self, now: Instant) {
        let Some(frame) = self.stack.pop() else {
            return;
        };
        let total = frame.own + frame.children;
        let entry = self.functions.entry(frame.name).or_default();
        entry.calls += 1;
        entry.total += total;
        entry.own += frame.own;
        if let Some(parent) = self.stack.last_mut() {
            parent.children += total;
        }
        self.last = now;
    }

    /// Bring the tracked stack in line with the frames the interpreter reports.
    fn sync(&mut self, frames: &[crate::interp::Call], now: Instant) {
        // A frame that is gone has returned.
        while self.stack.len() > frames.len() {
            self.close(now);
        }
        // A frame that is new has been entered. Its name is the one the interpreter gives the call.
        for call in &frames[self.stack.len().min(frames.len())..] {
            self.stack.push(Frame {
                name: call.function.clone(),
                own: Duration::ZERO,
                children: Duration::ZERO,
            });
        }
    }
}

impl Default for Profiler {
    fn default() -> Self {
        Self::new()
    }
}

impl Observer for Profiler {
    fn statement(&mut self, stop: &Stop<'_>) {
        let now = Instant::now();
        self.attribute(now);
        self.sync(stop.frames, now);
        self.statements += 1;
        let innermost = match self.stack.last() {
            Some(frame) => frame.name.clone(),
            None => TOP_LEVEL.to_string(),
        };
        self.functions.entry(innermost).or_default().statements += 1;
    }
}

/// The fewest statements a run can execute and still have its times mean anything: below this the
/// work is too small for the shares to be the program's rather than the scheduler's, whatever the
/// clock answers. A count, not a duration, because a count is the same on every machine.
pub const STATEMENT_FLOOR: u64 = 100;

impl Profile {
    /// The functions by total time, the longest first, and by own time where two are equal.
    pub fn ranked(&self) -> Vec<(&String, &FunctionProfile)> {
        let mut ranked: Vec<(&String, &FunctionProfile)> = self.functions.iter().collect();
        ranked.sort_by(|left, right| {
            right
                .1
                .total
                .cmp(&left.1.total)
                .then_with(|| right.1.own.cmp(&left.1.own))
                .then_with(|| left.0.cmp(right.0))
        });
        ranked
    }

    /// Whether the run lasted long enough for its times to mean anything: it executed more than
    /// [`STATEMENT_FLOOR`] statements and ran for at least a hundred clock resolutions.
    pub fn is_time_meaningful(&self) -> bool {
        !self.too_few_statements() && !self.clock_too_coarse()
    }

    /// Whether the run executed so few statements that its shares are not the program's, whatever the
    /// clock answers. This is the floor that does not move with the machine.
    pub fn too_few_statements(&self) -> bool {
        self.statements < STATEMENT_FLOOR
    }

    /// Whether the run was shorter than the clock can attribute.
    ///
    /// A clock that answers in one-millisecond steps cannot attribute a three-millisecond run: the rows come
    /// out as a millisecond each and the shares are the clock's noise wearing a percentage sign. The floor is
    /// a hundred resolutions, which is a run long enough for the shares to be the program's.
    pub fn clock_too_coarse(&self) -> bool {
        // A hundred resolutions is the arithmetic floor, and a millisecond is the floor a reader would
        // recognise: shares of a run shorter than that move by whole percent from one run to the next, and
        // the table looks exactly like one that means something.
        //
        // This floor moves with the machine, which is why it is not the only one: the same run can cross it
        // on a loaded host and fall under it on an idle one. The statement count is the floor that does not
        // move, and both are asked for.
        self.total
            < self
                .resolution
                .saturating_mul(100)
                .max(Duration::from_millis(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(total: Duration, resolution: Duration) -> Profile {
        profile_of(total, resolution, STATEMENT_FLOOR)
    }

    fn profile_of(total: Duration, resolution: Duration, statements: u64) -> Profile {
        Profile {
            functions: HashMap::new(),
            total,
            statements,
            resolution,
        }
    }

    /// A run shorter than a hundred clock steps, or shorter than a millisecond, cannot be attributed.
    #[test]
    fn a_run_below_the_floor_is_not_attributable() {
        assert!(!profile(Duration::from_micros(20), Duration::from_nanos(1)).is_time_meaningful());
        assert!(!profile(Duration::from_millis(3), Duration::from_millis(1)).is_time_meaningful());
    }

    /// A run above both floors is.
    #[test]
    fn a_run_above_the_floor_is_attributable() {
        assert!(profile(Duration::from_millis(50), Duration::from_nanos(1)).is_time_meaningful());
        assert!(profile(Duration::from_millis(500), Duration::from_millis(1)).is_time_meaningful());
    }

    /// A run of too few statements is not attributable however long the clock says it took: that is the
    /// floor that does not move with the machine, and the one that keeps the answer the same under load.
    #[test]
    fn a_run_of_too_few_statements_is_not_attributable_whatever_the_clock_says() {
        assert!(!profile_of(
            Duration::from_secs(5),
            Duration::from_nanos(1),
            STATEMENT_FLOOR - 1
        )
        .is_time_meaningful());
        assert!(profile_of(
            Duration::from_millis(50),
            Duration::from_nanos(1),
            STATEMENT_FLOOR
        )
        .is_time_meaningful());
    }

    /// The two floors are separable, and each on its own is enough to disqualify a run: the note above the
    /// table names the one that failed, so the run has to be able to say which.
    #[test]
    fn a_run_can_be_too_short_in_statements_alone_or_in_time_alone() {
        let counted_but_instant =
            profile_of(Duration::from_micros(20), Duration::from_nanos(1), 1000);
        assert!(counted_but_instant.clock_too_coarse());
        assert!(!counted_but_instant.too_few_statements());

        let slow_but_small = profile_of(Duration::from_secs(5), Duration::from_nanos(1), 1);
        assert!(!slow_but_small.clock_too_coarse());
        assert!(slow_but_small.too_few_statements());

        let neither = profile_of(Duration::from_millis(50), Duration::from_nanos(1), 1000);
        assert!(!neither.clock_too_coarse() && !neither.too_few_statements());
    }

    /// The tie-break is self time: two functions with the same total are ordered by which did the work.
    #[test]
    fn equal_totals_are_ordered_by_self_time() {
        let mut functions: HashMap<String, FunctionProfile> = HashMap::new();
        functions.insert(
            "caller".to_string(),
            FunctionProfile {
                calls: 1,
                total: Duration::from_millis(10),
                own: Duration::from_millis(1),
                statements: 1,
            },
        );
        functions.insert(
            "worker".to_string(),
            FunctionProfile {
                calls: 1,
                total: Duration::from_millis(10),
                own: Duration::from_millis(9),
                statements: 1,
            },
        );
        let ranked = Profile {
            functions,
            total: Duration::from_millis(20),
            statements: 2,
            resolution: Duration::from_nanos(1),
        };
        let names: Vec<&str> = ranked
            .ranked()
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, vec!["worker", "caller"]);
    }
}
