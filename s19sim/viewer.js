"use strict";
const D = JSON.parse(document.getElementById("data").textContent),
  R = D.rounds;
const $ = id => document.getElementById(id);
const put = (id, value) => {
  $(id).textContent = value
};

function add(parent, tag, value, cls) {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  if (value !== undefined) el.textContent = value;
  parent.append(el);
  return el;
}

function vector(parent, box, size) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", box);
  svg.setAttribute("width", size);
  svg.setAttribute("height", size);
  svg.setAttribute("aria-hidden", "true");
  parent.append(svg);
  return svg;
}

function draw(svg, tag, attrs) {
  const node = document.createElementNS(svg.namespaceURI, tag);
  for (const [key, val] of Object.entries(attrs)) node.setAttribute(key, val);
  svg.append(node);
}
// A stable mark for each numeric key, shared by the field, inventory and totals.
// Shapes are original silhouettes. They do not encode cost, class or strength.
const crests = [
  // Owl
  ["M2 5l9 4 5-3 5 3 9-4-2 16-12 9L4 21z",
   "M5 12l10 3-3 7-6-3zm22 0-10 3 3 7 6-3z",
   "M8 15l4 1-1 3-3-1zm16 0-4 1 1 3 3-1zm-10 6h4l-2 5z"],
  // Crown
  ["M3 8l8 5 5-11 5 11 8-5-3 17-10 4-10-4z",
   "M6 16l10 3 10-3-2 7-8 3-8-3z",
   "M9 19l5 2v2l-5-2zm14 0-5 2v2l5-2zM16 8l2 5-2 3-2-3z"],
  // Falcon
  ["M1 4l12 5 3-4 3 4 12-5-5 10 4-1-8 11-6 6-6-6-8-11 4 1z",
   "M6 11l10 5 10-5-5 9-5-1-5 1z",
   "M9 14l4 2-1 2zm14 0-4 2 1 2zm-7 3 3 5-3 5-3-5z"],
  // Stag
  ["M2 2l5 7 1-6 3 9 5-3 5 3 3-9 1 6 5-7-1 10-6 4-1 8-6 6-6-6-1-8-6-4z",
   "M8 14l8 4 8-4-5 8h-6z",
   "M10 17l4 2-1 2zm12 0-4 2 1 2zm-8 7h4l-2 3z"],
  // Beetle
  ["M14 3h4v5l5-3-2 7 6 2 2 8-8 6-5 2-5-2-8-6 2-8 6-2-2-7 5 3z",
   "M7 14l9-4 9 4-2 6-6 2v7h-2v-7l-6-2z",
   "M9 14l5 2v3l-4-2zm14 0-5 2v3l4-2z"],
  // Lynx
  ["M4 2l9 7h6l9-7-1 13 3 7-8 2-6 6-6-6-8-2 3-7z",
   "M7 9l5 4-5-1zm18 0-5 4 5-1zM5 14l11 4 11-4-6 8-5-2-5 2z",
   "M9 17l5 2-2 1zm14 0-5 2 2 1zm-10 6h6l-3 3z"],
  // Sentinel
  ["M15 2h2l3 4 7 3 2 13-9 7-4-3-4 3-9-7L5 9l7-3z",
   "M6 13h20l-2 5-5 1-3 7-3-7-5-1z",
   "M8 15h6v2H9zm16 0h-6v2h5zM16 5l2 4-2 4-2-4z"],
  // Ram
  ["M2 19V9l6-6 8 6 8-6 6 6v10l-5 3 1-11-4 1 1 9-7 9-7-9 1-9-4-1 1 11z",
   "M8 14l8 3 8-3-3 7-5 1-5-1z",
   "M10 16l4 2-1 2zm12 0-4 2 1 2zm-8 7h4l-2 4z"],
  // Moth
  ["M1 4l11 4 4 6 4-6 11-4-2 13-6 2 5 4-8 6-4-7-4 7-8-6 5-4-6-2z",
   "M4 8l7 3 3 7-8-3zm24 0-7 3-3 7 8-3zM16 15l2 4-2 9-2-9z",
   "M6 10l4 2 1 3-4-2zm20 0-4 2-1 3 4-2zM16 3l2 4-2 4-2-4z"],
  // Rook
  ["M4 3h5v5h4V3h6v5h4V3h5v11l-4 4 3 10H5l3-10-4-4z",
   "M6 12h20l-4 5H10zm5 7h10l2 6H9z",
   "M10 13h4v2h-4zm8 0h4v2h-4zm-3 7h2v6h-2z"],
  // Flame
  ["M8 6l2 9 9-14 1 12 7-6 2 12-5 8-8 3-8-3-5-8z",
   "M7 15l9 4 9-4-2 8-7 4-7-4z",
   "M10 19l4 2v2l-4-2zm12 0-4 2v2l4-2z"],
  // Shell
  ["M2 13l7-8 7-3 7 3 7 8-3 11-11 6-11-6z",
   "M4 14l8-5 4 4 4-4 8 5-4 9-8 3-8-3z",
   "M8 15l5 1v4l-4-1zm16 0-5 1v4l4-1zm-8-9 2 3-2 2-2-2z"]
];
const tints = ["#f1b460", "#82cdff", "#c6a0ff", "#e782a9", "#6bd7b9", "#e2d57e", "#ff9473", "#89a8ff"];

function crest(parent, key) {
  // 35 is coprime to 96, so the first 94 keys have distinct shape/color pairs.
  const id = (key * 35) % (crests.length * tints.length);
  const index = Math.floor(id / tints.length);
  const [shape, face, eyes] = crests[index];
  const color = tints[(id + index * 3) % tints.length];
  const svg = vector(parent, "0 0 32 32", 32);
  draw(svg, "path", {d: shape, fill: color});
  draw(svg, "path", {d: face, fill: "#172023"});
  draw(svg, "path", {d: eyes, fill: "#faf5df"});
}

function portrait(parent, key, shop = false) {
  const slot = add(parent, "span", undefined, "portrait");
  slot.setAttribute("aria-hidden", "true");
  const pack = D.portraits;
  const wide = shop && pack?.shop?.[key];
  const src = wide || pack?.icon?.[key];
  if (!src) return crest(slot, key);
  if (wide) slot.classList.add("wide");
  const img = add(slot, "img");
  img.alt = "";
  img.onerror = () => {
    img.remove();
    slot.classList.remove("wide");
    crest(slot, key);
  };
  img.src = src;
}

const paths = {
  prev: "M18 5l-7 7 7 7 M6 5v14",
  next: "M6 5l7 7-7 7 M18 5v14",
  back: "M15 5l-7 7 7 7",
  forward: "M9 5l7 7-7 7",
  play: "M6 4l13 8-13 8Z",
  pause: "M8 4v16 M16 4v16"
};
let pos = D.start,
  seat = R[pos].steps.findIndex(s => s.length),
  step = 0,
  timer = null;
