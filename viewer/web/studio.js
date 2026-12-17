// Offline replay transport. The playback clock always represents a discrete
// verified frame. A change of tempo only changes the wait between frames.
let battle, squadUpdates = [], showTargets = false, logRows = [];
let castTicks = [], updateVitals, lastLock, lastEvent = -1, selectedMarker = null;
const momentUrl = () => "#round=" + R[pos].label + "&seat=" + (seat + 1) + "&frame=" + clock +
  (tracked >= 0 ? "&actor=" + tracked : "");

function restoreMoment() {
  if (["#plan", "#comparison"].includes(location.hash)) return;
  const hash = new URLSearchParams(location.hash.slice(1));
  const round = hash.has("round") ? R.findIndex(r => r.label === hash.get("round")) : pos;
  const id = hash.has("seat") ? Number(hash.get("seat")) - 1 : seat;
  if (!Number.isInteger(id) || id < 0 || id >= 8 || !R[round] || !availableFight(R[round], id)) {
    if (currentFight()) openFight(pos, seat);
    return;
  }
  openFight(round, id);
  if (hash.has("frame")) go(Number(hash.get("frame")));
  const actor = Number(hash.get("actor"));
  if (hash.has("actor") && Number.isInteger(actor) && battle.actors[actor]?.born <= battle.end) selectActor(actor);
}
const drawings = {
  stepBack: "M5 5v14 M19 5 9 12l10 7Z",
  stepForward: "M19 5v14 M5 5l10 7-10 7Z",
  aim: "M3 12h4m10 0h4M12 3v4m0 10v4 M20 12a8 8 0 1 1-16 0 8 8 0 0 1 16 0 M12 11v2",
  planning: "M3 4h7v7H3z M14 4h7v7h-7z M3 15h7v5H3z M14 15h7v5h-7z",
  keys: "M2 5h20v14H2zM6 9h.3m3.5 0h.3m3.5 0h.3m3.5 0h.3M6 12h.3m3.5 0h.3m3.5 0h.3m3.5 0h.3M8 15.5h8",
  close: "M6 6l12 12M18 6 6 18",
  replay: "M4 11a8 8 0 1 1 2 7M4 4v7h7",
  cast: "M12 2l2.8 7.2L22 12l-7.2 2.8L12 22l-2.8-7.2L2 12l7.2-2.8Z",
  attack: "M3 21l5-5m-3-4 7 7m-5-5L17 4l4-1-1 4-10 10",
  hit: "M4 4l16 16m-1-16L5 18m8-15-1 4M3 12l4-1m14 2-4-1m-5 9 1-4",
  taken: "M12 3 4 6v5q0 6 8 10 8-4 8-10V6Z",
  effect: "M14 2 4 14h7l-1 8L20 9h-7Z",
  out: "M5 5l14 14 M19 5 5 19",
  move: "M3 12h18m-7-7 7 7-7 7",
  spawn: "M4 12h16M12 4v16",
  release: "M5 5l14 14 M12 4a8 8 0 0 1 8 8M4 12a8 8 0 0 0 8 8",
  mana: "M2 12h20",
  ...paths
};

function icon(parent, key, size = 18) {
  const name = key === "lock" ? "aim" : key;
  draw(vector(parent, "0 0 24 24", size), "path", {
    d: drawings[name], fill: name === "play" || name === "cast" ? "currentColor" : "none",
    stroke: "currentColor", "stroke-linejoin": "round", "stroke-linecap": "round",
    "stroke-width": name === "pause" ? 3.8 : 1.9
  });
}
function tool(node, glyph, text, show = false) {
  const button = typeof node === "string" ? $(node) : node;
  button.setAttribute("aria-label", text);
  button.title = text;
  button.replaceChildren();
  if (glyph) icon(button, glyph, button.id === "watch" ? 20 : 17);
  if (show || !glyph) add(button, "span", text);
}
function option(parent, label, value) {
  const opt = add(parent, "option", label);
  opt.value = value;
}
function dismissDetails() {
  $("bindings").hidden = true;
  $("help").setAttribute("aria-expanded", false);
  $("packet").hidden = true;
  $("arenaTip").hidden = true;
}
function tips() {
  const el = $("bindings");
  el.replaceChildren();
  add(el, "h2", tr("回放快捷键", "Replay controls"));
  for (const [key, text] of [
    [tr("空格", "Space"), tr("播放 / 暂停", "Play / pause")],
    ["← / →", tr("逐帧移动 0.25 秒", "Step 0.25 seconds")],
    ["[ / ]", tr("上一次 / 下一次施法", "Previous / next cast")],
    ["T", tr("全部索敌线", "All targets")],
    ["J", tr("输入时间（秒）", "Jump to seconds")],
    ["Home / End", tr("开战 / 结束", "Start / end")],
    ["Esc", tr("收起详情", "Close details")]
  ]) {
    const row = add(el, "p");
    add(row, "kbd", key);
    add(row, "span", text);
  }
  add(el, "small", tr("选中棋子追踪蓝条和索敌。点击伤害记录查看结算明细。", "Select a unit to track its mana and target. Choose a hit for damage details."));
  const link = add(el, "a", tr("打开当前帧的固定链接", "Open a link to this frame"));
  link.id = "momentLink";
  link.target = "_blank";
  link.rel = "noopener";
  add(el, "small", tr("模拟对局 · 种子 ", "Simulation · Seed ") + D.seed + " · " + D.profile);
}

