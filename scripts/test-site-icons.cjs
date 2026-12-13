// 測試原生圖示通知到達時，控制面板的按鈕身分、鍵盤焦點與來源隔離。
const assert = require('node:assert/strict');
module.exports = ({window, document, event, sent, populated}) => {
  const get = id => document.getElementById(id);
  const origin = 'https://docs.example.net';
  const saved = {id:12, title:'Docs', url:origin+'/work?q=a'};
  const state = {...populated, home:false, current_id:12, sleeping:[13],
    settings:{...populated.settings,active:12,pads:[saved,{id:14,title:'Other',url:'https://other.example.org/'}]},
    temporary:[{id:13,title:'Report',url:origin+'/report'}]};
  window.closeOverlay();
  window.render(state);
  const pad = get('pad-12');
  const other = get('pad-14');
  const mark = get('site-12').querySelector('.site-monogram');
  const temp = get('pad-13');
  pad.focus();
  const initial = sent.length;
  const label = pad.getAttribute('aria-label');
  assert.equal(pad.textContent,'DO');
  assert.equal(typeof window.setSiteIcon,'function','原生端須能在不重建按鈕的情況下更新圖示');
  const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=';
  for (const bad of ['https://other.test/image.png', 'data:image/svg+xml;base64,AAAA', png+'"<img>', png.repeat(600), null]) {
    window.setSiteIcon(origin,bad);
  }
  window.setSiteIcon(origin+'/wrong',png);
  assert.equal(pad.querySelector('img'),null);
  window.setSiteIcon(origin,png);
  for (const node of [pad,mark,temp]) {
    const img = node.querySelector('img');
    assert.equal(img.src,'data:image/png;base64,'+png);
    assert.equal(img.alt,'');
    assert.equal(img.draggable,false);
    assert.equal(img.hidden,true);
    assert.ok(node.textContent,'圖片解碼前保留縮寫');
    img.dispatchEvent(event('load',{bubbles:false}));
    assert.equal(img.hidden,false);
    assert.equal(node.textContent,'');
  }
  assert.equal(get('pad-12'),pad);
  assert.equal(document.activeElement,pad);
  assert.equal(pad.getAttribute('aria-label'),label);
  assert.equal(pad.getAttribute('aria-pressed'),'true');
  assert.equal(pad.getAttribute('aria-keyshortcuts'),'Meta+1');
  assert.equal(temp.classList.contains('sleeping'),true);
  assert.equal(other.querySelector('img'),null);
  assert.equal(sent.length,initial);
  pad.dispatchEvent(event('contextmenu'));
  assert.deepEqual(sent.at(-1),{action:'pad_menu',id:12});
  const next = {...state,temporary:[],settings:{...state.settings,pads:[{...saved,title:'Rename'}]}};
  window.render(next);
  const renamed = get('pad-12');
  const failed = renamed.querySelector('img');
  failed.dispatchEvent(event('error',{bubbles:false}));
  assert.equal(renamed.textContent,'RE');
  assert.equal(renamed.querySelector('img'),null);
  assert.equal(renamed.classList.contains('has-icon'),false);
  const changed = {...next,settings:{...next.settings,pads:[{...saved,url:'https://new.example.net/'}]}};
  window.render(changed);
  window.setSiteIcon(origin,png);
  failed.dispatchEvent(event('load',{bubbles:false}));
  assert.equal(get('pad-12').querySelector('img'),null,'換站後不可誤貼之前的圖示');
  window.render(next);
  assert.equal(get('pad-12').querySelector('img'),null,'移除後遲到的圖示不可進入快取');
  window.render(populated);
  console.log('PASS site icons, fallback, focus, home, sleeping and temporary tabs, stale origin');
};