let lang = D.languages.zh ? "zh" : "en";
const tr = (cn, en) => lang === "zh" ? cn : en;
const unit = k => D.languages[lang]?.units[k] ?? "#" + k;
const group = k => D.languages[lang]?.groups[k] ?? "G" + k;
const player = i => i === -1 ? tr("野怪", "Neutrals") : tr("玩家 ", "P") + (i + 1);
const names = {
  end: ["结束准备", "End planning"],
  roll: ["刷新商店", "Refresh"],
  xp: ["购买经验", "Buy XP"],
  lock: ["锁定商店", "Lock shop"],
  buy: ["购买", "Buy"],
  sell_board: ["出售", "Sell"],
  sell_bench: ["出售", "Sell"],
  field: ["上场", "Deploy"],
  recall: ["下场", "Bench"],
  swap: ["替换", "Swap"],
  move: ["移动", "Move"],
  equip: ["装备", "Equip"],
  draft: ["选秀", "Draft"],
  upgrade: ["强化", "Upgrade"],
  collect: ["购买神秘乐器", "Buy a mystical instrument"]
};
const perks = {
  ascension: ["飞升", "Ascension"], partial_ascension: ["部分飞升", "Partial Ascension"],
  boxing_lessons: ["拳击课程", "Boxing Lessons"], focused_fire: ["集中火力", "Focused Fire"],
  group_hug: ["团体拥抱", "Group Hug"], group_hug_ii: ["团体拥抱 II", "Group Hug II"],
  glass_cannon: ["玻璃大炮", "Glass Cannon"], glass_cannon_ii: ["玻璃大炮 II", "Glass Cannon II"],
  tons_of_stats: ["海量属性", "Tons of Stats"], tons_of_stats_ii: ["海量属性 II", "Tons of Stats II"],
  rare_collection: ["稀有收藏", "Rare Collection"], plot_armor: ["主角光环", "Plot Armor"],
  grant: ["金币 +8", "+8 gold"], study: ["经验 +8", "+8 XP"],
  savings: ["持有 20 金币时收入 +1", "+1 income at 20 gold"],
  armor: ["双抗 +10", "+10 armor & MR"], vigor: ["生命 +120", "+120 HP"],
  focus: ["初始法力 +15", "+15 starting mana"], haste: ["攻速 +0.1", "+0.1 AS"]
};
const roundName = r => r.kind === "draft" ? tr("共享选秀", "Shared draft") :
  r.kind === "pve" ? tr("野怪", "Neutral encounter") : tr("玩家对战", "PvP");
function offerName([key, part, gold, xp]) {
  const extra = key !== null ? unit(key) : gold ? "+" + gold + tr(" 金币", " gold") : "+" + xp + " XP";
  return extra + " · " + itemName(part);
}

function describe(s) {
  const [key, i, j] = D.actions[s.action];
  const label = tr(...names[key]);
  if (key === "collect") return label + " · " + s.season.offer + tr(" 金币"," gold");
  if (key === "draft") return label + " · " + offerName(s.phase.offers[i]);
  if (key === "upgrade") return label + " · " + tr(...perks[s.phase.upgrades[i]]);
  if (key === "lock" && s.locked) return tr("解锁商店", "Unlock shop");
  if (key === "move") return label + " " + unit(s.board[i][0]) + " " + coordinate(s.board[i][2]) + " → " +
    coordinate(j);
  if (key === "equip") return label + " " + itemName(s.bag[i]) + " → " + unit(s.board[j][0]);
  if (key === "buy") return label + " " + unit(s.shop[i]);
  if (key === "swap") return label + " " + unit(s.board[j][0]) + " → " + unit(s.bench[i][0]);
  if (i >= 0) return label + " " + unit((["recall", "sell_board"].includes(key) ? s.board : s.bench)[i][0]);
  return label;
}

function control(id, icon, label) {
  const b = $(id);
  b.title = label;
  b.setAttribute("aria-label", label);
  b.replaceChildren();
  draw(vector(b, "0 0 24 24", 17), "path", {
    d: paths[icon],
    stroke: "currentColor",
    "stroke-width": 1.6,
    "stroke-linejoin": "round",
    fill: icon === "play" ? "currentColor" : "none"
  });
  if (id === "play" || id === "watch") add(b, "span", label);
}
const last = Array.from({
  length: 8
}, (_, i) => R.findLastIndex(r => r.steps[i].length));

function seek(round, idx = 0, force = false) {
  exitBattle();
  if (!force) pause();
  pos = Math.max(0, Math.min(round, last[seat]));
  const list = R[pos].steps[seat];
  step = idx < 0 ? list.length - 1 : Math.min(idx, list.length - 1);
  render();
}

function move(dir, auto = false) {
  const count = R[pos].steps[seat].length;
  if (dir > 0 && step === count - 1) {
    if (pos === last[seat]) {
      pause();
      return
    }
    seek(pos + 1, 0, auto);
  } else if (dir < 0 && step === 0) {
    if (pos) seek(pos - 1, -1);
  } else seek(pos, step + dir, auto);
}

function pause() {
  if (timer !== null) clearInterval(timer);
  timer = null;
  control("play", "play", tr("播放", "Play"));
}

function toggle() {
  if (timer !== null) {
    pause();
    return
  }
  if (pos === last[seat] && step === R[pos].steps[seat].length - 1) seek(0);
  timer = setInterval(() => move(1, true), 920);
  control("play", "pause", tr("暂停", "Pause"));
}

function choose(i) {
  seat = i;
  seek(pos > last[i] ? last[i] : pos, pos > last[i] ? -1 : 0);
}

function timeline() {
  const svg = $("plot");
  svg.replaceChildren();
  const x = i => 8 + 1184 * i / (R.length - 1),
    y = hp => 8 + (100 - hp) * .78;
  for (const hp of [25, 50, 75, 100]) {
    draw(svg, "path", {
      d: "M8 " + y(hp) + " H1192",
      stroke: "#34393e",
      "stroke-width": .8
    });
  }
  const line = i => R.slice(0, last[i] + 1).map((r, j) => (j ? "L" : "M") + x(j) + "," + y(r.steps[i][0]
    .hp)).join(" ");
  for (let i = 0; i < 8; i++) {
    if (i === seat) continue;
    draw(svg, "path", {
      d: line(i),
      stroke: "#78828a",
      opacity: .68,
      "stroke-width": 1.6,
      fill: "none",
      "vector-effect": "non-scaling-stroke"
    });
  }
  draw(svg, "path", {
    d: line(seat),
    stroke: "#c6f47c",
    "stroke-width": 2.7,
    fill: "none",
    "vector-effect": "non-scaling-stroke"
  });
  if (D.reference) {
    draw(svg, "path", {
      d: D.reference.rounds.slice(0,R.length).map((r,j)=>(j?"L":"M")+x(j)+","+y(r.hp)).join(" "),
      stroke: "#fac377", "stroke-width": 2, "stroke-dasharray":"6 4",
      fill:"none","vector-effect":"non-scaling-stroke"
    });
  }
  draw(svg, "path", {
    d: "M" + x(pos) + " 1 V98",
    stroke: "#eef7e6",
    "stroke-dasharray": "3 3"
  });
  draw(svg, "ellipse", {
    cx: x(pos),
    cy: y(R[pos].steps[seat][0].hp),
    rx: 5 * 1200 / Math.max(1, svg.clientWidth),
    ry: 5,
    fill: "#c6f47c",
    stroke: "#141618",
    "stroke-width": 2
  });
  $("scrub").max = R.length - 1;
  $("scrub").value = pos;
  $("scrub").setAttribute("aria-valuetext", R[pos].label);
  $("round").value = pos;
  for (const option of $("round").options) option.disabled = +option.value > last[seat];
  $("prev").disabled = !pos;
  $("back").disabled = !pos && !step;
  $("next").disabled = pos === last[seat];
  $("forward").disabled = pos === last[seat] && step === R[pos].steps[seat].length - 1;
}

