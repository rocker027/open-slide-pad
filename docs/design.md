# Open Slide Pad 視覺改版

Open Slide Pad 是隨手開啟的 macOS 側邊工具。2026-12-12 這次調整延續 2026-11-30 的網站清單，讓使用者更快回到常用網站，也讓網頁有更多空間。

## 版面與操作

- 側欄與工具列使用中性灰底，藍色標記主要操作與鍵盤焦點。控制面板跟隨系統明暗模式。網站圖示無法使用時，側欄與首頁共用同一組縮寫色標，由網站 ID 決定，排序、改名、休眠後仍保留。
- 側欄保留「首頁／新增／設定／收合」文字。首頁網址列開啟臨時分頁，瀏覽時用來變更目前頁。新增網站或保留連結才能建立捷徑。上一頁、下一頁、重新整理與外部瀏覽器按鈕只在瀏覽時出現，視窗縮至 360 pt 仍保留。
- 首頁有網站時直接顯示清單，將「快速加入」收起。寬視窗將名稱與網域分欄，窄視窗改為兩行。篩選欄捲動時會留在頂端。按 / 跳到篩選欄，Return 開啟第一筆，↓ 移入結果。清單與側欄網站支援上下方向鍵及 Home／End。篩選時按 Esc 先清除文字。
- 網址列未編輯時省略 `https://` 與 `www.`，先看到網域。`http://` 一律保留。點選或按 ⌘L 時還原並選取完整網址。
- 首次載入或喚醒時，網頁開始顯示前先呈現網站圖示、名稱、網域與狀態。停止載入後提供重新載入。
- 成功通知約 2.2 秒後消失，錯誤訊息維持 8 秒。
- 空首頁直接提供新增、匯入與常用服務。已加入的推薦服務會開啟既有捷徑。常用網站滿 20 個時停用新增並提供管理指引，首頁的 ⌘L 仍可開啟臨時頁。
- 設定分為「一般、網站、快捷鍵」，可用左右方向鍵與 Home／End 切換。「更多設定」收納尺寸與休眠。使用鍵盤啟動拖曳把手會直接聚焦寬度控制。網站管理將復原放在清單上方。窄視窗的管理列拆成兩行，操作至少 32 × 34 px。
- 開啟對話框時停用背景操作，Tab／Shift+Tab 在對話框內循環。關閉或按 Esc 會返回原入口。更新設定後保留焦點、捲動位置、展開狀態和未套用的快捷鍵草稿。若控制項已被移除，回到可見的分區標籤。
- 新增與改名的回饋留在表單旁，直到再次輸入或離開。載入失敗時可重試、修改網址、回首頁，有可恢復的原頁時可跳回原頁，按「上一頁」也會先回到原頁。展開「側欄操作說明」可查看開啟方向與收合方式，也可固定側欄。

### 分頁與預覽

- 常用網站的編號固定。臨時瀏覽排列在後，另列數量與虛線邊框。狀態列提供「保留為常用網站」。滑過或以鍵盤聚焦側欄網站時，狀態列暫時改為顯示名稱、網域與快捷鍵。拖曳超過 5 px 才算排序，按 Esc 取消，⌥↑／⌥↓ 可用鍵盤排序。分頁選單以點選的分頁為準。首頁保留臨時分頁的完整標題提示及獨立關閉按鈕。
- 快速切換未輸入時，把上一個分頁排在第一並預選。搜尋依「名稱開頭、單字或網域開頭、包含、連續單字的字首縮寫」排序，同級保留原順序。每列顯示網站圖示、已開啟、休眠及臨時狀態。沒有符合的網站時，提供以臨時分頁開啟網址或搜尋。臨時分頁已滿 5 個時停用並說明原因。使用方向鍵不觸發載入。從收合時打開快速切換，再按 Esc 會回到收合狀態。
- 選字查詢固定顯示預覽、服務、實際目的地與送出說明。窄視窗限制選字預覽高度，長文字可捲動。服務變更時確認按鈕會等待新的目的地。
- 個別寬度由使用者啟用。切換網站或喚醒後按目前螢幕的可用空間重新限制寬度。一般寬度與捷徑偏好分開。

## 網頁空間與更新成本

| 區域 | 調整前 | 調整後 |
| --- | ---: | ---: |
| 側欄寬 | 64 pt | 56 pt |
| 工具列高 | 48 pt | 42 pt |
| 狀態列高 | 26 pt | 22 pt |
| 360 × 320 pt 視窗中的網頁區 | 280 × 246 pt | 288 × 256 pt |

