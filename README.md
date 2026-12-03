# pob-agent

給 PoE2 玩家和 AI agent 用的 Path of Building harness（POV 階段）。

它在本機以 headless 方式執行 **PathOfBuilding-PoE2**，所有數字都來自 PoB 的計算引擎，不靠 LLM 記憶。在引擎之上提供以下功能：

- **build 診斷（含去水）**：把 config 條件逐項拆開，算出每項貢獻多少 DPS/EHP，並比較「去水後」「熱機起手」「清圖」「Uber」四種情境。
- **熱機曲線**：找出主技能會讀取的層數、階段、條件設定，畫出 DPS 隨層數變化的曲線，並標出上限在哪。
- **stat 彈性**：每種 stat 加一個標準單位，看各值多少 DPS/EHP，藉此判斷 build 吃哪種 stat。
- **slot headroom**：算出每件裝備的詞綴貢獻多少，貢獻越少的 slot 通常是最便宜的升級點。
- **交易所查詢**：用 PoB 內建的 `TradeQueryGenerator` 為每個 slot 產生加權 trade2 搜尋連結。工具不會幫你買，也不會密人。
- **CP 值換裝**：把玩家貼回來的物品逐件丟進 PoB 實算，再除以價格排序。
- **`.build` 匯出**：輸出遊戲內 Build Planner 可讀的官方格式。
- **只靠 PoB 資料的強度掃描**：在標準化角色上掃描所有技能（support 由 PoB 貪婪挑選，並量測藏在層數設定後面的乘數），再加上「技能 × ascendancy」的加成。開季時還沒有 ladder 資料，這是預測強勢 build 的核心。

## 安裝

```bash
scripts/setup.sh        # LuaJIT + lua-utf8 + PoB-PoE2 checkout, then a smoke test
```

PoB 用的是自訂方言的 LuaJIT（支援 `x += 1` 這類寫法），原版 LuaJIT 跑不起來。`harness/lua/pob_headless.lua` 會在載入時預處理原始碼，並用 FFI 綁定系統的 zlib 來處理分享碼，因此不需要修改 PoB。

## 使用

```bash
export PYTHONPATH=harness
python3 -m pob_agent.cli diagnose https://pobb.in/XXXX          # 一次完成診斷
python3 -m pob_agent.cli trade-query build.code --league "Standard" --slot Gloves   # 預設只列 Instant Buyout（--status available 是 PoB 的「Instant buyout and in person」）
python3 -m pob_agent.cli upgrade build.code --candidates examples/ring_candidates.txt
python3 -m pob_agent.cli export-build build.code --out my.build
python3 -m pob_agent.cli scan --tier start --top 40               # PoB-only 技能排名
python3 -m pob_agent.cli lift Twister Spark                        # 技能 × ascendancy
```

`<build>` 可以是 `.code` 或 `.xml` 檔、分享碼、`pobb.in` 連結或 `poe.ninja/poe2/pob` 連結。下載方式和 PoB 內建的匯入功能相同。

給 agent 用的說明在 [`harness/SKILL.md`](harness/SKILL.md)。研究報告在 [`docs/research/`](docs/research/)。

## 架構

```
harness/lua/pob_headless.lua   stock-LuaJIT bridge (dialect preprocessing, zlib FFI)
harness/lua/rpc.lua            JSON-lines daemon: load/stats/variants/try_items/ramp/
                               trade_query/skill_scan/ascendancy_lift/export_build
harness/pob_agent/             Python: engine client, analysis, scan, trade, CLI
harness/tools/                 research scripts (build harvesting, overnight scan)
```

## 資料使用原則

- poe.ninja：只使用官方文件公開的 economy API，以及使用者分享的 PoB paste 連結（與 PoB 匯入相同）。不呼叫 builds/ladder 的內部 API。
- trade2：只產生搜尋連結；評估的是玩家貼回來的物品文字，不會自動抓取掛單。
- 本工具為非官方粉絲工具，與 Grinding Gear Games 無關。

## 第三方資料：繁體中文基底名稱

