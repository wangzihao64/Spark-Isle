# 灵动岛 Agent · UI 设计与实现说明

一句话：**桌面顶部常驻的悬浮岛**，不打开 Agent 主窗口，也能看到回复、处理权限请求；苹果式材质，性能优先。

当前形态是零依赖的 Web 原型（HTML/CSS/JS），后续用 Tauri 套成 Windows 透明置顶悬浮窗。

文件：
- `index.html` — 结构（6 个状态视图 + 演示控制台）
- `island.css` / `island.js` — 岛本体（可复用）
- `demo.css` / `demo.js` — 模拟桌面背景与控制台（上生产删掉）
- `wallpaper.jpg` — 演示壁纸（AI 生成，版权干净）

---

## 1. 需求与约束

| 项 | 内容 |
|---|---|
| 场景 1 | Agent 回复能在岛上直接看，不需要打开主窗口 |
| 场景 2 | 权限请求（命令、写文件等）能在岛上确认 |
| 约束 | 性能要好：常驻桌面、随时变化、不能掉帧 |
| 平台 | 桌面（Windows），Tauri 套壳；原型阶段用浏览器验证 |

---

## 2. 设计是怎么迭代出来的（重要，别重走弯路）

| 版本 | 做法 | 反馈 | 结论 |
|---|---|---|---|
| v1 | 深色毛玻璃（blur 30 + saturate 190%） | "色彩不够纯净" | 高饱和增益把壁纸的粉/蓝/橙吸进岛里，发脏 |
| v2 | 降饱和、压暗、中性底色 | "没啥区别" | 只调参数，观感变化不够，用户没感知 |
| v3 | iOS 26 Liquid Glass（通透 + 高光描边 + 内发光） | "不好看" | 背景是高饱和 CSS 彩球壁纸，任何玻璃都读不出质感 |
| v4 | 浅色玻璃（白玻璃 + 深色字 + iOS 蓝按钮） | 选定方向 | 亮背景下最通透，但依赖桌面偏亮 |
| v5 | 参考 Supaste（macOS 刘海剪贴板应用） | 保留 | 近纯黑面板 + 白字 + 黑白胶囊按钮，最稳、最像"产品" |
| v6 | 圆角 28px → 12px，去掉 `corner-shape: squircle` | "圆角太圆了" | 12px 是"板子感"和"圆润"的平衡 |

**五条结论**

1. **背景决定观感**。高饱和 CSS 渐变壁纸会让任何材质显廉价；必须用低对比、有景深的真实摄影壁纸（本项目的 `wallpaper.jpg`）。
2. **玻璃材质无法通吃明暗桌面**。浅色玻璃在深色桌面发灰，深色玻璃在浅色桌面发闷。最终选 **近黑不透明面板**（Supaste 的做法），对比度最稳、性能最好。
3. 参考对象是 **Supaste**（macOS 刘海下拉架）：近黑面板、白字灰辅文、白底黑字主按钮、蓝色文字链接、极轻阴影、**几乎没有渐变和光晕**。
4. **圆角 12px**。28px 在 96px 高的卡片上显得像胶囊；12px 像"板子"。不要用 `corner-shape: squircle`（同数值会更"鼓"）。
5. 每次只改一个变量（材质 / 圆角 / 壁纸），别混着改，否则无法判断是哪一步起作用。

---

## 3. 视觉规范

### 3.1 画布

- 壁纸：`wallpaper.jpg`，`center / cover`。黄金时刻草原山谷，16:9，上半部分低对比（放面板的地方不能有强纹理）。
- 演示窗口：浅色半透明 macOS 窗口（`rgba(255,255,255,.72)` + blur 24 + 红黄绿圆点），顶部 170px。
- 演示控制台默认收起，左下角只留一个黑色「演示」胶囊。

### 3.2 岛（shell）

