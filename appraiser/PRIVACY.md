# 隱私說明 / Privacy

## 繁體中文

appraiser 是在你自己的電腦上執行的查價工具。它沒有自己的伺服器，不收集使用統計（沒有遙測），不使用 cookie，也從不傳送你的帳號資料（不需要登入，不讀取也不送出遊戲網站的登入工作階段或任何密碼）。

程式只會連線到下列主機，而且每個主機只收到下面寫的內容：

| 主機 | 何時連線 | 對方收到什麼 |
|---|---|---|
| 交易網站：`www.pathofexile.com`（國際服）或 `pathofexile.tw`（台服） | 你查價、按「搜尋」、更新聯盟或資料清單時；以及啟動約 5 秒後取得一次聯盟清單（只在已選聯盟時；可在設定取消勾選「啟動時更新聯盟清單」關閉） | 你要求的物品搜尋條件（例如詞綴與數值範圍）與聯盟名稱，以及程式的 User-Agent（`poe2-harness-appraiser/版本`） |
| `poe.ninja` | 查價時（只在國際服） | 要查的聯盟與物品種類，以及 User-Agent |
| `api.github.com` | 檢查更新：啟動 30 秒後，之後每天最多一次；或你在系統匣選單按「檢查更新」 | 只有一個讀取發行清單的請求與 User-Agent（以及上次回應的 ETag，用來判斷有沒有變動）。不含任何關於你或你電腦的資料 |
| `github.com` 與 GitHub 的下載主機 | 只有在你按「開啟下載頁面」、「所有版本」或「回報問題」時，由**你的瀏覽器**開啟 | 與一般瀏覽網頁相同；程式本身不會從這些主機下載任何東西 |

連線時對方一定會看到你的 IP 位址，這是網路連線的本質，程式無法隱藏。

物品比較：你貼上的 PoB 匯出代碼存成設定資料夾中的 `build.txt`（只有你的帳號能讀取），按「移除組建」就會刪除。比較由 Path of Building 在你的電腦上計算：它是第二個 `appraiser-tray` 程序（`appraiser-tray --engine`），不連線到任何主機。組建代碼與物品文字都不會寫進記錄檔，也不會傳送到任何地方。你在設定視窗選擇的主要技能存成同一資料夾中的 `build-main.txt`，只包含技能群組的編號（index）、技能名稱與武器組標示（例如「Set 1」），同樣只有你的帳號能讀取；改回自動、貼上新組建或移除組建時刪除。

獎勵清單（Remnant）與通貨交易的「我擁有的」清單：只有在你按下獎勵清單熱鍵、而且遊戲在最前面時，程式才會把遊戲視窗的畫面複製一份到記憶體，用 Windows 內建的文字辨識讀出遊戲視窗左側 60% 的文字。每按一次只複製一次畫面，最多做兩次文字辨識：第一次讀整個範圍；「我擁有的」清單另外從同一張畫面剪下每一格圖示左上角的數量、拼成一張圖再讀一次（不會再擷取畫面）。畫面與這張拼圖只留在記憶體中，不會存檔、不會傳送到任何地方，也不寫進記錄檔。讀到的文字、物品名稱、數量與合計都不寫進記錄檔、不寫進任何檔案，也不會出現在回報問題的連結裡。這個範圍內的其他文字（例如聊天訊息、其他玩家的名稱）也會被讀到。符形組合清單的「詳細」和以前一樣，列出左側 40% 讀到的各行（其中可能有聊天訊息）；「我擁有的」清單的「詳細」只列出配對到數量的格子與無法辨識的格子讀到的文字，以及數量讀取讀到的數字，不列出其他文字。

留在你電腦上的資料：設定（`%APPDATA%\poe2-harness-appraiser`，含 `settings.json` 與記錄檔 `tray.log`）與快取（`%LOCALAPPDATA%\poe2-harness-appraiser`，含聯盟與資料清單、poe.ninja 價格、上次檢查更新的時間與發行清單）。這些檔案不會被上傳。記錄檔只寫下請求的方法、主機、路徑與狀態碼，不寫搜尋內容。

### 如何關閉更新檢查

開啟系統匣選單的「設定…」，取消勾選「自動檢查更新」並按「儲存」。關閉後程式不會再自行連線到 `api.github.com`；你仍可隨時從系統匣選單手動「檢查更新」。

## English

appraiser is a price checker that runs on your own computer. It has no server of its own, collects no usage statistics (no telemetry), uses no cookies, and never sends account data (no login; it neither reads nor sends a game-site login session or any password).

The app connects only to the hosts below, and each receives only what is listed:

| Host | When | What it receives |
|---|---|---|
| Trade site: `www.pathofexile.com` (international) or `pathofexile.tw` (Taiwan) | When you check a price, press Search, or refresh the league or data lists; and once about 5 s after start for the league list (only when a league is chosen; untick "Refresh the league list at start" in the settings to turn it off) | The item search you asked for (for example modifiers and value ranges) and the league, plus the app's User-Agent (`poe2-harness-appraiser/version`) |
| `poe.ninja` | When you check a price (international realm only) | The league and the kind of item looked up, plus the User-Agent |
| `api.github.com` | The update check: 30 s after start and then at most once a day, or when you choose "Check for updates" in the tray menu | One request for the release list with the User-Agent (and the ETag of the last answer, to tell whether it changed). Nothing about you or your computer |
| `github.com` and GitHub's download hosts | Only when you press "Open the download page", "All versions" or "Report a problem", opened by **your browser** | The same as visiting any web page; the app itself downloads nothing from them |

Every host you connect to sees your IP address; that is how networks work and the app cannot hide it.

The Remnant reward list and the currency exchange's "I have" list: only when you press the
reward-list key while the game is in front does the app copy the game window's picture into memory
and read the text of the left 60% of the game window with Windows' own text recognition. One copy
per press and at most two recognitions: the first reads that part; for the "I have" list a second
reads one picture made in memory from the same copy (each cell's quantity, cut from its icon's
corner), never a second copy of the screen. The picture and that mosaic stay in memory only and are
never saved, sent anywhere or logged. The text read, the
item names, quantities and totals are never written to the log or any file, and never put in a
report link. Other text in that part (chat lines, other players' names) is read too. For a Remnant
list, the bubble's Details shows the lines read in the left 40% as before (chat lines there may
appear); for the "I have" list it shows only the text of the cells paired with a quantity and of
unrecognised cells, and the digits the quantity pass read, never the rest of the read.

Item compare: the PoB export code you paste is stored as `build.txt` in the settings folder (readable by your account only) and deleted by "Remove build". The compare is calculated on your computer by Path of Building, running as a second `appraiser-tray` process (`appraiser-tray --engine`) that connects to no host. Neither the build code nor item text is written to the log or sent anywhere. The main skill you choose in the settings window is stored as `build-main.txt` in the same folder, holding only the socket group's index, the skill name and its weapon-set label (such as "Set 1"), readable by your account only; it is deleted when you go back to automatic, paste a new build or remove the build.

What stays on your computer: settings (`%APPDATA%\poe2-harness-appraiser`, with `settings.json` and the log `tray.log`) and the cache (`%LOCALAPPDATA%\poe2-harness-appraiser`, with the league and data lists, poe.ninja prices, and the time and release list of the last update check). None of it is uploaded. The log records a request's method, host, path and status, never the search itself.

### Switching off the update check

Open "Settings…" from the tray menu, untick "Check for updates automatically" and press Save. The app then never contacts `api.github.com` on its own; you can still choose "Check for updates" in the tray menu at any time.