const coordinate = index => "ABCDEFG" [index % 7] + (1 + Math.floor(index / 7));
const parts = [
  ["强攻", "Power"],
  ["防护", "Guard"],
  ["生命", "Vitality"],
  ["急速", "Tempo"]
];
const itemName = k => D.recipes[k].map(i => tr(...parts[i])).join(" + ");
const traits = key => D.groups.flatMap((g, n) => g.includes(key) ? [group(n)] : []);

function gear(node, items) {
  if (!items?.length) return;
  const list = add(node, "span", undefined, "gear");
  for (const item of items) {
    const recipe = D.recipes[item];
    const slot = add(list, "i", undefined, recipe.length === 2 ? "pair" : "");
    const paths = ["M9 1 3 9h4l-1 6 7-9H9Z", "M8 1 2 4v4q0 4 6 7 6-3 6-7V4Z",
      "M6 2h4v4h4v4h-4v4H6v-4H2V6h4Z", "M2 5l6 5 6-5M2 10l6 5 6-5"
    ];
    for (const part of recipe) draw(vector(slot, "0 0 16 16", 12), "path", {
      d: paths[part],
      fill: "none",
      stroke: "currentColor",
      "stroke-width": 1.6
    });
  }
  list.title = items.map(itemName).join(" / ");
  list.setAttribute("aria-label", list.title);
}

function describePiece(piece) {
  const [key, stars, , items] = piece;
  return [unit(key), stars + tr(" 星", " stars"), ...traits(key), ...items.map(itemName)].join(" · ");
}

const isCast = action => ["ward", "pulse", "bolt"].includes(action);
const actionName = action => ({
  ward: tr("护盾", "Ward"), pulse: tr("脉冲", "Pulse"), bolt: tr("飞弹", "Bolt"),
  attack: tr("普攻", "Attack"), move: tr("移动", "Move"), idle: tr("待命", "Ready"),
  out: tr("阵亡", "Out")
})[action];

function putPiece(tile, piece, status) {
  const [key, stars, , items] = piece;
  tile.classList.add("filled", "c" + D.cost[key]);
  if (status?.foe) tile.classList.add("foe");
  const slot = add(tile, "span", undefined, "token");
  portrait(slot, key);
  const rank = add(slot, "span", undefined, "rank");
  for (let n = 0; n < stars; n++) draw(vector(rank, "0 0 20 20", 10), "path", {
    d: "M10 0 L13 6 20 8 15 12 16 19 10 16 4 19 5 12 0 8 7 6Z",
    fill: "currentColor"
  });
  add(slot, "span", unit(key), "who");
  if (status) {
    const hp = add(slot, "span", undefined, "hp");
    add(hp, "span").style.width = 100 * status.hp / status.max + "%";
    if (status.cap) {
      const mp = add(slot, "span", undefined, "hp mana");
      add(mp, "span").style.width = 100 * status.mana / status.cap + "%";
    }
    if (status.shield) tile.classList.add("shielded");
    if (isCast(status.action)) tile.classList.add("casting");
    if (status.action) tile.dataset.actor = status.actor;
  }
  gear(slot, items);
  tile.title = coordinate(status?.cell ?? piece[2]) + " · " + describePiece(piece);
  if (status) tile.title += " · " + status.hp + " HP · " + status.dealt + tr(" 伤害", " damage");
  if (status?.action) {
    tile.title += " · " + status.mana + "/" + status.cap + " MP · " + tr("护盾 ", "Shield ") +
      status.shield + tr(" / 已吸收 ", " / blocked ") + status.absorbed + " · " + actionName(status.action);
    if (status.aim) tile.title += " → " + status.aim;
  }
  if (D.baseStats) {
    const [health, ad, speed, armor, resist, range, start, max] = D.baseStats[key];
    tile.title += tr(" · 基础值 ", " · Base ") + health[stars-1] + " HP · " + (ad[stars-1] ?? ("≈" + ad.at(-1))) +
      " AD · " + speed / 100 + tr(" 攻速 · 双抗 ", " AS · Armor/MR ") + armor + "/" + resist +
      tr(" · 射程 ", " · Range ") + range + " · " + start + "/" + max + " MP";
  }
  tile.setAttribute("aria-label", tile.title);
  tile.onfocus = tile.onpointerenter = () => put("inspector", tile.title);
  tile.onclick = () => {
    if (!status?.action) return tile.onfocus();
    tracked = tracked === status.actor ? -1 : status.actor;
    drawBattle();
  };
}

function field(size, entries, from = -1, to = -1) {
  const box = $("board");
  box.className = size === 8 ? "units field battle" : "units field";
  box.replaceChildren();
  let lane;
  for (let n = 0; n < size * 7; n++) {
    if (n % 7 === 0) lane = add(box, "div", undefined, "lane");
    const entry = entries.get(n);
    const cls = "hex" + (n === from ? " hot" : "") + (n === to ? " dest" : "");
    if (entry) putPiece(add(lane, "button", undefined, cls), entry.piece, entry.status);
    else add(lane, "span", coordinate(n), cls);
  }
}

function deploy(obs, kind, i, j) {
  const index = ["swap", "equip"].includes(kind) ? j : ["move", "recall", "sell_board"].includes(kind) ? i : -
    1;
  if (!D.tactical) {
    units("board", obs.board, obs.level, index);
    return;
  }
  const cells = new Map(obs.board.map(piece => [piece[2], {
    piece
  }]));
  let destination = kind === "move" ? j : -1;
  if (kind === "field") {
    destination = 0;
    while (cells.has(destination)) destination++;
  }
  field(4, cells, obs.board[index]?.[2], destination);
  const bag = $("bag");
  bag.replaceChildren();
  add(bag, "h2", tr("装备栏", "Inventory"));
  if (!obs.bag.length) add(bag, "span", tr("空", "Empty"));
  obs.bag.forEach((k, n) => {
    const item = add(bag, "span", undefined, kind === "equip" && i === n ? "item hot" : "item");
    gear(item, [k]);
    item.append(itemName(k));
  });
  put("inspector", index < 0 ? tr("选择场上棋子查看羁绊与装备", "Select a unit for traits and items") : describePiece(obs
    .board[index]));
}

