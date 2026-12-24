//! Screen brightness. Laptop panels through WMI (WmiMonitorBrightness), external monitors
//! through DDC/CI (the Monitor Configuration API) when WMI has no panel.

use super::util::com;
use crate::{Outcome, UndoOp};
use kayra_policy::ActionResult;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Variant::{VARIANT, VariantToInt32};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WBEM_INFINITE, WbemLocator,
};
use windows::core::{BOOL, BSTR, w};

// RPC constants not re-exported under the features we enable.
const RPC_C_AUTHN_WINNT: u32 = 10;
const RPC_C_AUTHZ_NONE: u32 = 0;

fn wmi() -> windows::core::Result<IWbemServices> {
    com();
    // SAFETY: standard WMI connection to the local ROOT\WMI namespace.
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let services = locator.ConnectServer(
            &BSTR::from("ROOT\\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(services)
    }
}

fn first_object(
    services: &IWbemServices,
    query: &str,
) -> windows::core::Result<Option<IWbemClassObject>> {
    // SAFETY: a forward-only WQL query; we read at most one object.
    unsafe {
        let enumerator = services.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(query),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut objects = [None];
        let mut returned = 0u32;
        let _ = enumerator.Next(WBEM_INFINITE, &mut objects, &mut returned);
        Ok(if returned == 0 {
            None
        } else {
            objects[0].take()
        })
    }
}

fn wmi_get() -> Option<u32> {
    let services = wmi().ok()?;
    let obj = first_object(
        &services,
        "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE",
    )
    .ok()??;
    let mut value = VARIANT::default();
    // SAFETY: reading one property into a VARIANT we own.
    unsafe {
        obj.Get(w!("CurrentBrightness"), 0, &mut value, None, None)
            .ok()?;
        VariantToInt32(&value).ok().map(|v| v.clamp(0, 100) as u32)
    }
}

fn wmi_set(level: u32) -> windows::core::Result<bool> {
    let services = wmi()?;
    let Some(instance) = first_object(
        &services,
        "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE",
    )?
    else {
        return Ok(false);
    };
    // SAFETY: calling WmiSetBrightness(Timeout, Brightness) on the active panel's instance.
    unsafe {
        let mut path = VARIANT::default();
        instance.Get(w!("__PATH"), 0, &mut path, None, None)?;
        let path = BSTR::from(path.to_string());

        let mut class = None;
        services.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&mut class),
            None,
        )?;
        let class = class.ok_or_else(windows::core::Error::empty)?;
        let mut in_sig = None;
        class.GetMethod(w!("WmiSetBrightness"), 0, &mut in_sig, std::ptr::null_mut())?;
        let params = in_sig
            .ok_or_else(windows::core::Error::empty)?
            .SpawnInstance(0)?;
        params.Put(w!("Timeout"), 0, &VARIANT::from(1i32), 0)?;
        params.Put(w!("Brightness"), 0, &VARIANT::from(level as u8), 0)?;
        services.ExecMethod(
            &path,
            &BSTR::from("WmiSetBrightness"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            &params,
            None,
            None,
        )?;
    }
    Ok(true)
}

/// Runs `f` on every physical monitor that answers DDC/CI.
fn for_each_ddc_monitor(mut f: impl FnMut(&PHYSICAL_MONITOR) -> bool) -> bool {
    unsafe extern "system" fn collect(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: data is the &mut Vec we passed below, alive for the whole enumeration.
        let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
        list.push(hmon);
        BOOL(1)
    }
    let mut monitors: Vec<HMONITOR> = Vec::new();
    // SAFETY: enumeration with a callback that only pushes into our Vec.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut monitors as *mut _ as isize),
        );
    }
    let mut any = false;
    for hmon in monitors {
        let mut count = 0u32;
        // SAFETY: querying and releasing physical monitor handles for a live HMONITOR.
        unsafe {
            if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
                continue;
            }
            let mut physical = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmon, &mut physical).is_err() {
                continue;
            }
            for p in &physical {
                any |= f(p);
            }
            let _ = DestroyPhysicalMonitors(&physical);
        }
    }
    any
}

fn ddc_get() -> Option<u32> {
    let mut found = None;
    for_each_ddc_monitor(|p| {
        let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
        // SAFETY: reading brightness from a live physical monitor handle.
        let ok =
            unsafe { GetMonitorBrightness(p.hPhysicalMonitor, &mut min, &mut cur, &mut max) } != 0;
        if ok && max > min && found.is_none() {
            found = Some((cur - min) * 100 / (max - min));
        }
        ok
    });
    found
}

fn ddc_set(level: u32) -> bool {
    for_each_ddc_monitor(|p| {
        let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
        // SAFETY: as above; values are scaled into the monitor's own range.
        unsafe {
            if GetMonitorBrightness(p.hPhysicalMonitor, &mut min, &mut cur, &mut max) == 0
                || max <= min
            {
                return false;
            }
            SetMonitorBrightness(p.hPhysicalMonitor, min + (max - min) * level / 100) != 0
        }
    })
}

pub fn current() -> Option<u32> {
    wmi_get().or_else(ddc_get)
}

pub fn set_brightness(level: i64) -> Outcome {
    let level = level.clamp(0, 100) as u32;
    let old = current();
    let done = match wmi_set(level) {
        Ok(true) => true,
        Ok(false) => ddc_set(level),
        Err(e) => {
            tracing::debug!(error = %e, "WMI brightness failed, trying DDC/CI");
            ddc_set(level)
        }
    };
    if !done {
        return ActionResult::failed("I couldn't change the brightness on this screen.").into();
    }
    let result = ActionResult::ok(format!("Brightness set to {level} percent."));
    match old {
        Some(old) => Outcome::undoable(result, UndoOp::SetBrightness { level: old }),
        None => result.into(),
    }
}

pub fn step_brightness(delta: i64) -> Outcome {
    match current() {
        Some(now) => set_brightness(i64::from(now) + delta),
        None => ActionResult::failed("I couldn't read the brightness on this screen.").into(),
    }
}