`harness/pob_agent/data/base_names_zh_tw.json` 是 `checkup --guide` 在裝備與珠寶段落顯示的官方繁體中文基底名稱，取自 [poe2db.tw/tw](https://poe2db.tw/tw/)（授權 CC BY-NC-SA 3.0；名稱是 Grinding Gear Games 的遊戲內文字，由 poe2db 整理，來源與日期見同目錄的 `NOTICE`）。

- 此檔案**不適用**本專案的 MIT 授權，僅限非商業用途。
- 涵蓋所有可裝備的物品類型（武器、副手、防具、飾品、珠寶、護符），TrapTool 除外。表中缺少的名稱（TrapTool、Energy Blade、Keyblade 與 Shrine Sceptre 的三個變體等）顯示英文。
- 檔案不存在時，guide 一律顯示英文名稱。

`harness/pob_agent/data/names_zh_tw.json` 是 `checkup --html` 頁面使用的官方繁體中文技能、輔助、精魂寶石、核心天賦、關鍵天賦、職業與昇華名稱，同樣取自 poe2db.tw/tw（技能寶石、輔助寶石、精魂寶石、關鍵天賦、核心天賦與昇華職業列表頁，2026-11-29 擷取；授權 CC BY-NC-SA 3.0，**不適用** MIT 授權，僅限非商業用途）。以 `harness/tools/extract_zh_names.py` 從已存檔的頁面比對 PoB 英文名稱產生（不連網）；中英階級數字不一致的配對已移除。HTML 頁面中每個名稱都顯示「中文 English」，英文保留供搜尋；表中沒有的名稱只顯示英文，不自行翻譯。詞綴文字與 PoB 設定名稱維持英文。

## HTML 報告：`checkup --html`

`python3 -m pob_agent.cli checkup <build> --html report.html` 另外寫出一個單檔繁體中文 HTML 頁面（先摘要，再技能、天賦、裝備、珠寶、續航與註解）；stdout 的文字或 `--json` 輸出不變。`--html` 會執行 guide 流程，但只有加上 `--guide` 時 stdout 才是 guide。

- 頁面沒有 script，也不連網（Content-Security-Policy 由瀏覽器強制）；同一份資料產生同樣的位元組。
- 健檢多了「操作手感」段落（`### Play feel`）：依 PoB 技能類型列出要按幾個鍵、哪些要維持、哪些常駐；`feel <build> [<build> ...]` 把多個 build 並列比較，不排名、不給結論。
- 健檢多了「項鍊灌注」段落（`### Anoint (amulet)`）：每個可灌注的核心天賦由 PoB 在你的 build 上單獨量測（取代目前的灌注），附配方與情緒等級；`anoint <build>` 單獨列出（`--top N`，預設 15），不查價格。
- `compare <build> [ITEM_FILE|-]`：把遊戲複製的物品文字（Ctrl+C 或 Ctrl+Alt+C，英文客戶端）放進每個可裝備的欄位，由 PoB 量測主技能倍率、Full DPS、EHP、生命、能量護盾、抗性、屬性與需求的變化；藥劑與護符照 PoB 提示框的方式量測啟用後的變化，珠寶量測每個已配置的天賦插槽與物品珠寶插槽，不給結論。
- 技能與天賦圖示是 Grinding Gear Games 的美術，執行時才從本機的 PoB（`vendor/`）解碼並嵌入**你自己的**檔案；本專案不收錄任何圖檔。這樣的檔案僅供個人使用，要分享時請加 `--no-icons`。技能圖示依 PoB 寶石資料（`Data/Gems.lua` 的 grantedEffectId）對應；天賦圖示取自 PoB 最新的天賦樹版本（`GameVersions.lua` 的最後一版），角色若用舊版天賦樹，個別節點可能顯示佔位圖。輔助寶石在 PoB 沒有圖示，以寶石顏色顯示；裝備欄位圖示是本專案原創的線條圖。
- 解碼 PoB 的 zstd 圖集：Python 3.14 內建 `compression.zstd`；3.11–3.13 可安裝選用套件 `pip install 'pob-agent[icons]'`（`backports.zstd`），或系統上有 `zstd` 指令即可。都沒有時頁面改用佔位圖，stderr 會多一行說明。

## 現況（2026-11-23）

產品方向已從「哪個技能最強」改成服務打過終局的老玩家：改版影響（patch-diff）、依現有裝備的天賦路徑與洗點、昇華選擇檢查點、開荒流派與轉型規劃、單技能疊乘。細節與 1.0（2026-12-11）前的時程見 `docs/research/2026-11-23-product-direction.md`；研究結論與更正見 `docs/research/2026-11-23-055-multiplier-stacking.md`。

目標配置只是假設：天梯或規劃器上的 build 是終局快照，不是練功計畫，常常要靠高等武器、魔王掉落的傳奇或珠寶才成立。開局只需要先決定職業和昇華；要不要轉成目標技能，請在檢查點用自己角色的匯出檔量測後再決定（`switch` 與 `bridge` 只列門檻和成對比較，不給轉職等級）。細節見 `docs/research/2026-11-30-retro-fixes.md`。

資料來源與原則：所有數字來自 PoB-PoE2 的計算；不呼叫 poe.ninja 的內部 API；交易所只產生搜尋連結，不會自動搜尋、購買或密人。`vendor/`（PoB 原始碼）與 `data/builds/`（下載的公開 build）不在版本庫內，由 `scripts/setup.sh` 與研究腳本取得。
