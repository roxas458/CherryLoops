pub fn tr<'a>(ru: bool, en: &'a str, rs: &'a str) -> &'a str {
    if ru { rs } else { en }
}
pub fn status_text<'a>(ru: bool, message: &'a str) -> &'a str {
    if !ru {
        return message;
    }
    match message {
        "Audio ready" => "Аудио готово",
        "Invalid pattern" => "Недопустимый паттерн",
        "Invalid mixer" => "Недопустимые параметры микшера",
        "Invalid effect" => "Недопустимый эффект",
        "Invalid routing" => "Недопустимая маршрутизация",
        "Invalid playlist clip" => "Недопустимый клип плейлиста",
        "Audio command queue unavailable" => "Очередь аудиокоманд недоступна",
        "No audio output device" => "Устройство вывода не найдено",
        "Unsupported sample rate" => "Частота дискретизации не поддерживается",
        "Unsupported buffer size" => "Размер буфера не поддерживается",
        _ => message,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_status_preserved() {
        assert_eq!(status_text(true, "driver error"), "driver error");
        assert_eq!(status_text(true, "Audio ready"), "Аудио готово");
    }
}
