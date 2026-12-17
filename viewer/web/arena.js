// Project the same odd-row stagger as src/grid.rs in both orientations.
// One board coordinate unit is 1/100 of the distance to a neighbor.
function center(cell) {
  const row = Math.floor(cell / 7);
  return [75 + (cell % 7) * 100 + (row % 2) * 50, 77 + row * 86.6];
}
function place(node, cell) {
  const [x, y] = center(cell);
  node.style.left = x / 8 + "%";
  node.style.top = y / 7.6 + "%";
}
function mapTiles() {
  const svg = $("map");
  if (svg.childElementCount) return;
  for (let n = 0; n < 56; n++) {
    const [x, y] = center(n);
    const path = "M" + x + " " + y + "m0 -55 47.6 27.5v55l-47.6 27.5 -47.6 -27.5v-55Z";
    draw(svg, "path", {d: path, class: n < 28 ? "far" : "near"});
    draw(svg, "path", {d: "M" + (x - 2) + " " + y + "h4", class: "centerDot"});
  }
  for (let row = 0; row < 8; row++) {
    const y = center(row * 7)[1];
    const left = row % 2 === 1;
    draw(svg, "text", {x: left ? 52 : 748, y: y + 6, class: "axis"});
    svg.lastElementChild.textContent = row + 1;
  }
  for (let c = 0; c < 7; c++) {
    draw(svg, "text", {x: 100 + 100 * c, y: 755, class: "axis"});
    svg.lastElementChild.textContent = "ABCDEFG"[c];
  }
  draw(svg, "path", {d: "M5 380H56 M744 380H795", class: "equator"});
}

// Keep the arrowhead outside the target portrait even at melee range.
function arrow(from, to, main) {
  const [x, y] = center(from), [x2, y2] = center(to);
  const len = Math.hypot(x2 - x, y2 - y);
  if (len < 1) return;
  const vx = (x2 - x) / len, vy = (y2 - y) / len;
  const point = (d, orth = 0) => [x + vx*d - vy*orth, y + vy*d + vx*orth].join(" ");
  const end = len - 40, width = main ? 8.2 : 5.5;
  const type = main ? "primary" : "aux";
  const line = "M" + point(39) + "L" + point(end - width);
  const tip = "M" + point(end) + "L" + point(end - 1.7*width, width) +
    "L" + point(end - 1.7*width, -width) + "Z";
  draw($("aim"), "path", {d: line, class: type + " under"});
  draw($("aim"), "path", {d: line, class: type + " line"});
  draw($("aim"), "path", {d: tip, class: type + " pointer"});
}

function stars(parent, count) {
  if (!count) return;
  const band = add(parent, "span", undefined, "rating");
  band.setAttribute("aria-label", count + tr(" 星", " stars"));
  for (let n = 0; n < count; n++) {
    draw(vector(band, "0 0 20 20", 12), "path", {
      d: "M10 0 13 6 20 8 15 12 16 19 10 16 4 19 5 12 0 8 7 6Z", fill: "currentColor"
    });
  }
}

function face(parent, u) {
  const wrap = add(parent, "span", undefined, "face");
  const source = localArt.icon[u.key] || D.portraits?.icon?.[u.key];
  if (source) {
    const img = add(wrap, "img");
    img.alt = "";
    img.draggable = false;
    img.src = source;
    img.onerror = () => { wrap.textContent = u.name.slice(0, 2); };
  } else {
    wrap.textContent = u.name.slice(0, 2);
  }
  return wrap;
}

function tracks(parent) {
  const bars = add(parent, "span", undefined, "tracks");
  const life = add(bars, "span", undefined, "life");
  const hp = add(life, "i");
  const guard = add(life, "i", undefined, "guard");
  const mp = add(add(bars, "span", undefined, "energy"), "i");
  return (row, max) => {
    const total = Math.max(max, row[1] + row[4]);
    hp.style.width = ratio(row[1], total);
    guard.style.width = ratio(row[4], total);
    mp.style.width = ratio(row[3], row[8]);
  };
}

function actorTitle(u) {
  const row = battle.at(clock)[u.i];
  const hp = row[1] + "/" + battle.maximum(clock, u.i) + " HP";
  const mana = row[8] > 0 ? row[3] + "/" + row[8] + " MP" : "";
  const other = battle.actors[row[5]];
  const shield = row[4] ? tr("护盾 ", "Shield ") + row[4] : "";
  return [u.name, battle.sides[u.team].name, coordinate(battle.cell(row[0])), hp, shield, mana,
    other ? tr("目标 ", "Target ") + other.name : "", ...u.kit.map(k => k.name)].filter(Boolean).join(" · ");
}

function arenaTip(u, node) {
  const tip = $("arenaTip");
  if (node.hidden || !node.isConnected) return;
  tip.hidden = false;
  tip.textContent = actorTitle(u);
  const box = node.getBoundingClientRect(), area = tip.parentElement.getBoundingClientRect();
  const left = box.left + box.width/2 - area.left - tip.offsetWidth/2;
  const top = box.top - area.top - tip.offsetHeight - 12;
  tip.style.left = Math.max(6, Math.min(left, area.width - tip.offsetWidth - 6)) + "px";
  tip.style.top = (top > 6 ? top : box.bottom - area.top + 12) + "px";
}