let tracked = -1,
  inBattle = false,
  clock = 0,
  watching = null;

function currentFight() {
  return R[pos].fights?.find(([a, b, ghost]) => a === seat || (!ghost && b === seat));
}

function stopBattle() {
  clearInterval(watching);
  watching = null;
  control("watch", "play", tr("播放", "Play"));
}

function exitBattle() {
  tracked = -1;
  stopBattle();
  inBattle = false;
  clock = 0;
}

function showTeams(a, b, ghost, damage, split, initial, snapshot, finished) {
  const rival = seat === a ? b : a;
  const name = id => player(id) + (ghost && id === b ? tr(" 镜像", " ghost") : "");
  const panel = $("duelScore");
  panel.replaceChildren();
  function team(id) {
    const block = add(panel, "div", undefined, id === seat ? "allies" : "opponents");
    const head = add(block, "div", undefined, "teamRow");
    let alive = 0, count = 0, hp = 0, start = 0;
    snapshot.forEach((row, i) => {
      if ((i < split ? a : b) !== id) return;
      count++;
      alive += Number(row[1] > 0);
      hp += row[1];
      start += initial[i][1];
    });
    add(head, "b", name(id));
    const total = alive + "/" + count;
    add(head, "span", total + tr(" 存活", " alive"));
    const percent = start ? Math.min(100, 100 * hp / start) : 0;
    const bar = add(block, "div", undefined, "bar");
    add(bar, "span").style.width = percent + "%";
    block.title = tr("棋子总生命值 ", "Team HP ") + hp + " / " + start + tr("，不含护盾", " excluding shields");
  }
  team(seat);
  const center = add(panel, "div", undefined, "fightTime");
  const time = D.baseStats ? (clock / D.ticksPerSecond).toFixed(1) + " s" : tr("第 " + clock + " 步", "Tick " + clock);
  let headline = tr("回合 ", "Round ") + R[pos].label;
  let detail = time;
  if (finished) {
    headline = damage ? name(damage > 0 ? a : b) + tr(" 胜", " wins") : tr("平局", "Draw");
    const loser = damage > 0 ? b : a;
    if (damage && b >= 0 && !(ghost && loser === b))
      detail = player(loser) + " −" + Math.abs(damage) + " HP";
  }
  add(center, "b", headline);
  add(center, "span", detail);
  team(rival);
}

function drawBattle() {
  const [a, b, ghost, damage, [length, left, right, frames]] = currentFight();
  const snapshot = frames[clock];
  const cells = new Map();
  const totals = [];
  const roster = [...left, ...right];
  const events = [];
  const orient = raw => seat === a ? raw : 55 - raw;
  roster.forEach(([piece], n) => {
    const [raw, hp, dealt, mana, shield, target, action, absorbed, cap] = snapshot[n];
    const foe = (n < left.length) !== (seat === a);
    const cell = orient(raw);
    const label = unit(piece[0]) + " " + coordinate(cell);
    const aim = target >= 0 ? unit(roster[target][0][0]) + " " + coordinate(orient(snapshot[target][0])) : "";
    if (isCast(action)) events.push(label + " · " + actionName(action) + " → " + aim);
    if (!hp && clock && frames[clock-1][n][1]) events.push(label + tr(" 阵亡", " fell"));
    const status = {
      actor: n, mana, shield, aim, action, absorbed, cap,
      hp,
      cell,
      foe,
      dealt,
      max: frames[0][n][1]
    };
    if (hp) cells.set(cell, {
      piece,
      status
    });
    if (!foe) totals.push([piece, dealt]);
  });
  field(8, cells);
  $("frame").max = length;
  $("frame").value = clock;
  put("tick", clock + " / " + length);
  showTeams(a, b, ghost, damage, left.length, frames[0], snapshot, clock === length);
  put("boardLabel", tr("双方战力", "Matchup"));
  put("boardNote", tr("棋子总生命值，不含护盾", "Team HP excludes shields"));
  if (D.baseStats) {
    const actor = $("board").querySelector('[data-actor="' + tracked + '"]');
    if (actor) {
      actor.classList.add("tracking");
      $("board").querySelector('[data-actor="' + snapshot[tracked][5] + '"]')?.classList.add("targeted");
    }
    put("inspector", actor?.title ?? tr("点击棋子跟踪目标与基础属性。蓝条为法力，青色描边为护盾，金色表示施法。",
      "Select a unit to track its target and base stats. Blue shows mana, cyan a shield and gold a cast."));
    const phase = clock > D.overtime ? tr("加时 · ", "Overtime · ") : "";
    put("events", phase + (events.join("   /   ") ||
      (D.patch || "19.1") + tr(" 基础属性 · 实验技能", " base stats · Experimental spells")));
    put("nextCast", tr("下次施法", "Next cast"));
    const next = frames.findIndex((frame, i) => i > clock && frame.some(row => isCast(row[6])));
    $("nextCast").disabled = next < 0;
    $("nextCast").onclick = () => { stopBattle(); clock = next; drawBattle(); };
  } else put("inspector", tr("青色为己方，红色为对手。选择棋子查看剩余生命与累计伤害。",
    "Teal marks allies and red marks opponents. Select a unit for HP and damage."));
  damageTable(totals, clock);
  if (clock === length) stopBattle();
}

function damageTable(values, ticks) {
  put("damageLabel", inBattle ? tr("当前伤害", "Damage so far") : tr("己方总伤害", "Damage dealt"));
  put("duration", ticks + tr(" 步", " ticks"));
  const list = $("damage");
  list.replaceChildren();
  const max = Math.max(1, ...values.map(v => v[1]));
  for (const [piece, dmg] of values.sort((a, b) => b[1] - a[1])) {
    const row = add(list, "div", undefined, "output");
    portrait(row, piece[0]);
    add(row, "span", unit(piece[0]) + (values.some(([p]) => p !== piece && p[0] === piece[0]) ? " " +
      coordinate(piece[2]) : ""));
    add(add(row, "span", undefined, "bar"), "span").style.width = 100 * dmg / max + "%";
    add(row, "em", dmg);
    row.title = coordinate(piece[2]) + " · " + describePiece(piece);
  }
}

function mode(obs, kind, i, j) {
  const fight = currentFight();
  const available = Boolean(fight?.[4]);
  $("tabs").hidden = !D.tactical;
  $("fight").disabled = !available;
  $("battlebar").hidden = $("duelScore").hidden = !inBattle;
  $("events").hidden = $("nextCast").hidden = !inBattle || !D.baseStats;
  $("bag").hidden = !D.tactical;
  $("damagePanel").hidden = !available;
  $("plan").setAttribute("aria-pressed", !inBattle);
  $("fight").setAttribute("aria-pressed", inBattle);
  if (inBattle) drawBattle();
  else {
    deploy(obs, kind, i, j);
    if (available) {
      const [length, left, right] = fight[4];
      damageTable((fight[0] === seat ? left : right).map(([piece, , dealt]) => [piece, dealt]), length);
    }
  }
}

