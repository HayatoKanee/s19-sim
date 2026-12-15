"""Headless fixed-step numerical model. No replay, outcome or policy input."""

from collections.abc import Sequence
from dataclasses import dataclass
from random import Random
from typing import NamedTuple

from . import augments
from .arena import DIST, item_buffs
from .formation import CELLS, COLUMNS, GUARD, POWER, TEMPO, VITALITY, Piece
from .gear import (
    BOARD_EFFECTS,
    HEALTH_BIAS_KEY,
    HORN_EXTRA_COST,
    HORN_MANA_ON_HIT,
    ITEMS,
    VOW_ITEMS,
    Equip,
    check_horn,
)
from .groups import GROUPS, group_counts
from .item_effects import REACTIVE, Reactions, in_aura
from .parameters import ROLE_BY_KEY, Effect, Role, effect
from .quests import Contribution
from .rules import PVP_DAMAGE
from .skirmish import CONTROL, Actor, Skirmish, Trial, _step, finish
from .stats import TABLE, Stats

HZ = 4
OVERTIME = 40 * HZ
LIMIT = 60 * HZ
SWING = 100 * HZ
PRIORITY = {Role.TANK: 0, Role.ASSASSIN: 2}
BASIC_MANA = {Role.TANK: 5, Role.CASTER: 7}
RESISTANCE_GROUP = 14
TECHNIQUE_GROUP = 2
REGEN_GROUP = 12
AMP_GROUP = 4
HEALTH_GROUP = 1
PROJECTILE_GROUP = 11
INSTRUMENT_GROUP = 15
SPEED_GROUP = 16
POWER_GROUP = 17
MIX_GROUP = 18