| 属性 | 值 |
|---|---|
| 位置 | `position: fixed; top: 0; left: 50%; transform: translateX(-50%) scale(var(--island-scale, 1)); transform-origin: 50% 0`（贴屏幕顶部，缩放以顶边中点为原点，始终贴顶且居中） |
| 尺寸 | 由 JS 按当前视图测量后写入 `style.width / height`（空闲 125×40；回复 / 展开固定 `min(440px, calc(100vw - 24px))`；权限卡 max-content，最小 304） |
| 圆角 | 只圆下面两角：`0 0 min(高度/2, 12px) min(高度/2, 12px)`，由 JS 写入 |
| 背景 | `rgba(15, 15, 17, 0.92)` |
| 模糊 | `blur(20px) saturate(140%)`（**全岛唯一一层** backdrop-filter） |
| 描边 | `inset 0 0 0 0.5px rgba(255,255,255,.09)` + `inset 0 1px 0 rgba(255,255,255,.05)` |
| 阴影 | `0 1px 2px rgba(0,0,0,.35), 0 8px 20px rgba(0,0,0,.22), 0 24px 56px rgba(0,0,0,.34)` |
| 其他 | `overflow: hidden; contain: layout style; user-select: none` |

彩色只出现在功能位：徽标光晕（空闲呼吸、思考常亮）、倒计时能量线、权限命令块左轨。不要：多层模糊、多余描边环、装饰性渐变。

### 3.3 色彩 tokens

| Token | 值 | 用途 |
|---|---|---|
| `--text-1` | `rgba(255,255,255,.96)` | 主文字 |
| `--text-2` | `rgba(235,235,245,.64)` | 次要文字、说明 |
| `--text-3` | `rgba(235,235,245,.48)` | 元信息（时间、"完整回复"） |
| `--fill` | `rgba(255,255,255,.09)` | 次要按钮底 |
| `--fill-hover` | `rgba(255,255,255,.15)` | 次要按钮 hover |
| `--accent` | `#0a84ff` | 强调、焦点环、倒计时线 |
| `--accent-light` | `#5aa8ff` | 倒计时线渐变端、思考圆点 |
| `--accent-glow` | `rgba(10,132,255,.45)` | 光晕 |
| 主按钮 | 白底 `#fff` / 黑字 `#000` | 强调操作（允许） |
| 危险 | 底 `rgba(255,69,58,.14)` / 字 `#ff6961` | 拒绝 |
| 代码块 | 底 `#161618`，字 `rgba(255,255,255,.92)`，`inset 2px 0 0 rgba(10,132,255,.5)` 左轨 | 命令展示 |

一个视图只用一种强调色。

### 3.4 字体与排版

字体栈：
```
-apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC",
"HarmonyOS Sans SC", "Microsoft YaHei UI", "Segoe UI Variable Text", system-ui, sans-serif
```
等宽：`ui-monospace, "SF Mono", "Cascadia Mono", Consolas, monospace`

| 元素 | 字号/字重 | 行高 | 颜色 |
|---|---|---|---|
| 卡片标题（Qoder Agent） | 12.5px / 600 | — | `--text-1` |
| 元信息（时间、"点击展开"） | 11px / 400 等宽 | — | `--text-3` |
| 队列徽标（"还有 N 条"） | 10.5px / 400 等宽 | — | `--text-2` |
| 正文 | 14px / 400 | 1.52 | `--text-1`，`text-wrap: pretty` |
| 说明（权限副文案） | 13px / 400 | — | `--text-2`，最多 2 行 |
| 命令 | 12.5px 等宽 | 1.5 | `rgba(255,255,255,.92)` |
| 状态条文字 | 13px / 500 | — | 空闲 `--text-2`，思考 `--text-1` |
| 按钮 | 13px / 600 | — | 见上 |

双声部排版：内容用 UI 字体，数据（时间、徽标、命令）用等宽。不要改 letter-spacing；数字用 `tabular-nums`（徽标）。

### 3.5 图标

**Agent 图标**：20px 圆角方块（radius 6），`linear-gradient(180deg, #5aa8ff, #0a6cff)`，内嵌 12px 白色四角星；卡片头部用小号 16px（radius 5，星 10px）。**徽标是岛的"心跳"**：空闲态 3.2s 呼吸（透明度 + 轻微缩放）配蓝色光晕 `0 0 10px rgba(10,132,255,.4), 0 0 22px rgba(10,132,255,.16)`；思考态光晕常亮 `0 0 12px rgba(10,132,255,.5)`，不做位移动画。

