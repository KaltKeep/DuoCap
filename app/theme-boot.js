// DuoCap · 主题引导
// 在样式表生效前先把主题与配色写到 <html> 上，避免启动时先亮后暗地闪一下。
// 这里读的只是上一轮缓存，真正的设置在拿到 Rust 配置后会由 app.js 覆盖。

(function () {
  const root = document.documentElement;
  const SKINS = ['violet', 'ocean', 'teal', 'forest', 'amber', 'rose', 'graphite'];

  let theme = null;
  let skin = null;
  try {
    theme = localStorage.getItem('duocap.theme');
    skin = localStorage.getItem('duocap.skin');
  } catch (_) {
    // 缓存不可用时忽略，后面会按系统偏好兜底
  }

  if (theme !== 'light' && theme !== 'dark') {
    theme = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }

  root.dataset.theme = theme;
  root.dataset.skin = SKINS.indexOf(skin) >= 0 ? skin : SKINS[0];
})();
