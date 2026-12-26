use super::*;

/// What a search has to give, found the slow way.
fn plain(model: &std::collections::BTreeMap<u32, (u32, String)>, terms: &[String]) -> usize {
    model.values().filter(|(_, n)| terms.iter().all(|t| match t.strip_prefix('*').filter(|e| !e.is_empty()) {
        Some(e) => n.to_lowercase().ends_with(e),
        None => n.to_lowercase().contains(t.as_str()),
    })).count()
}

#[test]
fn random_changes_keep_the_index_right() {
    let mut seed = 5u64;
    let mut rnd = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
    let names = ["index.js", "INDEX.JS", "package.json", "ÄPFEL.txt", "\u{212A}elvin.txt", "\u{130}zmir.md", "a", "kiwi", "straße", "x.js.map", "Report Final.TXT"];
    let queries = ["index", "js", "*.js", "k", "i", "kelvin", "izmir", "äpfel", "apfel", "straß", "final report", "a", ".txt", "zz", "fel.t", "e x"];
    let (mut idx, mut model) = (Index::new(), std::collections::BTreeMap::new());
    for step in 0..4000 {
        let rec = 6 + rnd(300) as u32;
        if rnd(4) == 0 {
            idx.remove(u64::from(rec) | (3 << 48));
            model.remove(&rec);
        } else {
            let n = if rnd(3) == 0 { format!("{}{}", names[rnd(names.len())], rnd(40)) } else { names[rnd(names.len())].to_string() };
            idx.insert(u64::from(rec), 5, &n);
            model.insert(rec, (5, n));
        }
        match rnd(200) {
            0 => idx.rebuild(),
            1 => {
                let mut b = vec![];
                idx.write_to(&mut b, 1, 2).unwrap();
                assert_eq!(b.len(), idx.snapshot_len());
                idx = Index::read_from(&b).unwrap().0;
            }
            _ => {}
        }
        if step % 20 != 0 { continue; }
        assert_eq!(idx.len(), model.len());
        for (rec, (parent, n)) in &model { assert_eq!(idx.get(*rec), Some((*parent, n.as_str()))); }
        for q in queries {
            let terms: Vec<String> = q.split(' ').map(String::from).collect();
            let (paths, total) = query(&idx, 'C', &terms, &[]);
            assert_eq!((total, paths.len()), (plain(&model, &terms), total.min(SHOW)), "{q}");
        }
    }
    let dead: usize = (0..idx.names() as u32).filter(|i| idx.files(*i).is_empty()).map(|i| idx.name(i).len()).sum();
    assert_eq!(idx.garbage, dead);
}

#[test]
fn a_large_index_finds_what_reading_every_name_finds() {
    let mut idx = Index::new();
    let words = ["Report", "photo", "INVOICE", "note", "pad", "straße", "x", "Müller", "data", "cache", "k", "qz"];
    for i in 0..90_000u64 {
        let (a, b) = (words[(i * 7 % 12) as usize], words[(i / 13 % 12) as usize]);
        idx.insert(100 + i, 5, &format!("{a}{}{b}_{}.txt", i % 911, "long".repeat((i % 40) as usize)));
    }
    idx.shrink();
    for i in 0..500u64 { idx.insert(200_000 + i, 5, &format!("later{i}notepad.txt")); } // not in the sieve yet
    assert!(idx.arena.len() > 100 * sieve::BLOCK);
    for q in ["a", "e", "notepad", "note", "pad910", "reportx", "qz_longlong", "9", "zzz", "later4", "e_long", "müller7", "straße", "longlonglonglonglonglonglonglonglonglonglonglonglonglonglong.t"] {
        let slow = idx.each_name(|id, n| contains_ci(n, q).then(|| idx.files(id).len()), |v| v.iter().sum::<usize>()).iter().sum::<usize>();
        assert_eq!(query(&idx, 'C', &[q.into()], &[]).1, slow, "{q}");
    }
}

#[test]
fn a_name_many_files_have_is_kept_once() {
    let mut idx = Index::new();
    for i in 0..300_000u64 { idx.insert(100 + i, 5, if i % 3 == 0 { "index.js" } else { "package.json" }); }
    idx.shrink();
    assert_eq!((idx.names(), idx.arena.len(), idx.len()), (2, 20, 300_000));
    assert_eq!(query(&idx, 'C', &["index".into()], &[]).1, 100_000);
    idx.insert(100, 7, "index.js"); // moved: no second name
    assert_eq!((idx.names(), idx.get(100)), (2, Some((7, "index.js"))));
}

