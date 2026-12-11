// 图标生成脚本（仅开发期使用，不参与应用运行）
// 用法: node scripts/gen-icons.mjs
// 以带符号距离场 + 4 倍超采样绘制“取景框 + 快门点”图标，
// 输出 PNG（16/32/128/256）与多尺寸 ICO 到 src-tauri/icons。
import { deflateSync } from 'node:zlib';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const outDir = join(root, 'src-tauri', 'icons');
mkdirSync(outDir, { recursive: true });

const SS = 4; // 超采样倍数
const hex = (h) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
const TOP = hex('#6D7CFF');   // 背景渐变·顶部
const BOTTOM = hex('#9B5CF6'); // 背景渐变·底部
const INK = [255, 255, 255];  // 前景：纯白

// ---------- 距离函数（坐标已归一化到 [-0.5, 0.5]） ----------
const sdRoundBox = (px, py, bx, by, r) => {
  const qx = Math.abs(px) - bx + r;
  const qy = Math.abs(py) - by + r;
  return Math.min(Math.max(qx, qy), 0) + Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) - r;
};
const sdSegment = (px, py, ax, ay, bx, by) => {
  const abx = bx - ax, aby = by - ay;
  const t = Math.max(0, Math.min(1, ((px - ax) * abx + (py - ay) * aby) / (abx * abx + aby * aby)));
  return Math.hypot(px - (ax + abx * t), py - (ay + aby * t));
};

// 单个采样点的颜色（含覆盖率抗锯齿）
function sample(x, y) {
  const bg = sdRoundBox(x, y, 0.5, 0.5, 0.235);
  const bgA = Math.max(0, Math.min(1, -bg * 256));
  const t = Math.min(1, Math.max(0, y + 0.5));
  const bgc = TOP.map((c, i) => c + (BOTTOM[i] - c) * t);

  // 四角取景框
  const o = 0.265, L = 0.215, r = 0.052;
  let d = Infinity;
  for (const sx of [-1, 1]) {
    for (const sy of [-1, 1]) {
      const d1 = sdSegment(x, y, sx * o, sy * o, sx * (o - L), sy * o);
      const d2 = sdSegment(x, y, sx * o, sy * o, sx * o, sy * (o - L));
      d = Math.min(d, d1, d2);
    }
  }
  const fgA = Math.max(0, Math.min(1, (r - d) * 256));
  // 中央快门点
  const dot = Math.hypot(x, y) - 0.088;
  const dotA = Math.max(0, Math.min(1, -dot * 256));

  // 取景框与快门点均为白色，按覆盖率依次叠到渐变背景上
  let rgb = bgc.map((c) => c * (1 - fgA) + INK[0] * fgA);
  rgb = rgb.map((c) => c * (1 - dotA) + INK[0] * dotA);
  return [rgb[0], rgb[1], rgb[2], bgA];
}

function render(size) {
  const big = size * SS;
  const buf = Buffer.alloc(big * big * 4);
  for (let j = 0; j < big; j++) {
    for (let i = 0; i < big; i++) {
      const [r, g, b, a] = sample((i + 0.5) / big - 0.5, (j + 0.5) / big - 0.5);
      const k = (j * big + i) * 4;
      // 预乘后存储，缩小后再还原，保证边缘无暗边
      buf[k] = Math.round(r * a); buf[k + 1] = Math.round(g * a); buf[k + 2] = Math.round(b * a); buf[k + 3] = Math.round(a * 255);
    }
  }
  const out = Buffer.alloc(size * size * 4);
  for (let j = 0; j < size; j++) {
    for (let i = 0; i < size; i++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let v = 0; v < SS; v++) {
        for (let u = 0; u < SS; u++) {
          const k = ((j * SS + v) * big + (i * SS + u)) * 4;
          const pa = buf[k + 3] / 255;
          r += buf[k]; g += buf[k + 1]; b += buf[k + 2]; a += pa;
        }
      }
      const n = SS * SS;
      const aa = a / n;
      const k = (j * size + i) * 4;
      out[k] = aa > 0 ? Math.round(r / n / aa) : 0;
      out[k + 1] = aa > 0 ? Math.round(g / n / aa) : 0;
      out[k + 2] = aa > 0 ? Math.round(b / n / aa) : 0;
      out[k + 3] = Math.round(aa * 255);
    }
  }
  return out;
}

// ---------- PNG 编码 ----------
const crcTable = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();
const crc32 = (buf) => {
  let c = 0xffffffff;
  for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
const chunk = (type, data) => {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
};
const encodePng = (size, rgba) => {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0); ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; ihdr[9] = 6; // 8 位 / RGBA
  const raw = Buffer.alloc((size * 4 + 1) * size);
  for (let j = 0; j < size; j++) {
    raw[j * (size * 4 + 1)] = 0;
    rgba.copy(raw, j * (size * 4 + 1) + 1, j * size * 4, (j + 1) * size * 4);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
};

// ---------- 输出 ----------
const sizes = [16, 32, 48, 128, 256];
const pngs = new Map();
for (const s of sizes) {
  const png = encodePng(s, render(s));
  pngs.set(s, png);
  writeFileSync(join(outDir, `${s}x${s}.png`), png);
}
// 托盘图标用 32px 位图，运行时在此基础上叠加红点/闪光
// ICO：PNG 压缩条目，Windows Vista 起支持
const header = Buffer.alloc(6);
header.writeUInt16LE(0, 0); header.writeUInt16LE(1, 2); header.writeUInt16LE(sizes.length, 4);
const entries = [];
let offset = 6 + sizes.length * 16;
for (const s of sizes) {
  const e = Buffer.alloc(16);
  e[0] = s === 256 ? 0 : s; e[1] = s === 256 ? 0 : s;
  e.writeUInt16LE(1, 4); e.writeUInt16LE(32, 6);
  e.writeUInt32LE(pngs.get(s).length, 8); e.writeUInt32LE(offset, 12);
  offset += pngs.get(s).length;
  entries.push(e);
}
writeFileSync(join(outDir, 'icon.ico'), Buffer.concat([header, ...entries, ...sizes.map((s) => pngs.get(s))]));
console.log('icons written to', outDir);