function watch() {
  if (watching !== null) {
    stopBattle();
    return
  }
  const length = currentFight()[4][0];
  if (clock === length) clock = 0;
  drawBattle();
  if (!length) return;
  control("watch", "pause", tr("暂停", "Pause"));
  watching = setInterval(() => {
    clock++;
    drawBattle()
  }, D.baseStats ? 1000 / D.ticksPerSecond : 400);
}
$("fight").onclick = () => {
  pause();
  inBattle = true;
  render()
};
$("plan").onclick = () => {
  exitBattle();
  render()
};
$("watch").onclick = watch;
$("frame").oninput = e => {
  stopBattle();
  clock = +e.target.value;
  drawBattle()
};

function units(id, values, slots, highlight = -1) {
  const box = $(id);
  box.replaceChildren();
  box.style.setProperty("--slots", slots);
  for (let i = 0; i < slots; i++) {
    const piece = values[i];
    if (piece == null) {
      add(box, "div", undefined, "unit blank");
      continue
    }
    const [k, stars] = piece;
    const tile = add(box, "div", undefined, "unit c" + D.cost[k] + (highlight === i ? " hot" : ""));
    const row = add(tile, "div", undefined, "row"),
      cost = add(row, "span", undefined, "cost");
    draw(vector(cost, "0 0 14 14", 12), "circle", {
      cx: 7,
      cy: 7,
      r: 5,
      stroke: "currentColor",
      "stroke-width": 2,
      fill: "none"
    });
    cost.append(String(D.cost[k]));
    const starsEl = add(row, "span", undefined, "stars");
    if (stars) starsEl.setAttribute("aria-label", stars + tr(" 星", " stars"));
    for (let s = 0; s < stars; s++) {
      draw(vector(starsEl, "0 0 20 20", 11), "path", {
        d: "M10 0 L13 6.2 20 7.6 15 12.4 16 19 10 16 4 19 5 12.4 0 7.6 7 6.2Z",
        fill: "currentColor"
      });
    }
    const identity = add(tile, "span", undefined, "identity");
    portrait(identity, k, id === "shop");
    add(identity, "b", unit(k));
    const tags = D.groups.flatMap((g, j) => g.includes(k) ? [group(j)] : []).join(" · ");
    tile.title = unit(k) + "  #" + k + "  " + tags;
    if (piece[3]?.length) {
      gear(tile, piece[3]);
      tile.title = describePiece(piece)
    }
    if (id === "shop") add(tile, "span", tags || "—", "role");
  }
}

function roster(round) {
  const list = $("roster");
  list.replaceChildren();
  round.steps.forEach((steps, i) => {
    const b = add(list, "button", undefined, "seat" + (steps.length ? "" : " outside"));
    b.setAttribute("aria-pressed", i === seat);
    b.onclick = () => {
      choose(i);
      $("roster").children[i].focus({
        preventScroll: true
      })
    };
    add(b, "span", player(i));
    const bar = add(b, "span", undefined, "bar");
    const hp = steps[0]?.hp ?? 0;
    add(bar, "span").style.width = hp + "%";
    add(b, "em", hp || "#" + D.result.placements[i]);
    if (!hp) b.title = tr("查看淘汰回合", "Jump to elimination");
  });
  const out = $("fights");
  out.replaceChildren();
  if (round.order) {
    put("fightLabel",tr("选取顺序", "Pick order"));
    round.order.forEach((id,n) => {
      const s = round.steps[id][0];
      const row = add(out, "div", undefined, "out" + (id === seat ? " focus" : ""));
      add(row,"b",String(n+1));
      add(row,"span",player(id));
      add(row,"span",offerName(s.phase.offers[D.actions[s.action][1]]));
    });
    return;
  }
  put("fightLabel",tr("回合结果","Round results"));
  if (!round.fights) add(out, "p", tr("野怪回合，无玩家战斗", "Neutral round, no PvP"), "meta");
  for (const [a, b, ghost, damage, detail] of round.fights ?? []) {
    const row = add(out, "div", undefined, "out" + (a === seat || (b === seat && !ghost) ? " focus" : ""));
    const ghostLost = ghost && damage > 0;
    const rival = player(b) + (ghost ? tr(" 镜像", " ghost") : "");
    if (b === -1) {
      const result = round.settlement.find(s => s.seat === a);
      add(row, "b", player(a));
      add(row, "span", damage > 0 ? tr("胜", "Won") : damage < 0 ? tr("负", "Lost") : tr("平","Draw"));
      add(row,"span",result.lost ? "−" + result.lost : "—",result.lost ? "bad" : "good");
      continue;
    }
    if (damage === 0) {
      add(row, "b", tr("平局", "Draw"));
      add(row, "span", player(a) + " / " + rival);
      add(row, "span", "−" + detail[4] + (ghost ? "" : " × 2"), "bad");
      continue;
    }
    add(row, "b", (damage > 0 ? player(a) : rival) + tr(" 胜", " won"), "good");
    add(row, "span", damage > 0 ? rival : player(a));
    add(row, "span", ghostLost ? "—" : "−" + Math.abs(damage), "bad");
    row.title = ghostLost ? tr("镜像不扣血", "No HP loss for a ghost") : tr("扣除生命值的玩家为 ", "HP lost by ") +
      player(damage > 0 ? b : a);
  }
}

