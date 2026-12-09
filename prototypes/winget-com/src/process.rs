//! The rights this process runs with, and a way to run this program again with fewer.
//!
//! Windows gives each process an integrity level. A process started "as administrator" runs at
//! high integrity, an ordinary one at medium. `run_at_medium` starts this program again at
//! medium integrity from a high integrity process.

use std::ffi::c_void;
use std::io;
use std::mem::{size_of, size_of_val, zeroed};
use std::ptr::{null, null_mut};

use serde_json::{json, Value};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    CreateWellKnownSid, DuplicateTokenEx, GetLengthSid, GetSidSubAuthority,
    GetSidSubAuthorityCount, GetTokenInformation, SecurityImpersonation, SetTokenInformation,
    TokenElevation, TokenElevationType, TokenIntegrityLevel, TokenPrimary, WinMediumLabelSid,
    SID_AND_ATTRIBUTES, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE,
    TOKEN_ELEVATION, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess, OpenProcessToken,
    WaitForSingleObject, INFINITE, PROCESS_INFORMATION, STARTUPINFOW,
};

// From the Windows SDK (winnt.h).
const SE_GROUP_INTEGRITY: u32 = 0x20;
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;

/// The integrity level of this process and whether it runs elevated.
pub fn describe() -> Value {
    match facts() {
        Ok(facts) => facts,
        Err(error) => json!({ "error": error.to_string() }),
    }
}

fn facts() -> io::Result<Value> {
    let token = own_token(TOKEN_QUERY)?;
    let mut length = 0u32;

    // A TOKEN_MANDATORY_LABEL followed by the SID it points at. `u64` keeps it aligned.
    let mut label = [0u64; 16];
    // SAFETY: the buffer is as large as the size passed, and outlives the pointers read from it.
    let level = unsafe {
        check(GetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            label.as_mut_ptr().cast(),
            size_of_val(&label) as u32,
            &mut length,
        ))?;
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        // The level is the last number of the SID.
        let last = u32::from(*GetSidSubAuthorityCount(sid)) - 1;
        *GetSidSubAuthority(sid, last)
    };

    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut kind = 0i32;
    // SAFETY: each buffer has the size passed with it.
    unsafe {
        check(GetTokenInformation(
            token.0,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        ))?;
        check(GetTokenInformation(
            token.0,
            TokenElevationType,
            (&mut kind as *mut i32).cast(),
            size_of::<i32>() as u32,
            &mut length,
        ))?;
    }

    Ok(json!({
        "integrity": match level {
            0x1000 => "low",
            0x2000 => "medium",
            0x2100 => "medium plus",
            0x3000 => "high",
            0x4000 => "system",
            _ => "other",
        },
        "integrityLevel": format!("0x{level:04X}"),
        "elevated": elevation.TokenIsElevated != 0,
        // Whether Windows split the user's rights in two (UAC): "limited" and "full" are the two halves.
        "elevationType": match kind {
            1 => "default",
            2 => "full",
            3 => "limited",
            _ => "other",
        },
    }))
}

/// Starts this program again with `args` at medium integrity, waits, and returns its exit code.
///
/// The child keeps this process's user and groups. Only the integrity level changes.
pub fn run_at_medium(args: &[String]) -> io::Result<u32> {
    let own = own_token(TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ADJUST_DEFAULT | TOKEN_ASSIGN_PRIMARY)?;
    let mut token = Handle(null_mut());
    // The SID of the medium level (S-1-16-8192). 68 bytes hold any SID.
    let mut sid = [0u32; 17];
    let mut sid_size = size_of_val(&sid) as u32;
    // SAFETY: every pointer refers to a local that outlives the call, with its size passed along.
    unsafe {
        check(DuplicateTokenEx(
            own.0,
            MAXIMUM_ALLOWED,
            null(),
            SecurityImpersonation,
            TokenPrimary,
            &mut token.0,
        ))?;
        check(CreateWellKnownSid(
            WinMediumLabelSid,
            null_mut(),
            sid.as_mut_ptr().cast(),
            &mut sid_size,
        ))?;
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: sid.as_mut_ptr().cast(),
                Attributes: SE_GROUP_INTEGRITY,
            },
        };
        check(SetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            (&label as *const TOKEN_MANDATORY_LABEL).cast::<c_void>(),
            size_of::<TOKEN_MANDATORY_LABEL>() as u32 + GetLengthSid(sid.as_mut_ptr().cast()),
        ))?;
    }

    let mut command = Vec::new();
    quote(&std::env::current_exe()?.to_string_lossy(), &mut command);
    for arg in args {
        command.push(u16::from(b' '));
        quote(arg, &mut command);
    }
    command.push(0);

    // SAFETY: both structs are plain data that Windows accepts zeroed.
    let (mut startup, mut process): (STARTUPINFOW, PROCESS_INFORMATION) = unsafe { (zeroed(), zeroed()) };
    startup.cb = size_of::<STARTUPINFOW>() as u32;
    // SAFETY: `command` is a writable, NUL-terminated string; the structs live past the call.
    unsafe {
        check(CreateProcessAsUserW(
            token.0,
            null(),
            command.as_mut_ptr(),
            null(),
            null(),
            // The child writes to this process's output.
            1,
            0,
            null(),
            null(),
            &startup,
            &mut process,
        ))?;
    }
    let (child, _thread) = (Handle(process.hProcess), Handle(process.hThread));

    let mut code = 0u32;
    // SAFETY: `child` is the handle of the process just started.
    unsafe {
        WaitForSingleObject(child.0, INFINITE);
        check(GetExitCodeProcess(child.0, &mut code))?;
    }
    Ok(code)
}

/// Appends `arg` to a command line the way the C runtime reads one back.
fn quote(arg: &str, command: &mut Vec<u16>) {
    let quote_mark = u16::from(b'"');
    let backslash = u16::from(b'\\');
    command.push(quote_mark);
    // A run of backslashes counts double when a quote follows it.
    let mut backslashes = 0;
    for unit in arg.encode_utf16() {
        if unit == backslash {
            backslashes += 1;
        } else {
            if unit == quote_mark {
                command.extend(std::iter::repeat(backslash).take(backslashes + 1));
            }
            backslashes = 0;
        }
        command.push(unit);
    }
    command.extend(std::iter::repeat(backslash).take(backslashes));
    command.push(quote_mark);
}

/// A handle that closes itself.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this struct owns the handle.
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn own_token(access: u32) -> io::Result<Handle> {
    let mut token = Handle(null_mut());
    // SAFETY: `token.0` is a valid place for the new handle.
    unsafe { check(OpenProcessToken(GetCurrentProcess(), access, &mut token.0))? };
    Ok(token)
}

/// Turns a Windows BOOL into a result.
fn check(succeeded: i32) -> io::Result<()> {
    if succeeded == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
