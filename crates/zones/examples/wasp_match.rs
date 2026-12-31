//! Killer Wasp, bots against bots, without a window:
//! `cargo run --release -p zones --example wasp_match -- [matches] [first seed]
//! [skill of Orange] [skill of Blue] [push=45] [log]`

use bots::skill::Skill;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: i32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let skill = |i: usize| {
        args.get(i)
            .and_then(|a| Skill::parse(a))
            .unwrap_or_default()
    };
    let (matches, first) = (number(0, 10), number(1, 1));
    let skills = [skill(2), skill(3)];
    let log = args.iter().any(|a| a == "log");
    let mut rules = modes::wasp::rules::WaspRules::default();
    if let Some(n) = args
        .iter()
        .find_map(|a| a.strip_prefix("push=")?.parse().ok())
    {
        rules.push_time = n;
    }
    let all: Vec<_> = std::thread::scope(|s| {
        let play = |seed| {
            let rules = rules.clone();
            move || {
                zones::wasp_bots::play(5, skills, seed * 7919, rules, 360_000, &mut |_, _, _| {})
            }
        };
        let running: Vec<_> = (first..first + matches).map(|n| s.spawn(play(n))).collect();
        running.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (mut how, mut teams) = (BTreeMap::<String, u32>::new(), [0; 2]);
    let (mut what, mut rounds, mut long) = (BTreeMap::<String, u32>::new(), 0u32, Vec::new());
    for (n, p) in all.iter().enumerate() {
        println!(
            "match {}: {} rounds, over: {}, {:.0} us a tick",
            first + n as i32,
            p.rounds.len(),
            p.over,
            p.time.as_micros() as f64 / f64::from(p.ticks.max(1))
        );
        for (team, by, ticks) in &p.rounds {
            println!(
                "  {} {by}: {:.0} s",
                modes::wasp::game::TEAMS[*team as usize],
                *ticks as f32 / 100.0
            );
            *how.entry(by.clone()).or_default() += 1;
            teams[*team as usize] += 1;
            rounds += 1;
            long.push(ticks / 100);
        }
        for (t, line) in &p.log {
            if log {
                println!("    {:.1}: {line}", *t as f32 / 100.0);
            }
            // (Names say nothing.)
            let line = match line.split_once(" (") {
                Some((_, role)) if line.ends_with("died") => format!("died: {role}"),
                _ => line.clone(),
            };
            let words: String = line
                .chars()
                .map(|c| if c.is_ascii_digit() { '#' } else { c })
                .collect();
            let words = words.replace("##", "#").replace("##", "#");
            let kind: Vec<&str> = words.split([' ', '{', '(']).take(3).collect();
            *what.entry(kind.join(" ")).or_default() += 1;
        }
    }
    long.sort_unstable();
    println!(
        "\n{rounds} rounds; Orange {} Blue {}; {how:?}",
        teams[0], teams[1]
    );
    println!("seconds: {long:?}");
    for (k, n) in what.iter().filter(|x| *x.1 >= matches as u32) {
        println!(
            "{:8.1} a round  {k}",
            f64::from(*n) / f64::from(rounds.max(1))
        );
    }
}
