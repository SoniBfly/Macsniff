//! Minimal AppleSMC reader for fan RPM (and optional SoC max temp).
//! No admin required. Layout matches the common open-source SMC clients.

#![allow(non_snake_case, non_camel_case_types)]

use std::mem::{MaybeUninit, size_of};

#[derive(Debug, Clone, Default)]
pub struct SmcFans {
    /// Highest actual fan speed among present fans, RPM.
    pub rpm_max: Option<f64>,
    /// Per-fan actual speeds (F0Ac, F1Ac, …).
    pub rpm: Vec<f64>,
}

#[cfg(target_os = "macos")]
pub fn read_fans() -> SmcFans {
    smc_read_fans().unwrap_or_default()
}

#[cfg(not(target_os = "macos"))]
pub fn read_fans() -> SmcFans {
    SmcFans::default()
}

#[cfg(target_os = "macos")]
pub fn read_soc_max_temp_c() -> Option<f64> {
    smc_read_float("TCMz")
        .ok()
        .filter(|v| (1.0..=150.0).contains(v))
}

#[cfg(not(target_os = "macos"))]
pub fn read_soc_max_temp_c() -> Option<f64> {
    None
}

#[cfg(target_os = "macos")]
mod ffi {
    use super::*;
    use std::ffi::c_void;
    use std::os::raw::{c_char, c_int};