```html
<svg viewBox="0 0 16 16" aria-hidden="true">
  <path d="M8 2.4c.4 2.9 1.7 4.2 4.6 4.6-2.9.4-4.2 1.7-4.6 4.6-
            .4-2.9-1.7-4.2-4.6-4.6 2.9-.4 4.2-1.7 4.6-4.6Z" fill="#fff"/>
</svg>
```

权限卡图标：16px 白色盾牌 + 感叹号（内联 SVG，`currentColor`）。

### 3.6 组件规格

| 组件 | 规格 |
|---|---|
| 空闲条 | 高 40，padding `0 16 0 12`，图标 20 + 间距 10 + "Agent 空闲" 13px |
| 思考条 | 同上，文字 + 3 个 4px 圆点（`--accent-light` + 微光晕，错峰跳动，1.2s） |
| 卡片容器 | padding `12px 16px 14px`，`min-width 304px`，`max-width min(440px, calc(100vw - 24px))` |
| 卡片头部 | 图标 + 标题 + 右侧元信息，间距 8，下边距 8 |
| 正文 | 默认 3 行截断（`-webkit-line-clamp`），展开页 14 行；被截断时元信息追加 "· 点击展开" |
| 命令块 | 上下边距 10/12，padding `9 11`，radius 12，`max-height 6.2em` |
| 按钮 | 高 32，padding `0 14`，radius 16（胶囊），间距 8 |
| 徽标（还有 N 个） | padding `2 8`，radius 999，底色 `rgba(255,255,255,.1)` |
| 倒计时条 | 高 2，贴底，轨道 `rgba(255,255,255,.05)`，进度 `linear-gradient(90deg, #0a84ff, #5aa8ff)` + `0 0 6px rgba(10,132,255,.45)` 微光（能量线） |
| 展开页底部 | 上边距 12 + 0.5px `rgba(255,255,255,.08)` 分隔线 |

---

## 4. 状态、交互与数据流

六个状态，同一时刻只有一个视图可见：

| 当前 | 触发 | 去向 |
|---|---|---|
| idle | 点击岛 | ask |
| idle | `setWorking()` | working |
| idle | `notify()` | reply |
| ask | Enter（有内容、非输入法组合期） | working（发送提问） |
| ask | Esc | idle（草稿保留） |
| working | 回答完成 / `notify()` | reply |
| reply | 点击 | expanded |
| reply | 倒计时结束 / `setIdle()` | idle（队列非空则播下一条） |
| expanded | 点击 / Esc / 「收起」 | idle（队列非空则播下一条） |
| 任意 | `requestPermission()` | permission（抢占，记住原视图） |
| permission | 决定（队列还有剩余） | permission（「还有 N 个」递减） |
| permission | 决定（最后一条） | 恢复被抢占视图 / idle |

视图：`.view--idle / working / ask / reply / permission / expanded`，用 `[data-state]` 切换；非当前视图 `inert`（不进无障碍树、不可点击），只做 opacity + scale 过渡。

**行为规则**

- 回复默认 6s 后自动收起；底部 2px 蓝色能量线倒计时；**鼠标悬停暂停（含回复出现时已在悬停的情况），移开续走**。
- 点岛：reply → expanded（全文 + 复制 / 打开 Agent / 收起）；expanded 再点或 `Esc` → idle。
- 权限请求：**抢占**当前回复（记住被抢占的回复）；不自动收起，必须选 允许 / 始终允许 / 拒绝。
  - 卡内顶部显示「Agent 刚才说」+ 被抢占的回复（13px、`--text-2`、左侧 2px 竖线、3 行截断），让用户知道为什么要确认；没有回复时整块隐藏。注意：`renderPermission` 用的是 `preempted?.text || reply?.text`，所以排队中的后续请求也保留同一段上下文。
- 多个权限：排队，显示「还有 N 个」，逐个确认；全部处理完 → 恢复被抢占的回复，没有则回 idle。
- 复制：成功显示「已复制」，失败显示「复制失败」（错误显示在操作处）。
- 窗口不可见（`document.hidden`）时暂停呼吸/跳动等循环动画。

