// 沿用 test-shortcut-ui 的離線 DOM 與 IPC 紀錄，覆蓋面板中跨狀態的操作。
const assert = require('node:assert/strict');

module.exports = function testPanel({window, document, event, sent, populated, full}) {
  const get = id => document.getElementById(id);
  const key = (name, fields = {}) => {
    const stroke = event('keydown', {key:name, ...fields});
    document.activeElement.dispatchEvent(stroke);
    return stroke;
  };

  window.closeOverlay();
  window.render(populated);
  const filter = get('site-filter');
  get('home-button').focus();
  get('stage').scrollTop = 300;
  assert.ok(key('/').defaultPrevented);
  assert.equal(document.activeElement, filter);
  assert.equal(get('stage').scrollTop, 0, '鍵盤叫出篩選欄時，Return 將開啟的第一筆必須可見');
  filter.value = 'example.com';
  get('stage').scrollTop = 300;
  filter.dispatchEvent(event('input'));
  assert.equal(get('stage').scrollTop, 0);
  assert.equal(get('filter-status').textContent, 'Matching sites: 1');
  const beforeSearch = sent.length;
  key('Enter', {isComposing:true});
  key('Enter', {repeat:true});
  key('Enter', {metaKey:true});
  assert.equal(sent.length, beforeSearch);
  key('Enter');
  assert.deepEqual(sent.at(-1), {action:'select', id:12});
  key('ArrowDown');
  assert.equal(document.activeElement.id, 'site-12');
  key('Escape');
  assert.equal(document.activeElement, filter);
  assert.equal(filter.value, '');
  assert.equal(sent.length, beforeSearch + 1);
  filter.value = 'nothing.example';
  filter.dispatchEvent(event('input'));
  key('Enter');
  key('Escape', {isComposing:true});
  assert.equal(filter.value, 'nothing.example');
  assert.equal(sent.length, beforeSearch + 1);
  key('Escape');
  key('Escape');
  assert.deepEqual(sent.at(-1), {action:'hide'});
  get('address').focus();
  assert.equal(key('/').defaultPrevented, false);
  assert.equal(document.activeElement, get('address'));
  console.log('PASS filter shortcut, composition, Enter, no match and local Escape');

  window.render(full);
  assert.equal(get('address').readOnly, true);
  assert.equal(get('address').hasAttribute('aria-keyshortcuts'), false);
  assert.equal(filter.getAttribute('aria-keyshortcuts'), '/ Meta+L');
  get('stage').scrollTop = 300;
  window.focusAddress();
  assert.equal(document.activeElement, filter);
  assert.equal(get('stage').scrollTop, 0);
  window.render({...full, home:false, address:'https://example.org/'});
  assert.equal(get('address').readOnly, false);
  assert.equal(get('address').getAttribute('aria-keyshortcuts'), 'Meta+L');
  assert.equal(filter.getAttribute('aria-keyshortcuts'), '/');
  window.focusAddress();
  assert.equal(document.activeElement, get('address'));
  assert.equal(get('address').value, 'https://example.org/');
  const pads = get('pads').children;
  const beforeMoving = sent.length;
  pads[0].focus();
  key('End');
  assert.equal(document.activeElement, pads.at(-1));
  key('ArrowUp');
  assert.equal(document.activeElement, pads.at(-2));
  key('Home');
  key('ArrowDown');
  assert.equal(document.activeElement, pads[1]);
  assert.equal(sent.length, beforeMoving);
  document.activeElement.click();
  assert.deepEqual(sent.at(-1), {action:'select', id:full.settings.pads[1].id});
  console.log('PASS full library, editable page address and keyboard rail selection');

  window.render(populated);
  window.showSettings('general');
  assert.ok(get('language-select'));
  assert.equal(get('shortcut-form'), null);
  assert.equal(get('site-7-rename'), null);
  get('settings-tab-shortcuts').click();
  get('shortcut-key').value = 'F17';
  get('settings-tab-sites').click();
  const rename = get('site-7-rename');
  const switched = {...populated, settings:{...populated.settings, active:12}};
  window.render(switched);
  assert.equal(get('site-7-rename'), rename);
  rename.focus();
  rename.click();
  get('pad-name').value = 'Working';
  window.showToast('Try again');
  get('overlay').querySelector('.text-button').click();
  assert.equal(document.activeElement.id, 'site-7-rename');
  get('settings-tab-shortcuts').click();
  assert.equal(get('shortcut-key').value, 'F17');
  window.closeOverlay();
  assert.equal(get('overlay').children.length, 0);
  window.showSettings('shortcuts');
  assert.equal(get('shortcut-key').value, 'Space');
  window.closeOverlay();
  get('resize-grip').focus();
  get('resize-grip').dispatchEvent(event('click', {detail:0}));
  assert.equal(document.activeElement.id, 'sidebar-width');
  assert.equal(get('more-settings').open, true);
  key('Escape');
  assert.equal(document.activeElement.id, 'resize-grip');
  window.showSettings('sites');
  get('site-7-remove').focus();
  get('overlay').scrollTop = 310;
  window.render({...populated, undo_title:'Removed',
    settings:{...populated.settings, pads:populated.settings.pads.slice(1)}});
  assert.equal(document.activeElement.id, 'settings-tab-sites');
  assert.equal(get('overlay').scrollTop, 0, '原控制消失時，焦點與復原入口必須回到可見位置');
  window.closeOverlay();
  console.log('PASS lazy settings, draft preservation, focus and release on close');

  const entries = Array.from({length:153}, (_,index) => ({
    title:`Bookmark ${index}`, url:`https://example.org/code-${index}/`, added:index === 60,
  }));
  window.showImport({entries, remaining:2});
  const rows = () => get('import-list').children;
  const box = index => rows().map(row => row.firstChild).find(input => input.value === String(index));
  function select(index, checked = true) {
    const input = box(index);
    assert.ok(input && !input.disabled);
    input.checked = checked;
    input.dispatchEvent(event('change'));
  }
  function search(query) {
    const input = get('import-filter');
    input.value = query;
    input.dispatchEvent(event('input'));
  }
  assert.ok(rows().length > 0 && rows().length < entries.length);
  select(2);
  get('import-more').click();
  assert.equal(box(60).disabled, true);
  assert.equal(document.activeElement, box(61));
  search('CODE-152/');
  assert.equal(rows().length, 1);
  select(152);
  assert.equal(get('import-hidden-count').textContent, ' · 1 hidden');
  search('missing');
  assert.equal(get('import-no-results').hidden, false);
  assert.equal(get('import-hidden-count').textContent, ' · 2 hidden');
  search('');
  assert.equal(box(2).checked, true);
  assert.equal(box(4).disabled, true);
  select(2, false);
  select(9);
  while (!get('import-more').hidden) {
    const before = rows().length;
    get('import-more').click();
    assert.ok(rows().length > before);
  }
  assert.equal(rows().length, entries.length);
  assert.equal(box(152).checked, true);
  assert.equal(get('import-hidden-count').hidden, true);
  get('import-form').dispatchEvent(event('submit'));
  assert.deepEqual(sent.at(-1), {action:'import', indices:[9,152]});
  window.closeOverlay();
  assert.equal(get('import-list'), null);
  console.log('PASS batched bookmark rendering, global search, selection limit, order and disposal');
};
