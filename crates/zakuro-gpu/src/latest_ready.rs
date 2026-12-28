//! local: VK_KHR_present_mode_fifo_latest_ready (and its EXT name), which ash 0.38 doesn't have.
//! A VSync mode: the display takes the newest finished picture at each refresh and lets the older ones go, so there's
//! no tearing and no queue for a present, or the renderer's work behind it, to wait in.

use std::ffi::CStr;

use ash::vk;

pub const NAMES: [&CStr; 2] = [c"VK_KHR_present_mode_fifo_latest_ready", c"VK_EXT_present_mode_fifo_latest_ready"];

pub const MODE: vk::PresentModeKHR = vk::PresentModeKHR::from_raw(1_000_361_000);

/// VkPhysicalDevicePresentModeFifoLatestReadyFeaturesKHR
#[repr(C)]
pub struct Features {
    pub s_type: vk::StructureType,
    pub p_next: *mut std::ffi::c_void,
    pub present_mode_fifo_latest_ready: vk::Bool32,
}

impl Features {
    pub fn new() -> Self {
        Self { s_type: vk::StructureType::from_raw(1_000_361_000), p_next: std::ptr::null_mut(), present_mode_fifo_latest_ready: vk::TRUE }
    }
}

/// the extension's name where the GPU has it with its feature
pub fn supported(instance: &ash::Instance, physical: vk::PhysicalDevice) -> Option<&'static CStr> {
    // safe bc the physical device came from this instance
    let available = unsafe { instance.enumerate_device_extension_properties(physical) }.unwrap_or_default();
    let name = NAMES.into_iter().find(|&name| available.iter().any(|e| e.extension_name_as_c_str() == Ok(name)))?;
    let mut latest = Features::new();
    latest.present_mode_fifo_latest_ready = vk::FALSE;
    let mut features = vk::PhysicalDeviceFeatures2::default();
    features.p_next = std::ptr::from_mut(&mut latest).cast();
    // safe for the same reason, and the chain lives past the call
    unsafe { instance.get_physical_device_features2(physical, &mut features) };
    (latest.present_mode_fifo_latest_ready == vk::TRUE).then_some(name)
}
