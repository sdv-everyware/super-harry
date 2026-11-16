/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use drm::control::atomic;
use drm::control::connector;
use drm::control::crtc;
use drm::control::framebuffer;
use drm::control::plane;
use drm::control::property;
use drm::control::AtomicCommitFlags;
use drm::control::Device as ControlDevice;
use drm::control::Mode as DrmMode;
use drm::control::ModeTypeFlags;
use drm::control::ResourceHandles;
use drm::ClientCapability;
use drm::Device;

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::Duration;

use crate::har_gl_error::ErrorKind;
use crate::har_gl_error::HarGlError;

/// The errno of a busy device.
const EBUSY: i32 = 16;

/// Contains the DRM configuration details selected for a specific interface.
pub(crate) struct KernelModeSetting {
    /// The DRM display mode (resolution, refresh rate, etc.).
    pub mode: DrmMode,
    /// Information about the selected connector.
    pub connector: connector::Info,
    /// Information about the selected CRTC.
    pub crtc: crtc::Info,
}

/// Information about an available display connector.
#[derive(Debug, Clone)]
pub struct DisplayInfo {
    /// The connector's name (e.g., "Virtual-1", "HDMI-A-1").
    pub name: String,
    /// The connector's interface type (e.g., HDMI-A, DisplayPort).
    pub interface_type: connector::Interface,
    /// The interface ID.
    pub interface_id: u32,
    /// Connection state.
    pub state: connector::State,
    /// If connected, the hash of the monitor's EDID.
    pub edid_hash: Option<u64>,
    /// The raw bytes of the EDID block, if available.
    pub edid_bytes: Option<Vec<u8>>,
    /// Valid modes for this connector.
    pub modes: Vec<DrmMode>,
}

/// Returns a list of all displays (connectors) and their available information.
pub fn get_available_displays<D: Device + ControlDevice>(
    drm_device: &D,
) -> Result<Vec<DisplayInfo>, HarGlError> {
    let resource_handles = drm_device.resource_handles()?;

    let mut displays = Vec::new();
    for &con_handle in resource_handles.connectors() {
        if let Ok(connector_info) = drm_device.get_connector(con_handle, true) {
            let mut edid_hash = None;
            let mut edid_bytes = None;

            // If connected, try to fetch the EDID
            if connector_info.state() == connector::State::Connected {
                let (hash, bytes) = get_edid_info(drm_device, con_handle);
                edid_hash = hash;
                edid_bytes = bytes;
            }

            let name = format!(
                "{}-{}",
                connector_info.interface().as_str(),
                connector_info.interface_id()
            );

            displays.push(DisplayInfo {
                name,
                interface_type: connector_info.interface(),
                interface_id: connector_info.interface_id(),
                state: connector_info.state(),
                edid_hash,
                edid_bytes,
                modes: connector_info.modes().to_vec(),
            });
        }
    }

    Ok(displays)
}

/// Selects an appropriate mode, connector and CRTC to use for the given interface.
#[allow(clippy::too_many_arguments)]
pub fn get_kernel_mode_setting<D: Device + ControlDevice>(
    drm_device: &D,
    connector_interface: Option<&str>,
    interface_id: Option<u32>,
    edid_hash: Option<u64>,
    size: Option<(u16, u16)>,
    use_preferred_mode: bool,
) -> Result<KernelModeSetting, HarGlError> {
    let resource_handles = drm_device.resource_handles()?;

    let connector = get_connector(
        drm_device,
        &resource_handles,
        connector_interface,
        interface_id,
        edid_hash,
        size,
        use_preferred_mode,
    )?;
    let crtc = get_crtc_for_connector(drm_device, &resource_handles, &connector)?;
    let mode = get_mode_for_connector(&connector, size, use_preferred_mode)?;

    log::debug!(
        "DRM connector: if:{:?} id:{:?} size:{:?}",
        connector.interface().as_str(),
        connector.interface_id(),
        connector.size()
    );
    log::debug!("Mode: {:?}", mode);

    Ok(KernelModeSetting { mode, connector, crtc })
}

