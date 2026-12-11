// DuoCap · 设置页脚本
// 通过 Tauri 的 invoke 与 Rust 后端通信；页面本身不发起任何网络请求。

const invoke = (cmd, args = {}) => window.__TAURI__.core.invoke(cmd, args);
const $ = (id) => document.getElementById(id);
// 界面文案统一从 i18n.js 取
const t = (key, vars) => window.I18N.t(key, vars);

// 项目主页（左下角 GitHub 图标）
const GITHUB_URL = 'https://github.com/KaltKeep/DuoCap';
// 与 styles.css 中的配色块一一对应
const SKINS = ['violet', 'ocean', 'teal', 'forest', 'amber', 'rose', 'graphite'];

// 运行时状态（设置本身以 Rust 端为准，这里只是用于编辑的副本）
const state = {
  settings: null,
  recording: false,
  saveTimer: null,
  noticeTimer: null,
  hotkeyError: null,
  autoStartIssue: null,
  systemDark: false,
};

/* ---------------- 小工具 ---------------- */

// 虚拟键码 → 显示名称
function keyName(vk) {
  if (vk >= 0x30 && vk <= 0x39) return String.fromCharCode(vk);
  if (vk >= 0x41 && vk <= 0x5A) return String.fromCharCode(vk);
  if (vk >= 0x70 && vk <= 0x87) return 'F' + (vk - 0x6F);
  return 'Key';
}

// 由按键事件生成虚拟键码；不属于“字母 / 数字 / F 键”时返回 null
function vkFromEvent(e) {
  if (/^[a-z]$/i.test(e.key)) return e.key.toUpperCase().charCodeAt(0);
  if (/^[0-9]$/.test(e.key)) return e.key.charCodeAt(0);
  const f = /^F([1-9]|1\d|2[0-4])$/.exec(e.key);
  return f ? 0x70 + Number(f[1]) - 1 : null;
}

function hotkeyText(hk) {
  const parts = [];
  if (hk.ctrl) parts.push('Ctrl');
  if (hk.alt) parts.push('Alt');
  if (hk.shift) parts.push('Shift');
  if (hk.win) parts.push('Win');
  parts.push(keyName(hk.key));
  return parts.join(' + ');
}

// 创建一个按键胶囊
function keycap(text, lit) {
  const el = document.createElement('span');
  el.className = 'keycap' + (lit ? ' keycap--lit' : '');
  el.textContent = text;
  return el;
}

// 录制区域空闲时的提示文字（开始录制、结束录制时都会用到）
function idleTip() {
  return t('hotkey.tip');
}

// 是否为 F1–F24。功能键不会用于输入文字，因此可以不带修饰键单独作为热键
function isFunctionKey(vk) {
  return vk >= 0x70 && vk <= 0x87;
}

/* ---------------- 状态条与提示 ---------------- */

function setSaveState(kind, text) {
  const bar = document.querySelector('.savebar');
  bar.className = 'savebar' + (kind ? ' is-' + kind : '');
  $('saveText').textContent = text;
}

// 页内提示条：只是页面里的一段文字，不是弹窗
function notify(text, bad = false) {
  const box = $('notice');
  box.hidden = false;
  box.textContent = text;
  box.style.color = bad ? 'var(--ac-bad)' : 'var(--ac-ink)';
  clearTimeout(state.noticeTimer);
  state.noticeTimer = setTimeout(() => { box.hidden = true; }, 4000);
}

/* ---------------- 主题与配色 ---------------- */

// 解析实际生效的主题：设置为“跟随系统”时用 Rust 读到的系统深浅色
function effectiveTheme(theme) {
  if (theme === 'light' || theme === 'dark') return theme;
  return state.systemDark ? 'dark' : 'light';
}

// 把主题与配色写到 <html> 上，并同步图标语义与配色选中状态
function applyAppearance(theme, skin) {
  const root = document.documentElement;
  const mode = effectiveTheme(theme);
  const name = SKINS.includes(skin) ? skin : SKINS[0];

  root.dataset.theme = mode;
  root.dataset.skin = name;

  // 缓存一份，供 theme-boot.js 在下次启动的首帧前直接套用
  try {
    localStorage.setItem('duocap.theme', mode);
    localStorage.setItem('duocap.skin', name);
  } catch (_) {
    // 缓存不可用时忽略，只影响启动时的防闪烁
  }

  // 图标表示“点下去会切到哪种模式”：日间显示月亮，夜间显示太阳
  const btn = $('btnTheme');
  const label = t(mode === 'dark' ? 'rail.themeToLight' : 'rail.themeToDark');
  btn.setAttribute('aria-label', label);
  btn.title = label;

  document.querySelectorAll('.skin').forEach((el) => {
    el.classList.toggle('is-active', el.dataset.skin === name);
  });
}