function syncPlayButton() {
  const playing = watching !== null || running;
  const ended = battle && clock >= battle.end;
  const key = playing ? "pause" : ended ? "replay" : "play";
  if ($("watch").dataset.state === key + lang) return;
  $("watch").dataset.state = key + lang;
  tool("watch", key, playing ? tr("暂停", "Pause") : ended ? tr("重播", "Replay") : tr("播放", "Play"));
}
function stopBattle() {
  clearInterval(watching);
  watching = null;
  syncPlayButton();
}
function exitBattle() {
  stopBattle();
  inBattle = false;
  tracked = -1;
  clock = 0;
  battle = null;
  dismissDetails();
}
function go(tick) {
  if (!battle || !Number.isFinite(tick)) return;
  stopMatch();
  stopBattle();
  dismissDetails();
  clock = Math.min(battle.end, Math.max(0, Math.round(tick)));
  drawBattle();
}
function watch() {
  if (running) return stopMatch();
  if (watching !== null) return stopBattle();
  dismissDetails();
  if (clock >= battle.end) clock = 0;
  drawBattle();
  if (!battle.end) return;
  watching = setInterval(() => {
    clock++;
    if (clock >= battle.end) stopBattle();
    drawBattle();
  }, 1000 / (D.ticksPerSecond * Number($("rate").value)));
  syncPlayButton();
}
function openFight(round, playerId) {
  stopMatch();
  pause();
  const keep = pos === round && seat === playerId;
  exitBattle();
  seat = playerId;
  pos = round;
  if (!keep) step = R[pos].steps[seat].length - 1;
  inBattle = !!currentFight();
  render();
  window.scrollTo(0, 0);
}
function availableFight(round, id) {
  return round.fights.find(([a, b, ghost]) => a === id || (b === id && !ghost));
}
function fightStep(dir) {
  for (let n = pos + dir; n >= 0 && n < R.length; n += dir) {
    if (availableFight(R[n], seat)) return n;
  }
  return -1;
}
function castStep(dir) {
  const point = dir < 0 ? castTicks.findLast(t => t < clock) : castTicks.find(t => t > clock);
  if (point !== undefined) go(point);
}

