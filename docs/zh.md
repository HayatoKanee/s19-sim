# S19 八人经济模拟器

这个独立 Python 项目用于离线策略实验。每名玩家有自己的商店、金币、经验、棋盘和备战区。八人共用卡池，每名玩家独立解锁。无需启动游戏或登录账号。

## 运行

需要 Python 3.11 或更新版本。在仓库根目录执行以下命令。日志文件名必须是新的。

```sh
python -m s19sim run --seed 19 --check --trace match.jsonl
python -m s19sim replay match.jsonl
python -m s19sim run --games 100 --seed 19 --policy baseline --opponents random --check
python -m unittest discover -s tests
```

第一条生成一局八人对战，第二条逐步检查回放。第三条让 0 号位使用基线策略，对阵七个随机策略。平均名次和前四率只统计 0 号位。所有人的平均名次恒为 4.5。

## 可视化复盘

```sh
python -m s19sim view match.jsonl --out replay.html
```

用浏览器打开生成的 HTML 即可查看八名玩家的血量变化、每步操作前的状态、合星记录和回合结果。点击玩家可切换视角，点击回合曲线可跳转。高亮格是本步操作对象。上场阵容按列表显示。

默认用编号标识棋子和羁绊。若要显示云顶之弈（TFT）的中文或英文名称，在上面的命令后加 `--data local/ddragon`。把 [16.24.1 版数据](fidelity.md#check-local-metadata)中同一语言的 `tft-champion.json`、`tft-stage-round-data.json`、`tft-trait.json` 放在该目录下的 `zh_CN` 或 `en_US` 文件夹。两种语言都提供时可随时切换。名称仅用于本地显示，训练编号不变。

## 训练前须知

- 从 2-1 开始，包含买卖、刷新、锁店、升级、合星、上场、下场和替换。固定动作空间有 137 个编号。每步只向模型提供自己的 `observation`，用其中的 `legal` 过滤动作。
- 每批日志包含多个玩家各自的私有观察。训练时按玩家拆开，按整场对局划分训练集和验证集。战斗结果和最终排名可作标签。
- 当前有 94 个单位编号、27 组羁绊成员和 16 个已实现的解锁条件。另有 20 个条件暂未实现，相关单位保持锁定。
- 战斗采用费用、星级、简化羁绊加分和随机扰动。技能、装备、强化、真实站位和战斗时序尚未实现。模拟名次不能用来预测实际排位表现。

[接入策略示例](../README.md#plug-in-a-policy) · [规则来源、数据核对与近似范围](fidelity.md)
