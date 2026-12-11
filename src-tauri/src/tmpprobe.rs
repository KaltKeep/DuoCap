#[cfg(test)]
mod tmp_probe {
    #[test]
    fn probe() {
        for id in ["crisp", "soft", "shutter", "low", "double"] {
            let wav = super::render(id, 70).expect("render");
            let pcm: Vec<i16> = wav[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap();
            let non0 = pcm.iter().filter(|s| **s != 0).count();
            println!("{id}: bytes={} peak={} nonzero={}", wav.len(), peak, non0);
        }
        let wav = super::render("crisp", 70).unwrap();
        let ptr = wav.as_ptr() as *const u16;
        let ok = unsafe { windows::Win32::Media::Audio::PlaySoundW(windows::core::PCWSTR(ptr), None, windows::Win32::Media::Audio::SND_MEMORY | windows::Win32::Media::Audio::SND_SYNC) };
        println!("PlaySoundW(SND_SYNC) ok={}", ok.as_bool());
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
}
