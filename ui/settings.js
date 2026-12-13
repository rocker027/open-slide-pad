'use strict';
// 與 app.js 一起嵌入本機面板，共用已確認的 snapshot。
function row(title, description, control) {
  const element = text('div', '', 'setting-row');
  const copy = text('div', '');
  copy.append(text('strong', title));
  if (description) {
    const hint = text('p', description);
    hint.id = `${control.id}-description`;
    control.setAttribute('aria-describedby', hint.id);
    copy.append(hint);
  }
  element.append(copy, control);
  return element;
}
function toggle(label, checked, action) {
  const control = button('', () => send(action), 'switch-button');
  control.id = `setting-${action}`;
  control.setAttribute('role', 'switch');
  control.setAttribute('aria-label', label);
  control.setAttribute('aria-checked', String(checked));
  return control;
}
function sideControl(side) {
  const group = text('div', '', 'segmented');
  group.setAttribute('role', 'group');
  group.setAttribute('aria-label', t('側欄位置'));
  [['left', t('← 左側')], ['right', t('右側 →')]].forEach(([value, label]) => {
    const option = button(label, () => { if (snapshot.settings.side !== value) send('side'); }, 'segment');
    option.id = `side-${value}`;
    option.setAttribute('aria-pressed', String(side === value));
    group.append(option);
  });
  return group;
}
function padRow(pad, index, total) {
  const entry = text('div', '', 'site-row managed-site');
  const info = text('div', '', 'site-info');
  info.title = `${pad.title}\n${pad.url}`;
  info.append(text('strong', pad.title), text('small', pad.url));
  const actions = text('div', '', 'site-actions');
  const up = button('↑', () => send('move', {id:pad.id, position:index - 1}), 'mini-button');
  const down = button('↓', () => send('move', {id:pad.id, position:index + 1}), 'mini-button');
  up.disabled = index === 0;
  down.disabled = index === total - 1;
  up.setAttribute('aria-label', t('將 {name} 向上移', {name:pad.title}));
  down.setAttribute('aria-label', t('將 {name} 向下移', {name:pad.title}));
  const rename = button(t('編輯'), () => editPad(pad), 'mini-button');
  rename.setAttribute('aria-label', t('編輯 {name} 的名稱與設定', {name:pad.title}));
  const remove = button(t('移除'), () => send('remove', {id:pad.id}), 'mini-button danger');
  [[up, 'up'], [down, 'down'], [rename, 'rename'], [remove, 'remove']].forEach(([control, name]) => { control.id = `site-${pad.id}-${name}`; });
  remove.setAttribute('aria-label', t('移除 {name}', {name:pad.title}));
  actions.append(up, down, rename, remove);
  entry.append(info, actions);
  return entry;
}
function siteOptions(pad, form) {
  const preferences = snapshot.settings.site_preferences?.[pad.id] || {};
  const section = text('div', '', 'preferences-list site-preferences');
  const zoom = document.createElement('input');
  Object.assign(zoom,{id:'site-zoom',type:'range',min:'50',max:'200',step:'1',value:String(preferences.zoom || 100)});
  const zoomLabel = text('label', t('網頁縮放'), 'field width-label');
  zoomLabel.htmlFor = zoom.id;
  const value = text('output', zoom.value + '%');
  value.htmlFor = zoom.id;
  zoom.oninput = () => { value.textContent = zoom.value + '%'; };
  zoomLabel.append(value);
  const zoomRow = text('div','','width-setting');
  zoomRow.append(zoomLabel,zoom);
  let remember = preferences.width != null;
  const width = Math.max(360, Math.min(960, Math.round(preferences.width || snapshot.panel_width || snapshot.settings.width)));
  const rememberWidth = toggle(t('記住此站寬度'), remember, 'site-width');
  rememberWidth.onclick = () => {
    remember = !remember;
    rememberWidth.setAttribute('aria-checked',String(remember));
  };
  const sleep = document.createElement('select');
  sleep.id = 'site-sleep';
  sleep.setAttribute('aria-label', t('此站休眠時間'));
  for (const delay of ['',0,5,15,30,60,120]) {
    const label = delay === '' ? t('依一般設定') : delay === 0 ? t('永不休眠') : t('{minutes} 分鐘',{minutes:delay});
    const option = text('option',label);
    option.value = String(delay);
    sleep.append(option);
  }
  sleep.value = String(preferences.sleep ?? '');
  section.append(zoomRow, row(t('記住此站寬度'), t('使用 {width} pt。開啟後拖曳可調整，不影響其他網站。',{width}), rememberWidth),
    row(t('此站休眠時間'), snapshot.settings.sleep_after_minutes === 0 ? t('一般設定已停用休眠，此偏好會先保留。') : '', sleep));
  form.append(section);
  return () => {
    const result = {};
    if (Number(zoom.value) !== 100) result.zoom = Number(zoom.value);
    if (remember) result.width = width;
    if (sleep.value !== '') result.sleep = Number(sleep.value);
    return result;
  };
}