/// The way a program asks: open the pipe, send the text, read the answer to its end. `RS_NAMES` as below.
#[test]
#[ignore]
fn bench_over_the_pipe() {
    let text = std::fs::read_to_string(std::env::var("RS_NAMES").unwrap()).unwrap();
    let mut idx = Index::new();
    for (i, l) in text.lines().enumerate() {
        if let Some((p, n)) = l.split_once('\t') { idx.insert(11 + i as u64, p.parse().unwrap(), n); }
    }
    idx.shrink();
    let name = format!("\\\\.\\pipe\\rs-bench-{}", std::process::id());
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let pipe = unsafe { CreateNamedPipeW(wide.as_ptr(), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 1 << 16, 1 << 16, 0, ptr::null()) } as usize;
    assert_ne!(pipe as HANDLE, INVALID_HANDLE_VALUE);
    let shared: &'static Mutex<Shared> = Box::leak(Box::new(Mutex::new(Shared { idx, jid: 0, usn: 0, saved: None })));
    thread::spawn(move || answer(pipe as HANDLE, 'C', shared));
    let ask = |q: &str| {
        let mut f = loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&name) {
                Ok(f) => break f,
                Err(_) => std::hint::spin_loop(), // the answer before is not put away yet
            }
        };
        f.write_all(q.as_bytes()).unwrap();
        let mut out = Vec::new();
        let _ = f.read_to_end(&mut out); // ends with "the pipe is being closed"
        out
    };
    for q in ["notepad", "index.js", "*.mp3", "report 2026", "zzqqxx", "a"] {
        let mut us: Vec<f64> = (0..101).map(|_| {
            thread::sleep(Duration::from_millis(5));
            let t = Instant::now();
            std::hint::black_box(ask(q));
            t.elapsed().as_secs_f64() * 1e6
        }).collect();
        us.sort_by(f64::total_cmp);
        println!("pipe {q:>12}: {:7.0} us median, {:6.0} best, {} lines", us[50], us[0], ask(q).split(|b| *b == b'\n').count() - 1);
    }
}

/// `RS_NAMES` names a file with a line `parent<TAB>name` per file, record numbers from 11 on. Prints times and sizes.
#[test]
#[ignore]
fn bench_real_names() {
    let text = std::fs::read_to_string(std::env::var("RS_NAMES").unwrap()).unwrap();
    let mut idx = Index::new();
    let t = Instant::now();
    for (i, l) in text.lines().enumerate() {
        if let Some((p, n)) = l.split_once('\t') { idx.insert(11 + i as u64, p.parse().unwrap(), n); }
    }
    idx.shrink();
    println!("build {:.0?}: {} files, {} names, {:.1} MB in memory", t.elapsed(), idx.len(), idx.names(),
        (idx.ents.capacity() * 8 + idx.arena.capacity() + (idx.off.capacity() + idx.start.capacity() + idx.post.capacity()) * 4 + idx.sieve.bytes()) as f64 / 1e6);
    let mut b = vec![];
    idx.write_to(&mut b, 1, 2).unwrap();
    let t = Instant::now();
    let idx = Index::read_from(&b).unwrap().0;
    println!("snapshot {:.1} MB, read in {:.0?}", b.len() as f64 / 1e6, t.elapsed());
    for q in ["notepad", "a", "index.js", "*.mp3", "report 2026", "müller", "zzqqxx", "e"] {
        let terms: Vec<String> = q.split(' ').map(String::from).collect();
        let mut us: Vec<f64> = (0..41).map(|_| {
            std::thread::sleep(Duration::from_millis(5));
            let t = Instant::now();
            std::hint::black_box(query(&idx, 'C', &terms, &[]));
            t.elapsed().as_secs_f64() * 1e6
        }).collect();
        us.sort_by(f64::total_cmp);
        println!("{q:>12}: {:7.0} us median, {:6.0} best, {} hits", us[20], us[0], query(&idx, 'C', &terms, &[]).1);
    }
}
