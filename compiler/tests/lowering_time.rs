//! The lowering's cost is a shape, not a speed.
//!
//! A timing case is a weak test and a flaky one when it is used to hold a number: a machine under
//! load answers differently from an idle one, and the difference has nothing to do with the code.
//! This one holds a shape instead. The line lookup used to count the file's newlines from the first
//! byte for every statement and every expression, so the lowering was quadratic in the size of the
//! program: eight thousand statements took 18.7 seconds with that lookup, which is where the
//! continuous integration job's sixteen minutes came from. A linear lowering takes about twenty
//! milliseconds for the same program on the tree this was written against, so the bound below is
//! about a hundred times the measured cost and still nine times below what the quadratic needed: it
//! fails when the shape of the algorithm is wrong and not when the machine is busy (part 16 §16.5).
//!
//! Both numbers are measured, and the failing one is the message the reverted lookup produces:
//! `lowering 8000 statements took 18.730112851s, which is the shape of a quadratic lookup and not
//! of a linear one`.

use std::time::{Duration, Instant};

use yev::source::Source;

#[test]
fn the_lowering_is_not_quadratic_in_the_size_of_the_program() {
    let statements = 8_000;
    let mut text = String::new();
    for index in 0..statements {
        text.push_str(&format!("var a{index} = {index};\n"));
    }
    let source = Source::new("a_long_program.yev", text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let started = Instant::now();
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let elapsed = started.elapsed();
    assert!(
        !module.functions.is_empty(),
        "the program lowers to something, or the timing means nothing"
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "lowering {statements} statements took {elapsed:?}, which is the shape of a quadratic \
         lookup and not of a linear one: a scan from the start of the file for every statement \
         took 18.7 s for this program, and a binary search over the newlines takes milliseconds"
    );
}
