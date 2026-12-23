'use strict';
// 篩選與方向鍵只改動控制頁。確認後才要求 Rust 選取、喚醒並保存常用網站。
let switcherFromHidden = false;
const MAX_TEMPORARY = 5;
const WORD_BREAK = /[\s\-_/·|:]+/;
function initialsOf(title) {
  return title.replace(/(\p{Ll})(\p{Lu})/gu, '$1 $2').split(WORD_BREAK)
    .map(word => Array.from(word)[0] ?? '').join('').toLowerCase();
}
function matchRank(tab, needle) {
  const title = tab.title.toLowerCase();
  const domain = siteDomain(tab.url).toLowerCase();
  const words = title.split(WORD_BREAK);
  if (title.startsWith(needle)) return 0;
  if (domain.startsWith(needle) || words.some(word => word.startsWith(needle))) return 1;
  if (title.includes(needle) || domain.includes(needle)) return 2;
  return initialsOf(tab.title).includes(needle) ? 3 : Infinity;
}
function switchMatches(needle) {
  const tabs = allTabs(snapshot);
  if (!needle) return tabs.filter(tab => tab.id === snapshot.previous).concat(tabs.filter(tab => tab.id !== snapshot.previous));
  return tabs.map(tab => ({tab, rank:matchRank(tab, needle)}))
    .filter(({rank}) => rank !== Infinity)
    .sort((a, b) => a.rank - b.rank)
    .map(({tab}) => tab);
}
function switchRow(id, action, title, detail) {
  const row = button('', action, 'switch-option');
  row.tabIndex = -1;
  row.id = id;
  row.setAttribute('role','option');
  const copy = text('div','','site-info');
  copy.append(text('strong',title),text('small',detail));
  row.append(copy);
  return row;
}
function tabRow(tab) {
  const row = switchRow('switch-option-' + tab.id, () => send('select',{id:tab.id}), tab.title, siteDomain(tab.url));
  const mark = text('span', padInitial(tab), 'site-monogram');
  mark.dataset.tone = String(tab.id % 6);
  mark.setAttribute('aria-hidden','true');
  showSiteIcon(mark, tab);
  row.prepend(mark);
  const saved = snapshot.settings.pads.findIndex(pad => pad.id === tab.id);
  if (snapshot.sleeping?.includes(tab.id)) row.append(text('small',t('休眠中'),'switch-badge'));
  else if (snapshot.opened?.includes(tab.id)) row.append(text('small',t('已開啟'),'switch-badge'));
  if (saved < 0) row.append(text('small',t('臨時'),'switch-badge'));
  else if (saved < 9) row.append(text('kbd','⌘ ' + (saved+1)));
  return row;
}
function parseAddress(value) {
  try { return new URL(value); }
  catch { return null; }
}
function addressCandidate(query) {
  if (/^[a-z][a-z\d+.-]*:\/\//i.test(query)) return query;
  if (/\s/.test(query)) return null;
  const authority = query.split(/[/?#]/)[0];
  const host = authority.replace(/:[^:]*$/, '');
  const named = host.includes('.') || host.toLowerCase() === 'localhost';
  const hosted = named && /^[a-z\d.-]+:\d{1,5}$/i.test(authority);
  if (!hosted && parseAddress(query)) return query;
  return named ? 'https://' + query : null;
}
function isUnsupportedAddress(query) {
  const candidate = addressCandidate(query);
  if (candidate === null) return false;
  const url = parseAddress(candidate);
  return !url || !['http:', 'https:'].includes(url.protocol) || Boolean(url.username || url.password);
}
function searchRow(query) {
  const blocked = isUnsupportedAddress(query) ? t('網址格式不正確')
    : (snapshot.temporary?.length || 0) >= MAX_TEMPORARY ? t('已有 5 個臨時分頁，請先關閉或保留一個') : '';
  const row = switchRow('switch-open', () => {
    send('home');
    send('navigate',{address:query});
  }, t('開啟或搜尋「{query}」',{query}), blocked || t('在新的臨時分頁開啟'));
  row.disabled = Boolean(blocked);
  return row;
}
window.showSwitcher = (fromHidden = false) => {
  if (!snapshot) return;
  switcherFromHidden = fromHidden || (overlayMode === 'switcher' && switcherFromHidden);
  const element = overlay(t('快速切換'), 'switcher');
  const {fieldLabel, input} = inputField('switch-query', t('依名稱或網域搜尋'));
  Object.assign(input, {required:false, type:'search', placeholder:t('依名稱或網域搜尋')});
  fieldLabel.className = 'sr-only';
  input.setAttribute('role','combobox');
  input.setAttribute('aria-expanded','true');
  input.setAttribute('aria-controls','switch-options');
  input.setAttribute('aria-autocomplete','list');
  const list = text('div','','switch-list');
  list.id = 'switch-options';
  list.setAttribute('role','listbox');
  list.setAttribute('aria-label',t('網站與臨時分頁'));
  const empty = text('p',t('找不到符合的網站'),'hint');
  empty.setAttribute('role','status');
  empty.id = 'switch-empty';
  const previous = button(t('切回上一個分頁'), () => send('previous'), 'text-button');
  previous.id = 'switch-previous';
  previous.hidden = !snapshot.previous;
  const help = text('div','','switch-help');
  help.append(text('small', t('↑ ↓ 選擇，Return 開啟，Esc 取消')), previous);
  element.append(fieldLabel, input, help, empty, list);
  let position = 0;
  function move(index) {
    const rows = Array.from(list.children);
    if (!rows.length) {
      input.removeAttribute('aria-activedescendant');
      return;
    }
    position = (index + rows.length) % rows.length;
    rows.forEach((row, i) => row.setAttribute('aria-selected',String(i === position)));
    input.setAttribute('aria-activedescendant',rows[position].id);
    rows[position].scrollIntoView({block:'nearest'});
  }
  input.oninput = () => {
    const query = input.value.trim();
    const rows = switchMatches(query.toLowerCase()).map(tabRow);
    empty.hidden = Boolean(rows.length);
    if (!rows.length && query) rows.push(searchRow(query));
    list.replaceChildren(...rows);
    move(0);
  };
  input.onkeydown = event => {
    if (event.isComposing || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      if (!event.repeat) list.children[position]?.click();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      move(position + (event.key === 'ArrowDown' ? 1 : -1));
    }
  };
  input.focus();
  input.oninput();
};

function switchShortcutEditor() {
  const form = document.createElement('form');
  form.className = 'shortcut-editor';
  form.id = 'switch-form';
  const current = snapshot.switch_label ? t('目前使用 {shortcut}',{shortcut:snapshot.switch_label})
    : t('尚未設定全域快捷鍵');
  let draft = null;
  const actions = submitRow(t('套用快捷鍵'));
  const submit = actions.lastChild;
  submit.id = 'switch-apply';
  submit.disabled = true;
  const recorder = shortcutRecorder(shortcutKeys(), shortcut => {
    draft = shortcut;
    submit.disabled = false;
  });
  recorder.id = 'switch-recorder';
  recorder.setAttribute('aria-label',t('錄製快速切換快捷鍵'));
  const clear = button(t('停用全域快捷鍵'), () => send('clear_switch_shortcut'));
  clear.id = 'switch-clear';
  clear.disabled = !snapshot.settings.switch_shortcut;
  actions.prepend(clear);
  form.append(text('strong',t('快速切換')),text('p',current,'hint'),recorder,
    text('p',t('在 App 內可按 {shortcut}。設定全域快捷鍵後，在其他 App 也能搜尋分頁。',
      {shortcut:snapshot.switch_local || '⇧⌘K'}),'hint'),actions);
  if (snapshot.switch_error) {
    const error = text('p',snapshot.switch_error,'hint danger');
    error.setAttribute('role','alert');
    form.append(error);
  }
  form.onsubmit = event => {
    event.preventDefault();
    if (draft) send('set_switch_shortcut',{shortcut:draft});
  };
  return form;
}