/// Returns the display connector that best matches the given parameters.
fn get_connector<D: Device + ControlDevice>(
    drm_device: &D,
    resource_handles: &ResourceHandles,
    connector_interface: Option<&str>,
    interface_id: Option<u32>,
    edid_hash: Option<u64>,
    size: Option<(u16, u16)>,
    use_preferred_mode: bool,
) -> Result<connector::Info, HarGlError> {
    let find_matching_connector = |force: bool| {
        resource_handles
            .connectors()
            .iter()
            .filter_map(|&con| drm_device.get_connector(con, force).ok())
            .filter(|connector_info| {
                connector_interface.is_none_or(|expected_if| {
                    connector_info.interface().as_str().eq_ignore_ascii_case(expected_if)
                })
            })
            .filter(|connector_info| {
                interface_id.is_none_or(|id| connector_info.interface_id() == id)
            })
            .filter(|connector_info| {
                edid_hash.is_none_or(|expected_hash| {
                    let (hash, _) = get_edid_info(drm_device, connector_info.handle());
                    hash == Some(expected_hash)
                })
            })
            .filter(|connector_info| connector_info.state() == connector::State::Connected)
            .find(|connector_info| {
                connector_info.modes().iter().any(|mode| {
                    let size_matches = size.is_none_or(|(w, h)| is_exact_size(mode, w, h));
                    let preferred_matches = !use_preferred_mode || is_preferred_mode(mode);
                    size_matches && preferred_matches
                })
            })
    };

    if let Some(con) = find_matching_connector(false) {
        return Ok(con);
    }
    // Fallback: If not found without force_probe, force hardware probe
    if let Some(con) = find_matching_connector(true) {
        return Ok(con);
    }

    Err(HarGlError::new(
        ErrorKind::NotFound,
        format!(
            "Unable to find connected connector for connector_interface {}, interface_id {}, edid {}, size {}",
            connector_interface.unwrap_or("(UNSPECIFIED)"),
            interface_id.map_or("(UNSPECIFIED)".to_string(), |id| id.to_string()),
            edid_hash.map_or("(UNSPECIFIED)".to_string(), |h| format!("{:016x}", h)),
            size.map_or("(UNSPECIFIED)".to_string(), |size| format!("{:?}", size)),
        ),
    ))
}

/// Helper to fetch and hash the EDID for a given connector.
fn get_edid_info<D: Device + ControlDevice>(
    drm_device: &D,
    con_handle: connector::Handle,
) -> (Option<u64>, Option<Vec<u8>>) {
    if let Ok(props) = drm_device.get_properties(con_handle) {
        if let Ok(hashmap) = props.as_hashmap(drm_device) {
            if let Some(edid_info) = hashmap.get("EDID") {
                let handle = edid_info.handle();
                let (handles, values) = props.as_props_and_values();
                if let Some(idx) = handles.iter().position(|&h| h == handle) {
                    let blob_id = values[idx];
                    if blob_id != 0 {
                        if let Ok(blob_data) = drm_device.get_property_blob(blob_id) {
                            let mut hasher = DefaultHasher::new();
                            blob_data.hash(&mut hasher);
                            return (Some(hasher.finish()), Some(blob_data));
                        }
                    }
                }
            }
        }
    }
    (None, None)
}

/// Returns the CRTC (display controller) associated with the provided connector.
fn get_crtc_for_connector<D: Device + ControlDevice>(
    drm_device: &D,
    resource_handles: &ResourceHandles,
    connector: &connector::Info,
) -> Result<crtc::Info, HarGlError> {
    connector
        .encoders()
        .iter()
        .filter_map(|&encoder_handle| drm_device.get_encoder(encoder_handle).ok())
        .filter_map(|encoder| {
            let filtered_crtcs = resource_handles.filter_crtcs(encoder.possible_crtcs());
            filtered_crtcs.first().cloned()
        })
        .filter_map(|crtc_handle| drm_device.get_crtc(crtc_handle).ok())
        .next()
        .ok_or_else(|| HarGlError::new(ErrorKind::NotFound, "Unable to find CRTC for connector"))
}

