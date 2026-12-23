'use strict';
let pageAddress = '';
let isEditingAddress = false;
function shortAddress(address) {
  return address.replace(/^https:\/\/(www\.)?/, '').replace(/^([^/?#]+)\/$/, '$1');
}
function revealAddress() {
  const field = $('address');
  isEditingAddress = true;
  if (field.value === shortAddress(pageAddress)) field.value = pageAddress;
  field.select();
}
function settleAddress() {
  const field = $('address');
  isEditingAddress = false;
  if (field.value === pageAddress) field.value = shortAddress(pageAddress);
}
function renderAddress(state, previous) {
  const field = $('address');
  const address = state.home ? '' : (state.address || '');
  const switched = previous?.home !== state.home || currentId(previous) !== currentId(state);
  const drafted = document.activeElement === field && field.value !== pageAddress && field.value !== shortAddress(pageAddress);
  if (!switched && (isEditingAddress || drafted)) {
    if (field.value === pageAddress && address !== pageAddress) {
      field.value = address;
      field.select();
    }
    pageAddress = address;
    return;
  }
  pageAddress = address;
  const label = isEditingAddress ? address : shortAddress(address);
  if (field.value !== label) field.value = label;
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
function renderPending(state) {
  const pad = allTabs(state).find(tab => tab.id === currentId(state));
  const pending = Boolean(pad) && !state.home && !state.failure && state.painted === false;
  $('page-pending').hidden = !pending;
  const mark = $('pending-mark');
  if (!pending) {
    delete mark.dataset.site;
    return;
  }
  if (mark.dataset.site !== String(pad.id)) {
    mark.className = 'site-monogram';
    mark.textContent = padInitial(pad);
    mark.dataset.tone = String(pad.id % 6);
    mark.dataset.site = String(pad.id);
    showSiteIcon(mark, pad);
  }
  $('pending-title').textContent = pad.title;
  $('pending-domain').textContent = siteDomain(state.address || pad.url);
  const status = state.loading ? t('正在載入…') : t('已停止載入');
  if ($('pending-status').textContent !== status) $('pending-status').textContent = status;
  $('pending-reload').hidden = Boolean(state.loading);
}
