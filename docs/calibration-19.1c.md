# 19.1C 开局战斗与抗性核对

**校准版 `calibrated` 支持在 Rust 中显式输入本命、乐器、具名装备与部分战斗强化。** 默认 `run`、`Game::new` 和旧回放继续使用 `client-v4`。[八人赛季实验](season-19.1c.md)用 `season` 或 `Game::season` 显式开启，单场与赛季共用 `calibrated`。两者共用数值引擎，所有图片、录像识别、人工标签和工作簿均留在模拟之外。19.1C 是本项目的目标版本，目录与录像的补丁归属仍需逐份判断。

## 直接运行

从仓库根目录运行下列命令。项目自带工具链的用法见 [Rust 运行说明](rust.md)。

```powershell
cargo build --release --locked
$sim = '.\target\release\s19sim.exe'
& $sim sample calibrated examples/bias-and-instruments.json
& $sim explain-damage calibrated examples/resistance.json 0 |
    ConvertFrom-Json | ForEach-Object { $_.hits } |
    Where-Object { $_.penetration_pct -gt 0 } |
    Select-Object -First 6 tick,source,target,school,before_defense,resistance,reduction_pct,penetration_pct,effective_resistance,absorbed,hp_lost
```

[8 对 8 本命与乐器](../examples/bias-and-instruments.json)和[双抗与护盾](../examples/resistance.json)是合成用例。阵容特意选在对规则变化敏感的区间。例子没有真人胜负标签。

| 命令 | 输入与返回 |
| --- | --- |
| `sample MODEL INPUT` | 每个开局使用种子 0 至 `seeds - 1`，输出左胜、平局、右胜、总 tick 数和结算值之和。平均秒数等于总 tick 数除以场数再除以 4。 |
| `measure MODEL INPUT` | 每局一行，依次包含带符号结算、时长、逐帧状态、施法记录、攻击和技能的命中记录。 |
| `explain-damage MODEL INPUT SEED` | 指定一个有效种子，每开局一行 JSON，含全部伤害结算，含被动和灼烧。场上单位索引从 0 开始，先左队再右队，沿用输入顺序。 |
| `branches MODEL INPUT` | 每局一行。分别列出首攻、首施的目标、时间分布、未发动次数及命中对象。每个目标分列普通和暴击飘字次数。 |
| `forecast MODEL INPUT NEWFILE` | 仅接收开局，预测写入新文件并输出内容 SHA-256。已存在的文件不会被覆盖。 |
| `assess NEWFILE SHA256 LABELS` | 先核验预测摘要，再读取独立标签并分组评分。摘要只能检测内容变化，真实盲测还依赖登记和观测先后顺序。 |

可用模型为 `client-v4`、`approach`、`cadence`、`calibrated`。每一帧为 250 ms。库调用可用 [Battle::resolve_opening](../src/combat.rs) 仅保留结算，以及 `Battle::measure` 或 `Battle::explain_damage` 采集明细。使用相同的棋子顺序、配置和起始随机状态。普通训练调用 `Game::step(..., Capture::None)`。库侧需要自行保证棋子与装备输入合法，命令行入口执行完整的开局结构校验。

## 抗性如何计算

