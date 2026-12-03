# appraiser 更新紀錄 / Changelog

每個版本先寫繁體中文，再寫英文。發行說明就是該版本的這一段。
Each version is written in Traditional Chinese first, then in English. A release's notes are its entry here.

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
