//! Windows sign-in registration. The caller checks installation and isolation first.

const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const APPROVAL_KEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NOT_FOUND: i32 = 0x80070002_u32 as i32;

pub(super) fn registration(change: Option<bool>) -> Result<bool, String> {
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
        return Ok(false);
    }
    // Windows Startup Apps can disable a registered entry. Read its decision without rewriting it.
    match CURRENT_USER
        .open(APPROVAL_KEY)
        .and_then(|key| key.get_value(name))
    {
        Ok(value) => Ok(value
            .get(4..12)
            .is_none_or(|timestamp| timestamp.iter().all(|byte| *byte == 0))),
        Err(error) if error.code().0 == NOT_FOUND => Ok(true),
        Err(error) => Err(error.to_string()),
    }
}
