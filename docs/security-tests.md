# 信任邊界與負向驗收

在正式實作前定義；外部網頁與控制面板使用不同 WKWebView。

| 嘗試／故障 | 預期 | 驗證 |
| --- | --- | --- |
| 網址輸入 javascript、file、data、自訂 scheme | 拒絕，不啟動系統程式 | normalize_address 負向測試 |
| 網址夾帶帳密、控制字元 | 拒絕 | normalize_address 負向測試 |
| 外部網頁呼叫控制 IPC | 沒有註冊該 IPC handler | 建構路徑獨立審查 |
| 控制面板導向遠端或開新視窗 | 拒絕導覽與新視窗 | 建構路徑獨立審查 |
| 網站標題／網址注入 HTML | textContent、JSON 序列化，不使用 innerHTML | UI 原碼審查 |
| 設定格式損毀／未來版本 | 回報錯誤，不覆寫原檔 | 真實暫存目錄整合測試 |
| 保存失敗 | 記憶體狀態不提交、顯示錯誤 | 狀態提交路徑＋I/O 測試 |
| 兩個程序同時執行 | 第二個拒絕寫入 | 檔案鎖整合測試 |
| 螢幕有負座標、縮放不同 | 以 AppKit 邏輯座標計算 | geometry 單元測試 |
| 持續停在邊緣／手動收合 | 必須移開才可再次觸發 | panel 狀態測試 |
| 本機 Safari 版本字串異常（空白、換行、非數字、過長） | 不進 HTTP 標頭，改用內建版本 | user_agent 負向測試 |
| 網站連不上、首次載入失敗後 WebKit 改顯示 about:blank | 顯示錯誤畫面與原本要求的網址，不當成載入成功 | load 狀態測試＋原生 smoke |
| 瀏覽中輸入連不上的網址，再選「回到原本的頁面」 | 直接顯示原頁面，不重新載入 | load 狀態測試＋原生 smoke |
| 網頁自行導向、下載、被擋下的外部連結 | 維持原頁面，不顯示錯誤畫面 | load 狀態測試 |

不執行使用者登入、購買或外部提交；完整 UI E2E 需另行要求。


## 0.2 行為與故障回歸

- 改名、移動、移除再復原仍保留識別碼；順序與名稱可在重啟後讀回。
- 控制字元／空白名稱、無效 ID／位置、復原重複 ID 與超過容量均拒絕。
- 真實唯讀目錄使保存於 rename 前失敗，原設定 bytes 不變。
- 注入 rename 後的 directory sync 失敗，回傳「已提交但有警告」，重開讀到新設定。
- 讀取設定以 256 KiB 上限保護記憶體；測試上限與超限邊界。
- 原生選單 smoke 從遠端 responder 切至本機網址／新增輸入框，核對 native 與 DOM focus，並驗證收合。


## 0.3 快捷鍵設定驗證

| 狀態／輸入 | 預期 | 證據範圍 |
| --- | --- | --- |
| 舊 schema 1 缺快捷鍵欄位 | 沿用 ⌘⇧Space | model 實際反序列化 |
| 無修飾鍵、shift-only、未知鍵、App 保留鍵 | 拒絕，不註冊／保存 | shortcut 模型測試 |
| 新鍵註冊衝突 | 原快捷鍵與磁碟不變 | 可注入 registry 交易測試 |
| 保存前失敗 | 解除新鍵、原鍵維持 | 交易測試＋真實檔案保存測試 |
| rename 後同步警告 | 新鍵與新設定一致、顯示警告 | 交易測試＋store fault injection |
| 舊鍵解除失敗 | 不反轉已保存設定，提示重啟 | 交易測試＋desktop source trace |
| 舊 ID 事件遲到 | 忽略，只接受目前 ID | 原生工程 smoke |
| 新表單套用／來回更換 | 原生註冊、store.load、UI 提示一致 | WebKit IPC＋Carbon 工程 smoke |
| 已保存預設值但表單有草稿，再恢復預設 | 控制項與送出值皆回預設 | Node DOM regression |

工程 smoke 不送出系統按鍵，不代表所有 macOS 保留組合或键盤配置已實測；註冊錯誤測試不承諾作業系統可偵測所有快捷鍵冲突。


## 0.4 滑鼠尺寸調整

- 舊 schema1 無 height/top_offset 時維持全高與頂端8pt；新尺寸與位置可跨store重啟。
- 模型拒絕非法尺寸、非finite及越界位置，不覆寫原檔。
- 幾何涵蓋左／右、負座標、頂底clamp、小螢幕與最少1pt可用區。
- 原生工程smoke檢查resizable style、NSWindow frame、child WebView尺寸、拖曳狀態禁止hide、保存讀回。
- 對獨立smoke目錄暫設唯讀，確認保存失敗恢復frame/settings，再恢復原權限。
- 本機grip只接受左鍵pointerdown IPC；Rust另查真實左鍵、游標位於把手與可見視窗，遠端仍無IPC。
- 未執行實際系統滑鼠拖曳E2E、各種外接顯示器與縮放設定的實機測試。


