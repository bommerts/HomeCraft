//! Stable Windows updates. Workers own their data and never touch the editor.
use crate::{
    json, CryptAcquireContextW, CryptCreateHash, CryptDestroyHash, CryptGetHashParam,
    CryptHashData, CryptReleaseContext, ARRAY,
};
use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const MAX_INSTALLER: u64 = 128 * 1024 * 1024;
const LATEST: &str = "/repos/bommerts/HomeCraft/releases/latest";

pub struct Update {
    version: String,
    size: u64,
    digest: [u8; 32],
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) || (part.starts_with('0') && part.len() > 1) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn digest(text: &str) -> Option<[u8; 32]> {
    let hex = text.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}

pub enum CheckResult {
    Current,
    Available(Update),
}

// A failed request or malformed release must never report a successful check.
fn release(bytes: &[u8], current: &str) -> Option<CheckResult> {
    let data = json::Owned::from_bytes(bytes)?;
    let root = data.view();
    let tag = root.text(c"tag_name").to_str().ok()?.strip_prefix('v')?;
    let assets = root.field(c"assets");
    if root.option(c"draft", true) || root.option(c"prerelease", true) || assets.kind() != ARRAY {
        return None;
    }
    if version(tag)? <= version(current)? {
        return Some(CheckResult::Current);
    }
    let name = format!("HomeCraft-{tag}-win-x64-Setup.exe");
    let asset = assets
        .children()
        .find(|item| item.text(c"name").to_bytes() == name.as_bytes())?;
    let size = asset.num(c"size");
    if !asset.is(c"state", c"uploaded")
        || !(1.0..=MAX_INSTALLER as f64).contains(&size)
        || size.fract() != 0.0
    {
        return None;
    }
    Some(CheckResult::Available(Update {
        version: tag.to_owned(),
        size: size as u64,
        digest: digest(asset.text(c"digest").to_str().ok()?)?,
    }))
}

fn cache_path() -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    local
        .is_absolute()
        .then(|| local.join(r"HomeCraft\Updates\HomeCraft-Setup.exe"))
}

/// Keep only one installer, including after an interrupted download or setup.
pub fn clear_installer() {
    if let Some(path) = cache_path() {
        let _ = fs::remove_file(path);
    }
}

/// Remove a leftover cached installer at startup, retrying briefly if Setup is still exiting.
pub fn clear_installer_on_startup() {
    if let Some(path) = cache_path() {
        clear_installer_file(path);
    }
}

fn clear_installer_file(path: PathBuf) {
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) if matches!(err.raw_os_error(), Some(5 | 32)) => {
            let _ = std::thread::Builder::new()
                .name("HomeCraft update cleanup".into())
                .spawn(move || {
                    for _ in 0..8 {
                        std::thread::sleep(Duration::from_millis(250));
                        match fs::remove_file(&path) {
                            Ok(()) => break,
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                            Err(_) => {}
                        }
                    }
                });
        }
        Err(_) => {}
    }
}

pub fn check() -> Option<CheckResult> {
    let mut data = Vec::new();
    get("api.github.com", LATEST, 512 * 1024, |chunk| {
        data.extend_from_slice(chunk);
        Some(())
    })?;
    release(&data, CURRENT)
}

impl Update {
    pub fn offer(&self, in_preferences: bool) -> Vec<u16> {
        let wait = if in_preferences {
            "Close Preferences when you are ready to continue. "
        } else {
            ""
        };
        format!("HomeCraft {} is available. You have {CURRENT}.\n\nDownload and install the update? {wait}HomeCraft will ask you to save any changes, install the update, and reopen automatically. Portable copies stay unchanged.\0", self.version)
            .encode_utf16().collect()
    }

