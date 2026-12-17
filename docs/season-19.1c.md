# 19.1C 八人赛季实验

这个模式把校准战斗、商店、经济、共享卡池、选秀、解锁、战利品和强化放在同一个 Rust 进程里。普通模拟只需二进制文件，运行期间不加载图片、录像、Python、工作簿或网络服务。旧模式 `run`、`trace`、`compact` 和 `Game::new` 保留原有的 `client-v4` 对局及动作空间。两者使用不同的规则配置和随机流，不能互换回放。

## 运行和复算

在仓库根目录用 PowerShell 运行。常规 Cargo 构建产物在 `target/release`，指定 `CARGO_TARGET_DIR` 时用该目录替换 `target`。

```powershell
cargo build --release --locked
$sim = ".\target\release\s19sim.exe"
& $sim season 19 baseline
& $sim season 19 baseline examples/season-19.1c.json
& $sim season-compact 19 baseline examples/season-19.1c.json | & $sim replay
& $sim season-trace 19 hold | & $sim replay
& $sim bench-season 19 100
& $sim bench-calibrated 19 2000
```

- `season` 返回名次、轮数、操作数和触及备战动作上限的次数。`baseline` 是启发式策略，另有 `random` 和 `hold`。`hold` 仍会执行必须做的选择。每次备战在发放开局奖励后按可用资源设一次上限。按每两金币一次，加上免费刷新，再为棱彩门票预留一倍刷新，另留 64 步用于购买、换位等。上限最低 128 步，策略操作不能追加预算。旧版仍是 32 次。
- `season-compact` 写出动作、观测和结算，`season-trace` 另带战斗逐帧状态。头部保存选项和抽样结果。`replay` 用种子重建，再按记录逐步重算。它会检查头部、每个动作的结果和尾行。复核要求同一套规则与输入。完整回放不应作为决策前可见信息喂给策略。
- `bench-season` 单线程跑无渲染八人局。`bench-calibrated` 跑 8 对 8、无装备、中性配置的战斗。对应旧模式基准是 `bench` 与 `bench-combat`。命令的两个数字参数是首个种子和次数。比较速度时保持构建配置、机器和输入相同，另查 `ticks`、`decisions` 和 `checksum`。
- 单独指定开局、核对伤害、首施时间与命中目标，见[战斗与抗性核对](calibration-19.1c.md)。赛季不接受根据最终胜负反推的开局参数。

### 新局和旧回放

- 新局默认采用 `season-19.1c-v2`。每阶段的基础法球数量、品质和直接散件数量全局共享。每名存活玩家独立开球，具体金币、弈子与装备仍可能不同。迅捷蟹、增幅节拍及个人强化的额外发奖沿用各自的逻辑。
- 已保存的 JSONL 用 `replay` 或 `s19view` 直接读取。头部的 `experiment` 决定规则。原来的 `season-19.1c` 保留每个座位分别抽组合的顺序。精简回放根据动作重建战斗，完整回放还逐帧校验。客户端对照组 `s19sim/4` 保持原样。
- 只有种子和选项时，重跑旧局要保留原策略和输入，并在选项中加入 `"profile":"season-19.1c"`。原先没传配置文件的对局可直接使用[旧版配置](../examples/season-per-seat-v1.json)。同一随机种子按新规则开局，名次可能改变。
- 新回放将指定行保存在 `options.loot_rows`，把四个阶段实际选定的组合行写入 `shared_loot_rows`，无结算的阶段写 `null`。复核会由原始输入重算这些行。策略只能看到已经发放的个人掉落记录，无法从观测提前读取未来组合。

## 选择输入方式

未提供选项文件时，命令行使用 `Config::tables()`。可传 JSON 文件，或用 `-` 从标准输入读取。[示例](../examples/season-19.1c.json)固定了增幅节拍、三轮强化档位、两名玩家的部分选择、一次骰子和金蛋结果。未写出的座位按相同公共档位独立选择。