**对外 API**（见 `island.js` 顶部注释）

```js
Island.setIdle()
Island.setWorking(text)
Island.notify({ text, meta, duration })          // duration 默认 6000
Island.requestPermission({ title, detail, command, onDecision })
Island.setScale(0.8 ~ 1.3)                       // 用户自定义大小
Island.getScale()
Island.onAsk(async (question) => answer)         // 轻量提问处理器，返回回答文本
// 宿主监听岛上的 'island:action' 事件处理「打开 Agent」等动作
```

### 4.1 自定义大小

- 范围 **0.8–1.3**，步进 0.05；由 `Island.setScale()` 设置、`Island.getScale()` 读取。
- 实现：壳的 `transform: translateX(-50%) scale(var(--island-scale, 1))` + `transform-origin: 50% 0`——缩放以顶边中点为原点，放大缩小都贴住屏幕顶部并保持居中。
- 缩放是合成层变换：不触发布局、不重排文字；只在改值时重新栅格化一次（过渡 240ms）。
- 设置保存在 `localStorage['island.scale']`；宿主可以换成自己的设置存储。
- 演示控制台底部的「大小」滑杆就是调用这个 API。

### 4.2 轻量提问条

- **入口**：点击空闲条进入 `ask` 状态，输入框自动聚焦（演示控制台也有「提问」按钮）。
- **布局**：高 48（padding 10，左 14），宽 `min(440px, calc(100vw - 24px))`、最小 320。左 16px Agent 图标，中间无边框输入框（14px，占位「问点什么…」），右 28px 圆形发送按钮：有内容时蓝色 `#0a84ff`，空输入时灰化禁用。
- **提交**：Enter 发送（**中文输入法组合期间 `isComposing` 不发送**），Esc 关闭并保留草稿；发送后清空输入，进入 working 显示「正在回答…」。
- **回答**：`onAsk` 返回的文本走普通回复卡片（6s 自动收起）；抛错时显示「回答失败：…」。
- **宿主接入**：`Island.onAsk(async (question) => answer)`；未接入时提示「尚未接入 Agent」。
- 提问期间收到权限请求/新回复时，按原有抢占规则切走，草稿保留。

### 4.3 多任务回复

- `notify()` **不会覆盖**正在看的回复：处于 reply/expanded，或队列里已有待播回复时，新回复进入 `pending` 队列，标题旁徽标显示「还有 N 条」（收起页和展开页都有）。
- 当前回复倒计时结束或用户收起时，**自动播放下一条**；队列空了才回空闲。多条同时到达按先后顺序展示，不丢消息。
- 权限请求抢占期间到达的回复也进队列：处理完权限先恢复被抢占的回复，再继续播队列。
- `setIdle()` 清空整个队列；演示控制台的「多任务回复」一次投放 3 条任务回复。

### 4.4 数据流与宿主接入

**宿主 → 岛**（生产由真实 Agent 事件驱动，demo 阶段由 `demo.js` 模拟）

- 思考中 → `setWorking(text)`；回复 → `notify({ text, meta })`；权限 → `requestPermission({...})`；重置 → `setIdle()`。
- 视图切换、排队、徽标计数、倒计时全部在岛内部完成，宿主只管投喂事件。

**岛 → 宿主**

- `island:action` DOM 事件：`detail = { action, ... }`，宿主监听后执行「打开 Agent」等动作。
- 提问：宿主注册 `Island.onAsk(async (question) => answer)`，返回文本按普通回复展示；未注册时岛内提示「尚未接入 Agent」。
- 权限决定：`onDecision` 回调（允许 / 始终允许 / 拒绝），宿主回接 Agent 进程。

**生产接线（Tauri）**

- Rust 收到 Agent 事件 → 转发给前端调用上述 API；前端 `island:action` / 回调 → emit 给 Rust → 回接 Agent 进程。
- 接线完成后删除 `demo.css / demo.js`，替换为真实事件源。

### 4.5 键盘与无障碍