function mountFight() {
  const fight = currentFight();
  battle = battleData(fight, seat);
  dismissDetails();
  const select = $("fightRound");
  select.replaceChildren();
  select.setAttribute("aria-label", tr("战斗回合", "Battle round"));
  R.forEach((r, i) => {
    if (availableFight(r, seat)) option(select, tr("回合 ", "Round ") + r.label, i);
  });
  select.value = pos;
  const view = $("fightSeat");
  view.replaceChildren();
  view.setAttribute("aria-label", tr("观战视角", "Player perspective"));
  R[pos].steps.forEach((list, i) => {
    const match = availableFight(R[pos], i);
    if (!match || !list.length) return;
    const [a,b,ghost] = match;
    const rival = a === i ? b : a;
    const enemy = rival === -1 ? player(-1) : "P" + (rival + 1);
    option(view, "P" + (i+1) + "  vs  " + enemy + (ghost ? tr(" 镜像", " ghost") : ""), i);
  });
  view.value = seat;
  tool("earlierFight", "back", tr("上一场战斗", "Previous fight"));
  tool("laterFight", "forward", tr("下一场战斗", "Next fight"));
  $("earlierFight").disabled = fightStep(-1) < 0;
  $("laterFight").disabled = fightStep(1) < 0;
  tool("planningView", "planning", tr("整局复盘", "Full match"), true);
  tool("battleLang", null, tr("English", "中文"));
  tool("help", "keys", tr("回放快捷键", "Keyboard shortcuts"));
  tips();
  tool("beforeTick", "stepBack", tr("上一帧", "Previous frame"));
  tool("afterTick", "stepForward", tr("下一帧", "Next frame"));
  tool("prevCast", "prev", tr("上次施法", "Prev cast"), true);
  tool("nextCast", "next", tr("下次施法", "Next cast"), true);
  tool("allTargets", "aim", tr("全部索敌", "All targets"), true);
  $("allTargets").setAttribute("aria-pressed", showTargets);
  $("seconds").title = tr("输入秒数，回车跳到最近一帧", "Type seconds and press Enter to seek to the nearest frame");
  $("seconds").setAttribute("aria-label", $("seconds").title);
  $("rate").setAttribute("aria-label", tr("倍速", "Playback speed"));
  $("hoverTime").hidden = true;
  $("frame").max = battle.end;
  put("durationTime", formatSeconds(battle.end));
  put("logLabel", tr("事件记录", "Event log"));
  const filter = $("logFilter"), previous = filter.value;
  filter.replaceChildren();
  filter.setAttribute("aria-label", tr("筛选事件", "Filter events"));
  for (const [value, name] of [
    ["all", tr("全部", "All")], ["cast", tr("施法", "Casts")], ["attack", tr("普攻", "Attacks")],
    ["damage", tr("伤害", "Damage")], ["aim", tr("索敌与移动", "Target & move")],
    ["taken", tr("受击", "Taken")]
  ]) option(filter, name, value);
  filter.value = previous || "all";
  $("laneKey").replaceChildren();
  for (const [key, label] of [["mana", tr("法力", "Mana")], ["attack", tr("出手", "Attack")],
    ["hit", tr("命中", "Hit")], ["cast", tr("施法", "Cast")]]) {
    const span = add($("laneKey"), "span", undefined, key);
    icon(span, key, 14);
    span.append(label);
  }
  mapTiles();
  $("actors").replaceChildren();
  for (const u of battle.all) u.updatePawn = makePawn(u);
  $("squads").replaceChildren();
  squadUpdates = [battle.home, 1 - battle.home].map(makeSquad);
  selectActor(battle.actors[tracked] ? tracked : battle.initial, false);
}

function selectActor(i, refresh = true) {
  dismissDetails();
  tracked = i;
  const u = battle.actors[i];
  const panel = $("selected");
  const gear = $("loadout");
  for (const id of ["selected","vitals","loadout","lockOn","activity"]) $(id).replaceChildren();
  lastLock = null;
  castTicks = u?.casts || [];
  if (u) {
    panel.className = u.own ? "own" : "rival";
    face(panel, u);
    const title = add(panel, "div");
    const line = add(title, "div", undefined, "focusName");
    const name = add(line, "h2", u.name);
    name.title = u.name;
    stars(line, u.stars);
    const details = add(title, "p");
    add(details, "span", battle.sides[u.team].name);
    details.append(" · " + u.role + " · ");
    add(details, "b").id = "loc";
    updateVitals = makeVitals(u);
    if (u.kit.length) {
      for (const item of u.kit) {
        const slot = add(gear, "div");
        badge(slot, "items", item.id, item.name);
        const label = item.name + (item.bonus ? tr(" · 临时", " · Temporary") : "");
        add(slot, "span", label);
        const recipe = D.season && D.itemRecipes[item.id];
        if (recipe) {
          const parts = recipe.map(itemName).join(" + ");
          const pair = add(slot, "small", undefined, "components");
          for (const n of recipe) badge(pair, "items", n, itemName(n));
          pair.title = parts;
          slot.title = label + " · " + parts;
        } else slot.title = label;
      }
    } else add(gear, "span", tr("无装备", "No items equipped"));
  } else {
    add(panel, "h2", tr("场上没有单位", "No units on board"));
    updateVitals = () => {};
  }
  makeLog(u);
  drawCurve(u);
  if (refresh) drawBattle();
}

