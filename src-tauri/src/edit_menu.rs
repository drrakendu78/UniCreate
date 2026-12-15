//! The commands of the context menu, see `src/components/ContextMenu.tsx`. Chromium carries them
//! out on what is focused, as it does for its own menu, so the page needs no access to the clipboard.

use cef::{ImplBrowser, ImplFrame};
use serde::Deserialize;
use tauri_runtime_cef::WebviewCefExt;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditAction {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    PastePlain,
    SelectAll,
}

#[tauri::command]
pub fn edit(webview: tauri::WebviewWindow, action: EditAction) -> Result<(), String> {
    webview
        .with_cef_webview(move |webview| {
            let browser = webview.browser();
            let Some(frame) = browser.focused_frame().or_else(|| browser.main_frame()) else {
                return;
            };
            match action {
                EditAction::Undo => frame.undo(),
                EditAction::Redo => frame.redo(),
                EditAction::Cut => frame.cut(),
                EditAction::Copy => frame.copy(),
                EditAction::Paste => frame.paste(),
                EditAction::PastePlain => frame.paste_and_match_style(),
                EditAction::SelectAll => frame.select_all(),
            }
        })
        .map_err(|e| e.to_string())
}
