'use strict';
// 選字與完整網址不會由控制頁傳回。確認只帶主程序核發的一次性編號。
let lookupToken = null;
function cancelLookup() {
  if (lookupToken !== null) send('cancel_lookup',{token:lookupToken});
  lookupToken = null;
}

window.invalidLookup = () => {
  cancelLookup();
  const element = overlay(t('無法查詢選字'), 'lookup');
  element.append(text('p', t('選字需為單行文字，最多 1800 位元組，不可含控制字元'), 'hint'),
    button(t('關閉'),dismiss));
};
window.previewLookup = ({token,service,names,host,text:selection}, previous = null) => {
  if (previous !== null && previous !== lookupToken) {
    send('cancel_lookup',{token});
    return;
  }
  const element = overlay(t('查詢選取的文字'), 'lookup');
  lookupToken = token;
  const preview = text('p', selection,'selection-preview');
  preview.id = 'lookup-preview';
  preview.dir = 'auto';
  const label = text('label',t('查詢服務'),'field');
  label.htmlFor = 'lookup-service';
  const select = document.createElement('select');
  select.id = 'lookup-service';
  names.forEach((name,index) => {
    const description = [t('網頁搜尋'),t('翻譯為繁體中文'),t('查閱技術文件')][index];
    const option = text('option',description ? description + ' · ' + name : name);
    option.value = String(index);
    select.append(option);
  });
  select.value = String(service);
  const target = text('strong',host,'lookup-host');
  target.id = 'lookup-host';
  target.dir = 'ltr';
  const hint = text('p',t('確認後才會將上方文字送往此網站，並開啟臨時分頁。'),'hint');
  const actions = text('div','','form-actions');
  const confirm = button(t('確認並開啟'),() => {
    if (lookupToken !== token || confirm.disabled) return;
    select.disabled = confirm.disabled = true;
    send('lookup',{token,service});
  },'primary');
  confirm.id = 'lookup-confirm';
  if ((snapshot?.temporary || []).length >= 5) {
    confirm.disabled = true;
    hint.textContent = t('已有 5 個臨時分頁，請先關閉或保留一個');
  }
  select.onchange = () => {
    if (lookupToken !== token || select.disabled) return;
    const choice = Number(select.value);
    select.value = String(service);
    select.disabled = confirm.disabled = true;
    send('choose_service',{token,service:choice});
  };
  const cancel = button(t('取消'),dismiss);
  cancel.id = 'lookup-cancel';
  actions.append(cancel,confirm);
  element.append(preview,label,select,target,hint,actions);
  select.focus();
};

function manageServices() {
  const element = overlay(t('選字查詢服務'),'services');
  element.append(text('p',t('在其他 App 選取文字，從「服務」選擇「使用 Open Slide Pad 查詢」。可在系統鍵盤設定指定快捷鍵。'),'hint'));
  const existing = snapshot.settings.lookup_services || [];
  const list = text('div','','preferences-list');
  for (const service of existing) {
    const remove = button(t('移除'), () => send('remove_service',{service}),'mini-button danger');
    remove.id = 'remove-service-' + list.children.length;
    remove.setAttribute('aria-label',t('移除 {name}',{name:service.name}));
    list.append(row(service.name, new URL(service.template).origin,remove));
  }
  element.append(list);
  if (existing.length < 8) {
    const form = document.createElement('form');
    form.id = 'service-form';
    const name = inputField('service-name',t('服務名稱'));
    const template = inputField('service-template',t('查詢網址樣板'));
    name.input.maxLength = 96;
    template.input.maxLength = 1024;
    template.input.placeholder = 'https://example.org/search?q={query}';
    template.input.spellcheck = false;
    form.append(name.fieldLabel,name.input,template.fieldLabel,template.input,
      text('p',t('請使用 HTTPS 網址，並將 {query} 填入單一查詢參數'),'hint'),
      formFeedback(template.input), submitRow(t('新增查詢服務')));
    form.onsubmit = event => {
      event.preventDefault();
      send('add_service',{service:{name:name.input.value.trim(),template:template.input.value.trim()}});
    };
    element.append(form);
  } else element.append(text('p',t('最多新增 8 個查詢服務'),'hint'));
  element.append(button(t('← 返回設定'),() => window.showSettings('general'),'text-button'));
}
