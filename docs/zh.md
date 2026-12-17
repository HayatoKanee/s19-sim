# Set 19 模拟与复盘

模拟器 `s19sim` 和离线回放导出器 `s19view` 是两个独立的 Rust 包。默认构建只编译模拟器。普通对局无需加载图片或打开浏览器。

![4-1 战斗复盘](replay.gif)

## 重现演示

使用当前稳定版 Rust，在仓库根目录运行。Windows 建议使用 PowerShell 7.4 或更新版本，确保导出的 JSONL 使用 UTF-8。

```sh
cargo build --workspace --release --locked
cargo run --quiet --release --locked -p s19sim -- season-compact 19 baseline examples/season-per-seat-v1.json > match.jsonl
cargo run --quiet --release --locked -p s19sim -- replay match.jsonl
cargo run --quiet --release --locked -p s19view -- match.jsonl --round 4-1 --seat 1 --lang zh --out replay.html
```

[示例配置](../examples/season-per-seat-v1.json)固定了 GIF 使用的旧规则。去掉配置文件参数，新对局默认用 `Season v2`。同一阶段的基础法球数量和品质全局一致，内容由各玩家分别抽取。以前保存的 JSONL 直接用 `replay` 或 `s19view` 打开即可，程序会自动选择原规则。

直接用浏览器打开 `replay.html`。点吉格斯，在时间栏输入 `3.50` 查看满蓝。按右方向键到 3.75 秒查看施法，再到 4.25 秒查看这次技能命中的三个目标。点击任一伤害记录可核对抗性、护盾和实际扣血。

- 方向键每次前后移动 0.25 秒，空格播放或暂停，方括号跳到上一次或下一次施法。
- 点击「全部索敌」显示双方锁定关系。切换同一战斗的对方视角时会保留时间和选中的棋子。
- 点击「整局复盘」查看商店、备战席、强化、选秀、经济与每步决策。
- 提供 `--ddragon /path/to/16.24.1` 可将本地装备、强化、羁绊图标嵌入页面。默认内置 94 张用户提供的头像。展示资源不改变模拟规则。
- 使用 `--no-art` 输出无图版本。输出文件必须使用新文件名。

[八人赛季实验](season-19.1c.md) · [战斗和抗性](calibration-19.1c.md) · [验收状态](status-19.1c.md) · [完整操作说明](usage.md)
