//! Keeps the drivers of the other graphics card out of the process on a machine with two.
//!
//! The renderer asks Vulkan and EGL for every card before it settles on the one the desktop draws
//! with, and each driver stays loaded once asked. On a laptop with an AMD and an NVIDIA card that
//! is about 80 MB for a driver nothing is drawn with. So the desktop is asked first, and the
//! loaders are then shown only the drivers of its card's maker.
//!
//! Anything unexpected leaves the loaders alone: an X11 session, a compositor that does not name
//! its card, a card of another maker, or a choice the user already made in the environment.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_feedback_v1::{
    self, ZwpLinuxDmabufFeedbackV1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::{
    self, ZwpLinuxDmabufV1,
};

/// Where a system lists its Vulkan drivers. A driver listed anywhere else is one this does not
/// know about, and then nothing is narrowed.
const VULKAN: [&str; 3] = [
    "/usr/share/vulkan/icd.d",
    "/usr/local/share/vulkan/icd.d",
    "/etc/vulkan/icd.d",
];
/// Where a system lists its EGL drivers.
const EGL: [&str; 2] = ["/usr/share/glvnd/egl_vendor.d", "/etc/glvnd/egl_vendor.d"];
/// The variables that already choose a driver or a card, any of which is the user's own decision.
const CHOSEN: [&str; 6] = [
    "VK_DRIVER_FILES",
    "VK_ICD_FILENAMES",
    "VK_ADD_DRIVER_FILES",
    "__EGL_VENDOR_LIBRARY_FILENAMES",
    "__EGL_VENDOR_LIBRARY_DIRS",
    "GPUI_DEVICE_ID",
];

/// Who made a graphics card, as far as its drivers can be told apart by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Maker {
    Amd,
    Intel,
    Nvidia,
}

impl Maker {
    fn of(vendor: u32) -> Option<Self> {
        match vendor {
            0x1002 => Some(Self::Amd),
            0x8086 => Some(Self::Intel),
            0x10de => Some(Self::Nvidia),
            _ => None,
        }
    }

    /// The maker whose card the Vulkan driver listed as `name` draws with, or `None` for one that
    /// is tied to no maker, such as the software renderer.
    fn of_driver(name: &str) -> Option<Self> {
        let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| name.starts_with(prefix));
        if starts(&["radeon", "amd"]) {
            return Some(Self::Amd);
        }
        if starts(&["intel"]) {
            return Some(Self::Intel);
        }
        starts(&["nvidia", "nouveau"]).then_some(Self::Nvidia)
    }
}

/// Narrows the drivers to the desktop's card. It sets environment variables, so it has to run
/// before the process has a second thread.
pub fn narrow() {
    if CHOSEN.iter().any(|name| std::env::var_os(name).is_some()) {
        return;
    }
    let vulkan = listed(&VULKAN);
    // the desktop is asked only where there is something to leave out
    let Some(maker) = divided(&vulkan).then(desktop).flatten() else {
        return;
    };
    let Some(kept) = kept(&vulkan, maker) else {
        return;
    };
    log::info!("gpu: the desktop draws with {maker:?}, loading only its drivers");
    // SAFETY: the process still has this one thread, so nothing reads the environment meanwhile.
    unsafe {
        std::env::set_var("VK_DRIVER_FILES", joined(&kept));
        // NVIDIA's desktop falls back to Mesa, so only the other way round is there one to drop
        let mesa: Vec<_> = listed(&EGL)
            .into_iter()
            .filter(|path| !name(path).contains("nvidia"))
            .collect();
        if maker != Maker::Nvidia && !mesa.is_empty() {
            std::env::set_var("__EGL_VENDOR_LIBRARY_FILENAMES", joined(&mesa));
        }
    }
}

/// Every driver manifest in `folders`.
fn listed(folders: &[&str]) -> Vec<PathBuf> {
    folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
        .collect()
}

/// Whether `drivers` are for the cards of more than one maker.
fn divided(drivers: &[PathBuf]) -> bool {
    let mut makers = drivers
        .iter()
        .filter_map(|path| Maker::of_driver(&name(path)));
    makers
        .next()
        .is_some_and(|first| makers.any(|maker| maker != first))
}

/// The drivers to keep for a card of `maker`: its own and the ones tied to no maker. `None` when
/// its own is not among them, since the card could then not draw at all.
fn kept(drivers: &[PathBuf], maker: Maker) -> Option<Vec<PathBuf>> {
    let kept: Vec<PathBuf> = drivers
        .iter()
        .filter(|path| Maker::of_driver(&name(path)).is_none_or(|of| of == maker))
        .cloned()
        .collect();
    kept.iter()
        .any(|path| Maker::of_driver(&name(path)) == Some(maker))
        .then_some(kept)
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

fn joined(paths: &[PathBuf]) -> OsString {
    std::env::join_paths(paths).unwrap_or_default()
}

/// Who made the card the Wayland desktop draws with.
fn desktop() -> Option<Maker> {
    let connection = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<Probe>(&connection).ok()?;
    let handle = queue.handle();
    let dmabuf: ZwpLinuxDmabufV1 = globals.bind(&handle, 4..=4, ()).ok()?;
    let feedback = dmabuf.get_default_feedback(&handle, ());
    let mut probe = Probe { device: None };
    queue.roundtrip(&mut probe).ok()?;
    feedback.destroy();
    dmabuf.destroy();

    let device = probe.device?;
    let (major, minor) = (libc::major(device), libc::minor(device));
    let vendor =
        std::fs::read_to_string(format!("/sys/dev/char/{major}:{minor}/device/vendor")).ok()?;
    Maker::of(u32::from_str_radix(vendor.trim().strip_prefix("0x")?, 16).ok()?)
}

/// What the desktop answers while it is asked for its card.
struct Probe {
    device: Option<libc::dev_t>,
}

impl Dispatch<ZwpLinuxDmabufFeedbackV1, ()> for Probe {
    fn event(
        probe: &mut Self,
        _: &ZwpLinuxDmabufFeedbackV1,
        event: zwp_linux_dmabuf_feedback_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_linux_dmabuf_feedback_v1::Event::MainDevice { device } = event
            && let Ok(device) = device.as_slice().try_into()
        {
            probe.device = Some(libc::dev_t::from_ne_bytes(device));
        }
    }
}

impl Dispatch<ZwpLinuxDmabufV1, ()> for Probe {
    fn event(
        _: &mut Self,
        _: &ZwpLinuxDmabufV1,
        _: zwp_linux_dmabuf_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Probe {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drivers(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn a_second_card_loses_its_driver_and_the_software_one_stays() {
        let both = drivers(&["nvidia_icd.json", "radeon_icd.x86_64.json", "lvp_icd.json"]);
        assert!(divided(&both));
        assert_eq!(
            kept(&both, Maker::Amd),
            Some(drivers(&["radeon_icd.x86_64.json", "lvp_icd.json"]))
        );
    }

    #[test]
    fn one_maker_leaves_nothing_to_narrow() {
        assert!(!divided(&drivers(&[
            "intel_icd.x86_64.json",
            "intel_hasvk_icd.x86_64.json",
            "lvp_icd.json",
        ])));
    }

    #[test]
    fn a_card_without_a_listed_driver_keeps_everything() {
        assert_eq!(
            kept(
                &drivers(&["nvidia_icd.json", "radeon_icd.json"]),
                Maker::Intel
            ),
            None
        );
    }
}
