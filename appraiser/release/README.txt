appraiser — Path of Exile 2 查價工具 / price checker for Path of Exile 2
=======================================================================

（English follows the Chinese text.）

【執行】
1. 把整個 zip 解壓縮到一個你有寫入權限的資料夾（例如「文件」底下），不要只拖出 exe。
   資料夾內必須保留 data 資料夾，程式靠它辨識物品。
2. 執行 appraiser-tray.exe。程式會出現在工作列右下角的系統匣（可能在「^」裡）。
   第一次啟動會開啟設定視窗：先按「更新聯盟清單」並選擇聯盟。
3. 在遊戲中把滑鼠移到物品上，按 Ctrl+F2 查價；Ctrl+F3 讓面板固定不關；Ctrl+F1 在遊戲與面板間切換。
   快捷鍵可在設定中更改。
4. appraiser.exe 是命令列版本（進階用途），在命令提示字元中執行 appraiser.exe --help 查看用法。

【Windows SmartScreen】
這個程式沒有程式碼簽章，第一次執行時 Windows 可能顯示「Windows 已保護您的電腦」。
請確認檔案來自本專案的 GitHub 發行頁面後，按「其他資訊」，再按「仍要執行」。
可以用 SHA256SUMS.txt（發行頁面上與 zip 放在一起）核對下載的 zip：
在 PowerShell 執行 Get-FileHash 檔名.zip，比對結果。

【需要 WebView2】
介面使用 Microsoft Edge WebView2 Runtime。Windows 10（最新更新）與 Windows 11 通常已內建。
如果程式啟動後沒有任何視窗或系統匣圖示，請從 Microsoft 官方網站下載安裝
「Microsoft Edge WebView2 Runtime」（Evergreen Bootstrapper），再執行一次。

【設定與資料存放位置】
- 設定與記錄：%APPDATA%\poe2-harness-appraiser（settings.json、tray.log）
  系統匣選單的「開啟設定資料夾」會直接開啟這裡。
- 快取：%LOCALAPPDATA%\poe2-harness-appraiser
更新版本時用新的資料夾取代舊的即可，設定會保留。

【更新與回到舊版】
程式會在啟動 30 秒後與之後每天最多一次檢查是否有新版本（可在設定中關閉）。
有新版本時會詢問你；按「開啟下載頁面」會在瀏覽器開啟該版本的頁面，請自行下載新的 zip。
程式不會自動下載或替換任何檔案。
遊戲改版後，會以新的修正版本（含新的資料包）發行；資料包不會單獨下載。
舊版本的 zip 都留在發行頁面上，想回到舊版時下載舊的 zip 即可。

【解除安裝】
1. 從系統匣選單選「結束」。
2. 刪除解壓縮出來的資料夾。
3. 如果也要刪除設定與快取，刪除上面兩個 poe2-harness-appraiser 資料夾。
程式不寫入登錄檔，也沒有安裝程式。

【程式會連線到哪裡】
只有四類主機：交易網站（www.pathofexile.com 或 pathofexile.tw）、poe.ninja、
api.github.com（檢查更新），以及你自己按下按鈕時，由瀏覽器開啟的 GitHub 頁面與 GitHub 下載主機。
程式從不傳送帳號資料，不使用 cookie，沒有使用統計。
詳細內容請看同一資料夾中的 PRIVACY.md。

其他檔案：CHANGELOG.md（更新紀錄）、LICENSE（本程式授權）、
THIRD-PARTY-NOTICES.txt（Path of Building 資料、poe2db.tw 的傳奇中文名稱對照表 data/unique_names_zh_tw.json
與所用 Rust 套件的授權）。
本工具與 Grinding Gear Games 無關，亦未獲其認可。


English
=======

[Running]
1. Extract the whole zip into a folder you can write to (for example under Documents); do not drag
   out only the exe. Keep the data folder beside the programs: it is what items are read with.
2. Run appraiser-tray.exe. The app lives in the system tray at the bottom right of the taskbar
   (perhaps under "^"). The first start opens the settings: press "Refresh leagues" and choose a
   league.
3. In the game, hover an item and press Ctrl+F2 to check its price; Ctrl+F3 keeps the panel open;
   Ctrl+F1 moves focus between the game and the panel. The hotkeys can be changed in the settings.
4. appraiser.exe is the command-line version (advanced); run appraiser.exe --help in a command
   prompt for its usage.

[Windows SmartScreen]
The program is not code-signed, so Windows may show "Windows protected your PC" on the first run.
Make sure the file came from this project's GitHub releases page, then press "More info" and
"Run anyway". You can check the downloaded zip against SHA256SUMS.txt (published beside the zip):
run Get-FileHash <name>.zip in PowerShell and compare.

[WebView2 is needed]
The interface uses the Microsoft Edge WebView2 Runtime, which Windows 10 (up to date) and
Windows 11 usually have. If no window or tray icon appears, install the
"Microsoft Edge WebView2 Runtime" (Evergreen Bootstrapper) from Microsoft's official website and
run the program again.

[Where settings and data live]
- Settings and log: %APPDATA%\poe2-harness-appraiser (settings.json, tray.log); the tray menu's
  "Open the settings folder" opens it.
- Cache: %LOCALAPPDATA%\poe2-harness-appraiser
To update, replace the old folder with the new one; the settings are kept.

[Updates and going back]
The program checks for a newer version 30 s after start and then at most once a day (this can be
switched off in the settings). When there is one it asks; "Open the download page" opens that
version's page in your browser, where you download the new zip yourself. The program never
downloads or replaces files by itself.
After a game patch a patch release follows with a new data pack; the data pack is never a separate
download. Older zips stay on the releases page: to go back, download an older zip.

[Uninstalling]
1. Choose "Quit" in the tray menu.
2. Delete the extracted folder.
3. To remove the settings and cache too, delete the two poe2-harness-appraiser folders above.
The program writes no registry entries and has no installer.

[What the program connects to]
Four kinds of host only: the trade site (www.pathofexile.com or pathofexile.tw), poe.ninja,
api.github.com (the update check), and the GitHub pages and GitHub download hosts your browser opens
when you press a button. It never sends account data, uses no cookies and has no telemetry.
See PRIVACY.md in this folder for the details.

Other files: CHANGELOG.md (changes), LICENSE (this program's licence),
THIRD-PARTY-NOTICES.txt (licences of the Path of Building data, the poe2db.tw table of Chinese
unique names in data/unique_names_zh_tw.json, and the Rust crates used).
This tool is not affiliated with or endorsed by Grinding Gear Games.
