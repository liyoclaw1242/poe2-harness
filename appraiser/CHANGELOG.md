# appraiser 更新紀錄 / Changelog

每個版本先寫繁體中文，再寫英文。發行說明就是該版本的這一段。
Each version is written in Traditional Chinese first, then in English. A release's notes are its entry here.

## 0.4.1

國際服、遊戲用繁體中文時，傳奇物品改用名稱對照查價；聯盟清單在啟動時自動更新一次。

On the international realm with the game in Traditional Chinese, uniques are now priced by their name; the league list is refreshed once at start.

- 繁體中文的已鑑定傳奇在國際服先依名稱對照表（取自 poe2db.tw，CC BY-NC-SA 3.0，放在 data 資料夾）找出英文名稱，只以名稱搜尋，不再要你從候選中挑選。面板顯示「依名稱對照：（英文名稱）」；「選擇其他」與「都不是」照舊可用。若詞綴明確指向另一件傳奇，仍以名稱為準，另一件列在候選第二位。對照表中沒有的名稱照舊依詞綴辨識。
- 啟動約 5 秒後，若已選聯盟，會向交易網站取得一次聯盟清單，讓新聯盟（例如 1.0 的聯盟）出現。可在設定取消勾選「啟動時更新聯盟清單」。第一次啟動（尚未選聯盟）時照舊不送任何請求。
- 若已選聯盟不在最新清單中，設定視窗與下一次查價會提示「已選聯盟「…」已不在最新清單，請到設定選新聯盟」；程式不會自動更換聯盟。