function render() {
  const round = R[pos],
    list = round.steps[seat],
    obs = list[step];
  const [kind, i, j] = D.actions[obs.action];
  if (D.fullMatch) showMatch(round,obs,kind,i);
  for (const id of ["decisions", "back", "play", "forward"]) $(id).hidden = inBattle;
  timeline();
  put("trend", player(seat) + tr("  ·  回合初生命值", "  ·  Opening HP") + "   " + obs.hp + " / 100");
  const strip = $("stats");
  strip.replaceChildren();
  add(strip, "h2", player(seat));
  const streak = obs.streak ? Math.abs(obs.streak) + (obs.streak > 0 ? tr(" 连胜", " W") : tr(" 连败", " L")) :
    "—";
  for (const [label, value] of [
      [tr("生命", "HP"), obs.hp],
      [tr("金币", "Gold"), obs.gold],
      [tr("等级", "Level"), obs.level],
      [tr("经验", "XP"), D.xp[obs.level] ? obs.xp + " / " + D.xp[obs.level] : tr("满级", "MAX")],
      [tr("战绩", "Streak"), streak],
      [tr("最终", "Final"), "#" + D.result.placements[seat]]
    ]) {
    const el = add(strip, "span", undefined, "stat");
    add(el, "small", label);
    add(el, "strong", value);
  }
  put("actionLabel", round.label + tr("  操作记录", "  Decisions"));
  put("phase", kind === "draft" ? tr("选秀 · 选取前", "Draft · Before pick") : tr("准备阶段 · 操作前", "Planning · Before action"));
  $("actions").replaceChildren();
  list.forEach((s, n) => {
    const b = add($("actions"), "button", undefined, "act");
    add(b, "i", String(n + 1).padStart(2, "0"));
    b.append(describe(s));
    b.setAttribute("aria-current", n === step);
    b.onclick = () => {
      seek(pos, n);
      $("actions").children[n].focus({
        preventScroll: true
      })
    };
  });
  const selected = $("actions").children[step];
  const rail = $("actions");
  if (!inBattle && (selected.offsetLeft < rail.scrollLeft || selected.offsetLeft + selected.offsetWidth > rail
      .scrollLeft + rail.clientWidth))
    rail.scrollLeft = selected.offsetLeft - 16;
  const after = list[step + 1];
  const delta = after && obs.gold !== after.gold ? obs.gold + " → " + after.gold : obs.gold;
  let detail = describe(obs);
  if (after && kind === "buy") {
    const key = obs.shop[i];
    const count = (snap, star) => [...snap.board, ...snap.bench].filter(([k, n]) => key === k && star === n)
      .length;
    const upgrade = [4, 3, 2].find(n => count(after, n) > count(obs, n));
    if (upgrade) detail += tr(" · 合成 " + upgrade + " 星", " · Upgraded to " + upgrade + " stars");
  }
  if (kind === "equip" && after) {
    const crafted = after.board[j][3].find((k, n) => k >= 4 && obs.board[j][3][n] < 4);
    if (crafted !== undefined) detail += tr(" · 合成 ", " · Combined into ") + itemName(crafted);
  }
  put("actionInfo", detail + "   ·   " + tr("金币 ", "Gold ") + delta + "   ·   " + obs.choices + tr(" 个可选动作",
    " legal actions"));
  put("boardNote", D.tactical ? tr("第 1 排靠近对手", "Row 1 faces the opponent") : tr("无站位数据",
    "Roster order only"));
  put("boardLabel", tr("上场阵容", "Lineup") + "   " + obs.board.length + " / " + obs.level);
  put("benchLabel", tr("备战席", "Bench") + "   " + obs.bench.length + " / 9");
  put("shopLabel", tr("商店", "Shop"));
  put("lock", obs.locked ? tr("已锁定", "Locked") : tr("未锁定", "Unlocked"));
  put("unlocked", tr("已解锁 ", "Unlocked ") + obs.unlocked.length + (obs.pending.length ? tr(" · 待出现 ",
    " · Pending ") + obs.pending.map(unit).join(", ") : ""));
  $("unlocked").title = obs.unlocked.map(unit).join(", ");
  mode(obs, kind, i, j);
  const picking = kind === "draft" && !inBattle;
  $("planning").hidden = picking || inBattle;
  for (const el of [$("board"), $("inspector"), $("boardLabel").parentElement])
    el.hidden = picking;
  units("bench", obs.bench, 9, ["field", "swap", "sell_bench"].includes(kind) ? i : -1);
  units("shop", obs.shop.map(k => k === null ? null : [k, 0]), 5, kind === "buy" ? i : -1);
  const owned = new Set(obs.board.map(([key]) => key));
  const counts = D.groups.map((g, n) => [n, g.filter(k => owned.has(k)).length]).sort((a, b) => b[1] - a[
    1]);
  $("tags").replaceChildren();
  for (const [n, count] of counts) {
    if (!count) continue;
    const t = add($("tags"), "span", undefined, count === 1 ? "single" : "");
    add(t, "b", count);
    t.append(group(n));
    t.title = D.groups[n].filter(k => owned.has(k)).map(unit).join(", ");
  }
  roster(round);
}

let running = false, advanceTimer = null;
const winner = D.result.placements.indexOf(1);
function showOdds(row) {
  $("matchOdds").hidden = !row;
  if (!row) return;
  const percent = rate => (rate * 100).toFixed(1) + "%";
  const pct = [row.win_rate, row.draw_rate, row.loss_rate];
  document.querySelectorAll("#matchOdds i").forEach((bar, i) => {
    bar.style.width = (pct[i] * 100) + "%";
  });
  put("oddsFor", tr("开战阵容 vs ", "At deployment vs ") + player(row.opponent) +
      (row.ghost ? tr(" 的镜像", " (ghost)") : ""));
  put("oddsWin", tr("胜 ", "Win ") + percent(row.win_rate));
  put("oddsDraw", tr("平 ", "Draw ") + percent(row.draw_rate));
  put("oddsLoss", tr("负 ", "Loss ") + percent(row.loss_rate));
  put("oddsCost", tr("预计掉血 ", "Expected HP loss ") + row.expected_hp_loss.toFixed(2));
  put("oddsNote", row.seeds + tr(" 次模拟 · 按本回合最终站位", " simulations · Final positions"));
}

function showSeason(obs) {
  const s = obs.season, box = $("season");
  box.hidden = !s;
  if (!s) return;
  const tiles = obs.instruments.map(coordinate);
  const sale = s.offer !== null ? tr("乐器报价 ", "Instrument offer ") + s.offer + tr(" 金币"," gold") : "";
  const field = tiles.length ? tr("海之歌 ", "Beach Pop ") + tiles.join(" / ") : "";
  put("seasonTitle", [tr("赛季实验 · 决策前进度","Season trial · Before action"), sale, field].filter(Boolean).join("　"));
  const data = $("seasonData");
  data.replaceChildren();
  add(data,"p",tr("本局合奏成员　","Collab members · ") + s.collab.map(unit).join(" · ") + " · " + unit(93));
  const bars = add(data,"div");
  const stats = [
    [tr("沉醉秒数","Captivated seconds"),s.captivated_ticks/D.ticksPerSecond,275],
    [tr("珠光贵气","Bling earned"),s.bling,320],
    [tr("应援","Cheers"),s.cheers,250],
    [tr("灵感 · 需 10 级","Inspiration · Lv 10"),s.inspirations,20],
    [tr("乐团成员","Band members"),s.band.length,5],
    [unit(43) + tr(" 伤害"," damage"),s.damage43,60000]
  ];
  for (const [name,n,limit] of stats) {
    const label = add(bars,"label",name + "　" + n.toLocaleString() + " / " + limit.toLocaleString());
    const meter = add(label,"progress");
    meter.max = limit;
    meter.value = Math.min(limit,n);
  }
  if (s.band.length) add(data,"p",tr("已购乐器费用　","Purchased tiers · ")+s.band.join(" · "));
}

