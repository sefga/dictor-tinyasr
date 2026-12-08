use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::update::{SemVer, parse_release_tag_from_url};

/// Разбирает HTTPS URL вида `https://host[:port]/path...` без использования plain HTTP.
pub fn split_https_url(url: &str) -> Result<(&str, u16, &str), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Поддерживаются только защищённые HTTPS-адреса".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err("Пустое имя хоста в URL".into());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => {
            let port = p.parse::<u16>().map_err(|_| "Некорректный порт URL")?;
            (h, port)
        }
        _ => (authority, 443),
    };
    Ok((host, port, path))
}

pub fn resolve_latest_tag(url: &str) -> Result<(String, SemVer), String> {
    imp::resolve_latest_tag(url)
}

pub fn download_text(url: &str, cancel: &AtomicBool) -> Result<String, String> {
    imp::download_text(url, cancel)
}

pub fn download_file_with_progress<F>(
    url: &str,
    dest: &Path,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, Option<u64>),
{
    imp::download_file_with_progress(url, dest, cancel, on_progress)
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    imp::compute_file_sha256(path)
}

pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    imp::open_url_in_browser(url)
}

pub fn reveal_file_in_file_manager(path: &Path) -> Result<(), String> {
    imp::reveal_file_in_file_manager(path)
}

