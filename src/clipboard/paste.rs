#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteOutcome {
    EmptySkipped,
    PastedRestored,
    SentWithoutClipboard,
    SentClipboardChanged,
    SentRestoreFailed,
    Failed(String),
}

#[cfg(target_os = "windows")]
mod imp {
    use std::mem::size_of;
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{
        ERROR_SUCCESS, GetLastError, GlobalFree, HANDLE, HGLOBAL, HWND, SetLastError,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
        GetClipboardFormatNameW, GetClipboardOwner, GetClipboardSequenceNumber, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
    };
    use windows::Win32::System::Ole::{CF_UNICODETEXT, CLIPBOARD_FORMAT, OleDuplicateData};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_CONTROL,
        VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetForegroundWindow, HWND_MESSAGE, WS_POPUP,
    };
    use windows::core::w;

    use super::PasteOutcome;
    use crate::storage::logger::LogLevel;
    #[cfg(not(test))]
    use crate::storage::logger::log_event;
    #[cfg(test)]
    use tests::log_event;

    // Never format a Win32 error as UI text: a failed call can leave last-error at zero.
    #[derive(Debug)]
    struct ClipboardError {
        operation: &'static str,
        format: u32,
        code: u32,
    }

    impl ClipboardError {
        fn win32(operation: &'static str, format: u32, error: windows::core::Error) -> Self {
            Self {
                operation,
                format,
                code: error.code().0 as u32,
            }
        }

        fn last(operation: &'static str, format: u32) -> Self {
            Self {
                operation,
                format,
                code: unsafe { GetLastError() }.0,
            }
        }

        fn report(&self, stage: &'static str) {
            log_event(
                LogLevel::Warn,
                "clipboard",
                format_args!(
                    "{stage}: {} format={} code={:#010x}",
                    self.operation, self.format, self.code
                ),
            );
        }

        fn prepare_failed(self) -> &'static str {
            self.report("prepare");
            "Не удалось подготовить буфер. Фраза доступна в трее."
        }
    }

    pub type WindowTarget = isize;

    pub fn current_target() -> Option<WindowTarget> {
        let hwnd = unsafe { GetForegroundWindow() };
        (!hwnd.is_invalid()).then_some(hwnd.0 as isize)
    }

    struct ClipboardOwner(HWND);

    impl ClipboardOwner {
        fn new() -> Result<Self, ClipboardError> {
            unsafe {
                CreateWindowExW(
                    Default::default(),
                    w!("STATIC"),
                    w!(""),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    None,
                    None,
                )
            }
            .map(Self)
            .map_err(|error| ClipboardError::win32("CreateWindowExW", 0, error))
        }

        fn open(&self) -> Result<OpenClipboardGuard, ClipboardError> {
            self.open_for(Duration::from_millis(95))
        }

        fn open_for(&self, timeout: Duration) -> Result<OpenClipboardGuard, ClipboardError> {
            let deadline = Instant::now() + timeout;
            loop {
                match unsafe { OpenClipboard(Some(self.0)) } {
                    Ok(()) => return Ok(OpenClipboardGuard),
                    Err(error) if Instant::now() >= deadline => {
                        return Err(ClipboardError::win32("OpenClipboard", 0, error));
                    }
                    Err(_) => {}
                }
                thread::sleep(Duration::from_millis(12));
            }
        }
    }

    impl Drop for ClipboardOwner {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    struct OpenClipboardGuard;

    impl Drop for OpenClipboardGuard {
        fn drop(&mut self) {
            let _ = unsafe { CloseClipboard() };
        }
    }

    struct ClipboardData {
        format: u32,
        handle: HANDLE,
    }

    impl ClipboardData {
        fn bytes(format: u32, bytes: &[u8]) -> Result<Self, ClipboardError> {
            let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }
                .map_err(|error| ClipboardError::win32("GlobalAlloc", format, error))?;
            let data = Self {
                format,
                handle: HANDLE(memory.0),
            };
            let locked = unsafe { GlobalLock(memory) };
            if locked.is_null() {
                return Err(ClipboardError::last("GlobalLock", format));
            }
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), locked as *mut u8, bytes.len());
                let _ = GlobalUnlock(memory);
            }
            Ok(data)
        }

        fn text(text: &str) -> Result<Self, ClipboardError> {
            let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    utf16.as_ptr() as *const u8,
                    utf16.len() * size_of::<u16>(),
                )
            };
            Self::bytes(CF_UNICODETEXT.0 as u32, bytes)
        }

        fn duplicate(
            format: u32,
            source: HANDLE,
            remaining: &mut usize,
        ) -> Result<Self, ClipboardError> {
            let size = unsafe { GlobalSize(HGLOBAL(source.0)) };
            if size == 0 || size > *remaining {
                return Err(ClipboardError {
                    operation: "SnapshotSize",
                    format,
                    code: 0,
                });
            }
            *remaining -= size;
            unsafe { SetLastError(ERROR_SUCCESS) };
            let handle =
                unsafe { OleDuplicateData(source, CLIPBOARD_FORMAT(format as u16), GMEM_MOVEABLE) };
            if handle.is_invalid() {
                return Err(ClipboardError::last("OleDuplicateData", format));
            }
            Ok(Self { format, handle })
        }

        fn publish(mut self) -> Result<(), ClipboardError> {
            unsafe { SetClipboardData(self.format, Some(self.handle)) }
                .map_err(|error| ClipboardError::win32("SetClipboardData", self.format, error))?;
            self.handle = HANDLE::default();
            Ok(())
        }
    }

    impl Drop for ClipboardData {
        fn drop(&mut self) {
            if self.handle.is_invalid() {
                return;
            }
            // Only HGLOBAL formats enter the snapshot.
            let _ = unsafe { GlobalFree(Some(HGLOBAL(self.handle.0))) };
        }
    }

    fn portable_format(format: u32, name: Option<&str>) -> bool {
        match format {
            1 | 7 | 8 | 13 | 15 | 16 | 17 => true,
            0xC000..=0xFFFF => name.is_some_and(|name| {
                [
                    "HTML Format",
                    "Rich Text Format",
                    "PNG",
                    "Preferred DropEffect",
                    "ExcludeClipboardContentFromMonitorProcessing",
                    "CanIncludeInClipboardHistory",
                    "CanUploadToCloudClipboard",
                ]
                .iter()
                .any(|known| name.eq_ignore_ascii_case(known))
            }),
            _ => false,
        }
    }

    fn format_name(format: u32) -> Option<String> {
        if format < 0xC000 {
            return None;
        }
        let mut name = [0; 256];
        let len = unsafe { GetClipboardFormatNameW(format, &mut name) };
        (len > 0).then(|| String::from_utf16_lossy(&name[..len as usize]))
    }

    impl OpenClipboardGuard {
        // An incomplete snapshot must never be treated as empty or published back.
        fn snapshot(&self) -> Result<Vec<ClipboardData>, ClipboardError> {
            let mut contents = Vec::new();
            let mut format = 0;
            let mut bitmap = false;
            let mut remaining = 32 * 1024 * 1024;
            loop {
                unsafe { SetLastError(ERROR_SUCCESS) };
                format = unsafe { EnumClipboardFormats(format) };
                if format == 0 {
                    let error = ClipboardError::last("EnumClipboardFormats", 0);
                    if error.code != 0 {
                        return Err(error);
                    }
                    break;
                }
                if format == 2 {
                    // Windows synthesizes CF_BITMAP from DIB/DIBV5. Never copy a GDI handle.
                    bitmap = true;
                    continue;
                }
                if !portable_format(format, format_name(format).as_deref()) {
                    return Err(ClipboardError {
                        operation: "NonPortable",
                        format,
                        code: 0,
                    });
                }
                unsafe { SetLastError(ERROR_SUCCESS) };
                let source = unsafe { GetClipboardData(format) }
                    .map_err(|error| ClipboardError::win32("GetClipboardData", format, error))?;
                contents.push(ClipboardData::duplicate(format, source, &mut remaining)?);
            }
            if bitmap && !contents.iter().any(|data| matches!(data.format, 8 | 17)) {
                return Err(ClipboardError {
                    operation: "BitmapWithoutDib",
                    format: 2,
                    code: 0,
                });
            }
            Ok(contents)
        }

        fn clear(&self) -> Result<(), ClipboardError> {
            unsafe { EmptyClipboard() }
                .map_err(|error| ClipboardError::win32("EmptyClipboard", 0, error))
        }

        fn restore(&self, previous: Vec<ClipboardData>) -> Result<(), ClipboardError> {
            self.clear()?;
            // Try every original format even if one cannot be republished.
            let mut result = Ok(());
            for data in previous {
                result = result.and(data.publish());
            }
            result
        }
    }

    pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
        let copy = || {
            let owner = ClipboardOwner::new()?;
            let data = ClipboardData::text(text)?;
            let clipboard = owner.open()?;
            clipboard.clear()?;
            data.publish()
        };
        copy().map_err(|error| {
            error.report("copy");
            "Не удалось скопировать текст в буфер обмена".into()
        })
    }

    fn modifiers_down() -> bool {
        [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
            .iter()
            .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
    }

    fn check_target(target: HWND) -> Result<(), &'static str> {
        if unsafe { GetForegroundWindow() } != target {
            return Err("Активное окно сменилось. Фраза доступна в трее.");
        }
        if modifiers_down() {
            return Err("Клавиши не отпущены. Фраза доступна в трее.");
        }
        Ok(())
    }

    fn make_key_input(key: VIRTUAL_KEY, key_up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16,
                    dwFlags: if key_up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    ..Default::default()
                },
            },
        }
    }

    fn unicode_inputs(text: &str) -> Result<Vec<INPUT>, &'static str> {
        // Do not turn embedded tabs, newlines or Escape into editor commands.
        if text.chars().any(char::is_control) {
            return Err("Буфер недоступен для вставки. Фраза доступна в трее.");
        }
        let mut inputs = Vec::new();
        for unit in text.encode_utf16() {
            for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wScan: unit,
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                });
            }
        }
        Ok(inputs)
    }

    fn send(target: HWND, inputs: &[INPUT]) -> Result<(), &'static str> {
        check_target(target)?;
        unsafe { SetLastError(ERROR_SUCCESS) };
        let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } as usize;
        let code = unsafe { GetLastError() }.0;
        // Release only keys left down by the accepted prefix. Never replay a key-down.
        let releases = pending_releases(inputs, sent);
        if !releases.is_empty() {
            let _ = unsafe { SendInput(releases, size_of::<INPUT>() as i32) };
        }
        // Chromium/Qt can read asynchronously once V-down was accepted, even
        // when Windows did not accept both key-ups in the original batch.
        if sent >= 2 && unsafe { inputs[1].Anonymous.ki.wVk } == VK_V {
            thread::sleep(Duration::from_millis(200));
        }
        if sent == inputs.len() {
            return Ok(());
        }
        log_event(
            LogLevel::Warn,
            "clipboard",
            format_args!("SendInput partial={} code={code:#010x}", sent > 0),
        );
        Err("Windows не приняла весь ввод. Фраза доступна в трее.")
    }

    fn pending_releases(inputs: &[INPUT], sent: usize) -> &[INPUT] {
        if sent == 0 || sent >= inputs.len() {
            return &[];
        }
        if unsafe { inputs[0].Anonymous.ki.dwFlags }.contains(KEYEVENTF_UNICODE) {
            if sent % 2 == 1 {
                &inputs[sent..=sent]
            } else {
                &[]
            }
        } else {
            // Ctrl down, V down, V up, Ctrl up.
            &inputs[if sent == 2 { 2 } else { 3 }..]
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct ClipboardVersion {
        owner: HWND,
        sequence: u32,
    }

    impl ClipboardVersion {
        fn is_current(self) -> bool {
            // This message-only window is unique to a single paste. A copy made between
            // CloseClipboard and the first sequence read already has a different owner.
            self.matches(unsafe { GetClipboardOwner() }.ok(), unsafe {
                GetClipboardSequenceNumber()
            })
        }

        fn matches(self, owner: Option<HWND>, sequence: u32) -> bool {
            owner == Some(self.owner) && sequence == self.sequence
        }
    }

    struct TemporaryClipboard {
        owner: ClipboardOwner,
        version: ClipboardVersion,
        previous: Vec<ClipboardData>,
    }

    impl TemporaryClipboard {
        fn restore(self) -> Result<PasteOutcome, ClipboardError> {
            let clipboard = self.owner.open_for(Duration::from_secs(2))?;
            if !self.version.is_current() {
                drop(clipboard);
                log_event(
                    LogLevel::Info,
                    "clipboard",
                    "New clipboard version retained",
                );
                return Ok(PasteOutcome::SentClipboardChanged);
            }
            clipboard.restore(self.previous)?;
            Ok(PasteOutcome::PastedRestored)
        }
    }

    type Snapshot = (OpenClipboardGuard, Vec<ClipboardData>);

    fn complete_snapshot(snapshot: Result<Snapshot, ClipboardError>) -> Option<Snapshot> {
        snapshot.inspect_err(|error| error.report("snapshot")).ok()
    }

    // None means the original clipboard is untouched and a direct input is safe.
    fn prepare(text: &str, target: HWND) -> Result<Option<TemporaryClipboard>, &'static str> {
        let owner = ClipboardOwner::new().map_err(ClipboardError::prepare_failed)?;
        let data = ClipboardData::text(text).map_err(ClipboardError::prepare_failed)?;
        let exclude =
            unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
        if exclude == 0 {
            return Err(ClipboardError::last("RegisterClipboardFormatW", 0).prepare_failed());
        }
        let marker = ClipboardData::bytes(exclude, &[0]).map_err(ClipboardError::prepare_failed)?;

        let snapshot = owner.open().and_then(|clipboard| {
            let previous = clipboard.snapshot()?;
            Ok((clipboard, previous))
        });
        let Some((clipboard, previous)) = complete_snapshot(snapshot) else {
            return Ok(None);
        };
        // A delayed renderer may have blocked while the user switched windows.
        check_target(target)?;
        clipboard.clear().map_err(ClipboardError::prepare_failed)?;
        if let Err(error) = marker.publish().and_then(|()| data.publish()) {
            let rollback = clipboard.restore(previous);
            drop(clipboard);
            if let Err(secondary) = rollback {
                secondary.report("rollback");
            }
            return Err(error.prepare_failed());
        }
        drop(clipboard);
        let version = ClipboardVersion {
            owner: owner.0,
            sequence: unsafe { GetClipboardSequenceNumber() },
        };
        Ok(Some(TemporaryClipboard {
            owner,
            version,
            previous,
        }))
    }

    fn paste(text: &str, target: HWND) -> Result<PasteOutcome, &'static str> {
        if target.is_invalid() {
            return Err("Нет активного окна. Фраза доступна в трее.");
        }
        let deadline = Instant::now() + Duration::from_millis(750);
        while modifiers_down() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(8));
        }
        check_target(target)?;
        let Some(temporary) = prepare(text, target)? else {
            send(target, &unicode_inputs(text)?)?;
            return Ok(PasteOutcome::SentWithoutClipboard);
        };
        let inputs = ctrl_v_inputs();
        let sent = if temporary.version.is_current() {
            send(target, &inputs)
        } else {
            Err("Буфер изменился до вставки. Фраза доступна в трее.")
        };
        finish(sent, temporary.restore())
    }

    fn ctrl_v_inputs() -> [INPUT; 4] {
        [
            make_key_input(VK_CONTROL, false),
            make_key_input(VK_V, false),
            make_key_input(VK_V, true),
            make_key_input(VK_CONTROL, true),
        ]
    }

    fn finish(
        sent: Result<(), &'static str>,
        restored: Result<PasteOutcome, ClipboardError>,
    ) -> Result<PasteOutcome, &'static str> {
        let outcome = restored.unwrap_or_else(|error| {
            error.report("restore");
            PasteOutcome::SentRestoreFailed
        });
        sent.map(|()| outcome)
    }

    #[cfg(test)]
    mod tests;

    pub fn paste_text_and_restore(text: &str, target: WindowTarget) -> PasteOutcome {
        if text.trim().is_empty() {
            return PasteOutcome::EmptySkipped;
        }
        paste(text, HWND(target as *mut _))
            .unwrap_or_else(|error| PasteOutcome::Failed(error.into()))
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::thread;
    use std::time::{Duration, Instant};

    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{
        NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardItem, NSPasteboardTypeString,
        NSPasteboardWriting, NSWorkspace,
    };
    use objc2_core_graphics::{
        CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID,
        CGEventTapLocation,
    };
    use objc2_foundation::{NSArray, NSData, NSString};

    use super::PasteOutcome;
    use crate::hotkey::macos_tap::{DICTOR_INJECTED_TAG, is_accessibility_trusted};

    pub type WindowTarget = i32;

    const TRANSIENT_TYPE: &str = "org.nspasteboard.TransientType";
    const AUTO_GENERATED_TYPE: &str = "org.nspasteboard.AutoGeneratedType";
    const KVK_COMMAND: u16 = 0x37;
    const KVK_ANSI_V: u16 = 0x09;

    pub fn current_target() -> Option<WindowTarget> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = app.processIdentifier();
        (pid > 0).then_some(pid)
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct SavedItem {
        entries: Vec<(String, Vec<u8>)>,
    }

    fn is_restorable_uti(uti: &str) -> bool {
        !uti.is_empty()
            && uti != TRANSIENT_TYPE
            && uti != AUTO_GENERATED_TYPE
            && !uti.starts_with("com.apple.pasteboard.promised-file")
    }

    fn snapshot_pasteboard(pb: &NSPasteboard) -> Vec<SavedItem> {
        let Some(items) = pb.pasteboardItems() else {
            return Vec::new();
        };
        let mut saved = Vec::with_capacity(items.len());
        for item in items {
            let types = item.types();
            let mut entries = Vec::new();
            for ty in types {
                let uti = ty.to_string();
                if !is_restorable_uti(&uti) {
                    continue;
                }
                if let Some(data) = item.dataForType(&ty) {
                    entries.push((uti, data.to_vec()));
                }
            }
            if !entries.is_empty() {
                saved.push(SavedItem { entries });
            }
        }
        saved
    }

    fn restore_pasteboard(pb: &NSPasteboard, snapshot: &[SavedItem]) -> Result<(), String> {
        pb.clearContents();
        if snapshot.is_empty() {
            return Ok(());
        }
        let mut restored_items: Vec<Retained<NSPasteboardItem>> = Vec::with_capacity(snapshot.len());
        for item_data in snapshot {
            let item = NSPasteboardItem::new();
            for (uti, bytes) in &item_data.entries {
                let ty = NSString::from_str(uti);
                let data = NSData::with_bytes(bytes);
                let _ = item.setData_forType(&data, &ty);
            }
            restored_items.push(item);
        }
        let refs: Vec<&ProtocolObject<dyn NSPasteboardWriting>> = restored_items
            .iter()
            .map(|item| ProtocolObject::from_ref(&**item))
            .collect();
        let arr = NSArray::from_slice(&refs);
        if pb.writeObjects(&arr) {
            Ok(())
        } else {
            Err("Не удалось восстановить содержимое буфера обмена".into())
        }
    }

    pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        let ns = NSString::from_str(text);
        if pb.setString_forType(&ns, unsafe { NSPasteboardTypeString }) {
            Ok(())
        } else {
            Err("Не удалось скопировать текст в буфер обмена".into())
        }
    }

    fn wait_for_modifiers() -> Result<(), String> {
        let modifier_keycodes: [u16; 8] = [0x37, 0x36, 0x3A, 0x3D, 0x3B, 0x3E, 0x38, 0x3C];
        let deadline = Instant::now() + Duration::from_millis(750);
        while modifier_keycodes
            .iter()
            .any(|&kc| CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, kc))
        {
            if Instant::now() >= deadline {
                return Err("Клавиши не отпущены. Фраза доступна в меню.".into());
            }
            thread::sleep(Duration::from_millis(8));
        }
        Ok(())
    }

    fn post_cmd_v(target_pid: WindowTarget) -> Result<(), String> {
        if current_target() != Some(target_pid) {
            return Err("Активное окно сменилось. Фраза доступна в меню.".into());
        }
        let source = CGEventSource::new(CGEventSourceStateID::Private)
            .or_else(|| CGEventSource::new(CGEventSourceStateID::HIDSystemState));
        let cmd_down = CGEvent::new_keyboard_event(source.as_deref(), KVK_COMMAND, true)
            .ok_or("Не удалось создать событие Command")?;
        let v_down = CGEvent::new_keyboard_event(source.as_deref(), KVK_ANSI_V, true)
            .ok_or("Не удалось создать событие нажатия V")?;
        let v_up = CGEvent::new_keyboard_event(source.as_deref(), KVK_ANSI_V, false)
            .ok_or("Не удалось создать событие отпускания V")?;
        let cmd_up = CGEvent::new_keyboard_event(source.as_deref(), KVK_COMMAND, false)
            .ok_or("Не удалось создать событие отпускания Command")?;

        CGEvent::set_flags(Some(&cmd_down), CGEventFlags::MaskCommand);
        CGEvent::set_flags(Some(&v_down), CGEventFlags::MaskCommand);
        CGEvent::set_flags(Some(&v_up), CGEventFlags::MaskCommand);
        CGEvent::set_flags(Some(&cmd_up), CGEventFlags::empty());

        for ev in [&cmd_down, &v_down, &v_up, &cmd_up] {
            CGEvent::set_integer_value_field(
                Some(ev),
                CGEventField::EventSourceUserData,
                DICTOR_INJECTED_TAG,
            );
        }

        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&cmd_down));
        thread::sleep(Duration::from_millis(4));
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&v_down));
        thread::sleep(Duration::from_millis(6));
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&v_up));
        thread::sleep(Duration::from_millis(4));
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&cmd_up));
        Ok(())
    }

    fn paste(text: &str, target_pid: WindowTarget) -> Result<(), String> {
        if target_pid <= 0 {
            return Err("Нет активного окна. Фраза доступна в меню.".into());
        }
        if !is_accessibility_trusted() {
            return Err("Нет прав «Универсальный доступ». Фраза доступна в меню.".into());
        }
        wait_for_modifiers()?;
        if current_target() != Some(target_pid) {
            return Err("Активное окно сменилось. Фраза доступна в меню.".into());
        }

        let pb = NSPasteboard::generalPasteboard();
        if pb.accessBehavior() == NSPasteboardAccessBehavior::AlwaysDeny {
            return Err("Доступ к буферу обмена запрещён. Фраза доступна в меню.".into());
        }
        let previous = snapshot_pasteboard(&pb);

        pb.clearContents();
        let transient_item = NSPasteboardItem::new();
        let text_ns = NSString::from_str(text);
        transient_item.setString_forType(&text_ns, unsafe { NSPasteboardTypeString });
        let empty = NSData::new();
        let transient_ty = NSString::from_str(TRANSIENT_TYPE);
        let auto_ty = NSString::from_str(AUTO_GENERATED_TYPE);
        let _ = transient_item.setData_forType(&empty, &transient_ty);
        let _ = transient_item.setData_forType(&empty, &auto_ty);
        let item_ref = [ProtocolObject::from_ref(&*transient_item)];
        let items = NSArray::from_slice(&item_ref);
        if !pb.writeObjects(&items) {
            let _ = restore_pasteboard(&pb, &previous);
            return Err("Не удалось записать текст в буфер обмена.".into());
        }
        let sequence = pb.changeCount();

        let paste_res = post_cmd_v(target_pid);
        if paste_res.is_ok() {
            thread::sleep(Duration::from_millis(250));
        }
        if pb.changeCount() == sequence {
            let _ = restore_pasteboard(&pb, &previous);
        }
        paste_res
    }

    pub fn paste_text_and_restore(text: &str, target: WindowTarget) -> PasteOutcome {
        if text.trim().is_empty() {
            return PasteOutcome::EmptySkipped;
        }
        match paste(text, target) {
            Ok(()) => PasteOutcome::PastedRestored,
            Err(error) => PasteOutcome::Failed(error),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn filters_transient_and_promised_pasteboard_utis() {
            assert!(is_restorable_uti("public.utf8-plain-text"));
            assert!(is_restorable_uti("public.png"));
            assert!(!is_restorable_uti(TRANSIENT_TYPE));
            assert!(!is_restorable_uti(AUTO_GENERATED_TYPE));
            assert!(!is_restorable_uti("com.apple.pasteboard.promised-file-content-type"));
        }
    }
}

pub use imp::{WindowTarget, copy_text_to_clipboard, current_target, paste_text_and_restore};