/* ---------------- 表单 <-> 设置 ---------------- */

// 从表单收集当前设置
function collect() {
  const s = { ...state.settings };
  // 注意：字段名必须与 Rust 端 Settings 一致（下划线命名），否则改动不会落盘
  s.auto_start = $('autoStart').checked;
  s.reduce_motion = $('reduceMotion').checked;
  s.format = segValue('format');
  s.jpg_quality = Number($('jpgQuality').value);
  s.capture_range = segValue('range');
  s.file_prefix = $('prefix').value.trim() || 'Screenshot';
  s.naming_template = $('template').value.trim() || '{prefix}_{date}_{time}_{ms}';
  s.success_sound = cardValue('successSound');
  s.success_volume = Number($('successVolume').value);
  s.failure_sound = cardValue('failureSound');
  s.failure_volume = Number($('failureVolume').value);
  return s;
}

function segValue(id) {
  return document.querySelector('#' + id + ' .is-active').dataset.value;
}

function cardValue(id) {
  return document.querySelector('#' + id + ' .is-active').dataset.value;
}

// 把设置写入表单
function fill(s) {
  state.settings = { ...s };
  $('autoStart').checked = s.auto_start;
  $('reduceMotion').checked = s.reduce_motion;
  document.documentElement.classList.toggle('reduce-motion', s.reduce_motion);

  select('format', s.format);
  $('jpgQuality').value = s.jpg_quality;
  $('jpgQualityValue').textContent = s.jpg_quality;
  $('jpgQualityRow').hidden = s.format !== 'jpg';

  select('range', s.capture_range);
  $('prefix').value = s.file_prefix;
  $('template').value = s.naming_template;

  select('successSound', s.success_sound);
  $('successVolume').value = s.success_volume;
  $('successVolumeValue').textContent = s.success_volume + '%';
  select('failureSound', s.failure_sound);
  $('failureVolume').value = s.failure_volume;
  $('failureVolumeValue').textContent = s.failure_volume + '%';

  $('saveDir').textContent = s.save_dir || t('save.defaultFallback');
  $('saveDirLabel').textContent = s.save_dir ? t('save.customDir') : t('save.defaultDir');

  applyAppearance(s.theme, s.skin);
}

// 选中分段按钮 / 音效卡片中的某一项
function select(id, value) {
  document.querySelectorAll('#' + id + ' [data-value]').forEach((el) => {
    el.classList.toggle('is-active', el.dataset.value === value);
  });
}

/* ---------------- 保存 ---------------- */

function scheduleSave() {
  setSaveState('saving', t('state.saving'));
  clearTimeout(state.saveTimer);
  state.saveTimer = setTimeout(save, 180);
}

async function save() {
  try {
    const res = await invoke('update_settings', { settings: collect() });
    applyRuntime(res);
    setSaveState('saved', t('state.saved'));
  } catch (err) {
    setSaveState('failed', t('state.saveFailed', { err }));
    notify(t('state.saveFailed', { err }), true);
  }
}

// 默认目录提示：语言切换后需要重新拼接路径
function renderSaveHint() {
  $('saveHint').textContent = t('save.hint', { dir: state.settings.default_dir || '' });
}

// 热键与其他状态文字（语言切换后也要重新生成）
function renderStatusTexts() {
  const hk = $('hotkeyStatus');
  hk.hidden = !state.hotkeyError;
  hk.textContent = state.hotkeyError ? t('hotkey.unavailable', { err: state.hotkeyError }) : '';

  const as = $('autoStartStatus');
  as.hidden = !state.autoStartIssue;
  if (state.autoStartIssue) as.textContent = t(state.autoStartIssue);
}