/// Returns the DrmMode on the provided connector that best matches the given size (if any),
/// utilizing the preferred mode if requested.
fn get_mode_for_connector(
    connector: &connector::Info,
    size: Option<(u16, u16)>,
    use_preferred_mode: bool,
) -> Result<DrmMode, HarGlError> {
    connector
        .modes()
        .iter()
        .find(|mode| {
            let size_matches = size.is_none_or(|(w, h)| is_exact_size(mode, w, h));
            let preferred_matches = !use_preferred_mode || is_preferred_mode(mode);
            size_matches && preferred_matches
        })
        .cloned()
        .ok_or_else(|| {
            HarGlError::new(
                ErrorKind::NotFound,
                format!(
                    "No compatible mode found on connector {:?} for size {:?}",
                    connector, size
                ),
            )
        })
}

/// DRM handles associated with a visible graphics plane.
///
/// This is used to adjust the correct properties during a swap buffers call.
#[derive(Debug, Clone)]
pub struct PlaneProperties {
    /// The plane handle.
    pub plane: plane::Handle,

    /// The framebuffer handle.
    pub fb_id: property::Handle,

    /// The "CRT controller" handle.
    pub crtc_id: property::Handle,

    /// The in-fence file descriptor handle.
    pub in_fence_fd: property::Handle,

    /// The out-fence pointer handle.
    pub out_fence_ptr: Option<property::Handle>,

    /// The DRM object providing the retire-fence.
    pub retire_fence_object: Option<drm::control::RawResourceHandle>,

    /// The retire-fence pointer handle.
    pub retire_fence_ptr: Option<property::Handle>,

    /// The raw identifier for the property blob used to set the display mode.
    pub mode_blob: Option<u64>,

    /// The zpos set on the plane: None when no z order was asked for, or when the plane has
    /// no zpos property.
    pub zpos: Option<u32>,
}

/// How often a mode set is tried while the device is busy with another CRTC's flip.
const MODE_SET_ATTEMPTS: u32 = 5;

/// The pause between two mode set attempts.
const MODE_SET_RETRY_DELAY: Duration = Duration::from_millis(20);

/// The handle of the property `name` of a DRM object, or an error naming it.
fn property(
    properties: &HashMap<String, property::Info>,
    name: &str,
    object: &str,
) -> Result<property::Handle, HarGlError> {
    properties.get(name).map(|info| info.handle()).ok_or_else(|| {
        HarGlError::new(ErrorKind::NotFound, format!("The {} has no {} property", object, name))
    })
}

/// The property handles a mode set and the flips after it use.
#[derive(Debug, Clone, Copy)]
struct ModeSetProperties {
    connector_crtc_id: property::Handle,
    mode_id: property::Handle,
    active: property::Handle,
    fb_id: property::Handle,
    crtc_id: property::Handle,
    src_x: property::Handle,
    src_y: property::Handle,
    src_w: property::Handle,
    src_h: property::Handle,
    crtc_x: property::Handle,
    crtc_y: property::Handle,
    crtc_w: property::Handle,
    crtc_h: property::Handle,
    in_fence_fd: property::Handle,
}

impl ModeSetProperties {
    /// Looks every property up, with the handle of a property by name of the connector, the
    /// CRTC and the plane, so that a missing one fails the setup before the mode is set: after
    /// it, the display would scan out a framebuffer that the failed setup removes.
    fn find(
        connector: impl Fn(&str) -> Result<property::Handle, HarGlError>,
        crtc: impl Fn(&str) -> Result<property::Handle, HarGlError>,
        plane_property: impl Fn(&str) -> Result<property::Handle, HarGlError>,
    ) -> Result<ModeSetProperties, HarGlError> {
        Ok(ModeSetProperties {
            connector_crtc_id: connector("CRTC_ID")?,
            mode_id: crtc("MODE_ID")?,
            active: crtc("ACTIVE")?,
            fb_id: plane_property("FB_ID")?,
            crtc_id: plane_property("CRTC_ID")?,
            src_x: plane_property("SRC_X")?,
            src_y: plane_property("SRC_Y")?,
            src_w: plane_property("SRC_W")?,
            src_h: plane_property("SRC_H")?,
            crtc_x: plane_property("CRTC_X")?,
            crtc_y: plane_property("CRTC_Y")?,
            crtc_w: plane_property("CRTC_W")?,
            crtc_h: plane_property("CRTC_H")?,
            in_fence_fd: plane_property("IN_FENCE_FD")?,
        })
    }
}

