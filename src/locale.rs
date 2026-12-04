use std::io::{Error, ErrorKind};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub struct Messages {
    pub drop_title: &'static str,
    pub drop_hint: &'static str,
    pub empty_file: &'static str,
    pub open_failed: &'static str,
    pub image_unavailable: &'static str,
    pub open_with_mdrilo: &'static str,
    pub reset_zoom: &'static str,
    pub edit_markdown: &'static str,
    pub show_preview: &'static str,
    pub edit_mode: &'static str,
    pub save_markdown: &'static str,
    pub edit_failed: &'static str,
    pub read_edit_failed: &'static str,
    pub save_failed: &'static str,
    pub save_external_change: &'static str,
    pub save_backup: &'static str,
    pub save_changes: &'static str,
    pub set_default: &'static str,
    pub app_description: &'static str,
    pub default_settings_failed: &'static str,
    pub startup_failed: &'static str,
    error_code: &'static str,
    file_not_found: &'static str,
    access_denied: &'static str,
    path_is_directory: &'static str,
    invalid_encoding: &'static str,
}

impl Messages {
    pub fn system_error(&self, message: &str, code: u32) -> String {
        format!("{message}\r\n{} 0x{code:08X}", self.error_code)
    }

    pub fn file_error(&self, error: &Error) -> String {
        match error.kind() {
            ErrorKind::NotFound => self.file_not_found.into(),
            ErrorKind::PermissionDenied => self.access_denied.into(),
            ErrorKind::IsADirectory => self.path_is_directory.into(),
            ErrorKind::InvalidData => self.invalid_encoding.into(),
            _ => error
                .raw_os_error()
                .map_or_else(String::new, |code| format!("{} {code}", self.error_code)),
        }
    }
}

const ENGLISH: Messages = Messages {
    drop_title: "Drag a Markdown file here",
    drop_hint: "Or choose mdrilo from “Open with”",
    empty_file: "Empty file",
    open_failed: "Couldn’t open the file",
    image_unavailable: "Image unavailable",
    open_with_mdrilo: "Open with MDRilo",
    reset_zoom: "Reset zoom to 100%\tCtrl+0",
    edit_markdown: "Edit Markdown\tCtrl+E",
    show_preview: "Show Markdown preview\tCtrl+E",
    edit_mode: "Edit mode",
    save_markdown: "Save\tCtrl+S",
    edit_failed: "Couldn’t open the Markdown editor.",
    read_edit_failed: "Couldn’t read the text from the editor.",
    save_failed: "Couldn’t save the file.",
    save_external_change: "The file changed on disk. Your edits are still open.",
    save_backup: "Your edits are still open. The original file is at",
    save_changes: "Save changes to this Markdown file?",
    set_default: "Set as default for .md…",
    app_description: "Markdown viewer",
    default_settings_failed: "Couldn’t open default app settings.",
    startup_failed: "Couldn’t start mdrilo.",
    error_code: "Error code",
    file_not_found: "File not found.",
    access_denied: "Access to the file was denied.",
    path_is_directory: "This path points to a folder.",
    invalid_encoding: "Save the file as UTF-8 or UTF-16 with a BOM.",
};

const RUSSIAN: Messages = Messages {
    drop_title: "Перетащите Markdown-файл",
    drop_hint: "Или выберите mdrilo в меню «Открыть с помощью»",
    empty_file: "Файл пуст",
    open_failed: "Не удалось открыть файл",
    image_unavailable: "Изображение недоступно",
    open_with_mdrilo: "Открыть с помощью MDRilo",
    reset_zoom: "Масштаб 100 %\tCtrl+0",
    edit_markdown: "Редактировать Markdown\tCtrl+E",
    show_preview: "Показать предпросмотр Markdown\tCtrl+E",
    edit_mode: "Режим правки",
    save_markdown: "Сохранить\tCtrl+S",
    edit_failed: "Не удалось открыть редактор Markdown.",
    read_edit_failed: "Не удалось получить текст из редактора.",
    save_failed: "Не удалось сохранить файл.",
    save_external_change: "Файл изменился на диске. Ваши правки остались в редакторе.",
    save_backup: "Ваши правки остались в редакторе. Исходный файл находится здесь",
    save_changes: "Сохранить изменения в Markdown-файле?",
    set_default: "Открывать .md по умолчанию…",
    app_description: "Просмотрщик Markdown",
    default_settings_failed: "Не удалось открыть настройки приложений по умолчанию.",
    startup_failed: "Не удалось запустить mdrilo.",
    error_code: "Код ошибки",
    file_not_found: "Файл не найден.",
    access_denied: "Доступ к файлу запрещён.",
    path_is_directory: "Путь указывает на папку.",
    invalid_encoding: "Сохраните файл в UTF-8 или UTF-16 с BOM.",
};

pub fn current() -> &'static Messages {
    for_language_id(unsafe { GetUserDefaultUILanguage() })
}

fn for_language_id(language: u16) -> &'static Messages {
    const PRIMARY_LANGUAGE_MASK: u16 = 0x03ff;
    const RUSSIAN_LANGUAGE_ID: u16 = 0x19;
    if language & PRIMARY_LANGUAGE_MASK == RUSSIAN_LANGUAGE_ID {
        &RUSSIAN
    } else {
        &ENGLISH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_russian_for_russian_ui_and_english_for_other_languages() {
        for language in [0x0419, 0x0819] {
            assert_eq!(for_language_id(language).drop_title, RUSSIAN.drop_title);
        }
        for language in [0x0409, 0x0809, 0x0407, 0x0422, 0] {
            assert_eq!(for_language_id(language).drop_title, ENGLISH.drop_title);
        }
    }

    #[test]
    fn errors_use_the_selected_language() {
        let missing = Error::from_raw_os_error(2);
        assert_eq!(ENGLISH.file_error(&missing), "File not found.");
        assert_eq!(RUSSIAN.file_error(&missing), "Файл не найден.");
        let invalid = Error::from(ErrorKind::InvalidData);
        assert_eq!(ENGLISH.file_error(&invalid), ENGLISH.invalid_encoding);
        assert_eq!(RUSSIAN.file_error(&invalid), RUSSIAN.invalid_encoding);
        assert!(
            ENGLISH
                .system_error(ENGLISH.startup_failed, 5)
                .ends_with("Error code 0x00000005")
        );
        assert!(
            RUSSIAN
                .system_error(RUSSIAN.startup_failed, 5)
                .ends_with("Код ошибки 0x00000005")
        );
    }
}
