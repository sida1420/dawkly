//! Windows sign-in registration. The caller checks installation and isolation first.

const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const APPROVAL_KEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NOT_FOUND: i32 = 0x80070002_u32 as i32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registration {
    pub enabled: bool,
    pub blocked_by_windows: bool,
}

fn approval_enabled(value: &[u8]) -> bool {
    value.first().is_none_or(|&state| state % 2 == 0)
        && value
            .get(4..12)
            .is_none_or(|timestamp| timestamp.iter().all(|byte| *byte == 0))
}

pub(super) fn registration(change: Option<bool>) -> Result<Registration, String> {
    let name = "Dawkly";
    use windows_registry::CURRENT_USER;

    let path = std::env::current_exe().map_err(|error| error.to_string())?;
    let path = path
        .to_str()
        .ok_or("Cannot register this executable path.")?;
    let command = format!("\"{path}\" --autostart");
    let read_entry = || {
        CURRENT_USER
            .open(RUN_KEY)
            .and_then(|key| key.get_string(name))
    };
    let owns_entry = || match read_entry() {
        Ok(value) => Ok(value.eq_ignore_ascii_case(&command)),
        Err(error) if error.code().0 == NOT_FOUND => Ok(false),
        Err(error) => Err(error.to_string()),
    };
    match change {
        Some(true) if !owns_entry()? => CURRENT_USER
            .create(RUN_KEY)
            .and_then(|key| key.set_string(name, &command))
            .map_err(|error| error.to_string())?,
        Some(false) if owns_entry()? => {
            CURRENT_USER
                .options()
                .write()
                .open(RUN_KEY)
                .and_then(|key| key.remove_value(name))
                .map_err(|error| error.to_string())?;
        }
        _ => {}
    }
    if !owns_entry()? {
        return Ok(Registration::default());
    }
    // Windows Startup Apps can disable a registered entry. Read its decision without rewriting it.
    match CURRENT_USER
        .open(APPROVAL_KEY)
        .and_then(|key| key.get_value(name))
    {
        Ok(value) if approval_enabled(&value) => Ok(Registration {
            enabled: true,
            blocked_by_windows: false,
        }),
        Ok(_) => Ok(Registration {
            enabled: false,
            blocked_by_windows: true,
        }),
        Err(error) if error.code().0 == NOT_FOUND => Ok(Registration {
            enabled: true,
            blocked_by_windows: false,
        }),
        Err(error) => Err(error.to_string()),
    }
}

#[test]
fn startup_approval_detects_windows_enabled_and_disabled_states() {
    assert!(approval_enabled(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert!(approval_enabled(&[6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert!(!approval_enabled(&[3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert!(!approval_enabled(&[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]));
    assert!(!approval_enabled(&[2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]));
}