    pub fn download(self) -> Option<Installer> {
        // Only the numeric tag can vary. Never execute a URL from release metadata.
        let version = self.version;
        let url = format!("/bommerts/HomeCraft/releases/download/v{version}/HomeCraft-{version}-win-x64-Setup.exe");
        let path = cache_path()?;
        fs::create_dir_all(path.parent()?).ok()?;
        clear_installer();
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&path)
            .ok()?;
        let mut setup = Installer {
            path,
            file: Some(file),
        };
        let size = get("github.com", &url, self.size, |chunk| {
            setup.file.as_mut()?.write_all(chunk).ok()
        })?;
        if size != self.size {
            return None;
        }
        drop(setup.file.take());
        // Hash the file we will run. Deny writes and replacement through process creation.
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&setup.path)
            .ok()?;
        if file.metadata().ok()?.len() != size || sha256(&mut file)? != self.digest {
            return None;
        }
        setup.file = Some(file);
        Some(setup)
    }
}

pub struct Installer {
    path: PathBuf,
    file: Option<File>,
}

fn launch_args(pid: u32) -> [String; 6] {
    [
        "/VERYSILENT".to_owned(),
        "/NORESTART".to_owned(),
        "/SP-".to_owned(),
        "/CLOSEAPPLICATIONS".to_owned(),
        format!("/WAITPID={pid}"),
        "/RELAUNCH=1".to_owned(),
    ]
}

impl Installer {
    pub fn launch(mut self) -> bool {
        if std::process::Command::new(&self.path)
            .args(launch_args(std::process::id()))
            .spawn()
            .is_err()
        {
            return false;
        }
        // Setup may still need its own file until it exits. Clean up at next startup.
        self.path.clear();
        true
    }
}

