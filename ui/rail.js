'use strict';
const DRAG_THRESHOLD = 5;
const DRAG_SCROLL_EDGE = 24;
const DRAG_SETTLE_MS = 400;
let padDrag = null;
let droppedPad = null;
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
function showRailHint(id) {
  const label = id === null ? '' : railHintLabel(snapshot, id);
  $('rail-hint').textContent = label;
  $('rail-hint').hidden = !label;
  $('status-text').hidden = Boolean(label);
}
function railHintLabel(state, id) {
  const tabs = allTabs(state);
  const index = tabs.findIndex(tab => tab.id === id);
  if (index < 0) return '';
  const parts = [tabs[index].title, siteDomain(tabs[index].url)];
  if (state.sleeping?.includes(id)) parts.push(t('已休眠'));
  if (index < Math.min(state.settings.pads.length, 9)) parts.push(`⌘${index + 1}`);
  return [...new Set(parts)].join(' · ');
}
function createPad(state, pad, index) {
  const temporary = index >= state.settings.pads.length;
  const element = button(padInitial(pad), () => {
    if (droppedPad !== pad.id) send('select', {id:pad.id});
  }, 'pad');
  element.id = `pad-${pad.id}`;
  element.dataset.tone = String(pad.id % 6);
  showSiteIcon(element, pad);
  element.classList.toggle('temporary', temporary);
  if (!temporary && index < 9) element.setAttribute('aria-keyshortcuts', `Meta+${index + 1}`);
  const openMenu = event => {
    event.preventDefault();
    releasePadDrag();
    send('pad_menu', {id:pad.id});
  };
  element.oncontextmenu = openMenu;
  element.onkeydown = event => {
    if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) openMenu(event);
  };
  element.onmouseenter = element.onfocus = () => showRailHint(pad.id);
  element.onmouseleave = element.onblur = () => showRailHint(null);
  if (!temporary) bindPadDrag(element, pad.id);
  return element;
}
function temporaryCaption(count) {
  const label = text('span', '↗ ' + count, 'temporary-caption');
  label.id = 'rail-temporary-count';
  label.setAttribute('aria-hidden','true');
  return label;
}
function labelPad(state, element, pad, index) {
  const temporary = index >= state.settings.pads.length;
  const sleeping = Boolean(state.sleeping?.includes(pad.id));
  element.classList.toggle('sleeping', sleeping);
  const name = (temporary ? t('臨時瀏覽') + ' (' + state.temporary.length + ') · ' : '') + pad.title + (sleeping ? ` · ${t('已休眠')}` : '');
  element.title = name + (!temporary && index < 9 ? ` · ⌘${index + 1}` : '');
  element.setAttribute('aria-label', name);
}
function rebuildPads(state) {
  const rail = $('pads');
  const focused = rail.contains(document.activeElement) ? document.activeElement.id : null;
  padDrag = null;
  droppedPad = null;
  showRailHint(null);
  rail.classList.remove('reordering');
  const nodes = allTabs(state).map((pad, index) => createPad(state, pad, index));
  if (state.temporary?.length) nodes.splice(state.settings.pads.length, 0, temporaryCaption(state.temporary.length));
  rail.replaceChildren(...nodes);
  if (focused) $(focused)?.focus({preventScroll:true});
}
function renderPads(state, previous, rebuild, translate) {
  if (rebuild) rebuildPads(state);
  allTabs(state).forEach((pad, index) => {
    const element = $(`pad-${pad.id}`);
    const selected = !state.home && currentId(state) === pad.id;
    if (rebuild || selected !== (!previous.home && currentId(previous) === pad.id)) {
      element.classList.toggle('active', selected);
      element.setAttribute('aria-pressed', String(selected));
    }
    const slept = Boolean(previous?.sleeping?.includes(pad.id));
    if (rebuild || translate || slept !== Boolean(state.sleeping?.includes(pad.id))) labelPad(state, element, pad, index);
  });
}
function bindPadDrag(element, id) {
  element.onpointerdown = event => {
    droppedPad = null;
    const rows = snapshot.settings.pads.map(pad => $(`pad-${pad.id}`));
    if (event.button !== 0 || event.ctrlKey || rows.length < 2) return;
    const from = rows.indexOf(element);
    padDrag = {id, element, rows, from, to:from, pointer:event.pointerId, start:event.clientY, scrolled:$('pads').scrollTop, moving:false};
    element.setPointerCapture(event.pointerId);
  };
  element.onpointermove = trackPadDrag;
  element.onpointerup = dropPad;
  element.onpointercancel = releasePadDrag;
}
function trackPadDrag(event) {
  if (!padDrag) return;
  if (event.buttons === 0) {
    releasePadDrag();
    return;
  }
  if (!padDrag.moving && Math.abs(event.clientY - padDrag.start) < DRAG_THRESHOLD) return;
  const rail = $('pads');
  if (!padDrag.moving) {
    padDrag.moving = true;
    padDrag.element.classList.add('dragging');
    rail.classList.add('reordering');
  }
  const edges = rail.getBoundingClientRect();
  if (event.clientY < edges.top + DRAG_SCROLL_EDGE) rail.scrollTop -= 8;
  else if (event.clientY > edges.bottom - DRAG_SCROLL_EDGE) rail.scrollTop += 8;
  placePads(event.clientY - padDrag.start + rail.scrollTop - padDrag.scrolled);
}
function placePads(offset) {
  const {rows, from} = padDrag;
  const step = rows[1].offsetTop - rows[0].offsetTop;
  const bounded = Math.max(-from * step, Math.min((rows.length - 1 - from) * step, offset));
  const to = from + Math.round(bounded / step);
  padDrag.to = to;
  rows.forEach((row, index) => {
    const shift = index === from ? bounded
      : index > from && index <= to ? -step
      : index < from && index >= to ? step : 0;
    row.style.transform = shift ? `translateY(${shift}px)` : '';
  });
}
function releasePads(rows) {
  rows.forEach(row => {
    row.style.transform = '';
    row.classList.remove('dragging');
  });
  $('pads').classList.remove('reordering');
}
function cancelPadDrag() {
  const drag = padDrag;
  padDrag = null;
  if (!drag?.moving) return false;
  droppedPad = drag.id;
  releasePads(drag.rows);
  return true;
}
function releasePadDrag() {
  const drag = padDrag;
  cancelPadDrag();
  droppedPad = null;
  if (drag?.element.hasPointerCapture(drag.pointer)) drag.element.releasePointerCapture(drag.pointer);
}
function dropPad() {
  const drag = padDrag;
  padDrag = null;
  setTimeout(() => { droppedPad = null; }, 0);
  if (!drag?.moving) return;
  droppedPad = drag.id;
  if (drag.to === drag.from) {
    releasePads(drag.rows);
    return;
  }
  send('move', {id:drag.id, position:drag.to});
  setTimeout(() => releasePads(drag.rows), DRAG_SETTLE_MS);
}
function reorderPadByKey(event) {
  if (!event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
  if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
  const pads = snapshot.settings.pads;
  const from = pads.findIndex(pad => event.target.id === `pad-${pad.id}`);
  if (from < 0) return;
  event.preventDefault();
  const position = from + (event.key === 'ArrowDown' ? 1 : -1);
  if (position >= 0 && position < pads.length) send('move', {id:pads[from].id, position});
}