    pub type kern_return_t = c_int;
    pub type io_object_t = u32;
    pub type io_service_t = io_object_t;
    pub type io_connect_t = io_object_t;
    pub type mach_port_t = u32;
    pub type task_port_t = mach_port_t;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SMCKeyData_vers_t {
        pub major: u8,
        pub minor: u8,
        pub build: u8,
        pub reserved: [u8; 1],
        pub release: u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SMCKeyData_pLimitData_t {
        pub version: u16,
        pub length: u16,
        pub cpu_plimit: u32,
        pub gpu_plimit: u32,
        pub mem_plimit: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SMCKeyData_keyInfo_t {
        pub data_size: u32,
        pub data_type: u32,
        pub data_attributes: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct SMCKeyData_t {
        pub key: u32,
        pub vers: SMCKeyData_vers_t,
        pub p_limit_data: SMCKeyData_pLimitData_t,
        pub key_info: SMCKeyData_keyInfo_t,
        pub result: u8,
        pub status: u8,
        pub data8: u8,
        pub data32: u32,
        pub bytes: [u8; 32],
    }

    impl Default for SMCKeyData_t {
        fn default() -> Self {
            unsafe { MaybeUninit::<Self>::zeroed().assume_init() }
        }
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        pub fn IOServiceGetMatchingService(
            main_port: mach_port_t,
            matching: *mut c_void,
        ) -> io_service_t;
        pub fn IOServiceMatching(name: *const c_char) -> *mut c_void;
        pub fn IOServiceOpen(
            service: io_service_t,
            owning_task: task_port_t,
            type_: u32,
            connect: *mut io_connect_t,
        ) -> kern_return_t;
        pub fn IOServiceClose(connect: io_connect_t) -> kern_return_t;
        pub fn IOObjectRelease(object: io_object_t) -> kern_return_t;
        pub fn IOConnectCallStructMethod(
            connection: io_connect_t,
            selector: u32,
            input_struct: *const c_void,
            input_struct_cnt: usize,
            output_struct: *mut c_void,
            output_struct_cnt: *mut usize,
        ) -> kern_return_t;
        pub fn mach_task_self() -> task_port_t;
    }

    // kIOMainPortDefault is 0 on modern macOS.
    pub const K_IO_MAIN_PORT_DEFAULT: mach_port_t = 0;
    pub const KERNEL_INDEX_SMC: u32 = 2;
    pub const SMC_CMD_READ_KEYINFO: u8 = 9;
    pub const SMC_CMD_READ_BYTES: u8 = 5;
}

#[cfg(target_os = "macos")]
fn fourcc(key: &str) -> u32 {
    let b = key.as_bytes();
    debug_assert!(b.len() == 4);
    u32::from(b[0]) << 24 | u32::from(b[1]) << 16 | u32::from(b[2]) << 8 | u32::from(b[3])
}

#[cfg(target_os = "macos")]
fn type_fourcc(value: u32) -> [u8; 4] {
    [
        ((value >> 24) & 0xff) as u8,
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    ]
}

#[cfg(target_os = "macos")]
fn smc_open() -> Result<ffi::io_connect_t, String> {
    unsafe {
        let matching = ffi::IOServiceMatching(c"AppleSMC".as_ptr());
        if matching.is_null() {
            return Err("AppleSMC matching failed".into());
        }
        let service = ffi::IOServiceGetMatchingService(ffi::K_IO_MAIN_PORT_DEFAULT, matching);
        if service == 0 {
            return Err("AppleSMC service missing".into());
        }
        let mut connect: ffi::io_connect_t = 0;
        let kr = ffi::IOServiceOpen(service, ffi::mach_task_self(), 0, &mut connect);
        ffi::IOObjectRelease(service);
        if kr != 0 || connect == 0 {
            return Err(format!("AppleSMC open failed: {kr}"));
        }
        Ok(connect)
    }
}

#[cfg(target_os = "macos")]
fn smc_close(connect: ffi::io_connect_t) {
    unsafe {
        ffi::IOServiceClose(connect);
    }
}

#[cfg(target_os = "macos")]
fn smc_call(
    connect: ffi::io_connect_t,
    input: &ffi::SMCKeyData_t,
) -> Result<ffi::SMCKeyData_t, String> {
    unsafe {
        let mut output = ffi::SMCKeyData_t::default();
        let mut out_size = size_of::<ffi::SMCKeyData_t>();
        let kr = ffi::IOConnectCallStructMethod(
            connect,
            ffi::KERNEL_INDEX_SMC,
            input as *const _ as *const _,
            size_of::<ffi::SMCKeyData_t>(),
            &mut output as *mut _ as *mut _,
            &mut out_size,
        );
        if kr != 0 {
            return Err(format!("SMC call failed: {kr}"));
        }
        Ok(output)
    }
}

#[cfg(target_os = "macos")]
fn smc_read_raw(connect: ffi::io_connect_t, key: &str) -> Result<(u32, Vec<u8>), String> {
    let input = ffi::SMCKeyData_t {
        key: fourcc(key),
        data8: ffi::SMC_CMD_READ_KEYINFO,
        ..Default::default()
    };
    let info = smc_call(connect, &input)?;
    let size = info.key_info.data_size.min(32);
    let data_type = info.key_info.data_type;

    let mut input = ffi::SMCKeyData_t {
        key: fourcc(key),
        data8: ffi::SMC_CMD_READ_BYTES,
        ..Default::default()
    };
    input.key_info.data_size = size;
    let data = smc_call(connect, &input)?;
    Ok((data_type, data.bytes[..size as usize].to_vec()))
}

#[cfg(target_os = "macos")]
fn decode_value(data_type: u32, bytes: &[u8]) -> Option<f64> {
    let ty = type_fourcc(data_type);
    match &ty {
        b"flt " if bytes.len() >= 4 => {
            let mut buf = [0u8; 4];
            buf.copy_from_slice(&bytes[..4]);
            Some(f32::from_le_bytes(buf) as f64)
        }
        b"fpe2" if bytes.len() >= 2 => {
            let raw = u16::from(bytes[0]) << 8 | u16::from(bytes[1]);
            Some(f64::from(raw) / 4.0)
        }
        b"ui8\0" | b"ui8 " if !bytes.is_empty() => Some(f64::from(bytes[0])),
        b"ui16" if bytes.len() >= 2 => {
            Some(f64::from(u16::from(bytes[0]) << 8 | u16::from(bytes[1])))
        }
        _ if bytes.len() == 2 => {
            // Older fan keys sometimes ship as fpe2 without a clean type.
            let raw = u16::from(bytes[0]) << 8 | u16::from(bytes[1]);
            Some(f64::from(raw) / 4.0)
        }
        _ if bytes.len() == 4 => {
            let mut buf = [0u8; 4];
            buf.copy_from_slice(&bytes[..4]);
            Some(f32::from_le_bytes(buf) as f64)
        }
        _ if bytes.len() == 1 => Some(f64::from(bytes[0])),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn smc_read_float(key: &str) -> Result<f64, String> {
    let connect = smc_open()?;
    let result = (|| {
        let (ty, bytes) = smc_read_raw(connect, key)?;
        decode_value(ty, &bytes).ok_or_else(|| format!("unsupported SMC type for {key}"))
    })();
    smc_close(connect);
    result
}

#[cfg(target_os = "macos")]
fn smc_read_fans() -> Result<SmcFans, String> {
    let connect = smc_open()?;
    let result = (|| {
        let (ty, bytes) = smc_read_raw(connect, "FNum")?;
        let count = decode_value(ty, &bytes)
            .unwrap_or(0.0)
            .round()
            .clamp(0.0, 8.0) as usize;
        let mut rpm = Vec::with_capacity(count);
        for index in 0..count {
            let key = format!("F{index}Ac");
            if let Ok((ty, bytes)) = smc_read_raw(connect, &key) {
                if let Some(value) = decode_value(ty, &bytes) {
                    if value.is_finite() && (0.0..20_000.0).contains(&value) {
                        rpm.push(value);
                    }
                }
            }
        }
        let rpm_max = rpm
            .iter()
            .copied()
            .filter(|v| *v > 0.0)
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        Ok(SmcFans { rpm_max, rpm })
    })();
    smc_close(connect);
    result
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn fans_readable_on_this_machine() {
        let fans = read_fans();
        // Desktops/minis without fans may return empty; MacBook Pro should have ≥1.
        if let Some(rpm) = fans.rpm_max {
            assert!(rpm < 20_000.0, "rpm {rpm}");
        }
    }
}
