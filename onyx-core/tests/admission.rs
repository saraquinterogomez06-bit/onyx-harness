//! Lightweight control for the std-only part of admission. The Cargo suite
//! measures the full admission boundary with Tokio. Do not mix the two rows.
#[path = "../src/dispatch.rs"]
mod dispatch;

use std::{hint::black_box, time::Instant};

#[test]
fn validate_and_allocate_id() {
    assert!(dispatch::admit("   ", || Ok(()), || ()).is_err());
    assert!(dispatch::admit(
        "ok",
        || Err::<(), _>("busy".into()),
        || -> () { panic!("busy") }
    )
    .is_err());
    let message = "  Index this workspace and explain the entry point.  ";
    let mut previous = 0;
    let mut samples = Vec::with_capacity(10_000);
    for i in 0..10_100 {
        let start = Instant::now();
        let (id, _, _) = dispatch::admit(black_box(message), || Ok(()), || ()).unwrap();
        let ns = start.elapsed().as_nanos();
        assert!(id > previous);
        previous = id;
        if i >= 100 {
            samples.push(ns);
        }
    }
    samples.sort_unstable();
    println!(
        "validation+id only n={} p50={} ns p95={} ns p99={} ns max={} ns",
        samples.len(),
        samples[4999],
        samples[9499],
        samples[9899],
        samples[9999]
    );
}