## 0.4.3 輸入放行規則與設定復原

矩陣先於實作建立，並先對舊實作取得失敗結果。

| 嘗試／故障 | 預期 | 驗證 |
| --- | --- | --- |
| 網址列輸入 `host:port`（`localhost:3000`、`example.com:8080/a`） | 補上 scheme 後開啟；只有 http/https 進入 WebKit | normalize_address 測試＋「接受的輸出必為 web_url」測試 |
| 含空白且開頭像 scheme（`site:x y`、`javascript:alert(1) //x`） | 當成 DuckDuckGo 搜尋字串，經 URL 編碼 | normalize_address 測試 |
| 無空白的非 http(s) scheme、畸形埠、帳密變體（`foo:bar`、`nas:5000`、`evil.com:80@example.com`、`example.com:99999`、`https://example.com:8a/`、全形數字埠） | 拒絕 | normalize_address 負向測試 |
| 百分比編碼後超過 8192 位元組的網址或搜尋 | 拒絕；回傳值一律以實際要載入的字串再過一次 web_url | 「接受的輸出必為 web_url」測試（含 8192 邊界） |
| 頭尾空白的網址（`Url::parse` 會默默剝除） | web_url 在解析前拒絕 | navigation_allowed 負向測試 |
| iframe 導向 `about:blank`（可帶 query／fragment）、`about:srcdoc`（只能帶 fragment）、來源為 http(s) 的 `blob:` | 放行 | navigation_allowed 測試＋原生 smoke |
| 任何形態的位址含空白、控制字元，或整個位址超過 8192 位元組 | 拒絕；前置條件對 http(s)、`blob:`、`about:` 一視同仁 | 「前置條件 × 位址形態」矩陣測試 |
| `about:srcdoc?query`、`about:config#about:blank`、`javascript:…#about:blank`、`about:blank%23x` 等前綴混淆 | 拒絕；比對整份文件位址，不是「包含」或「開頭是」 | navigation_allowed 負向測試 |
| 任何框架導向 `data:`、`file:`、`javascript:`、`blob:null`、`blob:file:`、`blob:blob:`、含帳密的 blob 來源、自訂 scheme（含 `ws:`、`filesystem:`、`view-source:`）、其他 `about:` 頁、`about:`／`blob:` 的大小寫變體、頭尾空白、全形或百分比編碼的 scheme、含控制字元者 | 拒絕 | navigation_allowed 負向測試；`data:` 另由原生 smoke 觀察 |
| 設定損毀／過大／未來版本（取代第一節同名列的「回報錯誤」） | 詢問後才動作：結束則原檔不動；重設則原檔改名備份，位元組相同 | quarantine 整合測試；smoke 模式不顯示對話框、原檔不動 |
| 同名備份已存在／沒有設定檔可備份 | 拒絕，兩個檔案都不變動、不建立新檔 | quarantine 整合測試 |
| 新版寫入本版不認得的頂層欄位 | 原樣保留並寫回；`pads` 與 `toggle_shortcut` 內的未知欄位仍拒絕 | model 往返測試＋真實檔案保存測試 |
| 設定檔頂層出現 `__proto__` 之類的鍵 | 只保留在磁碟，不送進控制面板 | without_unknown_fields 測試 |
| 保存失敗時切換網站 | 照常切換並提示；磁碟設定不變，之後的成功保存一併寫入 | 原生 smoke（唯讀目錄） |

解析後仍是一般 http(s) 網址的寫法（大寫 scheme、空的 userinfo、同形字網域）視為合法；同形字網域在網址列以 punycode 顯示。

矩陣經獨立探測者三輪實跑後補列並重整；最後一輪對定版規則跑了 536 個手工輸入與約 76 萬個相異 fuzz 輸入（含與重構前邏輯的差分比對），零反例。探測程式未收進 repo。「備份並重設」對話框的按鈕行為未經自動化驗證（執行環境沒有輔助使用權限）；已實測對話框會以 modal 層級顯示在前景，第一個（預設）按鈕是結束。

## Chrome 書籤匯入（0.4.3 之後）

書籤檔由 Chrome 寫出，App 只讀不寫；內容視為不可信輸入，先於實作建立矩陣並先 RED。

