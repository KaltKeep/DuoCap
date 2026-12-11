// DuoCap · 界面文案（中文 / 英文）
// 页面元素用 data-i18n / data-i18n-html / data-i18n-aria 标注键名，
// 切换语言时调用 I18N.apply() 统一刷新；脚本里用 I18N.t(key, vars) 取文字。

(function () {
  const dict = {
    zh: {
      'app.title': 'DuoCap · 设置',
      'rail.langLabel': '界面语言',
      'rail.kicker': '离线截图工具',
      'rail.sub': '按下热键，画面落盘。<br />没有弹窗，只有一声轻响。',
      'rail.navLabel': '设置分区',
      'rail.capture': '{key} 截图',
      'rail.theme': '切换日间 / 夜间',
      'rail.themeToDark': '切换到夜间模式',
      'rail.themeToLight': '切换到日间模式',
      'rail.skin': '配色',
      'rail.skinLabel': '配色方案',
      'rail.github': '在 GitHub 上查看项目',
      'skin.violet': '紫罗兰',
      'skin.ocean': '海蓝',
      'skin.teal': '青碧',
      'skin.forest': '森绿',
      'skin.amber': '琥珀',
      'skin.rose': '玫瑰',
      'skin.graphite': '石墨',
      'nav.start': '启动',
      'nav.hotkey': '热键',
      'nav.save': '保存',
      'nav.sound': '提示音',
      'nav.log': '日志',
      'state.loaded': '已加载',
      'state.saving': '保存中…',
      'state.saved': '已保存',
      'state.saveFailed': '保存失败：{err}',

      'start.title': '启动',
      'start.autoStart': '开机自启',
      'start.autoStartDesc': '登录后自动在托盘运行，不显示任何窗口。',
      'start.autoStartDisabled':
        '启动项已在任务管理器中被禁用，托盘图标显示红点。请在任务管理器的“启动”页重新启用。',
      'start.autoStartMissing':
        '启动项没有生效：系统中找不到自启记录。请关闭后再打开一次开机自启。',
      'start.reduceMotion': '减少动画',
      'start.reduceMotionDesc': '关闭界面过渡与托盘闪光，仅保留必要的状态变化。',

      'hotkey.title': '截图热键',
      'hotkey.recorderLabel': '录制截图热键',
      'hotkey.tip': '点击后按下新的组合键（F1–F24 可单独使用）',
      'hotkey.tipRecording': '请按下新的组合键（Esc 取消）',
      'hotkey.tipSolo': '单独使用只支持 F1–F24，其他按键需要搭配 Ctrl / Alt / Shift / Win',
      'hotkey.detect': '检测冲突',
      'hotkey.detecting': '检测中…',
      'hotkey.reset': '恢复默认',
      'hotkey.unavailable': '热键当前不可用：{err}。请更换组合键。',

      'save.title': '保存',
      'save.location': '保存位置',
      'save.customDir': '自定义目录',
      'save.defaultDir': '默认目录',
      'save.defaultFallback': '（系统默认目录）',
      'save.pick': '选择文件夹',
      'save.useDefault': '使用默认目录',
      'save.open': '打开文件夹',
      'save.hint': '目录失效（被删除、U 盘拔出）时自动回退到默认目录 {dir}，并记入日志。',
      'save.format': '文件格式',
      'save.jpgQuality': 'JPG 质量',
      'save.range': '截图范围',
      'save.rangeAll': '所有屏幕拼接',
      'save.rangeCursor': '鼠标所在屏幕',
      'save.rangePrimary': '主屏',
      'save.naming': '文件命名',
      'save.prefix': '前缀',
      'save.template': '命名规则',
      'save.chipPrefix': '自定义前缀',
      'save.chipDate': '日期',
      'save.chipTime': '时间',
      'save.chipMs': '毫秒',
      'save.chipScreen': '屏幕编号',
      'save.preview': '预览',

      'sound.title': '提示音',
      'sound.lead': '所有反馈都只用声音表达，不会弹出任何窗口。',
      'sound.success': '截图成功',
      'sound.failure': '截图失败',
      'sound.listen': '试听',
      'sound.volume': '音量',
      'sound.crisp': '清脆',
      'sound.soft': '柔和',
      'sound.shutter': '相机快门',
      'sound.none': '无',
      'sound.low': '低沉',
      'sound.double': '警示双音',

      'log.title': '日志',
      'log.count': '{n} 条',
      'log.hint': '最多保留 1000 条或 30 天，到期自动清理。',
      'log.empty': '暂无日志',
      'log.copyDiag': '复制诊断信息',
      'log.refresh': '刷新',
      'log.clear': '清空日志',
      'log.copied': '诊断信息已复制到剪贴板（{n} 行）',
      'log.cleared': '日志已清空',
      'log.copyFailed': '复制失败：{err}',

      'error.openFolder': '无法打开文件夹：{err}',
      'error.openUrl': '无法打开链接：{err}',
    },
    en: {
      'app.title': 'DuoCap · Settings',
      'rail.langLabel': 'Interface language',
      'rail.kicker': 'Offline screenshot',
      'rail.sub': 'Press a hotkey, the frame lands on disk.<br />No popups, just a soft click.',
      'rail.navLabel': 'Settings sections',
      'rail.capture': '{key} to capture',
      'rail.theme': 'Switch day / night',
      'rail.themeToDark': 'Switch to dark mode',
      'rail.themeToLight': 'Switch to light mode',
      'rail.skin': 'Palette',
      'rail.skinLabel': 'Color palette',
      'rail.github': 'View the project on GitHub',
      'skin.violet': 'Violet',
      'skin.ocean': 'Ocean',
      'skin.teal': 'Teal',
      'skin.forest': 'Forest',
      'skin.amber': 'Amber',
      'skin.rose': 'Rose',
      'skin.graphite': 'Graphite',
      'nav.start': 'Startup',
      'nav.hotkey': 'Hotkey',
      'nav.save': 'Saving',
      'nav.sound': 'Sound',
      'nav.log': 'Log',
      'state.loaded': 'Loaded',
      'state.saving': 'Saving…',
      'state.saved': 'Saved',
      'state.saveFailed': 'Save failed: {err}',

      'start.title': 'Startup',
      'start.autoStart': 'Launch at login',
      'start.autoStartDesc': 'Starts in the tray after sign-in, without showing any window.',
      'start.autoStartDisabled':
        'The startup entry is disabled in Task Manager, so the tray icon shows a red dot. Re-enable it on the Startup tab of Task Manager.',
      'start.autoStartMissing':
        'The startup entry is not active: no record was found in the system. Turn launch at login off and on again.',
      'start.reduceMotion': 'Reduce motion',
      'start.reduceMotionDesc': 'Turns off interface transitions and the tray flash, keeping only essential state changes.',

      'hotkey.title': 'Screenshot hotkey',
      'hotkey.recorderLabel': 'Record screenshot hotkey',
      'hotkey.tip': 'Click, then press a new combination (F1–F24 can be used alone)',
      'hotkey.tipRecording': 'Press a new combination (Esc to cancel)',
      'hotkey.tipSolo': 'Only F1–F24 work without modifiers; other keys need Ctrl / Alt / Shift / Win',
      'hotkey.detect': 'Check availability',
      'hotkey.detecting': 'Checking…',
      'hotkey.reset': 'Reset to default',
      'hotkey.unavailable': 'Hotkey unavailable: {err}. Please choose another combination.',

      'save.title': 'Saving',
      'save.location': 'Save location',
      'save.customDir': 'Custom folder',
      'save.defaultDir': 'Default folder',
      'save.defaultFallback': '(system default folder)',
      'save.pick': 'Choose folder',
      'save.useDefault': 'Use default folder',
      'save.open': 'Open folder',
      'save.hint': 'If the folder becomes unavailable (deleted, USB drive unplugged), files fall back to {dir} and the event is logged.',
      'save.format': 'File format',
      'save.jpgQuality': 'JPG quality',
      'save.range': 'Capture area',
      'save.rangeAll': 'All screens stitched',
      'save.rangeCursor': 'Screen with cursor',
      'save.rangePrimary': 'Primary screen',
      'save.naming': 'File naming',
      'save.prefix': 'Prefix',
      'save.template': 'Pattern',
      'save.chipPrefix': 'Custom prefix',
      'save.chipDate': 'Date',
      'save.chipTime': 'Time',
      'save.chipMs': 'Milliseconds',
      'save.chipScreen': 'Screen number',
      'save.preview': 'Preview',

      'sound.title': 'Sound',
      'sound.lead': 'All feedback is sound only — no window ever appears.',
      'sound.success': 'Capture succeeded',
      'sound.failure': 'Capture failed',
      'sound.listen': 'Preview',
      'sound.volume': 'Volume',
      'sound.crisp': 'Crisp',
      'sound.soft': 'Soft',
      'sound.shutter': 'Camera shutter',
      'sound.none': 'None',
      'sound.low': 'Low tone',
      'sound.double': 'Warning double beep',

      'log.title': 'Log',
      'log.count': '{n} entries',
      'log.hint': 'Keeps at most 1000 entries or 30 days, then cleans up automatically.',
      'log.empty': 'No log entries yet',
      'log.copyDiag': 'Copy diagnostics',
      'log.refresh': 'Refresh',
      'log.clear': 'Clear log',
      'log.copied': 'Diagnostics copied to clipboard ({n} lines)',
      'log.cleared': 'Log cleared',
      'log.copyFailed': 'Copy failed: {err}',

      'error.openFolder': 'Could not open the folder: {err}',
      'error.openUrl': 'Could not open the link: {err}',
    },
  };

  const state = { lang: 'zh' };

  // 取文案：找不到的键原样返回，便于发现遗漏
  function t(key, vars) {
    const table = dict[state.lang] || dict.zh;
    let text = Object.prototype.hasOwnProperty.call(table, key) ? table[key] : key;
    if (vars) {
      for (const [name, value] of Object.entries(vars)) {
        text = text.split('{' + name + '}').join(value);
      }
    }
    return text;
  }

  // 刷新页面上所有标注过的文字
  function apply() {
    document.documentElement.lang = state.lang === 'en' ? 'en' : 'zh-CN';
    document.title = t('app.title');
    document.querySelectorAll('[data-i18n]').forEach((el) => {
      el.textContent = t(el.dataset.i18n);
    });
    document.querySelectorAll('[data-i18n-html]').forEach((el) => {
      el.innerHTML = t(el.dataset.i18nHtml);
    });
    document.querySelectorAll('[data-i18n-aria]').forEach((el) => {
      el.setAttribute('aria-label', t(el.dataset.i18nAria));
    });
    document.querySelectorAll('#lang button').forEach((btn) => {
      btn.classList.toggle('is-active', btn.dataset.lang === state.lang);
    });
  }

  window.I18N = {
    t,
    apply,
    get lang() {
      return state.lang;
    },
    set lang(value) {
      state.lang = value === 'en' ? 'en' : 'zh';
    },
  };
})();
