//! The helper as it really is, a process of its own, and what becomes of questions when it ends or hangs. It starts this very
//! program again, so there is no harness around it that would write something in between.
#[allow(dead_code, unused_imports)]
#[path = "../src/helper.rs"]
mod helper;
use helper::{Answer, Helper};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

fn work(q: &[String]) -> Answer {
    match q[0].as_str() {
        "end" => std::process::exit(3),
        "panic" => panic!("on purpose"),
        "hang" => std::thread::sleep(Duration::from_secs(600)),
        "slow" => std::thread::sleep(Duration::from_millis(700)),
        _ => {}
    }
    Answer { words: vec![q[0].clone()], pictures: vec![] }
}
fn ask(h: &Helper, q: &str) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    h.ask(vec![q.into()], move |a| tx.send(a.map(|a| a.words[0].clone())).unwrap());
    rx
}
fn soon(rx: Receiver<Option<String>>) -> Option<String> {
    rx.recv_timeout(Duration::from_secs(10)).expect("every question comes to an end")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == helper::HELP) {
        return helper::serve(&args[1], work);
    }
    let h = Helper::new(work);
    assert_eq!(soon(ask(&h, "a")).as_deref(), Some("a"));
    assert_eq!(soon(ask(&h, "panic")), None);
    assert_eq!(soon(ask(&h, "b")).as_deref(), Some("b"), "one that goes wrong does not end the helper");

    let open: Vec<_> = (0..5).map(|_| ask(&h, "slow")).collect();
    std::thread::sleep(Duration::from_millis(300));
    let last = ask(&h, "end");
    assert!(open.into_iter().chain([last]).all(|rx| soon(rx).is_none()), "nobody waits for ever");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(soon(ask(&h, "c")).as_deref(), Some("c"), "the first one afterwards goes to a new helper");

    let mut h = Helper::new(work);
    h.patience = Duration::from_secs(2);
    let (since, hangs) = (Instant::now(), ask(&h, "hang"));
    // Others keep coming all the time.
    while hangs.try_recv().is_err() {
        assert!(since.elapsed() < Duration::from_secs(6), "its time is up");
        soon(ask(&h, "d"));
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(since.elapsed() >= h.patience);
    assert_eq!(soon(ask(&h, "e")).as_deref(), Some("e"));
    println!("helper: all questions came to an end");
}