const SHORTCUT_MODIFIERS = [['control','⌃'],['option','⌥'],['shift','⇧'],['command','⌘']];
function shortcutKeys() {
  return [['Space', t('空白鍵 Space')],
    ...Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ', letter => [`Key${letter}`, letter]),
    ...Array.from('0123456789', digit => [`Digit${digit}`, digit]),
    ...Array.from({length:20}, (_, index) => [`F${index + 1}`, `F${index + 1}`])];
}
function fillShortcutDraft(shortcut) {
  SHORTCUT_MODIFIERS.forEach(([name]) => { $(`shortcut-${name}`).checked = shortcut[name]; });
  $('shortcut-key').value = shortcut.key;
}
function shortcutRecorder(keys, onRecord = fillShortcutDraft) {
  const recorder = document.createElement('input');
  Object.assign(recorder, {id:onRecord === fillShortcutDraft ? 'shortcut-recorder' : 'switch-recorder', className:'recorder', readOnly:true, placeholder:t('點這裡，再按下新的組合鍵')});
  recorder.setAttribute('aria-label', t('錄製快捷鍵'));
  recorder.onkeydown = event => {
    if (event.key === 'Tab') return;
    event.preventDefault();
    // Esc 只取消錄製，不往上傳到關閉設定的處理器。
    event.stopPropagation();
    if (event.key === 'Escape') { recorder.blur(); return; }
    const key = keys.find(([value]) => value === event.code);
    if (!key || !(event.metaKey || event.altKey || event.ctrlKey)) return;
    const shortcut = {control:event.ctrlKey, option:event.altKey, shift:event.shiftKey, command:event.metaKey, key:event.code};
    onRecord(shortcut);
    recorder.value = SHORTCUT_MODIFIERS.filter(([name]) => shortcut[name]).map(([, symbol]) => symbol).join('') + key[1];
  };
  return recorder;
}
function shortcutEditor() {
  const form = document.createElement('form');
  form.id = 'shortcut-form';
  form.className = 'shortcut-editor';
  form.append(text('strong', t('顯示／收合快捷鍵')));
  const status = snapshot.shortcut_active
    ? t('目前使用 {shortcut}', {shortcut:snapshot.shortcut_label}) : t('目前未啟用，請選擇組合後重新套用');
  form.append(text('p', status, 'hint'));
  const controls = text('div', '', 'shortcut-controls');
  [['control','⌃ Control'],['option','⌥ Option'],['shift','⇧ Shift'],['command','⌘ Command']].forEach(([name, title]) => {
    const label = text('label', '', 'modifier');
    const input = document.createElement('input');
    Object.assign(input, {type:'checkbox', id:`shortcut-${name}`, checked:snapshot.settings.toggle_shortcut[name]});
    label.append(input, document.createTextNode(title));
    controls.append(label);
  });
  const keyLabel = text('label', t('搭配按鍵'), 'field');
  keyLabel.htmlFor = 'shortcut-key';
  const select = document.createElement('select');
  select.id = 'shortcut-key';
  const keys = shortcutKeys();
  keys.forEach(([value, label]) => {
    const option = text('option', label);
    option.value = value;
    select.append(option);
  });
  select.value = snapshot.settings.toggle_shortcut.key;
  const actions = submitRow(t('套用快捷鍵'));
  actions.lastChild.id = 'shortcut-submit';
  const reset = button(t('恢復預設'), () => {
    const shortcut = {control:false, option:false, shift:true, command:true, key:'Space'};
    // 已保存預設值時後端狀態不變，仍須清除表單尚未套用的草稿。
    fillShortcutDraft(shortcut);
    $('shortcut-recorder').value = '';
    send('set_shortcut', {shortcut});
  }, 'pill');
  reset.id = 'shortcut-reset';
  actions.prepend(reset);
  form.append(shortcutRecorder(keys), controls, keyLabel, select,
    text('p', t('至少選一個 ⌘、⌥ 或 ⌃。套用後立即生效，下次開啟也會保留。'), 'hint'), actions);
  if (snapshot.shortcut_error) {
    const error = text('p', snapshot.shortcut_error, 'hint danger');
    error.setAttribute('role', 'alert');
    form.append(error);
  }
  form.onsubmit = event => {
    event.preventDefault();
    const shortcut = {key:select.value};
    ['control','option','shift','command'].forEach(name => {
      shortcut[name] = $(`shortcut-${name}`).checked;
    });
    send('set_shortcut', {shortcut});
  };
  return form;
}
// 進度、使用中的分頁與視窗位置不影響偏好，避免每次更新都序列化網站清單。
function preferencesChanged(previous, state) {
  if (!previous) return true;
  const before = previous.settings;
  const next = state.settings;
  return previous.login_status !== state.login_status || previous.switch_label !== state.switch_label || previous.switch_error !== state.switch_error
    || previous.switch_local !== state.switch_local || previous.shortcut_error !== state.shortcut_error || previous.shortcut_active !== state.shortcut_active
    || previous.shortcut_label !== state.shortcut_label || previous.undo_title !== state.undo_title
    || before.side !== next.side || before.width !== next.width || before.height !== next.height
    || before.hot_edge !== next.hot_edge || before.pinned !== next.pinned || previous.pin_once !== state.pin_once
    || before.sleep_when_hidden !== next.sleep_when_hidden || before.sleep_after_minutes !== next.sleep_after_minutes
    || JSON.stringify(before.lookup_services) !== JSON.stringify(next.lookup_services)
    || JSON.stringify(before.site_preferences) !== JSON.stringify(next.site_preferences)
    || JSON.stringify(before.toggle_shortcut) !== JSON.stringify(next.toggle_shortcut);
}
function captureSettingsView() {
  if (!snapshot) return null;
  const form = $('shortcut-form');
  const draft = form ? {key:$('shortcut-key').value} : null;
  if (draft) SHORTCUT_MODIFIERS.forEach(([name]) => { draft[name] = $(`shortcut-${name}`).checked; });
  const active = document.activeElement;
  return {
    draft, recorder:$('shortcut-recorder')?.value,
    sourceShortcut:JSON.stringify(snapshot.settings.toggle_shortcut),
    moreOpen:Boolean($('more-settings')?.open),
    focusId:$('overlay').contains(active) ? active.id : null,
    scrollTop:$('overlay').scrollTop,
  };
}
function selectSettingsSection(section, focus = false) {
  settingsSection = ['general', 'sites', 'shortcuts'].includes(section) ? section : 'general';
  ['general', 'sites', 'shortcuts'].forEach(name => {
    const selected = name === settingsSection;
    $(`settings-${name}`).hidden = !selected;
    const tab = $(`settings-tab-${name}`);
    tab.setAttribute('aria-selected', String(selected));
    tab.tabIndex = selected ? 0 : -1;
  });
  ensureSettingsContent(settingsSection);
  if (focus) {
    $('overlay').scrollTop = 0;
    $(`settings-tab-${settingsSection}`).focus();
  }
}
function settingsNavigation() {
  const nav = text('div', '', 'settings-nav');
  nav.setAttribute('role', 'tablist');
  nav.setAttribute('aria-label', t('設定分類'));
  const sections = [['general', t('一般')], ['sites', t('網站')], ['shortcuts', t('快捷鍵')]];
  sections.forEach(([name, label], index) => {
    const tab = button(label, () => selectSettingsSection(name, true), 'settings-tab');
    tab.id = `settings-tab-${name}`;
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-controls', `settings-${name}`);
    tab.onkeydown = event => {
      let next;
      if (event.key === 'ArrowRight') next = (index + 1) % sections.length;
      if (event.key === 'ArrowLeft') next = (index + sections.length - 1) % sections.length;
      if (event.key === 'Home') next = 0;
      if (event.key === 'End') next = sections.length - 1;
      if (next === undefined) return;
      event.preventDefault();
      selectSettingsSection(sections[next][0], true);
    };
    nav.append(tab);
  });
  return nav;
}
function settingsPanel(name) {
  const panel = text('section', '', 'settings-panel');
  panel.id = `settings-${name}`;
  panel.setAttribute('role', 'tabpanel');
  panel.setAttribute('aria-labelledby', `settings-tab-${name}`);
  return panel;
}
function restoreSettingsView() {
  selectSettingsSection(settingsSection);
  if (!settingsView) {
    $(`settings-tab-${settingsSection}`).focus();
    return;
  }
  if (settingsView.moreOpen) {
    ensureSettingsContent('general');
    $('more-settings').open = true;
  }
  // 只有快捷鍵本身成功改變才採用新值；其他偏好更新不能沖掉未套用草稿。
  if (settingsView.draft && settingsView.sourceShortcut === JSON.stringify(snapshot.settings.toggle_shortcut)) {
    ensureSettingsContent('shortcuts');
    fillShortcutDraft(settingsView.draft);
    $('shortcut-recorder').value = settingsView.recorder;
  }
  const active = $(settingsView.focusId);
  if (!active || active.disabled || !active.getClientRects().length) {
    // 移除、復原或停用後原按鈕可能消失。短視窗的頁籤也會捲出畫面。
    $('overlay').scrollTop = 0;
    $(`settings-tab-${settingsSection}`).focus();
    return;
  }
  $('overlay').scrollTop = settingsView.scrollTop;
  active.focus({preventScroll:true});
  active.scrollIntoView({block:'nearest'});
}
function renderSettings(element) {
  if (!snapshot) return;
  $('overlay-title').textContent = t('設定');
  $('overlay-close').setAttribute('aria-label', t('關閉'));
  while (element.children.length > 1) element.lastChild.remove();
  const general = settingsPanel('general');
  const sites = settingsPanel('sites');
  const shortcutsPanel = settingsPanel('shortcuts');
  const header = $('overlay-title').parentElement;
  header.querySelector('.settings-nav')?.remove();
  header.append(settingsNavigation());
  element.append(general, sites, shortcutsPanel);
  restoreSettingsView();
}
// 先保留 tabpanel 與 aria-controls 的關係，第一次切入才建內容。
function ensureSettingsContent(section) {
  const panel = $(`settings-${section}`);
  if (panel.firstChild) return;
  if (section === 'general') renderGeneral(panel, snapshot.settings);
  if (section === 'sites') renderManagedSites(panel, snapshot.settings);
  if (section === 'shortcuts') renderShortcuts(panel);
}
function addLoginPreference(parent, status) {
  const login = toggle(t('登入時啟動'), status === 'on', 'set_login');
  login.disabled = !['on','off'].includes(status);
  login.onclick = () => send('set_login',{enabled:status === 'off'});
  const description = status === 'approval' ? t('需要在系統設定核准此登入項目。')
    : status === 'not_found' ? t('系統找不到登入項目，請從「應用程式」啟動。')
    : login.disabled ? t('請使用安裝在 Mac 上的正式 App。') : '';
  parent.append(row(t('登入時啟動'),description,login));
  if (status === 'approval') {
    const actions = text('div','','form-actions');
    const revoke = button(t('取消申請'), () => send('set_login',{enabled:false}));
    revoke.id = 'login-revoke';
    const open = button(t('開啟系統設定'), () => send('open_login_settings'));
    open.id = 'login-settings';
    actions.append(revoke,open);
    parent.append(actions);
  }
}
function renderGeneral(general, settings) {
  const languageSelect = document.createElement('select');
  languageSelect.id = 'language-select';
  languageSelect.setAttribute('aria-label', t('介面語言'));
  [['en', 'English'], ['zh-TW', '繁體中文']].forEach(([value, label]) => {
    const option = text('option', label);
    option.value = value;
    languageSelect.append(option);
  });
  languageSelect.value = language;
  languageSelect.onchange = () => {
    const selected = languageSelect.value;
    // 等待後端保存成功的 snapshot，避免失敗時介面顯示未保存的語言。
    languageSelect.value = language;
    send('set_language', {language:selected});
  };
  const behavior = text('div', '', 'preferences-list');
  behavior.append(
    row(t('側欄位置'), '', sideControl(settings.side)),
    row(t('觸碰邊緣開啟'), t('游標停留片刻即可滑出'), toggle(t('觸碰邊緣開啟'), settings.hot_edge, 'hot_edge')),
    row(t('固定顯示'), t('游標移開時仍保留側欄'), toggle(t('固定顯示'), Boolean(settings.pinned || snapshot.pin_once), 'pin')),
  );
  addLoginPreference(behavior,snapshot.login_status);
  const languageRow = text('div', '', 'preferences-list');
  languageRow.append(row(t('介面語言'), '', languageSelect));
  general.append(text('h3', t('側欄'), 'section-title'), behavior, languageRow);
  const more = text('details', '', 'more-settings');
  more.id = 'more-settings';
  const summary = text('summary', t('更多設定：尺寸與休眠'));
  summary.id = 'more-settings-toggle';
  more.append(summary);
  general.append(more);
  const services = button(t('管理服務'), manageServices);
  services.id = 'manage-services';
  general.append(row(t('選字查詢'),t('從 macOS「服務」選取，確認後才送出。'),services));
  const sleepSelect = document.createElement('select');
  sleepSelect.id = 'sleep-select';
  sleepSelect.setAttribute('aria-label', t('背景分頁休眠'));
  [0,5,15,30,60,120].forEach(minutes => {
    const option = text('option', minutes ? t('{minutes} 分鐘', {minutes}) : t('停用'));
    option.value = String(minutes);
    sleepSelect.append(option);
  });
  sleepSelect.value = String(settings.sleep_after_minutes ?? 15);
  sleepSelect.onchange = () => {
    const minutes = Number(sleepSelect.value);
    sleepSelect.value = String(snapshot.settings.sleep_after_minutes ?? 15);
    send('set_sleep', {minutes});
  };
  const sleep = text('div', '', 'preferences-list');
  sleep.append(row(t('背景分頁休眠'), t('背景網站閒置後釋放記憶體。側欄展開時，目前網站保持運作。恢復時重新載入，未提交的輸入內容或即時狀態可能無法保留。'), sleepSelect));
  const hiddenSleepToggle = toggle(t('收起後也休眠'), Boolean(settings.sleep_when_hidden), 'set_sleep_when_hidden');
  hiddenSleepToggle.disabled = (settings.sleep_after_minutes ?? 15) === 0;
  hiddenSleepToggle.onclick = () => send('set_sleep_when_hidden', {enabled:!Boolean(snapshot.settings.sleep_when_hidden)});
  const hiddenSleepDescription = t('側欄收起後，目前網站也會依上方時間休眠。重新開啟側欄時會重新載入。播放、即時連線與未提交的輸入可能無法保留，cookies 會保留。');
  sleep.append(row(t('收起後也休眠'), hiddenSleepToggle.disabled
    ? `${t('請先選擇休眠時間，才能調整此設定。')} ${hiddenSleepDescription}`
    : hiddenSleepDescription, hiddenSleepToggle));
  const widthLabel = text('label', t('側欄寬度'), 'field width-label');
  widthLabel.htmlFor = 'sidebar-width';
  const widthValue = text('output', `${Math.round(settings.width)} pt`);
  widthValue.htmlFor = 'sidebar-width';
  widthLabel.append(widthValue);
  const size = text('div', '', 'preferences-list');
  const width = text('div', '', 'width-setting');
  const range = document.createElement('input');
  Object.assign(range, {id:'sidebar-width', type:'range', min:'360', max:'960', step:'1', value:settings.width});
  range.setAttribute('aria-label', t('側欄寬度'));
  range.oninput = () => { widthValue.textContent = `${range.value} pt`; };
  range.onchange = () => send('width', {width:Number(range.value)});
  const fullHeight = button(t('恢復全高'), () => send('full_height'));
  fullHeight.id = 'full-height';
  width.append(widthLabel, range);
  size.append(width, row(t('視窗高度'), settings.height === null ? t('跟隨螢幕可用高度') : t('目前 {height} pt · 拖曳邊緣或下角調整', {height:Math.round(settings.height)}), fullHeight));
  more.append(size, sleep);
  const quit = button(t('結束 Open Slide Pad'), () => send('quit'), 'pill');
  quit.id = 'settings-quit';
  const footer = text('div', '', 'settings-footer');
  footer.append(quit, text('small', `Open Slide Pad ${APP_VERSION}`));
  general.append(footer);
}