// 根据后端返回的运行状态刷新页内提示
function applyRuntime(res) {
  state.settings.default_dir = res.default_dir;
  state.hotkeyError = res.hotkey_error;
  state.systemDark = res.system_dark;
  // 开关打开但系统里没生效时，必须明确提示（注册表缺失或被任务管理器禁用）
  state.autoStartIssue = null;
  if (res.settings.auto_start) {
    if (res.autostart_state === 'disabled_by_user') state.autoStartIssue = 'start.autoStartDisabled';
    else if (res.autostart_state === 'not_registered') state.autoStartIssue = 'start.autoStartMissing';
  }

  $('hotkeyHint').textContent = t('rail.capture', { key: hotkeyText(res.settings.hotkey) });
  renderKeys(res.settings.hotkey, []);
  renderStatusTexts();

  $('saveDir').textContent = res.settings.save_dir || res.default_dir;
  $('saveDirLabel').textContent = res.settings.save_dir ? t('save.customDir') : t('save.defaultDir');
  renderSaveHint();
}

async function refreshRuntime() {
  const res = await invoke('get_state');
  applyRuntime(res);
}

/* ---------------- 热键录制 ---------------- */

// 绘制按键胶囊；live 为录制过程中正按下的修饰键
function renderKeys(hk, live) {
  const box = $('hotkeyKeys');
  box.innerHTML = '';
  const mods = [['ctrl', 'Ctrl'], ['alt', 'Alt'], ['shift', 'Shift'], ['win', 'Win']];
  const parts = [];
  for (const [key, label] of mods) {
    if (hk[key]) parts.push([label, true]);
  }
  parts.push([keyName(hk.key), true]);
  if (state.recording) {
    // 录制中：显示当前实际按下的按键，并高亮
    box.appendChild(keycap('…', false));
    for (const label of live) box.appendChild(keycap(label, true));
    return;
  }
  parts.forEach(([label, lit], i) => {
    if (i > 0) {
      const plus = document.createElement('span');
      plus.className = 'keycap__plus';
      plus.textContent = '+';
      box.appendChild(plus);
    }
    box.appendChild(keycap(label, lit));
  });
}

async function startRecording() {
  if (state.recording) return;
  state.recording = true;
  $('recorder').classList.add('is-recording');
  $('recorderTip').textContent = t('hotkey.tipRecording');
  renderKeys(state.settings.hotkey, []);
  // 暂时注销当前热键，否则按下它会直接触发截图
  await invoke('suspend_hotkey');
}

async function stopRecording() {
  if (!state.recording) return;
  state.recording = false;
  $('recorder').classList.remove('is-recording');
  $('recorderTip').textContent = idleTip();
  await invoke('resume_hotkey');
}

async function onRecordKey(e) {
  if (!state.recording) return;
  e.preventDefault();
  e.stopPropagation();

  const live = [];
  if (e.ctrlKey) live.push('Ctrl');
  if (e.altKey) live.push('Alt');
  if (e.shiftKey) live.push('Shift');
  if (e.metaKey) live.push('Win');
  renderKeys(state.settings.hotkey, live);

  if (e.key === 'Escape') {
    renderKeys(state.settings.hotkey, []);
    await stopRecording();
    return;
  }

  const vk = vkFromEvent(e);
  if (vk === null) return;
  // 没有修饰键时只接受 F1–F24：字母、数字在日常打字中随时会用到，
  // 如果允许它们单独作为全局热键，会拦截所有程序里的正常输入
  if (live.length === 0 && !isFunctionKey(vk)) {
    $('recorderTip').textContent = t('hotkey.tipSolo');
    return;
  }

  const hk = { ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, win: e.metaKey, key: vk };
  state.recording = false;
  $('recorder').classList.remove('is-recording');
  $('recorderTip').textContent = idleTip();
  state.settings.hotkey = hk;
  renderKeys(hk, []);
  // 保存会重新注册热键；完成后再读一次状态，显示是否被占用
  await save();
  await invoke('resume_hotkey');
  setTimeout(refreshRuntime, 250);
}

/* ---------------- 日志 ---------------- */

async function loadLogs() {
  const list = await invoke('get_logs');
  renderLogs(list);
}