/// Sets the display to the provided `mode` using the provided `connector` and
/// `crtc` ("CRT controller") to display the provided framebuffers (`buffers`).
///
/// This is done by finding a hardware graphics plane to match the provided
/// parameters and setting the required properties on that plane.  If specified,
/// the plane is also set to the provided `z_order`. This uses the atomic KMS
/// API to set the properties all at once.
pub fn atomically_set_mode<D: Device + ControlDevice>(
    drm_device: &D,
    kms: &KernelModeSetting,
    initial_buffer: framebuffer::Handle,
    z_order: Option<u32>,
) -> Result<PlaneProperties, HarGlError> {
    drm_device.set_client_capability(ClientCapability::UniversalPlanes, true)?;
    drm_device.set_client_capability(ClientCapability::Atomic, true)?;

    // Find an available plane handle compatible with the CRTC.
    let plane = find_available_plane(drm_device, &kms.crtc)?;

    // Get property handles needed for atomic commit.
    let con_props = drm_device.get_properties(kms.connector.handle())?.as_hashmap(drm_device)?;
    let crtc_props = drm_device.get_properties(kms.crtc.handle())?.as_hashmap(drm_device)?;
    let plane_props = drm_device.get_properties(plane)?.as_hashmap(drm_device)?;
    let props = ModeSetProperties::find(
        |name| property(&con_props, name, "connector"),
        |name| property(&crtc_props, name, "CRTC"),
        |name| property(&plane_props, name, "plane"),
    )?;

    // Create a blob for the display mode.
    let blob = drm_device
        .create_property_blob(&kms.mode)
        .map_err(HarGlError::prefixed_with("Failed to create property blob for MODE"))?;

    // Start an atomic request to set the mode and configure the display hardware.
    let mut req = atomic::AtomicModeReq::new();

    // Associate CRTC to connector.
    req.add_property(
        kms.connector.handle(),
        props.connector_crtc_id,
        property::Value::CRTC(Some(kms.crtc.handle())),
    );

    // Set display mode and activate the CRTC.
    req.add_property(kms.crtc.handle(), props.mode_id, blob);
    req.add_property(kms.crtc.handle(), props.active, property::Value::Boolean(true));

    // Set up the plane with framebuffer and CRTC.
    let (w, h) = kms.mode.size();
    req.add_property(plane, props.fb_id, property::Value::Framebuffer(Some(initial_buffer)));
    req.add_property(plane, props.crtc_id, property::Value::CRTC(Some(kms.crtc.handle())));

    // Configure the scanout coordinates for the CRTC (the whole framebuffer, in this case).
    // SRC_W and SRC_H are in 16.16 fixed point.
    req.add_property(plane, props.src_x, property::Value::UnsignedRange(0));
    req.add_property(plane, props.src_y, property::Value::UnsignedRange(0));
    req.add_property(plane, props.src_w, property::Value::UnsignedRange((w as u64) << 16));
    req.add_property(plane, props.src_h, property::Value::UnsignedRange((h as u64) << 16));
    req.add_property(plane, props.crtc_x, property::Value::SignedRange(0));
    req.add_property(plane, props.crtc_y, property::Value::SignedRange(0));
    req.add_property(plane, props.crtc_w, property::Value::UnsignedRange(w as u64));
    req.add_property(plane, props.crtc_h, property::Value::UnsignedRange(h as u64));

    // Set the plane's Z order, if configured. A plane without zpos keeps the order the driver
    // gives it: no other plane can go under it then, but the display works.
    let zpos = match (z_order, plane_props.get("zpos")) {
        (Some(z_order), Some(zpos)) => {
            log::info!("Setting zpos for plane...");
            req.add_property(plane, zpos.handle(), property::Value::UnsignedRange(z_order as u64));
            Some(z_order)
        }
        (Some(z_order), None) => {
            log::warn!("The plane has no zpos: z_order {} is not applied", z_order);
            None
        }
        (None, _) => None,
    };

    // Commit the atomic request with all the properties set above. A display that is added
    // while another one of the card has a flip in flight may find the device busy for a
    // moment.
    log::info!("Committing atomic request to set mode...");
    let mut attempt = 1;
    loop {
        match drm_device.atomic_commit(AtomicCommitFlags::ALLOW_MODESET, req.clone()) {
            Ok(()) => break,
            Err(e) if e.raw_os_error() == Some(EBUSY) && attempt < MODE_SET_ATTEMPTS => {
                log::warn!("The device is busy, setting the mode again (attempt {})", attempt);
                attempt += 1;
                std::thread::sleep(MODE_SET_RETRY_DELAY);
            }
            Err(e) => {
                // The blob is the context's only after a mode set that went through.
                if let Some(id) = blob.as_blob() {
                    if let Err(destroy) = drm_device.destroy_property_blob(id) {
                        log::warn!("Cannot destroy the mode blob {id}: {destroy}");
                    }
                }
                return Err(e.into());
            }
        }
    }
    log::info!("Mode set successfully!");

    // Fetch the RETIRE_FENCE_PTR from either the connector or the CRTC, and remember
    // which object we got it from (if any).
    let retire_fence_object: Option<drm::control::RawResourceHandle>;
    let retire_fence_ptr: Option<property::Handle>;
    (retire_fence_object, retire_fence_ptr) =
        if let Some(retire_fence_ptr) = crtc_props.get("RETIRE_FENCE_PTR") {
            (Some(kms.crtc.handle().into()), Some(retire_fence_ptr.handle()))
        } else if let Some(retire_fence_ptr) = con_props.get("RETIRE_FENCE_PTR") {
            (Some(kms.connector.handle().into()), Some(retire_fence_ptr.handle()))
        } else {
            (None, None)
        };

    Ok(PlaneProperties {
        plane,
        fb_id: props.fb_id,
        crtc_id: props.crtc_id,
        in_fence_fd: props.in_fence_fd,
        out_fence_ptr: crtc_props.get("OUT_FENCE_PTR").map(|p| p.handle()),
        retire_fence_object,
        retire_fence_ptr,
        mode_blob: blob.as_blob(),
        zpos,
    })
}

