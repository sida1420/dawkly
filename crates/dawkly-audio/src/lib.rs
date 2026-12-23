//! Blocking audio playback shared by the desktop hosts. Call on a worker.
use rodio::DeviceSinkBuilder;
use std::io::Cursor;

#[cfg(windows)]
pub fn play_windows_default() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::windows::ffi::OsStrExt;
    use windows_registry::CURRENT_USER;
    use windows_sys::{
        core::w,
        Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_FILENAME, SND_NODEFAULT, SND_SYSTEM},
    };
    const SCHEMES: &str = r"AppEvents\Schemes";
    const CURRENT: &str = r"AppEvents\Schemes\Apps\.Default\Notification.Reminder\.Current";
    const NOT_FOUND: i32 = 0x80070002_u32 as i32;
    let flags = SND_NODEFAULT | SND_SYSTEM;
    let play = |name, source| {
        // SAFETY: Callers pass either a static `w!` literal or a null-terminated UTF-16 `Vec<u16>`
        // buffer kept alive for this synchronous call; `hmod` is null because `SND_RESOURCE` is unused.
        unsafe { PlaySoundW(name, std::ptr::null_mut(), flags | source) != 0 }
    };
    if play(w!("Notification.Reminder"), SND_ALIAS) {
        return Ok(());
    }
    match CURRENT_USER
        .open(CURRENT)
        .and_then(|key| key.get_string(""))
    {
        Ok(value) if value.is_empty() => return Ok(()),
        Ok(_) => return Err("Windows could not play the configured reminder sound.".into()),
        Err(error) if error.code().0 == NOT_FOUND => {}
        Err(error) => return Err(error.into()),
    }
    if CURRENT_USER
        .open(SCHEMES)
        .and_then(|key| key.get_string(""))
        .is_ok_and(|name| name == ".None")
    {
        return Ok(());
    }
    // Windows can have a default sound before the profile has written a per-event setting.
    let system = std::env::var_os("SystemRoot").ok_or("Missing Windows system directory.")?;
    let file = std::path::PathBuf::from(system).join(r"Media\Windows Notify Calendar.wav");
    let file: Vec<u16> = file
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    if !play(file.as_ptr(), SND_FILENAME) {
        return Err("Windows could not play the default reminder sound.".into());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn play_windows_default() -> Result<(), Box<dyn std::error::Error>> {
    Err("Windows notification audio is unavailable on this platform.".into())
}

pub fn play_sound(clip: Vec<u8>, volume: f32) -> Result<(), Box<dyn std::error::Error>> {
    let source = rodio::Decoder::try_from(Cursor::new(clip))?;
    let output = DeviceSinkBuilder::open_default_sink()?;
    let player = rodio::Player::connect_new(output.mixer());
    let volume = if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        0.0
    };
    player.set_volume(volume);
    player.append(source);
    player.sleep_until_end();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::play_sound;

    #[test]
    fn play_sound_rejects_empty_and_non_wav_inputs() {
        assert!(play_sound(Vec::new(), 0.5).is_err());
        assert!(play_sound(b"not a wav file".to_vec(), 1.5).is_err());
        assert!(play_sound(b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec(), -1.0).is_err());
        let mut wav = b"RIFF\xc4\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\xa0\x00\x00\x00".to_vec();
        wav.resize(204, 0);
        // Valid WAV either plays or returns a missing-device error without panicking.
        drop(play_sound(wav, f32::NAN));
        drop(super::play_windows_default());
    }
}
