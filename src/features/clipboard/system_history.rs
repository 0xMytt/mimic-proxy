//! 读取系统剪贴板历史（Windows WinRT API）

/// 读取系统剪贴板历史，最多返回 30 条
#[cfg(windows)]
pub fn read_system_clipboard_history() -> Vec<String> {
    use windows::ApplicationModel::DataTransfer::Clipboard;

    let result = match Clipboard::GetHistoryItemsAsync() {
        Ok(op) => match op.get() {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        },
        Err(_) => return Vec::new(),
    };

    use windows::ApplicationModel::DataTransfer::ClipboardHistoryItemsResultStatus;
    let status = result.Status().unwrap_or(ClipboardHistoryItemsResultStatus(1));
    if status != ClipboardHistoryItemsResultStatus(0) {
        return Vec::new();
    }

    let items = match result.Items() {
        Ok(i) => i,
        Err(_) => return Vec::new(),
    };

    let count = items.Size().unwrap_or(0) as usize;
    let mut history = Vec::with_capacity(count.min(30));

    for i in 0..count.min(30) {
        let item = match items.GetAt(i as u32) {
            Ok(item) => item,
            Err(_) => continue,
        };
        let content = match item.Content() {
            Ok(c) => c,
            Err(_) => continue,
        };
        let text = match content.GetTextAsync() {
            Ok(op) => match op.get() {
                Ok(t) => t,
                Err(_) => continue,
            },
            Err(_) => continue,
        };
        if !text.is_empty() {
            history.push(text.to_string());
        }
    }

    history
}

/// 读取系统剪贴板历史（非 Windows 平台返回空）
#[cfg(not(windows))]
pub fn read_system_clipboard_history() -> Vec<String> {
    Vec::new()
}
