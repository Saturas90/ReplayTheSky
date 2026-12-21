#[path = "scratch.rs"]
mod scratch;

use scratch::Scratch;
use std::path::Path;

pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub fn with_scratch<T>(test: impl FnOnce(&Path) -> TestResult<T>) -> TestResult<T> {
    let mut dir = Scratch::new();
    let result = test(&dir.0);
    // A returned error does not set thread::panicking() during cleanup.
    dir.1 = result.is_err();
    result
}