function makeVitals(u) {
  const box = $("vitals");
  const gauge = (name, css) => {
    const row = add(box, "div", undefined, css);
    const text = add(row, "div");
    add(text, "b", name);
    const shield = add(text, "span", undefined, "shieldNum");
    const nums = add(text, "span");
    const current = add(nums, "b");
    const cap = add(nums, "small");
    const line = add(row, "div", undefined, "scale");
    const fill = add(line, "i"), guard = add(line, "i", undefined, "guard");
    return (value, total, barrier = 0) => {
      const size = Math.max(total, value + barrier);
      current.textContent = total ? digits(value) : "—";
      cap.textContent = total ? " / " + digits(total) : "";
      fill.style.width = ratio(value, size);
      guard.style.width = ratio(barrier, size);
      shield.textContent = barrier ? "+" + barrier + tr(" 护盾", " shield") : "";
    };
  };
  const hp = gauge(tr("生命", "Health"), "vHp");
  const mp = gauge(tr("法力", "Mana"), "vMp");
  const stats = add(box, "div", undefined, "sums");
  const labels = [tr("伤害", "Damage"), tr("护盾吸收", "Blocked"), tr("施法", "Casts")];
  const counters = labels.map(label => {
    const cell = add(stats, "span");
    add(cell, "small", label);
    return add(cell, "b");
  });
  return row => {
    put("loc", clock < u.born ? tr("待登场", "Pending") : row[1] > 0 ? coordinate(battle.cell(row[0])) : kindLabel("out"));
    hp(row[1], battle.maximum(clock, u.i), row[4]);
    mp(row[3], row[8]);
    const values = [row[2], row[7], u.casts.filter(t => t <= clock).length];
    counters.forEach((el, i) => { el.textContent = digits(values[i]); });
  };
}

function updateLock(rows) {
  const target = rows[tracked]?.[5] ?? -1;
  const other = battle.actors[target];
  const btn = $("lockOn");
  if (lastLock !== target) {
    lastLock = target;
    btn.replaceChildren();
    icon(btn, "aim", 17);
    add(btn, "span", tr("索敌", "Target"));
    btn.disabled = !other;
    if (other) {
      face(btn, other);
      add(btn, "b", other.name);
      add(btn, "small").id = "targetCell";
      btn.title = tr("追踪 ", "Follow ") + other.name;
      btn.onclick = () => selectActor(target);
    } else {
      add(btn, "b", tr("无目标", "None"));
      btn.title = "";
      btn.onclick = null;
    }
  }
  if (other) put("targetCell", coordinate(battle.cell(rows[target][0])));
}

function showPacket(p) {
  const box = $("packet");
  box.replaceChildren();
  box.hidden = false;
  const header = add(box, "div", undefined, "packetHead");
  add(header, "h2", tr("逐击结算", "Damage details"));
  const close = add(header, "button");
  tool(close, "close", tr("收起详情", "Close details"));
  close.onclick = () => {
    dismissDetails();
    logRows.find(r => r.event.packet === p)?.node.focus({preventScroll: true});
  };
  const combined = battle.outgoing[p.tick].filter(hit => hit.source === p.source && hit.target === p.target);
  if (combined.length > 1) {
    const line = add(box, "div", undefined, "packetPair");
    add(line, "span", tr("同帧同目标合计", "Same frame and target"));
    add(line, "b", combined.map(hit => hit.displayed).join(" + ") + " = " + combined.reduce((n, hit) => n + hit.displayed, 0));
  }
  for (const [k, v] of packetInfo(p)) {
    const line = add(box, "div", undefined, "packetPair");
    add(line, "span", k);
    add(line, "b", v);
  }
  if (p.trigger !== "effect" && p.launched < p.tick) {
    const jump = add(box, "button", tr("回到出手时点", "Jump to launch") + "  " + formatSeconds(p.launched));
    jump.className = "jumpLaunch";
    jump.onclick = () => go(p.launched);
  }
  box.scrollTop = 0;
  close.focus({preventScroll: true});
}

function eventIncluded(e, filter) {
  switch (filter) {
    case "cast": return e.kind === "cast" || e.kind === "hit" && e.packet.trigger === "cast";
    case "attack": return e.kind === "attack" || e.kind === "hit" && e.packet.trigger === "attack";
    case "damage": return e.kind === "hit" || e.kind === "effect";
    case "taken": return e.kind === "taken" || e.kind === "out";
    case "aim": return ["lock","release","move","out","spawn"].includes(e.kind);
    default: return true;
  }
}

