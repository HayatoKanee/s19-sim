use s19sim::{
    combat::Battle,
    rng::Random,
    rules::{Piece, PVE, PVP, RECIPES, RULES},
};
use serde::Deserialize;
use std::io::{self, BufRead, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    left: Vec<Piece>,
    right: Vec<Piece>,
    stage: usize,
    #[serde(default)]
    perks: [Vec<String>; 2],
    #[serde(default)]
    practice: bool,
    #[serde(default)]
    frames: bool,
}

fn battles(seed: i64, approach: bool) -> Result<(), Box<dyn std::error::Error>> {
    let mut rng = Random::named(&format!("{seed}/battles"));
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let b: Input = serde_json::from_str(&line?)?;
        if !(1..=8).contains(&b.stage) {
            return Err("invalid stage".into());
        }
        for board in [&b.left, &b.right] {
            let mut seen = 0u32;
            for Piece(k, z, c, items) in board {
                if !(0..28).contains(c)
                    || seen & (1 << c) != 0
                    || !(1..=4).contains(z)
                    || RULES.units.get(*k).is_none_or(|s| s.hp[z - 1] == 0)
                    || items.len() > 3
                    || items.iter().any(|&id| id >= RECIPES.len())
                {
                    return Err("invalid deployment".into());
                }
                seen |= 1 << c;
            }
        }
        for p in b.perks.iter().flatten() {
            if !matches!(
                p.as_str(),
                "grant" | "study" | "savings" | "focus" | "vigor" | "armor" | "haste"
            ) {
                return Err(format!("unknown combat perk {p}").into());
            }
        }
        let fight = Battle {
            left: &b.left,
            right: &b.right,
            perks: [&b.perks[0], &b.perks[1]],
            stage: b.stage,
            scale: if !b.practice {
                100
            } else if b.stage == 1 {
                20
            } else {
                30 + 10 * b.stage as i32
            },
            loss: if b.practice { PVE } else { PVP }[b.stage],
        };
        let result = if approach {
            fight.study_approach(&mut rng, b.frames)
        } else {
            fight.run(&mut rng, b.frames)
        };
        serde_json::to_writer(&mut out, &result)?;
        writeln!(out)?;
        out.flush()?;
    }
    Ok(())
}
mod cli;
mod evaluate;
use s19sim::game::{Capture, Game, Policy};
fn main() -> cli::Fallible {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    if matches!(
        cmd.as_str(),
        "measure"
            | "sample"
            | "branches"
            | "verify-damage"
            | "explain-damage"
            | "forecast"
            | "assess"
    ) {
        return evaluate::run(&cmd, args.collect());
    }
    if matches!(cmd.as_str(), "catalog" | "odds" | "loot" | "carousel") {
        return cli::archive(&cmd, args.collect());
    }
    if cmd == "replay" {
        let path = args.next();
        if args.next().is_some() {
            return Err("expected replay [trace.jsonl]".into());
        }
        return cli::replay(path);
    }
    let seed = args.next().unwrap_or_else(|| "19".to_string()).parse()?;
    if matches!(
        cmd.as_str(),
        "bench" | "bench-combat" | "bench-season" | "bench-calibrated"
    ) {
        return cli::bench(
            seed,
            args.next().unwrap_or_else(|| "10".to_string()).parse()?,
            &cmd,
        );
    }
    if cmd == "battles" || cmd == "study-approach" {
        return battles(seed, cmd == "study-approach");
    }
    let policy = match args.next().as_deref() {
        None | Some("baseline") => Policy::Baseline,
        Some("random") => Policy::Random,
        Some("hold") => Policy::Hold,
        _ => return Err("expected baseline, random or hold".into()),
    };
    match cmd.as_str() {
        "season"|"season-trace"|"season-compact"=>{
            let source=args.next();
            if args.next().is_some(){return Err("expected season seed policy [options.json]".into());}
            let capture=match cmd.as_str(){"season-trace"=>Capture::Frames,"season-compact"=>Capture::Compact,_=>Capture::None};
            cli::season(seed,policy,capture,source)
        }
        "run" => {
            let result = Game::new(seed).play(policy);
            println!("{}", serde_json::to_string(&result)?);
            Ok(())
        }
        "trace" => cli::trace(seed, policy, Capture::Frames),
        "compact" => cli::trace(seed, policy, Capture::Compact),
        _ => Err(concat!(
            "usage: s19sim run|trace|compact [seed] [baseline|random|hold]",
            " or replay < trace.jsonl or bench|bench-combat|bench-season|bench-calibrated [seed] [count]",
            " or battles|study-approach [seed] or measure|sample|branches|explain-damage|verify-damage|forecast|assess",
            " or season|season-compact|season-trace seed policy [options.json] or catalog|odds|loot|carousel"
        )
        .into()),
    }
}