function showMatch(round, obs, kind, index) {
  showSeason(obs);
  showOdds(round.odds?.[seat]);
  $("matchBar").hidden = false;
  if (D.reference) showReference();
  const end = round.settlement.find(row => row.seat === seat);
  put("roundKind",round.label + " · " + roundName(round));
  put("balance",player(seat) + "   " + obs.hp + " → " + end.hp + tr(" 生命", " HP") +
    "   ·   " + tr("结算后 ", "After round ") + end.gold + tr(" 金币", " gold") +
    (end.rank ? "   ·   #" + end.rank : ""));
  $("pace").setAttribute("aria-label",tr("全局播放速度","Match speed"));
  const active = kind === "upgrade" ? [...obs.phase.perks,obs.phase.upgrades[index]] : obs.phase.perks;
  const row = $("perks");
  row.hidden = !active.length || kind === "draft";
  row.replaceChildren();
  for (const k of active) add(row,"span",tr(...perks[k]));
  const el = $("choices");
  el.replaceChildren();
  el.hidden = kind !== "upgrade" && kind !== "draft";
  if (!el.hidden) {
    const draft = kind === "draft";
    const labels = draft ? obs.phase.offers.map(offerName) : obs.phase.upgrades.map(k=>tr(...perks[k]));
    add(el,"h2",draft ? tr("选秀 · 第 ","Draft · Pick ") + (round.order.indexOf(seat)+1) :
      tr("本轮强化","Upgrade selection"));
    const grid = add(el,"div");
    labels.forEach((label,n) => add(grid,"span",(n === index ? "✓  " : "") + label,n===index ? "picked" : ""));
  }
  updateMatchButton();
  put("results", $("standings").hidden ? tr("最终排名", "Standings") : tr("收起排名", "Hide standings"));
}

function updateMatchButton() {
  put("runMatch", running ? tr("暂停全局","Pause match") : tr("播放全局","Play match"));
  $("runMatch").setAttribute("aria-pressed",running);
}

function videoLink(link, second) {
  second = Math.floor(second);
  link.href = "https://www.youtube.com/watch?v=" + D.reference.video_id + "&t=" + second + "s";
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  link.textContent = String(Math.floor(second/60)).padStart(2,"0")+":"+String(second%60).padStart(2,"0")+" ↗";
}

function showAccuracy(data) {
  const el=$("accuracy"), audit=data.settlement;
  el.hidden=!audit;
  el.replaceChildren();
  if (!audit) return;
  const metrics=[
    [tr("录像存活数 → 扣血","Damage from recorded survivors"),audit.exact,audit.checked],
    [tr("独立模拟 → 扣血","Damage in independent run"),data.pvp_hp_drop_exact,data.pvp_overlap]
  ];
  for (const [label,k,n] of metrics) {
    const box=add(el,"div");
    add(box,"span",label);
    add(box,"strong",k+" / "+n);
    const bar=add(box,"progress");
    bar.max=n||1;
    bar.value=k;
    bar.setAttribute("aria-label",label);
  }
  let note=tr("逐轮核对玩家对战扣血。左侧已知战斗结果，右侧由模拟器自行战斗。缺失值不计分。",
    "Exact HP losses in PvP. The first check uses recorded outcomes. The second simulates the fights. Missing values are excluded.");
  if (data.pvp_positive_losses) note+=tr(" 录像实际掉血时，独立模拟命中 "," When the recording shows a loss, the independent run matches ")+
    data.pvp_positive_exact+"/"+data.pvp_positive_losses+tr("。"," rounds.");
  if (audit.initial_exact!==audit.exact) note+=tr(" 首次标注命中 "," First-pass matches ")+audit.initial_exact+"/"+audit.checked+tr("，复核帧后修正。"," before frame review.");
  if (audit.alternative_exact!==audit.exact) note+=tr(" 若剔除疑似召唤物，命中 "," Excluding suspected summons gives ")+
    audit.alternative_exact+"/"+audit.checked+tr("。此假设未计入主结果。"," under a separate hypothesis.");
  add(el,"p",note);
}

function showReference() {
  $("reference").hidden = false;
  const q = D.reference, row = q.rounds[pos];
  put("referenceName",tr("录像虚线 · ","Recording · ")+q.patch+" · "+q.context);
  put("recorded", row ? [
    row.round, row.hp+" HP", row.level ? "Lv."+row.level : "",
    row.need ? row.xp+"/"+row.need+" XP" : "",
    row.gold != null ? row.gold+tr(" 金币"," gold") : ""
  ].filter(Boolean).join("  ·  ") : tr("该玩家已结束对局","Recorded player finished"));
  videoLink($("videoLink"),row?.second ?? q.finish);
  const expanded = !$("comparison").hidden;
  $("compare").setAttribute("aria-expanded",expanded);
  put("compare", expanded ? tr("收起对照","Hide comparison") :
    tr("逐轮对照","Compare rounds")+" ("+q.rounds.length+")");
  if (!expanded) return;
  const data = D.comparison;
  showAccuracy(data);
  put("comparisonNote",tr("顺序为录像 / 模拟玩家 1。录像为指定时刻，模拟取准备结束前。两局的商店与决策独立。生命平均绝对差 ",
    "Recording / simulated P1. Video samples versus final planning steps from an independent run. Mean absolute HP gap ") +
    data.hp_mae + " · " + tr("观测重合 ","Overlap ") + data.overlap + "/" + data.observations +
    (data.pvp_overlap ? " · " + data.pvp_overlap + tr(" 场玩家战斗净掉血 ", " PvP rounds, net HP lost ") +
      data.pvp_observed_hp_drop + " / " + data.pvp_simulated_hp_drop + tr("，每轮平均绝对差 ", ", mean absolute gap ") +
      data.pvp_hp_drop_mae : "") +
    " · " + tr("最终排名 ","Ranks ") + "#" + data.observed_rank + " / #" + data.simulated_rank + "  ");
  videoLink(add($("comparisonNote"),"a"),q.finish);
  const head=$("columnHeads"), body=$("observations");
  head.replaceChildren();
  body.replaceChildren();
  const heading=add(head,"tr");
  const checks=new Map((data.settlement?.rounds??[]).map(r=>[r.round,r]));
  const titles=[tr("回合","Round"),tr("录像","Video"),"HP",tr("等级","Level"),
      tr("金币","Gold"),tr("下一次 HP","Next HP")];
  if (checks.size) titles.push(tr("终局帧","Fight end"),tr("敌方存活","Foes left"),
    tr("实扣 / 结算 / 独立","HP lost · video / rule / sim"));
  for (const text of titles) add(heading,"th",text);
  data.points.forEach(({observed:o,simulated:s,next_hp},i)=>{
    const line=add(body,"tr");
    if (i===pos) line.classList.add("current");
    const b=add(add(line,"td"),"button",o.round);
    b.disabled=!s;
    b.onclick=()=>{seat=0;seek(i,-1)};
    videoLink(add(add(line,"td"),"a"),o.second);
    for(const [left,right] of [[o.hp,s?.hp],[o.level,s?.level],[o.gold,s?.gold],[next_hp,s?.next_hp]]) {
      const cell=add(line,"td");
      add(cell,"b",left??"—");
      cell.append(" / "+(right??"—"));
    }
    if (!checks.size) return;
    const check=checks.get(o.round);
    if (!check) {
      add(line,"td","—").colSpan=3;
      return;
    }
    const jump=add(line,"td");
    videoLink(add(jump,"a"),o.fight.time);
    if (o.fight.possible_summons) add(jump,"span",tr(" · 疑似召唤物"," · Possible summon"));
    add(line,"td",check.survivors+" / "+(s?.survivors??"—"));
    const delta=add(line,"td");
    const gap=check.observed_loss != null && check.observed_loss!==check.loss;
    add(delta,"b",check.observed_loss??"—");
    add(delta,"span"," / "+check.loss,gap?"bad":"");
    delta.append(" / "+(s?s.hp-s.next_hp:"—"));
  });
}
$("compare").onclick=()=>{
  $("comparison").hidden=!$("comparison").hidden;
  showReference();
};