impl Drop for Installer {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[derive(Default)]
struct Hash {
    provider: u64,
    handle: u64,
}

impl Drop for Hash {
    fn drop(&mut self) {
        // SAFETY: only nonzero handles acquired below are released, in reverse order.
        unsafe {
            if self.handle != 0 {
                CryptDestroyHash(self.handle);
            }
            if self.provider != 0 {
                CryptReleaseContext(self.provider, 0);
            }
        }
    }
}

fn sha256(mut source: impl Read) -> Option<[u8; 32]> {
    let mut hash = Hash::default();
    let mut buffer = [0; 32768];
    let mut output = [0; 32];
    let mut len = output.len() as u32;
    // SAFETY: PROV_RSA_AES with CRYPT_VERIFYCONTEXT and CALG_SHA_256 needs no
    // stored keys. The hash owns both handles and each buffer covers its byte count.
    unsafe {
        if CryptAcquireContextW(&mut hash.provider, null_mut(), null_mut(), 24, 0xf0000000) == 0
            || CryptCreateHash(hash.provider, 0x800c, 0, 0, &mut hash.handle) == 0
        {
            return None;
        }
        loop {
            let n = source.read(&mut buffer).ok()?;
            if n == 0 {
                break;
            }
            if CryptHashData(hash.handle, buffer.as_mut_ptr(), n as u32, 0) == 0 {
                return None;
            }
        }
        // HP_HASHVAL
        (CryptGetHashParam(hash.handle, 2, output.as_mut_ptr(), &mut len, 0) != 0 && len == 32)
            .then_some(output)
    }
}

type Internet = *mut c_void;

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Internet;
    fn WinHttpSetTimeouts(
        session: Internet,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpConnect(session: Internet, host: *const u16, port: u16, reserved: u32) -> Internet;
    fn WinHttpOpenRequest(
        connection: Internet,
        method: *const u16,
        path: *const u16,
        version: *const u16,
        referer: *const u16,
        types: *const *const u16,
        flags: u32,
    ) -> Internet;
    fn WinHttpSendRequest(
        request: Internet,
        headers: *const u16,
        header_len: u32,
        body: *const u8,
        len: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Internet, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Internet,
        info: u32,
        name: *const u16,
        buffer: *mut u32,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: Internet, buffer: *mut u8, size: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: Internet) -> i32;
}

struct Handle(Internet);

impl Handle {
    fn new(handle: Internet) -> Option<Self> {
        (!handle.is_null()).then(|| Self(handle))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a unique WinHTTP handle, with its parent still alive.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

/// Synchronous only on a worker. Use system proxy and certificate checks,
/// including WinHTTP's default rejection of HTTPS to HTTP redirects.
fn get(
    host: &str,
    path: &str,
    limit: u64,
    mut write: impl FnMut(&[u8]) -> Option<()>,
) -> Option<u64> {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let agent = wide(concat!("HomeCraft/", env!("CARGO_PKG_VERSION")));
    let host = wide(host);
    let path = wide(path);
    let deadline = Instant::now() + Duration::from_secs(if limit < 1024 * 1024 { 30 } else { 600 });
    // SAFETY: all strings are terminated and owned for the request. Null
    // optional parameters select defaults. No asynchronous callbacks or
    // retained pointers are used. Status and read lengths use DWORD buffers.
    unsafe {
        let session = Handle::new(WinHttpOpen(agent.as_ptr(), 4, null(), null(), 0))?;
        if WinHttpSetTimeouts(session.0, 5000, 8000, 10000, 15000) == 0 {
            return None;
        }
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            null(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            0x00800000,
        ))?;
        let mut status = 0;
        let mut len = 4;
        // WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
            || WinHttpQueryHeaders(
                request.0,
                19 | 0x20000000,
                null(),
                &mut status,
                &mut len,
                null_mut(),
            ) == 0
            || status != 200
        {
            return None;
        }
        let mut buffer = [0; 32768];
        let mut total = 0;
        while Instant::now() < deadline {
            let mut n = 0;
            if WinHttpReadData(request.0, buffer.as_mut_ptr(), buffer.len() as u32, &mut n) == 0 {
                break;
            }
            if n == 0 {
                return Some(total);
            }
            total += u64::from(n);
            if total > limit {
                break;
            }
            write(buffer.get(..n as usize)?)?;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> String {
        format!(
            r#"{{"tag_name":"v1.10.0","draft":false,"prerelease":false,"assets":[{{"name":"HomeCraft-1.10.0-win-x64-Setup.exe","size":512,"state":"uploaded","digest":"sha256:{}"}}]}}"#,
            "ab".repeat(32)
        )
    }

    #[test]
    fn only_newer_stable_versions_with_a_matching_installer() {
        let data = example();
        let Some(CheckResult::Available(update)) = release(data.as_bytes(), "1.9.8") else {
            panic!("expected a newer release");
        };
        assert_eq!(update.version, "1.10.0");
        assert_eq!(update.digest, [0xab; 32]);
        assert_eq!(update.size, 512);
        for installed in ["1.10.0", "2.0.0"] {
            assert!(matches!(
                release(data.as_bytes(), installed),
                Some(CheckResult::Current)
            ));
        }
        assert!(release(b"{}", "1.10.0").is_none());
        for invalid in [
            data.replace("draft\":false", "draft\":true"),
            data.replace("prerelease\":false", "prerelease\":true"),
            data.replace("1.10.0", "1.10.0-beta"),
            data.replace("1.10.0", "../2.0.0"),
            data.replace("-Setup.exe", ".zip"),
            data.replace("512", "0"),
            data.replace("512", "134217729"),
            data.replace("uploaded", "starter"),
            data.replace("sha256:", "sha1:"),
            data.replace("abab", "zz"),
            data.replace("abab", "+bab"),
            data.replace("v1.10.0", "v2.0.0"),
        ] {
            assert!(release(invalid.as_bytes(), "0.1.0").is_none(), "{invalid}");
        }
    }

    #[test]
    fn windows_hash_matches_release_digest() {
        let expected =
            digest("sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
                .unwrap();
        assert_eq!(sha256(&b"abc"[..]), Some(expected));
        assert_ne!(sha256(&b"abcd"[..]), Some(expected));
    }

    #[test]
    fn installer_launches_silently_and_reopens_after_current_process_exits() {
        let args = launch_args(4242);
        assert_eq!(
            args,
            [
                "/VERYSILENT",
                "/NORESTART",
                "/SP-",
                "/CLOSEAPPLICATIONS",
                "/WAITPID=4242",
                "/RELAUNCH=1",
            ]
        );
    }

    #[test]
    fn clear_installer_file_removes_cached_file_and_ignores_missing() {
        let path = std::env::temp_dir().join(format!(
            "homecraft-update-test-{}.tmp",
            std::process::id()
        ));
        fs::write(&path, b"setup").unwrap();
        clear_installer_file(path.clone());
        assert!(!path.exists());
        clear_installer_file(path);
    }
}
