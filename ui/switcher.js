'use strict';
// 篩選與方向鍵只改動控制頁。確認後才要求 Rust 選取、喚醒並保存常用網站。
let switcherFromHidden = false;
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
  let results = [];
  let position = 0;
  function move(index) {
    if (!results.length) {
      input.removeAttribute('aria-activedescendant');
      return;
    }
    position = (index + results.length) % results.length;
    for (let i=0; i<results.length; i++) {
      list.children[i].setAttribute('aria-selected',String(i === position));
    }
    const selected = list.children[position];
    input.setAttribute('aria-activedescendant',selected.id);
    selected.scrollIntoView({block:'nearest'});
  }
  input.oninput = () => {
    const needle = input.value.toLowerCase().trim();
    results = allTabs(snapshot).filter(tab => tab.title.toLowerCase().includes(needle) ||
      siteDomain(tab.url).toLowerCase().includes(needle));
    empty.hidden = Boolean(results.length);
    list.replaceChildren();
    for (const tab of results) {
      const item = button('', () => send('select',{id:tab.id}), 'switch-option');
      item.tabIndex = -1;
      item.id = 'switch-option-' + tab.id;
      item.setAttribute('role','option');
      const copy = text('div','','site-info');
      copy.append(text('strong',tab.title),text('small',siteDomain(tab.url)));
      const saved = snapshot.settings.pads.findIndex(p => p.id === tab.id);
      item.append(copy);
      if (snapshot.sleeping?.includes(tab.id)) item.append(text('small',t('休眠中'),'switch-badge'));
      else if (snapshot.opened?.includes(tab.id)) item.append(text('small',t('已開啟'),'switch-badge'));
      if (saved < 0) item.append(text('small',t('臨時'),'switch-badge'));
      else if (saved < 9) item.append(text('kbd','⌘ ' + (saved+1)));
      list.append(item);
    }
    move(0);
  };
  input.onkeydown = event => {
    if (event.isComposing || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      if (results[position]) send('select',{id:results[position].id});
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