/// Returns an available plane handle for the given crtc.
fn find_available_plane<D: Device + ControlDevice>(
    drm_device: &D,
    crtc: &crtc::Info,
) -> Result<plane::Handle, HarGlError> {
    let crtc_handle = crtc.handle();
    let resource_handles = drm_device.resource_handles()?;

    drm_device
        .plane_handles()?
        .into_iter()
        .find(|&handle| {
            let info = match drm_device.get_plane(handle) {
                Ok(info) => info,
                Err(_) => return false,
            };

            // Is it usable on this CRTC?
            if !resource_handles.filter_crtcs(info.possible_crtcs()).contains(&crtc_handle) {
                return false;
            }

            // Is the plane available (not associated with any CRTC)?
            let is_available = drm_device.get_properties(handle).ok().is_some_and(|props| {
                props.iter().any(|(&prop_id, &value)| {
                    drm_device.get_property(prop_id).ok().is_some_and(|prop_info| {
                        prop_info.name().to_str().is_ok_and(|name| name == "CRTC_ID" && value == 0)
                    })
                })
            });

            if is_available {
                log::info!("Found available plane {:?} for CRTC {:?}", handle, crtc_handle);
            }
            is_available
        })
        .ok_or_else(|| HarGlError::new(ErrorKind::Gbm, "No compatible primary plane found"))
}

fn is_preferred_mode(mode: &DrmMode) -> bool {
    mode.mode_type().contains(ModeTypeFlags::PREFERRED)
}

fn is_exact_size(mode: &DrmMode, width: u16, height: u16) -> bool {
    mode.size().0 == width && mode.size().1 == height
}

