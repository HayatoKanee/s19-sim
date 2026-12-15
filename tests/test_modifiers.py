"""Numerical invariants for observed items and team effects, including negative controls."""

import unittest
from random import Random

from s19sim import Piece, augments
from s19sim.duel import HZ, Packet, _side
from s19sim.forecast import forecast
from s19sim.gear import ITEMS, Equip
from s19sim.ordered import ClientEncounter, duel_client
from s19sim.parameters import Role
from s19sim.probe import probe
from s19sim.validation.freeze import simulate
from s19sim.validation.opening_check import GEAR

LINEUP = (Piece(21, 1, 3), Piece(14, 1, 4), Piece(26, 1, 7), Piece(13, 1, 22))
ROW = {
    "id": "case",
    "round": "4-1",
    "patch": "19.1C",
    "left": [[21, 1, 3], [14, 1, 4], [26, 1, 7], [13, 1, 22]],
    "right": [[4, 1, 1], [38, 2, 25]],
    "gear": [],
}


def side(choices=(), reverse=False, lineup=LINEUP):
    return _side(
        lineup, reverse, 4, choices, 100, frozenset(), Random(1), roster=ClientEncounter.roster
    )


def fight(*loadout, perks=()):
    gear = tuple(Equip(0, 0, item) for item in loadout)
    return ClientEncounter(
        side(perks, lineup=LINEUP[:1]), side((), True, LINEUP[:1]), Random(2), gear
    )


