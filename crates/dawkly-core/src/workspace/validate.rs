use std::collections::HashSet;

use serde_json::Value;

use super::{recurrence, Result, Schedule};

// Emoji may include skin tones, flags and joined sequences. UI selects one grapheme.
pub fn valid_icon(value: &str) -> bool {
    use unicode_segmentation::UnicodeSegmentation;
    value.graphemes(true).count() == 1 && valid_reaction(value)
}

pub(super) fn valid_reaction(value: &str) -> bool {
    value.len() <= 128
        && !value.chars().any(char::is_control)
        && value
            .chars()
            .any(|ch| matches!(ch as u32, 0xa9 | 0xae | 0x203c..=0x3299 | 0x1f000..=0x1ffff))
}

pub(crate) fn valid_color(color: &str) -> bool {
    color.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub(super) fn valid_sound_format(sound: &str) -> bool {
    matches!(sound, "silent" | crate::WINDOWS_DEFAULT)
        || sound
            .strip_prefix("custom:")
            .and_then(|id| id.parse::<i64>().ok())
            .is_some_and(|id| id > 0)
}

pub(super) fn validate_preferences(
    data: &Value,
    sound_exists: impl Fn(&str) -> bool,
) -> Result<()> {
    let values = data.as_object().ok_or("Invalid backup preferences.")?;
    let contains = |choices: &[&str], value: &Value| {
        value.as_str().is_some_and(|text| choices.contains(&text))
    };
    let in_range = |low, high, value: &Value| {
        value
            .as_u64()
            .is_some_and(|number| (low..=high).contains(&number))
    };
    for (key, value) in values {
        let valid = match key.as_str() {
            "theme" => contains(&["system", "light", "dark"], value),
            "clock" => contains(&["12", "24"], value),
            "startupMode" => contains(&["smart", "open", "tray"], value),
            "planningAction" => contains(&["open", "notification", "off"], value),
            "firstDay" => in_range(0, 1, value),
            "planningDay" => in_range(0, 6, value),
            "snap" => value
                .as_u64()
                .is_some_and(|value| [5, 10, 15, 30, 60].contains(&value)),
            "activeRange" => value
                .as_f64()
                .is_some_and(|value| [1.0, 1.25, 1.5, 1.75, 2.0].contains(&value)),
            "blockTimes"
            | "blockIcons"
            | "blockNotes"
            | "blockReactions"
            | "dimPastBlocks"
            | "notifications"
            | "wiggle"
            | "deduplicatePlannedTime" => value.is_boolean(),
            "descriptionDisplay" => contains(&["none", "block", "menu"], value),
            "planningTime" => value
                .as_str()
                .is_some_and(|time| chrono::NaiveTime::parse_from_str(time, "%H:%M").is_ok()),
            "reminderVolume" => in_range(0, 100, value),
            "advanceMinutes" => in_range(1, 120, value),
            "hiddenBlockActions" => value.as_array().is_some_and(|items| {
                items.iter().all(|item| {
                    contains(
                        &[
                            "details",
                            "time",
                            "color",
                            "notifications",
                            "duplicate",
                            "link",
                            "repeat",
                            "transfer",
                            "delete",
                            "reactions",
                        ],
                        item,
                    )
                })
            }),
            "reminderDefaults" => value.as_object().is_some_and(|events| {
                events.iter().all(|(event, profile)| {
                    matches!(event.as_str(), "before" | "start" | "end")
                        && contains(&["popup", "sound", "both", "off"], &profile["mode"])
                        && profile["sound"].as_str().is_some_and(&sound_exists)
                })
            }),
            _ => false,
        };
        if !valid {
            return Err(format!("The backup contains an invalid preference: {key}.").into());
        }
    }
    Ok(())
}

pub(super) fn validate_schedule(schedule: &Schedule) -> Result<()> {
    if schedule
        .reaction_choices
        .iter()
        .any(|choice| !valid_reaction(&choice.name) || choice.at < 0)
    {
        return Err("Invalid reaction selection history.".into());
    }
    let mut activities = HashSet::new();
    for item in &schedule.activities {
        if item
            .profile
            .icon
            .as_deref()
            .is_some_and(|icon| !valid_icon(icon))
        {
            return Err("Invalid activity icon.".into());
        }
        let name = item.name.trim();
        if item.id.is_empty()
            || name.is_empty()
            || name.encode_utf16().count() > 60
            || !activities.insert(&item.id)
            || !valid_color(&item.color)
            || item
                .profile
                .description
                .as_deref()
                .is_some_and(|d| d.encode_utf16().count() > 500)
        {
            return Err("An activity has a missing or duplicate identity.".into());
        }
        if item
            .profile
            .default_duration
            .is_some_and(|d| !(1..=crate::calendar::WEEK as u32).contains(&d))
        {
            return Err("Activity default duration must be between 1 minute and 7 days.".into());
        }
    }
    let mut blocks = HashSet::new();
    for item in &schedule.blocks {
        if item
            .profile
            .reaction
            .as_deref()
            .is_some_and(|reaction| !valid_reaction(reaction))
        {
            return Err("Invalid block reaction.".into());
        }
        // Calendar values are local-wall minutes. Bound them before scheduler arithmetic.
        if item.id.is_empty()
            || !blocks.insert(&item.id)
            || !item.valid_title(&activities)
            || !valid_color(&item.color)
            || item
                .profile
                .description
                .as_deref()
                .is_some_and(|d| d.encode_utf16().count() > 500)
            || item.start < recurrence::FIRST_MINUTE
            || item.end <= item.start
            || item.end > recurrence::LAST_MINUTE
        {
            return Err("A block has an invalid identity, activity, or time range.".into());
        }
    }
    schedule.validate_repeats(&activities)
}

pub(super) fn validate_sound_name(name: String) -> Result<String> {
    let trimmed = name.trim().to_owned();
    if trimmed.is_empty() {
        return Err("Enter a sound name.".into());
    }
    if trimmed.encode_utf16().count() > 80 {
        return Err("Use up to 80 characters for the sound name.".into());
    }
    Ok(trimmed)
}

pub(super) fn validate_wav(wav: &[u8]) -> Result<()> {
    use rodio::Source;
    if wav.len() > 5 * 1024 * 1024 || !wav.starts_with(b"RIFF") || wav.get(8..12) != Some(b"WAVE") {
        return Err("Choose a WAV sound under 5 MB.".into());
    }
    let decoder = rodio::Decoder::try_from(std::io::Cursor::new(wav.to_vec()))
        .map_err(|_| "Choose a valid WAV sound.")?;
    if decoder
        .total_duration()
        .is_none_or(|duration| duration.is_zero() || duration.as_secs_f64() > 10.0)
    {
        return Err("Choose a sound that is 10 seconds or shorter.".into());
    }
    Ok(())
}
