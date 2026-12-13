# Open Slide Pad

以 Rust 製作的 macOS 側邊瀏覽器，參考 [Slidepad](https://slidepad.app/) 的操作概念，採獨立介面與實作。網站使用 macOS 原生 **WKWebView**。視窗、狀態、快捷鍵與保存由 Rust 管理。HTML/CSS/JavaScript 僅用於本機控制面板，不需要 Node.js。

<img src="resources/AppIcon.png" width="80" alt="Open Slide Pad 滑出面板圖示">

<img src="docs/preview-light.png" width="300" alt="淺色首頁，示範網站資料"> <img src="docs/preview-dark.png" width="300" alt="深色首頁，示範網站資料">

側欄與內容區跟隨 macOS 明暗外觀。首頁和側欄優先顯示網站圖示，尚未取得時保留原本的彩色縮寫。寬視窗將名稱與網域分欄，窄視窗將網域放在名稱下方。上圖使用離線示範資料，展示四個常用網站和兩個臨時分頁。[視覺設計](docs/design.md) · [原生視窗歷史畫面](docs/preview.png)

## 執行

需要 macOS 13 以上、Rust 1.88 以上與 Xcode Command Line Tools。原生測試使用 Apple Silicon，Intel 尚未實測。

```sh
cargo run --locked
# 建置可直接開啟的 app
./scripts/bundle.sh
open "dist/Open Slide Pad.app"
```

如要安裝，請先結束舊版，再將 `dist/Open Slide Pad.app` 移至「應用程式」並取代同名 App。原有資料夾請保留。產物採本機 ad-hoc 簽章，未經 Apple Developer ID 公證。

## 開始使用

- 按 **⌘⇧Space** 或點選選單列圖示即可顯示或收合側欄。預設語言為英文，可在 **Settings → General → Language** 切換為繁體中文。
- 游標停在螢幕右側外緣約 180 毫秒就會滑出。可改到左側。相鄰螢幕交界的重疊部分不觸發。從邊緣滑出時，鍵盤焦點留在原來的 App，點進面板才會啟用 App 內快捷鍵。
- 游標離開約 650 毫秒後自動收合。由快捷鍵或選單開啟時，需先移入面板。圖釘能讓面板保持顯示。滑動動畫約 130 毫秒，開啟「減少動態效果」時只淡入淡出。
- 右鍵點選選單列圖示，可暫停邊緣感應 30 分鐘、僅用快捷鍵或選單列開啟、固定到下次收合，或在簡報期間暫停邊緣感應。只有「僅用快捷鍵或選單列開啟」會持續停用邊緣感應，直到手動重新啟用。

### 常用網站和臨時瀏覽

常用網站的圖示跟著起始網址，臨時分頁的圖示跟著目前網址。第一次開啟網站後，App 會嘗試讀取同一網站的 `/favicon.ico`。只在匯入書籤或開啟首頁時，不會為尚未瀏覽的網站連網。網站沒有提供相容圖示、要求登入或將圖示轉址時，會保留縮寫或先前的圖示。

| 操作 | 結果 |
| --- | --- |
| 首頁網址列輸入網址或關鍵字 | 開啟臨時分頁，關鍵字使用 DuckDuckGo |
| 網站要求另開視窗，如 `target="_blank"` 或 `window.open()` | 用臨時分頁開啟有效的網頁連結 |
| 在已開啟的網站內輸入網址、搜尋或點連結 | 只改變目前頁面。載入失敗或自動轉址都保留原起始網址 |
| 點「新增網站」、快速加入或匯入 | 明確建立常用捷徑，最多 20 個。新增時會先保存輸入，再嘗試載入 |
| 在分頁上按右鍵 | 回到起始頁、確認後設為起始頁、複製目前連結、在預設瀏覽器開啟、調整網站設定、暫停休眠或關閉 |
| 臨時分頁的「保留為常用網站」 | 保存目前連結與縮放，沿用開啟中的頁面 |

首頁與左側欄分開顯示臨時分頁及數量。最多同時 5 個，額滿時不會自動關閉其他分頁。即使常用網站已滿 20 個，仍可臨時瀏覽。臨時分頁不占 **⌘1–9**，也不寫入 `settings.json`。**臨時分頁與常用網站共用 WebKit 登入狀態，不提供無痕瀏覽。**

在「設定 → 網站」可以編輯名稱、調整排序及復原最近一次移除。復原只適用本次執行，無法找回未送出的表單。關閉視窗只會收合。從 App 選單或選單列結束時，若仍有臨時分頁，會先提示。所有網址都可用且剩餘名額足夠時，能一次保留全部連結。保留連結不包含表單內容。

輸入 `localhost:3000` 或 `127.0.0.1` 預設使用 HTTP，其他主機預設使用 HTTPS。單一名稱的內網主機請加上 `http://`。以 `scheme://` 開頭但格式錯誤時會提示，其他含空白的輸入會當成搜尋。編碼後最多 8192 位元組。載入失敗時可重試、修改網址或回首頁。歷史中有原頁面時也可以返回。

### 快捷鍵與切換

| 快捷鍵 | 功能 |
| --- | --- |
| **⇧⌘K** | 快速切換。依名稱或網域篩選，↑／↓ 移動，Return 開啟，Esc 取消。只在選取時喚醒頁面 |
| **⇧⌘[** | 切回上一個分頁 |
| **⌘1–9** | 依保存順序選取前九個常用網站 |
| **⌘+、⌘−、⌘0** | 放大、縮小、重設為 100% |
| **⌘L、⌘T** | 選取網址、新增常用網站 |
| **⌘[、⌘]、⌘R、⌘.** | 返回、前進、重新整理、停止 |
| **⌘,、⌘W** | 開啟設定、收合 |
| **/** | 在首頁且未編輯文字時，聚焦常用網站篩選。Return 開啟第一筆，Esc 先清空文字 |

「設定 → 快捷鍵」可分別設定全域顯示／收合與快速切換。後者預設只在 App 內作用。若顯示／收合使用 ⇧⌘K，App 內快速切換會改為 ⇧⌘J。既有設定若使用 ⌘0 作為全域顯示鍵，改用其他組合即可恢復縮放重設鍵。

支援 A–Z、0–9、空白鍵及 F1–F20，至少包含 ⌘、⌥、⌃ 之一。錄製後需按「套用快捷鍵」。註冊失敗會保留原組合。部分 macOS 快捷鍵可能被系統攔截。設定分區用方向鍵或 Home／End 切換。面板可用 Tab／Shift+Tab 移動焦點，Esc 關閉。網站內的 Esc 由網站處理。

### 尺寸、縮放與休眠

拖曳邊框或靠內側的下角把手，可調整 360–960 pt 寬度與至少 320 pt 高度。尺寸會受螢幕可用空間限制。用鍵盤聚焦把手再按 Return 可進入寬度設定。「設定 → 一般 → 更多設定」可恢復全高。

「設定 → 網站 → 編輯」可設定每個捷徑的縮放（50%–200%）、記住此站寬度與休眠時間。開啟記住寬度後，拖曳只調整該站的寬度。休眠後再開啟會重新套用偏好。

- 全域背景休眠預設 15 分鐘，可設為 5、15、30、60、120 分鐘或停用。各站可另選時間、依一般設定或永不休眠。全域停用時保留個別偏好，所有網站都停止自動休眠。
- 「收起後也休眠」預設關閉。開啟後，目前網站從收起時計時。到期前展開會取消，其他背景網站仍各自計時。正在載入、載入失敗或沒有可用快照時保留原頁面，延後 30 秒再檢查。載入完成或政策改變時可提早重評。
- 休眠快照只留在記憶體。喚醒時重建 WebView 並重新載入，能恢復 WebKit 保存的網址、歷史和捲動位置。**未送出的表單、播放與即時連線可能遺失。** 編輯草稿或播放音樂前，可右鍵暫停休眠 30 分鐘，或將該站設為永不休眠。共用 WebKit 記憶體可能延後釋放。

### macOS 選字查詢與登入時啟動

在支援文字[服務](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/SysServices/Articles/providing.html)的 App 選取單行文字，再從「服務」選擇「使用 Open Slide Pad 查詢」（Look Up in Open Slide Pad）。可在 macOS 的鍵盤快速鍵設定為此服務指定組合鍵。App 只讀取此次服務傳入的文字，不監控一般剪貼簿。單次上限為 1800 個 UTF-8 位元組。

先檢查預覽文字與目的地，再按「確認並開啟」用臨時分頁送出。內建 DuckDuckGo、Google 翻譯為繁體中文和 MDN。可在「設定 → 一般」新增最多 8 個查詢服務。使用固定 HTTPS 網址，讓 `{query}` 單獨作為一個參數值，例如 `https://docs.example.org/search?q={query}`。確認後，選字會出現在目的地的網址，請勿查詢密碼或其他機密內容。

安裝至「應用程式」後，可在「設定 → 一般」自行啟用「登入時啟動」。App 透過 [SMAppService](https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp) 讀回系統狀態，不會自行登記。需要核准時可開啟系統設定或取消申請。從原始碼直接啟動時，此開關停用。

### 從 Chrome 匯入

從空白首頁或「設定 → 網站」開啟匯入。背景讀取本機 Google Chrome 的 Default 與 Profile N 設定檔。完成後分批傳給控制面板，每次顯示 60 筆。往下捲動或按「顯示更多書籤」可繼續瀏覽。篩選涵蓋全部候選，切換篩選時保留勾選。已加入的網站不可重複勾選。關閉匯入畫面可取消。

只讀取 HTTP／HTTPS 書籤，不修改 Chrome 檔案或複製資料夾結構。目前不支援其他瀏覽器、Chrome Beta／Canary 或匯出的 HTML 檔。

## 資料與信任邊界

- 沿用 `~/Library/Application Support/app.sliderust.SlideRust/settings.json`、原本的 bundle ID 與 WebKit 資料。網站登入和 cookies 與 Safari 分開，移除捷徑不會清除網站資料。自動重新導向與一般導覽不會改寫起始頁。**設為起始頁或保留連結時會儲存完整網址**，請先檢查是否含登入憑證或機密參數。
- 設定檔版本維持 1。讀寫上限均為 256 KiB，由檔案鎖阻止同一資料目錄重複執行。使用同目錄暫存檔再原子替換。損毀、過大或版本不支援時，可選擇結束以保留原檔，或將它改名為 `settings.json.broken-<時間戳>` 後重設。
- 只有選取常用網站時會合併連續寫入。切換立即生效，停下 350 毫秒後保存，連續切換最長等 2 秒，正常結束會先嘗試保存。當機或強制結束可能回到稍早的選取。其他偏好在成功保存後生效。替換後若目錄同步失敗，畫面採用已寫入的設定並提示。
- 新增的 `site_preferences`、`switch_shortcut`、`lookup_services` 都是可省略的頂層欄位。個別偏好以網站 ID 索引。`language` 預設為 `en`，`sleep_when_hidden` 預設為 `false`。0.4.3 會原樣保留不認識的頂層欄位，這些欄位不會送進控制面板。0.4.2 或更舊版本會拒絕未知欄位，回退前先備份設定並準備相容版本的副本。
- Chrome 的 `Bookmarks` 與 `AccountBookmarks` 每檔最多 16 MiB。只有通過網址驗證的項目會進入候選，名稱會移除控制字元並截至 80 字。每批最多傳送 120 筆，控制頁送回批次編號和索引，Rust 使用同批原始候選整批保存。
- 遠端 WebView 不註冊控制 IPC，不注入腳本。User-Agent 使用本機 Safari 版本格式，讀不到時使用內建版本。控制面板只載入本機 HTML，禁止外部導覽、iframe 與網路請求。只接收 `about:blank` 來源、16 KiB 以內的結構化命令。網頁標題與選字以純文字呈現。
- 網站網址只接受 HTTP／HTTPS，不執行 `file:`、`javascript:` 或外部 App scheme。網頁框架允許 `about:blank`、`about:srcdoc` 及來源為 HTTP／HTTPS 的 `blob:`，拒絕 `data:`。WebKit 回報空白頁時，網址列維持最後一個可顯示的網址。
- 網站圖示使用獨立的 macOS 網路連線，只向已載入的 HTTPS 網站標準連接埠請求固定路徑。不送出原頁路徑、查詢參數、登入資料或 Cookie，不使用第三方圖示服務。略過 IP 位址、單段主機名和常見本機網域，網域解析及 TLS 驗證由系統處理。只接受最多 256 KiB 的 PNG 或 ICO 點陣圖。
- 常用網站的圖示可離線使用，存放在設定目錄的 `site-icons-v1.json`，只記錄網站來源、小圖與更新時間。七天後再次瀏覽才嘗試更新。只有臨時分頁使用的圖示留在記憶體。ChatGPT 另有[內建備用圖示](docs/design.md#網站圖示)。

## 驗證

```sh
# fmt、Clippy、Rust 測試與 Node.js 控制面板回歸
./scripts/verify.sh

# 另跑三組原生測試。需要 macOS 圖形環境、Python 3 與 example.com 連線
./scripts/verify.sh --smoke

# 只跑本機 HTTP 測試，不載入外部網站
cargo build --locked -p sliderust
python3 scripts/test-native.py target/debug/sliderust --offline

# 每種模式約 65 秒，量測主程序 CPU、閒置喚醒、中斷喚醒及游標取樣
python3 scripts/measure-standby.py target/debug/sliderust idle motion off

# cross 需要左右相鄰螢幕。cycles 會在外緣顯示及收合測試視窗 8 次
python3 scripts/measure-standby.py target/debug/sliderust cross cycles

# 固定 100 次選取，量測同步寫入與合併寫入
cargo test --locked -p sliderust --test selection_cost -- --ignored --nocapture
```

CI 固定使用 Rust 1.98.1。更新時同步調整 `.github/workflows/ci.yml`。桌面程式執行時不需要 Node.js 或 Python。

每組原生測試都使用獨立空白目錄和暫存 WebKit。一般測試驗證新視窗、載入失敗與復原、控制 IPC、原生選單、快捷鍵註冊、尺寸保存、語言切換與 Chrome 範例書籤。休眠測試使用本機網頁驗證視圖釋放、過期事件、快照與復原。工作區測試另外涵蓋連續導覽、個別偏好、快速切換、臨時分頁、選字預覽與取消、匯入批次、網站圖示及壞圖回退。打包後啟動工作區測試只讀取登入項目狀態。

量測使用實際事件迴圈、系統時鐘與可重現的座標，不移動實體游標。外部程序計數器從啟動後約第 4 秒起算，內部游標計數從第 5 秒起算。兩者時間窗相差約 1 秒。開啟延遲由模擬抵達邊緣算到觸發與動畫完成，沒有測量螢幕實際發光時間。CPU 和喚醒數不能直接換算成電池續航。

## 目前邊界

尚無 iCloud、Chrome／Safari 擴充套件、MCP、多帳號 profile、下載管理、通知及自動更新。新分頁目前只接收初始網址，沒有維持 popup opener／跨視窗通訊，因此部分 OAuth 流程可能不相容，請使用「在預設瀏覽器開啟」。攝影機／麥克風流程未支援。所有網站的登入相容性、全螢幕 Spaces、實體多螢幕與 Intel 機器尚未全面驗證。

研究、取捨與來源見 [docs/research.md](docs/research.md)，負向驗收見 [docs/security-tests.md](docs/security-tests.md)。
