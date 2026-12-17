use s19sim::{
    combat::{Battle, Model},
    game::{Capture, Game, Policy},
    rng::Random,
    rules::Piece,
    season::lobby::Config,
};
use serde_json::{json, Value};
use std::{
    io::{self, Write},
    time::Instant,
};
pub type Fallible = Result<(), Box<dyn std::error::Error>>;
use s19sim::replay::{header, season_header, verify};
pub fn replay(path: Option<String>) -> Fallible {
    let checked = match path.as_deref() {
        None | Some("-") => verify(io::stdin().lock())?,
        Some(path) => verify(io::BufReader::new(std::fs::File::open(path)?))?,
    };
    println!("{}", checked.result);
    Ok(())
}
pub fn trace(seed: i64, policy: Policy, capture: Capture) -> Fallible {
    write_trace(Game::new(seed), policy, capture, header(seed, capture))
}
fn write_trace(mut game: Game, policy: Policy, capture: Capture, h: Value) -> Fallible {
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "{h}")?;
    while !game.done() {
        let ids = game
            .ready()
            .into_iter()
            .map(|i| game.choose(i, policy))
            .collect::<Vec<_>>();
        let row = game.step(&ids, capture)?.unwrap();
        writeln!(out, "{row}")?
    }
    writeln!(out, "{}", json!(game.outcome().unwrap()))?;
    out.flush()?;
    Ok(())
}
pub fn bench(seed: i64, count: usize, cmd: &str) -> Fallible {
    let combat = matches!(cmd, "bench-combat" | "bench-calibrated");
    let profile = if cmd == "bench-calibrated" {
        Model::Calibrated
    } else {
        Model::ClientV4
    };
    let game = |s| {
        if cmd == "bench-season" {
            Game::season(s, Config::tables())
        } else {
            Ok(Game::new(s))
        }
    };
    if count == 0 {
        return Err("count must be positive".into());
    }
    let board = |offset: usize| {
        [0, 2, 4, 5, 21, 23, 24, 26]
            .into_iter()
            .enumerate()
            .map(|(i, c)| Piece(offset + i, 2, c, vec![]))
            .collect::<Vec<_>>()
    };
    let left = board(0);
    let right = board(8);
    let mut rng = Random::named(&format!("{seed}/battles"));
    let fight = Battle {
        left: &left,
        right: &right,
        stage: 4,
        perks: [&[], &[]],
        scale: 100,
        loss: 7,
    };
    let mut ticks = 0;
    let mut decisions = 0;
    let mut checksum = 0;
    if combat {
        let _ = fight.resolve_opening(&mut Random::named("warmup"), profile, Default::default());
    } else {
        let _ = game(seed)?.play(Policy::Baseline);
    }
    let start = Instant::now();
    for i in 0..count {
        if combat {
            let f = fight.resolve_opening(&mut rng, profile, Default::default());
            ticks += f.ticks as i64;
            checksum += f.signed as i64
        } else {
            let f =
                game(seed.checked_add(i as i64).ok_or("seed overflow")?)?.play(Policy::Baseline);
            decisions += f.decisions;
            checksum += f
                .placements
                .iter()
                .enumerate()
                .map(|(i, &rank)| ((i + 1) * rank) as i64)
                .sum::<i64>();
        }
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "{}",
        json!({"count":count,"seconds":secs,"per_second":count as f64/secs,"decisions":decisions,"ticks":ticks,"checksum":checksum})
    );
    Ok(())
}

pub fn archive(cmd: &str, args: Vec<String>) -> Fallible {
    use s19sim::season::{
        catalog::CARDS,
        draft::carousel,
        items::ITEMS,
        odds::{self, TABLES},
        sampling,
    };
    let value=match (cmd,args.as_slice()){
        ("catalog",[])=>json!({"profile":"19.1C","items":*ITEMS,"augments":*CARDS,"odds":*TABLES,
        "event_ids":CARDS.iter().filter(|c|c.event()).map(|c|c.id).collect::<Vec<_>>(),
        "sampling":{"encounter_1":sampling::ENCOUNTERS,"augment_38":sampling::PATTERNS,
        "beat_drop_56":sampling::BEAT,"high_counts":sampling::HIGH_COUNTS,"normal":sampling::NORMAL,"high":sampling::HIGH}}),
        ("odds",[])=>json!(*TABLES),
        ("odds",[name])=>json!(odds::table(name)?),
        ("odds",[name,seed])=>json!(odds::table(name)?.draw(&mut Random::named(seed))?),
        ("loot",[stage,seed,..])if args.len()<=3=>json!(odds::loot(stage.parse()?,args.get(2).map(|s|s.parse()).transpose()?,&mut Random::named(seed))?),
        ("carousel",[stage,n,seed,..])if args.len()<=4=>json!(carousel(stage.parse()?,n.parse()?,args.get(3).map(|s|s.parse()).transpose()?,&mut Random::named(seed))?),
        _=>return Err("expected catalog, odds [name [seed]], loot stage seed [row], or carousel stage slots seed [row]".into())
    };
    println!("{value}");
    Ok(())
}

pub fn season(seed: i64, policy: Policy, capture: Capture, source: Option<String>) -> Fallible {
    let cfg: Config = match source.as_deref() {
        None => Config::tables(),
        Some("-") => serde_json::from_reader(io::stdin().lock())?,
        Some(name) => serde_json::from_reader(std::fs::File::open(name)?)?,
    };
    let mut game = Game::season(seed, cfg.clone())?;
    if capture == Capture::None {
        println!("{}", json!(game.play(policy)));
        return Ok(());
    }
    let h = season_header(seed, capture, &cfg, &game);
    write_trace(game, policy, capture, h)
}
