# appraiser 更新紀錄 / Changelog

每個版本先寫繁體中文，再寫英文。發行說明就是該版本的這一段。
Each version is written in Traditional Chinese first, then in English. A release's notes are its entry here.

## 未發行 / Unreleased

物品比較可以選擇主要技能、PoB 閒置時可自動停止，並在組建來自較新的 Path of Building 時說明原因。

Item compare can use a main skill you choose, can stop PoB when idle, and says so when a build comes from a newer Path of Building.

- 選擇主要技能：設定視窗的組建列下方可選擇比較時計算的主要技能（列出每個有數值的技能、它的武器組與等級；預設為「自動」，即數值最高的技能）。選擇會存成設定資料夾中的 `build-main.txt`；貼上新組建或移除組建時清除；組建改變後若選擇已不符合，會改回自動並在組建列說明。組建列與比較段落標示使用的主要技能與「（自動）」或「（已選擇）」，比較段落也標示比較的武器組（選擇第 2 組武器的技能時，與第 2 組武器比較）。
- 閒置時停止 PoB：新設定「閒置時停止 PoB」（永不、10、30 或 60 分鐘，預設永不）。停止後組建仍保留，下一次比較顯示「正在啟動 PoB…」並重新載入組建。
- 組建來自較新的 Path of Building（未知的天賦樹版本或較新的目標版本）時，貼上視窗會說明無法讀取並請你在新版推出後更新估價器，組建不會儲存；過去這類代碼可能被當成可讀取並顯示錯誤的資料。組建列也會顯示估價器內建的 PoB 版本。
- 藥劑、護符與珠寶也能比較：藥劑與護符照 PoB 物品提示框的方式計算「啟用這個藥劑／護符」的變化（已裝備的同類物品列出供參考，不視為被取代；同名物品已啟用、或組建的護符欄位已用滿時會說明）；珠寶在每個已配置的天賦珠寶插槽與物品珠寶插槽各一列，依 PoB 的欄位順序，天賦插槽以 PoB 的編號顯示（珠寶插槽 1、2…）。數值完全沒有變化時顯示「顯示的數值沒有變化」；沒有可放的插槽時顯示一行說明。

- Main skill choice: under the build line, the settings window lists each skill with a value, its weapon set and level, to choose which one the compare measures (default "automatic", the highest value). The choice is stored as `build-main.txt` in the settings folder, cleared by a new paste or Remove build, and falls back to automatic with a note on the build line when the build no longer holds it. The build line and the compare section show the main skill used and "(automatic)" or "(chosen)"; the section also names the weapon set compared against (choosing a weapon set 2 skill compares against weapon set 2).
- Idle stop: a new setting, "Stop PoB when idle" (never, 10, 30 or 60 minutes; never by default). The build stays saved; the next compare shows "starting PoB…" and loads it again.
- A build made with a newer Path of Building (an unknown passive tree version or a newer target version) is not saved; the paste window says it can't be read and to update appraiser when a new version is out. Such codes could before be saved with wrong facts. The build line also shows the appraiser's PoB version.
- Flasks, charms and jewels are compared too: a flask or charm shows what activating it changes, as PoB's item tooltip measures it (the equipped ones of that kind are named for reference, not as replaced; an active item with the same name and a build already using all its charm slots are noted); a jewel gets one row per allocated passive tree socket and item jewel socket, in PoB's slot order, tree sockets numbered as PoB numbers them (Jewel socket 1, 2…). A row where nothing changes says "No change in the values shown"; a jewel no socket takes gets one line.

## 0.2.0

新增物品比較：貼上一次 Path of Building 匯出代碼，查價時就能看到物品換上後對組建的影響。Path of Building 在你的電腦上執行（`engine` 資料夾），不連網。

Adds item compare: paste your Path of Building export code once, and priced items show what swapping them in changes for your build. Path of Building runs on your computer (the `engine` folder) with no connection.

