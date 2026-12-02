# 發行前檢查清單 / Release checklist

## 繁體中文

每次發行前由擁有者依序完成。任何一步失敗就停下，不要推送標記。

1. **乾跑**：在 GitHub 的 Actions 頁面手動執行 `appraiser-release`（workflow_dispatch）。必須全部通過；在記錄中確認 zip 的檔案清單、`meta.json` 的 PoB 提交與 SHA-256。乾跑不保存 zip。
2. **推送標記**：確認 `Cargo.toml` 的 `[workspace.package] version` 與 `CHANGELOG.md` 已更新，且該提交已在 `main` 上，然後推送 `appraiser-v{版本}` 標記。工作流程會建置並建立**草稿**發行（只有擁有者看得到；標記本身是公開的）。
3. **在 Windows 上試跑草稿的 zip**：從草稿發行下載 zip，核對 `SHA256SUMS.txt`，解壓縮到一個**全新的資料夾**，在沒有舊設定的情況下執行 `appraiser-tray.exe`：
   - 第一次啟動會開啟設定視窗，看得到「自動檢查更新」與下方的隱私說明。
   - 查一件物品的價格；系統匣選單的版本號碼與設定頁底部的版本一致。
   - `appraiser.exe --version` 在命令提示字元中顯示同一個版本。
4. **防毒誤判檢查**：把 `appraiser-tray.exe` 與 `appraiser.exe` 上傳到 VirusTotal。若有廠商誤判，向該廠商回報誤判；Microsoft Defender 的誤判請透過 Microsoft 官方的檔案提交入口（Microsoft Security Intelligence 的 submission 頁面）回報。記下結果。
5. **發布草稿**：第 3、4 步都沒問題，才在發行頁面手動按「發布」。有問題就刪除草稿與標記（`git push --delete origin appraiser-v{版本}`），修正後從第 1 步重來。

撤回有問題的版本：把該發行標成「預先發行版本」（prerelease），程式的更新檢查會忽略它；舊版 zip 保留在發行頁面供使用者回復。

## English

The owner does these in order before every release. Stop at any failed step; do not push the tag.

1. **Dry run**: run `appraiser-release` by hand from the Actions page (workflow_dispatch). It must be green; check the zip listing, `meta.json`'s PoB commit and the SHA-256 in the log. The dry run keeps no zip.
2. **Push the tag**: make sure `[workspace.package] version` in `Cargo.toml` and `CHANGELOG.md` are updated and the commit is on `main`, then push the tag `appraiser-v{version}`. The workflow builds and creates a **draft** release (visible to the owner only; the tag itself is public).
3. **Run the draft's zip on Windows**: download the zip from the draft release, compare it with `SHA256SUMS.txt`, extract it into a **fresh folder** and start `appraiser-tray.exe` with no earlier settings:
   - The first start opens the settings window, showing "Check for updates automatically" with the privacy line beneath.
   - Price one item; the version in the tray menu equals the one at the foot of the settings.
   - `appraiser.exe --version` in a command prompt prints the same version.
4. **False-positive check**: upload `appraiser-tray.exe` and `appraiser.exe` to VirusTotal. Report any false positive to that vendor; for Microsoft Defender use Microsoft's official file submission portal (Microsoft Security Intelligence submissions). Note the result.
5. **Publish the draft**: only when steps 3 and 4 are clean, press Publish on the releases page. Otherwise delete the draft and the tag (`git push --delete origin appraiser-v{version}`), fix, and start again at step 1.

Withdrawing a bad release: mark it as a prerelease; the app's update check ignores it. Older zips stay on the releases page for anyone going back.
