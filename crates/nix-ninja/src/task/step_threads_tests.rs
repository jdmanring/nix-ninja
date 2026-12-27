use super::StepThreads;
use std::sync::mpsc;
use std::thread::ThreadId;

/// Runs a step that says which thread it is on, then waits until that thread
/// is back in the list or, for a step that panics, gone.
fn step(threads: &StepThreads, panics: bool) -> ThreadId {
    let (tx, rx) = mpsc::channel();
    let before = threads.idle.lock().unwrap().len();
    threads.run(move || {
        tx.send(std::thread::current().id()).unwrap();
        assert!(!panics, "a step that fails this way");
    });
    let id = rx.recv().unwrap();
    let left = before.saturating_sub(1);
    let back = if panics { left } else { left + 1 };
    while threads.idle.lock().unwrap().len() != back {
        std::thread::yield_now();
    }
    id
}

#[test]
fn a_thread_takes_the_next_step_and_a_panic_ends_only_its_own() {
    let threads = StepThreads::default();
    let first = step(&threads, false);
    assert_eq!(step(&threads, false), first);
    assert_eq!(step(&threads, true), first);
    assert_ne!(step(&threads, false), first);
}

/// The thread that waits while a step is resolved is the one that runs it, and
/// there is one to wait while every other has a step.
#[test]
fn a_thread_waits_while_a_step_is_resolved() {
    let threads = StepThreads::default();
    let waiting = || threads.idle.lock().unwrap().len();
    threads.one_ahead();
    threads.one_ahead();
    assert_eq!(waiting(), 1);
    let (tx, rx) = mpsc::channel::<()>();
    threads.run(move || {
        let _ = rx.recv();
    });
    assert_eq!(waiting(), 0);
    threads.one_ahead();
    assert_eq!(waiting(), 1);
    drop(tx);
}

/// Two steps at once are on two threads: neither waits for the other.
#[test]
fn a_step_never_waits_for_a_busy_thread() {
    let threads = StepThreads::default();
    let meet = std::sync::Arc::new(std::sync::Barrier::new(3));
    for _ in 0..2 {
        let meet = meet.clone();
        threads.run(move || {
            meet.wait();
        });
    }
    meet.wait();
}

/// A thread that waits for work holds nothing that outlives the list.
#[test]
fn the_threads_end_with_the_list() {
    let threads = StepThreads::default();
    let held = std::sync::Arc::new(());
    thread_local!(static HELD: std::cell::RefCell<Option<std::sync::Arc<()>>> = const { std::cell::RefCell::new(None) });
    let theirs = held.clone();
    threads.run(move || HELD.set(Some(theirs)));
    drop(threads);
    while std::sync::Arc::strong_count(&held) != 1 {
        std::thread::yield_now();
    }
}
