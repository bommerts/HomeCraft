//! Optional DWG exchange with the installed ODA converter. A conversion
//! owns its directories and child process until the result is read back.
#![deny(unsafe_op_in_unsafe_fn)]

use crate::*;
use std::cell::Cell;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_PATH: usize = 260;
const MAX_DWG: u64 = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(180);

fn program_files(id: i32) -> Option<PathBuf> {
    let mut root = [0u16; MAX_PATH];
    // SAFETY: no owner or token. The shell writes at most MAX_PATH units.
    if unsafe {
        SHGetFolderPathW(
            null_mut(),
            id,
            null_mut(),
            SHGFP_TYPE_CURRENT as u32,
            root.as_mut_ptr(),
        )
    } < 0
    {
        return None;
    }
    let root = PathBuf::from(OsString::from_wide(wide_content(&root)));
    root.is_absolute().then_some(root)
}

fn native_path(path: &Path) -> Option<DrawingPath> {
    let units: Vec<_> = path.as_os_str().encode_wide().collect();
    DrawingPath::new(&units)
}

fn converter_under(root: &Path) -> Option<DrawingPath> {
    let entries = fs::read_dir(root.join("ODA")).ok()?;
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            if !name
                .as_encoded_bytes()
                .get(..b"ODAFileConverter".len())?
                .eq_ignore_ascii_case(b"ODAFileConverter")
            {
                return None;
            }
            let path = entry.path().join("ODAFileConverter.exe");
            let program = native_path(&path)?;
            (program.units().len() < MAX_PATH && path.is_file()).then_some(program)
        })
        .max_by(|a, b| {
            // SAFETY: both paths are owned, terminated, read-only strings.
            unsafe { _wcsicmp(a.as_ptr(), b.as_ptr()) }.cmp(&0)
        })
}

/// Search the standard Program Files directories in the original order.
/// Never try the source drawing's directory or the process search path.
pub fn installed_converter() -> Option<DrawingPath> {
    [38, 42]
        .into_iter()
        .filter_map(program_files)
        .find_map(|root| converter_under(&root))
}

/// # Safety
/// The C caller supplies writable storage for MAX_PATH wide characters.
#[no_mangle]
pub unsafe extern "C" fn find_converter(exe: *mut u16) -> bool {
    if exe.is_null() {
        return false;
    }
    let found = installed_converter();
    let path = found.as_ref().map_or(&[][..], DrawingPath::units);
    // SAFETY: the result fits together with the terminator, and the
    // search has completed before we touch the caller's output buffer.
    unsafe {
        exe.copy_from_nonoverlapping(path.as_ptr(), path.len());
        exe.add(path.len()).write(0);
    }
    found.is_some()
}

fn directory_is_local(path: &Path) -> bool {
    const REPARSE_POINT: u32 = 0x400;
    fs::symlink_metadata(path)
        .is_ok_and(|info| info.is_dir() && info.file_attributes() & REPARSE_POINT == 0)
}

fn fresh_folder() -> Option<PathBuf> {
    let mut guid = _GUID::default();
    let mut id = [0u16; 40];
    // SAFETY: both native outputs are local and the size is in wide units.
    if unsafe { CoCreateGuid(&mut guid) } < 0
        || unsafe { StringFromGUID2(&guid, id.as_mut_ptr(), id.len() as i32) } == 0
    {
        return None;
    }
    let mut name = OsString::from("OpenArchitect-");
    name.push(OsString::from_wide(wide_content(&id)));
    let base = std::env::temp_dir();
    base.is_absolute().then(|| base.join(name))
}

struct ExchangeFolder {
    root: PathBuf,
    input: Option<PathBuf>,
    output: Option<PathBuf>,
}

impl ExchangeFolder {
    fn create() -> Option<Self> {
        let root = fresh_folder()?;
        fs::create_dir(&root).ok()?;
        let mut folder = Self {
            root,
            input: None,
            output: None,
        };
        folder.input = Some(folder.add_directory("in")?);
        folder.output = Some(folder.add_directory("out")?);
        Some(folder)
    }

    fn add_directory(&self, name: &str) -> Option<PathBuf> {
        let path = self.root.join(name);
        fs::create_dir(&path).ok()?;
        Some(path)
    }

