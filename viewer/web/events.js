// Frame indices are stable across target changes, deaths and summons.
// This layer only indexes the verified snapshots and settled packets.
const formatSeconds = tick => (tick / D.ticksPerSecond).toFixed(2) + "s";
const timeStamp = tick => (tick / D.ticksPerSecond).toFixed(2).padStart(5, "0");
const fraction = (n, total) => total > 0 ? Math.min(1, Math.max(0, n / total)) : 0;
const ratio = (n, total) => (100 * fraction(n, total)) + "%";
const digits = value => value.toLocaleString("en-US", {maximumFractionDigits: 2});
const roleLabel = role => (lang === "zh" ? {
  Tank: "坦克", Fighter: "战士", Caster: "法师", Assassin: "刺客",
  Marksman: "射手", Specialist: "专家"
}[role] : role) || role;
const summonLabel = kind => ({
  scuttle: tr("迅捷蟹", "Scuttle"), tower: tr("防御塔", "Tower"), ghoul: tr("食尸鬼", "Ghoul"),
  idol: tr("神像", "Idol"), copy: tr("分身", "Copy"), dummy: tr("训练假人", "Dummy")
})[kind] || kind;
const typeLabel = school => ({
  physical: tr("物理", "Physical"), magic: tr("魔法", "Magic"), true: tr("真实", "True")
})[school];
const kindLabel = kind => ({
  attack: tr("普攻出手", "Attack"), cast: tr("施法", "Cast"), lock: tr("锁定", "Target"),
  release: tr("失去目标", "Lost target"), out: tr("阵亡", "Eliminated"),
  spawn: tr("登场", "Spawn"), hit: tr("命中", "Hit"), taken: tr("受击", "Taken"),
  effect: tr("额外效果", "Effect"), move: tr("移动", "Move")
})[kind];

function loadout(kit) {
  const held = kit.inventory.map(id => ({id, name: itemName(id), bonus: false}));
  if (!D.season) return held;
  const remaining = kit.inventory.slice();
  for (const id of kit.active) {
    const index = remaining.indexOf(id);
    if (index >= 0) remaining.splice(index, 1);
    else held.push({id, name: typeof id === "number" ? itemName(id) : id, bonus: true});
  }
  return held;
}

function battleData(fight, perspective) {
  const [a, b, ghost, signed, [end, left, right, frames], summons, meta] = fight;
  const home = a === perspective ? 0 : 1;
  const sides = [a, b].map((id, i) => ({
    id, own: home === i, name: player(id) + (i === 1 && ghost ? tr(" 镜像", " ghost") : "")
  }));
  const actors = [...left, ...right].map(([[key, stars]], i) => ({
    i, key, stars, name: unit(key), role: roleLabel(D.roles[key]), team: +(i >= left.length),
    kit: loadout(meta.gear[i]), born: 0
  }));
  for (const summon of summons) {
    actors[summon.index] = {
      i: summon.index, name: summonLabel(summon.kind), role: tr("召唤物", "Summon"),
      team: summon.side, stars: 0, kit: [], born: summon.born ?? Infinity
    };
  }
  const all = actors.filter(u => u && u.born <= end);
  const at = tick => frames[tick];
  const cell = n => home ? 55 - n : n;
  const maximum = (tick, i) => meta.maxima[tick][i];
  const outgoing = Array.from({length: frames.length}, () => []);
  const launches = Array.from({length: frames.length}, () => new Set());
  const casts = Array.from({length: frames.length}, () => new Set());
  const events = actors.map(() => []);
  function record(i, tick, kind, other = -1, packet = null) {
    events[i]?.push({tick, kind, other, packet});
  }
  for (const u of all) {
    const i = u.i;
    u.own = u.team === home;
    if (u.born > 0) record(i, u.born, "spawn");
    for (let t = Math.max(u.born, 1); t <= end; t++) {
      const old = at(t-1)[i], now = at(t)[i];
      if (old[1] > 0 && !now[1]) record(i, t, "out");
      if (now[1] <= 0) continue;
      if (now[5] !== old[5]) record(i, t, now[5] < 0 ? "release" : "lock", now[5]);
      if (t > u.born && now[0] !== old[0]) record(i, t, "move");
    }
  }
  for (const [t, i, j] of meta.attacks) {
    record(i, t, "attack", j);
    launches[t].add(i);
  }
  for (const [t, i, j] of meta.casts) {
    record(i, t, "cast", j);
    casts[t].add(i);
  }
  for (const columns of meta.damage) {
    const p = Object.fromEntries(D.damageColumns.map((k, n) => [k, columns[n]]));
    outgoing[p.tick].push(p);
    record(p.source, p.tick, p.trigger === "effect" ? "effect" : "hit", p.target, p);
    if (p.source !== p.target) record(p.target, p.tick, "taken", p.source, p);
  }
  const order = ["spawn", "move", "lock", "release", "attack", "cast", "hit", "effect", "taken", "out"];
  for (const u of all) {
    u.events = events[u.i].sort((x, y) => x.tick - y.tick || order.indexOf(x.kind) - order.indexOf(y.kind));
    u.casts = u.events.filter(e => e.kind === "cast").map(e => e.tick);
  }
  // Choose an equipped starter with mana using opening observations only.
  const preference = u => 100 * Number(u.own) + 20 * Number(at(0)[u.i][8] > 0)
    + u.kit.length * 4 + u.stars;
  const initial = all.filter(u => u.born === 0).sort((x, y) => preference(y) - preference(x))[0] || all[0];
  return {fight, home, sides, end, actors, all, at, cell, maximum, outgoing, launches, casts,
    initial: initial?.i ?? -1, result: home ? -signed : signed};
}

function eventDetail(e) {
  const other = battle.actors[e.other];
  if (e.kind === "move") return coordinate(battle.cell(battle.at(e.tick)[tracked][0]));
  return other?.name || "";
}

function packetInfo(p) {
  const school = typeLabel(p.school);
  const values = [
    [tr("来源", "Source"), battle.actors[p.source]?.name],
    [tr("目标", "Target"), battle.actors[p.target]?.name],
    [tr("类型", "Type"), school + (p.critical ? tr(" · 暴击", " · Crit") : "")],
    [tr("触发", "Trigger"), kindLabel(p.trigger)],
    ...(p.trigger !== "effect" ? [[tr("出手", "Launch"), formatSeconds(p.launched)]] : []),
    [tr("结算", "Impact"), formatSeconds(p.tick)],
    [tr("减伤前", "Pre-mitigation"), p.before_defense + p.before_defense_fraction_1e6 / 1e6],
  ];
  if (p.school !== "true") {
    values.push([tr("抗性", "Resistance"), p.resistance],
      [tr("削减 / 穿透", "Shred / penetration"), p.reduction_pct + "% / " + p.penetration_pct + "%"],
      [tr("有效抗性", "Effective resistance"), p.effective_resistance],
      [tr("减伤", "Durability"), +(p.durability_pct + p.trait_bonus_fraction_1e4 / 1e4).toFixed(4) + "%"],
      [tr("固定格挡", "Flat block"), p.flat_block]);
  }
  values.push([tr("结算伤害", "Displayed"), p.displayed],
    [tr("护盾吸收", "Shielded"), p.absorbed], [tr("生命损失", "HP lost"), p.hp_lost]);
  if (p.deferred) values.push([tr("延后扣除", "Deferred"), p.deferred]);
  if (p.transferred) values.push([tr("转移", "Transferred"), p.transferred]);
  if (p.overkill) values.push([tr("溢出", "Overkill"), p.overkill]);
  return values;
}