#[cfg(test)]
mod tests {
    use super::*;
    use drm::control::{
        connector, crtc, encoder, framebuffer, plane, property, Device as ControlDeviceTrait,
        ResourceHandles,
    };
    use drm::{ClientCapability, Device as DeviceTrait, DriverCapability};
    use mockall::mock;
    use std::os::unix::io::{AsFd, BorrowedFd};

    mock! {
        pub DrmDevice {}
        impl AsFd for DrmDevice {
            fn as_fd(&self) -> BorrowedFd<'_>;
        }
        impl DeviceTrait for DrmDevice {
            fn get_driver_capability(&self, cap: DriverCapability) -> Result<u64, std::io::Error>;
            fn set_client_capability(
                &self,
                cap: ClientCapability,
                enable: bool,
            ) -> Result<(), std::io::Error>;
            fn get_bus_id(&self) -> Result<std::ffi::OsString, std::io::Error>;
        }
        impl ControlDeviceTrait for DrmDevice {
            fn resource_handles(&self) -> Result<ResourceHandles, std::io::Error>;
            fn get_connector(
                &self,
                handle: connector::Handle,
                force_probe: bool,
            ) -> Result<connector::Info, std::io::Error>;
            fn get_encoder(&self, handle: encoder::Handle) -> Result<encoder::Info, std::io::Error>;
            fn get_crtc(&self, handle: crtc::Handle) -> Result<crtc::Info, std::io::Error>;
            fn get_framebuffer(
                &self,
                handle: framebuffer::Handle,
            ) -> Result<framebuffer::Info, std::io::Error>;
            fn get_plane(&self, handle: plane::Handle) -> Result<plane::Info, std::io::Error>;
            fn get_property(
                &self,
                handle: property::Handle,
            ) -> Result<property::Info, std::io::Error>;
        }
    }

    #[test]
    fn test_get_kernel_mode_setting_fails_on_resource_handles_error() {
        let mut mock_device = MockDrmDevice::new();
        mock_device
            .expect_resource_handles()
            .returning(|| Err(std::io::Error::from_raw_os_error(13))); // PermissionDenied

        let result = get_kernel_mode_setting(&mock_device, None, None, None, None, false);

        assert!(result.is_err());
    }

    /// The property lookup of an object that has the properties `names`.
    fn properties<'a>(
        object: &'a str,
        names: &'a [&'a str],
    ) -> impl Fn(&str) -> Result<property::Handle, HarGlError> + 'a {
        move |name| match names.iter().position(|n| *n == name) {
            Some(i) => Ok(drm::control::from_u32(i as u32 + 1).unwrap()),
            None => Err(HarGlError::new(
                ErrorKind::NotFound,
                format!("The {object} has no {name} property"),
            )),
        }
    }

    const PLANE: [&str; 11] = [
        "FB_ID",
        "CRTC_ID",
        "SRC_X",
        "SRC_Y",
        "SRC_W",
        "SRC_H",
        "CRTC_X",
        "CRTC_Y",
        "CRTC_W",
        "CRTC_H",
        "IN_FENCE_FD",
    ];

    #[test]
    fn every_property_of_a_mode_set_is_found_before_it() {
        let connector = properties("connector", &["CRTC_ID"]);
        let crtc = properties("CRTC", &["MODE_ID", "ACTIVE"]);
        assert!(ModeSetProperties::find(&connector, &crtc, properties("plane", &PLANE)).is_ok());

        // A plane without IN_FENCE_FD (looked up after the mode set before): no mode is set.
        let without_in_fence = properties("plane", &PLANE[..10]);
        let Err(error) = ModeSetProperties::find(&connector, &crtc, without_in_fence) else {
            panic!("a plane without IN_FENCE_FD");
        };
        assert_eq!(error.message, "The plane has no IN_FENCE_FD property");
    }

    #[test]
    fn a_missing_property_is_an_error_naming_it() {
        let Err(error) = property(&HashMap::new(), "IN_FENCE_FD", "plane") else {
            panic!("A property of an empty set");
        };
        assert!(matches!(error.kind, ErrorKind::NotFound));
        assert_eq!(error.message, "The plane has no IN_FENCE_FD property");
    }
}