function makeLog(u) {
  const box = $("activity");
  box.replaceChildren();
  lastEvent = -1;
  const filter = $("logFilter").value;
  const events = u?.events.filter(e => eventIncluded(e, filter)) || [];
  if (!events.length) add(box, "p", tr("没有匹配的事件", "No matching events"), "noEvents");
  logRows = events.map(event => {
    const {tick, kind, packet} = event;
    const node = add(box, "button", undefined, "event " + kind);
    node.dataset.tick = tick;
    add(node, "time", timeStamp(tick));
    icon(node, kind, 14);
    const label = kindLabel(kind), detail = eventDetail(event);
    add(node, "span", label, "verb");
    add(node, "span", detail, "other");
    if (packet) {
      const amount = add(node, "b", packet.displayed, packet.school);
      amount.title = typeLabel(packet.school);
    }
    node.title = [formatSeconds(tick), label, detail,
      packet ? typeLabel(packet.school) + " " + packet.displayed : ""].filter(Boolean).join(" · ");
    node.setAttribute("aria-label", node.title);
    node.onclick = () => {
      go(tick);
      if (packet) showPacket(packet);
    };
    return {node, event};
  });
  box.scrollTop = 0;
}

function followLog() {
  let index = -1;
  for (let i = 0; i < logRows.length; i++) {
    const {node, event} = logRows[i];
    if (event.tick <= clock) index = i;
    node.classList.toggle("future", event.tick > clock);
    node.classList.toggle("now", event.tick === clock);
  }
  if (index === lastEvent) return;
  lastEvent = index;
  const box = $("activity"), row = logRows[Math.max(0, index)]?.node;
  if (!row || box.matches(":hover") && watching === null && !running) return;
  box.scrollTop = row.offsetTop - (box.clientHeight - row.offsetHeight) * .54;
}

function drawCurve(u) {
  const graph = $("curve"), marks = $("markers"), ruler = $("ruler");
  for (const el of [graph, marks, ruler]) el.replaceChildren();
  const end = Math.max(1, battle.end);
  const tick = end <= 40 ? 4 : end <= 100 ? 8 : end <= 220 ? 20 : 40;
  for (let t = 0; t < end - tick*.45; t += tick) {
    const label = add(ruler, "span", t / D.ticksPerSecond + "s");
    label.style.left = ratio(t, end);
  }
  selectedMarker = null;
  if (!u) return;
  let path = "", previous = 0;
  for (let t = u.born; t <= end && t <= battle.end; t++) {
    const row = battle.at(t)[u.i];
    if (row[1] <= 0 && t > u.born) break;
    const x = +(1000 * t / end).toFixed(2);
    const y = +(48 - 41 * fraction(row[3], row[8])).toFixed(2);
    path += path ? "H" + x + "V" + y : "M" + x + " " + y;
    if (t === u.born) previous = x;
  }
  if (path) {
    draw(graph, "path", {d: path + "V52H" + previous + "Z", class: "area"});
    draw(graph, "path", {d: path, class: "manaLine"});
  }
  const ticks = new Set();
  for (const e of u.events) {
    if (!["attack", "cast", "hit", "out"].includes(e.kind)) continue;
    const key = e.kind + e.tick;
    if (ticks.has(key)) continue;
    ticks.add(key);
    const mark = add(marks, "span", undefined, e.kind);
    mark.style.left = ratio(e.tick, end);
    if (["cast","out"].includes(e.kind)) icon(mark, e.kind, 15);
  }
  selectedMarker = add(marks, "span", undefined, "sample");
}

function drawBattle() {
  const rows = battle.at(clock);
  drawArena(rows);
  updateVitals(rows[tracked]);
  updateLock(rows);
  followLog();
  const percentage = ratio(clock, battle.end);
  $("frame").value = clock;
  $("frame").setAttribute("aria-valuetext", formatSeconds(clock) + tr(" · 第 ", " · Frame ") + clock);
  $("head").style.left = percentage;
  const row = rows[tracked];
  $("momentLink").href = momentUrl();
  $("seconds").setAttribute("aria-description", tr("帧 ", "Frame ") + clock + " / " + battle.end);
  if (selectedMarker) {
    selectedMarker.hidden = !row || row[1] <= 0;
    if (row) {
      selectedMarker.style.left = percentage;
      selectedMarker.style.bottom = ratio(4 + 41 * fraction(row[3], row[8]), 52);
    }
  }
  if (document.activeElement !== $("seconds")) $("seconds").value = timeStamp(clock);
  $("beforeTick").disabled = clock === 0;
  $("afterTick").disabled = clock === battle.end;
  $("prevCast").disabled = !castTicks.some(t => t < clock);
  $("nextCast").disabled = !castTicks.some(t => t > clock);
  syncPlayButton();
}