- 非当前视图 `inert`：不进 Tab 序、不进无障碍树、不可点击。
- ask 打开自动聚焦输入框，Esc 关闭（草稿保留）；expanded 按 Esc 收起；按钮 / 链接原生键盘可达；焦点环用 `--accent`。
- 新回复 / 权限到达通过 `aria-live="polite"` 区域播报，不打断当前操作。
- 图标 `aria-hidden`；徽标数字 `tabular-nums` 防宽度跳动。
- 对比度：主文字 `rgba(255,255,255,.97)` 对近黑底 ≥ 12:1；次要文字只用于辅助信息。
- `prefers-reduced-motion: reduce` 时关闭过渡与循环动画（见 §5）。

---

## 5. 实现要点（性能是硬约束）

1. **只有一层 backdrop-filter**（壳本身）。子元素不要再加模糊。
2. **视图绝对定位 + `width: max-content`**：岛变形时文字不重排，只做淡入淡出和缩放。
3. **尺寸只在状态切换时测一次**：`measure()` 读当前视图 `offsetWidth/Height`，写入壳的内联 `width/height/borderRadius`。
   - 不要用 CSS 变量传尺寸（会随继承让整棵子树样式失效重算）。
   - 不要逐帧读布局。
4. **ResizeObserver 跟随**：字体替换、窗口缩放都会改视图尺寸；视图是 max-content，不随壳变，所以不会自激。
5. **动画白名单**：内容用 `transform/opacity`；壳的宽高/圆角是布局动画，只允许发生在这块**小面积、隔离**的表面上（`contain: layout`，最大 440×~200），变形时长 460ms `cubic-bezier(0.32,0.72,0,1)`。
6. **倒计时用 Web Animations 的 `scaleX`**，不写逐帧 JS；悬停用 `anim.pause()/play()` 配合剩余时长。
7. **零视口保护**：`window.innerWidth === 0`（最小化/隐藏）时跳过测量，避免 `100vw` 让 `max-width` 塌成 0。
8. `prefers-reduced-motion: reduce` 时关闭过渡和循环动画。
9. 页面隐藏时给壳加 `is-paused`，暂停呼吸/跳动动画。

---

## 6. 另一个 agent 怎么自测

**几何期望**（真实视口下，headless 截图或浏览器控制台）

| 状态 | 宽×高 | 圆角 |
|---|---|---|
| 空闲 | ~125×40 | 12 |
| 思考 | ~166×40 | 12 |
| 提问 | 440×48 | 12 |
| 回复（短） | 440×96 | 12 |
| 权限（内容短） | 304×164 | 12 |
| 展开 | 440×≈151（正文 3 行演示文本；长文上限 14 行截断） | 12 |

以上是缩放 100% 的值；设置 0.8–1.3 后视觉尺寸按比例变化（0.8：回复卡 352×77；1.3：572×125），顶部始终贴住、保持居中。

**逻辑用例**
1. 连发 3 个权限 → 徽标「还有 2 个」；逐个决定 → 徽标递减、最后一个决定后回 idle。
2. 回复显示中插入权限请求 → 权限抢占；决定后回复恢复，元信息不出现重复的「点击展开」。
3. `notify({ duration: 400 })` → 400ms 后自动回 idle；期间鼠标移入 → 暂停，移出 → 继续。
4. 复制按钮：允许剪贴板时显示「已复制」，禁用剪贴板时显示「复制失败」。
5. ask 中输入中文，组合期按 Enter 不发送；组合结束后 Enter 发送；Esc 关闭后草稿保留。
6. 窗口最小化（`innerWidth === 0`）后恢复：岛不塌陷，仍居中贴顶。

**截图验证**（Windows / Chrome）

```bash
chrome --headless=new --disable-gpu --hide-scrollbars \
  --force-device-scale-factor=2 --window-size=1000,300 \
  --virtual-time-budget=3000 \
  --screenshot=out.png "file:///绝对路径/index.html"
```

页面里用演示控制台触发状态；做状态截图时在注入样式里隐藏 `.mock-window, .demo, .demo-toggle`。

---

## 7. 素材、下一步与复查

### 7.1 壁纸素材

**生成提示词**（ImageGen，1792×1024，输出 `wallpaper.jpg`）