| 输入 | 行为 |
| --- | --- |
| `{"sampling":"tables"}` | 由 [sampling.rs](../src/season/sampling.rs) 为未知的开场奇遇、强化档位和高额掉落轮次抽样。固定选择限制抽样空间。 |
| `{}` 或 `{"sampling":"recorded"}` | 与 `Config::default()` 相同，用于局部实验。省略奇遇即不开启奇遇。未提供档位或选择时，不自动给出强化，奇遇强制的档位除外。前两阶段按归档抽掉落，第 3、4 阶段需提供掉落行。 |
| `encounter`、`collab` | 分别是归档奇遇行 1 至 25、合作组合下标 0 至 39。未指定合作组合时，在 40 组中均匀抽样。 |
| `tiers`、`seats` | 三项档位取 `silver`、`gold` 或 `prismatic`。最多八个座位，按从 0 开始的座位号排列。`picks` 固定三轮卡片数字 ID，`null` 留空。 |
| `slots`、`draft_rows` | 从阶段 2 开始。2 至 4 阶段允许 9、11、13 格，后续允许 9、13 格，默认 9。选秀先确定类别，再放物品，按血量和强化调整挑选顺序。数量分布与位置随机性仍待实测。 |
| `loot_rows`、`beat_drop_row` | 逐阶段指定实际组合行，或为奇遇 8 指定 56 至 71 的一行。指定组合应用于整局的同一阶段，法球内容仍按座位分别抽。 |
| `gold_subscription`、`scuttle_waves` | 奇遇 13 可覆盖阶段 2 至 7 的金额。奇遇 25 可指定每一波中立单位的格号、血量、护甲与魔抗。未指定时使用被动目标近似面板。 |

[座位配置](../src/season/lobby.rs)还接受两名本命、娑娜客串、唱片 A/B 面、聚光灯、四路混音分配和部分特定强化结果。`picks`、`packs` 各含三项，`bias` 含两项，未观测位置用 `null`。未写的个人参数取默认值。`sampling=tables` 要求三轮档位能由同一格局产生。对不符合常规抽样假设的实录，用 `recorded`，并保留观测依据。

### 强化的抽取与实录

