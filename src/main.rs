use ccq_queue::refill::{dump_grid, qstat, refill};

fn usage() -> ! {
    eprintln!(
        "usage: ccq-queue refill ROOT PROFILE WANT\n       ccq-queue qstat ROOT\n       ccq-queue runner ROOT\n       ccq-queue yieldwatch ROOT\n       ccq-queue dump-grid PROFILE [STEP]"
    );
    std::process::exit(2)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r: Result<(), String> = match a.first().map(String::as_str) {
        Some("refill") if a.len() == 4 => a[3]
            .parse::<usize>()
            .map_err(|e| e.to_string())
            .and_then(|w| refill(&a[1], &a[2], w))
            .map(|n| println!("{n}")),
        Some("runner") if a.len() == 2 => ccq_queue::runner::run(&a[1]),
        Some("yieldwatch") if a.len() == 2 => ccq_queue::yieldwatch::run(&a[1]),
        Some("qstat") if a.len() == 2 => qstat(&a[1]).map(|t| println!("{t}")),
        Some("dump-grid") if a.len() == 2 || a.len() == 3 => {
            let step = a
                .get(2)
                .and_then(|x| x.parse().ok())
                .unwrap_or(1usize)
                .max(1);
            dump_grid(&a[1], step).map(|t| print!("{t}"))
        }
        _ => usage(),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