```
Use case: desktop wallpaper behind a floating UI panel
Primary request: a soft, calm macOS-style landscape wallpaper
Scene/backdrop: rolling green meadow hills at golden hour, gentle blue sky with a few
wispy high clouds, warm sunlight from the left, soft haze near the horizon
Style/medium: photorealistic, cinematic, gentle depth of field, fine natural texture in the grass
Composition/framing: wide 16:9, horizon in the lower third, large calm sky in the upper half
with low contrast so a dark UI panel placed near the top stays readable, no focal subject
Lighting/mood: warm backlight, soft and serene, slightly muted saturation
Constraints: no text, no logos, no people, no buildings, no watermark, no UI elements
```

### 7.2 下一步路线

> 注：M2（Tauri 套壳）、M3（接入真实 Agent，Qoder）已完成，见 §8；以下为当时规划存档。

1. **M1 原型验收**：按 §6 的几何与逻辑用例自测 + 截图验证，通过后再套壳。
2. **M2 Tauri 套壳**：
   - 窗口：透明、无边框、置顶、跳过任务栏，尺寸按最大态（约 480×320）预留，点击穿透透明区域（`set_ignore_cursor_events` 按状态切换 / 或用系统级 region）。
   - 岛本身保持 `position: fixed; top; left: 50%`，窗口尺寸变化不需要改 UI。
3. **M3 接入真实 Agent**：真实 Agent 事件替换 `demo.js`：回复 → `notify()`，工具调用 → `requestPermission()`，思考中 → `setWorking()`；`onAsk` 接 Agent 进程；权限确认的回调直接接回 Agent 进程。
4. **M4（可选）**：自定义大小改用宿主设置存储（替代 `localStorage`）、托盘常驻、开机启动。

### 7.3 复查规范

可用 `baseline-ui` 与 `fixing-motion-performance` 两个技能（来源 `ibelick/skills`）让 agent 按本文规范复查实现；注意 `skills.sh` 上的 `ibelick/ui-skills@*` 标识指向错误仓库，别用。

---

## 8. Tauri 桌面外壳（已实现）

选型结论：**Tauri 2**（系统 WebView + Rust 后端）。相对 Electron：二进制几 MB 而非 150MB+、内存占用低、启动快，系统 WebView 在低配机上明显更顺。为满足"极低配机器可运行"，前端**零依赖零打包**（原生 HTML/CSS/JS，`frontendDist` 直接指向 `ui/`，`withGlobalTauri` 免 npm 包），release 构建开 `opt-level="s"`/`lto`/`strip`。

### 8.1 文件结构

| 路径 | 职责 |
|---|---|
| `ui/`（index.html、app.css、app.js、island.css、island.js） | 生产前端：仅岛视图 + Tauri 桥接，无 demo 层 |
| `src-tauri/src/window.rs` | 屏幕几何（多屏物理坐标、菜单栏/刘海避让）、定位、托盘 |
| `src-tauri/src/hover.rs` | 光标轮询线程（120ms）：热区弹出 / 离开收起 |
| `src-tauri/src/state.rs` | Settings + 运行时状态（单 Mutex），落盘 `app_config_dir()/settings.json` |
| `src-tauri/src/agents/` | Agent 适配层：`AgentAdapter` trait + `qoder.rs`（Qoder CLI 无头协议） |
| `src-tauri/src/commands.rs` | IPC 命令：bootstrap / 状态上报 / 改尺寸 / 提问 / 设置 |

### 8.2 窗口与定位

