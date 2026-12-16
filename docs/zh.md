# TFT S19 八人策略模拟器

**欢迎参与。** 不会写代码也可以提交[战斗偏差](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=combat_mismatch.md)或[机制证据](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=rule_evidence.md)。优先征集中后期独立开局、赛季解锁计数的实测证据和单个装备、羁绊、强化的边界样例。请把开局信息和战果分开，保留不确定项，隐藏账号和个人信息。见[贡献指南](../CONTRIBUTING.md)。

支持在开局写入双方的强化，或用 `scenarios` 比较不同的身份、站位、装备和强化假设。省略表示未知，空数组表示已确认无强化。见[完整输入示例](season.md)。[中后期验证](stages.md)列出 15 场抽查中被排除的情况。7 场暂定阵容的胜负预测只对了 5 场，和固定猜左方获胜相同。单独给出幸存者数量后，玩家掉血公式命中 12/14，不代表实战胜率可靠。

命令行默认使用 `client`，固定目标为 **19.1C**。`audit-client` 只读安装目录里的 `TFT/Engine/Build/Build.version`，核对腾讯版构建号 `Shipping.rls-19.1.0.6110175`。该构建可确认主版本 19.1。C 热补丁依据[国服更新公告](https://lol.qq.com/news/detail.shtml?docid=1228742056498266157)、[Riot 更新记录](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/)和录像面板推定，日志保留 `patch_basis=inferred`。客户端升级后，离线目标保持固定。

`run`、`probe`、`calibrate` 和 `audit-rules` 默认使用同一版数值假设。K/DA 第一档按 8% 减蓝。整局参考文件和 `measure` 清单在根对象写 `"patch": "19.1C"`，独立阵容数组在每一行写该字段。缺失、混用或误填其他版本时会中止。旧录像保留原有标签和实验配置。历史 19.1B 得分不能计入 19.1C 验证结果。

Python 接口为兼容旧实验保留原默认值。使用 `from s19sim import CLIENT, Game` 和 `Game(seed=19, profile=CLIENT)`，调用 `play` 时指定 `profile=CLIENT`，调用 `probe`、`calibrate` 和 `audit_rules` 时指定 `model="client"`。

单独核对录像时，可以在 `probe --lineups --opening-only --model client` 或 `calibrate --model client` 后加 `--combat-study combined`。换成 `carry` 可比较施法期间保留普攻进度的影响。见[战斗实验与带盾读数](calibration.md#client-mechanics-studies)。这些实验保留独立标记，不影响默认训练、整局模拟和旧回放。对照开局预测时，战斗中才确认的装备和羁绊选择应另外评分。

```powershell
python -m s19sim audit-client "C:\Program Files (x86)\英雄联盟(26)"
python -m s19sim audit-rules --check
```

用 `python -m s19sim calibrate local/cases.json --seeds 100 --details` 对照战斗录像中的血量和法力，定位首次持续偏差。明细列出种子 0 下每次命中的增伤后数值、抗性、护盾吸收、扣血和溢出。安装 `.[vision]` 后，`measure` 可从本地固定镜头片段读取血条和装备候选。棋子身份需另行确认。详见[输入格式与校验方法](calibration.md)。

首击复核可加 `--casts`，分别检查清蓝、首次命中、实际目标、伤害跳字和血条变化。清蓝只能近似施法时刻。`joint_seeds` 只统计同一次模拟中两个时刻均在 ±0.25 秒内且打中指定对象的次数。可用 `--timing-study fixed` 或 `--timing-study distance` 比较两种延迟假设，默认训练与回放维持原设置。`measure` 输出的 `tracking.cell_suggestions` 只提示疑似错位，不会自动修改阵容。详见[首击输入和计分](calibration.md#first-casts-and-first-contacts)。

用 `python -m s19sim audit-rules --check` 离线检查战斗规则。`roles-v3` 和 `roles-cheaper-v3` 是可选实验版本，分别使用普通和较低的升级经验门槛。新版分开处理同一时刻的伤害与吸血，修正了先处理一方占优的问题。可以在 `observed.opening` 填入开战时的蓝条比例、射程或最大生命值区间，核对阵容是否与录像一致。详见[规则验证与局限](rules.md)。内部测试通过只能说明实现符合这些假设，实战剩余血量仍有误差。

从 1-1 开始跑完整对局可用 `full-match`。需要对照 19.1B 录像中的低经验门槛时，使用 `cheaper-levels`。点击「播放全局」连续查看选秀、野怪、强化、运营和玩家对战。原视角淘汰后会自动转到获胜者。「最终排名」可跳至每个玩家最后一场战斗。

`tactical-v2` 使用 94 个条目的 [19.1 基础数值](fidelity.md#tactical-v2)。双击生成的 HTML，点击棋子可跟踪目标，点击「下次施法」可直接跳帧。蓝条表示法力，青色描边表示护盾，金色底表示施法。技能、回蓝、加时和装备效果属于实验规则。原版回放继续使用 `tactical`。

这个独立 Python 项目用于离线策略实验。每名玩家有自己的商店、金币、经验、棋盘和备战区。八人共用卡池，每名玩家独立解锁。无需启动游戏或登录账号。

## 赛季实验

```sh
python -m s19sim run --profile season --seed 19 --check --trace trial.jsonl --unlock-stats
python -m s19sim view trial.jsonl --round 4-1 --odds-seeds 100 --out trial.html
python -m s19sim run --profile season --seed 19 --games 100 --check --unlock-stats
```

打开回放的「赛季实验」可查看当前决策前的合奏阵容、乐器报价、增益位置和累计计数。八名玩家共享本局合奏组合。用动作 508 购买神秘乐器，价格等于对应费用，另有独立的刷新随机数。出现频率、自动摆放和应援计次都是[待实测的假设](season-trial.md)。实战开局只应用明确提供的乐器格、乐团成员和合奏组合。

`season` 为 32 个门槛都提供了触发路径。100 局基线策略的 800 个座位中，有 22 种自然触发。新增 6 种里，沉醉、珠光贵气、应援和灵感分别有 30、5、1、1 个座位达标。海之歌站位与最强玛尔扎哈的任务只在受控测试中达标。下次对比可用 `--unlock-stats` 检查不同策略的覆盖率。

用 `python -m s19sim odds boards.json --model season --seeds 1000` 测单场。盲测时在 `freeze` 命令中加 `--comparison season`，统一封存 `client` 与 `season` 的预测。在[同一批 7 个暂定开局](stages.md#client-and-season-on-the-same-inputs)上，两个模型的胜负命中均为 5/7，最常见的带方向掉血命中均为 2/7。战后补装备的实验单列，不计入上述结果。

## 纯数值战斗

`client` 从 1-1 开始，使用普通升级门槛。模型分别计算施法、回蓝和命中时间，并按开战格子分配随机数。94 个编号均有数值估计，其中 63 个使用近似值。相同种子可复现，和实战的差距仍需单独测量。

只用开战信息预测时，运行 `python -m s19sim probe boards.json --lineups --opening-only --outcomes --timings --seeds 100`。用 `--equipment` 替换 `--opening-only` 可回放战斗途中装备的变化。分别检查玩家扣血、存活棋子的起始格子、血条区间和精确剩余生命值。[评分说明](combat.md#checking-final-health)中的空值表示没有足够的观测数据。

### 复核旧版实验

用 `python -m s19sim run --profile roles --check` 跑完整八人局。默认无需生成逐帧数据。加上 `--compact --trace numeric.jsonl` 可以只保存决策、战斗结果和排名，再运行 `python -m s19sim replay numeric.jsonl` 复核。低经验门槛版本使用 `roles-cheaper`。

要单独分析开战阵容，使用 `python -m s19sim probe boards.json --lineups --model roles --equipment --timings --seeds 100`。可以加 `--sensitivity` 检查每个棋子移到相邻空格后的结果。[输入格式和误差定义](combat.md#isolated-fights)列出了实验假设。录像中的胜负和伤害只参与评分。

## 运行

需要 Python 3.11 或更新版本。在仓库根目录执行以下命令。日志文件名必须是新的。

```sh
python -m s19sim run --seed 19 --check --trace match.jsonl
python -m s19sim replay match.jsonl
python -m s19sim run --games 100 --seed 19 --policy baseline --opponents random --check
python -m unittest discover -s tests
```

第一条生成一局包含站位和装备的模拟，第二条逐步检查回放。第三条使用默认的 `client` 模式，让 0 号位使用基线策略，对阵七个随机策略。平均名次和前四率只统计 0 号位。所有人的平均名次恒为 4.5。

## 查看模拟胜率

保存一个开局为 `boards.json`。左右各自以靠近对手的一排为第 1 排，棋子依次填写编号、星级、站位。普通一费卡可合成四星，当前四星攻击和技能仍用三星估值。

```json
[{"patch":"19.1C","round":"2-1","left":[[19,1,2],[27,1,14],[27,1,15],[8,1,22]],"right":[[44,1,0],[4,1,1],[41,1,2],[10,1,3]]}]
```

```sh
python -m s19sim odds boards.json --side left --seeds 1000
python -m s19sim odds boards.json --side right --seeds 1000 --out odds.html
```

结果按所选一方统计胜、平、负和平均掉血。平局时双方都扣阶段基础伤害。区间只反映随机种子带来的抽样误差。即使模拟全部获胜，也不能推断真实对局必胜。命令仅读取开局装备，排除后加装备和终局标注。

在 `client` 玩家对战准备阶段，用 `from s19sim import scout_odds` 和 `scout_odds(game.observe(0), seeds=100)` 可以查看面对所有存活对手的逐人结果及等权均值。指定 `opponent=3` 可只看 3 号位。只使用可见棋盘和自己的强化。复盘已知配对时，在 `view` 后加 `--odds-seeds 100`，用双方最终阵容与强化计算。

## 可视化复盘

```sh
python -m s19sim view match.jsonl --round 4-1 --out replay.html
```

用浏览器打开生成的 HTML。点玩家切换视角，点血量曲线跳转回合。界面中的玩家 1 对应代码的 0 号位。

- **准备** 显示本步操作前的状态。用左右键逐步查看。
- **逐轮对照** 在导出时传入 `--reference reference.json` 开启。虚线来自录像，实线为当前模拟玩家。表格固定比较模拟玩家 1。录像记录的是采样时刻，模拟取最后一次准备操作前。各自对局的卡池、操作和对手不同，差值不能单独用于判断战斗公式的准确度。
- **扣血验证** 在玩家战斗的 `fight` 中记录终局时间和敌方存活数。回放会分开显示按录像存活数结算和独立模拟的命中次数。疑似召唤物单独核算。终局血量看不清时标记 `terminal_inferred`，最后一次扣血不计分。
- **固定阵容测试** 按[示例](fidelity.md#lineup-tests)补充 `lineup` 后，运行 `python -m s19sim probe reference.json --seeds 100`。可分别启用 `--attack-counters` 和 `--speed-stacks` 比较普攻计数和攻速叠加的影响。同一阵容重复一百个种子仍只算一场实战样本。
- **战斗** 显示双方最终站位。拖动进度条或点击播放，查看每个时间步的移动、生命和累计伤害。点棋子可查看详情。只有战术模式的玩家对战回合有战斗记录。
- **经济模式** 保留旧日志的阵容列表、商店、备战席和回合结果。

默认用编号标识棋子和羁绊。若要显示云顶之弈（TFT）的中文或英文名称，在上面的命令后加 `--data local/ddragon`。把 [16.24.1 版数据](fidelity.md#check-local-metadata)中同一语言的 `tft-champion.json`、`tft-stage-round-data.json`、`tft-trait.json` 放在该目录下的 `zh_CN` 或 `en_US` 文件夹。两种语言都提供时可随时切换。名称仅用于本地显示，训练编号不变。

### 给棋子换头像

默认的彩色图标在棋盘、备战席、商店和伤害榜上保持一致。把可使用的 PNG、JPEG 或 WebP 图片按本赛季的编号命名，例如 `local/portraits/0.png`，再导出回放。

```sh
python -m s19sim view match.jsonl --portraits local/portraits --round 4-1 --out portraits.html
```

也支持 Set 4 的目录布局。在 `local/portraits/icon/` 放方形头像，在 `local/portraits/shop/` 放商店横图。缺少横图时沿用头像，缺少头像时保留默认图标。

加上 `--data local/ddragon` 后，两种图片也可以放在同一个目录。回放按 [TFT 图鉴数据](https://developer.riotgames.com/docs/tft)里的 `image.icon` 和 `image.full` 分别匹配头像和横图。也支持完整 ID 或不重名的中英文名称。编号优先，同名变体请分别用本赛季的编号或完整 ID。图片会嵌入 HTML，分享前请确认可以公开相应素材和数据。

## 训练前须知

- `economy` 从 2-1 开始，包含买卖、刷新、锁店、升级、合星、上场、下场和替换，动作编号为 0 至 136。
- `tactical` 保留这 137 个编号，新增 280 个移动和 80 个装备动作。用 `game.actions` 解码动作。准备阶段己方棋盘有 4 排，每排 7 格，从 A1 到 G4 编号 0 至 27。第 1 排靠近对手。移到已有棋子的格子会交换两者位置。战斗视角显示完整 8 排，己方在下方。
- 每名玩家开局获得 2 个组件，第 3 至第 8 阶段开始时各发 1 个。强攻、防护、生命和急速两两合成 10 种装备。棋子最多装备 3 件。出售时装备回到装备栏，合星时优先保留成装，放不下的自动退回。
- 每步只向模型提供自己的 `observation`，用其中的 `legal` 过滤动作。
- 每批日志包含多个玩家各自的私有观察。训练时按玩家拆开，按整场对局划分训练集和验证集。战斗结果和最终排名可作标签。
- 默认命令行 `client` 使用 v4。62 种棋子常规可刷，32 种需要解锁。26 种有自动触发路径，其中部分使用近似条件。锤石、真实伤害阿卡丽、格温、塔莉垭、纳什男爵、娑娜还需要[额外观测](fidelity.md#which-unlocks-can-fire)，默认自博弈不会自动解锁。切换到 `--profile season` 可运行上述额外实验。旧日志沿用原规则。
- 经济模式采用简化评分。旧版 `tactical` 按时间步计算寻敌、移动、普攻和受伤，每场战斗最多 32 步。`client` 的独立战斗实验已用同一场录像的四个回合核对部分位置、血量、施法与伤害，技能、强化和羁绊仍有缺口。独立录像中能确认完整输入的样本仍然很少，模拟名次不能直接预测排位表现。

[接入策略示例](usage.md#plug-in-a-policy) · [规则来源、数据核对与近似范围](fidelity.md)


### 从录像复核开局

按[录像验证流程](validation.md#7-identify-visible-deployments-on-new-recordings)准备开发录像和独立录像。安装可选依赖 `python -m pip install -e ".[recognition]"`。用 `gallery` 建立棋子样本库，`item-bank` 建立装备特征库，`identify` 在开战前读取棋子身份、星级、格位及每个装备槽。保留输出的 SHA-256 后再核对画面。未确认的身份保留空值，候选顺序另存。

`--check-occlusion` 检查开战提示和悬浮窗遮挡。只看见一截血条时，工具会提示可能的格子。可选的 `--setup-clock` 用准备阶段的倒计时和重置读数交叉检查时间。赛后可用 `panel-check` 核对己方头像，所提建议只供复核，不能混入开场盲测。

`opening-check` 分别导出完整可见阵容 `openings.json`、逐格差异 `assessment.json` 和简化的模拟输入 `plan.json`。请先检查每个开局的 `limitations`。画面复核不能证明隐藏状态、装备效果或战斗结果与实际客户端一致。
