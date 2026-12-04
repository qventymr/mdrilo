use crate::render::Color;
use std::ptr;
use windows::{
    Win32::{
        Foundation::{ERROR_INVALID_DATA, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            CreateFontIndirectW, DC_BRUSH, DEFAULT_CHARSET, DeleteObject, GetStockObject, HDC,
            HFONT, LOGFONTW, SetBkColor, SetDCBrushColor, SetTextColor,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{
                EC_ENDOFLINE_CR, EC_ENDOFLINE_CRLF, EC_ENDOFLINE_LF, EM_GETMODIFY, EM_SETENDOFLINE,
                EM_SETEXTENDEDSTYLE, EM_SETLIMITTEXT, EM_SETMODIFY, EM_SETRECT, ES_EX_ALLOWEOL_CR,
                ES_EX_ALLOWEOL_LF, ES_EX_CONVERT_EOL_ON_PASTE,
            },
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::SetFocus,
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN,
                GetClientRect, GetWindowTextLengthW, GetWindowTextW, MoveWindow, SW_SHOW,
                SendMessageW, SetWindowTextW, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
                WM_SETFONT, WS_CHILD, WS_TABSTOP, WS_VSCROLL,
            },
        },
    },
    core::{HRESULT, PCWSTR, Result, w},
};

pub struct Editor {
    pub hwnd: HWND,
    font: HFONT,
    dpi: i32,
    reported_modified: bool,
}

impl Editor {
    pub fn new(parent: HWND, text: &str) -> Result<Self> {
        if text.contains('\0') {
            return Err(HRESULT::from_win32(ERROR_INVALID_DATA.0).into());
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("EDIT"),
                PCWSTR::null(),
                WS_CHILD
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32),
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                None,
            )?
        };
        let mut editor = Self {
            hwnd,
            font: HFONT::default(),
            dpi: 0,
            reported_modified: false,
        };
        let styles = ES_EX_ALLOWEOL_CR | ES_EX_ALLOWEOL_LF | ES_EX_CONVERT_EOL_ON_PASTE;
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let line_ending = match text.find(['\r', '\n']).map(|start| &text[start..]) {
            Some(rest) if rest.starts_with('\n') => EC_ENDOFLINE_LF,
            Some(rest) if !rest.starts_with("\r\n") => EC_ENDOFLINE_CR,
            _ => EC_ENDOFLINE_CRLF,
        };
        unsafe {
            SendMessageW(
                hwnd,
                EM_SETLIMITTEXT,
                Some(WPARAM(i32::MAX as usize - 1)),
                None,
            );
            SendMessageW(
                hwnd,
                EM_SETEXTENDEDSTYLE,
                Some(WPARAM(styles as usize)),
                Some(LPARAM(styles as isize)),
            );
            SetWindowTextW(hwnd, PCWSTR(wide.as_ptr()))?;
            SendMessageW(
                hwnd,
                EM_SETENDOFLINE,
                Some(WPARAM(line_ending.0 as usize)),
                None,
            );
        }
        if editor.text()? != text {
            return Err(HRESULT::from_win32(ERROR_INVALID_DATA.0).into());
        }
        editor.mark_saved();
        editor.layout(parent);
        Ok(editor)
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
        }
        self.focus();
    }

    pub fn focus(&self) {
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    pub fn modified(&self) -> bool {
        unsafe { SendMessageW(self.hwnd, EM_GETMODIFY, None, None).0 != 0 }
    }

    pub fn modification_changed(&mut self) -> bool {
        let modified = self.modified();
        modified != std::mem::replace(&mut self.reported_modified, modified)
    }

    pub fn mark_saved(&mut self) {
        unsafe {
            SendMessageW(self.hwnd, EM_SETMODIFY, Some(WPARAM(0)), None);
        }
        self.reported_modified = false;
    }

    pub fn text(&self) -> Result<String> {
        let length = unsafe { GetWindowTextLengthW(self.hwnd) } as usize;
        let mut wide = vec![0; length + 1];
        let copied = unsafe { GetWindowTextW(self.hwnd, &mut wide) } as usize;
        if copied != length {
            return Err(HRESULT::from_win32(ERROR_INVALID_DATA.0).into());
        }
        String::from_utf16(&wide[..copied])
            .map_err(|_| HRESULT::from_win32(ERROR_INVALID_DATA.0).into())
    }

    pub fn layout(&mut self, parent: HWND) {
        let mut bounds = RECT::default();
        unsafe {
            let dpi = GetDpiForWindow(parent).max(96) as i32;
            if self.dpi != dpi {
                let mut font = LOGFONTW {
                    lfHeight: -(16 * dpi / 96),
                    lfCharSet: DEFAULT_CHARSET,
                    ..Default::default()
                };
                for (unit, letter) in font.lfFaceName.iter_mut().zip("Consolas".encode_utf16()) {
                    *unit = letter;
                }
                let font = CreateFontIndirectW(&font);
                if !font.is_invalid() {
                    SendMessageW(self.hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
                    let _ = DeleteObject(self.font.into());
                    self.font = font;
                }
                self.dpi = dpi;
            }
            if GetClientRect(parent, &mut bounds).is_ok() {
                let _ = MoveWindow(self.hwnd, 0, 0, bounds.right, bounds.bottom, true);
            }
            if GetClientRect(self.hwnd, &mut bounds).is_ok() {
                let x = 22 * self.dpi / 96;
                let y = 16 * self.dpi / 96;
                let padding = RECT {
                    left: x,
                    top: y,
                    right: (bounds.right - x).max(x + 1),
                    bottom: (bounds.bottom - y).max(y + 1),
                };
                SendMessageW(
                    self.hwnd,
                    EM_SETRECT,
                    None,
                    Some(LPARAM(ptr::from_ref(&padding) as isize)),
                );
            }
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(self.font.into());
        }
    }
}

pub fn colors(dc: HDC) -> LRESULT {
    let background = Color::Page.colorref();
    unsafe {
        SetTextColor(dc, Color::Body.colorref());
        SetBkColor(dc, background);
        SetDCBrushColor(dc, background);
        LRESULT(GetStockObject(DC_BRUSH).0 as isize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::{
        Controls::EM_SETSEL,
        WindowsAndMessaging::{WM_CHAR, WS_OVERLAPPEDWINDOW},
    };

    #[test]
    fn edits_long_unicode_source_with_its_existing_line_endings() {
        let parent = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                PCWSTR::null(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                400,
                300,
                None,
                None,
                Some(HINSTANCE(GetModuleHandleW(None).unwrap().0)),
                None,
            )
            .unwrap()
        };
        let original = "# Привет 🌱\n".repeat(3000) + "Text\r\nMore\rLast";
        let editor = Editor::new(parent, &original).unwrap();
        assert_eq!(editor.text().unwrap(), original);
        assert!(!editor.modified());
        let end = original.encode_utf16().count();
        unsafe {
            SendMessageW(
                editor.hwnd,
                EM_SETSEL,
                Some(WPARAM(end)),
                Some(LPARAM(end as isize)),
            );
            SendMessageW(editor.hwnd, WM_CHAR, Some(WPARAM(13)), None);
        }
        let edited = editor.text().unwrap();
        assert_eq!(edited.strip_prefix(original.as_str()), Some("\n"));
        assert!(editor.modified());
        drop(editor);
        unsafe {
            DestroyWindow(parent).unwrap();
        }
    }
}
