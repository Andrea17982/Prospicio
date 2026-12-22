//! Le poche chiamate dirette a Windows: preferenze di sistema e apertura dei collegamenti.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub dark: bool,
    pub reduce_motion: bool,
    pub reduce_transparency: bool,
    pub increase_contrast: bool,
}

#[cfg(windows)]
mod sys {
    use super::Preferences;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SW_SHOWNORMAL, SystemParametersInfoW,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn personalize(name: &str) -> Option<u32> {
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide(name);
        let (mut value, mut size) = (0u32, 4u32);
        // SAFETY: stringhe terminate da zero; il buffer è un DWORD e la dimensione corrisponde.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&raw mut value).cast(),
                &mut size,
            )
        };
        (status == 0).then_some(value)
    }

    pub fn preferences() -> Preferences {
        let mut animation = 1i32;
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            dwFlags: 0,
            lpszDefaultScheme: null_mut(),
        };
        // SAFETY: ogni puntatore indica una variabile del tipo richiesto dalla rispettiva azione.
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animation).cast(), 0);
            SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, (&raw mut contrast).cast(), 0);
        }
        Preferences {
            dark: personalize("AppsUseLightTheme") == Some(0),
            reduce_motion: animation == 0,
            reduce_transparency: personalize("EnableTransparency") == Some(0),
            increase_contrast: contrast.dwFlags & HCF_HIGHCONTRASTON != 0,
        }
    }

    pub fn open(link: &str) {
        let (verb, link) = (wide("open"), wide(link));
        // SAFETY: stringhe terminate da zero, nessun parametro aggiuntivo per il programma avviato.
        unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), link.as_ptr(), null(), null(), SW_SHOWNORMAL) };
    }
}

#[cfg(windows)]
pub fn preferences() -> Preferences {
    sys::preferences()
}

#[cfg(not(windows))]
pub fn preferences() -> Preferences {
    Preferences::default()
}

/// Apre solo pagine `https` pubbliche e messaggi `mailto:`. Tutto il resto viene ignorato.
pub fn open_link(link: &str) -> bool {
    let allowed = prospicio_core::domain::safe_https(link).is_some() || link.starts_with("mailto:");
    if allowed {
        #[cfg(windows)]
        {
            let link = link.to_string();
            std::thread::spawn(move || sys::open(&link));
        }
    }
    allowed
}
