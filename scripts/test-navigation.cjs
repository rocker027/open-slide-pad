// 驗證側欄排序、名稱提示、快速切換排序、網址顯示與首次載入畫面。
const assert = require('node:assert/strict');
module.exports = ({window, document, event, sent, populated, full, runTimers}) => {
  const get = id => document.getElementById(id);
  const sites = [
    {id:1, title:'Digits of History', url:'https://digits.example/'},
    {id:2, title:'GitHub', url:'https://github.com/'},
    {id:3, title:'Hacker News', url:'https://news.ycombinator.com/'},
    {id:4, title:'Mail - Apple Support', url:'https://www.mail.example/inbox?q=a'},
  ];
  const state = {...populated, home:false, current_id:4, previous:3, temporary:[], sleeping:[2], opened:[4],
    title:'Inbox', address:'https://www.mail.example/inbox?q=a', settings:{...populated.settings, active:4, pads:sites}};
  const options = () => get('switch-options').children.map(row => row.id);
  const type = value => {
    get('switch-query').value = value;
    get('switch-query').dispatchEvent(event('input'));
  };
  const press = (key, fields = {}) => document.activeElement.dispatchEvent(event('keydown', {key, ...fields}));

  window.closeOverlay();
  window.render(state);
  window.showSwitcher();
  assert.deepEqual(options(), ['switch-option-3','switch-option-1','switch-option-2','switch-option-4']);
  assert.equal(get('switch-option-3').getAttribute('aria-selected'), 'true');
  assert.equal(get('switch-option-3').querySelector('.site-monogram').textContent, 'HA');
  for (const [query, first] of [['gh',2],['hn',3],['his',1],['news.y',3],['github.c',2],['ma',4]]) {
    type(query);
    assert.equal(options()[0], `switch-option-${first}`, query);
    assert.equal(get('switch-empty').hidden, true);
  }
  for (const loose of ['maps', 'gb', 'hrn']) {
    type(loose);
    assert.deepEqual(options(), ['switch-open'], loose);
  }
  for (const [query, disabled] of [['foo:bar',true], ['ftp://a.example/',true], ['http://a.example:99999',true],
    ['https://user:pw@a.example/',true], ['user@a.example',true], ['a.example:99999',true], ['localhost:99999',true], ['word:123',true],
    ['localhost:3000',false], ['plain words',false], ['a.example/?q=x:1',false],
    ['zz.example:8080/x',false], ['site:zz.example word',false], ['https://zz.example/',false]]) {
    type(query);
    assert.equal(get('switch-open').disabled, disabled, query);
  }
  type('zq');
  assert.equal(get('switch-empty').hidden, false);
  assert.deepEqual(options(), ['switch-open']);
  const seen = sent.length;
  press('Enter', {repeat:true});
  press('Enter', {isComposing:true});
  assert.equal(sent.length, seen);
  press('Enter');
  assert.deepEqual(sent.slice(seen), [{action:'home'},{action:'navigate',address:'zq'}]);
  window.closeOverlay();
  const temporary = Array.from({length:5}, (_, index) => ({id:900 + index, title:`Tab ${index}`, url:'https://tab.example/'}));
  window.render({...state, temporary});
  window.showSwitcher();
  type('zq');
  assert.equal(get('switch-open').disabled, true);
  const limited = sent.length;
  press('Enter');
  assert.equal(sent.length, limited);
  window.closeOverlay();
  console.log('PASS quick switch ranking, previous tab first, icons and open-or-search fallback');

  document.activeElement.blur();
  window.render({...state, home:true});
  window.render(state);
  const field = get('address');
  assert.equal(field.value, 'mail.example/inbox?q=a');
  field.focus();
  assert.equal(field.value, state.address);
  assert.equal(field.selectionEnd, state.address.length);
  window.render({...state, loading:true, progress:0.5});
  assert.equal(field.value, state.address);
  const redirected = 'https://www.mail.example/redirected/inbox';
  window.render({...state, address:redirected});
  assert.equal(field.value, redirected);
  assert.equal(field.selectionEnd, redirected.length);
  window.render(state);
  field.blur();
  assert.equal(field.value, 'mail.example/inbox?q=a');
  for (const [address, label] of [['http://www.plain.example/','http://www.plain.example/'],
    ['https://example.org/','example.org'], ['https://example.org/?a=/','example.org/?a=/']]) {
    window.render({...state, address});
    assert.equal(field.value, label);
  }
  window.render(state);
  field.focus();
  field.value = 'draft';
  window.render({...state, loading:true});
  assert.equal(field.value, 'draft');
  window.render({...state, current_id:2, address:'https://github.com/', settings:{...state.settings, active:2}});
  assert.equal(field.value, 'https://github.com/');
  field.blur();
  assert.equal(field.value, 'github.com');
  console.log('PASS address shows a short form, restores the full URL and protects drafts');

  window.render(state);
  const pad = id => get(`pad-${id}`);
  pad(2).dispatchEvent(event('mouseenter', {bubbles:false}));
  assert.equal(get('rail-hint').textContent, 'GitHub · github.com · Sleeping · ⌘2');
  assert.equal(get('status-text').hidden, true);
  pad(2).dispatchEvent(event('mouseleave', {bubbles:false}));
  assert.equal(get('rail-hint').hidden, true);
  assert.equal(get('status-text').hidden, false);
  pad(1).focus();
  press('ArrowUp', {altKey:true});
  const moves = sent.length;
  press('ArrowUp', {altKey:true, shiftKey:true});
  assert.equal(sent.length, moves);
  press('ArrowDown', {altKey:true});
  assert.deepEqual(sent.at(-1), {action:'move', id:1, position:1});
  window.render({...state, settings:{...state.settings, pads:[sites[1], sites[0], sites[2], sites[3]]}});
  assert.equal(document.activeElement, pad(1));
  window.render(state);
  sites.forEach(({id}, index) => { pad(id).offsetTop = index * 36; });
  get('pads').getBoundingClientRect = () => ({top:0, bottom:400});
  const pointer = (kind, clientY, fields = {}) => pad(1).dispatchEvent(event(`pointer${kind}`, {button:0, buttons:1, pointerId:1, clientY, ...fields}));
  let captured = false;
  pad(1).setPointerCapture = () => { captured = true; };
  pad(1).hasPointerCapture = () => captured;
  pad(1).releasePointerCapture = () => { captured = false; };
  pointer('down', 100);
  pointer('move', 103);
  pointer('up', 103);
  pad(1).click();
  assert.deepEqual(sent.at(-1), {action:'select', id:1});
  pointer('down', 100);
  pointer('move', 175);
  assert.equal(pad(2).style.transform, 'translateY(-36px)');
  assert.equal(pad(4).style.transform, '');
  pointer('up', 175);
  assert.deepEqual(sent.at(-1), {action:'move', id:1, position:2});
  const dropped = sent.length;
  pad(1).click();
  assert.equal(sent.length, dropped);
  runTimers(0);
  runTimers(400);
  assert.equal(pad(2).style.transform, '');
  pointer('down', 100);
  pointer('move', 175);
  press('Escape');
  pointer('up', 175);
  pad(1).click();
  assert.equal(sent.length, dropped);
  runTimers(0);
  captured = false;
  pointer('down', 100, {ctrlKey:true});
  assert.equal(captured, false);
  pointer('down', 100);
  pad(1).dispatchEvent(event('contextmenu'));
  assert.equal(captured, false);
  const opened = sent.length;
  pointer('down', 100);
  pointer('move', 175, {buttons:0});
  pointer('up', 175);
  assert.equal(captured, false);
  assert.equal(sent.length, opened);
  pad(1).click();
  assert.deepEqual(sent.at(-1), {action:'select', id:1});
  assert.equal(get('pads').classList.contains('reordering'), false);
  pointer('down', 100);
  pointer('move', 175);
  press('Escape');
  window.render({...state, settings:{...state.settings, pads:[sites[1], sites[0], sites[2], sites[3]]}});
  window.render(state);
  const rebuilt = sent.length;
  pad(1).click();
  assert.deepEqual(sent.slice(rebuilt), [{action:'select', id:1}]);
  console.log('PASS rail hint, keyboard reorder, drag reorder, click separation and Escape');

  window.render({...state, painted:false, loading:true});
  assert.equal(get('page-pending').hidden, false);
  assert.equal(get('pending-title').textContent, 'Mail - Apple Support');
  assert.equal(get('pending-domain').textContent, 'mail.example');
  assert.equal(get('pending-reload').hidden, true);
  window.render({...state, painted:false});
  assert.equal(get('pending-reload').hidden, false);
  get('pending-reload').click();
  assert.deepEqual(sent.at(-1), {action:'reload'});
  for (const change of [{painted:true}, {painted:false, failure:'unreachable'}, {painted:false, home:true}]) {
    window.render({...state, ...change});
    assert.equal(get('page-pending').hidden, true);
  }
  window.showToast('Copied', true);
  assert.equal(get('toast').getAttribute('role'), 'status');
  runTimers(2200);
  assert.equal(get('toast').hidden, true);
  window.showToast('Broken');
  assert.equal(get('toast').getAttribute('role'), 'alert');
  runTimers(2200);
  assert.equal(get('toast').hidden, false);
  runTimers(8000);
  assert.equal(get('toast').hidden, true);
  window.render(populated);
  console.log('PASS first-load screen, stopped recovery and notice versus error timing');
};