function standings(open) {
  const panel = $("standings");
  panel.hidden = !open;
  put("results", open ? tr("收起排名", "Hide standings") : tr("最终排名", "Standings"));
  panel.replaceChildren();
  if (!open) return;
  D.result.placements.forEach((_, i) => {
    const id = D.result.placements.indexOf(i+1);
    const final = R[last[id]];
    const row = final.settlement.find(s=>s.seat===id);
    const b = add(panel,"button");
    add(b,"strong","#"+(i+1)+"  "+player(id));
    add(b,"span",final.label+" · "+row.hp+" HP");
    b.onclick = () => {
      seat = id;
      seek(last[id], -1);
      if (currentFight()) $("fight").click();
    };
  });
}

function stopMatch() {
  if (!running) return;
  running = false;
  clearTimeout(advanceTimer);
  updateMatchButton();
}

function atEnd() {
  return pos === R.length-1 && inBattle && clock === currentFight()[4][0];
}

function scheduleMatch() {
  const wait = inBattle ? clock === currentFight()[4][0] ? 1300 : 1000/D.ticksPerSecond :
    R[pos].kind === "draft" ? 2500 : 950;
  advanceTimer = setTimeout(nextMoment, Math.max(32,wait / parseInt($("pace").value,10)));
}

function nextMoment() {
  if (!running) return;
  if (atEnd()) {
    stopMatch();
    standings(true);
    return;
  }
  if (inBattle && clock < currentFight()[4][0]) {
    clock++;
    drawBattle();
  } else if (!inBattle && step+1 < R[pos].steps[seat].length) {
    step++;
    render();
  } else if (!inBattle && currentFight()) {
    inBattle = true;
    render();
  } else {
    if (pos === last[seat]) seat = winner;
    seek(pos+1);
  }
  scheduleMatch();
}

$("runMatch").onclick = () => {
  if (running) return stopMatch();
  pause();
  stopBattle();
  standings(false);
  if (atEnd()) seek(0);
  running = true;
  updateMatchButton();
  scheduleMatch();
};
$("results").onclick = () => standings($("standings").hidden);
document.addEventListener("click", e => {
  if (!e.target.closest("#runMatch,#pace,.battle .hex")) stopMatch();
},true);
document.addEventListener("input",e=>{if(e.target.id!=="pace") stopMatch()},true);

function setup() {
  document.documentElement.lang = lang === "zh" ? "zh-Hans" : "en";
  put("plan", tr("准备", "Planning"));
  put("fight", tr("战斗", "Battle"));
  $("frame").setAttribute("aria-label", tr("战斗进度", "Battle tick"));
  stopBattle();
  document.title = "TFT " + (D.patch || "S19") + tr(" · 对局复盘", " · Match replay");
  put("title", document.title);
  put("summary", tr("种子 ", "Seed ") + D.seed + "  ·  " + R.length + tr(" 回合", " rounds") + "  ·  " + D
    .result.decisions + tr(" 次决策", " decisions"));
  $("lang").hidden = !(D.languages.en && D.languages.zh);
  put("lang", tr("English", "中文"));
  if (D.fullMatch) {
    if (!$("standings").hidden) standings(true);
    R.forEach((r,i)=>$("round").options[i].textContent=r.label+" · "+roundName(r));
  }
  put("rosterLabel", tr("选手视角", "Player view"));
  put("hpLabel", tr("回合初生命值", "Opening HP"));
  put("fightLabel", tr("回合结果", "Round results"));
  put("proxy", D.tactical ? tr("模拟战斗", "Simulation") : tr("简化评分", "Proxy score"));

  put("note", tr("模拟对局 · 羁绊数字为场上不同棋子数，战斗采用简化评分。",
    "Synthetic match · Counts show distinct units per group. Combat uses a proxy."));
  if (D.tactical) put("note", tr("战斗和装备使用实验参数。羁绊按不同棋子计数。",
    "Experimental combat and items. Counts show distinct units per group."));
  put("keys", tr("方向键逐步查看 · 空格播放或暂停", "Arrow keys step · Space plays or pauses"));
  $("round").setAttribute("aria-label", tr("选择回合", "Select round"));
  $("scrub").setAttribute("aria-label", tr("回合时间轴", "Round timeline"));
  for (const [id, cn, en] of [
      ["prev", "上一回合", "Previous round"],
      ["back", "上一步", "Previous action"],
      ["forward", "下一步", "Next action"],
      ["next", "下一回合", "Next round"]
    ]) control(id, id, tr(cn, en));
  pause();
  render();
}
R.forEach((r, i) => {
  add($("round"), "option", r.label).value = i;
  const end = i === R.length - 1;
  if ((r.label.endsWith("-1") && (R.length - 1 - i > 2 || i === 0)) || end) {
    add($("ticks"), "span", r.label).style.left = 100 * i / (R.length - 1) + "%";
  }
});
$("prev").onclick = () => seek(pos - 1);
$("next").onclick = () => seek(pos + 1);
$("back").onclick = () => move(-1);
$("forward").onclick = () => move(1);
$("play").onclick = toggle;
$("round").onchange = e => seek(+e.target.value);
$("scrub").oninput = e => seek(+e.target.value);
$("chart").onclick = e => {
  if (e.target === $("scrub")) return;
  const box = $("chart").getBoundingClientRect();
  seek(Math.round((e.clientX - box.left) / box.width * (R.length - 1)));
};
$("lang").onclick = () => {
  lang = lang === "zh" ? "en" : "zh";
  setup()
};
document.addEventListener("keydown", e => {
  if (e.target.matches("input,select") || e.ctrlKey || e.altKey || e.metaKey) return;
  if (running && e.code === "Space" && !e.target.closest("button")) {
    e.preventDefault();
    return stopMatch();
  }
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") stopMatch();
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
    e.preventDefault();
    const direction = e.key === "ArrowRight" ? 1 : -1;
    if (inBattle) {
      stopBattle();
      clock = Math.min(currentFight()[4][0], Math.max(0, clock + direction));
      drawBattle();
    } else move(direction);
  } else if (e.code === "Space" && !e.target.closest("button")) {
    e.preventDefault();
    if (inBattle) watch();
    else toggle();
  }
});
window.addEventListener("resize", timeline);
setup();
if (D.reference && location.hash === "#comparison" && $("comparison").hidden) $("compare").click();
if (D.baseStats && currentFight() && location.hash !== "#plan") $("fight").click();