按 [伤害模块](../src/combat/defense.rs)、[命中模块](../src/combat/hits.rs) 和 [边界测试](../src/combat/defense_tests.rs) 核对。以下是本项目的可执行口径。一般公式可参照 [TFTnumbers 的抗性说明](https://www.tftnumbers.com/wiki/armor-and-magic-resist)。[叠加资料汇总](https://tftsense.gg/study-hall/tft-durability-damage-amp/)也指出缺少官方给出的完整叠加公式。

1. 读取伤害类型。物理取目标护甲，魔法取魔抗。加入开战属性、存活光环、装备和被集火时的额外双抗。石像鬼按同一批次开始时仍存活且正指向该目标的单位数计算。
2. 处理共享击碎。同类来源只生效一次。[最后的轻语](https://tftez.gg/zh/items/last-whisper/) 为 30% 护甲击碎，持续 3 秒。[虚空之杖](https://tftez.gg/zh/items/void-staff/) 为 30% 魔抗击碎，持续 5 秒。命中能刷新。薄暮法袍、离子火花取两格范围内存活的敌方携带者。校准版轻语取本次命中前的护甲，后续伤害可立即利用击碎。虚空之杖暂按触发本次就生效。光明版的持续时间单独处理。
3. 按攻击者、技能和伤害类型计算个人穿透，保留至最终伤害取整。[伊芙琳](https://tftez.gg/zh/champions/evelynn/) 的主动魔法穿透 40%，[泽丽](https://tftez.gg/zh/champions/zeri/) 每道物理激光穿透 35%，[本命永恩](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) 的施法按对应类型穿透 30%。个人穿透不会改写敌人的面板。
4. 令 `R = max(0, 对应抗性) × (1 − 击碎率) × (1 − 穿透率)`。令 `D` 为应用增伤等修正后的伤害。物理和魔法显示值取 `max(1, floor(D × 100 ÷ (100 + R) × (1 − 减伤率) − 固定格挡))`。凯南固定格挡在百分比之后，妮蔻、卢锡安和玛尔扎哈同次施法的密集连击按同一接收者首次扣除，间隔大于 250 ms 重新判断。校准版保留万分之一点抗性精度。旧模型仍逐步取整，`cadence` 还保留跨次的小数伤害余量。无样本证明可以产生负抗性。
5. 灼烧和[薇恩](https://tftez.gg/zh/champions/vayne/)强化普攻的真伤单独结算。当前假设它们跳过双抗、百分比减伤、固定格挡和二次增幅。盾先吸收，余量受目标当前生命上限约束。未转移、未延付的逐击满足 `after_defense = absorbed + hp_lost + overkill`。有转移或延付时，右边另加 `transferred` 和 `deferred`，后续扣血单独记账。只有 `hp_lost` 计入攻击者实际伤害。

手算例子中，115 护甲在 30% 击碎与 35% 个人穿透后剩 52.325。6,093 原伤害、无其他减免时结算为 4,000。真伤 350 遇到 180 盾和 100 剩余生命时吸收 180、掉血 100、溢出 70。

### 护卫与双抗光环

[护卫档位](https://tft.ninja/traits/bodyguard)按不同成员的数量计算。校准模式将团队 15 加上 2 / 4 / 6 档成员额外的 22 / 55 / 105，护卫合计获得 37 / 70 / 120 双抗。非成员三档均为 15。未激活为 0。对照旧版的 37 / 55 / 105，高两档各补回 15。

[四人档](https://www.youtube.com/watch?v=ICCgJcBB9Sc&t=948s)和[六人档](https://www.youtube.com/watch?v=ICCgJcBB9Sc&t=2193s)同一局的无装备两星莉莉娅，实际面板分别为 118 和 168。以她的基础 40 加在场奎桑提的 8，再加 70 或 120，正好得到两次读数。录像标题标注 19.1C，两次读数只算一局复盘。

校准模式让[护卫纹章](https://tftez.gg/zh/items/bodyguard-emblem/)计入不同键和存活判断。开战在装备和本命生效后取总护甲与总魔抗，各按 20% 向下取整转为物理与法术加成。战斗中是否随临时双抗变化未知。当前假设最后一位护卫阵亡的这一批命中仍享受光环，下一批移除。纹章转化与光环失效时序有回归测试，尚无对应独立实测。

### 怎样读一条伤害记录

| 字段 | 口径 |
| --- | --- |
| `tick`、`trigger`、`source`、`target` | 结算时刻、触发种类、双方索引。被动没有独立起手帧时忽略 `launched`。 |
| `packet`、`before_defense` | 技能或攻击分段给出的伤害，与施加来源增幅、加时等修正后的伤害。 |
| `packet_fraction_1e4`、`before_defense_fraction_1e6` | 可选非零余数，分别除以 10,000 和 1,000,000 加回对应整数字段。 |
| `critical`、`redirected_from`、`transferred`、`deferred` | 暴击标志、被代挡的原受击者索引、分摊出去的伤害、延付数值。 |
| `school`、`resistance`、`reduction_pct`、`penetration_pct`、`effective_resistance` | 类型、双抗对应项、共享击碎百分数、个人穿透百分数、有效抗性。真伤行的 0 表示跳过。 |
| `durability_sources`、`durability_pct`、`flat_block` | 来源分项、当前相加的百分数、固定格挡。坚定之心高血量时整项 15%，与低血量时的 5% 互斥。 |
| `alternative_damage`、`alternative_delta` | 固定这一次命中的全部其他输入，单独把各减伤的剩余比例相乘后得到的显示值，及其与当前显示值之差。不会反向修改战局。 |
| `displayed`、`after_defense`、`absorbed`、`hp_lost`、`overkill` | 预测飘字、扣盾前结算值、盾吸收量、扣血量、溢出量。 |

同一帧、同次施法和同一接收者的多段数字可能在界面上合并。`same_tick_casts` 保存分段索引、逐段显示值之和和合并后取整的假设值，只供复核。使用 Rust 命令 `s19sim verify-damage examples/resistance.json 128` 以有理数复算每段与分组。`branches` 中一个种子支持某个观察值，仅说明该分支有可能出现。评估仍使用封存的主预测。多来源叠加、击碎首击、真伤与特殊减伤、取整节点和技能命中时序都需要单独录像。减伤相加和连乘有差异的例子是 15% 与 5% 共同作用于抗性后 1,000 点伤害，当前显示 800，连乘显示 807。薇恩的减伤在[锁版归档](https://www.littlebuddybot.com/zh/19.1c/set/#champions-vayne)和动态说明之间有 40% 与 22.22% 的分歧，暂用前者。受击时假设触发这一击先结算，随后开启 2 秒保护，4 秒冷却。伊芙琳按开局前 15 秒及另外 3 名存活友军计减伤。锤石、扎克按汲取和蓄力窗口处理。阿卡丽、莫德凯撒暂用动作锁定时长。这些保护窗口未覆盖所有位移和禁选规则。

## 本命和乐器分别怎样输入

开局用 `patch`、`seeds`、`openings` 三个根字段。棋子是 `[英雄数值键, 星级, 本方格号]`，本方格号为 0 至 27。左右阵容均按本方方向输入。每场要记录 `id`、`video`、`lobby`、`round`、`frame`、`split`、`review`、`limitations` 和 `gear`。首轮 PvP 用 `2-1`。开局的来源和局次必须唯一，不能把同一局拆到不同数据组，也不能重复提交同一局的多个前瞻样本。未知的选择应省略，并写入局限说明。禁止用赛果补猜开局。

下表用左队示范，右队前缀为 `right_`。[校验代码](../src/study/choices.rs)会拒绝未上场、未获资格、同键多副本而指向不明或前后重复的本命。

| 字段 | 输入含义 |
| --- | --- |
| `left_heart_bias` | 第一个本命的英雄键。需至少 3 名不同心之钢成员。 |
| `left_second_bias` | 第二个不同本命。需已指定第一人且至少有 5 名不同成员。 |
| `left_heart_guest` | 明确记录娑娜客串。只有客串且她是本命时才增加个人回蓝。 |
| `left_guest_band` | 娑娜客串 `heartsteel`、`ionic_spark`、`kda`、`pentakill` 或 `true_damage`，与旧字段 `left_heart_guest` 二选一。同一英雄同一羁绊只计一次。 |
| `left_big_solo` | [一枝独秀](https://tft.ninja/augments/big-solo)。需显式选择本命。每位本命额外获得已激活加成的 150%。7 人档暂按 100% + 120% + 150% 计算，叠加顺序仍需实测。 |
| `left_augments` | 至多 3 个不同战斗强化标识。含 `small_squad` 时最多 3 名在场成员提升 125%，按上场棋子数计。仅校准模式支持此项。 |
| `left_health_db` | 两名不同大触打击乐成员的 10 dB 生命配置。0 表示省略。 |
| `left_band` | 作曲家已购买乐器的不同稀有度，整数 1 至 5。玛尔扎哈在场时全队每件获得 3 点法强，他本人获得 6 点。 |
| `left_instruments` | 海之歌棋盘乐器的空格编号。3 人最多 1 格，5 人最多 2 格。开场相邻单位每 3 秒回复 2% 最大生命。成员另获 25% 攻速与 5 点周期法力，5 档为 45% 与 9。重叠覆盖只算一次。 |

[心之钢档位](https://tftez.gg/zh/traits/heartsteel/)中的 7 人效果采用 19.1C 的额外 120%。[Riot 19.2 更新记录](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-2/)给出了 7 人档和小分队调整至 140% 前的各自数值。纹章的队伍减伤 3% 与[纹章本命额外 125%](https://tftez.gg/zh/items/heartsteel-emblem/)分开。后者暂按七项自然成员加成计算。纹章、本命和强化叠加顺序，以及棱彩任务结算仍待核验。旧版记录只保留单一瑟提本命输入。

| 选择键 | 当前校准逻辑 | 尚需证据 |
| --- | --- | --- |
| 3 凯隐 | 存活且降到 70% 血量时变身，额外 35% 魔法伤害 | 禁选时间、附伤的结算基数 |
| 9 瑟提 | 每 4 秒按最大生命 4% 治疗，最多增加 100% | 失血与增幅的曲线 |
| 18 伊泽瑞尔 | 引爆增伤 25%，每第三次扩大到两格 | 邻格分段与取整 |
| 41 奎桑提 | 双抗各加 25，普攻按双抗和的 50% / 75% / 120% 附伤 | 动态双抗取样时点 |
| 51 拉露恩 | 额外五段，分摊按命中时两格内目标，主伤害溢出最多再分两人 | 五段时序及溢出抗性口径 |
| 67 永恩 | 加两次打击，物理或魔法分支只穿对应抗性 | 主目标 60% 的取整与终结斩间隔 |
| 73 厄斐琉斯 | 初始五把飞轮，十五层加成和超远射程，施法后四秒加速 | 十六道分裂弹道、满层当次攻击 |
| 93 娑娜 | 明确客串心之钢后加全队治疗护盾，本命另有 2 / 2 / 30 法力回复。客串 K/DA 时周期回蓝档为 22 / 22 / 92 | 周期与变奏结算顺序 |

[作曲家](https://tftez.gg/zh/traits/composer/)和[玛尔扎哈](https://tftez.gg/zh/champions/malzahar/)的购物状态与海之歌的棋盘格是两套独立输入。单场战斗使用已购乐器，Rust 八人赛季按商店刷新、购买、持有和最强单位伤害累计处理。

## 装备与强化

具名装备按 `{"side":"left","cell":3,"item":"stoneplate"}` 输入，每人最多三项。核对[原有数据](../src/study/gear.data)、[扩展数据](../src/study/extended.data)与[冲突规则](../src/study/gear.rs)。141 个标识对应目录中的 140 种装备和额外的 `promised_vow`。八人赛季另有完整的 174 项[物品索引](../src/season/items.data)，包括散件、消耗品和任务选择器。两套口径不可相加。赌徒 `gambler` 需提供非负整数 `gold`，计算时封顶 30。窃贼手套 `thief` 需另录两件结果。`horn` 只支持一星键 34。海妖之怒按本次攻击前的层数计算，之后普通版每层增加 3.5 个百分点，光明版每层 7 个，后续物理技能也读叠层。装备在主程序中静态编译，`tools.export_gear` 只维护早期那组数据。

`augments` 记录两队徽章证据。只有 `left_augments`、`right_augments` 和明确的选择字段触发效果。战斗标识见 [Augment](../src/study/augments.rs)。用 `catalog` 查看 350 项赛季目录中的 `combat` 字段，包括英雄替换、周期效果和受击被动。没有此字段时按赛季发放、经济或专门事件处理，切勿将整局物品奖励重复写成战斗增益。

### 神器的跨回合效果

`progress[].artifact_gold` 分别记录投机者之刃（每次发起攻击 6%）、金币收集者（成功处决 25%，[热修](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/)）和大亨之铠（满 35 层发 1 金币，此后每 44 帧再发 1 金币）。这部分收入与技能的 `gold_earned` 分列，季赛在战后入账，镜像队不重复领取。投机者的攻速使用开战时存款，战中掉金暂不更新攻速。处决与其他斩杀同时满足时暂算一次收集者机会。

帽子饮品的开局层数用 `left_history.units[].hats` 或右队同名字段提供。参与击杀每次加 1，阵亡后按保留 80% 向下取整，结果可从 `progress[].hats` 读取。移除、重铸或出售暂时清空层数，随原装备留在持有者身上时保留。取整与换人规则仍待实录。

## 复盘的可选状态

| 字段 | 已知时怎样记录 |
| --- | --- |
| `left_level`、`left_spotlight`、`left_idol` | 玩家等级、聚光灯、偶像格。格号用本方视角，格子与星级限制由输入检查器判定。 |
| `left_true_side`、`left_copies` | 唱片面 `a` 或 `b`，以及幻翎分身的开局位置数组。 |
| `left_history` | 参见[历史状态](../src/study/history.rs)。例如累计利息、已打 PvP 场次、热度、按格的击杀叠层、四路混音分配、额外聚光灯、巡演、训练假人或雕像面板。 |
| `gear_events` | 如 `[{"tick":6,"side":"right","cell":6,"item":"vest"}]`。限复盘或开发样本。替换式合成需写明 `replaces`，仅开放[有配方检查的几类](../src/study/timed.rs)。 |

战斗开始后才知道的装备变化和圆环颜色不得写入前瞻预测。真实出场的角色索引保持不变，召唤物在原阵容后追加。贡献、伤害记录和逐帧状态可能包含这些新索引。召唤物的出场格、攻速、默认面板及归属仍需外部实测。有些缺少数值的雕像先用 1 点生命作下界，记录里标记 `estimated_panel`，可用观测面板覆盖。

## 校准与验收边界

- [时间与分段](../src/combat/channels.rs)使用四分之一秒步长。首攻进度、弹道停留、分配次序、部分位移与范围属于待测假设。泽丽的六段分三次横移，按命中时目标和射线复算，间隔与落点仍属近似。日炎改在本帧双方已有的周期治疗与灼烧之后施加，避免遍历顺序偏置。
- [数值修正](../src/study/calibrated.rs)仅在校准模式使用。数值键 0 至 32 的一、二费单位可以输入四星。该能力独立于商店库存与升星条件。部分攻击力来源有冲突，部分技能仍只近似总量。图鉴存在条目不表示已经实现该单位的每条行为。
- [面板测试](../src/study/gear/stat_tests.rs)用[固定样本](../tests/fixtures/stats-19.1c.json)逐项对照 94 个基础面板、7 个英雄强化面板、两个形态和 139 种装备的 348 个静态属性。4 处没有独立暴击率读数。变身时沿用现有蓝量并限制到 90，不把形态表中的 30 当成一次新的出生蓝量。67 的混伤按未取整攻击力拆分，三星基准 130.5，面板显示 131。
- 归档存在星级攻击力冲突。校准面板的一至三星采用 [10](https://www.hexandroll.com/en/champions/set-19/taric/)、[11](https://www.hexandroll.com/en/champions/set-19/varus/)、[52](https://www.hexandroll.com/en/champions/set-19/aurora/)、[56](https://www.hexandroll.com/en/champions/set-19/jinx/) 和 [78](https://www.hexandroll.com/en/champions/set-19/miss-fortune/) 的对照值。10、11 的四星仍依赖归档单源，暂保留 165、135。
- [分段总量测试](../src/combat/amount_tests.rs)逐一取出中性面板下的伤害段、格挡等 180 个数值，并与[归档样本](../tests/fixtures/amounts-19.1c.json)比对。它覆盖 54 组指标，无法推断全部技能的选敌、弹道、蓝锁或实战命中率。
- 目前按[资料中的坦克回蓝口径](https://wiki.leagueoflegends.com/en-us/TFT%3AMana)累计减免前 1% 与减免后 3%，单次封顶 42.5 点。斯维因变身按每半秒一段，保留整秒预算。延迟、回蓝小数与真实蓝条仍有差异。加时从 30 秒开始，攻速和增伤按秒复合增长，另有治疗、护盾和控制时长调整。参考 [Riot 机制说明](https://teamfighttactics.leagueoflegends.com/en-au/news/game-updates/teamfight-tactics-patch-13-22-notes/)与[时序表](https://tftraits.com/cast-timelines/)。
- [镜像压力测试](../src/combat/invariants.rs)逐帧比较两队换边结果，检查存活者占位、伤害账目、无记录运行结果和后续随机序列。它能发现引擎内部偏差，无法代替真实对局标签。
- 独立验收保留开局、预测和观测三个阶段。开发样本只用于调试，复盘样本允许诊断，前瞻样本须先锁开局与预测。移动路径、首施、指定目标、可独立分离伤害和全阵容胜负各有不同覆盖要求。没有合格标签时不报告为达标。
