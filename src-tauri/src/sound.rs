//! 提示音模块：所有音色都由代码实时合成，不依赖任何音频文件，也不联网。
//!
//! 音量无法通过系统接口对 winmm 的播放单独调节，
//! 因此在合成阶段直接按音量缩放振幅，效果确定且不产生额外依赖。

use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};

/// 采样率
const RATE: usize = 44100;

/// 播放一种音色。`id` 为音色名称，`volume` 为 0–100。
pub fn play(id: &str, volume: u8) {
    let Some(wav) = render(id, volume) else { return };
    // 播放放在一条用完即退出的线程里，并采用“同步播放”：
    // 调用会一直阻塞到声音播完，音频数据由这条线程自己持有，播完才释放。
    // 之前用异步播放时，数据要靠全局变量保活，而调用线程并不处理窗口消息，
    // 声音可能只播出一部分甚至完全不响，表现为“时有时无”。
    let _ = std::thread::Builder::new()
        .name("sound".to_string())
        .spawn(move || {
            let ptr = wav.as_ptr() as *const u16;
            unsafe {
                let _ = PlaySoundW(windows::core::PCWSTR(ptr), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT);
            }
            drop(wav);
        });
}

/// 合成一段 16 位单声道 WAV 数据；未知音色或音量为 0 时返回 None
fn render(id: &str, volume: u8) -> Option<Box<[u8]>> {
    if volume == 0 || id == "none" {
        return None;
    }
    let seconds = match id {
        "crisp" => 0.26,
        "soft" => 0.62,
        "shutter" => 0.22,
        "low" => 0.42,
        "double" => 0.34,
        _ => return None,
    };
    let n = (RATE as f32 * seconds) as usize;
    let mut samples = vec![0f32; n];
    match id {
        // 清脆：两声短促的高音铃音
        "crisp" => {
            bell(&mut samples, 0.0, 0.11, 1318.5, 0.9, 0.003, 0.030);
            bell(&mut samples, 0.07, 0.18, 1975.5, 1.0, 0.003, 0.050);
        }
        // 柔和：C-E-G 和弦，缓慢起音、绵长衰减
        "soft" => {
            for (i, f) in [523.25, 659.25, 783.99].iter().enumerate() {
                bell(&mut samples, 0.0, 0.62, *f, 0.9 - i as f32 * 0.15, 0.045, 0.20);
            }
        }
        // 相机快门：两声机械噪点 + 一记低沉的机身声
        "shutter" => {
            click(&mut samples, 0.0, 0.014, 3900.0, 1.0, 1);
            click(&mut samples, 0.052, 0.018, 2700.0, 0.8, 2);
            bell(&mut samples, 0.05, 0.13, 150.0, 0.9, 0.002, 0.035);
        }
        // 低沉：下行双音
        "low" => {
            tone(&mut samples, 0.0, 0.17, 330.0, 0.9);
            tone(&mut samples, 0.17, 0.24, 247.0, 1.0);
        }
        // 警示双音：两声同高的提示
        "double" => {
            bell(&mut samples, 0.0, 0.12, 880.0, 1.0, 0.004, 0.040);
            bell(&mut samples, 0.19, 0.13, 880.0, 1.0, 0.004, 0.045);
        }
        _ => {}
    }
    // 按音量缩放振幅。使用平方曲线，让低音量段的调节更细腻
    let v = volume as f32 / 100.0;
    let gain = 0.55 * v * v;
    let pcm: Vec<i16> = samples.iter().map(|s| (s * gain * 32767.0).clamp(-32768.0, 32767.0) as i16).collect();
    Some(wav_file(&pcm))
}

/// 带起音/衰减包络的正弦铃音，叠加少量二次谐波让声音更饱满
fn bell(buf: &mut [f32], start: f32, dur: f32, freq: f32, amp: f32, attack: f32, decay: f32) {
    add(buf, start, dur, amp, attack, decay, |t| {
        let w = 2.0 * std::f32::consts::PI * freq * t;
        (w.sin() * 0.8 + (2.0 * w).sin() * 0.2) as f32
    });
}

/// 类方波的音色（含奇次谐波），听感偏“提示音”
fn tone(buf: &mut [f32], start: f32, dur: f32, freq: f32, amp: f32) {
    add(buf, start, dur, amp, 0.006, 0.0, |t| {
        let w = 2.0 * std::f32::consts::PI * freq * t;
        (w.sin() + (3.0 * w).sin() / 3.0 + (5.0 * w).sin() / 5.0) / 1.47
    });
}

/// 机械噪点：短促的白噪声叠加一个快速衰减的高频共振
fn click(buf: &mut [f32], start: f32, dur: f32, freq: f32, amp: f32, seed: u32) {
    add(buf, start, dur, amp, 0.0008, dur * 0.25, |t| {
        let w = 2.0 * std::f32::consts::PI * freq * t;
        let noise = noise(t, seed);
        (noise * 0.7 + w.sin() * 0.3) as f32
    });
}

/// 确定性白噪声（用时间与种子做哈希，不需要维护随机数状态）
fn noise(t: f32, seed: u32) -> f32 {
    let x = (t * 44100.0) as u32 ^ seed.wrapping_mul(0x9E3779B9);
    let mut x = x.wrapping_mul(0x21F0AAAD);
    x ^= x >> 15;
    x = x.wrapping_mul(0x735A2D97);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// 通用的加法合成：在 [start, start+dur) 区间内叠加一个带包络的波形
fn add(buf: &mut [f32], start: f32, dur: f32, amp: f32, attack: f32, decay: f32, wave: impl Fn(f32) -> f32) {
    let first = (start * RATE as f32) as usize;
    let last = ((start + dur) * RATE as f32) as usize;
    let attack_n = ((attack * RATE as f32) as usize).max(1);
    let release_n = (RATE as f32 * 0.004) as usize;
    for i in first..last.min(buf.len()) {
        let t = (i - first) as f32 / RATE as f32;
        // 起音线性上升，结束前 4ms 线性淡出，避免爆音
        let mut env = ((i - first) as f32 / attack_n as f32).min(1.0);
        if i + release_n > last {
            env *= (last - i) as f32 / release_n as f32;
        }
        if decay > 0.0 {
            env *= (-t / decay).exp();
        }
        buf[i] += wave(t) * amp * env;
    }
}

/// 把 PCM 采样封装成完整的 WAV 文件字节
fn wav_file(pcm: &[i16]) -> Box<[u8]> {
    let data_len = pcm.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    let push = |v: &[u8], out: &mut Vec<u8>| out.extend_from_slice(v);
    push(b"RIFF", &mut out);
    push(&(36 + data_len as u32).to_le_bytes(), &mut out);
    push(b"WAVE", &mut out);
    push(b"fmt ", &mut out);
    push(&16u32.to_le_bytes(), &mut out);
    push(&1u16.to_le_bytes(), &mut out); // PCM
    push(&1u16.to_le_bytes(), &mut out); // 单声道
    push(&(RATE as u32).to_le_bytes(), &mut out);
    push(&((RATE * 2) as u32).to_le_bytes(), &mut out);
    push(&2u16.to_le_bytes(), &mut out); // 块对齐
    push(&16u16.to_le_bytes(), &mut out); // 位深
    push(b"data", &mut out);
    push(&(data_len as u32).to_le_bytes(), &mut out);
    for s in pcm {
        push(&s.to_le_bytes(), &mut out);
    }
    out.into_boxed_slice()
}