function makePawn(u) {
  const el = add($("actors"), "button", undefined, "pawn " + (u.own ? "own" : "rival"));
  el.dataset.actor = u.i;
  el.onclick = () => { $("arenaTip").hidden = true; selectActor(u.i); };
  el.onpointerenter = e => { if (e.pointerType === "mouse") arenaTip(u, el); };
  el.onpointerleave = el.onblur = () => { $("arenaTip").hidden = true; };
  el.onfocus = () => { if (el.matches(":focus-visible")) arenaTip(u, el); };
  face(el, u);
  if (u.stars > 1) stars(el, u.stars);
  if (u.kit.length) {
    const items = add(el, "span", undefined, "dots");
    for (const item of u.kit) {
      const pip = add(items, "i");
      if (item.bonus) pip.classList.add("provisional");
    }
  }
  const updateBars = tracks(el);
  return (row, max, isTarget) => {
    el.hidden = row[1] <= 0 || u.born > clock;
    if (el.hidden) return;
    const selected = tracked === u.i;
    el.setAttribute("aria-pressed", selected);
    el.setAttribute("aria-label", actorTitle(u));
    el.classList.toggle("target", isTarget);
    el.classList.toggle("casting", battle.casts[clock].has(u.i));
    el.classList.toggle("attacking", battle.launches[clock].has(u.i));
    place(el, battle.cell(row[0]));
    updateBars(row, max);
  };
}

function makeSquad(team) {
  const units = battle.all.filter(u => u.team === team);
  const side = battle.sides[team];
  const group = add($("squads"), "section", undefined, side.own ? "own" : "rival");
  const header = add(group, "div", undefined, "squadHead");
  const name = add(header, "h2", side.name);
  const live = add(header, "span");
  const mp = add(header, "span", tr("法力", "Mana"));
  mp.title = tr("当前法力 / 上限", "Mana / cost");
  const roster = add(group, "div", undefined, "squadList");
  const updates = units.map(u => {
    const btn = add(roster, "button", undefined, "squadRow");
    btn.dataset.actor = u.i;
    btn.onclick = () => selectActor(u.i);
    face(btn, u);
    const data = add(btn, "span", undefined, "rowStats");
    const title = add(data, "span", undefined, "rowTitle");
    add(title, "span", u.name);
    const mana = add(title, "span", undefined, "rowMp");
    const current = add(mana, "b"), cap = add(mana, "small");
    const updateBars = tracks(data);
    return rows => {
      btn.hidden = clock < u.born && tracked !== u.i;
      const row = rows[u.i];
      const dead = row[1] <= 0;
      current.textContent = dead ? tr("离场", "Out") : row[8] > 0 ? row[3] : "—";
      cap.textContent = !dead && row[8] > 0 ? " / " + row[8] : "";
      btn.title = actorTitle(u);
      btn.classList.toggle("down", dead);
      btn.classList.toggle("target", battle.at(clock)[tracked]?.[5] === u.i);
      btn.setAttribute("aria-pressed", tracked === u.i);
      updateBars(row, battle.maximum(clock, u.i));
    };
  });
  return rows => {
    const present = units.filter(u => clock >= u.born);
    live.textContent = present.filter(u => rows[u.i][1] > 0).length + " / " + present.length;
    name.title = live.textContent + tr(" 存活", " alive");
    for (const update of updates) update(rows);
  };
}

function drawArena(rows) {
  $("aim").replaceChildren();
  $("impacts").replaceChildren();
  $("arenaTip").hidden = true;
  const primary = rows[tracked];
  for (const u of battle.all) {
    const row = rows[u.i];
    u.updatePawn(row, battle.maximum(clock, u.i), u.i === primary?.[5]);
    const enemy = rows[row[5]];
    if (showTargets && u.i !== tracked && row[1] > 0 && enemy?.[1] > 0) {
      arrow(battle.cell(row[0]), battle.cell(enemy[0]), false);
    }
  }
  const foe = rows[primary?.[5]];
  if (primary?.[1] > 0 && foe?.[1] > 0) arrow(battle.cell(primary[0]), battle.cell(foe[0]), true);
  for (const update of squadUpdates) update(rows);

  // Aggregate displayed packets per contacted target for this tick only.
  // The packet list always shows each component separately.
  const hits = new Map();
  for (const p of battle.outgoing[clock]) {
    if (p.source !== tracked && p.target !== tracked) continue;
    hits.set(p.target, (hits.get(p.target) || 0) + p.displayed);
  }
  for (const [i, amount] of hits) {
    if (!amount || !rows[i]) continue;
    const tag = add($("impacts"), "span", String(amount), i === tracked ? "incoming" : "outgoing");
    place(tag, battle.cell(rows[i][0]));
  }
  const end = clock === battle.end;
  $("verdict").hidden = !end && clock <= D.overtime;
  if (end) {
    const msg = battle.result > 0 ? tr("胜利", "Victory") : battle.result < 0 ? tr("落败", "Defeat") : tr("平局", "Draw");
    put("verdict", player(seat) + " · " + msg + "   " + formatSeconds(clock));
  } else if (clock > D.overtime) put("verdict", tr("加时", "Overtime"));
}