class RecordedAugments(unittest.TestCase):
    def test_two_orientations_and_isolation(self):
        for mirror in (False, True):
            plain = side(reverse=mirror)
            team = side(("boxing_lessons", "group_hug"), mirror)
            self.assertEqual([u.hp - v.hp for u, v in zip(team, plain)], [60] * 4)
            self.assertEqual(team[0].guard - plain[0].guard, 7)
            self.assertEqual(team[3].guard, plain[3].guard)
            self.assertEqual(team[0].resist - plain[0].resist, 7)
            self.assertEqual(side(("group_hug_ii",), mirror)[0].guard - plain[0].guard, 10)
            self.assertEqual(side(("boxing_lessons",), mirror, LINEUP[2:])[0].hp, plain[2].hp)

    def test_back_row_uses_final_hp_including_gear(self):
        for mirror in (False, True):
            team = side(reverse=mirror)
            team[3].equip("belt", 0)
            augments.after_deployment(team, ("glass_cannon_ii",))
            self.assertEqual(team[3].hp, team[3].maximum * 80 // 100)
            self.assertEqual(team[3].amp, 125)
            self.assertEqual(team[2].hp, team[2].maximum)
            self.assertEqual(team[2].amp, 100)

    def test_timed_bonuses_use_deltas(self):
        choices = ("ascension", "espresso", "cry_me_a_river")
        u = side(choices)[0]
        start = (u.amp, u.regen, u.tempo)
        for second in range(1, 12):
            augments.tick([u], choices, second)
        self.assertEqual((u.amp, u.regen, u.tempo), start)
        for second in range(12, 30):
            augments.tick([u], choices, second)
        self.assertEqual(u.amp, start[0] + 35)
        self.assertEqual(u.regen, start[1] + 2)
        self.assertEqual(u.tempo, side()[0].tempo + round(u.stats.speed * 0.3))
        unit = side(("focused_fire",))[0]
        for second in range(1, 11):
            augments.tick([unit], ("focused_fire",), second)
        self.assertEqual(unit.damage_bonus, 18)

    def test_unique_unlocks_and_starting_stats(self):
        lineup = (Piece(16, 1, 1), Piece(16, 2, 3), Piece(24, 1, 7))
        plain = side(lineup=lineup)[0]
        bonus = side(("rare_collection", "tons_of_stats"), lineup=lineup)[0]
        self.assertEqual(bonus.hp - plain.hp, 2 * 40 + 44)
        self.assertEqual(bonus.guard - plain.guard, 4)
        self.assertEqual(bonus.tempo - plain.tempo, round(plain.stats.speed * 0.1))
        self.assertEqual(bonus.mana - plain.mana, 4)
        self.assertEqual(bonus.potency - plain.potency, 4)
        self.assertEqual(bonus.damage_bonus - plain.damage_bonus, 4)

    def test_plot_armor_only_crosses_once(self):
        scene = fight(perks=("plot_armor",))
        a, b = scene.units
        self.assertEqual(a.guard - b.guard, 10)
        a.hp = a.maximum // 2 + 1
        scene.resolve(Packet(1, 0, 1, False))
        self.assertEqual(a.guard - b.guard, 10)
        for _ in range(2):
            scene.resolve(Packet(1, 0, 1, False))
            self.assertEqual(a.guard - b.guard, 40)

    def test_missing_empty_and_rejected_inputs(self):
        result = forecast(dict(ROW, right_augments=[]), seeds=1)["cases"][0]
        self.assertEqual(result["augments"], {"left": None, "right": []})
        for choice in (
            None,
            "vigor",
            [{}],
            ["unrecorded"],
            ["focus"] * 2,
            list(augments.COMBAT[:4]),
        ):
            with self.subTest(choice=choice), self.assertRaises(ValueError):
                forecast(dict(ROW, left_augments=choice), seeds=1)
        with self.assertRaises(ValueError):
            probe([dict(ROW, right_augments=["vigor"])], 1, model="roles-v3")

    def test_forecast_uses_augments_before_any_labels(self):
        row = dict(
            ROW,
            left_augments=["group_hug", "glass_cannon"],
            right_augments=["boxing_lessons", "haste"],
        )
        case = forecast(row, 15)["cases"][0]
        self.assertEqual(case, forecast(dict(row, observed={"signed": 7}), 15)["cases"][0])
        counts = {}
        for seed in range(15):
            d, _ = duel_client(
                LINEUP,
                tuple(Piece(*p) for p in row["right"]),
                4,
                Random(seed),
                perks=augments.recorded_augments(row),
            )
            counts[d] = counts.get(d, 0) + 1
        recorded = probe([row], 15, model="client", opening_only=True)["cases"][0]
        self.assertEqual(counts, recorded["signed_counts"])
        self.assertEqual(case["wins"], sum(n for d, n in counts.items() if d > 0))
        frozen = simulate(row, "nearby", 2, 1)
        before = simulate(ROW, "nearby", 2, 1)
        self.assertGreater(frozen["trace"][0][0][-1][-1], before["trace"][0][0][-1][-1])
        self.assertLess(frozen["trace"][0][0][3][0], before["trace"][0][0][3][0])


class RecordedItems(unittest.TestCase):
    def test_projection_has_only_supported_effects(self):
        self.assertLessEqual(set(GEAR.values()), ITEMS.keys())
        self.assertEqual(GEAR["DA_Component_BFSword"], "sword")
        self.assertEqual(fight("sword").units[0].damage_bonus, 10)

    def test_adaptive_roles_and_health_percent(self):
        a, b = side()[:2]
        tank = fight("adaptive").units[0]
        self.assertEqual((tank.guard - a.guard, tank.resist - a.resist), (30, 50))
        stats = (b.potency, b.damage_bonus, b.guard, b.resist)
        b.equip("adaptive", 0)
        self.assertEqual(
            (b.potency, b.damage_bonus, b.guard, b.resist),
            (stats[0] + 10, stats[1] + 10, stats[2], stats[3] + 20),
        )
        for gear in (("belt", "warmog"), ("warmog", "belt")):
            measured = fight(*gear).units[0]
            self.assertEqual(measured.maximum, (a.maximum + 700) * 118 // 100)

    def test_archangel_and_quicksilver_expire_on_their_own_clock(self):
        scene = fight("quicksilver", "archangel")
        u = scene.units[0]
        u.lock = 60 * HZ  # Suppress the unit’s own attack speed spell.
        old = (u.tempo, u.potency)
        for t in range(1, 5 * HZ + 1):
            scene.step(t)
            self.assertEqual(u.potency, old[1] + (20 if t == 5 * HZ else 0))
        self.assertEqual(u.tempo, old[0] + 5 * round(u.stats.speed * 0.03))
        scene.now = 18 * HZ - 1
        scene.resolve(Packet(1, 0, 1, False, stun=2, slow=2))
        self.assertEqual((u.stun, u.slowed_until), (0, 0))
        scene.now += 1
        scene.resolve(Packet(1, 0, 1, False, stun=2, slow=2))
        self.assertEqual((u.stun, u.slowed_until), (scene.now + 2, scene.now + 2))

    def test_extra_precision_and_nashor_mana(self):
        for gear in (("infinity", "gauntlet"), ("gauntlet", "infinity")):
            scene = fight(*gear, "nashor")
            u = scene.units[0]
            self.assertEqual((u.spell_crit, u.crit_damage), (True, 150))
            u.mana, u.target, u.crit = 0, 1, 100
            scene.basic(0)
            self.assertEqual(u.mana, 14)
            u.mana, u.crit = 0, 0
            scene.basic(0)
            self.assertEqual(u.mana, 12)

    def test_resistance_changes_do_not_stack_or_shorten(self):
        scene = fight("last_whisper", "void_staff")
        a, b = scene.units
        scene.damage_log = []
        for t in (1, 2):
            scene.now = t
            scene.resolve(Packet(0, 1, 20, False))
            self.assertEqual(scene.damage_log[-1].resistance, b.guard * 70 // 100)
        self.assertEqual((b.sunder_until, b.shred_until), (2 + 3 * HZ, 2 + 5 * HZ))
        a.void_staff = a.last_whisper = False
        scene.now = 3
        scene.resolve(Packet(0, 1, 20, True, shred=True))
        self.assertEqual(b.shred_until, 2 + 5 * HZ)
        self.assertEqual(scene.damage_log[-1].resistance, b.resist * 70 // 100)
        scene.now = b.shred_until
        scene.resolve(Packet(0, 1, 20, True))
        self.assertEqual(scene.damage_log[-1].resistance, b.resist)

    def test_steadfast_boundary_and_tank_only_amp(self):
        scene = fight("giant_slayer")
        b = scene.units[1]
        b.role = Role.TANK
        b.equip("steadfast", 0)
        scene.damage_log = []
        for hp in (b.maximum // 2 + 1, b.maximum // 2):
            b.hp = hp
            scene.resolve(Packet(0, 1, 100, False))
        self.assertGreater(scene.damage_log[1].mitigated, scene.damage_log[0].mitigated)
        self.assertEqual(scene.damage_log[0].amplified, 130)
        b.role = side()[1].role
        scene.resolve(Packet(0, 1, 100, False))
        self.assertEqual(scene.damage_log[2].amplified, 115)


class DeploymentInteractions(unittest.TestCase):
    def test_rolled_items_are_explicit_and_complete(self):
        gear = [{"side": "left", "cell": 3, "item": name} for name in ("thief", "bow", "rageblade")]
        for cases in (gear[:2], [*gear[:2], {**gear[-1], "second": 1}]):
            with self.assertRaisesRegex(ValueError, "thief"):
                forecast(dict(ROW, gear=cases), 1)
        self.assertEqual(forecast(dict(ROW, gear=gear), 1)["cases"][0]["seeds"], 1)

    def test_opening_shield_expiry_does_not_remove_vow(self):
        scene = fight("crownguard", "vow")
        u = scene.units[0]
        u.deployment_shield(20, 8 * HZ)
        self.assertEqual(u.shield, u.maximum // 5 * 120 // 100)
        scene.resolve(Packet(1, 0, 20, False))
        self.assertEqual(u.temporary_shield, u.shield)
        u.hp = u.maximum // 4
        scene.resolve(Packet(1, 0, 10, False))
        self.assertGreater(u.reserved_shield, 0)
        scene.step(8 * HZ - 1)
        self.assertGreater(u.shield, u.reserved_shield)
        scene.step(8 * HZ)
        self.assertEqual(u.shield, u.reserved_shield)
        self.assertGreater(u.shield, 0)

    def test_dragon_healing_and_double_stoneplate(self):
        scene = fight("dragon_claw", "stoneplate", "stoneplate")
        u, v = scene.units
        self.assertEqual(u.maximum, (side()[0].hp + 200) * 106 // 100)
        start = u.hp = u.maximum - 150
        scene.step(1)
        self.assertEqual(u.hp, start)
        scene.step(2 * HZ)
        self.assertEqual(u.hp, start + u.maximum // 40)
        v.target = 0
        scene.damage_log = []
        scene.resolve(Packet(1, 0, 20, False))
        self.assertEqual(scene.damage_log[-1].resistance, u.guard + 20)

    def test_hand_bonus_does_not_accumulate_and_gunblade_respects_missing_health(self):
        scene = fight("hand", "gunblade")
        u = scene.units[0]
        self.assertEqual(u.damage_bonus, 56)
        u.hp = 10
        u.sync_hand()
        u.sync_hand()
        self.assertEqual(u.damage_bonus, 38)
        scene.resolve(Packet(0, 1, 100, False))
        self.assertEqual(u.hp, 10 + u.dealt * 39 // 100 + u.dealt // 5)


class OpeningScenarios(unittest.TestCase):
    def test_ranges_include_baseline_and_flip_without_assigning_weights(self):
        row = dict(
            ROW,
            scenarios=[
                {"name": "Reversed", "changes": {"left": ROW["right"], "right": ROW["left"]}},
                {"name": "Vigor", "changes": {"right_augments": ["vigor"]}},
            ],
        )
        base = forecast(ROW, 20)["cases"][0]
        left = forecast(row, 20)["cases"][0]
        right = forecast(row, 20, side="right")["cases"][0]
        self.assertEqual(left["win_rate"], base["win_rate"])
        choices = left["scenarios"]
        self.assertTrue(choices["majority_changes"])
        self.assertEqual(choices["win_rate_range"], right["scenarios"]["loss_rate_range"])
        self.assertEqual(
            choices["expected_hp_loss_range"], right["scenarios"]["expected_opponent_hp_loss_range"]
        )
        self.assertEqual(left["seeds"], 20)
        self.assertEqual(len(choices["alternatives"]), 2)
        self.assertEqual(
            choices["alternatives"][1]["win_rate"],
            forecast(dict(ROW, right_augments=["vigor"]), 20)["cases"][0]["win_rate"],
        )

    def test_cannot_replace_round_or_inject_outcomes(self):
        for changes in (
            {"observed": {"winner": "right"}},
            {"round": "3-1"},
            {"patch": "19.1B"},
            {"gear": [{"second": 1}]},
            {"scenarios": []},
            {},
        ):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                forecast(dict(ROW, scenarios=[{"name": "x", "changes": changes}]), 1)
        option = {"name": "x", "changes": {"right_augments": ["armor"]}}
        with self.assertRaises(ValueError):
            forecast(dict(ROW, scenarios=[option, option]), 1)