- [候选池](../src/game/offers.rs)在选择前记录生命、可用金币、在场羁绊、持有副本、装备等信息。[72 项条件](../src/season/requirements.rs)按阶段判断。本轮重抽沿用这份状态。拥有的低星副本包括备战席，同羁绊按不同单位计算，K/DA 用星级。经理组合和部分阈值是对归档文字的解释。已记录的选择代表当时确实看到了该选项。
- 68、69 降低下一轮个人档位，191 升高下一轮。随机赠送的强化不占下一轮，且不会再赠送一个随机强化。可用 `seats[i].bonus_augment` 记录这项结果，必须同时指定唯一可发放相应档位的来源。178 的旧字段 `bonus_gold` 继续可用，两者互斥。
- [克隆抽取](../src/season/cloning.rs)对照 [TFTFlow](https://tftflow.com/tables/set19/cloning) 和 [19.1B 表](https://tft-boost.net/tierlist/set-19/cloning)。按不同英雄抽样，至少有三个未三星身份时排除三星。三个或更多候选采用 90% 三选最低费、10% 均匀抽一个。候选不足时按抽中者费用返金。恰有三个候选时的概率有资料分歧。
- 混沌召唤在 `tables` 中采用 [19.1 九项表](https://www.littlebuddybot.com/en/19.1/call-to-chaos/)，九项等概率。可用 `seats[i].chaos` 覆盖。局部模式未指定结果时保留待处理标记。缺少可靠面板的魔像奖励仍需实录。

### 崔斯特的商店奖励

- [判定](../src/season/hands.rs)取玩家对战开始时剩下的商店格。本轮自然刷新和主动刷新都算，锁店而没有再次刷新时不发奖。普通牌型看同费数量，七费连号遇到空格会中断。特殊牌型优先，一个座位一场只发一次。空商店暂按无奖处理。
- 三条按 75%、20%、5% 选择三、四、五费。[Riot 的 19.1 中期调整](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/)把四条的两种奖改成三费加四费、6 金币，第三种为散件。五条区分首次和后续，三个近似等概率的选项按各三分之一处理。参考 [19.1 表](https://www.littlebuddybot.com/en/19.1/twisted-fate/)、[同费与特殊牌型](https://www.tftclimb.com/en/cheatsheet/tft-twisted-fate)和[判定顺序说明](https://mobalytics.gg/tft/guides/set-19-twisted-fate-hands-loot-table)。后者是更新版本，只用来辅助判断优先级。首次标记暂只统计普通五条。
- 观察字段 `last_hand` 保留最近一次已结算的牌型和结果。`five_paid` 表示普通五条已发过。弈子奖励等到战后按库存发，库存不足时保留。5 张崔斯特触发的四星面板缺少锁版证据，单独记录为 `four_star:86`，避免向卡池多返副本。

### 商店与备战席条件

- [四喜临门](../src/game/special_shop.rs)给 16 金币，另开只买一次的二星四费商店。暂用 5 个不同候选、每个 12 金币。每格先从公共卡池保留 3 张，买走一个后归还其余库存，也可放弃。普通商店和刷新状态保持原样。
- [格位](../src/game/bench.rs)只在远征尚未完成或持有潘朵拉的备战席时启用。备战席中弈子的第三个字段为负数，左到右依次为 `-1` 到 `-9`。买卖和上场操作仍按数组索引执行。新到弈子先补左侧空缺。换位动作会保留空格，已占用时两者互换。潘朵拉仅换最右三个实际格位，保留星级和可携带装备，优先限定不同身份，同费库存不足则不换。
- [远征](https://tft-boost.net/tierlist/set-19/expedition)在备战开始时检查最右一格，按出售价值累计到 33 金币后停止，返还装备和公共库存。奖励 15 金币、两个五费、基础装备锻造器和杰作升级。空格不会从其他位置补扣。选择时点、价值算法和奖励表仍需同版实录。
- [羁绊天梯](https://lolchess.gg/rewards/set19/trait-ladder?hl=en)暂按每场玩家对战前进最多一档，门槛从 2 到 9，再到 13、14。计入生效的合奏和按星级生效的 K/DA。第 9 和 13 档有来源分歧，采用[两张表](https://tft-boost.net/tierlist/set-19/trait-ladder)共同支持的 10、15 金币。第 8 档按 4 比 3 抽取。舞蹈派对按开场不同编舞师计数，胜利时每位存活普通弈子各抽一次。征战之路累计对真人席位的战斗结算伤害，不计镜像和野怪，到 80 时按[奖励表](https://tft-boost.net/tierlist/set-19/warpath)提供一个二星四费、三个五费和两个成装锻造器。部分来源标 19.1B，实际掉落仍待核实。
- [金锅铲冠冕](https://tft.tools/info/augments)在第 82 项的第三回合发放。第 62、76 项给指定二星棋子，按完整星级保留 3 张库存。第 139、162 项同时发放金币和三星一费或两枚纹章。

## 策略接口

从 `Game::season(seed, config)` 开始。每步先取 `ready()` 中的座位，再调用 `legal(seat)` 与 `observation(seat)`。按座位顺序交给 `step(actions, Capture::None)`。程序以当步的合法动作列表为准。观测的 `season` 字段包含该玩家的装备、奖励、选项、任务、历史和收入分项。装备背包索引和棋子数组索引可因合成、交换而变化。

| 动作 | 效果 |
| --- | --- |
| 497 至 504，508 至 512 | 选秀从当前剩余的前八项或后五项选择。 |
| 505 至 507，514 至 516 | 选择强化、重抽对应槽位。已指定的实录选择不可重抽。 |
| 513 | 购买作曲家当前可见的乐器。 |
| 520 至 524 | 选择锻造器或其他待决物品。 |
| 525、526、527 | 兑现、保留、切换真实伤害唱片面。 |
| 528 至 532 | 娑娜选择心之钢、离子火花、K/DA、五杀乐队或真实伤害。 |
| 540 至 544、545 | 买下四喜临门对应槽位，或放弃所有候选。 |
| `810 + j`、`838 + j` | 把当前上场数组第 `j` 项设为第一或第二本命。 |
| 866、`867 + 3*j + k` | 出售巴德的收集物换经验，或用杰作升级指定另一件可用装备。 |
| `1000 + 28*n + j` | 把背包第 `n` 件用于上场数组第 `j` 项。 |
| `21000 + 9*i + s` | 有备战席格位效果时，把备战席数组第 `i` 项移到第 `s` 格，`s` 从 0 到 8。 |

## 规则与可核对范围

| 模块 | Rust 的行为 | 仍需核验 |
| --- | --- | --- |
| [经济](../src/season/economy.rs) | 常规利息每 10 金 1，默认封顶 5。连胜或连败 2 至 4 轮加 1，5 轮加 2，6 轮及以上加 3。2-2 基础 4，其他常规结算 5。利息上限、返利、订阅和额外经验另计。 | 第一阶段及选秀单列，3-3 返利包含进入该轮的利息。返利取整和精确到账时刻仍需核对。 |
| [物品](../src/season/items.rs) | 174 项索引，十种散件共 55 种无序配方。装备、消耗品、升级、纹章和选择器按不同入口处理。操作后检查格数、组件与适用条件。 | 窃贼手套与推荐装备池、随机重铸分布、重复成装限制、消耗品时机仍有近似。 |
| [强化](../src/season/catalog.rs) | 350 个锁版 ID。`catalog` 可查稀有度、阶段、互斥、`combat`、`grant`、`hook`、`schedule` 和专门事件 `event_ids`。一个强化可有多个入口。 | 两个合成局面下，抽取和重抽合计能覆盖全部 350 项。正式抽取权重、隐含条件和每项触发时点仍需验证。 |
| [商店与解锁](../src/season/quests.rs) | 玛尔扎哈上场后，刷新时按玩家等级的费用分布抽一个乐器档，遇到已购档暂不补抽。按 1 至 5 金对应费用购买，乐器持有至本局结束。五档齐备且累计 60,000 点对应伤害后检查解锁。海之歌的摆放乐器另行计算。 | 乐器出现概率、是否补抽和位置决策尚待验证。自动摆放按覆盖不同友军最多、再按本方格号排序。参照[作曲家](https://tftez.gg/zh/traits/composer/)。 |
| [结算](../src/season/payouts.rs) | 真实伤害 A 面按每击杀 4、获胜加 20 计，B 面按连败累积，胜利扣当前余额的 20%。累计所得和剩余余额分开。另有 19 档高能流行、8 个 8 比特分数门槛和离子火花奖励。 | 兑现、助攻分配、同轮越过多档的顺序和奖励掉率属可测试假设。300 档争议项按 [tftez](https://tftez.gg/info/true-damage-cashouts/) 与 [TFTClimb](https://www.tftclimb.com/en/cheatsheet/tft-true-damage) 的 7 金，记录 [TFT Flow](https://tftflow.com/tables/set19/true-damage) 的 1 金分歧。 |
| [巡演](../src/season/tours.rs)与[召唤物](../src/combat/entities.rs) | 本命、客串、任务、雕像、偶像、分身等按条件运作，召唤物追加独立索引。 | 恢复归属、默认面板、出生位置、额外单位独存时的结算、晚期 PvE 与烧血仍需实录。普通野怪使用替代阵容，迅捷蟹是被动目标。 |

`pending_rewards` 记录无法直接结算的事件，`draws` 与 `overflow` 可含等待库存或空位的奖励。`capped` 非零意味着本次模拟至少有一次备战达到程序上限。比较学习曲线时应把这些情况单独统计。

## 概率、版本和证据

`catalog` 和 `odds` 保留 [原始索引](../src/season/odds.data) 的 184 行，权重单位为百分之一百分点。原始行 `120` 是散件总数为偶数的边际概率，单独列出。23 个查询项中只有 15 个原始合计等于 100%。原表的直接抽样拒绝不完整的分布。`catalog.sampling` 给出下列赛季抽样口径，二者独立可查。

- [奇遇](https://www.tftiq.com/en/tables/encounter-odds)与[强化组合](https://www.tftiq.com/en/tables/augment-odds)有 19.1 日期标记。对照[奇遇明细](https://tftacademy.com/tools/tables/encounter-odds)及[强化明细](https://tftacademy.com/tools/tables/augment-tier-odds)，25 项奇遇和 18 种三轮组合分别用 133、109 张整数票复现显示比例。整数票由公开比例反推，实际服务器抽签方式未知。先按仍有兼容组合的奇遇抽样，再从符合强制档位和观测的组合中抽取一组三轮档位。奇遇互斥参考[公开排除项](https://tftflow.com/tables/set19/encounter-odds)，超级巨星沿用 [Riot 19.1](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) 的每两场发放。
- [增幅节拍](https://tftez.gg/info/beat-drop/)按普通 82%、高额 18% 组合各自子表，16 项精确至千分位。另见 [LoLChess](https://lolchess.gg/rewards/set19/beat-drop?hl=en)。不同四费或五费的指定礼包在备战区满时延迟发放并保留已抽身份。
- [19.1C 回合掉落](https://tftez.gg/info/rounds-loot/)给出 4 个阶段的普通和高额子表。高额阶段数 0 至 4 的细分值为 63%、30%、5.8%、1%、0.2%，交叉参照 [19.1B 掉落说明](https://tft-boost.net/tierlist/loot-orbs)。模型在同一数量的阶段子集中等概率选择高额阶段，已知组合会限制可选范围。服务器的具体抽样过程仍待核对。
- [Riot 的法球分配说明](https://teamfighttactics.leagueoflegends.com/en-gb/news/game-updates/teamfight-tactics-patch-14-5-notes/)与 [19.1 掉落表](https://www.littlebuddybot.com/zh/19.1/loot-distribution/)支持全局共享数量和品质、个人分别开球。v2 每阶段用独立随机流选一行，按[基础奖励表](https://tftez.gg/info/loot-orbs/)分别开球。第 1 阶段的奖励仍合并到 1-4，第 2 至 4 阶段在 2-7、3-7、4-7 结算。尚未模拟按每只野怪死亡时点发奖，散件总量边际表只用于对照。
- [订阅](https://www.tftclimb.com/en/cheatsheet/tft-gold-subscription)、[迅捷蟹](https://tftez.gg/info/scuttle-party/)、[魔法骰子](https://tftflow.com/tables/set19/magic-roll)、[卡包](https://tftflow.com/tables/set19/booster-box)、[金蛋](https://tftacademy.com/tools/tables/the-golden-egg)和[混沌召唤](https://tftacademy.com/tools/tables/call-to-chaos)的跨版本资料存在差异。动态网页会更新，重跑只读取编译进程序的参数。

## 复现检查

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --profile training
```

可选 `training` 构建开启 ThinLTO 并使用一个代码生成单元，适合重复无渲染测算。测试含条件抽样、目标换边、数值分段、延迟奖励、八人库存守恒、显式选项校验、改写回放拒绝和带帧与无帧结果对照。独立胜负、站位、首施和实际伤害仍需从未参加过校准的同版本对局检验。