- 窗口：透明、无边框、置顶、跳过任务栏、不可缩放、`acceptFirstMouse`、初始不可见；`macOSPrivateApi: true`。
- 前端按内容测量尺寸（含阴影边距 34/60px），`resize_window` 命令改窗口大小并**重新居中**——岛永远贴当前光标所在屏顶部居中，避开菜单栏/刘海（`NSScreen`：menubar 高度与 `safeAreaInsets.top` 取大）。
- 屏幕缓存 2s 刷新；NSScreen 查询派发到主线程执行（objc2 0.6 + MainThreadMarker）。
- **刘海停靠**：刘海屏上窗口层级抬到 `NSStatusWindowLevel`（菜单栏之上），垂直嵌入菜单栏行、水平对屏居中（内置屏刘海居中 ⇒ 岛对刘海居中）；内容经 `screen-notch` 事件拿到 `--notch-w/--notch-h` CSS 变量，**全部内容下沉到刘海下缘以下**——刘海那一行只留纯黑岛体与物理刘海无缝融合（空闲/思考条、卡片标题与正文、输入行一律如此），任何文字不会被刘海遮挡；无刘海屏维持原避让逻辑。刘海模式下岛体改**纯黑不透明**（去模糊、内描边与外投影，避免阴影在浅色背景上衬出灰边），与物理刘海同色无缝衔接。
- **Space 归属**：窗口设 `CanJoinAllSpaces | FullScreenAuxiliary` 集合行为，切到副屏任意 Space（含全屏）岛都可见——否则 show 后窗口会挂在主屏 Space 上，副屏其他 Space 看不到。
- 坐标约定：tao 显示器位置是 CG 空间（主屏**左上**原点、y 向下、物理像素），`NSScreen` 是主屏**左下**原点、y 向上、pt——换算时除以缩放再翻 y（`ns_y = 主屏高 - y/scale - h/scale`）；菜单栏高度取 frame 与 visibleFrame 的**顶边差**（底边差是 Dock 侧，方向反）。

### 8.3 显隐状态机（Rust 侧轮询，不依赖前端 hover 事件）

macOS 在静止光标下重现隐藏窗口不补发 mouseenter，所以由 Rust 120ms 轮询原生光标坐标：

- **热区**（屏幕顶部起、避让线下再加 72pt，且水平收窄到岛可见宽度、屏幕居中；岛宽由前端随 `resize_window` 上报）→ 弹出；**离开热区且无内容** → 收起。
- `hold_show`：前端上报 working/reply/permission 内容态时置位，内容保持显示直到光标碰触岛。
- `suppress_hover`：托盘手动隐藏后抑制弹出，光标离开热区自动解除。
- `grace_until`：托盘手动显示后 1500ms 宽限，期间离开不立即收起。
- 托盘菜单：显示 / 隐藏 / 悬停自动显示（勾选）/ 性能模式（勾选）/ 退出；性能模式切换经 `perf-changed` 事件同步前端（关闭 backdrop-filter 与动画）。
- **入场动画**：`window::show` 后发 `island-shown` 事件，前端给壳加 `is-entering` 类跑 `island-in` 关键帧——从顶部（刘海位，`transform-origin: 50% 0`）以 50% 缩放 + 透明淡入，850ms `cubic-bezier(0.3, 0.9, 0.35, 1.08)`（快速浮现、中段舒展、尾段轻微回弹），收起时发 `island-hidden` 移除类并在下次弹出前强制回流，保证动画每次都重播；`prefers-reduced-motion` 下关闭。

### 8.4 Agent 适配层（Qoder 先行，可扩展）

`AgentAdapter` trait：`name/available/run(prompt, Channel<AgentEvent>)`；`AgentEvent`（started/chunk/done/error）经 Tauri Channel 流式回前端 → `showStream/appendStream/finishStream`。新增 agent 工具只需实现 trait 并在 `ask` 命令里按 `settings.agent` 注册/分发。

Qoder 实现要点（`agents/qoder.rs`）：

- CLI：`~/.qoder/entry/qoder -p --output-format stream-json --permission-mode <mode> [--resume <id>]`；提示词走 **stdin**（避免 argv 注入），写完关闭即提交。
- 会话恢复：扫 `~/.qoder/projects/*/*.jsonl` 取 12h 内最新会话的 `session_id`/`cwd`。
- **必须清理 12 个 `QODER_*` 环境变量**，否则嵌套 CLI 会挂到宿主会话或进入已废弃 SDK worker 模式（exit 42）。
- 事件解析：`assistant`（content[] 中 text 条目 → chunk）、`result`（is_error/subtype → error，否则 done）。

**安全说明**：当前 Qoder 无头 CLI 在 default 权限模式下**自动执行工具**，不会发送 permission_request 事件（已实测）。若要审批式交互，把设置里的 permission mode 调严（如 `accept_edits`/`plan`），或等 CLI 支持权限事件后桥接 `permission` 卡片回 CLI。