function renderLogs(list) {
  const box = $('logList');
  box.innerHTML = '';
  $('logCount').textContent = t('log.count', { n: list.length });
  if (list.length === 0) {
    const empty = document.createElement('p');
    empty.className = 'loglist__empty';
    empty.textContent = t('log.empty');
    box.appendChild(empty);
    return;
  }
  // 最新的排在最上面
  const ordered = [...list].reverse();
  for (const entry of ordered) {
    const row = document.createElement('div');
    row.className = 'log' + (entry.result === 'failure' ? ' log--fail' : '');
    row.style.animationDelay = Math.min(ordered.indexOf(entry) * 12, 240) + 'ms';
    row.innerHTML =
      '<span class="log__mark"></span>' +
      '<span class="log__time"></span>' +
      '<span class="log__body"></span>';
    row.querySelector('.log__time').textContent = entry.time.slice(5, 23);
    const body = row.querySelector('.log__body');
    const target = document.createElement('span');
    target.className = 'log__target';
    target.textContent = entry.result === 'failure' && !entry.target ? '' : entry.target;
    body.appendChild(target);
    if (entry.reason) {
      const reason = document.createElement('span');
      reason.className = 'log__reason';
      reason.textContent = (entry.target ? '　' : '') + entry.reason;
      body.appendChild(reason);
    }
    if (entry.path) {
      const path = document.createElement('span');
      path.className = 'log__path';
      path.textContent = entry.path;
      body.appendChild(path);
    }
    body.title = entry.path || '';
    box.appendChild(row);
  }
}

/* ---------------- 命名预览 ---------------- */

let previewTimer = null;
function schedulePreview() {
  clearTimeout(previewTimer);
  previewTimer = setTimeout(async () => {
    try {
      const name = await invoke('preview_filename', { draft: $('template').value, prefix: $('prefix').value });
      $('namePreview').textContent = name;
    } catch (_) {
      $('namePreview').textContent = '—';
    }
  }, 120);
}

/* ---------------- 音效 ---------------- */

async function listen(kind) {
  const id = kind === 'success' ? cardValue('successSound') : cardValue('failureSound');
  const vol = Number($(kind === 'success' ? 'successVolume' : 'failureVolume').value);
  if (id === 'none') return;
  await invoke('preview_sound', { id, volume: vol });
}

/* ---------------- 事件绑定 ---------------- */

