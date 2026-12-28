//! Handling of the blur behind a window.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use sctk::compositor::Region;
use sctk::globals::GlobalData;
use sctk::reexports::client::globals::{BindError, GlobalList};
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{delegate_dispatch, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::{
    Capability, Event as ManagerEvent, ExtBackgroundEffectManagerV1,
};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

use crate::platform_impl::wayland::state::WinitState;

#[derive(Debug, Clone)]
pub struct ExtBackgroundEffectManager {
    manager: ExtBackgroundEffectManagerV1,

    /// Whether the compositor blurs at the moment. It says so after the bind, and again
    /// whenever that changes, as when the user turns the effect off.
    can_blur: Arc<AtomicBool>,
}

impl ExtBackgroundEffectManager {
    pub fn new(
        globals: &GlobalList,
        queue_handle: &QueueHandle<WinitState>,
    ) -> Result<Self, BindError> {
        let manager = globals.bind(queue_handle, 1..=1, GlobalData)?;
        Ok(Self { manager, can_blur: Default::default() })
    }

    pub fn can_blur(&self) -> bool {
        self.can_blur.load(Ordering::Relaxed)
    }

    /// Creates a new blur effect for the surface.
    pub fn blur(
        &self,
        surface: &WlSurface,
        queue_handle: &QueueHandle<WinitState>,
    ) -> SurfaceBlurEffect {
        SurfaceBlurEffect(self.manager.get_background_effect(surface, queue_handle, ()))
    }
}

/// The blur of one surface, which ends when this is dropped.
#[derive(Debug)]
pub struct SurfaceBlurEffect(ExtBackgroundEffectSurfaceV1);

impl SurfaceBlurEffect {
    /// Takes effect on the next commit of the surface, as does the drop.
    pub fn set_region(&self, region: &Region) {
        self.0.set_blur_region(Some(region.wl_region()));
    }
}

impl Drop for SurfaceBlurEffect {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, GlobalData, WinitState> for ExtBackgroundEffectManager {
    fn event(
        state: &mut WinitState,
        _: &ExtBackgroundEffectManagerV1,
        event: <ExtBackgroundEffectManagerV1 as Proxy>::Event,
        _: &GlobalData,
        _: &Connection,
        _: &QueueHandle<WinitState>,
    ) {
        if let (ManagerEvent::Capabilities { flags }, Some(manager)) = (event, &state.blur_manager)
        {
            // The compositor keeps the blur regions, so the windows have nothing to send again.
            manager.can_blur.store(has_blur(flags), Ordering::Relaxed);
            // Wake the application up, so that it can ask for `WindowExtWayland::is_blurred`.
            state.dispatched_events = true;
        }
    }
}

fn has_blur(flags: WEnum<Capability>) -> bool {
    match flags {
        WEnum::Value(flags) => flags.contains(Capability::Blur),
        // Blur along with a capability that is not known here.
        WEnum::Unknown(bits) => bits & Capability::Blur.bits() != 0,
    }
}

impl Dispatch<ExtBackgroundEffectSurfaceV1, (), WinitState> for ExtBackgroundEffectManager {
    fn event(
        _: &mut WinitState,
        _: &ExtBackgroundEffectSurfaceV1,
        _: <ExtBackgroundEffectSurfaceV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<WinitState>,
    ) {
        // There is no event
    }
}

delegate_dispatch!(WinitState: [ExtBackgroundEffectManagerV1: GlobalData] => ExtBackgroundEffectManager);
delegate_dispatch!(WinitState: [ExtBackgroundEffectSurfaceV1: ()] => ExtBackgroundEffectManager);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_is_found_among_other_capabilities() {
        for (bits, blur) in [(0, false), (1, true), (2, false), (3, true)] {
            assert_eq!(has_blur(WEnum::from(bits)), blur, "{bits}");
        }
    }
}
