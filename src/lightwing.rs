//! Lightwing's session-local port accepts only a PID and window number. The
//! authoritative list is still the Rust registry used for crash recovery.
use crate::ax::{cfstr, Cf};
use core_foundation_sys::data::{CFDataCreate, CFDataGetBytePtr, CFDataGetLength};
use core_foundation_sys::messageport::{
    kCFMessagePortSuccess, CFMessagePortCreateRemote, CFMessagePortSendRequest,
};
use core_foundation_sys::runloop::kCFRunLoopDefaultMode;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;
use std::{fs::File, ptr};

const PORT: &str = "local.lightwing.agents.v1";

pub fn running() -> bool {
    !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        "local.lightwing.Lightwing",
    ))
    .is_empty()
}

// The lock is released by closing its descriptor, including on early errors or
// crashes. Lightwing reads it non-blockingly and skips Safari during creation.
pub fn creating() -> Result<File, String> {
    let path = crate::browser::record().with_file_name("lightwing.lock");
    let open = || -> std::io::Result<File> {
        std::fs::create_dir_all(path.parent().unwrap())?;
        let file = File::options().create(true).append(true).open(path)?;
        file.lock()?;
        Ok(file)
    };
    open().map_err(|e| format!("Cannot protect agent window creation: {e}"))
}

pub fn register(pid: i32, id: u32) -> Result<(), String> {
    request(PORT, pid, id)
}

fn request(port_name: &str, pid: i32, id: u32) -> Result<(), String> {
    let message = format!("{pid} {id}");
    let name = cfstr(port_name);
    // CF objects returned by Create/Send are owned and released by Cf.
    unsafe {
        let port = Cf(CFMessagePortCreateRemote(ptr::null(), name.0.cast()).cast());
        if port.0.is_null() {
            return Err("Lightwing is running but its agent service is unavailable. Check Accessibility permission and retry open_browser_window.".into());
        }
        let data = Cf(CFDataCreate(ptr::null(), message.as_ptr(), message.len() as _).cast());
        let mut reply = ptr::null();
        let status = CFMessagePortSendRequest(
            port.0.cast_mut().cast(),
            1,
            data.0.cast(),
            0.5,
            2.0,
            kCFRunLoopDefaultMode,
            &mut reply,
        );
        let _reply = Cf(reply.cast());
        if status != kCFMessagePortSuccess
            || reply.is_null()
            || CFDataGetLength(reply) != 1
            || *CFDataGetBytePtr(reply) != 1
        {
            return Err(format!("Lightwing could not confirm the agent window is behind personal windows (status {status}). Retry open_browser_window."));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "run by Lightwing scripts/test-bridge.sh with an isolated Swift receiver"]
    fn swift_receiver() {
        let port = std::env::var("LIGHTWING_TEST_PORT").unwrap();
        assert!(port.starts_with("local.lightwing.test."));
        assert!(super::request(&port, 111, 2).is_err());
        super::request(&port, 111, 1).unwrap();
    }

    #[test]
    fn absent_receiver_fails_closed() {
        assert!(super::request("local.lightwing.no-such-test-port", 1, 1).is_err());
    }
}