    fn paths(&self, direction: Direction) -> Option<ExchangePaths> {
        let input = self.input.as_ref()?;
        let output = self.output.as_ref()?;
        let (source, result) = match direction {
            Direction::Import => ("drawing.dwg", "drawing.dxf"),
            Direction::Export(_) => ("drawing.dxf", "drawing.dwg"),
        };
        Some(ExchangePaths {
            input: native_path(input)?,
            output: native_path(output)?,
            source: native_path(&input.join(source))?,
            result: native_path(&output.join(result))?,
        })
    }
}

impl Drop for ExchangeFolder {
    fn drop(&mut self) {
        // Only remove files in the two directories we created. Never
        // traverse nested folders or follow a replacement junction.
        if !directory_is_local(&self.root) {
            return;
        }
        for child in [&self.input, &self.output].into_iter().flatten() {
            if !directory_is_local(child) {
                continue;
            }
            if let Ok(entries) = fs::read_dir(child) {
                for entry in entries.flatten() {
                    if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
            let _ = fs::remove_dir(child);
        }
        let _ = fs::remove_dir(&self.root);
    }
}

struct ExchangePaths {
    input: DrawingPath,
    output: DrawingPath,
    source: DrawingPath,
    result: DrawingPath,
}

#[derive(Clone, Copy)]
enum Direction {
    Import,
    Export(&'static str),
}

impl Direction {
    fn export(options: PlanRef) -> Self {
        let version = options.text(c"dwgVersion").to_bytes();
        Self::Export(
            ["ACAD2013", "ACAD2010", "ACAD2007", "ACAD2004", "ACAD2000"]
                .into_iter()
                .find(|s| version == s.as_bytes())
                .unwrap_or("ACAD2018"),
        )
    }

    fn command(self, exe: &DrawingPath, paths: &ExchangePaths) -> Option<Vec<u16>> {
        let mut buf = Vec::new();
        for path in [exe, &paths.input, &paths.output] {
            // These are file and directory names, each without a trailing
            // separator. Retain unpaired UTF-16 units and spaces exactly.
            if path.is_empty() || path.units().contains(&34) || path.units().last() == Some(&92) {
                return None;
            }
            buf.push(34);
            buf.extend_from_slice(path.units());
            buf.extend_from_slice(&[34, 32]);
        }
        let suffix = match self {
            Self::Import => "ACAD2018 DXF 0 1 *.DWG".to_owned(),
            Self::Export(version) => format!("{version} DWG 0 1 *.DXF"),
        };
        buf.extend(suffix.encode_utf16());
        buf.push(0);
        (buf.len() <= 32767).then_some(buf)
    }
}

fn conversion_job() -> Option<OwnedHandle> {
    // SAFETY: no name, security descriptor, or inherited handle.
    let raw = unsafe { CreateJobObjectW(null_mut(), null_mut()) };
    if raw.is_null() {
        return None;
    }
    // SAFETY: a successful creation transfers one owned kernel handle.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    // SAFETY: all fields are numeric, pointer-sized limits or integer
    // unions. Windows requires zeroes for every unused limit.
    let mut info = unsafe { zeroed::<_JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() };
    const KILL_ON_JOB_CLOSE: u32 = 0x2000;
    info.BasicLimitInformation.LimitFlags = KILL_ON_JOB_CLOSE;
    // SAFETY: the job is open and the size describes this exact structure.
    let set = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw mut info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    };
    (set != 0).then_some(job)
}

struct Converter {
    process: OwnedHandle,
    _job: OwnedHandle,
    finished: bool,
}

impl Converter {
    fn start(exe: &DrawingPath, paths: &ExchangePaths, direction: Direction) -> Option<Self> {
        let mut command = direction.command(exe, paths)?;
        let job = conversion_job()?;
        let mut startup = _STARTUPINFOW {
            cb: size_of::<_STARTUPINFOW>() as u32,
            dwFlags: 1,
            wShowWindow: 0,
            ..Default::default()
        };
        let mut handles = _PROCESS_INFORMATION::default();
        const NO_WINDOW: u32 = 0x0800_0000;
        const SUSPENDED: u32 = 4;
        // SAFETY: both names are terminated, command is a mutable owned
        // buffer, and both output records live until CreateProcessW returns.
        if unsafe {
            CreateProcessW(
                exe.as_ptr(),
                command.as_mut_ptr(),
                null_mut(),
                null_mut(),
                0,
                NO_WINDOW | SUSPENDED,
                null_mut(),
                paths.output.as_ptr(),
                &mut startup,
                &mut handles,
            )
        } == 0
        {
            return None;
        }
        // SAFETY: both handles were transferred on success. The primary
        // thread handle is only needed up to ResumeThread.
        let (process, thread) = unsafe {
            (
                OwnedHandle::from_raw_handle(handles.hProcess),
                OwnedHandle::from_raw_handle(handles.hThread),
            )
        };
        let child = Self {
            process,
            _job: job,
            finished: false,
        };
        // SAFETY: we own all handles and the process is still suspended.
        // If either call fails, Drop also covers an unassigned process.
        if unsafe {
            AssignProcessToJobObject(child._job.as_raw_handle(), child.process.as_raw_handle())
        } == 0
            || unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX
        {
            return None;
        }
        Some(child)
    }

    /// # Safety
    /// Only wait on the UI thread, with no live editor borrows. Both
    /// PeekMessageW and DispatchMessageW can invoke window procedures.
    unsafe fn wait(mut self) -> bool {
        let start = Instant::now();
        let mut handle = self.process.as_raw_handle();
        loop {
            let Some(remaining) = TIMEOUT.checked_sub(start.elapsed()) else {
                return false;
            };
            const PAINT_OR_KEY: u32 = 32 | 1;
            // SAFETY: a single owned handle, valid until the wait ends.
            match unsafe {
                MsgWaitForMultipleObjects(
                    1,
                    &mut handle,
                    0,
                    remaining.as_millis() as u32,
                    PAINT_OR_KEY,
                )
            } {
                0 => {
                    self.finished = true;
                    return true;
                }
                1 => {}
                _ => return false,
            }
            const WM_PAINT: u32 = 15;
            const WM_QUIT: u32 = 18;
            const WM_KEYDOWN: u32 = 256;
            const WM_KEYLAST: u32 = 265;
            for (lo, hi) in [(WM_PAINT, WM_PAINT), (WM_KEYDOWN, WM_KEYLAST)] {
                let mut msg = tagMSG::default();
                // SAFETY: the editor thread provides local writable MSG
                // storage and permits reentry. Don't run queued commands.
                while unsafe { PeekMessageW(&mut msg, null_mut(), lo, hi, 1) } != 0 {
                    match msg.message {
                        WM_QUIT => {
                            // SAFETY: preserve the code on the same message queue.
                            unsafe { PostQuitMessage(msg.wParam as i32) };
                            return false;
                        }
                        WM_KEYDOWN if msg.wParam == 27 => return false,
                        WM_PAINT => {
                            // SAFETY: synchronous dispatch of the retrieved paint.
                            unsafe { DispatchMessageW(&mut msg) };
                        }
                        _ => {}
                    }
                    if start.elapsed() >= TIMEOUT {
                        return false;
                    }
                }
            }
        }
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        if !self.finished {
            // SAFETY: only our own process is still pending. This also
            // covers cancellation before it could be placed in the job.
            unsafe {
                TerminateProcess(self.process.as_raw_handle(), 1);
                WaitForSingleObject(self.process.as_raw_handle(), 5000);
            }
        }
        // Closing the job also ends any converter subprocesses.
    }
}

fn copy_dwg(source: &DrawingPath, dest: &DrawingPath) -> bool {
    let Ok(mut input) = File::open(OsString::from_wide(source.units())) else {
        return false;
    };
    let Ok(info) = input.metadata() else {
        return false;
    };
    let size = info.len();
    if !info.is_file() || !(7..=MAX_DWG).contains(&size) {
        return false;
    }
    let mut header = [0u8; 6];
    if input.read_exact(&mut header).is_err()
        || !header.starts_with(b"AC10")
        || !header[4..].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    let Some(output) = StagedFile::create(dest) else {
        return false;
    };
    output.write_with(|out| {
        out.bytes(&header);
        let mut left = size - header.len() as u64;
        let mut buffer = [0u8; 16 * 1024];
        while left > 0 && out.ok() {
            let n = left.min(buffer.len() as u64) as usize;
            let bytes = &mut buffer[..n];
            if input.read_exact(bytes).is_err() {
                return false;
            }
            out.bytes(bytes);
            left -= n as u64;
        }
        left == 0
    })
}

thread_local! {
    static CONVERTING: Cell<bool> = const {Cell::new(false)};
}

fn during_conversion<T>(run: impl FnOnce() -> Option<T>) -> Option<T> {
    if !on_editor_thread() || CONVERTING.get() {
        return None;
    }
    scoped_value(&CONVERTING, true, run)
}

/// # Safety
/// The editor thread must allow paint callbacks. No plan borrow, dialog
/// state borrow or borrowed native option may span the wait.
unsafe fn exchange<T>(
    exe: &DrawingPath,
    direction: Direction,
    prepare: impl FnOnce(&DrawingPath) -> bool,
    finish: impl FnOnce(&DrawingPath) -> Option<T>,
) -> Option<T> {
    if exe.is_empty() {
        return None;
    }
    during_conversion(|| {
        let folder = ExchangeFolder::create()?;
        let paths = folder.paths(direction)?;
        if !prepare(&paths.source) {
            return None;
        }
        let child = Converter::start(exe, &paths, direction)?;
        // SAFETY: preparation has ended. The editor permits message dispatch.
        if !unsafe { child.wait() } {
            return None;
        }
        // The job has closed before we read or remove any converted files.
        finish(&paths.result)
    })
}

/// # Safety
/// Invoke the selected converter on the editor thread without any
/// outstanding editor borrows. The file is read before dispatching paints.
pub(crate) unsafe fn decode_dwg(exe: &DrawingPath, path: &DrawingPath) -> Option<DecodedDxf> {
    if path.is_empty() {
        return None;
    }
    // SAFETY: the filenames live independently of the open document.
    unsafe {
        exchange(
            exe,
            Direction::Import,
            |source| copy_dwg(path, source),
            |result| DecodedDxf::read(result.units()),
        )
    }
}

/// # Safety
/// Write the live drawing with private export settings. The caller must
/// allow the converter to dispatch paint callbacks on the editor thread.
pub(crate) unsafe fn encode_dwg(
    exe: &DrawingPath,
    path: &DrawingPath,
    options: &mut json::Owned,
) -> bool {
    if path.is_empty() || !on_editor_thread() {
        return false;
    }
    let direction = Direction::export(options.view());
    let prepare = |source: &DrawingPath| {
        // SAFETY: settings are detached from the active drawing, and the
        // source path is private to this conversion.
        if options.view().flag(c"model") {
            unsafe { save_model(source.as_ptr(), options.as_mut_ptr()) }
        } else {
            unsafe { write_dxf_file(source, options.view()) }
        }
    };
    // SAFETY: the closure finishes reading the plan before the wait.
    unsafe {
        exchange(exe, direction, prepare, |result| {
            copy_dwg(result, path).then_some(())
        })
    }
    .is_some()
}

/// # Safety
/// The editor supplies terminated paths and allows paint callbacks.
/// Release the returned drawing once with free_dxf.
#[no_mangle]
pub unsafe extern "C" fn read_dwg(exe: *mut u16, path: *mut u16) -> *mut DxfFile {
    if !on_editor_thread() {
        return null_mut();
    }
    // SAFETY: copy both names before any callbacks or process creation.
    let (Some(exe), Some(path)) = (unsafe {
        (
            DrawingPath::from_native(exe),
            DrawingPath::from_native(path),
        )
    }) else {
        return null_mut();
    };
    unsafe { decode_dwg(&exe, &path) }.map_or(null_mut(), DecodedDxf::into_native)
}

/// # Safety
/// The editor supplies terminated paths and live options or null. It
/// allows synchronous export and paint callbacks on its owning thread.
#[no_mangle]
pub unsafe extern "C" fn save_dwg(exe: *mut u16, path: *mut u16, options: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    // SAFETY: detach all native inputs before any editor operation.
    let (Some(exe), Some(path)) = (unsafe {
        (
            DrawingPath::from_native(exe),
            DrawingPath::from_native(path),
        )
    }) else {
        return false;
    };
    let mut options = unsafe { PlanRef::from_raw(options) }
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    unsafe { encode_dwg(&exe, &path, &mut options) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing(s: &str) -> DrawingPath {
        DrawingPath::new(&s.encode_utf16().collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn converter_arguments_keep_spaces_and_allow_only_the_original_versions() {
        let paths = ExchangePaths {
            input: drawing(r"C:\Path with spaces\in"),
            output: drawing(r"C:\Path with spaces\out"),
            source: DrawingPath::default(),
            result: DrawingPath::default(),
        };
        let exe = drawing(r"C:\Program Files\ODA\Converter.exe");
        for requested in [
            "ACAD2018",
            "ACAD2013",
            "ACAD2010",
            "ACAD2007",
            "ACAD2004",
            "ACAD2000",
            "older 0 0",
        ] {
            let mut options = json::Owned::empty_object();
            options
                .edit()
                .set_text(c"dwgVersion", &std::ffi::CString::new(requested).unwrap());
            let expected = if requested == "older 0 0" {
                "ACAD2018"
            } else {
                requested
            };
            let command = Direction::export(options.view())
                .command(&exe, &paths)
                .unwrap();
            assert_eq!(command.last(), Some(&0));
            let text = String::from_utf16(wide_content(&command)).unwrap();
            assert_eq!(
                text,
                format!(
                    r#""C:\Program Files\ODA\Converter.exe" "C:\Path with spaces\in" "C:\Path with spaces\out" {expected} DWG 0 1 *.DXF"#
                )
            );
        }
        let import = Direction::Import.command(&exe, &paths).unwrap();
        assert!(String::from_utf16(wide_content(&import))
            .unwrap()
            .ends_with(" ACAD2018 DXF 0 1 *.DWG"));
        assert!(Direction::Import
            .command(&drawing("bad\"name"), &paths)
            .is_none());
        assert!(Direction::Import
            .command(&drawing("bad\\"), &paths)
            .is_none());
    }

    #[test]
    fn conversion_is_editor_only_and_nested_paints_cannot_start_another() {
        assert_eq!(during_conversion(|| Some(1)), None);
        with_test_editor(|| {
            let result = during_conversion(|| {
                assert_eq!(during_conversion(|| Some(42)), None);
                None::<u8>
            });
            assert!(result.is_none());
            assert_eq!(during_conversion(|| Some(3)), Some(3));
        });
    }

    #[test]
    fn failed_dwg_reads_preserve_existing_files_and_drop_the_working_folder() {
        let area = ExchangeFolder::create().unwrap();
        let root = area.root.clone();
        let paths = area.paths(Direction::Import).unwrap();
        let input = area.input.as_ref().unwrap().join("drawing.dwg");
        let output = area.output.as_ref().unwrap().join("drawing.dxf");
        fs::write(&output, b"keep").unwrap();
        for bytes in [&b"AC1032"[..], b"AC10x0bad", b"AC103?bad", b"XY1092bad"] {
            fs::write(&input, bytes).unwrap();
            assert!(!copy_dwg(&paths.source, &paths.result));
            assert_eq!(fs::read(&output).unwrap(), b"keep");
        }
        let mut sample = vec![33; 32773];
        sample[..6].copy_from_slice(b"AC1032");
        fs::write(&input, &sample).unwrap();
        assert!(copy_dwg(&paths.source, &paths.result));
        assert_eq!(fs::read(&output).unwrap(), sample);
        File::options()
            .write(true)
            .open(&input)
            .unwrap()
            .set_len(MAX_DWG + 1)
            .unwrap();
        assert!(!copy_dwg(&paths.source, &paths.result));
        assert_eq!(fs::read(&output).unwrap(), sample);
        std::mem::drop(area);
        assert!(!root.exists());
    }

    #[test]
    fn converter_search_requires_an_installation_and_preserves_version_order() {
        let area = ExchangeFolder::create().unwrap();
        let root = area.input.as_deref().unwrap();
        let folder = root.join("ODA");
        fs::create_dir(&folder).unwrap();
        assert!(converter_under(root).is_none());
        let mut versions = Vec::new();
        for name in [
            "ODAFileConverter 2024",
            "odafileconverter 2025",
            "Unrelated",
        ] {
            let dir = folder.join(name);
            fs::create_dir(&dir).unwrap();
            let exe = dir.join("ODAFileConverter.exe");
            File::create(&exe).unwrap();
            versions.push(exe);
        }
        assert_eq!(
            OsString::from_wide(converter_under(root).unwrap().units()),
            versions[1].as_os_str()
        );
        for path in versions {
            fs::remove_file(&path).unwrap();
            fs::remove_dir(path.parent().unwrap()).unwrap();
        }
        fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn conversion_cleanup_ignores_nested_directories() {
        let area = ExchangeFolder::create().unwrap();
        let root = area.root.clone();
        let input = area.input.as_ref().unwrap().clone();
        let nested = input.join("other");
        let file = nested.join("keep");
        fs::create_dir(&nested).unwrap();
        fs::write(&file, b"keep").unwrap();
        fs::write(input.join("temporary"), b"temporary").unwrap();
        std::mem::drop(area);
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        assert!(!input.join("temporary").exists());
        fs::remove_file(file).unwrap();
        fs::remove_dir(nested).unwrap();
        fs::remove_dir(input).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