pub fn downloads_dir() -> Result<PathBuf, String> {
    imp::downloads_dir()
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::fs::{self, File};
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows::Win32::Security::Cryptography::{
        BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_OBJECT_LENGTH, BCRYPT_SHA256_ALGORITHM,
        BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
        BCryptGetProperty, BCryptHashData, BCryptOpenAlgorithmProvider,
    };
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_DISABLE_FEATURE,
        WINHTTP_OPTION_URL, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpQueryOption,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
        WinHttpSetTimeouts,
    };
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, ShellExecuteW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{PCWSTR, w};

    use super::{parse_release_tag_from_url, split_https_url};
    use crate::update::SemVer;

    struct WinHttpHandle(*mut c_void);

    impl WinHttpHandle {
        fn new(ptr: *mut c_void, err_ctx: &str) -> Result<Self, String> {
            if ptr.is_null() {
                Err(format!(
                    "{err_ctx}: {}",
                    std::io::Error::last_os_error()
                ))
            } else {
                Ok(Self(ptr))
            }
        }
    }

    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    struct AlgGuard(BCRYPT_ALG_HANDLE);
    impl Drop for AlgGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = BCryptCloseAlgorithmProvider(self.0, 0);
            }
        }
    }

    struct HashGuard(BCRYPT_HASH_HANDLE);
    impl Drop for HashGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = BCryptDestroyHash(self.0);
            }
        }
    }

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open_winhttp_session() -> Result<WinHttpHandle, String> {
        let agent = wide_null(concat!("dictor-updater/", env!("CARGO_PKG_VERSION")));
        let mut ptr = unsafe {
            WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
        if ptr.is_null() {
            ptr = unsafe {
                WinHttpOpen(
                    PCWSTR(agent.as_ptr()),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                )
            };
        }
        let handle = WinHttpHandle::new(ptr, "Не удалось инициализировать WinHTTP")?;
        unsafe {
            let _ = WinHttpSetTimeouts(handle.0, 10_000, 10_000, 15_000, 30_000);
        }
        Ok(handle)
    }

    fn query_header_string(hrequest: *mut c_void, info_level: u32) -> Option<String> {
        let mut bytes_len: u32 = 0;
        let mut idx: u32 = 0;
        unsafe {
            let _ = WinHttpQueryHeaders(
                hrequest,
                info_level,
                PCWSTR::null(),
                None,
                &mut bytes_len,
                &mut idx,
            );
            if bytes_len == 0 {
                return None;
            }
            let words = (bytes_len as usize).div_ceil(2);
            let mut buf = vec![0_u16; words];
            let mut actual = bytes_len;
            idx = 0;
            WinHttpQueryHeaders(
                hrequest,
                info_level,
                PCWSTR::null(),
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut actual,
                &mut idx,
            )
            .ok()?;
            let used_words = (actual as usize) / 2;
            let end = buf[..used_words.min(buf.len())]
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(used_words.min(buf.len()));
            Some(String::from_utf16_lossy(&buf[..end]))
        }
    }

    fn query_option_string(hrequest: *mut c_void, option: u32) -> Option<String> {
        let mut bytes_len: u32 = 0;
        unsafe {
            let _ = WinHttpQueryOption(hrequest, option, None, &mut bytes_len);
            if bytes_len == 0 {
                return None;
            }
            let words = (bytes_len as usize).div_ceil(2);
            let mut buf = vec![0_u16; words];
            let mut actual = bytes_len;
            WinHttpQueryOption(
                hrequest,
                option,
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut actual,
            )
            .ok()?;
            let used_words = (actual as usize) / 2;
            let end = buf[..used_words.min(buf.len())]
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(used_words.min(buf.len()));
            Some(String::from_utf16_lossy(&buf[..end]))
        }
    }

    fn query_status_code(hrequest: *mut c_void) -> Result<u32, String> {
        let mut status: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut idx: u32 = 0;
        unsafe {
            WinHttpQueryHeaders(
                hrequest,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut c_void),
                &mut size,
                &mut idx,
            )
            .map_err(|e| format!("Не удалось прочитать код ответа HTTP: {e}"))?;
        }
        Ok(status)
    }

    pub fn resolve_latest_tag(url: &str) -> Result<(String, SemVer), String> {
        let (host, port, path) = split_https_url(url)?;
        let session = open_winhttp_session()?;
        let host_w = wide_null(host);
        let conn = WinHttpHandle::new(
            unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0) },
            "Не удалось подключиться к GitHub",
        )?;

        let verb_w = wide_null("HEAD");
        let path_w = wide_null(path);
        let req = WinHttpHandle::new(
            unsafe {
                WinHttpOpenRequest(
                    conn.0,
                    PCWSTR(verb_w.as_ptr()),
                    PCWSTR(path_w.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    std::ptr::null(),
                    WINHTTP_FLAG_SECURE,
                )
            },
            "Не удалось создать запрос проверки версии",
        )?;

        let disable_redirects = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
        unsafe {
            WinHttpSetOption(
                Some(req.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&disable_redirects),
            )
            .map_err(|e| format!("WinHttpSetOption failed: {e}"))?;

            WinHttpSendRequest(req.0, None, None, 0, 0, 0)
                .map_err(|e| format!("Не удалось отправить запрос к GitHub: {e}"))?;
            WinHttpReceiveResponse(req.0, std::ptr::null_mut())
                .map_err(|e| format!("Нет ответа от GitHub: {e}"))?;
        }

        let status = query_status_code(req.0)?;
        let resolved_url = if (300..400).contains(&status) {
            let loc = query_header_string(req.0, WINHTTP_QUERY_LOCATION)
                .ok_or("Сервер вернул редирект без заголовка Location")?;
            if loc.starts_with('/') {
                format!("https://{host}{loc}")
            } else {
                loc
            }
        } else if status == 200 {
            query_option_string(req.0, WINHTTP_OPTION_URL)
                .ok_or("Не удалось определить итоговый URL релиза")?
        } else {
            return Err(format!("GitHub вернул HTTP {status}"));
        };

        parse_release_tag_from_url(&resolved_url)
            .ok_or_else(|| format!("Последний релиз не является стабильным тегом vX.Y.Z: {resolved_url}"))
    }

    fn perform_get_stream<F>(
        url: &str,
        cancel: &AtomicBool,
        mut on_chunk: F,
    ) -> Result<(), String>
    where
        F: FnMut(&[u8], Option<u64>) -> Result<(), String>,
    {
        let (host, port, path) = split_https_url(url)?;
        let session = open_winhttp_session()?;
        let host_w = wide_null(host);
        let conn = WinHttpHandle::new(
            unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0) },
            "Не удалось подключиться к серверу загрузки",
        )?;

        let verb_w = wide_null("GET");
        let path_w = wide_null(path);
        let req = WinHttpHandle::new(
            unsafe {
                WinHttpOpenRequest(
                    conn.0,
                    PCWSTR(verb_w.as_ptr()),
                    PCWSTR(path_w.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    std::ptr::null(),
                    WINHTTP_FLAG_SECURE,
                )
            },
            "Не удалось создать запрос загрузки",
        )?;

        unsafe {
            WinHttpSendRequest(req.0, None, None, 0, 0, 0)
                .map_err(|e| format!("Ошибка отправки запроса загрузки: {e}"))?;
            WinHttpReceiveResponse(req.0, std::ptr::null_mut())
                .map_err(|e| format!("Ошибка получения ответа загрузки: {e}"))?;
        }

        let status = query_status_code(req.0)?;
        if !(200..300).contains(&status) {
            return Err(format!("Сервер загрузки вернул HTTP {status}"));
        }

        let total_bytes = query_header_string(req.0, WINHTTP_QUERY_CONTENT_LENGTH)
            .and_then(|s| s.trim().parse::<u64>().ok());

        let mut buf = [0_u8; 64 * 1024];
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("Загрузка отменена пользователем".into());
            }
            let mut bytes_read: u32 = 0;
            unsafe {
                WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len() as u32,
                    &mut bytes_read,
                )
                .map_err(|e| format!("Ошибка чтения данных загрузки: {e}"))?;
            }
            if bytes_read == 0 {
                break;
            }
            on_chunk(&buf[..bytes_read as usize], total_bytes)?;
        }

        Ok(())
    }

    pub fn download_text(url: &str, cancel: &AtomicBool) -> Result<String, String> {
        const MAX_TEXT_BYTES: usize = 256 * 1024;
        let mut out = Vec::new();
        perform_get_stream(url, cancel, |chunk, _| {
            if out.len().saturating_add(chunk.len()) > MAX_TEXT_BYTES {
                return Err("Файл SHA256SUMS.txt слишком велик".into());
            }
            out.extend_from_slice(chunk);
            Ok(())
        })?;
        String::from_utf8(out).map_err(|_| "SHA256SUMS.txt содержит некорректный UTF-8".into())
    }

    pub fn download_file_with_progress<F>(
        url: &str,
        dest: &Path,
        cancel: &AtomicBool,
        mut on_progress: F,
    ) -> Result<(), String>
    where
        F: FnMut(u64, Option<u64>),
    {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Не удалось создать папку загрузки: {e}"))?;
        }
        let mut file =
            File::create(dest).map_err(|e| format!("Не удалось создать временный файл: {e}"))?;
        let mut received: u64 = 0;
        let mut last_reported: u64 = 0;

        let res = perform_get_stream(url, cancel, |chunk, total| {
            file.write_all(chunk)
                .map_err(|e| format!("Ошибка записи на диск: {e}"))?;
            received = received.saturating_add(chunk.len() as u64);
            if received.saturating_sub(last_reported) >= 128 * 1024 || Some(received) == total {
                last_reported = received;
                on_progress(received, total);
            }
            Ok(())
        });

        if res.is_ok() {
            file.sync_all()
                .map_err(|e| format!("Ошибка сброса файла на диск: {e}"))?;
            on_progress(received, Some(received));
        } else {
            drop(file);
            let _ = fs::remove_file(dest);
        }
        res
    }

    pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let st = unsafe {
            BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_SHA256_ALGORITHM,
                PCWSTR::null(),
                Default::default(),
            )
        };
        if st.is_err() {
            return Err(format!("BCryptOpenAlgorithmProvider failed: {st:?}"));
        }
        let alg_guard = AlgGuard(alg);

        let mut obj_len: u32 = 0;
        let mut cb_result: u32 = 0;
        let mut obj_len_bytes = [0_u8; 4];
        let st = unsafe {
            BCryptGetProperty(
                alg_guard.0.into(),
                BCRYPT_OBJECT_LENGTH,
                Some(&mut obj_len_bytes),
                &mut cb_result,
                0,
            )
        };
        if st.is_err() {
            return Err(format!("BCryptGetProperty failed: {st:?}"));
        }
        obj_len = u32::from_ne_bytes(obj_len_bytes).max(obj_len);

        let mut hash_obj = vec![0_u8; obj_len as usize];
        let mut hash = BCRYPT_HASH_HANDLE::default();
        let st = unsafe { BCryptCreateHash(alg_guard.0, &mut hash, Some(&mut hash_obj), None, 0) };
        if st.is_err() {
            return Err(format!("BCryptCreateHash failed: {st:?}"));
        }
        let hash_guard = HashGuard(hash);

        let mut file =
            File::open(path).map_err(|e| format!("Не удалось открыть файл для SHA-256: {e}"))?;
        let mut buf = [0_u8; 64 * 1024];
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| format!("Ошибка чтения файла для SHA-256: {e}"))?;
            if n == 0 {
                break;
            }
            let st = unsafe { BCryptHashData(hash_guard.0, &buf[..n], 0) };
            if st.is_err() {
                return Err(format!("BCryptHashData failed: {st:?}"));
            }
        }

        let mut digest = [0_u8; 32];
        let st = unsafe { BCryptFinishHash(hash_guard.0, &mut digest, 0) };
        if st.is_err() {
            return Err(format!("BCryptFinishHash failed: {st:?}"));
        }

        let mut hex = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{b:02x}");
        }
        Ok(hex)
    }

    pub fn open_url_in_browser(url: &str) -> Result<(), String> {
        let url_w = wide_null(url);
        let res = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(url_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if res.0 as isize <= 32 {
            Err("Не удалось открыть страницу релиза в браузере".into())
        } else {
            Ok(())
        }
    }

    pub fn reveal_file_in_file_manager(path: &Path) -> Result<(), String> {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть проводник: {e}"))
    }

    pub fn downloads_dir() -> Result<PathBuf, String> {
        unsafe {
            if let Ok(pwstr) = SHGetKnownFolderPath(&FOLDERID_Downloads, Default::default(), None) {
                let path_str = pwstr.to_string().ok();
                CoTaskMemFree(Some(pwstr.as_ptr() as *const c_void));
                if let Some(s) = path_str {
                    return Ok(PathBuf::from(s));
                }
            }
        }
        std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Downloads"))
            .ok_or_else(|| "Не удалось определить папку «Загрузки»".into())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    use super::{parse_release_tag_from_url, split_https_url};
    use crate::update::SemVer;

    const UA: &str = concat!("dictor-updater/", env!("CARGO_PKG_VERSION"));

    pub fn resolve_latest_tag(url: &str) -> Result<(String, SemVer), String> {
        let _ = split_https_url(url)?;
        let out = Command::new("/usr/bin/curl")
            .args([
                "-fsSLI",
                "--max-time",
                "15",
                "-A",
                UA,
                "-o",
                "/dev/null",
                "-w",
                "%{url_effective}",
                url,
            ])
            .output()
            .map_err(|e| format!("Не удалось запустить curl: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("Не удалось проверить релиз: {}", err.trim()));
        }
        let resolved = String::from_utf8_lossy(&out.stdout).trim().to_string();
        parse_release_tag_from_url(&resolved)
            .ok_or_else(|| format!("Последний релиз не является стабильным тегом vX.Y.Z: {resolved}"))
    }

    pub fn download_text(url: &str, cancel: &AtomicBool) -> Result<String, String> {
        let _ = split_https_url(url)?;
        if cancel.load(Ordering::Acquire) {
            return Err("Загрузка отменена пользователем".into());
        }
        let out = Command::new("/usr/bin/curl")
            .args(["-fsSL", "--max-time", "20", "-A", UA, url])
            .output()
            .map_err(|e| format!("Ошибка запуска curl: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("Не удалось скачать контрольные суммы: {}", err.trim()));
        }
        if out.stdout.len() > 256 * 1024 {
            return Err("Файл SHA256SUMS.txt слишком велик".into());
        }
        String::from_utf8(out.stdout)
            .map_err(|_| "SHA256SUMS.txt содержит некорректный UTF-8".into())
    }

    fn probe_content_length(url: &str) -> Option<u64> {
        let out = Command::new("/usr/bin/curl")
            .args(["-fsSLI", "--max-time", "10", "-A", UA, url])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let headers = String::from_utf8_lossy(&out.stdout);
        headers
            .lines()
            .rev()
            .find_map(|line| {
                let lower = line.to_ascii_lowercase();
                lower
                    .strip_prefix("content-length:")
                    .and_then(|v| v.trim().parse::<u64>().ok())
            })
    }

    pub fn download_file_with_progress<F>(
        url: &str,
        dest: &Path,
        cancel: &AtomicBool,
        mut on_progress: F,
    ) -> Result<(), String>
    where
        F: FnMut(u64, Option<u64>),
    {
        let _ = split_https_url(url)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Не удалось создать папку загрузки: {e}"))?;
        }
        let total = probe_content_length(url);
        let mut child = Command::new("/usr/bin/curl")
            .args([
                "-fsSL",
                "--connect-timeout",
                "15",
                "--max-time",
                "600",
                "-A",
                UA,
                "-o",
            ])
            .arg(dest)
            .arg(url)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Не удалось запустить загрузку через curl: {e}"))?;

        let mut last_size = 0_u64;
        loop {
            if cancel.load(Ordering::Acquire) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(dest);
                return Err("Загрузка отменена пользователем".into());
            }
            if let Ok(meta) = fs::metadata(dest) {
                let size = meta.len();
                if size != last_size {
                    last_size = size;
                    on_progress(size, total);
                }
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    if status.success() {
                        let final_size = fs::metadata(dest).map(|m| m.len()).unwrap_or(last_size);
                        on_progress(final_size, total.or(Some(final_size)));
                        return Ok(());
                    }
                    let mut err_buf = String::new();
                    if let Some(mut stderr) = child.stderr.take() {
                        use std::io::Read;
                        let _ = stderr.read_to_string(&mut err_buf);
                    }
                    let _ = fs::remove_file(dest);
                    return Err(format!("Ошибка скачивания файла: {}", err_buf.trim()));
                }
                Ok(None) => thread::sleep(Duration::from_millis(120)),
                Err(e) => {
                    let _ = fs::remove_file(dest);
                    return Err(format!("Ошибка ожидания загрузки: {e}"));
                }
            }
        }
    }

    pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
        let out = Command::new("/usr/bin/shasum")
            .args(["-a", "256"])
            .arg(path)
            .output()
            .map_err(|e| format!("Не удалось запустить shasum: {e}"))?;
        if !out.status.success() {
            return Err("shasum вернул ошибку при проверке файла".into());
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let hex = stdout.split_whitespace().next().unwrap_or_default();
        if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            Ok(hex.to_ascii_lowercase())
        } else {
            Err("Некорректный формат вывода shasum".into())
        }
    }

    pub fn open_url_in_browser(url: &str) -> Result<(), String> {
        Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть ссылку: {e}"))
    }

    pub fn reveal_file_in_file_manager(path: &Path) -> Result<(), String> {
        Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть Finder: {e}"))
    }

    pub fn downloads_dir() -> Result<PathBuf, String> {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Downloads"))
            .ok_or_else(|| "Не удалось определить папку ~/Downloads".into())
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod imp {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;

    use crate::update::SemVer;

    pub fn resolve_latest_tag(_url: &str) -> Result<(String, SemVer), String> {
        Err("Обновление поддерживается только на Windows и macOS".into())
    }
    pub fn download_text(_url: &str, _cancel: &AtomicBool) -> Result<String, String> {
        Err("Обновление поддерживается только на Windows и macOS".into())
    }
    pub fn download_file_with_progress<F>(
        _url: &str,
        _dest: &Path,
        _cancel: &AtomicBool,
        _on_progress: F,
    ) -> Result<(), String>
    where
        F: FnMut(u64, Option<u64>),
    {
        Err("Обновление поддерживается только на Windows и macOS".into())
    }
    pub fn compute_file_sha256(_path: &Path) -> Result<String, String> {
        Err("Обновление поддерживается только на Windows и macOS".into())
    }
    pub fn open_url_in_browser(_url: &str) -> Result<(), String> {
        Err("Платформа не поддерживается".into())
    }
    pub fn reveal_file_in_file_manager(_path: &Path) -> Result<(), String> {
        Err("Платформа не поддерживается".into())
    }
    pub fn downloads_dir() -> Result<PathBuf, String> {
        Err("Платформа не поддерживается".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_valid_https_urls_and_rejects_http() {
        assert_eq!(
            split_https_url("https://github.com/sefga/dictor-tinyasr/releases/latest").unwrap(),
            ("github.com", 443, "/sefga/dictor-tinyasr/releases/latest")
        );
        assert_eq!(
            split_https_url("https://example.com:8443/path?a=1").unwrap(),
            ("example.com", 8443, "/path?a=1")
        );
        assert!(split_https_url("http://github.com/test").is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_bcrypt_sha256_matches_nist_vectors() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!(
            "dictor_sha_test_{}",
            crate::storage::paths::unix_time_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("abc.txt");
        {
            let mut f = std::fs::File::create(&file_path).unwrap();
            f.write_all(b"abc").unwrap();
        }
        let hex = compute_file_sha256(&file_path).expect("sha256");
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