- A Traditional Chinese unique on the international realm is first looked up in a name table (from poe2db.tw, CC BY-NC-SA 3.0, in the data folder) and searched by its English name only, instead of asking you to pick among candidates. The panel says "Matched by name: (English name)"; "choose another" and "none of these" still work. If its modifiers point at another unique with confidence, the name still wins and the other is listed second. A name the table lacks is identified by its modifiers as before.
- About 5 s after start, when a league is chosen, the league list is fetched once from the trade site so a new league (such as 1.0's) appears. Untick "Refresh the league list at start" in the settings to turn it off. The first start (no league chosen yet) still sends nothing.
- When the chosen league is not in the fresh list, the settings window and the next check say "The chosen league “…” is no longer in the latest list; choose a new league in the settings"; the league is never changed by itself.

## 0.4.0

改用 Path of Building 1.0 的遊戲資料（PoB 0.25.0，76a451c47）：物品基底、詞綴、傳奇與物品比較都依 1.0 計算。

The appraiser now uses Path of Building's 1.0 game data (PoB 0.25.0, 76a451c47): bases, modifiers, uniques and the item compare all follow 1.0.

- 基底改以遊戲中的名稱辨識（1.0 改名的基底、新的匕首與劍都認得）；同名的多個基底取 PoB 的預設那一個。
- 輕盾現在算作「輕盾」類別：輕盾上的傳奇能被辨識，未知基底的輕盾也能算出物品等級上限。
- 物品比較支援第三組武器：「第 3 組」、「三組」與「第 1, 3 組」的技能都標出實際使用的武器組，第三組的武器欄位也有名稱。
- 已知限制：PoB 尚未更新它的交易詞綴清單，在它更新之前：1.0 改寫過文字的詞綴，有一部分（約 6%）可能對不到交易網站的詞綴而不列入估價；少數詞綴（約 0.9%，0.5 時約 0.3%）可能對到另一個交易詞綴；六件傳奇（Kaom's Heart、Double Vision、The Taming 與三個護符）只會列為候選，不會直接辨識。在 app 中下載最新的交易清單可以補上詞綴的部分。

- Bases are recognised by their in-game name (1.0's renamed bases and the new daggers and swords included); when several bases share a name, PoB's default one is used.
- Bucklers are now their own class: uniques on bucklers are identified, and a buckler of unknown base gets an item-level cap.
- The item compare knows the third weapon set: skills on "Set 3", "All" or "Sets 1, 3" name the set they are measured with, and set 3's weapon slots are named.
- Known limits until PoB refreshes its list of trade stats: some lines of mods that 1.0 reworded (about 6%) may not match a trade stat and go unpriced; a small share of lines (about 0.9%, up from 0.3%) may match a different trade stat; and six uniques (Kaom's Heart, Double Vision, The Taming and three charms) are offered as candidates instead of identified. Downloading the current trade lists in the app fills the gap for modifier lines.

## 0.3.4

「我擁有的」清單的數量改由第二次辨識讀取：同一張畫面中，每一格圖示左上角的白色數字被剪下、拼成一張圖再讀一次，捲動過的畫面也能讀到每一格。

The "I have" list's quantities now come from a second recognition: each cell's white number is cut from its icon's corner in the same capture, laid out in one picture and read again, so scrolled screens read every cell too.

- 每按一次仍只擷取一次畫面，最多做兩次文字辨識；拼圖只在記憶體中，不存檔、不寫進記錄檔。第二次辨識失敗時，第一次的結果照用。
- 格子的判定改為依名稱的欄位對齊與圖示角落的白色數字，不再需要先讀到數量；置中的分類標題沒有圖示，不算格子。
- 小於 10 的價格保留兩位有效數字（0.03、0.42、2.4），不再顯示為 0。數量未讀到的格子顯示為「?x」，「詳細」寫「數量未讀到」，並列出數量讀取讀到的數字。
- 開發：新增 `appraiser dev tiles`，用存下的截圖與文字框重跑名稱與剪圖，比對其他辨識引擎（不讀螢幕、不連網，只寫指定的兩個檔案）。Windows 煙霧測試的格子改用小數字、金色色塊、等級標記與四位數，並要求每一格的數量都來自第二次辨識。

- Still one capture per press and at most two recognitions; the mosaic stays in memory, never saved or logged. If the second read fails, the first read's result stands.
- A cell is now decided by its name's column alignment and white digits in its icon corner, not by a quantity read first; centred section headers have no icon and are not cells.
- Prices under 10 keep two significant digits (0.03, 0.42, 2.4) instead of showing 0. A cell whose quantity was not read shows as "?x", Details says "quantity not read" and lists what the quantity pass read.
- Development: new `appraiser dev tiles` re-runs the name stage and tile builder on a saved screenshot and word boxes to compare other recognition engines (no screen, no network, writes only the two given paths). The Windows smoke grid uses small digits, a gold patch, a tier mark and a four-digit number, and requires every cell's quantity to come from the second recognition.

## 0.3.3

同一個獎勵清單熱鍵（預設 Ctrl+F4）現在也能為通貨交易的「我擁有的」清單標價：按一次，程式讀出每一格的數量與名稱，精靈說出看到幾項、可估價的合計與最多的一項。

The same reward key (Ctrl+F4 by default) now also prices the currency exchange's "I have" list: one press reads each cell's quantity and name, and the spirit says how many items it has seen, the priced total and the largest one.

- 每按一次仍只複製一次畫面（只留在記憶體中），讀取範圍改為遊戲視窗左側 60%；符形組合清單仍只從左側 40% 讀取，在 1080p、1440p、4K 下的縮放比例和之前相同。畫面上有符形組合清單時，仍以它為準。
- 數量是畫面上的小字，由文字辨識讀出，可能讀錯，所以合計只是大約的數字；「詳細」會列出每一行讀到的文字。沒有讀到數量的物品顯示為「1?」，不計入合計；跨兩行的名稱會合併；帶等級的未切割寶石只顯示名稱，不標價。
- 氣泡依總價由高到低列出（最多 12 行，其餘在「詳細」），並顯示可估價的合計。氣泡開著時再按一次會把目前畫面的項目加進清單（同一物品取最新的數量）；關閉氣泡、停留時間結束、讀到符形組合清單，或換了聯盟、伺服器、語言時重新開始。
- 價格：清單上出現的每種兌換類型各向 poe.ninja 查一次（最多 14 種），共用 30 分鐘快取。台服只列出名稱與數量。
- 名稱、數量與合計不寫進記錄檔、不寫進任何檔案，也不會放進回報連結；記錄檔只寫讀到幾行、花了多久。
- 開發：Windows 煙霧測試新增一步，假遊戲視窗改畫一張英文的「我擁有的」格子，從同一個熱鍵路徑讀回並比對每一格；符形組合那一步不變。

- Still one copy per press (in memory only); the read now covers the left 60% of the game window. The Remnant list is still read only from the left 40%, at the same scale as before at 1080p, 1440p and 4K, and wins whenever one of its rows is on screen.
- The quantities are small text read by text recognition and may be misread, so totals are approximate; Details shows the text read for each row. A name whose quantity was not read shows as "1?" and is left out of the total; names wrapped onto two lines are joined; an uncut gem with its level is shown without a price.
- The bubble lists the rows by total, highest first (at most 12, the rest in Details), with the priced total. While the bubble is open, another press adds what the screen shows now (the same item keeps its latest quantity); closing the bubble, the linger time, a Remnant list, or a change of league, realm or language starts afresh.
- Prices: each exchange type present is asked of poe.ninja once (up to 14), through the 30-minute cache. The Taiwan realm lists names and quantities only.
- Names, quantities and totals never reach the log, any file or a report link; the log says only how many rows were read and how long it took.
- Development: the Windows smoke test gains a step where the decoy window draws an English "I have" grid instead, read back through the same key's path cell by cell; the Remnant step is unchanged.

## 0.3.2

新增「符形組合」（Remnant）獎勵清單的標價：遊戲不讓這份清單被複製，所以改成在清單上按獎勵清單熱鍵（預設 Ctrl+F4），程式複製一張遊戲畫面到記憶體，用 Windows 內建的文字辨識讀出每一行，再由精靈說出價格。

Pricing for the Runes of Aldur remnant reward list: the game does not copy its rows, so over the list you press the reward key (Ctrl+F4 by default); the app copies the game window once into memory, reads each row with Windows' own text recognition, and the spirit says the prices.

- 一次按鍵只複製一次畫面，不存檔、不傳送，也不送任何按鍵給遊戲；掃描進行中再按會被略過。
- 每一行「N x 名稱」都要和伺服器的物品清單完全相符才算辨識（另有少數已知的辨識錯字對照），價格是 N × poe.ninja 的兌換價，每份清單最多查三種物品類型，和查價共用快取。台服只列出物品與數量，沒有價格。
- 精靈說出選項數和總價最高的一行；氣泡依畫面順序列出每一行與總價，無法辨識的照讀到的文字顯示。「詳細」顯示單價和讀到的原文（原文不寫進記錄檔）。
- 新設定：獎勵清單熱鍵（留空即關閉）、獎勵清單語言（自動、英文、繁體中文）。需要視窗或無邊框模式，以及該語言的 Windows 文字辨識功能。
- 開發：Windows 煙霧測試新增一步，在假遊戲視窗上畫出英文清單，從獎勵熱鍵的同一路徑讀回並比對每一行。

- One press makes one copy, never saved or sent, and sends nothing to the game; a press during a scan is dropped.
- A `N x name` row counts only when it matches the realm's item list exactly (plus a short table of known reading confusions); its price is N × poe.ninja's exchange value, at most three item types per list, through the price check's cache. The Taiwan realm lists the rows without prices.
- The spirit says how many options there are and which row has the highest total; the bubble lists every row in screen order with its total, unrecognised rows as read. Details shows unit prices and the lines as read (never written to the log).
- New settings: the reward key (empty turns it off) and the reward list's language (automatic, English, Traditional Chinese). Needs windowed or borderless mode and Windows' text recognition for that language.
- Development: the Windows smoke test gains a step that draws an English list on the decoy window and reads it back through the reward key's own path, row by row.

## 0.3.1

在 Windows 上，查價結果改由一隻原創的粒子精靈管家告訴你，取代原本跟著游標出現的面板。精靈停在你選的畫面位置，用一句固定的句子說出面板上已有的數字；背後沒有 AI，只是模板。

On Windows, a price check's result now comes from an original particle-spirit butler instead of the panel that opened at the cursor. The spirit waits where you choose on the screen and says, in one fixed sentence, the numbers the panel already shows; there is no AI behind it, only templates.

- 精靈：由光點組成的小精靈，只在遊戲在最前面時出現（打開本程式的設定等視窗時也保留），換到其他程式就隱藏；精靈周圍的透明區域點擊會穿到遊戲。外觀三種：青色慢慢飄（待命、已有結果）、亮青色光點旋轉（查詢中、等待速率限制、PoB 計算中）、琥珀色（查無掛單、出錯、需要你處理）。
- 對話氣泡：每次按查價熱鍵，氣泡說一句模板句（例如最低價與中位數、poe.ninja 行情、比較結果摘要、錯誤說明），下方是搜尋、交易、複製連結、回報、關閉。按「詳細」在氣泡裡展開原本面板的全部內容，篩選、搜尋、鎖定（Ctrl+F3、釘選）與 Ctrl+F1 都照舊。句子只用面板已有的數字，不做「值得、划算」之類的評語。
- 氣泡關閉：關閉、Esc、下一次查價，或放開 Ctrl 且游標離開氣泡後經過設定的秒數（預設 6 秒，0 表示一直留著）。鎖定的氣泡不會自動收起。
- 新設定：精靈位置（四個角或右側中間，預設右側中間）、精靈動態（平穩或關閉；平穩時最後一次變化 20 秒後靜止，系統要求減少動態時一律靜止）、氣泡停留秒數（0–60，預設 6）。
- 視窗模式與 macOS 維持原本的面板。這一輪不能拖曳精靈。
- 修正：本程式啟動時不再搶走遊戲的前景（隱藏的選單視窗在建立時取得了焦點）。
- 開發：CI 新增 Windows 煙霧測試，在 Windows 主機上實際開啟精靈視窗，逐步檢查顯示、視窗樣式、位置、形狀、焦點與畫面像素，並確認三種已知錯誤都會被抓到；草稿發行要等它通過。發行的程式不含這個測試模式。

- The spirit: a small spirit of glowing motes, shown only while the game is in front (it stays while one of this app's windows, such as the settings, is in front) and hidden when another program is; clicks on the transparent area around it reach the game. Three looks: teal, drifting slowly (ready, a result shown); bright teal with orbiting motes (a search in flight, a rate-limit wait, PoB calculating); amber (no listings, an error, something for you to do).
- The bubble: each price check opens a bubble with one template sentence (the lowest and median price, the poe.ninja price, a compare summary, an error) and Search, Trade, Copy link, Report and Close. Details expands the bubble into the whole panel, where filters, Search, locking (Ctrl+F3, Pin) and Ctrl+F1 work as before. The sentences use only numbers the panel shows and never judge an item.
- Closing: Close, Esc, the next price check, or the set number of seconds after Ctrl is released with the cursor away from the bubble (6 by default; 0 keeps it). A locked bubble never closes by itself.
- New settings: the spirit's position (a corner or the right edge's middle, the default), its motion (calm or off; calm rests 20 s after the last change, and reduced motion in the system always stops it) and how long the bubble stays (0–60 s, 6 by default).
- Window mode and macOS keep the panel. The spirit cannot be dragged in this round.
- Fix: starting the app no longer takes the foreground from the game (the hidden menu window took focus when it was created).
- Development: CI runs a Windows smoke test that opens the real spirit window on a Windows runner and checks, step by step, its visibility, window styles, position, shape, focus and pixels, and that three known bugs are caught; a draft release waits for it. The released program does not contain this test mode.

## 0.2.1

新增物品比較：貼上一次 Path of Building 匯出代碼，查價時就能看到物品換上後對組建的影響，藥劑、護符與珠寶也能比較，並可選擇主要技能。Path of Building 在你的電腦上執行（`engine` 資料夾），不連網。

Adds item compare: paste your Path of Building export code once, and priced items show what swapping them in changes for your build, flasks, charms and jewels included, with a main skill you can choose. Path of Building runs on your computer (the `engine` folder) with no connection.

- 物品比較（目前只支援英文客戶端的物品文字，中文之後支援）：在貼上視窗（系統匣選單「組建代碼…」）貼上 Path of Building 的匯出代碼（代碼本身，不開啟連結），組建會存成設定資料夾中的 `build.txt`，並顯示職業、昇華、等級、主要技能與儲存日期。之後查價的英文物品，面板在價格下方多一段「與我的組建比較」：每個可裝備欄位一列，列出主要技能倍率、Full DPS 比例、有效生命變化、生命與能量護盾、抗性、屬性與需求的變化。數值都是 PoB 的計算結果；價格不會等待比較。設定視窗可「移除組建」。
- 選擇主要技能：設定視窗的組建列下方可選擇比較時計算的主要技能（列出每個有數值的技能、它的武器組與等級；預設為「自動」，即數值最高的技能）。選擇會存成設定資料夾中的 `build-main.txt`；貼上新組建或移除組建時清除；組建改變後若選擇已不符合，會改回自動並在組建列說明。組建列與比較段落標示使用的主要技能與「（自動）」或「（已選擇）」，比較段落也標示比較的武器組（選擇第 2 組武器的技能時，與第 2 組武器比較）。
- 閒置時停止 PoB：新設定「閒置時停止 PoB」（永不、10、30 或 60 分鐘，預設永不）。停止後組建仍保留，下一次比較顯示「正在啟動 PoB…」並重新載入組建。
- 組建來自較新的 Path of Building（未知的天賦樹版本或較新的目標版本）時，貼上視窗會說明無法讀取並請你在新版推出後更新估價器，組建不會儲存；過去這類代碼可能被當成可讀取並顯示錯誤的資料。組建列也會顯示估價器內建的 PoB 版本。
- 藥劑、護符與珠寶也能比較：藥劑與護符照 PoB 物品提示框的方式計算「啟用這個藥劑／護符」的變化（已裝備的同類物品列出供參考，不視為被取代；同名物品已啟用、或組建的護符欄位已用滿時會說明）；珠寶在每個已配置的天賦珠寶插槽與物品珠寶插槽各一列，依 PoB 的欄位順序，天賦插槽以 PoB 的編號顯示（珠寶插槽 1、2…）。數值完全沒有變化時顯示「顯示的數值沒有變化」；沒有可放的插槽時顯示一行說明。

- Item compare (English client items only for now; Chinese later): paste your Path of Building export code in the paste window (tray menu: Build code…; the code itself, links are not opened). The build is stored as `build.txt` in the settings folder and a build line shows its class, ascendancy, level, main skill and saved date. A priced English item's panel then gains "Compare with my build" under the prices: one row per slot it can go in, with the main skill's multiple, Full DPS ratio, EHP change, life and energy shield, resistances, attributes and requirement notes. The values are PoB's calculations; prices never wait for the compare. The settings window has Remove build.
- Main skill choice: under the build line, the settings window lists each skill with a value, its weapon set and level, to choose which one the compare measures (default "automatic", the highest value). The choice is stored as `build-main.txt` in the settings folder, cleared by a new paste or Remove build, and falls back to automatic with a note on the build line when the build no longer holds it. The build line and the compare section show the main skill used and "(automatic)" or "(chosen)"; the section also names the weapon set compared against (choosing a weapon set 2 skill compares against weapon set 2).
- Idle stop: a new setting, "Stop PoB when idle" (never, 10, 30 or 60 minutes; never by default). The build stays saved; the next compare shows "starting PoB…" and loads it again.
- A build made with a newer Path of Building (an unknown passive tree version or a newer target version) is not saved; the paste window says it can't be read and to update appraiser when a new version is out. Such codes could before be saved with wrong facts. The build line also shows the appraiser's PoB version.
- Flasks, charms and jewels are compared too: a flask or charm shows what activating it changes, as PoB's item tooltip measures it (the equipped ones of that kind are named for reference, not as replaced; an active item with the same name and a build already using all its charm slots are noted); a jewel gets one row per allocated passive tree socket and item jewel socket, in PoB's slot order, tree sockets numbered as PoB numbers them (Jewel socket 1, 2…). A row where nothing changes says "No change in the values shown"; a jewel no socket takes gets one line.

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