function renderManagedSites(sites, settings) {
  sites.append(text('h3', t('管理網站 · {count} / 20', {count:settings.pads.length}), 'section-title'));
  const siteActions = text('div', '', 'site-management-actions');
  const add = button(t('新增網站'), () => send('new_pad'), 'primary');
  add.id = 'settings-add-site';
  add.disabled = settings.pads.length >= MAX_SITES;
  const importButton = button(t('從 Chrome 匯入書籤'), () => send('show_import'), 'pill');
  importButton.id = 'import-bookmarks';
  importButton.disabled = settings.pads.length >= MAX_SITES;
  siteActions.append(add, importButton);
  sites.append(siteActions);
  // 對話框開啟時背景是 inert，復原必須在管理區也有入口。
  if (snapshot.undo_title) {
    const undo = button(t('復原「{name}」', {name:snapshot.undo_title}), () => send('undo_remove'), 'pill');
    undo.id = 'settings-undo';
    sites.append(undo);
  }
  if (settings.pads.length) {
    const list = text('div', '', 'preferences-list');
    settings.pads.forEach((pad, index) => list.append(padRow(pad, index, settings.pads.length)));
    sites.append(list, text('p', t('用箭頭調整順序。移除後可在這裡復原最近一個網站；登入資料不受影響。'), 'hint'));
  } else {
    sites.append(text('p', t('尚未加入網站，按上方「新增網站」開始。'), 'hint'));
  }
}

function renderShortcuts(shortcutsPanel) {
  shortcutsPanel.append(shortcutEditor(),switchShortcutEditor());
  shortcutsPanel.append(text('h3', t('其他快捷鍵'), 'section-title'));
  const shortcuts = text('div', '', 'preferences-list shortcut-list');
  [[t('快速切換'),snapshot.switch_local || '⇧⌘K'],[t('切回上一個分頁'),'⇧⌘ ['],[t('網頁縮放'),'⌘ + / − / 0'],[t('選取網址'),'⌘ L'],[t('新增網站'),'⌘ T'],[t('重新整理'),'⌘ R'],[t('停止載入'),'⌘ .'],[t('上一頁／下一頁'),'⌘ [ / ⌘ ]'],[t('切換網站'),'⌘ 1–9'],[t('首頁篩選網站'),'/'],[t('收合側欄'),'⌘ W'],[t('開啟設定'),'⌘ ,']].forEach(([name, keys]) => {
    const item = text('div', '', 'shortcut-row');
    item.append(text('span', name), text('kbd', keys));
    shortcuts.append(item);
  });
  shortcutsPanel.append(shortcuts);
}