function bind() {
  // 开关
  for (const id of ['autoStart', 'reduceMotion']) {
    $(id).addEventListener('change', () => {
      document.documentElement.classList.toggle('reduce-motion', $('reduceMotion').checked);
      scheduleSave();
    });
  }

  // 热键录制
  $('recorder').addEventListener('click', () => { if (!state.recording) startRecording(); });
  window.addEventListener('keydown', onRecordKey, true);
  window.addEventListener('blur', () => { if (state.recording) stopRecording(); });
  $('btnDetect').addEventListener('click', async () => {
    const out = $('conflictResult');
    out.className = 'detect';
    out.textContent = t('hotkey.detecting');
    try {
      const res = await invoke('detect_conflict', { hotkey: state.settings.hotkey });
      out.textContent = res.text;
      out.className = 'detect ' + (res.ok ? 'is-ok' : 'is-bad');
    } catch (e) {
      out.textContent = String(e);
      out.className = 'detect is-bad';
    }
  });

  // 恢复默认热键
  $('btnResetHotkey').addEventListener('click', async () => {
    state.settings.hotkey = { ctrl: true, alt: true, shift: false, win: false, key: 0x41 };
    renderKeys(state.settings.hotkey, []);
    await save();
    setTimeout(refreshRuntime, 250);
  });

  // 保存位置
  $('btnPickDir').addEventListener('click', async () => {
    const dir = await invoke('pick_folder');
    if (!dir) return;
    state.settings.save_dir = dir;
    await save();
    $('saveDir').textContent = dir;
    $('saveDirLabel').textContent = t('save.customDir');
  });
  $('btnDefaultDir').addEventListener('click', async () => {
    state.settings.save_dir = null;
    await save();
  });
  $('btnOpenDir').addEventListener('click', () => invoke('open_folder', { target: 'save' }).catch((e) => notify(t('error.openFolder', { err: e }), true)));

  // 分段选择
  for (const id of ['format', 'range']) {
    document.querySelectorAll('#' + id + ' button').forEach((btn) => {
      btn.addEventListener('click', () => {
        select(id, btn.dataset.value);
        $('jpgQualityRow').hidden = segValue('format') !== 'jpg';
        scheduleSave();
      });
    });
  }

  // 滑块：拖动时只更新数字，松手后保存
  const bindSlider = (id, label, onCommit) => {
    $(id).addEventListener('input', () => { $(label).textContent = $(id).value; });
    $(id).addEventListener('change', () => {
      scheduleSave();
      if (onCommit) onCommit();
    });
  };
  bindSlider('jpgQuality', 'jpgQualityValue');
  bindSlider('successVolume', 'successVolumeValue', () => listen('success'));
  bindSlider('failureVolume', 'failureVolumeValue', () => listen('failure'));

  // 命名
  $('prefix').addEventListener('input', () => { scheduleSave(); schedulePreview(); });
  $('template').addEventListener('input', () => { scheduleSave(); schedulePreview(); });
  document.querySelectorAll('.chip').forEach((chip) => {
    chip.addEventListener('click', () => {
      const input = $('template');
      const v = chip.dataset.var;
      const at = input.selectionStart ?? input.value.length;
      input.setRangeText(v, at, input.selectionEnd ?? at, 'end');
      input.focus();
      scheduleSave();
      schedulePreview();
    });
  });

  // 音效卡片
  for (const id of ['successSound', 'failureSound']) {
    document.querySelectorAll('#' + id + ' .card').forEach((card) => {
      card.addEventListener('click', () => {
        select(id, card.dataset.value);
        scheduleSave();
        listen(id === 'successSound' ? 'success' : 'failure');
      });
    });
  }
  document.querySelectorAll('[data-listen]').forEach((btn) => {
    btn.addEventListener('click', () => listen(btn.dataset.listen));
  });

  // 日志
  $('btnRefreshLog').addEventListener('click', loadLogs);
  $('btnClearLog').addEventListener('click', async () => {
    await invoke('clear_logs');
    loadLogs();
    $('logStatus').textContent = t('log.cleared');
    setTimeout(() => { $('logStatus').textContent = ''; }, 2000);
  });
  $('btnCopyDiag').addEventListener('click', async () => {
    try {
      const text = await invoke('copy_diagnostics');
      $('logStatus').className = 'detect is-ok';
      $('logStatus').textContent = t('log.copied', { n: text.split('\n').length });
    } catch (e) {
      $('logStatus').className = 'detect is-bad';
      $('logStatus').textContent = t('log.copyFailed', { err: e });
    }
  });

  // 语言切换：先刷新页面文字，再把选择写回配置（Rust 端同步重建托盘菜单）
  document.querySelectorAll('#lang button').forEach((btn) => {
    btn.addEventListener('click', () => switchLanguage(btn.dataset.lang));
  });

  // 日间 / 夜间切换：点一次就固定为用户的选择，不再跟随系统
  $('btnTheme').addEventListener('click', () => {
    const next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
    state.settings.theme = next;
    applyAppearance(next, state.settings.skin);
    scheduleSave();
  });

  // 配色切换
  document.querySelectorAll('.skin').forEach((el) => {
    el.addEventListener('click', () => {
      state.settings.skin = el.dataset.skin;
      applyAppearance(state.settings.theme, el.dataset.skin);
      scheduleSave();
    });
  });

  // 系统深浅色变化时，只有仍处于“跟随系统”才跟着变
  const scheme = window.matchMedia('(prefers-color-scheme: dark)');
  scheme.addEventListener('change', (e) => {
    state.systemDark = e.matches;
    if (state.settings && state.settings.theme === 'system') {
      applyAppearance('system', state.settings.skin);
    }
  });

  // GitHub 项目主页
  $('btnGithub').addEventListener('click', () => {
    invoke('open_url', { url: GITHUB_URL }).catch((e) => notify(t('error.openUrl', { err: e }), true));
  });
}

async function switchLanguage(lang) {
  if (!state.settings || lang === state.settings.language) return;
  state.settings.language = lang;
  window.I18N.lang = lang;
  window.I18N.apply();
  $('hotkeyHint').textContent = t('rail.capture', { key: hotkeyText(state.settings.hotkey) });
  renderStatusTexts();
  renderSaveHint();
  $('saveDirLabel').textContent = state.settings.save_dir ? t('save.customDir') : t('save.defaultDir');
  // 日夜按钮的无障碍文字也要跟着换语言
  applyAppearance(state.settings.theme, state.settings.skin);
  loadLogs();
  await save();
}

/* ---------------- 启动 ---------------- */

async function init() {
  const res = await invoke('get_state');
  // 系统的深浅色在刷新文字之前确定，fill() 里会据此决定“跟随系统”时的实际主题
  state.systemDark = res.system_dark;
  // 先确定语言并刷新静态文字，避免界面短暂停留在另一种语言
  window.I18N.lang = res.settings.language;
  window.I18N.apply();
  $('version').textContent = 'v' + res.version;
  fill(res.settings);
  applyRuntime(res);
  bind();
  renderKeys(res.settings.hotkey, []);
  schedulePreview();
  loadLogs();
  setSaveState('saved', t('state.loaded'));
}

init();