| 嘗試／故障 | 預期 | 驗證 |
| --- | --- | --- |
| 書籤網址為 `javascript:`、`file:`、`chrome:`、`data:`、`mailto:`、`ftp:`、`blob:`、含帳密、無主機、頭尾空白、控制字元 | 不出現在候選；只有通過 `web_url` 的 http(s) 進入 | bookmarks 攻擊面矩陣測試＋原生 smoke（fixture 含 `javascript:`） |
| 名稱含控制字元、頭尾空白、超過 80 字、空字串 | 去除控制字元與空白、截到 80 字、空名稱改用主機名 | bookmarks 測試 |
| `roots` 不是物件、`children` 不是陣列、`name`／`url` 型別錯誤、缺 `type`、資料夾缺 `children`、根本沒有 `roots` | 跳過該節點，不中止、不 panic | 形態矩陣測試 |
| JSON 壞掉、空檔、巢狀超過 128 層、檔案超過 16 MiB | 整份拒絕並提示，不部分讀取 | bookmarks 負向測試 |
| 錯誤訊息 | 只含檔案路徑與原因，不含書籤名稱或網址 | 「訊息不含內容」測試 |
| 同一網址出現在多個檔案或 profile、`https://a.com` 與 `https://a.com/` | 以正規化網址去重，保留首次順序 | collect 測試 |
| 根目錄本身的 `Bookmarks`、非目錄項目、沒有書籤檔的 profile | 忽略 | collect 測試 |
| 控制面板回傳越界或重複的索引 | 越界回報候選過期，整批拒絕；重複去重後依書籤順序加入 | `bookmarks::select` 單元測試 |
| 網址百分比編碼後超過 8192 位元組（輸入剛好 8192 且含中段空白或非 ASCII） | 由 `web_url` 同時檢查輸入及輸出，不進候選 | bookmarks 測試（含空白和中文字的兩個輸入均在序列化後超限） |
| 同一批選取含重複網址 | 只加一次 | `Settings::import` 測試 |
| 關閉挑選畫面、找不到使用者目錄 | 候選清空；只讓匯入失敗，不影響 App 啟動 | bookmark_import／desktop source trace |
| 匯入後超過 20 個、所選都已在側欄 | 整批拒絕，不部分寫入；記憶體與磁碟不變 | `Settings::import` 測試 |
| 候選標題／網址進入控制面板 | JSON 序列化後只以 textContent 呈現 | Node DOM regression（`<b>x</b>` 名稱） |


## 常用網站、臨時分頁與查詢

| 入口或時序 | 預期結果 | 可重跑的檢查 |
| --- | --- | --- |
| 網址列輸入失敗、重試及回到原頁 | 未經明確設定，不更新常用起始網址 | `--smoke-test`、`desktop::pad` |
| 同一 WebView 連續要求相同網址，或休眠後收到舊標題、完成和彈窗事件 | 視圖及導覽識別碼都要對應，舊事件不改變新頁 | 工作區與休眠原生測試 |
| 已要求載入 B，延遲回應期間 A 才改標題和呼叫 window.open | 拒絕舊文件的標題、彈窗與完成事件。B 正常顯示，停止後續導覽及同頁上一頁後仍能收新事件 | `desktop::browser::tests`、工作區原生測試的 `late_document` 與 `stop_history_events` |
| 20 個常用網站、5 個臨時頁及復原超額 | 獨立計算容量，不驅逐已有頁面。臨時選取不消耗保存的 ID | `session::tests`、`test-workspace.cjs` |
| 保留頁面、關閉、復原及結束時批次保存 | 保留縮放與選取。批次含無效網址或超額時不部分寫入。未提交表單不保證恢復 | `session::tests`、工作區原生測試 |
| 本機 IPC 來源錯誤、超過 16 KiB、額外欄位、錯誤型別或重複命令 | 解析階段拒絕。無參數命令也不能帶額外欄位。外部網頁不註冊 IPC | `desktop::chrome::tests`、`desktop/browser.rs` |
| 選字超長、控制字元、換行、方向覆寫、標記、參數插入 | 拒絕不合法文字。其餘以純文字預覽，單一參數編碼後仍維持原目的地 | `tests/lookup_flow.rs`、`test-workspace.cjs` |
| 自訂服務使用非 HTTPS、可變主機、帳密、片段、重複參數或無效樣板 | 建立及載入時都驗證。網址必須能容納最長的百分比編碼選字 | `tests/lookup_flow.rs`、`tests/settings_contract.rs` |
| 改選服務後按舊確認、取消與改選交錯、重複送出或被新選字取代 | 核對一次性預覽編號和服務索引。關閉即作廢。不讀一般剪貼簿 | `tests/lookup_flow.rs`、工作區原生測試 |
| 書籤讀取被取消、重開、過期頁面或舊索引 | 只接受目前批次，傳完才能提交，取消與成功後失效 | `desktop::bookmark_import::tests`、`test-panel.cjs` |
| 設定檔新舊格式、超大寫入、捷徑衝突、無法精確表示的 ID | 保留未知頂層欄位。拒絕無效偏好及超限寫入，不覆蓋舊檔 | `tests/settings_contract.rs`、`storage::tests` |
| 系統登入項目遭停用、未核准、未安裝或無法取得 | 不預設註冊成功。顯示實際狀態，只有明確操作才能要求變更 | `desktop::login::tests`、`test-workspace.cjs` |
| 呼叫測試模式但資料夾非空或未指定 | 先拒絕，不建立測試網頁或改寫設定 | `desktop::probes::tests` |

原生工作區測試使用合成文字及獨立的 NSPasteboard，驗到預覽、變更服務與取消。它不會呼叫真正的第三方查詢、申請開機啟動或登出系統。完整的系統「服務」選單與重新登入仍需另行驗收。