@dataclass(slots=True)
class Unit(Actor):
    key: int = 0
    tier: int = 0
    role: Role = Role.TANK
    maximum: int = 0
    potency: int = 100
    amp: int = 100
    reduction: int = 0
    regen: int = 0
    tie: float = 0
    lock: int = 0
    action_lock: int | None = None
    overflow: int | None = None
    deferred_mana: int = 0
    stun: int = 0
    expires: int = 0
    fraction: int = 0
    fading: bool = False
    emergency_shield: int = 0
    mana_gain_percent: int = 0
    missing_hp_regen: int = 0
    health_bias: bool = False
    solo_bias: bool = False
    next_regen: int = 0
    reserved_shield: int = 0
    recovery_until: int = 0
    growth: int = 0
    mana_on_hit: int = 0
    horn: bool = False
    scaling_armor: int = 0
    instrument: bool = False
    encore: int = 0
    emblem_ready: int = 0
    pulse: int = 0
    flurry: int = 0
    first_cast: bool = True
    base_health: int = 0
    group_health: int = 0
    mix_health: int = 0
    round_total_health: bool = False
    swift: int = 0
    orbs: int = 0
    flail: bool = False
    stacks: int = 0
    stack_expiry: int = 0
    damage_bonus: int = 0
    crit: int = 25
    spell_crit: bool = False
    kraken: int = -1
    flicker_attacks: int = -1
    item_burn_seconds: int = 0
    burn_end: int = 0
    burn_source: int = -1
    burn_next: int = 0
    boost_end: int = 0
    heal_next: int = 0
    sustain: int = 100
    no_mana_gain: bool = False
    timed_tempo: int = 0
    guard_aura: int = 0
    omnivamp: int = 0
    missing_vamp: int = 0
    weakened_until: int = 0
    extra_reduction: int = 0
    slowed_until: int = 0
    shred_until: int = 0
    rewind: dict[int, int] | None = None
    crossing_only: bool = False

    native: Stats | None = None
    four_star: bool = False
    titan: int = -1
    swift_emblem: bool = False
    casts: int = 0
    victims: int = 0
    plot_armor: bool = False
    bonus_health_pct: int = 0
    crit_damage: int = 140
    crown: bool = False
    temporary_shield: int = 0
    temporary_expiry: int = 0
    dragon_next: int = 0
    gunblade: bool = False
    hand: bool = False
    hand_bonus: int = 0
    radiant_hand: bool = False
    archangel_next: int = 0
    quicksilver_next: int = 0
    unstoppable_until: int = 0
    giant_slayer: bool = False
    nashor: bool = False
    steadfast: bool = False
    last_whisper: bool = False
    sunder_until: int = 0
    void_staff: bool = False
    augment_signature: tuple[str, ...] = ()
    boost_percent: int = 100
    bonus_true_pct: int = 0
    instrument_mana: int = 5
    reactions: Reactions | None = None
    ionic_emblem: bool = False

    @property
    def stats(self) -> Stats:
        return self.native or TABLE[self.key]

    @property
    def stars(self) -> int:
        return 4 if self.four_star else self.tier + 1

    def _total_health(self, flat: int, percent: int) -> int:
        # The optional panel hypothesis keeps both percentages until the end.
        base = self.stats.hp[self.stars - 1] if self.key == 9 else 0
        if self.round_total_health:
            scaled = flat * (100 + percent)
            extra = 30 * max(0, scaled - 100 * base) if self.key == 9 else 0
            return (100 * scaled + extra + 9999) // 10000
        hp = flat + flat * percent // 100
        return hp + max(0, hp - base) * 30 // 100 if self.key == 9 else hp

    def update_health(self, count: int) -> None:
        """Add the difference only. Preserve missing HP on a mid-fight threshold change."""
        hp = self.base_health
        gain = 0
        percent = self.mix_health + self.bonus_health_pct
        if count >= 2:
            hp += 100
            if self.key in GROUPS[HEALTH_GROUP] or self.emblem_ready:
                before, after = (35, 60) if count >= 6 else (22, 40) if count >= 4 else (15, 25)
                if self.first_cast:
                    gain = after - before
                percent += before if self.first_cast else after
        total = self._total_health(hp, percent)
        self.growth = hp * gain // 100
        if self.round_total_health and gain:
            self.growth = self._total_health(hp, percent + gain) - total
        elif self.key == 9:
            self.growth = self.growth * 130 // 100
        delta = total - self.base_health - self.group_health
        self.group_health += delta
        self.maximum += delta
        if self.hp:
            self.hp += delta

    def gain(
        self,
        hundredths: int,
        now: int,
        *,
        from_damage: bool = False,
        same_impact: bool = False,
    ) -> None:
        if not self.cap or now < self.lock or self.key == 1 or self.no_mana_gain:
            return
        if self.crossing_only and self.mana >= self.cap and not same_impact:
            return
        if self.flurry and self.overflow is not None:
            self.deferred_mana += hundredths
            return
        if self.mana_gain_percent:
            hundredths = hundredths * (100 + self.mana_gain_percent) // 100
        points, self.fraction = divmod(self.fraction + hundredths, 100)
        total = self.mana + points
        if self.crossing_only and from_damage and total >= self.cap:
            # Excess from being hit cannot fund the next cycle, even below 1 MP.
            total, self.fraction = self.cap, 0
        if self.overflow is not None and total > self.cap:
            self.overflow = min(self.cap, self.overflow + total - self.cap)
        self.mana = min(self.cap, total)

    def received(self, amount: int) -> int:
        return amount * self.sustain * (120 if self.crown else 100) // 10000

    def deployment_shield(self, percent: int, expires: int) -> None:
        # Both modeled opening shields share the eight-second expiry. Their
        # unused portion must survive shorter spells and remain separate from Vow.
        if self.temporary_shield and expires != self.temporary_expiry:
            raise ValueError("opening shields must share an expiry")
        amount = self.received(self.maximum * percent // 100)
        self.temporary_shield += amount
        self.temporary_expiry = expires
        self.shield += amount

    def sync_hand(self) -> None:
        gain = (35 if self.radiant_hand else 18) if self.hp * 2 > self.maximum else 0
        self.potency += gain - self.hand_bonus
        self.damage_bonus += gain - self.hand_bonus
        self.hand_bonus = gain

    def protect(self, amount: int, now: int) -> None:
        reserved = self.reserved_shield + self.temporary_shield
        if self.reactions:
            reserved += self.reactions.decay_remaining
        self.shield = max(self.shield, self.received(amount) + reserved)
        self.expires = now + 4 * HZ

    def restore(self, amount: int, now: int) -> None:
        if self.hp:
            amount = self.received(amount)
            if self.burn_end >= now and self.burn_source != -1:
                amount = amount * 67 // 100
            self.hp = min(self.maximum, self.hp + amount)

    def stack_titan(self) -> None:
        if not self.hp or not 0 <= self.titan < 25:
            return
        self.titan += 1
        self.damage_bonus += 2
        self.potency += 2
        if self.titan == 25:
            # Preserve missing HP. Resolve the threshold once, after the triggering hit.
            extra = self.maximum * 15 // 100
            self.hp += extra
            self.maximum += extra
            self.stun = self.slowed_until = 0

    def equip(self, item: str, now: int, gold: int = 0, *, grant_start: bool = True) -> None:
        if item in ("health_bias", "solo_health_bias"):
            if now or self.key != HEALTH_BIAS_KEY or self.health_bias:
                raise ValueError("health bias requires the selected holder at deployment")
            self.health_bias = True
            self.solo_bias = item == "solo_health_bias"
            return
        if item == "health_mix":
            self.mix_health = 16 if self.key in GROUPS[MIX_GROUP] else 8
            return
        if item == "horn":
            check_horn(self.key, self.tier, now)
            if self.horn:
                raise ValueError("duplicate horn")
            self.horn = True
            self.cap += HORN_EXTRA_COST
            self.mana_on_hit += HORN_MANA_ON_HIT
            return
        if item == "instrument":
            self.instrument = True
            if self.key in GROUPS[INSTRUMENT_GROUP]:
                self.tempo += round(self.stats.speed * 0.25)
            return
        bonus = ITEMS[item]
        self.base_health += bonus.hp
        self.maximum += bonus.hp
        self.hp += bonus.hp
        self.guard += bonus.armor
        self.resist += bonus.resist
        self.amp += bonus.amp
        self.crit += bonus.crit
        self.regen += bonus.regen
        self.extra_reduction += bonus.durability
        if bonus.missing_hp_regen:
            self.missing_hp_regen = bonus.missing_hp_regen
            self.next_regen = now + HZ
        self.mana_gain_percent += bonus.mana_gain_percent
        self.mana_on_hit += bonus.mana_on_hit
        self.item_burn_seconds = max(self.item_burn_seconds, bonus.burn_seconds)
        self.potency += bonus.power
        self.damage_bonus += bonus.attack
        speed = bonus.speed + (min(30, gold) if item == "gambler" else 0)
        self.tempo += round(self.stats.speed * speed / 100)
        if now == 0 and grant_start and bonus.start:
            self.gain(bonus.start * 100, now)
        if item in ("stoneplate", "radiant_stoneplate"):
            self.scaling_armor += 2 if item == "radiant_stoneplate" else 1
        elif item == "crownguard":
            self.crown = True
        elif item == "dragon_claw":
            self.bonus_health_pct += 6
            self.dragon_next = now + 2 * HZ
        elif item == "gunblade":
            self.gunblade = True
            self.omnivamp += 15
        elif item in ("hand", "radiant_hand"):
            self.hand = True
            self.radiant_hand = item == "radiant_hand"
            self.omnivamp += 25 if self.radiant_hand else 12
            self.sync_hand()
        elif item == "titan":
            self.titan = 0
        elif item == "rageblade":
            self.stacking_speed = self.stats.speed
        elif item == "swiftstriker":
            self.swift_emblem = True
        elif item == "frontman":
            self.emblem_ready = now + 5 * HZ
        elif item == "bodyguard":
            self.damage_bonus += self.guard // 5
            self.potency += self.resist // 5
        elif item == "flail":
            self.flail = True
        elif item in VOW_ITEMS or item == "upgrade_vest":
            self.emergency_shield += 1
        elif item in ("kraken", "upgrade_bow"):
            self.kraken = 0
        elif item == "flickerblades":
            self.flicker_attacks = 0
        elif item in ("gauntlet", "infinity"):
            if self.spell_crit:
                self.crit_damage += 10
            self.spell_crit = True
        elif item == "adaptive":
            if self.role in (Role.TANK, Role.FIGHTER):
                self.guard += 30
                self.resist += 30
            else:
                self.damage_bonus += 10
                self.potency += 10
        elif item == "warmog":
            self.bonus_health_pct += 18
        elif item == "archangel":
            self.archangel_next = now + 5 * HZ
        elif item == "quicksilver":
            self.quicksilver_next = now + HZ
            self.unstoppable_until = now + 18 * HZ
            self.stun = self.slowed_until = 0
        elif item == "giant_slayer":
            self.giant_slayer = True
        elif item == "nashor":
            self.nashor = True
        elif item == "steadfast":
            self.steadfast = True
        elif item == "last_whisper":
            self.last_whisper = True
        elif item == "void_staff":
            self.void_staff = True
        elif item == "ionic_emblem":
            self.ionic_emblem = True
        elif item in REACTIVE:
            if self.reactions is None:
                self.reactions = Reactions()
            self.reactions.install(self, item, now, HZ)


class Opening(NamedTuple):
    """Visible numerical state after deployment, before the first tick."""

    mana: int
    cap: int
    reach: int
    maximum: int


class Event(NamedTuple):
    """A sparse combat clock entry. Unit indices remain in initial deployment order."""

    tick: int
    index: int
    kind: str
    target: int = -1


def _side(
    pieces: tuple[Piece, ...],
    right: bool,
    stage: int,
    perks: Sequence[str],
    scale: int,
    stacking: frozenset[int],
    rng: Random,
    *,
    fighter_percent: int | None = None,
    roster: tuple[Stats, ...] = TABLE,
) -> list[Unit]:
    counts = group_counts(pieces)
    team = []
    for p in pieces:
        k = p.key
        s = roster[k]
        if not 1 <= p.stars <= len(s.hp):
            raise ValueError("unsupported unit or star count for this profile")
        role = ROLE_BY_KEY[k]
        # Public four-star HP is known. Keep attack/ability tables at their
        # last supported tier until we have separate fourth-tier evidence.
        tier = min(p.stars, 3) - 1
        buffs = item_buffs(p)
        # All membership thresholds count unique IDs, even with duplicate pieces.
        bonus = 0
        if k in GROUPS[TECHNIQUE_GROUP]:
            n = counts[TECHNIQUE_GROUP]
            bonus = 40 if n >= 7 else 35 if n >= 5 else 15 if n >= 3 else 0
        resist = 0
        if k in GROUPS[RESISTANCE_GROUP]:
            n = counts[RESISTANCE_GROUP]
            resist = 35 if n >= 6 else 28 if n >= 4 else 18 if n >= 2 else 0
        regen = 2 if role == Role.CASTER else 0
        if counts[REGEN_GROUP] >= 2:
            regen += min(counts[REGEN_GROUP], 6) if k in GROUPS[REGEN_GROUP] else 1
        amp = 108 if counts[AMP_GROUP] >= 2 and k in GROUPS[AMP_GROUP] else 100
        hp = s.hp[p.stars - 1] * scale // 100 + 40 * buffs[VITALITY] + 120 * ("vigor" in perks)
        encore = 0
        if k in GROUPS[PROJECTILE_GROUP]:
            n = counts[PROJECTILE_GROUP]
            encore = 50 if n >= 4 else 25 if n >= 2 else 0
        arcane = 0
        if counts[POWER_GROUP] >= 2:
            level = min(3, counts[POWER_GROUP] // 2)
            arcane = 25 * level if k in GROUPS[POWER_GROUP] else (12, 18, 30)[level - 1]
        guard = 6 * buffs[GUARD] + 10 * ("armor" in perks)
        tempo = s.speed + 5 * buffs[TEMPO] + 10 * ("haste" in perks)
        swift = 0
        if counts[SPEED_GROUP] >= 2:
            tempo += round(s.speed * 0.1)
            if k in GROUPS[SPEED_GROUP]:
                swift = (5, 8, 15)[min(counts[SPEED_GROUP], 4) - 2]
        if role == Role.FIGHTER:
            bonus_speed = (
                fighter_percent if fighter_percent is not None else min(30, 5 * max(1, stage - 1))
            )
            tempo += round(s.speed * bonus_speed / 100)
        attack = (s.ad[tier] * scale // 100 + 6 * buffs[POWER]) * (100 + bonus) // 100
        team.append(
            Unit(
                cell=CELLS - 1 - p.cell if right else CELLS + p.cell,
                hp=hp,
                maximum=hp,
                attack=attack,
                guard=s.armor + guard,
                resist=s.resist + guard,
                reach=s.reach,
                tempo=tempo,
                charge=SWING // 2,
                cap=s.cap,
                mana=0 if k == 1 else min(s.cap, s.start + 15 * ("focus" in perks)),
                stacking_speed=s.speed if p.cell in stacking else 0,
                key=k,
                tier=tier,
                native=s,
                four_star=p.stars == 4,
                role=role,
                potency=(100 + bonus + arcane + 10 * (p.cell in stacking)) * scale // 100,
                amp=amp,
                regen=regen,
                base_health=hp,
                swift=swift,
                rewind={} if k == 38 else None,
                encore=encore,
                pulse=(12, 18, 30)[tier] if k == 4 else 0,
                reduction=resist,
                tie=rng.random(),
            )
        )
        team[-1].update_health(counts[HEALTH_GROUP])
    augments.apply_start(team, perks, counts[HEALTH_GROUP])
    return team


class Packet(NamedTuple):
    source: int
    target: int
    raw: int
    magic: bool
    stun: int = 0
    repeat: int = 0
    tracking: bool = False
    lifesteal: int = 0
    spill: bool = False
    shred: bool = False
    burn: bool = False
    slow: int = 0
    burn_seconds: int = 0
    weaken: int = 0
    launched: int = -1
    trigger: str = "effect"
    grants_mana: bool = True
    critical_hit: bool = False
    basic: bool = False
    penetration: int = 0


class Impact(NamedTuple):
    """Optional numeric ledger. One entry per resolved packet, including overkill."""

    launched: int
    tick: int
    source: int
    target: int
    trigger: str
    kind: str
    packet: int
    amplified: int
    resistance: int | None
    mitigated: int
    absorbed: int
    hp_lost: int
    overkill: int
    stun_until: int | None
    target_maximum: int
    display_damage: int | None = None

    @property
    def displayed(self) -> int:
        """One packet's number, excluding fractional losses carried from earlier hits."""
        return self.mitigated if self.display_damage is None else self.display_damage


def _center(cell: int) -> tuple[int, int]:
    row, col = divmod(cell, COLUMNS)
    return 2 * col + row % 2, row


CENTERS = tuple(_center(i) for i in range(2 * CELLS))


def _intersection(origin: int, goal: int, cell: int) -> int | None:
    """Projection of a hex center onto a ray within half a hex of it.

    Centers use integer x and y, with actual vertical spacing sqrt(3).
    All comparisons are squared to keep grazing hits reproducible.
    """
    x, y = CENTERS[origin]
    dx, dy = CENTERS[goal]
    dx, dy = dx - x, dy - y
    cx, cy = CENTERS[cell]
    cx, cy = cx - x, cy - y
    length = dx * dx + 3 * dy * dy
    projection = dx * cx + 3 * dy * cy
    if 0 < projection <= length and 3 * (dx * cy - dy * cx) ** 2 <= length:
        return projection
    return None


class Encounter:
    roster = TABLE
    route = staticmethod(_step)
    ability = staticmethod(effect)
    limit = LIMIT
    overtime = OVERTIME
    speed_bonus = 0
    # Preserve historical replay order unless an experiment opts in.
    late_regen_roles: frozenset[Role] = frozenset()
    pulse_mana = True
    group_emergency_mana = False
    count_contributions = False
    track_impacts = False

    @staticmethod
    def fighter_percent(stage: int) -> int | None:
        return None

    def critical(self, i: int, *, spell: bool = False) -> bool:
        return self.rng.randrange(100) < self.units[i].crit

    def overtime_scale(self, value: int) -> int:
        return value * (100 + self.speed_bonus) // 100

    def overtime_damage(self, raw: int) -> int:
        if self.now <= OVERTIME:
            return raw
        return raw * (100 + (self.now - OVERTIME) * 10 // HZ) // 100

    def __init__(
        self,
        left: list[Unit],
        right: list[Unit],
        rng: Random,
        equipment: tuple[Equip, ...] = (),
        events: list[Event] | None = None,
    ):
        self.units = left + right
        self.sides: tuple[Sequence[int], Sequence[int]] = (
            range(len(left)),
            range(len(left), len(self.units)),
        )
        self.order: Sequence[int] = range(len(self.units))
        self.split = len(left)
        self.rng = rng
        self.events = events
        self.damage_log: list[Impact] | None = None
        self.trigger = "effect"
        self.pending: dict[int, list[Packet]] = {}
        self.equipment: dict[int, list[Equip]] = {}
        self.now = 0
        self.has_auras = False
        self._deploying = True
        for e in equipment:
            if e.item not in BOARD_EFFECTS and e.item not in ITEMS:
                raise ValueError("invalid equipment")
            if e.index not in range(len(self.units)) or e.tick not in range(LIMIT):
                raise ValueError("invalid equipment timing or unit index")
            if e.tick == 0:
                self.equip(e)
            else:
                self.equipment.setdefault(e.tick, []).append(e)
        self._deploying = False
        # All opening modifiers coexist before any start-of-fight grants.
        for e in equipment:
            if not e.tick and e.item in ITEMS and ITEMS[e.item].start:
                self.units[e.index].gain(100 * ITEMS[e.item].start, 0)

    def equip(self, e: Equip) -> None:
        u = self.units[e.index]
        if not u.hp:
            return
        u.equip(e.item, self.now, e.gold, grant_start=not self._deploying)
        if e.item in ("evenshroud", "ionic_spark"):
            self.has_auras = True
        if e.item in ("health_mix", "dragon_claw", "bramble") or (
            e.item in ITEMS and ITEMS[e.item].hp
        ):
            allies = [self.units[j] for j in self.sides[self.side(e.index)]]
            count = len({a.key for a in allies if a.emblem_ready or a.key in GROUPS[HEALTH_GROUP]})
            for ally in allies:
                ally.update_health(count)

    def side(self, i: int) -> int:
        return int(i >= self.split)

    def nearest(self, i: int, foes: Sequence[int]) -> list[int]:
        src = self.units[i]

        def order(j: int):
            dst = self.units[j]
            return (DIST[src.cell][dst.cell], PRIORITY.get(dst.role, 1), dst.tie)

        return sorted(foes, key=order)

    def aim(self, i: int, foes: list[int], occupied: set[int]) -> int | None:
        u = self.units[i]
        if u.target in foes and DIST[u.cell][self.units[u.target].cell] <= u.reach:
            return None
        for j in self.nearest(i, foes):
            dest = self.units[j].cell
            if DIST[u.cell][dest] <= u.reach:
                u.target = j
                return None
            step = self.route(u.cell, dest, u.reach, occupied, i >= self.split)
            if step is not None:
                u.target = j
                return step
        u.target = -1
        return None

    def queue(self, hit: Packet, delay: int = 0) -> None:
        if self.track_impacts or self.damage_log is not None:
            trigger = self.trigger if hit.trigger == "effect" else hit.trigger
            hit = hit._replace(launched=self.now, trigger="burn" if hit.burn else trigger)
        self.pending.setdefault(self.now + delay, []).append(hit)

    def attack_packet(self, i: int, raw: int) -> Packet:
        return Packet(i, self.units[i].target, raw, False)

    def strike(self, hit: Packet) -> None:
        self.queue(hit)

    def attack_mana(self, i: int, hundredths: int) -> None:
        self.units[i].gain(hundredths, self.now)

    def basic(self, i: int) -> None:
        u = self.units[i]
        u.action = "attack"
        u.charge -= SWING
        attack_pct = 100 + u.damage_bonus + max(0, u.kraken) * 7 // 2
        raw = u.attack * attack_pct // 100
        if 0 <= u.kraken < 15:
            u.kraken += 1
            if u.kraken == 15:
                u.tempo += round(u.stats.speed * 0.15)
        if u.key == 1:
            u.mana = (u.mana + 1) % u.cap
            if u.mana == 0:
                u.action = "empowered"
                u.tempo += round(u.stats.speed * 9 * u.potency / 10000)
                raw *= 3
        else:
            self.attack_mana(i, (BASIC_MANA.get(u.role, 10) + u.mana_on_hit) * 100)
        if u.key == 8 and not u.fading:
            u.restore((12, 16, 25)[u.tier] * u.potency // 100 + u.maximum // 100, self.now)
        if u.flurry:
            raw = (105, 159, 240)[u.tier] * attack_pct // 100
            u.flurry -= 1
        packet = self.attack_packet(i, raw)
        critical = self.critical(i)
        if u.nashor and u.key != 1:
            self.attack_mana(i, 400 if critical else 200)
        if critical:
            packet = packet._replace(raw=packet.raw * u.crit_damage // 100, critical_hit=True)
            if u.flail:
                u.stacks = min(u.stacks + 1, 4)
                u.stack_expiry = self.now + 5 * HZ
        self.strike(packet._replace(basic=True))
        if u.boost_end >= self.now and u.key == 19:
            bonus = (60, 80, 100)[u.tier] * u.potency // 100 + u.maximum * 6 // 100
            self.queue(Packet(i, u.target, bonus * u.boost_percent // 100, True))
        if u.orbs:
            self.queue(Packet(i, u.target, u.orbs * (17, 26, 40)[u.tier], False))
        if u.emblem_ready and self.now >= u.emblem_ready:
            self.queue(Packet(i, u.target, u.maximum * 12 // 100, True))
            u.emblem_ready = self.now + 5 * HZ
        if u.key == 13:
            self.queue(Packet(i, u.target, (37, 56, 84)[u.tier] * u.potency // 100, True))
        if u.flicker_attacks >= 0:
            self.stack_flicker(u)
        if u.titan >= 0:
            u.stack_titan()

    @staticmethod
    def stack_flicker(u: Unit) -> None:
        # Round the cumulative change so fractions survive multiple launches.
        n = u.flicker_attacks
        step = u.stats.speed * 4
        u.tempo += round(step * (n + 1) / 100) - round(step * n / 100)
        u.flicker_attacks += 1
        if u.flicker_attacks % 3 == 0:
            u.damage_bonus += 2
            u.potency += 2

    def spell_target(self, i: int, foes: list[int]) -> int:
        u = self.units[i]
        if u.key not in (0, 14):
            return u.target

        def priority(j: int):
            v = self.units[j]
            return (v.dealt if u.key == 0 else DIST[u.cell][v.cell], v.tie)

        goal = self.units[max(foes, key=priority)].cell
        return min(
            (along, self.units[j].tie, j)
            for j in foes
            if (along := _intersection(u.cell, goal, self.units[j].cell)) is not None
        )[2]

    def targets(self, i: int, foes: list[int], main: int, spell: Effect) -> list[int]:
        if spell.nearest:
            return self.nearest(i, foes)[: spell.nearest]
        if not spell.area:
            return [main]
        center = self.units[i if spell.self_centered else main].cell
        others = sorted(
            (j for j in foes if j != main),
            key=lambda j: (DIST[center][self.units[j].cell], self.units[j].tie),
        )
        if spell.duration > 5:
            return [main, *others[:2]]
        return [main, *(j for j in others if DIST[center][self.units[j].cell] <= 1)]

    def begin_cast(self, i: int, primary: int) -> bool:
        u = self.units[i]
        if self.events is not None:
            self.events.append(Event(self.now, i, "cast", primary))
        if self.has_auras and u.mana:
            for j in in_aura(self, i, "ionic_spark"):
                self.queue(Packet(j, i, min(u.mana, u.cap) * 150 // 100, True, trigger="item"))
        u.casts += 1
        u.mana = u.fraction = 0
        u.lock = self.now + HZ
        first = u.first_cast
        u.first_cast = False
        if u.growth:
            u.maximum += u.growth
            u.hp += u.growth
            u.growth = 0
            u.group_health = u.maximum - u.base_health
        return first

    def cast(self, i: int, foes: list[int]) -> None:
        u = self.units[i]
        if u.horn:
            # Record a non-damage cast. A standalone fight has no bench or XP ledger.
            self.begin_cast(i, -1)
            u.action = "utility"
            if self.now > self.overtime:
                u.horn = False
                u.cap -= HORN_EXTRA_COST
                u.mana_on_hit -= HORN_MANA_ON_HIT
                u.mana = min(u.mana, u.cap)
            return
        primary = self.spell_target(i, foes)
        first = self.begin_cast(i, primary)
        spell = self.ability(u.key)
        u.action = "ward" if spell.shield[u.tier] else "pulse" if spell.area else "bolt"
        if u.key == 12:
            u.orbs += 1
            return
        if u.key == 16:
            u.flurry = 6
            return
        if u.key == 19:
            u.boost_end = self.now + 5 * HZ
            u.heal_next = self.now + HZ
            return
        if u.key == 21:
            u.tempo += round(u.stats.speed * 0.15)
        if u.key == 45:
            if not u.pulse:
                hp = (220, 275, 400)[u.tier] * u.potency // 100
                u.hp += hp
                u.maximum += hp
                u.pulse = (20, 30, 48)[u.tier]
                return
            u.pulse += (5, 8, 12)[u.tier]
        heal = spell.heal[u.tier] * u.potency // 100 + u.maximum * spell.heal_pct // 100
        if spell.gain_health[u.tier] and (first or u.key == 29):
            extra = spell.gain_health[u.tier] * u.potency // 100
            u.maximum += extra
            u.hp += extra
            heal = 0
        if u.rewind:
            heal += sum(u.rewind.values())
            u.rewind.clear()
        u.restore(heal, self.now)
        shield = spell.shield[u.tier] * u.potency // 100 + u.maximum * spell.shield_pct // 100
        if shield:
            u.protect(shield, self.now)
            if spell.share:
                friends = [
                    self.units[j]
                    for j in self.sides[self.side(i)]
                    if j != i and 0 < self.units[j].hp < self.units[j].maximum
                ]
                if friends:
                    ally = min(
                        friends, key=lambda a: (DIST[u.cell][a.cell], a.hp / a.maximum, a.tie)
                    )
                    ally.protect(shield, self.now)
        power = self.spell_budget(u, spell)
        power += power * u.encore // (300 if u.key == 7 else 100)
        if not power:
            return
        if u.spell_crit and self.critical(i, spell=True):
            power = power * u.crit_damage // 100
        self.emit_spell(i, foes, primary, spell, power)

    def emit_spell(self, i: int, foes: list[int], primary: int, spell: Effect, power: int) -> None:
        u = self.units[i]
        n = 4 if u.key == 43 else spell.duration or 1
        for j, full in self.distribute(i, foes, primary, spell, power):
            for step in range(n):
                # Split integer damage without losing a remainder on every tick.
                amount = full * (step + 1) // n - full * step // n
                self.queue_spell(
                    Packet(
                        i,
                        j,
                        amount,
                        not spell.physical,
                        round(spell.stun * HZ) + (u.tier if u.key == 33 else 0),
                        spell.repeat,
                        u.key == 43 and j == primary,
                        spell.lifesteal,
                        spill=u.key == 14,
                        shred=u.key == 43,
                    ),
                    round(spell.delay * HZ) + step * HZ * spell.duration // n,
                )

    @staticmethod
    def spell_budget(u: Unit, spell: Effect) -> int:
        return spell.power[u.tier] * u.potency // 100 + u.maximum * spell.health_power // 100

    def distribute(self, i: int, foes: list[int], primary: int, spell: Effect, power: int):
        for j in self.targets(i, foes, primary, spell):
            yield j, power if j == primary else power * spell.area // 100

    def queue_spell(self, hit: Packet, delay: int) -> None:
        self.queue(hit, delay)

    def eliminated(self, index: int) -> None:
        if self.events is not None:
            self.events.append(Event(self.now, index, "out"))

    def heal_from_hit(self, hit: Packet, actual: int) -> None:
        u = self.units[hit.source]
        if u.gunblade and actual:
            friends = self.available(self.side(hit.source))
            if friends:
                patient = min(
                    (self.units[j] for j in friends), key=lambda v: (v.hp / v.maximum, v.tie)
                )
                patient.restore(actual // 5, self.now)
        drain = hit.lifesteal + u.omnivamp
        if u.hand and 2 * u.hp < u.maximum:
            drain += 25 if u.radiant_hand else 12
        if u.missing_vamp:
            drain += u.missing_vamp * (2 * u.maximum - u.hp) // u.maximum
        if drain and u.hp:
            u.restore(actual * drain // 100, self.now)

    def attackers(self, target: int) -> int:
        return sum(x.hp > 0 and x.target == target for x in self.units)

    def emergency_ready(self, target: Unit, lost: int, raw: int) -> bool:
        return 0 < target.hp * 5 <= target.maximum * 2

    def emergency_charges(self, target: Unit, lost: int) -> int:
        return target.emergency_shield

    def damage_points(self, target: int, numerator: int, denominator: int) -> int:
        return numerator // denominator

    def cleanse(self, index: int) -> None:
        u = self.units[index]
        u.stun = u.slowed_until = u.shred_until = u.sunder_until = u.weakened_until = 0
        u.burn_end = u.burn_next = 0
        u.burn_source = -1

    def on_impact(self, hit: Packet, actual: int, blocked: int) -> None:
        """Optional state transition on a resolved packet, after retargeting."""

    def resolve(self, hit: Packet) -> None:
        u, v = self.units[hit.source], self.units[hit.target]
        if not v.hp or v.recovery_until > self.now:
            if not hit.tracking or not u.hp:
                return
            candidates = self.available(self.side(hit.target))
            if not candidates:
                return
            hit = hit._replace(target=self.nearest(hit.source, candidates)[0])
            v = self.units[hit.target]
        # A queued hit still lands after the attacker's death.
        resistance = v.resist if hit.magic else v.guard
        if v.scaling_armor:
            resistance += 10 * v.scaling_armor * self.attackers(hit.target)
        if u.last_whisper and not hit.burn:
            v.sunder_until = self.now + 3 * HZ
        if not hit.magic and (
            self.now < v.sunder_until or self.has_auras and in_aura(self, hit.target, "evenshroud")
        ):
            resistance = resistance * 70 // 100
        if u.void_staff and not hit.burn:
            v.shred_until = self.now + 5 * HZ
        if hit.shred:
            v.shred_until = max(v.shred_until, self.now + 4 * HZ)
        if hit.magic and (
            self.now < v.shred_until or self.has_auras and in_aura(self, hit.target, "ionic_spark")
        ):
            resistance = resistance * 70 // 100
        if hit.penetration:
            resistance = resistance * (100 - hit.penetration) // 100
        amp = u.amp + 5 * u.stacks - 10 * (self.now < u.weakened_until)
        if u.giant_slayer and v.role == Role.TANK:
            amp += 15
        raw = hit.raw * amp // 100
        raw = self.overtime_damage(raw)
        reduction = v.reduction
        if reduction:
            reduction += 7 * (v.maximum - v.hp) // v.maximum
        if hit.basic and v.reactions and "bramble" in v.reactions.items:
            reduction += 5
        if v.steadfast and 2 * v.hp > v.maximum:
            reduction += 10
        if v.role == Role.ASSASSIN and v.target != hit.source:
            reduction += 15
        if hit.burn:
            raw = damage = hit.raw
        else:
            denominator = 100 + resistance
            numerator = raw * (100 - reduction - v.extra_reduction)
            if v.key == 4:
                numerator -= (13, 16, 21)[v.tier] * denominator
            damage = self.damage_points(hit.target, numerator, denominator)
        if not hit.burn and (u.item_burn_seconds or hit.burn_seconds):
            if self.now > v.burn_end or v.burn_source == -1:
                v.burn_next = self.now + HZ
            expiry = self.now + HZ * max(u.item_burn_seconds, hit.burn_seconds)
            if expiry >= v.burn_end:
                v.burn_end = expiry
                v.burn_source = hit.source
        if hit.weaken:
            v.weakened_until = max(v.weakened_until, self.now + hit.weaken)
        if hit.slow and v.titan < 25 and self.now >= v.unstoppable_until:
            v.slowed_until = max(v.slowed_until, self.now + hit.slow)
        bonus_true = raw * u.bonus_true_pct // 100 if u.bonus_true_pct and not hit.burn else 0
        damage = max(1, damage) + bonus_true
        blocked = min(v.shield, damage)
        v.absorbed += blocked
        v.shield -= blocked
        v.reserved_shield = min(v.reserved_shield, v.shield)
        v.temporary_shield = min(v.temporary_shield, v.shield - v.reserved_shield)
        if v.reactions and v.reactions.decay_remaining:
            v.reactions.decay_remaining = min(
                v.reactions.decay_remaining, v.shield - v.reserved_shield - v.temporary_shield
            )
        actual = min(v.hp, damage - blocked)
        v.hp -= actual
        if v.plot_armor and 0 < 2 * v.hp < v.maximum:
            v.guard += 30
            v.resist += 30
            v.plot_armor = False
        u.dealt += actual
        if self.track_impacts:
            self.on_impact(hit, actual, blocked)
        if actual and self.count_contributions:
            u.victims |= 1 << hit.target
        if v.rewind is not None and v.hp and actual:
            pool = actual * 30 // 100
            for second in range(1, 5):
                tick = self.now + second * HZ
                part = pool * second // 4 - pool * (second - 1) // 4
                v.rewind[tick] = v.rewind.get(tick, 0) + part
        self.heal_from_hit(hit, actual)
        if actual and v.titan >= 0:
            v.stack_titan()
        # The triggering packet may have completed Titan's final stack.
        vulnerable_to_cc = v.titan < 25 and self.now >= v.unstoppable_until
        if hit.stun and vulnerable_to_cc:
            v.stun = max(v.stun, self.now + max(1, round(hit.stun * v.sustain / 100)))
        if self.damage_log is not None:
            displayed = damage if hit.burn else max(1, numerator // denominator) + bonus_true
            self.damage_log.append(
                Impact(
                    hit.launched,
                    self.now,
                    hit.source,
                    hit.target,
                    hit.trigger,
                    "burn" if hit.burn else "magic" if hit.magic else "physical",
                    hit.raw,
                    raw,
                    None if hit.burn else resistance,
                    damage,
                    blocked,
                    actual,
                    damage - blocked - actual,
                    v.stun if hit.stun and vulnerable_to_cc else None,
                    v.maximum,
                    displayed if displayed != damage else None,
                )
            )
        same_impact = self.group_emergency_mana and v.mana < v.cap
        if v.role == Role.TANK and hit.grants_mana:
            v.gain(min(4250, raw + 3 * damage), self.now, from_damage=True)
        if v.emergency_shield and self.emergency_ready(v, actual, raw):
            charges = self.emergency_charges(v, actual)
            if charges:
                v.emergency_shield -= charges
                v.gain(1500 * charges, self.now, same_impact=same_impact)
                shield = charges * (v.maximum * v.sustain * (120 if v.crown else 100) // 50000)
                v.reserved_shield += shield
                v.shield += shield
        if v.reactions:
            v.reactions.react(self, hit, actual, HZ)
        if v.hp:
            return
        if v.key == 8 and not v.fading:
            v.fading = True
            if self.events is not None:
                self.events.append(Event(self.now, hit.target, "recover"))
            v.recovery_until = self.now + HZ
            v.hp = v.maximum
            v.tempo += v.stats.speed
            v.stun = 0
            return
        self.eliminated(hit.target)
        excess = damage - blocked - actual
        if (hit.repeat or (hit.spill and excess)) and u.hp:
            remaining = self.available(self.side(hit.target))
            if remaining:
                if hit.spill:
                    j = min(
                        remaining,
                        key=lambda j: (DIST[v.cell][self.units[j].cell], self.units[j].tie),
                    )
                    self.queue(Packet(hit.source, j, hit.raw * excess // damage, hit.magic), 1)
                else:
                    j = self.nearest(hit.source, remaining)[0]
                    self.queue(Packet(hit.source, j, hit.raw * hit.repeat // 100, hit.magic), HZ)

    def available(self, side: int) -> list[int]:
        return [
            j
            for j in self.sides[side]
            if self.units[j].hp and self.units[j].recovery_until <= self.now
        ]

    def step(self, now: int) -> None:
        self.now = now
        units = self.units
        for e in self.equipment.pop(now, ()):
            self.equip(e)
        for index in self.order:
            u = units[index]
            if u.temporary_shield and now >= u.temporary_expiry:
                u.shield -= u.temporary_shield
                u.temporary_shield = 0
            if u.hp and u.dragon_next and now == u.dragon_next:
                u.restore(u.maximum // 40, now)
                u.dragon_next += 2 * HZ
            if u.archangel_next and u.hp and now == u.archangel_next:
                u.potency += 20
                u.archangel_next += 5 * HZ
            if u.quicksilver_next and u.hp and now == u.quicksilver_next:
                u.tempo += round(u.stats.speed * 0.03)
                u.quicksilver_next += HZ
            if u.rewind and u.hp:
                u.restore(u.rewind.pop(now, 0), now)
            if u.health_bias and u.hp and now % (4 * HZ) == 0:
                # Linear missing-health scaling is a diagnostic hypothesis.
                u.restore((2 * u.maximum - u.hp) * 4 // 100, now)
            if u.hp and u.missing_hp_regen and now == u.next_regen:
                u.restore((u.maximum - u.hp) * u.missing_hp_regen // 100, now)
                u.next_regen += HZ
            if u.hp and now == u.heal_next and now <= u.boost_end:
                amount = (60, 66, 74)[u.tier] * u.potency // 100 + u.maximum * 2 // 100
                u.restore(amount * u.boost_percent // 100, now)
                u.heal_next += HZ
            if u.hp and now == u.burn_next and now <= u.burn_end:
                self.queue(Packet(u.burn_source, index, u.maximum // 100, False, burn=True))
                u.burn_next += HZ
            if u.stacks and u.stack_expiry <= now:
                u.stacks = 0
            if u.reactions and u.hp:
                u.reactions.tick(self, index, HZ)
            if u.expires <= now:
                u.shield = u.reserved_shield + u.temporary_shield
                if u.reactions:
                    u.shield += u.reactions.decay_remaining
            if u.hp and u.fading and u.recovery_until < now:
                u.hp = max(0, u.hp - round(u.maximum * 22 / (100 * HZ)))
                if not u.hp:
                    self.eliminated(index)
            u.action = "idle" if u.hp else "out"
            if not u.hp:
                u.target = -1
        living = [self.available(side) for side in (0, 1)]
        occupied = {u.cell for u in units if u.hp}
        moves: dict[int, list[int]] = {}
        for side, allies in enumerate(living):
            foes = living[1 - side]
            for i in allies:
                u = units[i]
                if u.hand:
                    u.sync_hand()
                if u.reactions:
                    u.reactions.scale(u)
                if u.instrument and now % (3 * HZ) == 0:
                    u.restore(u.maximum * 2 // 100, now)
                    if u.key in GROUPS[INSTRUMENT_GROUP]:
                        u.gain(u.instrument_mana * 100, now)
                if u.pulse and self.pulse_due(i):
                    for j in foes:
                        if DIST[u.cell][units[j].cell] == 1:
                            amount = u.pulse * u.potency // 100
                            self.queue(Packet(i, j, amount, True, grants_mana=self.pulse_mana))
                if u.regen and u.role not in self.late_regen_roles:
                    u.gain(u.regen * 100 // HZ, now)
                # The attack clock can recharge while mana generation is locked.
                # It cannot bank more than one attack across a stun or a cast.
                if u.charge < SWING and self.can_charge(u):
                    seconds = (now - 1) // HZ
                    tempo = u.tempo + u.timed_tempo + round(u.stacking_speed * 7 * seconds / 100)
                    if u.swift:
                        tempo += round(u.stats.speed * u.swift * min(5, seconds // 2) / 100)
                    if u.flurry:
                        tempo += u.stats.speed * u.potency // 200
                    if u.slowed_until > now:
                        tempo = tempo * 80 // 100
                    u.charge += self.overtime_scale(tempo)
                locked_until = u.lock if u.action_lock is None else u.action_lock
                if u.stun > now or locked_until > now:
                    continue
                dest = self.aim(i, foes, occupied)
                if dest is not None:
                    if self.movement_due(i):
                        moves.setdefault(dest, []).append(i)
                    continue
                if u.target < 0:
                    continue
                if self.ready(i):
                    self.trigger = "cast"
                    self.cast(i, foes)
                    self.trigger = "effect"
                elif u.charge >= SWING:
                    self.trigger = "attack"
                    self.basic(i)
                    self.trigger = "effect"
        if self.late_regen_roles:
            for team in living:
                for i in team:
                    u = units[i]
                    if u.regen and u.role in self.late_regen_roles and u.mana < u.cap:
                        u.gain(u.regen * 100 // HZ, now)
        self.settle_moves(moves)
        if hits := self.pending.pop(now, None):
            self.settle_hits(hits)

    def pulse_due(self, i: int) -> bool:
        return self.now % HZ == 0

    def can_charge(self, u: Unit) -> bool:
        return True

    def movement_due(self, i: int) -> bool:
        return self.now % (HZ // 2) == 1

    def settle_moves(self, moves: dict[int, list[int]]) -> None:
        units = self.units
        for dest, choices in moves.items():
            winner = self.rng.choice(choices) if len(choices) > 1 else choices[0]
            units[winner].cell = dest
            units[winner].action = "move"

    def settle_hits(self, hits: list[Packet]) -> None:
        for hit in hits:
            self.resolve(hit)

    def ready(self, i: int) -> bool:
        u = self.units[i]
        return bool(u.cap and u.mana == u.cap and u.key != 1)


def duel(
    left: tuple[Piece, ...],
    right: tuple[Piece, ...],
    stage: int,
    rng: Random,
    *,
    perks: tuple[Sequence[str], Sequence[str]] = ((), ()),
    neutral_scale: int = 100,
    schedule: tuple[int, ...] = PVP_DAMAGE,
    trial: Trial = CONTROL,
    capture_frames: bool = False,
    equipment: tuple[Equip, ...] = (),
    events: list[Event] | None = None,
    engine: type[Encounter] = Encounter,
    engine_options: dict | None = None,
    maximums: list[int] | None = None,
    shields: list[int] | None = None,
    initial: list[Opening] | None = None,
    health_caps: list[tuple[int, ...]] | None = None,
    damage_log: list[Impact] | None = None,
    contributions: list[Contribution] | None = None,
) -> tuple[int, Skirmish]:
    speed = engine.fighter_percent(stage)
    teams = (
        _side(
            left,
            False,
            stage,
            perks[0],
            100,
            trial.left_speed,
            rng,
            fighter_percent=speed,
            roster=engine.roster,
        ),
        _side(
            right,
            True,
            stage,
            perks[1],
            neutral_scale,
            trial.right_speed,
            rng,
            fighter_percent=speed,
            roster=engine.roster,
        ),
    )
    fight = engine(*teams, rng, equipment, events, **(engine_options or {}))
    timed = []
    for team, chosen in zip(teams, perks, strict=True):
        if chosen:
            augments.after_deployment(team, chosen)
            if not augments.TIMED.isdisjoint(chosen):
                timed.append((team, chosen))
    for u in fight.units:
        if u.crown:
            u.deployment_shield(20, 8 * HZ)
        if u.hand:
            u.sync_hand()
        if u.reactions:
            u.reactions.scale(u)
    fight.damage_log = damage_log
    fight.count_contributions = contributions is not None
    if initial is not None:
        initial.extend(Opening(u.mana, u.cap, u.reach, u.maximum) for u in fight.units)
    frames = [tuple(u.frame() for u in fight.units)] if capture_frames else []
    # Maximum health can change mid-fight. Keep this optional observation
    # separate from the stable replay format and the simulation clock.
    if health_caps is not None:
        health_caps.append(tuple(u.maximum for u in fight.units))
    ticks = 0
    while ticks < fight.limit and all(any(u.hp for u in team) for team in teams):
        ticks += 1
        if timed and ticks % HZ == 0:
            for team, chosen in timed:
                augments.tick(team, chosen, ticks // HZ)
        fight.step(ticks)
        if capture_frames:
            frames.append(tuple(u.frame() for u in fight.units))
        if health_caps is not None:
            health_caps.append(tuple(u.maximum for u in fight.units))
    if maximums is not None:
        maximums.extend(u.maximum for u in fight.units)
    if shields is not None:
        shields.extend(u.shield if u.hp else 0 for u in fight.units)
    if contributions is not None:
        dead = sum(1 << i for i, u in enumerate(fight.units) if not u.hp)
        contributions.extend(
            Contribution(u.casts, (u.victims & dead).bit_count()) for u in fight.units
        )
    return finish(left, right, teams, ticks, frames, schedule[stage])