- 物品比較（目前只支援英文客戶端的物品文字，中文之後支援）：在貼上視窗（系統匣選單「組建代碼…」）貼上 Path of Building 的匯出代碼（代碼本身，不開啟連結），組建會存成設定資料夾中的 `build.txt`，並顯示職業、昇華、等級、主要技能與儲存日期。之後查價的英文物品，面板在價格下方多一段「與我的組建比較」：每個可裝備欄位一列，列出主要技能倍率、Full DPS 比例、有效生命變化、生命與能量護盾、抗性、屬性與需求的變化。數值都是 PoB 的計算結果；價格不會等待比較。設定視窗可「移除組建」。

- Item compare (English client items only for now; Chinese later): paste your Path of Building export code in the paste window (tray menu: Build code…; the code itself, links are not opened). The build is stored as `build.txt` in the settings folder and a build line shows its class, ascendancy, level, main skill and saved date. A priced English item's panel then gains "Compare with my build" under the prices: one row per slot it can go in, with the main skill's multiple, Full DPS ratio, EHP change, life and energy shield, resistances, attributes and requirement notes. The values are PoB's calculations; prices never wait for the compare. The settings window has Remove build.

## 0.1.0

第一個公開版本：Windows x64 的可攜式 zip，不需安裝。

- 價格查詢：在遊戲中把滑鼠移到物品上按快捷鍵（預設 Ctrl+F2；Ctrl+F3 讓面板固定不關），面板顯示交易網站上的掛賣價格；支援國際服與台服、英文與繁體中文的物品文字，繁中客戶端也能在國際服查詢（堆疊物品以 id 查、傳奇以詞綴辨識）。
- 搜尋內容都看得見也改得了：詞綴勾選與上下限、偽屬性合計、物品屬性篩選（DPS、護甲、品質、物品等級、插槽、汙染）、稀有度、掛賣類型（預設「立即購買」）、買斷貨幣；「全選 / 全不選」、複製交易連結。
- poe.ninja 參考價（傳奇、通貨與兌換），可切換以混沌石、崇高石或神聖石顯示。
- 地圖鑰匙（Waystone）與碑牌可查價；未揭露的褻瀆詞綴、詞綴階級所需物品等級都會標示。
- 掛賣明細可展開；顯示掛賣時間。
- 改版日不當機：讀不懂的行會列出、清單過舊會提醒並可一鍵更新、網站回應格式改變時保留交易連結、聯盟清單抓取失敗時可手動輸入。
- 遵守交易網站的速率限制，達到上限時顯示等待；查詢太複雜時會說明原因且不重送。
- 介面預設繁體中文（也有英文）；佈景主題、強調色、字級、面板寬度與透明度、背景圖片；浮動選單、記錄視窗、可選的本機設定網頁。
- 執行檔較小、啟動時只建立必要的視窗。
- 新增：版本號碼、自動檢查更新（可關閉）、設定頁底部顯示版本與資料包資訊。

First public release: a portable zip for Windows x64, no installer.

- Price checks: hover an item in the game and press the hotkey (Ctrl+F2 by default; Ctrl+F3 keeps the panel open); the panel shows the trade site's listings. International and Taiwan realms, English and Traditional Chinese item text, and the Chinese client on the international realm (stackables by id, uniques by their modifiers).
- Every part of the search is visible and editable: modifiers with their bounds, pseudo totals, item property filters (DPS, armour, quality, item level, sockets, corrupted), rarity, listing type (Instant Buyout by default), buyout currency; select or clear all; copy the trade link.
- poe.ninja reference prices (uniques, currency and exchange), shown in chaos, exalted or divine.
- Waystones and tablets can be priced; unrevealed desecrated modifiers and the item level a tier needs are marked.
- Listing detail as a click-to-expand row, with the listing's age.
- Fails soft on patch day: unread lines are listed, out-of-date lists are flagged with a one-click update, a changed site keeps the trade link, and a league can be typed when the list cannot be fetched.
- Follows the trade site's rate limits and shows the wait; a search refused as too complex says why and is not sent again.
- Interface in Traditional Chinese by default (English too); themes, accent colour, font size, panel width and opacity, background image; floating menu, log window, optional localhost settings page.
- Smaller executables; only the windows needed are built at start-up.
- New: a version number, an update check (can be switched off), and the version and data pack shown at the foot of the settings.
