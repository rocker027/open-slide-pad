'use strict';
// 版本以 Cargo.toml 為唯一來源，由 Rust 在組合文件時代入。
const APP_VERSION = '/* SLIDERUST_VERSION */';
const $ = id => document.getElementById(id);
let snapshot = null;
let overlayMode = null;
let toastTimer;
let returnFocus = null;
let settingsSection = 'general';
let settingsView = null;
const MAX_SITES = 20;

function send(action, fields = {}) {
  window.ipc.postMessage(JSON.stringify({action, ...fields}));
}
function button(label, action, className = 'pill') {
  const element = document.createElement('button');
  element.type = 'button';
  element.textContent = label;
  element.className = className;
  element.onclick = action;
  return element;
}
function text(tag, content, className = '') {
  const element = document.createElement(tag);
  element.textContent = content;
  element.className = className;
  return element;
}
const TOAST_DURATION_MS = 8000;
function hideToast() {
  clearTimeout(toastTimer);
  $('toast').hidden = true;
}
function armToastTimer() {
  clearTimeout(toastTimer);
  if ($('toast').contains(document.activeElement) || $('toast').matches(':hover')) return;
  toastTimer = setTimeout(hideToast, TOAST_DURATION_MS);
}
window.showToast = message => {
  $('toast-text').textContent = message;
  $('toast').hidden = false;
  const feedback = $('form-feedback');
  if (feedback) {
    feedback.textContent = message;
    feedback.hidden = false;
  }
  armToastTimer();
};
function setBackgroundInert(inert) {
  document.querySelectorAll('.rail, .toolbar, .stage, .status, .resize-grip').forEach(element => { element.inert = inert; });
}
window.closeOverlay = () => {
  if (!overlayMode) return;
  cancelImport();
  cancelLookup();
  if ($('overlay').contains(document.activeElement)) document.activeElement.blur();
  overlayMode = null;
  $('overlay').hidden = true;
  // 釋放表單與書籤列，避免已關閉的對話框繼續接收回饋。
  $('overlay').replaceChildren();
  setBackgroundInert(false);
  returnFocus = null;
  settingsView = null;
  settingsSection = 'general';
};
function dismiss() {
  if (overlayMode === 'switcher' && switcherFromHidden) {
    window.closeOverlay();
    send('hide');
    return;
  }
  const target = returnFocus;
  window.closeOverlay();
  send('overlay', {open:false});
  const control = target?.element?.isConnected ? target.element : $(target?.id);
  (control && !control.disabled && control.tabIndex >= 0 && !control.closest('[hidden]') ? control : $('home-button')).focus();
}
function focusSiteFilter() {
  const field = $('site-filter');
  field.focus({preventScroll:true});
  field.select();
  // 篩選欄會吸頂，取得焦點時也要讓按 Return 即將開啟的第一筆可見。
  $('stage').scrollTop = 0;
}
window.focusAddress = () => {
  window.closeOverlay();
  $('address').focus();
  $('address').select();
};
function overlay(title, mode) {
  if (mode !== 'import') cancelImport();
  if (mode !== 'lookup') cancelLookup();
  if (overlayMode === 'settings') settingsView = captureSettingsView();
  if (!overlayMode) {
    const active = document.activeElement;
    returnFocus = {element:active, id:active?.id};
  }
  overlayMode = mode;
  send('overlay', {open:true});
  const element = $('overlay');
  element.replaceChildren();
  element.hidden = false;
  element.dataset.mode = mode;
  element.scrollTop = 0;
  setBackgroundInert(true);
  const header = text('div', '', 'overlay-header');
  const close = button('×', dismiss, 'icon');
  close.id = 'overlay-close';
  close.setAttribute('aria-label', t('關閉'));
  const heading = text('h2', title);
  heading.id = 'overlay-title';
  header.append(heading, close);
  element.append(header);
  close.focus();
  return element;
}
function inputField(id, label, value = '') {
  const fieldLabel = text('label', label, 'field');
  fieldLabel.htmlFor = id;
  const input = document.createElement('input');
  input.id = id;
  input.className = 'big-input';
  input.value = value;
  input.required = true;
  input.autocomplete = 'off';
  return {fieldLabel, input};
}
function submitRow(label) {
  const actions = text('div', '', 'form-actions');
  const submit = button(label, () => {}, 'primary');
  submit.type = 'submit';
  actions.append(submit);
  return actions;
}
function formFeedback(input) {
  const feedback = text('p', '', 'inline-feedback');
  feedback.id = 'form-feedback';
  feedback.hidden = true;
  feedback.setAttribute('role', 'status');
  input.setAttribute('aria-describedby', feedback.id);
  input.addEventListener('input', () => { feedback.hidden = true; });
  return feedback;
}
window.showAddForm = () => {
  const fromSettings = overlayMode === 'settings';
  const element = overlay(t('新增網站'), 'add');
  if ((snapshot?.settings.pads.length || 0) >= MAX_SITES) {
    element.append(text('p', t('已達 20 個網站上限。請先到管理網站移除不需要的網站。'), 'hint'),
      button(t('管理網站'), () => window.showSettings('sites'), 'primary'));
    return;
  }
  const form = document.createElement('form');
  const {fieldLabel, input} = inputField('new-address', t('網址或搜尋內容'));
  input.placeholder = t('例如 youtube.com');
  const actions = submitRow(t('加入並開啟'));
  const cancel = button(fromSettings ? t('返回管理網站') : t('取消'),
    () => fromSettings ? window.showSettings('sites') : dismiss(), 'pill form-cancel');
  cancel.id = 'add-cancel';
  actions.prepend(cancel);
  form.append(fieldLabel, input,
    text('p', t('沒有網址？輸入關鍵字，會加入並開啟 DuckDuckGo 搜尋結果。'), 'hint'), formFeedback(input), actions);
  form.onsubmit = event => {
    event.preventDefault();
    send('add', {address:input.value});
  };
  element.append(form);
  input.focus();
};
window.editSite = id => {
  const pad = snapshot?.settings.pads.find(p => p.id === id);
  if (pad) editPad(pad);
};
function editPad(pad) {
  const element = overlay(t('網站設定'), 'edit');
  const form = document.createElement('form');
  const {fieldLabel, input} = inputField('pad-name', t('在側欄顯示的名稱'), pad.title);
  input.maxLength = 160;
  const count = text('p', '', 'hint');
  input.oninput = () => { count.textContent = t('{count} / 80 字', {count:Array.from(input.value.trim()).length}); };
  input.oninput();
  form.id = 'site-form';
  form.append(fieldLabel, input, count, text('p', pad.url, 'hint address-hint'));
  const readOptions = siteOptions(pad,form);
  form.append(formFeedback(input), submitRow(t('儲存網站設定')));
  form.onsubmit = event => {
    event.preventDefault();
    send('save_site', {id:pad.id, title:input.value,preferences:readOptions()});
  };
  element.append(form, button(t('← 返回設定'), () => window.showSettings('sites'), 'text-button'));
  input.focus();
  input.select();
}
window.showSettings = (section = settingsSection) => {
  const element = overlay(t('設定'), 'settings');
  settingsSection = section;
  renderSettings(element);
};
function importRow(entry, index) {
  const row = text('label', '', 'site-row import-row');
  const box = document.createElement('input');
  Object.assign(box, {type:'checkbox', value:String(index), disabled:entry.added});
  const copy = text('div', '', 'site-info');
  copy.append(text('strong', entry.title), text('small', siteDomain(entry.url)));
  row.title = entry.url;
  row.append(box, copy);
  if (entry.added) row.append(text('span', t('已加入'), 'site-key'));
  return {row, box};
}
// 書籤可能有數千筆。搜尋涵蓋全部候選，只為正在查看的批次建立控制項。
const IMPORT_BATCH = 60;
function bindImportList(batch, entries, remaining, {form, input, results, list, empty, counter, submit}) {
  const selected = new Set();
  const hiddenCount = text('span', '');
  hiddenCount.id = 'import-hidden-count';
  const more = button(t('顯示更多書籤'), () => appendBatch(true), 'pill');
  more.id = 'import-more';
  results.append(more);
  let rows = [];
  let cursor = 0;
  let needle = '';
  function matchesEntry(entry) {
    return !needle || entry.title.toLowerCase().includes(needle) || entry.url.toLowerCase().includes(needle);
  }
  function refresh() {
    const count = selected.size;
    let hidden = count;
    for (const {row, box, index} of rows) {
      const disabled = entries[index].added || (!box.checked && count >= remaining);
      if (box.disabled !== disabled) box.disabled = disabled;
      if (!row.hidden && box.checked) hidden--;
    }
    counter.textContent = remaining
      ? t('已選 {count} · 還可加入 {remaining}', {count, remaining:remaining - count})
      : t('側欄已滿，請先移除網站再匯入。');
    submit.disabled = count === 0;
    hiddenCount.textContent = hidden ? t(' · 隱藏 {count}', {count:hidden}) : '';
    hiddenCount.hidden = hidden === 0;
    hiddenCount.title = t('有 {count} 個已選書籤未顯示，仍會一起加入。', {count:hidden});
    counter.append(hiddenCount);
  }
  function appendBatch(focus) {
    const start = rows.length;
    while (cursor < entries.length) {
      if (!matchesEntry(entries[cursor])) { cursor++; continue; }
      if (rows.length - start === IMPORT_BATCH) break;
      const index = cursor++;
      const {row, box} = importRow(entries[index], index);
      box.checked = selected.has(index);
      box.onchange = () => {
        if (box.disabled) return;
        if (box.checked) selected.add(index);
        else selected.delete(index);
        refresh();
      };
      rows.push({row, box, index});
      list.append(row);
    }
    more.hidden = cursor === entries.length;
    empty.hidden = rows.length > 0;
    refresh();
    if (focus) {
      const next = rows.slice(start).find(({box}) => !box.disabled);
      if (next) next.box.focus();
      else if (more.hidden) input.focus();
    }
  }
  input.oninput = () => {
    needle = input.value.trim().toLowerCase();
    results.scrollTop = 0;
    if (entries.length <= IMPORT_BATCH) {
      for (const {row, index} of rows) row.hidden = !matchesEntry(entries[index]);
      empty.hidden = rows.some(({row}) => !row.hidden);
      refresh();
      return;
    }
    list.replaceChildren();
    cursor = 0;
    rows = [];
    appendBatch(false);
  };
  results.onscroll = () => {
    if (!more.hidden && document.activeElement !== more &&
        results.scrollHeight - results.scrollTop - results.clientHeight < 80) appendBatch(false);
  };
  form.onsubmit = event => {
    event.preventDefault();
    if (selected.size && importing?.batch === batch) send('import', {batch, indices:[...selected].sort((a,b) => a - b)});
  };
  appendBatch(false);
}
// Rust 保管已驗證的候選清單。每次只領一批，關閉後不再請求，也不接收遲到的結果。
let importing = null;
function cancelImport() {
  if (!importing) return;
  send('cancel_import', {batch:importing.batch});
  importing = null;
}
window.beginImport = batch => {
  const fromSettings = overlayMode === 'settings' || !!importing?.fromSettings;
  cancelImport();
  const element = overlay(t('從 Chrome 匯入書籤'), 'import');
  const status = text('p', t('正在讀取書籤…'), 'hint');
  status.setAttribute('role', 'status');
  status.id = 'import-status';
  element.append(status, button(t('取消'), () => fromSettings ? window.showSettings('sites') : dismiss()));
  importing = {batch, entries:[], fromSettings, status};
};
window.failImport = batch => {
  if (importing?.batch !== batch) return;
  importing.status.textContent = t('無法讀取書籤，請關閉後重試。');
  importing = null;
};
window.receiveImport = ({batch, offset, entries, more, remaining}) => {
  if (importing?.batch !== batch || importing.done || importing.entries.length !== offset) return;
  importing.entries.push(...entries);
  if (more) {
    importing.status.textContent = t('已讀取 {count} 筆書籤…', {count:importing.entries.length});
    send('import_page', {batch, offset:importing.entries.length});
    return;
  }
  importing.done = true;
  showImport(importing, remaining);
};
function showImport({batch, entries, fromSettings}, remaining) {
  const element = overlay(t('從 Chrome 匯入書籤'), 'import');
  const back = button(fromSettings ? t('← 返回設定') : t('← 返回首頁'), () => {
    if (fromSettings) {
      send('overlay', {open:false});
      window.showSettings('sites');
    } else dismiss();
  }, 'text-button');
  back.id = 'import-back';
  if (!entries.length) {
    const empty = text('p', t('找不到 Chrome 書籤。只會讀取 Google Chrome 各個設定檔的書籤，不含其他瀏覽器。'), 'hint');
    empty.id = 'import-empty';
    element.append(empty, back);
    return;
  }
  const form = document.createElement('form');
  form.id = 'import-form';
  const {fieldLabel, input} = inputField('import-filter', t('篩選書籤'));
  Object.assign(input, {required:false, type:'search', placeholder:t('輸入名稱或網址')});
  const counter = text('p', '', 'hint');
  counter.id = 'import-count';
  counter.setAttribute('aria-live', 'polite');
  const empty = text('p', t('找不到符合的書籤，請試試其他名稱或網址。'), 'hint');
  empty.id = 'import-no-results';
  empty.hidden = true;
  empty.setAttribute('role', 'status');
  const list = text('div', '', 'import-list');
  list.id = 'import-list';
  const results = text('div', '', 'import-results');
  results.id = 'import-results';
  results.append(empty, list);
  const actions = submitRow(t('加入所選'));
  actions.lastChild.id = 'import-submit';
  bindImportList(batch, entries, remaining, {form, input, results, list, empty, counter, submit:actions.lastChild});
  actions.prepend(back);
  form.append(fieldLabel, input, counter, results, actions);
  element.append(form);
  input.focus();
};
function padInitial(pad) {
  return Array.from(pad.title.replace(/^www\./, '')).slice(0,2).join('').toUpperCase();
}
// 圖示只來自原生端。相同來源共用，小圖載入完成前保留原本的縮寫。
const siteIcons = new Map();
function iconOrigin(pad) {
  try {
    const url = new URL(pad.url);
    if (url.protocol === 'https:' && !url.username && !url.password && !url.port) return url.origin;
  } catch { /* 無效網址沿用縮寫 */ }
  return null;
}
function showSiteIcon(node, pad) {
  const png = siteIcons.get(iconOrigin(pad));
  if (!node || !png) return;
  const image = document.createElement('img');
  image.alt = '';
  image.draggable = false;
  image.hidden = true;
  image.onload = () => {
    if (image.parentNode !== node) return;
    node.replaceChildren(image);
    node.classList.add('has-icon');
    image.hidden = false;
  };
  image.onerror = () => image.remove();
  node.querySelector('img[hidden]')?.remove();
  node.append(image);
  image.src = 'data:image/png;base64,' + png;
}
window.setSiteIcon = (origin, png) => {
  if (!snapshot || typeof origin !== 'string' || typeof png !== 'string' || png.length > 32768
      || !/^iVBORw0KGgo[A-Za-z0-9+/]*={0,2}$/.test(png)) return;
  const matches = allTabs(snapshot).filter(pad => iconOrigin(pad) === origin);
  if (!matches.length || siteIcons.get(origin) === png) return;
  siteIcons.set(origin, png);
  for (const pad of matches) {
    showSiteIcon($(`pad-${pad.id}`), pad);
    showSiteIcon($(`site-${pad.id}`)?.querySelector('.site-monogram'), pad);
  }
};
function siteDomain(address) {
  try { return new URL(address).hostname.replace(/^www\./, ''); }
  catch { return address; }
}
function renderHomePads(pads) {
  $('site-count').textContent = String(pads.length);
  $('empty-state').hidden = pads.length > 0;
  $('home-tools').hidden = pads.length === 0;
  if (!pads.length) $('site-filter').value = '';
  $('saved-sites').replaceChildren();
  pads.forEach((pad, index) => {
    const entry = button('', () => send('select', {id:pad.id}), 'saved-site');
    entry.id = `site-${pad.id}`;
    entry.setAttribute('aria-label', t('開啟 {name}', {name:pad.title}));
    const copy = text('div', '', 'site-info');
    copy.append(text('strong', pad.title), text('small', siteDomain(pad.url)));
    const mark = text('span', padInitial(pad), 'site-monogram');
    mark.dataset.tone = String(pad.id % 6);
    showSiteIcon(mark, pad);
    entry.append(mark, copy);
    if (index < 9) entry.append(text('span', `⌘ ${index + 1}`, 'site-key'));
    entry.title = `${pad.title}\n${pad.url}`;
    entry.setAttribute('aria-description', pad.url);
    $('saved-sites').append(entry);
  });
  filterHomePads();
}
function filterHomePads() {
  const needle = $('site-filter').value.trim().toLowerCase();
  let visible = 0;
  (snapshot?.settings.pads || []).forEach(pad => {
    const hidden = !`${pad.title} ${pad.url}`.toLowerCase().includes(needle);
    $(`site-${pad.id}`).hidden = hidden;
    if (!hidden) visible += 1;
  });
  $('site-columns').hidden = visible === 0;
  $('site-no-results').hidden = !snapshot?.settings.pads.length || visible > 0;
  $('suggestions').hidden = Boolean(needle);
  $('filter-status').textContent = needle && visible ? t('符合的網站數量：{count}', {count:visible}) : '';
}
function navigateSiteList(event) {
  if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey || event.isComposing) return;
  const fromSearch = event.target === $('site-filter');
  const list = fromSearch ? $('saved-sites') : event.currentTarget;
  if (fromSearch && event.key === 'Enter') {
    event.preventDefault();
    if (!event.repeat) $('saved-sites').querySelector('.saved-site:not([hidden])')?.click();
    return;
  }
  if (fromSearch && event.key !== 'ArrowDown') return;
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
  const rows = Array.from(list.children).filter(row => !row.hidden && row.tagName === 'BUTTON');
  if (!rows.length) return;
  const current = rows.indexOf(event.target);
  if (!fromSearch && current < 0) return;
  const last = rows.length - 1;
  const positions = {ArrowDown:Math.min(current + 1, last), ArrowUp:Math.max(current - 1, 0), Home:0, End:last};
  event.preventDefault();
  rows[positions[event.key]].focus();
}
function renderHomeGuidance(state) {
  const settings = state.settings;
  const empty = settings.pads.length === 0;
  $('home-title').textContent = empty ? t('加入你的第一個網站') : t('我的網站');
  $('home').dataset.empty = String(empty);
  $('site-count').hidden = empty;
  $('site-limit').hidden = settings.pads.length < MAX_SITES;
  $('site-limit').textContent = t('已加入 20 個網站。要加入新的，請先到「管理網站」移除一個。');
  const pinned = Boolean(settings.pinned || state.pin_once);
  $('home-open-help').textContent = settings.hot_edge && state.edge_enabled === false
    ? t('邊緣感應已暫停，可從選單列恢復。') : settings.hot_edge
    ? (settings.side === 'left' ? t('移到螢幕左邊緣，就能再次打開。') : t('移到螢幕右邊緣，就能再次打開。'))
    : t('邊緣開啟已關閉。點選單列的 Open Slide Pad 圖示即可打開。');
  $('home-hide-help').textContent = pinned
    ? t('目前固定顯示，游標移開也不會收起。') : t('游標移開會自動收起。想讓側欄留在畫面上，可以固定顯示。');
  $('home-pin').textContent = pinned ? t('取消固定顯示') : t('固定顯示側欄');
  $('home-pin').setAttribute('aria-pressed', String(pinned));
}
// 用 ID 找到切換後的按鈕，只捲到可見位置，不改變鍵盤焦點。
function revealActivePad() {
  if (!snapshot || snapshot.home) return;
  const active = $(`pad-${currentId(snapshot)}`);
  active?.scrollIntoView({block:'nearest', inline:'nearest'});
}
let railWindowHeight = window.innerHeight;
window.onresize = () => {
  if (window.innerHeight === railWindowHeight) return;
  railWindowHeight = window.innerHeight;
  revealActivePad();
};
function renderPads(state, previous, rebuild, translate) {
  if (rebuild) $('pads').replaceChildren();
  allTabs(state).forEach((pad, index) => {
    const temporary = index >= state.settings.pads.length;
    const numbered = !temporary && index < 9;
    let element = rebuild ? null : $(`pad-${pad.id}`);
    if (rebuild) {
      element = button(padInitial(pad), () => send('select', {id:pad.id}), 'pad');
      element.id = `pad-${pad.id}`;
      element.dataset.tone = String(pad.id % 6);
      showSiteIcon(element, pad);
      element.classList.toggle('temporary', temporary);
      if (temporary && index === state.settings.pads.length) {
        const label = text('span', '↗ ' + state.temporary.length, 'temporary-caption');
        label.id = 'rail-temporary-count';
        label.setAttribute('aria-hidden','true');
        $('pads').append(label);
      }
      if (numbered) element.setAttribute('aria-keyshortcuts', `Meta+${index + 1}`);
      element.oncontextmenu = event => {
        event.preventDefault();
        send('pad_menu', {id:pad.id});
      };
      element.onkeydown = event => {
        if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
          event.preventDefault();
          send('pad_menu', {id:pad.id});
        }
      };
      $('pads').append(element);
    }
    const selected = !state.home && currentId(state) === pad.id;
    if (rebuild || selected !== (!previous.home && currentId(previous) === pad.id)) {
      element.classList.toggle('active', selected);
      element.setAttribute('aria-pressed', String(selected));
    }
    const sleeping = Boolean(state.sleeping?.includes(pad.id));
    if (!rebuild && !translate && sleeping === Boolean(previous.sleeping?.includes(pad.id))) return;
    element.classList.toggle('sleeping', sleeping);
    const name = (temporary ? t('臨時瀏覽') + ' (' + state.temporary.length + ') · ' : '') + pad.title + (sleeping ? ` · ${t('已休眠')}` : '');
    element.title = name + (numbered ? ` · ⌘${index + 1}` : '');
    element.setAttribute('aria-label', name);
  });
}
function setReloadMode(stoppable) {
  const control = $('reload');
  const label = stoppable ? '停止載入' : '重新整理';
  control.dataset.action = stoppable ? 'stop' : 'reload';
  control.classList.toggle('stoppable', stoppable);
  // 同步 data-i18n 屬性，之後切換語言時 localizeDocument 才會翻成正確的標籤。
  ['title', 'aria-label'].forEach(attribute => {
    control.setAttribute(`data-i18n-${attribute}`, label);
    control.setAttribute(attribute, t(label));
  });
}
function renderLoadState(state, previous, translate) {
  const loading = !state.home && Boolean(state.loading);
  const failed = !state.home && Boolean(state.failure);
  if (!previous || loading !== (!previous.home && Boolean(previous.loading))) {
    setReloadMode(loading);
    $('status').classList.toggle('loading', loading);
    $('progress').hidden = !loading;
  }
  if (loading) {
    // 剛開始還沒有進度時也露出一小段，讓人知道已經在載入。
    const percent = Math.round(Math.max(state.progress || 0, 0.08) * 100);
    if ($('progress').getAttribute('aria-valuenow') !== String(percent)) {
      $('progress-bar').style.width = `${percent}%`;
      $('progress').setAttribute('aria-valuenow', String(percent));
    }
  }
  if (previous && !translate && state.home === previous.home && state.failure === previous.failure
      && state.dismissible === previous.dismissible && state.address === previous.address) return;
  $('load-error').hidden = !failed;
  $('load-dismiss').hidden = !(failed && state.dismissible);
  if (!failed) return;
  const crashed = state.failure === 'crashed';
  $('load-error-title').textContent = crashed ? t('網頁意外停止') : t('無法載入這個頁面');
  $('load-error-detail').textContent = crashed
    ? t('這個網頁的處理程序已結束，重新載入即可繼續。') : t('請檢查網路連線或網址，然後再試一次。');
  $('load-error-address').textContent = state.address || '';
}
function samePads(before, pads) {
  return before?.length === pads.length && pads.every(({id, title, url}, i) =>
    before[i].id === id && before[i].title === title && before[i].url === url);
}
function renderAddControls(full) {
  $('add').disabled = $('hero-add').disabled = full;
  const addTitle = full ? '已達 20 個網站上限' : '新增網站 ⌘T';
  $('add').setAttribute('data-i18n-title', addTitle);
  $('add').title = t(addTitle);
  $('hero-add').title = full ? t(addTitle) : t('新增網站');
}
function renderToolbar(state, previous, translate) {
  const {settings, home} = state;
  const homeChanged = home !== previous?.home;
  if (settings.side !== previous?.settings.side) document.documentElement.dataset.side = settings.side;
  if (homeChanged) {
    document.documentElement.dataset.home = String(home);
    $('home').hidden = !home;
    $('home-button').setAttribute('aria-pressed', String(home));
    $('reload').disabled = $('external').disabled = home;
  }
  if (translate || settings.pinned !== previous?.settings.pinned || state.pin_once !== previous?.pin_once) {
    const pinned = Boolean(settings.pinned || state.pin_once);
    $('pin').classList.toggle('active', pinned);
    $('pin').setAttribute('aria-pressed', String(pinned));
    $('pin').title = pinned ? t('取消固定顯示') : t('釘選：離開時不收合');
  }
  if (homeChanged || state.back !== previous?.back) $('back').disabled = home || !state.back;
  if (homeChanged || state.forward !== previous?.forward) $('forward').disabled = home || !state.forward;
  if (homeChanged || translate || settings.pads.length !== previous?.settings.pads.length) {
    const field = $('address');
    field.readOnly = false;
    field.placeholder = home ? t('臨時開啟網址或搜尋') : t('搜尋或輸入網址');
    field.setAttribute('aria-label', home ? field.placeholder : t('網址或搜尋'));
  }
  const address = home ? '' : (state.address || '');
  if (document.activeElement !== $('address') && $('address').value !== address) $('address').value = address;
  renderLoadState(state, previous, translate);
}
function renderStatus(state, previous, translate) {
  const label = state.home ? t('首頁') : state.failure ? t('載入失敗') : state.loading ? t('正在載入…') : state.title || t('準備就緒');
  if ($('status-text').textContent !== label) {
    $('status-text').replaceChildren(text('i', '', 'dot'), document.createTextNode(label));
  }
  if (!previous || translate || previous.undo_title !== state.undo_title) {
    $('undo-remove').hidden = !state.undo_title;
    $('undo-remove').title = state.undo_title ? t('復原「{name}」', {name:state.undo_title}) : '';
    $('status-shortcut').hidden = Boolean(state.undo_title);
  }
  if (!previous || translate || previous.shortcut_active !== state.shortcut_active || previous.shortcut_label !== state.shortcut_label) {
    $('status-shortcut').textContent = state.shortcut_active ? state.shortcut_label : t('快捷鍵未啟用');
    $('home-shortcut').textContent = state.shortcut_active ? state.shortcut_label : t('選單列圖示');
  }
}
window.render = state => {
  const previous = snapshot;
  const settings = state.settings;
  const before = previous?.settings;
  const nextLanguage = settings.language || 'en';
  const translate = language !== nextLanguage;
  if (translate) {
    language = nextLanguage;
    localizeDocument();
  }
  const padsChanged = !samePads(before?.pads, settings.pads);
  const temporaryChanged = !samePads(previous?.temporary || [], state.temporary || []);
  const selectionChanged = currentId(previous) !== currentId(state) || previous?.home !== state.home;
  const sleepingChanged = previous?.sleeping?.length !== state.sleeping?.length
    || state.sleeping?.some((id, index) => previous.sleeping[index] !== id);
  const refreshSettings = overlayMode === 'settings' && (
    padsChanged || translate || preferencesChanged(previous, state));
  if (refreshSettings) settingsView = captureSettingsView();
  snapshot = state;
  const rebuild = padsChanged || temporaryChanged;
  if (rebuild && siteIcons.size) {
    const live = new Set(allTabs(state).map(iconOrigin));
    for (const origin of siteIcons.keys()) if (!live.has(origin)) siteIcons.delete(origin);
  }
  if (rebuild || selectionChanged || sleepingChanged || translate) renderPads(state, previous, rebuild, translate);
  if (rebuild || selectionChanged) revealActivePad();
  if (!before || Boolean(before.pads.length) !== Boolean(settings.pads.length)) {
    $('suggestions').open = settings.pads.length === 0;
  }
  if (padsChanged || translate) {
    renderHomePads(settings.pads);
    renderQuickSites();
    renderAddControls(settings.pads.length >= MAX_SITES);
  }
  if (padsChanged || translate || before.side !== settings.side || before.hot_edge !== settings.hot_edge
      || before.pinned !== settings.pinned || state.pin_once !== previous?.pin_once
      || state.edge_enabled !== previous?.edge_enabled) renderHomeGuidance(state);
  renderToolbar(state, previous, translate);
  renderStatus(state, previous, translate);
  renderTemporary(state, temporaryChanged || !previous || translate);
  if (refreshSettings) renderSettings($('overlay'));
};
document.querySelectorAll('[data-action]').forEach(element => {
  element.onclick = () => send(element.dataset.action);
});
$('keep-tab').onclick = () => tabAction(currentId(snapshot), 'keep');
$('add').onclick = $('hero-add').onclick = () => send('new_pad');
$('empty-import').onclick = () => send('show_import');
$('settings').onclick = () => send('show_settings');
$('manage-sites').onclick = () => {
  settingsSection = 'sites';
  send('show_settings');
};
$('site-filter').oninput = () => {
  filterHomePads();
  $('stage').scrollTop = 0;
};
$('site-filter').onkeydown = navigateSiteList;
$('saved-sites').onkeydown = navigateSiteList;
$('pads').onkeydown = navigateSiteList;
function clearSiteFilter() {
  $('site-filter').value = '';
  $('site-filter').oninput();
  $('site-filter').focus();
}
$('clear-site-filter').onclick = clearSiteFilter;
$('home-pin').onclick = () => send('pin');
$('toast-close').onclick = hideToast;
// 滑鼠停在提示上時不倒數，避免訊息還沒讀完就消失。
$('toast').onmouseenter = () => clearTimeout(toastTimer);
$('toast').onmouseleave = armToastTimer;
$('toast').onfocusin = () => clearTimeout(toastTimer);
$('toast').onfocusout = event => {
  if (!$('toast').contains(event.relatedTarget)) {
    clearTimeout(toastTimer);
    toastTimer = setTimeout(armToastTimer, 0);
  }
};
$('resize-grip').onpointerdown = event => {
  if (event.button !== 0) return;
  event.preventDefault();
  send('begin_resize');
};
// 鍵盤與輔助技術啟動按鈕時沒有指標拖曳，改用可操作的尺寸設定。
$('resize-grip').onclick = event => {
  if (event.detail !== 0 || !snapshot) return;
  window.showSettings('general');
  $('more-settings').open = true;
  $('sidebar-width').focus();
};
$('address-form').onsubmit = event => {
  event.preventDefault();
  send('navigate', {address:$('address').value});
  $('address').blur();
};
$('address').onfocus = () => $('address').select();
function canonicalSite(address) {
  try { const url = new URL(address); return url.origin + url.pathname.replace(/\/$/, '') + url.search; }
  catch { return address; }
}
function renderQuickSites() {
  $('quick').replaceChildren();
  const services = [
    ['Gmail', 'https://mail.google.com'],
    ['Notion', 'https://www.notion.so'],
    ['ChatGPT', 'https://chatgpt.com'],
    ['YouTube', 'https://www.youtube.com'],
  ];
  const saved = new Map();
  for (const pad of snapshot.settings.pads) {
    const key = canonicalSite(pad.url);
    if (!saved.has(key)) saved.set(key, pad);
  }
  services.forEach(([name, address]) => {
    const existing = saved.get(canonicalSite(address));
    const element = button('', () => existing ? send('select', {id:existing.id}) : send('add', {address}), 'quick');
    element.disabled = !existing && (snapshot?.settings.pads.length || 0) >= MAX_SITES;
    const action = existing ? t('開啟 {name}', {name}) : t('加入 {name}', {name});
    element.setAttribute('aria-label', action);
    element.title = element.disabled ? t('已達 20 個網站上限') : action;
    element.append(text('strong', name), text('span', siteDomain(address), 'quick-domain'),
      text('span', existing ? t('開啟') : '+', 'quick-action'));
    $('quick').append(element);
  });
}
localizeDocument();
$('app-version').textContent = APP_VERSION;
// Cmd 快捷鍵由原生選單統一處理，避免同一個按鍵重複送出命令。
document.addEventListener('keydown', event => {
  if (event.isComposing || event.defaultPrevented) return;
  const filter = $('site-filter');
  if (!overlayMode && snapshot?.home && !$('home-tools').hidden && event.key === '/'
      && !event.metaKey && !event.altKey && !event.ctrlKey && event.target?.tagName !== 'INPUT') {
    event.preventDefault();
    focusSiteFilter();
    return;
  }
  if (event.key === 'Escape') {
    event.preventDefault();
    if (!overlayMode && snapshot?.home && filter.value &&
        (event.target === filter || $('saved-sites').contains(event.target))) {
      clearSiteFilter();
      return;
    }
    overlayMode ? dismiss() : send('hide');
  }
  if (event.key === 'Tab' && overlayMode) {
    const controls = Array.from($('overlay').querySelectorAll('button, input, select, summary, [tabindex]'))
      .filter(element => !element.disabled && element.tabIndex >= 0 && element.getClientRects().length);
    const first = controls[0];
    const last = controls.at(-1);
    const active = document.activeElement;
    if (!controls.length) { event.preventDefault(); $('overlay').focus(); }
    else if (event.shiftKey && (active === first || !controls.includes(active))) { event.preventDefault(); last.focus(); }
    else if (!event.shiftKey && (active === last || !controls.includes(active))) { event.preventDefault(); first.focus(); }
  }
});
send('ready');