function battleKey(e) {
  const key = e.key.toLowerCase();
  if (key === " " && e.target.closest("button") && e.target.matches(":focus-visible")) return false;
  const command = ({
    " ": watch, "[": () => castStep(-1), "]": () => castStep(1), t: () => $("allTargets").click(),
    j: () => $("seconds").focus(), home: () => go(0), end: () => go(battle.end)
  })[key];
  if (!command) return false;
  e.preventDefault();
  command();
  return true;
}

$("fightRound").onchange = e => openFight(+e.target.value, seat);
$("fightSeat").onchange = e => {
  const i = +e.target.value;
  const mirror = availableFight(R[pos], i) === currentFight();
  const time = clock, actor = tracked;
  openFight(pos, i);
  if (mirror) {
    selectActor(actor, false);
    go(time);
  }
};
$("earlierFight").onclick = () => openFight(fightStep(-1), seat);
$("laterFight").onclick = () => openFight(fightStep(1), seat);
$("planningView").onclick = () => {
  exitBattle();
  render();
  window.scrollTo(0, 0);
};
$("battleLang").onclick = () => $("lang").click();
$("help").onclick = () => {
  const show = $("bindings").hidden;
  dismissDetails();
  if (show) { stopMatch(); stopBattle(); }
  $("bindings").hidden = !show;
  $("help").setAttribute("aria-expanded", show);
};
document.addEventListener("pointerdown", e => {
  if (!inBattle) return;
  if (!e.target.closest("#bindings,#help,#packet,.event")) dismissDetails();
});
$("allTargets").onclick = () => {
  showTargets = !showTargets;
  $("allTargets").setAttribute("aria-pressed", showTargets);
  drawBattle();
};
$("logFilter").onchange = () => {
  dismissDetails();
  makeLog(battle.actors[tracked]);
  followLog();
};
$("watch").onclick = watch;
$("beforeTick").onclick = () => go(clock-1);
$("afterTick").onclick = () => go(clock+1);
$("prevCast").onclick = () => castStep(-1);
$("nextCast").onclick = () => castStep(1);
$("rate").onchange = () => {
  if (watching !== null) { stopBattle(); watch(); }
};
$("seconds").onfocus = e => {
  stopMatch();
  stopBattle();
  e.target.select();
};
$("seconds").onkeydown = e => {
  if (e.key === "Escape") e.target.value = timeStamp(clock);
  if (e.key === "Enter" || e.key === "Escape") e.target.blur();
};
$("seconds").onblur = e => {
  const seconds = e.target.value.trim().replace(",", ".");
  if (inBattle && /^\d*(?:\.\d*)?$/.test(seconds) && seconds && Number.isFinite(Number(seconds))) {
    go(Number(seconds) * D.ticksPerSecond);
  }
  e.target.value = timeStamp(clock);
};

$("frame").oninput = e => go(+e.target.value);
$("frame").onpointerdown = () => {
  stopBattle();
  stopMatch();
};
$("frame").onpointermove = e => {
  const box = $("frame").getBoundingClientRect();
  const tick = Math.max(0, Math.min(battle.end, Math.round((e.clientX - box.left) * battle.end / box.width)));
  const u = battle.actors[tracked], row = battle.at(tick)[tracked];
  const event = u?.events.find(e => e.tick === tick && ["cast", "attack", "hit", "out"].includes(e.kind));
  const text = [formatSeconds(tick), row && row[1] && row[8] ? row[3] + "/" + row[8] + " MP" : "",
    event ? kindLabel(event.kind) : ""].filter(Boolean).join(" · ");
  const label = $("hoverTime");
  label.textContent = text;
  label.hidden = false;
  label.style.left = Math.max(0, Math.min(box.width-label.offsetWidth, e.clientX-box.left-label.offsetWidth/2)) + "px";
};
$("frame").onpointerleave = () => { $("hoverTime").hidden = true; };
