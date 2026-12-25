use windows::{
    core::{implement, IUnknown, IUnknownImpl, Result},
    Win32::{
        Foundation::{E_NOINTERFACE, HWND, LPARAM, WPARAM},
        System::Variant::VARIANT,
        UI::Accessibility::{
            IInvokeProvider, IInvokeProvider_Impl, IRawElementProviderSimple,
            IRawElementProviderSimple_Impl, ProviderOptions, ProviderOptions_ServerSideProvider,
            ProviderOptions_UseComThreading, UIA_ButtonControlTypeId,
            UIA_ControlTypePropertyId as CONTROL_TYPE, UIA_InvokePatternId,
            UIA_IsContentElementPropertyId as IS_CONTENT_ELEMENT,
            UIA_IsControlElementPropertyId as IS_CONTROL_ELEMENT,
            UIA_IsKeyboardFocusablePropertyId as IS_KEYBOARD_FOCUSABLE, UIA_NamePropertyId as NAME,
            UiaHostProviderFromHwnd, UiaReturnRawElementProvider, UIA_PATTERN_ID, UIA_PROPERTY_ID,
        },
    },
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextW, PostMessageW, BM_CLICK};

pub use windows::Win32::UI::Accessibility::UiaRootObjectId as ROOT_ID;
pub use windows_sys::Win32::UI::WindowsAndMessaging::WM_GETOBJECT;

// The host HWND supplies bounds, focus, and position in the Windows automation tree.
// Add the button role and Invoke pattern that the generic HWND proxy omits.
#[implement(IRawElementProviderSimple, IInvokeProvider)]
struct CaptionButton {
    handle: usize,
}

impl IRawElementProviderSimple_Impl for CaptionButton_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_InvokePatternId {
            return Ok(self.to_interface::<IInvokeProvider>().into());
        }
        Err(E_NOINTERFACE.into())
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            CONTROL_TYPE => VARIANT::from(UIA_ButtonControlTypeId.0),
            NAME => {
                let mut buffer = [0u16; 32];
                // SAFETY: `buffer` is a valid 32-element stack array whose length fits in `i32`,
                // and `self.handle` is the live caption button `HWND` on the UI thread.
                let count = unsafe {
                    GetWindowTextW(self.handle as _, buffer.as_mut_ptr(), buffer.len() as i32)
                };
                VARIANT::from(String::from_utf16_lossy(&buffer[..count as usize]).as_str())
            }
            IS_CONTROL_ELEMENT | IS_CONTENT_ELEMENT | IS_KEYBOARD_FOCUSABLE => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: `self.handle` is the live caption button `HWND` associated with this provider.
        unsafe { UiaHostProviderFromHwnd(HWND(self.handle as _)) }
    }
}

impl IInvokeProvider_Impl for CaptionButton_Impl {
    fn Invoke(&self) -> Result<()> {
        // SAFETY: `self.handle` is the live caption button `HWND`, and `BM_CLICK` takes no pointers.
        if unsafe { PostMessageW(self.handle as _, BM_CLICK, 0, 0) } != 0 {
            return Ok(());
        }
        Err(windows::core::Error::from_thread())
    }
}

pub unsafe fn provider(
    button: windows_sys::Win32::Foundation::HWND,
    wparam: usize,
    lparam: isize,
) -> isize {
    let provider: IRawElementProviderSimple = CaptionButton {
        handle: button as usize,
    }
    .into();
    UiaReturnRawElementProvider(HWND(button), WPARAM(wparam), LPARAM(lparam), &provider).0
}

pub unsafe fn disconnect(button: windows_sys::Win32::Foundation::HWND) {
    UiaReturnRawElementProvider(HWND(button), WPARAM(0), LPARAM(0), None);
}
