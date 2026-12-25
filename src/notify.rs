//! The load-time entry: watch for the title image and hand it to
//! [`crate::rsg_account`] on a worker thread, never from the loader
//! notification callback itself.

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::{image, rsg_account};

type Handle = *mut c_void;

const STD_ERROR_HANDLE: u32 = -12i32 as u32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OutputDebugStringA(text: *const u8);
    fn GetStdHandle(which: u32) -> Handle;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
    fn WriteFile(
        handle: Handle,
        data: *const u8,
        len: u32,
        written: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn CreateThread(
        attributes: *mut c_void,
        stack_size: usize,
        start: Option<Worker>,
        parameter: *mut c_void,
        flags: u32,
        thread_id: *mut u32,
    ) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn Sleep(milliseconds: u32);
}

type Worker = unsafe extern "system" fn(*mut c_void) -> u32;

#[allow(dead_code)] // the fields document the loader's record; only dll_base is read
#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *const u16,
}

#[allow(dead_code)]
#[repr(C)]
struct LdrDllNotificationData {
    flags: u32,
    full_dll_name: *const UnicodeString,
    base_dll_name: *const UnicodeString,
    dll_base: *mut c_void,
    size_of_image: u32,
}

const LDR_DLL_NOTIFICATION_REASON_LOADED: u32 = 1;

type Notification = unsafe extern "system" fn(u32, *const LdrDllNotificationData, *mut c_void);
type Register =
    unsafe extern "system" fn(u32, Option<Notification>, *mut c_void, *mut *mut c_void) -> i32;

const NTDLL: [u16; 10] = wide("ntdll.dll");
const REGISTER_NAME: &[u8] = b"LdrRegisterDllNotification\0";

/// `LdrRegisterDllNotification` is exported by ntdll but absent from the
/// SDK's import library, so it is resolved by name at load time.
fn register_function() -> Option<Register> {
    // SAFETY: ntdll is always loaded and the name is NUL-terminated.
    unsafe {
        let module = GetModuleHandleW(NTDLL.as_ptr());
        if module.is_null() {
            return None;
        }
        let address = GetProcAddress(module, REGISTER_NAME.as_ptr());
        if address.is_null() {
            None
        } else {
            Some(core::mem::transmute::<*mut c_void, Register>(address))
        }
    }
}

const fn wide<const N: usize>(text: &str) -> [u16; N] {
    let bytes = text.as_bytes();
    let mut units = [0u16; N];
    let mut i = 0;
    while i < bytes.len() {
        units[i] = bytes[i] as u16;
        i += 1;
    }
    units
}

/// Base of a matching title image waiting for the installer thread;
/// 0 = none seen yet. Written by the loader notification callback (its
/// only side effect) and by `init` for an already-mapped title.
static PENDING_TITLE: AtomicUsize = AtomicUsize::new(0);
static WORKER_STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the installer thread once; false when it could not be created.
fn start_worker() -> bool {
    if WORKER_STARTED.swap(true, Ordering::AcqRel) {
        return true;
    }
    // SAFETY: the worker needs no parameter and runs for the process's life.
    let thread = unsafe {
        CreateThread(ptr::null_mut(), 0, Some(install_worker), ptr::null_mut(), 0, ptr::null_mut())
    };
    if thread.is_null() {
        WORKER_STARTED.store(false, Ordering::Release);
        return false;
    }
    // SAFETY: a handle just returned by CreateThread; closing it does not
    // stop the thread, which the loader keeps running.
    unsafe {
        CloseHandle(thread);
    }
    true
}

/// Waits for a matching title base, then installs the patches off the
/// loader path and exits. Polling at 10 ms keeps the notification
/// callback free of any call into another module (see [`notification`]);
/// if the title never loads the thread simply keeps polling, which costs
/// a 100 Hz wakeup in a process that is about to run the title anyway.
unsafe extern "system" fn install_worker(_parameter: *mut c_void) -> u32 {
    loop {
        let base = PENDING_TITLE.load(Ordering::Acquire);
        if base != 0 {
            rsg_account::install_once(base);
            return 0;
        }
        // SAFETY: a constant duration; no pointer involved.
        unsafe {
            Sleep(10);
        }
    }
}

/// CRT constructor: runs when the runner loads this DLL from `mods`.
///
/// # Safety
/// Called by the C runtime during DLL initialization, under the loader lock.
pub unsafe extern "C" fn init() {
    let Some(register) = register_function() else {
        say("RSG Account: loader notifications unavailable; no patches installed.");
        return;
    };
    let mut cookie = ptr::null_mut();
    // SAFETY: registration is process-wide and the callback is 'static.
    let status = unsafe { register(0, Some(notification), ptr::null_mut(), &mut cookie) };
    if status < 0 {
        say("RSG Account: loader notifications unavailable; no patches installed.");
        return;
    }
    // Installation runs on the worker thread, outside the loader lock;
    // this constructor only hands it bases to install.
    if !start_worker() {
        say("RSG Account: could not start installer thread; no patches installed.");
        return;
    }
    // A host that loads mods after the title is already mapped: check now.
    if let Some(base) = image::matching_title_image() {
        PENDING_TITLE.store(base, Ordering::Release);
    }
}

/// Loader notification callback. Microsoft warns that it is unsafe for
/// this callback to call functions in any other module: it runs before
/// dynamic linking of the loaded DLL takes place, under the loader lock.
/// So it only does this module's own work — reads the image bytes and
/// records a matching base for the installer thread, which does the
/// patching and logging later, off the loader path.
unsafe extern "system" fn notification(
    reason: u32,
    data: *const LdrDllNotificationData,
    _context: *mut c_void,
) {
    if reason != LDR_DLL_NOTIFICATION_REASON_LOADED || data.is_null() {
        return;
    }
    // SAFETY: the loader passes a valid record for the duration of the call.
    let base = unsafe { (*data).dll_base } as usize;
    if image::matches_title(base) {
        PENDING_TITLE.store(base, Ordering::Release);
    }
}

/// Writes one fixed message to the debugger and to stderr, without
/// allocating (this can run under the loader lock).
pub fn say(message: &'static str) {
    let mut text = [0u8; 128];
    let len = message.len().min(text.len() - 1);
    text[..len].copy_from_slice(&message.as_bytes()[..len]);
    // SAFETY: `text` is NUL-terminated; the handle is checked before use.
    unsafe {
        OutputDebugStringA(text.as_ptr());
        let handle = GetStdHandle(STD_ERROR_HANDLE);
        if !handle.is_null() && handle as isize != -1 {
            let mut written = 0u32;
            WriteFile(
                handle,
                message.as_ptr(),
                message.len() as u32,
                &mut written,
                ptr::null_mut(),
            );
            WriteFile(handle, b"\n".as_ptr(), 1, &mut written, ptr::null_mut());
        }
    }
}
