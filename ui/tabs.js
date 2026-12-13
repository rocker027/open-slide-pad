'use strict';
// 僅目前的執行階段知道臨時分頁，常用網站的順序與數字鍵維持原樣。
function currentId(state) {
  return state?.current_id ?? state?.settings.active;
}
function allTabs(state) {
  return state.settings.pads.concat(state.temporary || []);
}
function temporaryRow(tab) {
  const row = text('div', '', 'temporary-row');
  const open = button('', () => send('select', {id:tab.id}), 'tab-link');
  const copy = text('div', '', 'site-info');
  copy.append(text('strong', tab.title), text('small', siteDomain(tab.url)));
  open.title = tab.title + '\n' + tab.url;
  open.append(text('span', '↗', 'temporary-mark'), copy);
  const close = button('×', () => send('remove', {id:tab.id}), 'icon');
  close.id = 'close-temp-' + tab.id;
  close.setAttribute('aria-label', t('關閉「{name}」', {name:tab.title}));
  close.title = t('關閉分頁');
  row.append(open, close);
  return row;
}
function renderTemporary(state, rebuild) {
  const tabs = state.temporary || [];
  if (rebuild) {
    $('temporary-group').hidden = !tabs.length;
    $('temporary-count').textContent = String(tabs.length);
    $('temporary-list').replaceChildren(...tabs.map(temporaryRow));
  }
  const active = tabs.some(tab => tab.id === currentId(state));
  const keep = $('keep-tab');
  keep.hidden = state.home || !active;
  keep.disabled = state.settings.pads.length >= MAX_SITES || Boolean(state.failure || state.loading);
  keep.title = state.settings.pads.length >= MAX_SITES ? t('已達 20 個網站上限') : t('保留為常用網站');
  $('status-shortcut').hidden = !keep.hidden || Boolean(state.undo_title);
}
function tabAction(id, operation) {
  send('tab_action', {id, operation});
}