- 網頁左右各保留 8 pt 給拖曳操作。原生子視圖會覆蓋 HTML，所以提示與進度留在工具列內，顯示對話框或失敗頁時先隱藏網頁。`src/desktop/chrome.rs` 的測試核對 `src/desktop/browser.rs` 與 `ui/style.css` 的尺寸常數。
- 觸碰邊緣的等待維持 180 毫秒，滑出與收合的動畫從 180 縮到 130 毫秒，位移從 44 縮到 28 pt。「減少動態效果」開啟時只淡入淡出。
- 開合途中反向時，從畫面目前的位置接續。動畫從內容備妥後開始計時。視窗使用 12 pt 連續圓角。
- 選取網站後，鍵盤焦點直接交給網頁。收合後，焦點還給選單列目前所屬的 App。選檔視窗等其他視窗取得焦點時，不倒數收合，也不交出焦點。頁面載入失敗或首次載入被停止時，焦點回到控制面板。
- 改變尺寸時只重排目前網站，其他網站在顯示前補上尺寸。
- 網站名稱與網域使用文字節點。網站清單不變時重用按鈕，只更新改變的選取、休眠與載入狀態。進度與歷史更新不需重設所有原生網頁的尺寸和顯示狀態。
- 設定在第一次切入各分區時才建立內容。匯入每批顯示 60 筆，可捲動或按按鈕載入下一批，篩選會比對全部候選。已選項目獨立保存，會顯示隱藏的選取數。關閉對話框時移除表單與書籤列。
- 本機控制頁預覽與自動化測試無法證明原生效能、VoiceOver 操作或新手任務成功率。
- 收合且游標靜止滿一秒後，改由系統的滑鼠移動事件喚醒，另以每秒一次的取樣作為後備。無法監聽事件時維持 96 毫秒取樣。面板顯示且游標靜止時為 96 毫秒，固定顯示或開啟對話框時為 250 毫秒。偵測到移動或邊緣停留後恢復 32 毫秒。以獨立期限限制游標取樣、動畫重繪與到期分頁的休眠重試。
- 只檢查螢幕的外露邊緣，觸發前再確認實際螢幕配置。邊緣感應停用時，收合後等候其他工作期限，不排週期性游標輪詢。

## 網站圖示

側欄按鈕與首頁圖示區維持 30 × 30 pt。網站圖示以 20 × 20 pt 置中顯示，白底讓深色標誌在深色模式下依然清楚。作用中的分頁保留藍色外框與左側標記。圖示只在解碼成功後替換縮寫，按鈕、鍵盤焦點、輔助名稱和休眠標記保持不變。

原生端將網站的 PNG 或 ICO 點陣圖重繪成單張 48 × 48 px PNG，透過本機控制頁既有的圖片政策顯示。只在 `https://chatgpt.com` 尚無可用圖示時，使用隨程式附上的 `resources/openai-favicon.png` 辨識網站。這張圖取自 [OpenAI 開發者網站](https://developers.openai.com/favicon.png)，標誌屬於 OpenAI。

## 圖示

以「邊緣滑出的面板」作為符號：暖白圓角方形底、深色框、陶土色面板與短直把手。介面左上角使用對應的簡化幾何符號。

- 原稿：`resources/AppIcon.png`，imagegen 內建工具生成，1254 × 1254，保留透明背景。
- macOS 圖示：`resources/AppIcon.icns`，包含 16–1024 px 表示。
- 封裝：`swift scripts/make-icon.swift`。可指定 `來源.png 輸出.icns`；只做尺寸轉換與封裝，不重新生成設計。
- App 打包：`./scripts/bundle.sh`。

以下為本次生成使用的提示詞；影像生成具隨機性，原稿是交付來源。

> Create one finished macOS app icon for 'Open Slide Pad', a small sidebar web browser that slides in from the screen edge. This is a production app icon asset, not a presentation or mockup. Square 1024x1024 image, transparent background outside the icon. A meticulously composed rounded-square tile in warm porcelain ivory (#f2eee6), with a single bold abstract 'sliding panel' symbol centered within it: a dark charcoal vertical rounded window frame slightly left of center, and one solid muted burnt-terracotta (#b8583c) rectangular panel slid across the right half of that frame, leaving a clear tall narrow dark recess on the left. The red panel has gently rounded corners and one tiny ivory vertical grab-handle cutout near its left edge. It should read as an opening at the edge of a window, with an architectural, quiet, useful character. Large simple geometry, excellent silhouette readable at 32px, optically centered. Subtle crafted depth only from a fine edge and a very soft shallow shadow under the red panel. Calm independent Mac utility, warm restrained industrial design. The icon tile fills 88 percent of the square with generous transparent margin, macOS rounded-square proportions. Front-facing orthographic view. No perspective, no letters, no typography, no badges, no sparkles, no AI imagery, no green, no purple, no gradients, no glossy reflections, no stacked floating cards, no heavy 3D, no scene or surrounding objects. Exactly one icon.

## 預覽

[淺色首頁](preview-light.png) 和 [深色首頁](preview-dark.png) 使用本機面板和四個示範網站、兩個臨時分頁，在離線 Chromium 中以 520 × 590、兩倍像素密度擷取，更新於 2026-12-12。[原生視窗歷史畫面](preview.png) 擷取自 0.4.1 的 WKWebView，使用獨立暫存設定與 F17 快捷鍵，當時介面預設為繁體中文。
