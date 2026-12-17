use windows::{
    core::{h, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
};

fn content(body: &str, sound: bool) -> windows::core::Result<XmlDocument> {
    let audio = if sound {
        r#"<audio src="ms-winsoundevent:Notification.Reminder"/>"#
    } else {
        r#"<audio silent="true"/>"#
    };
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>Dawkly</text><text/></binding></visual>{audio}</toast>"#
    )))?;
    doc.GetElementsByTagName(h!("text"))?
        .Item(1)?
        .SetInnerText(&HSTRING::from(body))?;
    Ok(doc)
}

pub fn notify(body: &str, sound: bool, on_click: impl Fn() + Send + 'static) -> Result<(), String> {
    let show = move || -> windows::core::Result<()> {
        let toast = ToastNotification::CreateToastNotification(&content(body, sound)?)?;
        toast.Activated(&TypedEventHandler::new(move |_, _| {
            on_click();
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(h!("com.dawkly.desktop"))?.Show(&toast)
    };
    show().map_err(|e| e.to_string())
}

#[test]
fn reminder_text_stays_literal_and_respects_sound_choice() {
    for sound in [true, false] {
        let body = "A & B <test> 📚";
        let doc = content(body, sound).unwrap();
        assert_eq!(
            doc.GetElementsByTagName(h!("text"))
                .unwrap()
                .Item(1)
                .unwrap()
                .InnerText()
                .unwrap()
                .to_string(),
            body
        );
        let xml = doc.GetXml().unwrap().to_string();
        assert_eq!(xml.contains("Notification.Reminder"), sound);
        assert_eq!(xml.contains("silent="), !sound);
        ToastNotification::CreateToastNotification(&doc).unwrap();
    }
}
